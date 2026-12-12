// Emoji by name, and people by name, as the desktop app has them
// (crates/app/src/emoji.rs, emoji_picker.rs and mention.rs): `:tada:`
// becomes 🎉 as it's typed, `:ta` and `@an` suggest, and the picker offers
// the same emoji in the same order. The list itself is the app's, written
// out by `cargo run -p yaklet --example emoji_data`, and loaded only once
// it's wanted.
import { MAX_NAME_CHARS } from "#/lib/protocol";

export interface Emoji {
  glyph: string;
  name: string;
  codes: string[];
  group: number;
}

export interface EmojiData {
  groups: { glyph: string; name: string }[];
  emoji: Emoji[];
  byCode: Map<string, Emoji>;
}

/** Most suggestions shown at once (MAX_SUGGESTIONS). */
export const MAX_SUGGESTIONS = 8;

/** What the picker offers first, before any have been used here. */
const STARTING_EMOJI = ["👍", "❤️", "😂", "🎉", "👀", "🙏", "🔥", "✅"];
const RECENT_KEY = "yaklet:emoji-recent";
const MOST_RECENT = 16;

let loading: Promise<EmojiData> | undefined;
let loaded: EmojiData | undefined;

/** The emoji, loaded the first time they're asked for. */
export function loadEmoji(): Promise<EmojiData> {
  loading ??= import("./emoji-data.json").then((module) => {
    const raw = (module.default ?? module) as {
      groups: [string, string][];
      emoji: [string, string, string, number][];
    };
    const emoji = raw.emoji.map(([glyph, name, codes, group]) => ({
      glyph,
      name,
      codes: codes ? codes.split(" ") : [],
      group,
    }));
    const byCode = new Map<string, Emoji>();
    for (const one of emoji) for (const code of one.codes) if (!byCode.has(code)) byCode.set(code, one);
    loaded = {
      groups: raw.groups.map(([glyph, name]) => ({ glyph, name })),
      emoji,
      byCode,
    };
    return loaded;
  }).catch((error) => {
    loading = undefined;
    throw error;
  });
  return loading;
}

/** The emoji if they've loaded already, for typing, which can't wait. */
export function emojiNow(): EmojiData | undefined {
  return loaded;
}

/** Every emoji whose shortcode or name starts with `query`, then those
 * that contain it, ignoring case: "thumbs up", "thumbsup" and "+1" all
 * find 👍. */
export function searchEmoji(data: EmojiData, query: string): Emoji[] {
  const wanted = query.trim().toLowerCase().replaceAll(" ", "_");
  if (!wanted) return [];
  const starting: Emoji[] = [];
  const containing: Emoji[] = [];
  for (const one of data.emoji) {
    const name = one.name.toLowerCase().replaceAll(" ", "_");
    if (one.codes.some((code) => code.startsWith(wanted)) || name.startsWith(wanted)) starting.push(one);
    else if (one.codes.some((code) => code.includes(wanted)) || name.includes(wanted)) containing.push(one);
  }
  return [...starting, ...containing];
}

/** A `:name` being typed just before `cursor`: from a `:` at the start of
 * a word, at least two letters long. */
export function typingName(text: string, cursor: number): { start: number; name: string } | undefined {
  const before = text.slice(0, cursor);
  const colon = before.lastIndexOf(":");
  if (colon < 0) return undefined;
  const name = before.slice(colon + 1);
  const startsWord = colon === 0 || /\s/u.test(before[colon - 1]);
  const plausible = name.length >= 2 && /^[A-Za-z0-9_+-]+$/.test(name);
  return startsWord && plausible ? { start: colon, name } : undefined;
}

/** A complete `:name:` just before `cursor` that names an emoji. */
export function typedShortcode(data: EmojiData, text: string, cursor: number): { start: number; emoji: Emoji } | undefined {
  const before = text.slice(0, cursor);
  if (!before.endsWith(":")) return undefined;
  const typing = typingName(before.slice(0, -1), cursor - 1);
  if (!typing) return undefined;
  const emoji = data.byCode.get(typing.name.toLowerCase());
  return emoji ? { start: typing.start, emoji } : undefined;
}

/** A name being typed just before `cursor`, from an `@` at the start of a
 * word: what follows it may be nothing yet, and may have spaces, as names
 * do. */
export function typingMention(text: string, cursor: number): { start: number; typed: string } | undefined {
  const before = text.slice(0, cursor);
  const at = before.lastIndexOf("@");
  if (at < 0) return undefined;
  const typed = before.slice(at + 1);
  const startsWord = at === 0 || !/[\p{Alphabetic}\p{N}_]/u.test(before[at - 1]);
  const plausible = [...typed].length <= MAX_NAME_CHARS && !/^\s/u.test(typed) && !/[\n\r\t]/.test(typed);
  return startsWord && plausible ? { start: at, typed } : undefined;
}

/** Of `people`, those whose name starts with `typed`, then those with a
 * later word that does, ignoring case, each lot in order of name. */
export function mentionSuggestions<T extends { name: string }>(typed: string, people: T[]): T[] {
  const lower = typed.toLowerCase();
  const found: [boolean, string, T][] = [];
  for (const person of people) {
    const name = person.name.toLowerCase();
    if (name.startsWith(lower)) found.push([true, name, person]);
    else if (name.split(/\s+/).slice(1).some((word) => word.startsWith(lower))) found.push([false, name, person]);
  }
  found.sort((a, b) => Number(b[0]) - Number(a[0]) || (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : 0));
  return found.slice(0, MAX_SUGGESTIONS).map(([, , person]) => person);
}

/** The emoji used lately here, newest first. */
export function recentEmoji(): string[] {
  try {
    const kept = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "null") as unknown;
    if (Array.isArray(kept) && kept.every((one) => typeof one === "string")) return kept;
  } catch {
    // Nothing kept, or storage isn't available here.
  }
  return STARTING_EMOJI;
}

/** Notes an emoji as just used. */
export function usedEmoji(glyph: string) {
  const recent = [glyph, ...recentEmoji().filter((one) => one !== glyph)].slice(0, MOST_RECENT);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(recent));
  } catch {
    // Not remembered: no great loss.
  }
}
