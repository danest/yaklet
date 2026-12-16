// How a message's text is shown: the marks people type in Slack, links and
// mentions. A port of the desktop app's rules (crates/app/src/format.rs, and
// find_links in crates/protocol/src/lib.rs), so a message looks the same in
// both; keep them in step. A message is kept as typed; this is only how it's
// drawn.
import { cloneElement, isValidElement } from "react";
import type { ReactNode } from "react";

/** Someone a message can mention. */
export interface Mentionable {
  id: string;
  name: string;
}

interface Options {
  images?: Map<string,string>;
  /** Everyone who could be mentioned, to find "@Name" in the text. */
  people: Mentionable[];
  /** Your own id, so mentions of you stand out. */
  me?: string;
  /** Called when a mention is clicked. */
  onMention?: (userId: string) => void;
  /** Shown at the end of the last line, as "(edited)" is, rather than on
   * a line of its own. */
  after?: ReactNode;
}

type Range = [number, number];

const ALPHANUMERIC = /[\p{Alphabetic}\p{N}]/u;
const SPACE = /\s/u;
const CONTROL = /\p{Cc}/u;

/** The character just before `index`, a surrogate pair whole. */
function charBefore(text: string, index: number): string | undefined {
  if (index <= 0) return undefined;
  const low = text.charCodeAt(index - 1);
  if (index >= 2 && low >= 0xdc00 && low <= 0xdfff) {
    const high = text.charCodeAt(index - 2);
    if (high >= 0xd800 && high <= 0xdbff) return text.slice(index - 2, index);
  }
  return text[index - 1];
}

/** The character at `index`, a surrogate pair whole. */
function charAt(text: string, index: number): string | undefined {
  if (index >= text.length) return undefined;
  return String.fromCodePoint(text.codePointAt(index) as number);
}

/** First sorted range ending after this offset. */
function nextRange(ranges: Range[], index: number): number {
  let low = 0;
  let high = ranges.length;
  while (low < high) {
    const middle = (low + high) >>> 1;
    if (ranges[middle][1] <= index) low = middle + 1;
    else high = middle;
  }
  return low;
}

function within(ranges: Range[], index: number): boolean {
  const next = nextRange(ranges, index);
  return next < ranges.length && ranges[next][0] <= index;
}

const count = (text: string, c: string) => text.split(c).length - 1;

/**
 * Where the web links are in a message: addresses starting `http://`,
 * `https://` or `www.`, without punctuation that ends the sentence around
 * them, as find_links in crates/protocol decides.
 */
export function findLinks(text: string): Range[] {
  const links: Range[] = [];
  const prefix = /https?:\/\/|www\./gi;
  let match: RegExpExecArray | null;
  while ((match = prefix.exec(text))) {
    const start = match.index;
    // Not in the middle of a word, an email address or another link.
    const previous = charBefore(text, start);
    const joined = previous !== undefined && (ALPHANUMERIC.test(previous) || "@/.-_".includes(previous));
    const first = charAt(text, prefix.lastIndex);
    if (joined || first === undefined || !ALPHANUMERIC.test(first)) continue;
    let end = text.length;
    for (let i = prefix.lastIndex; i < text.length; i++) {
      const c = text[i];
      if (SPACE.test(c) || CONTROL.test(c) || '<>"`'.includes(c)) {
        end = i;
        break;
      }
    }
    // Sentence punctuation after a link isn't part of it; a closing bracket
    // is only when the link opened one. Never into the prefix.
    const excess: number[] = [];
    while (end > prefix.lastIndex) {
      const last = text[end - 1];
      if (".,:;!?'*_".includes(last)) {
        end--;
        continue;
      }
      const kind = ")]}".indexOf(last);
      if (kind < 0) break;
      // Only count each kind once, even with many unmatched brackets.
      if (excess[kind] === undefined) {
        const piece = text.slice(start, end);
        excess[kind] = count(piece, last) - count(piece, "([{"[kind]);
      }
      if (excess[kind] <= 0) break;
      excess[kind]--;
      end--;
    }
    links.push([start, end]);
    prefix.lastIndex = end;
  }
  return links;
}

/** The address a link goes to: `www.` ones over https. */
function linkTarget(link: string): string {
  return /^https?:\/\//i.test(link) ? link : `https://${link}`;
}

/** Where the next ``` at or after `from` is, outside links. */
function findFence(body: string, from: number, links: Range[]): number | undefined {
  let at = from;
  for (;;) {
    const found = body.indexOf("```", at);
    if (found < 0) return undefined;
    if (!within(links, found)) return found;
    at = found + 3;
  }
}

type Part = { kind: "text"; start: number; end: number } | { kind: "code"; text: string };

/** A message's body, formatted. */
export function formatBody(body: string, options: Options): ReactNode[] {
  const links = findLinks(body);
  // Blocks of code first: whatever is between two fences is kept as it is,
  // the line breaks just inside the fences aside. A fence alone is shown.
  const parts: Part[] = [];
  let rest = 0;
  for (;;) {
    const open = findFence(body, rest, links);
    if (open === undefined) break;
    const close = findFence(body, open + 3, links);
    if (close === undefined) break;
    parts.push({ kind: "text", start: rest, end: open });
    let inside = body.slice(open + 3, close);
    inside = inside.replace(/^\r?\n/, "").replace(/\r?\n$/, "");
    parts.push({ kind: "code", text: inside });
    rest = close + 3;
  }
  parts.push({ kind: "text", start: rest, end: body.length });

  // Formatting that would leave nothing, as only a pair of fences would,
  // shows the message as typed.
  const empty = parts.every((part) =>
    part.kind === "code" ? part.text === "" : body.slice(part.start, part.end).trim() === "",
  );
  if (empty && body.trim()) {
    return ending(
      body.split("\n").map((line, n) => (
      <div key={n} dir="auto" className="min-h-[1.45em] break-words whitespace-pre-wrap">
        {line}
      </div>
      )),
      options.after,
    );
  }

  const out: ReactNode[] = [];
  let key = 0;
  parts.forEach((part, n) => {
    if (part.kind === "code") {
      if (part.text) {
        out.push(
          <pre
            key={key++}
            className="my-1 rounded-md border border-line bg-blue-tint px-2.5 py-1.5 font-mono text-[13px] break-words whitespace-pre-wrap"
          >
            {part.text}
          </pre>,
        );
      }
      return;
    }
    // The line break between text and a block beside it is the block's edge.
    let { start, end } = part;
    if (parts[n - 1]?.kind === "code") start += /^\r?\n/.exec(body.slice(start, end))?.[0].length ?? 0;
    if (parts[n + 1]?.kind === "code") end -= /\r?\n$/.exec(body.slice(start, end))?.[0].length ?? 0;
    if (start >= end) return;
    for (const node of lines(body, start, end, links, options, () => key++)) out.push(node);
  });
  return ending(out, options.after);
}

/** `after` at the end of the last line, if the body ends in one, or else
 * after it. */
function ending(out: ReactNode[], after: ReactNode): ReactNode[] {
  if (!after) return out;
  const last = out.at(-1);
  if (isValidElement<{ children?: ReactNode }>(last) && last.type === "div") {
    return [...out.slice(0, -1), cloneElement(last, undefined, last.props.children, after)];
  }
  return [...out, after];
}

/** Formats `body[start..end]` line by line: quotes, lists, then the marks. */
function lines(body: string, start: number, end: number, links: Range[], options: Options, nextKey: () => number): ReactNode[] {
  const out: ReactNode[] = [];
  let quote: ReactNode[] = [];
  let list: ReactNode[] = [];
  const flush = () => {
    if (quote.length) {
      out.push(
        <blockquote key={nextKey()} className="my-0.5 border-l-[3px] border-line pl-2.5 text-ink-soft">
          {quote}
        </blockquote>,
      );
      quote = [];
    }
    if (list.length) {
      out.push(
        <ul key={nextKey()} className="my-0.5 list-disc pl-5">
          {list}
        </ul>,
      );
      list = [];
    }
  };
  let at = start;
  while (at <= end) {
    const newline = body.indexOf("\n", at);
    const lineEnd = newline < 0 || newline >= end ? end : newline;
    // A carriage return before the line break is part of the break.
    const textEnd = lineEnd > at && body[lineEnd - 1] === "\r" ? lineEnd - 1 : lineEnd;
    const line = body.slice(at, textEnd);
    const quoted = line.startsWith("> ") ? 2 : line === ">" ? 1 : -1;
    const listed = line.startsWith("- ") || line.startsWith("* ");
    if (quoted >= 0) {
      if (list.length) flush();
      quote.push(
        <div key={nextKey()} dir="auto" className="min-h-[1.45em] break-words whitespace-pre-wrap">
          {marks(body, at + quoted, textEnd, links, options)}
        </div>,
      );
    } else if (listed) {
      if (quote.length) flush();
      list.push(
        <li key={nextKey()} dir="auto" className="break-words whitespace-pre-wrap">
          {marks(body, at + 2, textEnd, links, options)}
        </li>,
      );
    } else {
      flush();
      // Each line goes the way its first letter does: an Arabic line
      // reads right to left among English ones.
      out.push(
        <div key={nextKey()} dir="auto" className="min-h-[1.45em] break-words whitespace-pre-wrap">
          {marks(body, at, textEnd, links, options)}
        </div>,
      );
    }
    // A line break at the very end starts no new line.
    if (lineEnd + 1 >= end) break;
    at = lineEnd + 1;
  }
  flush();
  return out;
}

const isPunctuation = (c: string) => /^[!-/:-@[-`{-~]$/.test(c) || (c.length === 1 && "“”‘’…—–".includes(c));

/** The next opening `mark` at or after `from`: the first of a run of them,
 * at the start of the line or after a space or punctuation, and before
 * something that isn't a space. */
function findOpening(line: string, from: number, mark: string, skip: (i: number) => boolean): number | undefined {
  let at = from;
  for (;;) {
    const found = line.indexOf(mark, at);
    if (found < 0) return undefined;
    const before = charBefore(line, found);
    let past = found;
    while (line[past] === mark) past += 1;
    const after = charAt(line, past);
    const opens =
      (before === undefined || (before !== mark && (SPACE.test(before) || isPunctuation(before)))) &&
      after !== undefined &&
      !SPACE.test(after) &&
      !skip(found);
    if (opens) return found;
    at = past;
  }
}

/** The `mark` that closes a pair opened just before `from`, as many wide:
 * after something that isn't a space, and at the end of the line or before
 * a space or punctuation, but not more of the same marks. */
function findClosing(line: string, from: number, mark: string, width: number, skip: (i: number) => boolean): number | undefined {
  const marksText = mark.repeat(width);
  let at = from;
  for (;;) {
    const found = line.indexOf(marksText, at);
    if (found < 0) return undefined;
    const before = charBefore(line, found);
    const after = charAt(line, found + width);
    const closes =
      found > from &&
      before !== undefined &&
      !SPACE.test(before) &&
      (after === undefined || (after !== mark && (SPACE.test(after) || isPunctuation(after)))) &&
      !skip(found);
    if (closes) return found;
    at = found + width;
  }
}

type Style = { bold: boolean; italic: boolean; strike: boolean; code: boolean; link: number };

/** Formats one line, `body[start..end]`: code first, as nothing inside it is
 * formatted, then bold, italic and struck-through text, links and mentions. */
function marks(body: string, start: number, end: number, links: Range[], options: Options): ReactNode[] {
  const line = body.slice(start, end);
  if (!links.length && !/[*_`~]/.test(line)) return mentions(line, options, "0");
  const inLink = (i: number) => within(links, start + i);
  // Each piece of code: the whole, backticks and all, and what's inside.
  const code: Range[] = [];
  let from = 0;
  for (;;) {
    const open = line.indexOf("`", from);
    if (open < 0) break;
    const close = line.indexOf("`", open + 1);
    if (close < 0) break;
    if (close > open + 1 && !inLink(open)) code.push([open, close + 1]);
    from = close + 1;
  }
  const skip = (i: number) => within(code, i) || inLink(i);

  // One byte per character position. Each style has disjoint spans,
  // so applying all the spans takes at most one pass per style.
  const BOLD = 1, ITALIC = 2, STRIKE = 4, CODE = 8, HIDDEN = 16;
  const flags = new Uint8Array(line.length);
  for (const [open, past] of code) {
    flags[open] = flags[past - 1] = HIDDEN;
    flags.fill(CODE, open + 1, past - 1);
  }
  for (const [mark, style] of [["*", BOLD], ["_", ITALIC], ["~", STRIKE]] as const) {
    const exhausted = [false, false, false];
    let at = 0;
    for (;;) {
      const open = findOpening(line, at, mark, skip);
      if (open === undefined) break;
      // Doubled, as other apps write them.
      const width = line.startsWith(mark, open + 1) ? 2 : 1;
      const inner = open + width;
      const close = exhausted[width] ? undefined : findClosing(line, inner, mark, width, skip);
      if (close === undefined) {
        exhausted[width] = true;
        at = inner;
        continue;
      }
      flags.fill(HIDDEN, open, inner);
      flags.fill(HIDDEN, close, close + width);
      for (let i = inner; i < close; i++) flags[i] |= style;
      at = close + width;
    }
  }

  // Walk links in order. Slice whole runs instead of rescanning every
  // style and every link for each character in the line.
  const runs: { text: string; style: Style }[] = [];
  let next = nextRange(links, start);
  for (let i = 0; i < line.length;) {
    if (flags[i] & HIDDEN) {
      i++;
      continue;
    }
    while (next < links.length && links[next][1] <= start + i) next++;
    const link = next < links.length && links[next][0] <= start + i ? next : -1;
    const stop = next === links.length ? line.length : links[next][link < 0 ? 0 : 1] - start;
    const bits = flags[i];
    const first = i++;
    while (i < stop && i < line.length && flags[i] === bits) i++;
    const style = { bold: !!(bits & BOLD), italic: !!(bits & ITALIC), strike: !!(bits & STRIKE), code: !!(bits & CODE), link };
    const last = runs[runs.length - 1];
    if (last && sameStyle(last.style, style)) last.text += line.slice(first, i);
    else runs.push({ text: line.slice(first, i), style });
  }

  // Links round the runs in them; the marks round each run.
  const out: ReactNode[] = [];
  let n = 0;
  while (n < runs.length) {
    const link = runs[n].style.link;
    if (link < 0) {
      out.push(...styled(runs[n].text, runs[n].style, `${n}`, options));
      n += 1;
      continue;
    }
    const inside: ReactNode[] = [];
    let m = n;
    while (m < runs.length && runs[m].style.link === link) {
      inside.push(...styled(runs[m].text, runs[m].style, `${m}`, options));
      m += 1;
    }
    const [s, e] = links[link];
    out.push(
      <a
        key={`link-${n}`}
        href={linkTarget(body.slice(s, e))}
        target="_blank"
        rel="noopener noreferrer nofollow"
        className="break-all text-blue underline-offset-2 hover:underline"
      >
        {inside}
      </a>,
    );
    n = m;
  }
  return out;
}

function sameStyle(a: Style, b: Style): boolean {
  return a.bold === b.bold && a.italic === b.italic && a.strike === b.strike && a.code === b.code && a.link === b.link;
}

function styled(text: string, style: Style, key: string, options: Options): ReactNode[] {
  let nodes: ReactNode[] = style.code
    ? [
        <code key={key} className="rounded border border-line bg-blue-tint px-1 font-mono text-[13px]">
          {text}
        </code>,
      ]
    : style.link >= 0
      ? [text]
      : mentions(text, options, key);
  if (style.strike) nodes = [<s key={`${key}s`}>{nodes}</s>];
  if (style.italic) nodes = [<em key={`${key}i`}>{nodes}</em>];
  if (style.bold) nodes = [<strong key={`${key}b`}>{nodes}</strong>];
  return nodes;
}

/** Splits out "@Name" for anyone in `people`, longest names first, and
 * @channel, @here and @everyone. */
function mentions(text: string, options: Options, key: string): ReactNode[] {
  const { people, me, onMention } = options;
  if (options.images?.size && text.includes(":")) {
    const pieces = text.split(/(:[a-z0-9_]{2,24}:)/g);
    if (pieces.length > 1) return pieces.flatMap<ReactNode>((part, i) => {
      const src = options.images?.get(part);
      return src ? [<img key={key+"-emoji-"+i} alt={part} title={part} className="inline-block size-[1.4em] align-middle" src={src}/>]
        : mentions(part, {...options, images:undefined}, key+"-"+i);
    });
  }
  if (!text.includes("@")) return [text];
  const names = people.map((p) => ({ ...p, folded: p.name.toLowerCase() })).sort((a, b) => b.name.length - a.name.length);
  const out: ReactNode[] = [];
  let plain = "";
  let i = 0;
  let n = 0;
  while (i < text.length) {
    if (text[i] === "@" && !/[\p{Alphabetic}\p{N}_]/u.test(charBefore(text, i) ?? "")) {
      const rest = text.slice(i + 1);
      const found = names.find((p) => {
        if (rest.slice(0, p.name.length).toLowerCase() !== p.folded) return false;
        const after = charAt(rest, p.name.length);
        return after === undefined || !/[\p{Alphabetic}\p{N}_]/u.test(after);
      });
      const broadcast = !found && /^(channel|here|everyone)\b/i.exec(rest);
      if (found || broadcast) {
        if (plain) out.push(plain);
        plain = "";
        const length = found ? found.name.length : (broadcast as RegExpExecArray)[0].length;
        const you = !!found && found.id === me;
        const look = `rounded px-0.5 font-semibold ${you ? "bg-amber-100 text-amber-950" : "bg-blue-wash text-blue-deep"}`;
        // A button only where clicking it does something: a person, where
        // their card can open.
        out.push(
          found && onMention ? (
            <button key={`${key}-m${n++}`} type="button" onClick={() => onMention(found.id)} className={`cursor-pointer ${look}`}>
              {text.slice(i, i + 1 + length)}
            </button>
          ) : (
            <span key={`${key}-m${n++}`} className={look}>
              {text.slice(i, i + 1 + length)}
            </span>
          ),
        );
        i += 1 + length;
        continue;
      }
    }
    plain += text[i];
    i += 1;
  }
  if (plain) out.push(plain);
  return out;
}

/** Whether a message is only a few emoji, shown big. */
export function onlyEmoji(body: string): boolean {
  const text = body.trim();
  if (!text || text.length > 24) return false;
  const emoji = text.match(/\p{Extended_Pictographic}(️|‍\p{Extended_Pictographic}|\p{Emoji_Modifier})*/gu) ?? [];
  const rest = text.replace(/\p{Extended_Pictographic}|️|‍|\p{Emoji_Modifier}|\s/gu, "");
  return rest === "" && emoji.length > 0 && emoji.length <= 3;
}

/** A message's text as it's shown, its marks hidden, quotes and lists as
 * "▎ " and "• ", one line each: as notifications show it (the desktop's
 * `format(body).text`). */
export function formattedText(body: string): string {
  const lines: string[] = [];
  const textOf = (node: ReactNode): string => {
    if (node === null || node === undefined || typeof node === "boolean") return "";
    if (typeof node === "string" || typeof node === "number") return String(node);
    if (Array.isArray(node)) return node.map(textOf).join("");
    const element = node as { props?: { children?: ReactNode } };
    return textOf(element.props?.children);
  };
  const walk = (node: ReactNode, prefix: string) => {
    if (Array.isArray(node)) return node.forEach((child) => walk(child, prefix));
    const element = node as { type?: unknown; props?: { children?: ReactNode } };
    if (element?.type === "blockquote") return walk(element.props?.children, "▎ ");
    if (element?.type === "ul") return walk(element.props?.children, "• ");
    if (element?.type === "pre") return void lines.push(...textOf(element.props?.children).split("\n"));
    lines.push(prefix + textOf(node));
  };
  walk(formatBody(body, { people: [] }), "");
  return lines.join("\n");
}
