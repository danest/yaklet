// How a message's text is shown: the marks people type in Slack, links and
// mentions, as the desktop app shows them (crates/app/src/format.rs). A
// message is kept as typed; this is only how it's drawn.
import type { ReactNode } from "react";

/** Someone a message can mention. */
export interface Mentionable {
  id: string;
  name: string;
}

interface Options {
  /** Everyone who could be mentioned, to find "@Name" in the text. */
  people: Mentionable[];
  /** Your own id, so mentions of you stand out. */
  me?: string;
  /** Called when a mention is clicked. */
  onMention?: (userId: string) => void;
}

/** A message's body, formatted. */
export function formatBody(body: string, options: Options): ReactNode[] {
  const blocks: ReactNode[] = [];
  const lines = body.split("\n");
  let i = 0;
  let key = 0;
  while (i < lines.length) {
    const line = lines[i];
    // A block of code, between ``` lines (or ``` and text on one line).
    if (line.trimStart().startsWith("```")) {
      const code: string[] = [];
      const first = line.trimStart().slice(3);
      const closesHere = first.includes("```");
      if (closesHere) {
        code.push(first.slice(0, first.indexOf("```")));
        i += 1;
      } else {
        if (first) code.push(first);
        i += 1;
        while (i < lines.length && !lines[i].includes("```")) {
          code.push(lines[i]);
          i += 1;
        }
        if (i < lines.length) {
          const last = lines[i].slice(0, lines[i].indexOf("```"));
          if (last) code.push(last);
          i += 1;
        }
      }
      blocks.push(
        <pre
          key={key++}
          className="my-1 overflow-x-auto rounded-md border border-line bg-blue-tint px-2.5 py-1.5 font-mono text-[13px] whitespace-pre-wrap"
        >
          {code.join("\n")}
        </pre>,
      );
      continue;
    }
    // Quoted lines.
    if (/^>\s?/.test(line)) {
      const quoted: string[] = [];
      while (i < lines.length && /^>\s?/.test(lines[i])) {
        quoted.push(lines[i].replace(/^>\s?/, ""));
        i += 1;
      }
      blocks.push(
        <blockquote key={key++} className="my-0.5 border-l-[3px] border-line pl-2.5 text-ink-soft">
          {quoted.map((q, n) => (
            <div key={n}>{inline(q, options)}</div>
          ))}
        </blockquote>,
      );
      continue;
    }
    // A bulleted list.
    if (/^\s*[-*•]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*•]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*[-*•]\s+/, ""));
        i += 1;
      }
      blocks.push(
        <ul key={key++} className="my-0.5 list-disc pl-5">
          {items.map((item, n) => (
            <li key={n}>{inline(item, options)}</li>
          ))}
        </ul>,
      );
      continue;
    }
    blocks.push(
      <div key={key++} className="min-h-[1.45em] break-words whitespace-pre-wrap">
        {inline(line, options)}
      </div>,
    );
    i += 1;
  }
  return blocks;
}

/** Whether a message is only a few emoji, shown big. */
export function onlyEmoji(body: string): boolean {
  const text = body.trim();
  if (!text || text.length > 24) return false;
  const emoji = text.match(/\p{Extended_Pictographic}(️|‍\p{Extended_Pictographic}|\p{Emoji_Modifier})*/gu) ?? [];
  const rest = text.replace(/\p{Extended_Pictographic}|️|‍|\p{Emoji_Modifier}|\s/gu, "");
  return rest === "" && emoji.length > 0 && emoji.length <= 3;
}

// --- Inline: code, links and mentions first, as nothing's formatted inside
// them, then the marks around words.

type Piece = { kind: "text" | "code" | "link" | "mention"; text: string; target?: string };

const LINK = /\b(?:https?:\/\/|www\.)[^\s<>"']+/gi;

function inline(text: string, options: Options): ReactNode[] {
  const pieces = protect(text, options.people);
  const out: ReactNode[] = [];
  pieces.forEach((piece, n) => {
    if (piece.kind === "code") {
      out.push(
        <code key={n} className="rounded border border-line bg-blue-tint px-1 font-mono text-[13px]">
          {piece.text}
        </code>,
      );
    } else if (piece.kind === "link") {
      out.push(
        <a
          key={n}
          href={piece.target}
          target="_blank"
          rel="noopener noreferrer nofollow"
          className="break-all text-blue underline-offset-2 hover:underline"
        >
          {piece.text}
        </a>,
      );
    } else if (piece.kind === "mention") {
      const you = piece.target === options.me;
      out.push(
        <button
          key={n}
          type="button"
          onClick={() => piece.target && options.onMention?.(piece.target)}
          className={`cursor-pointer rounded px-0.5 font-semibold ${you ? "bg-[#fdf0c4] text-[#7a5300]" : "bg-blue-wash text-blue-deep"}`}
        >
          {piece.text}
        </button>,
      );
    } else {
      out.push(...marks(piece.text, `${n}-`));
    }
  });
  return out;
}

/** Splits out code spans, links and mentions, which aren't formatted inside. */
function protect(text: string, people: Mentionable[]): Piece[] {
  const pieces: Piece[] = [];
  // Inline code first: `…`.
  const parts = text.split(/(`[^`\n]+`)/);
  for (const part of parts) {
    if (part.length > 2 && part.startsWith("`") && part.endsWith("`")) {
      pieces.push({ kind: "code", text: part.slice(1, -1) });
      continue;
    }
    let last = 0;
    for (const match of part.matchAll(LINK)) {
      let url = match[0];
      // Punctuation ending a sentence isn't part of the address.
      const trimmed = url.replace(/[.,;:!?)\]]+$/, "");
      url = trimmed;
      const start = match.index ?? 0;
      if (start > last) pieces.push(...mentions(part.slice(last, start), people));
      const target = /^https?:/i.test(url) ? url : `https://${url}`;
      pieces.push({ kind: "link", text: url, target });
      last = start + url.length;
    }
    if (last < part.length) pieces.push(...mentions(part.slice(last), people));
  }
  return pieces;
}

/** Splits out "@Name" for anyone in `people`, longest names first. */
function mentions(text: string, people: Mentionable[]): Piece[] {
  if (!text.includes("@") || !people.length) return [{ kind: "text", text }];
  const names = [...people].sort((a, b) => b.name.length - a.name.length);
  const out: Piece[] = [];
  let plain = "";
  let i = 0;
  while (i < text.length) {
    if (text[i] === "@" && (i === 0 || !/[\p{L}\p{N}_]/u.test(text[i - 1]))) {
      const rest = text.slice(i + 1);
      const found = names.find((p) => {
        if (!rest.toLowerCase().startsWith(p.name.toLowerCase())) return false;
        const after = rest[p.name.length];
        return after === undefined || !/[\p{L}\p{N}_]/u.test(after);
      });
      const broadcast = !found && /^(channel|here|everyone)\b/i.exec(rest);
      if (found || broadcast) {
        if (plain) out.push({ kind: "text", text: plain });
        plain = "";
        const length = found ? found.name.length : (broadcast as RegExpExecArray)[0].length;
        out.push({ kind: "mention", text: text.slice(i, i + 1 + length), target: found?.id });
        i += 1 + length;
        continue;
      }
    }
    plain += text[i];
    i += 1;
  }
  if (plain) out.push({ kind: "text", text: plain });
  return out;
}

/** The marks round words: *bold*, **bold**, _italic_, ~struck~, ~~struck~~. */
const MARK = /(\*\*|~~|\*|_|~)(?=\S)([\s\S]*?\S)\1/g;

function marks(text: string, prefix: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let n = 0;
  for (const match of text.matchAll(MARK)) {
    const start = match.index ?? 0;
    const end = start + match[0].length;
    // A mark needs a space, punctuation or the line's edge outside it.
    const before = start === 0 ? "" : text[start - 1];
    const after = end >= text.length ? "" : text[end];
    const edge = (c: string) => c === "" || /[\s\p{P}]/u.test(c);
    if (!edge(before) || !edge(after) || /^[*_~]/.test(match[2])) continue;
    if (start > last) out.push(text.slice(last, start));
    const inner = marks(match[2], `${prefix}${n}-`);
    const key = `${prefix}${n++}`;
    const mark = match[1];
    if (mark === "*" || mark === "**") out.push(<strong key={key}>{inner}</strong>);
    else if (mark === "_") out.push(<em key={key}>{inner}</em>);
    else out.push(<s key={key}>{inner}</s>);
    last = end;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}
