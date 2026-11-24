// What the chat and the server say over the live connection. Mirrors
// crates/protocol/src/lib.rs (ClientMsg, ServerMsg and the types they
// carry). Keep the two in step.
import type { GuestAccess, Role } from "#/lib/types";

/** How often typing is said again while it goes on (TYPING_EVERY_MS). */
export const TYPING_EVERY_MS = 3000;
/** How long someone shows as typing after they last said so (TYPING_FOR_MS). */
export const TYPING_FOR_MS = 6000;
/** The longest message (MAX_BODY_CHARS). */
export const MAX_BODY_CHARS = 4000;
/** The longest topic (MAX_TOPIC_CHARS). */
export const MAX_TOPIC_CHARS = 250;
/** The most people in a direct message, you included (MAX_DIRECT_PEOPLE). */
export const MAX_DIRECT_PEOPLE = 9;
/** The longest channel name (MAX_CHANNEL_NAME_CHARS). */
export const MAX_CHANNEL_NAME_CHARS = 40;
/** Sent as text to check the connection works, and what comes back (PING, PONG). */
export const PING = "ping";
export const PONG = "pong";
/** The longest name (MAX_NAME_CHARS). */
export const MAX_NAME_CHARS = 32;
/** The longest status (MAX_STATUS_CHARS). */
export const MAX_STATUS_CHARS = 100;
/** The longest bio (MAX_BIO_CHARS). */
export const MAX_BIO_CHARS = 500;
/** The most unread messages counted in a channel (MAX_UNREAD_COUNTED). */
export const MAX_UNREAD_COUNTED = 100;
/** How far ahead notifications can be paused (MAX_PAUSE_MS). */
export const MAX_PAUSE_MS = 7 * 24 * 60 * 60 * 1000;
/** How far ahead a status can end (MAX_STATUS_MS). */
export const MAX_STATUS_MS = 366 * 24 * 60 * 60 * 1000;
/** Mentioning everyone at once: an id, and the name typed after @ (BROADCASTS). */
export const BROADCASTS: { id: string; name: string }[] = [
  { id: "!channel", name: "channel" },
  { id: "!everyone", name: "everyone" },
  { id: "!here", name: "here" },
];
/** The kinds of agent, by id, and what they're called (AGENT_RUNTIMES). */
export const AGENT_RUNTIMES: [string, string][] = [
  ["claude-code", "Claude Code"],
  ["codex", "Codex"],
  ["opencode", "OpenCode"],
  ["gemini", "Gemini CLI"],
  ["goose", "Goose"],
];

export type ChannelKind = "public" | "private" | "direct";

export interface Channel {
  id: string;
  kind: ChannelKind;
  name: string;
  member_ids: string[];
  // Left out when empty or false.
  topic?: string;
  archived?: boolean;
  created_by?: string;
  group?: boolean;
  /** Shared with other organizations' workspaces (docs/connect.md): their
   * names. */
  shared_with?: string[];
  /** Its pages, as tabs beside its messages (docs/pages.md). */
  pages?: PageTab[];
}

/** A page, as a channel's tab. */
export interface PageTab {
  id: string;
  title: string;
  version: number;
  created_by: string;
  updated_by: string;
  updated_at_ms: number;
  /** Published at a public address: its id, and the version it shows. */
  published?: { id: string; version: number };
}

/** Where to see a page now: a path on this site (or with PAGES_URL, an
 * address on pages' own site), which works for an hour without signing in,
 * so a frame can load it. */
export interface PageOpen {
  url: string;
  version: number;
  expires_at_ms: number;
  /** Its public address, if it's published. */
  published_url?: string;
}

/** One of a page's values (docs/pages.md, live data). */
export interface PageDatum {
  key: string;
  value: unknown;
  updated_by: string;
  updated_at_ms: number;
}

/** A message of a page's channel, as a page reads it. */
export interface PageMessage {
  id: number;
  author_id: string;
  author: string;
  text: string;
  sent_at_ms: number;
  thread_of?: number;
}

/** What a page reads of its channel, if it may. */
export interface PageChannel {
  readable: boolean;
  why_not?: string;
  messages: PageMessage[];
}

/** One thing a page asks of the vault, in its yaklet.json. */
export interface PageAsk {
  secret: string;
  url: string;
  methods: string[];
  /** Where its secret goes: a header (after `prefix`), or a query parameter. */
  header?: string;
  prefix?: string;
  query?: string;
}

/** What a page asks of the vault, and whether it's allowed. */
export interface PageAsks {
  asks: PageAsk[];
  problems?: string[];
  allowed: boolean;
  allowed_by?: string;
  allowed_at_ms?: number;
  allowed_version?: number;
  /** The version these asks are of: what Allow allows. */
  version: number;
}

/** One of a page's versions that's kept. */
export interface PageVersion {
  version: number;
  made_by: string;
  made_at_ms: number;
  note?: string;
  files: number;
  bytes: number;
}

/** A heading in someone's sidebar, with the channels and direct messages
 * they've put under it. */
export interface Label {
  id: string;
  name: string;
  // Left out when empty or false.
  channel_ids?: string[];
  collapsed?: boolean;
}

/** One change to someone's labels (see changeLabels in chat.ts, and the
 * protocol's change_labels, which it follows). */
export type LabelChange =
  | { op: "create"; label_id: string; name: string; channel_id?: string }
  | { op: "rename"; label_id: string; name: string }
  | { op: "delete"; label_id: string }
  | { op: "move"; channel_id: string; label_id?: string }
  | { op: "fold"; label_id: string; collapsed: boolean };

export const MAX_LABELS = 50;
export const MAX_LABEL_CHARS = 40;

export interface ImageInfo {
  id: string;
  name: string;
  content_type: string;
  size: number;
  width: number;
  height: number;
}

export interface FileInfo {
  id: string;
  name: string;
  content_type: string;
  size: number;
  preview?: ImageInfo;
}

export interface LinkPreview {
  url: string;
  site?: string;
  title?: string;
  description?: string;
  image?: ImageInfo;
}

export interface Reaction {
  emoji: string;
  user_ids: string[];
}

export interface Replies {
  count: number;
  newest_id: number;
  newest_at_ms: number;
  user_ids: string[];
}

export type WorkState = "working" | "done" | "stopped" | "failed";
export type StepStatus = "running" | "done" | "failed";

export interface Work {
  state: WorkState;
  steps?: { title: string; status: StepStatus }[];
  asking?: string;
  note?: string;
}

export interface Message {
  id: number;
  channel_id: string;
  author_id: string;
  author: string;
  body: string;
  sent_at_ms: number;
  images?: ImageInfo[];
  files?: FileInfo[];
  previews?: LinkPreview[];
  reactions?: Reaction[];
  client_id?: string;
  mentions?: string[];
  edited_at_ms?: number;
  parent_id?: number;
  replies?: Replies;
  thread_people?: string[];
  pinned_by?: string;
  work?: Work;
}

export interface Status {
  emoji: string;
  /** Left out when there's only the emoji. */
  text?: string;
  until_ms?: number;
}

export interface Agent {
  owner_id: string;
  runtime: string;
  model?: string;
}

export interface Person {
  user_id: string;
  name: string;
  bio?: string;
  picture?: ImageInfo;
  role?: Role;
  removed?: boolean;
  status?: Status;
  agent?: Agent;
  guest?: GuestAccess;
  /** For an app's bot: who added it. */
  app?: { added_by: string };
  /** For someone in another organization's workspace, met in a shared
   * channel: its name. */
  external?: string;
}

/** A link inviting another organization to a shared channel. */
export interface ShareInvite {
  share_id: string;
  link: string;
}

/** A channel shared with other organizations, as owners and admins see it. */
export interface Shared {
  share_id: string;
  channel_id: string;
  hub: string;
  orgs: string[];
  made_here?: boolean;
  live?: boolean;
  unsent?: number;
}

export interface Unread {
  channel_id: string;
  messages: number;
  mentions: number;
  newest: number;
  after: number;
}

export type ClientMsg =
  | {
      type: "send";
      channel_id: string;
      body: string;
      image_ids?: string[];
      file_ids?: string[];
      client_id?: string;
      parent_id?: number;
    }
  | { type: "load_thread"; channel_id: string; parent_id: number; request?: string }
  | { type: "typing"; channel_id: string; parent_id?: number }
  | {
      type: "load_history";
      channel_id: string;
      before?: number;
      after?: number;
      around?: number;
      request?: string;
    }
  | { type: "search"; query: string; before?: number; request?: string }
  | { type: "react"; channel_id: string; message_id: number; emoji: string; on: boolean }
  | { type: "read"; channel_id: string; message_id: number }
  | { type: "edit"; channel_id: string; message_id: number; body: string }
  | { type: "delete"; channel_id: string; message_id: number }
  | { type: "pin"; channel_id: string; message_id: number; pinned: boolean }
  | { type: "load_pins"; channel_id: string }
  | { type: "save"; channel_id: string; message_id: number; saved: boolean }
  | { type: "load_saved" }
  | { type: "mute"; channel_id: string; muted: boolean }
  | { type: "close"; channel_id: string; closed: boolean }
  | { type: "change_labels"; change: LabelChange; request?: string }
  | { type: "pause"; until_ms?: number };

/** Which AI features a workspace has on: each, unless it says otherwise. */
export interface AiFeatures {
  agents?: boolean;
  voice?: boolean;
}

/** Which web tools the workspace's agents have (see Integrations). */
export interface WebToolSet {
  search?: boolean;
  pages?: boolean;
}

export type ServerMsg =
  | { type: "page_data"; channel_id: string; page_id: string; key: string; value: unknown; updated_by: string; updated_at_ms: number }
  | {
      type: "hello";
      user_id: string;
      channels: Channel[];
      people: Person[];
      unread?: Unread[];
      search?: boolean;
      online?: string[];
      members_can_invite?: boolean;
      left?: string[];
      muted?: string[];
      closed?: string[];
      labels?: Label[];
      web_tools?: WebToolSet;
      ai?: AiFeatures;
      paused_until?: number;
      saved?: number[];
    }
  | { type: "pinned"; channel_id: string; message_id: number; pinned_by?: string }
  | { type: "pins"; channel_id: string; messages: Message[] }
  | { type: "saved"; channel_id: string; message_id: number; saved: boolean }
  | { type: "saved_messages"; messages: Message[] }
  | { type: "muted"; channel_id: string; muted: boolean }
  | { type: "closed"; channel_id: string; closed: boolean }
  | { type: "web_tools"; tools: WebToolSet }
  | { type: "ai"; features: AiFeatures }
  | { type: "labels"; labels: Label[]; request?: string }
  | { type: "paused"; until_ms?: number }
  | { type: "joined"; channel_id: string; joined: boolean }
  | { type: "settings"; members_can_invite: boolean; primary_owner_id?: string }
  | { type: "vault"; secrets: unknown[] }
  | { type: "presence"; user_id: string; online: boolean }
  | { type: "typing"; channel_id: string; parent_id?: number; user_id: string }
  | {
      type: "history";
      channel_id: string;
      messages: Message[];
      before?: number;
      after?: number;
      around?: number;
      more: boolean;
      newer: boolean;
      request?: string;
    }
  | { type: "thread"; channel_id: string; parent: Message; replies: Message[]; request?: string }
  | { type: "replies"; channel_id: string; message_id: number; replies?: Replies }
  | {
      type: "search_results";
      query: string;
      before?: number;
      messages: Message[];
      more: boolean;
      request?: string;
    }
  | ({ type: "message" } & Message)
  | ({ type: "channel" } & Channel)
  | { type: "channel_gone"; channel_id: string }
  | ({ type: "person" } & Person)
  | { type: "previews"; channel_id: string; message_id: number; previews: LinkPreview[] }
  | { type: "reactions"; channel_id: string; message_id: number; reactions: Reaction[] }
  | { type: "read"; channel_id: string; message_id: number; unread?: Unread }
  | ({ type: "edited" } & Message)
  | { type: "deleted"; channel_id: string; message_id: number }
  | { type: "error"; client_id?: string; message: string };

/** Whether everyone in the workspace can see a channel, or `userId` is in it (visible_to). */
export function visibleTo(channel: Channel, userId: string): boolean {
  return channel.kind === "public" || channel.member_ids.includes(userId);
}

/** The workspace's #general, which everyone stays in (is_general). */
export function isGeneral(channel: Channel): boolean {
  return channel.kind === "public" && channel.name === "general";
}

/** Whether someone may rename a channel, archive it and take people out:
 * whoever made it, and owners and admins. Not #general, nor a direct
 * message (may_manage). */
export function mayManage(channel: Channel, userId: string, role: Role | undefined): boolean {
  return channel.kind !== "direct" && !isGeneral(channel) && (channel.created_by === userId || managesPeople(role));
}

/** Owners and admins (Role::manages_people). */
export function managesPeople(role: Role | undefined): boolean {
  return role === "owner" || role === "admin";
}

/** A character that shows as nothing, or turns text around (is_invisible). */
function isInvisible(c: string): boolean {
  const code = c.codePointAt(0) ?? 0;
  return (
    code === 0xad || code === 0x61c || code === 0x115f || code === 0x1160 || code === 0x180e ||
    (code >= 0x200b && code <= 0x200c) || (code >= 0x200e && code <= 0x200f) ||
    (code >= 0x202a && code <= 0x202e) || (code >= 0x2060 && code <= 0x206f) ||
    code === 0x3164 || code === 0xfeff || code === 0xffa0 || (code >= 0xfff0 && code <= 0xfffb)
  );
}

/** Text without control or invisible characters, line breaks and tabs as
 * spaces (visible). */
export function visible(text: string): string {
  let kept = "";
  for (const c of text) {
    if (c === "\n" || c === "\r" || c === "\t") kept += " ";
    else if (!/\p{Cc}/u.test(c) && !isInvisible(c)) kept += c;
  }
  return kept;
}

/** A topic as the server tidies it: one line, trimmed. Undefined if it's
 * then too long (tidy_topic). */
export function tidyTopic(typed: string): string | undefined {
  const topic = visible(typed).replace(/\s/gu, " ").split(" ").filter(Boolean).join(" ");
  return [...topic].length <= MAX_TOPIC_CHARS ? topic : undefined;
}

/** A bio as the server tidies it, or undefined if it's too long (tidy_bio). */
export function tidyBio(typed: string): string | undefined {
  let kept = "";
  for (const c of typed) {
    if (c === "\n") kept += "\n";
    else if (c === "\t") kept += " ";
    else if (!/\p{Cc}/u.test(c) && !isInvisible(c)) kept += c;
  }
  const bio = kept.split("\n").map((line) => line.trimEnd()).join("\n").trim();
  return [...bio].length <= MAX_BIO_CHARS ? bio : undefined;
}

/** A status's words as the server tidies them (tidy_status). */
export function tidyStatusText(typed: string): string {
  return visible(typed).split(/\s+/u).filter(Boolean).join(" ").replace(/^‍+|‍+$/gu, "").trim();
}

/** A search as typed: words, "phrases", in:#channel, in:@person and
 * from:person (SearchQuery, parse_search). */
export interface SearchQuery {
  words: string[];
  phrases: string[];
  channel?: string;
  with?: string;
  from?: string;
}

export function parseSearch(typed: string): SearchQuery {
  const hasWord = (text: string) => /[\p{Alphabetic}\p{N}]/u.test(text);
  const query: SearchQuery = { words: [], phrases: [] };
  let rest = typed;
  for (;;) {
    rest = rest.trimStart();
    if (!rest) break;
    if (rest.startsWith('"')) {
      const quoted = rest.slice(1);
      const end = quoted.includes('"') ? quoted.indexOf('"') : quoted.length;
      const phrase = quoted.slice(0, end).split(/\s+/u).filter(Boolean);
      if (hasWord(phrase.join(""))) query.phrases.push(phrase.join(" "));
      rest = quoted.slice(end + 1);
      continue;
    }
    const space = rest.search(/\s/u);
    const end = space < 0 ? rest.length : space;
    const token = rest.slice(0, end);
    rest = rest.slice(end);
    const lower = token.toLowerCase();
    if (lower.startsWith("in:")) {
      const value = token.slice(3);
      if (value.startsWith("@")) {
        if (value.length > 1) query.with = value.slice(1);
      } else {
        const name = value.replace(/^#+/, "");
        if (name) query.channel = name.toLowerCase();
      }
    } else if (lower.startsWith("from:")) {
      const person = token.slice(5).replace(/^@+/, "");
      if (person) query.from = person;
    } else if (hasWord(token)) {
      query.words.push(token);
    }
  }
  return query;
}

/** Whether a search asks for nothing, so finds nothing. */
export function searchIsEmpty(query: SearchQuery): boolean {
  return !query.words.length && !query.phrases.length && !query.channel && !query.with && !query.from;
}

/** A Latin letter without its accent, as the server's search folds them. */
function unaccented(c: string): string {
  const LATIN_1 = "AAAAAAACEEEEIIIIDNOOOOOxOUUUUYTsaaaaaaaceeeeiiiidnooooo/ouuuuyty";
  const EXTENDED_A = "AaAaAaCcCcCcCcDdDdEeEeEeEeEeGgGgGgGgHhHhIiIiIiIiIiJjJjKkkLlLlLlLlLlNnNnNnnNnOoOoOoOoRrRrRrSsSsSsSsTtTtTtUuUuUuUuUuUuWwYyYZzZzZzs";
  const code = c.codePointAt(0) ?? 0;
  const plain =
    code >= 0xc0 && code <= 0xff ? LATIN_1[code - 0xc0] : code >= 0x100 && code <= 0x17f ? EXTENDED_A[code - 0x100] : undefined;
  const letter = /\p{Alphabetic}/u;
  return plain && letter.test(plain) && letter.test(c) ? plain : c;
}

/** Where `text` has what `query` looks for, to light up: each word that
 * starts with one of its words, in any case and ignoring accents, to the
 * end of that word. As [start, end) in UTF-16 units (search_matches). */
export function searchMatches(text: string, query: SearchQuery): [number, number][] {
  const alnum = /[\p{Alphabetic}\p{N}]/u;
  const terms = [...query.words, ...query.phrases]
    .flatMap((words) => words.split(/\s+/u))
    .map((word) => word.replace(/^[^\p{Alphabetic}\p{N}]+|[^\p{Alphabetic}\p{N}]+$/gu, ""))
    .filter(Boolean);
  const found: [number, number][] = [];
  const chars = [...text];
  const offsets: number[] = [];
  let offset = 0;
  for (const c of chars) {
    offsets.push(offset);
    offset += c.length;
  }
  offsets.push(offset);
  const fold = (c: string) => unaccented(c).toLowerCase();
  for (let i = 0; i < chars.length; i++) {
    const startsWord = alnum.test(chars[i]) && !(i > 0 && alnum.test(chars[i - 1]));
    if (!startsWord || (found.length && found[found.length - 1][1] > offsets[i])) continue;
    let longest = -1;
    for (const term of terms) {
      const wanted = [...term];
      if (wanted.length > chars.length - i) continue;
      if (wanted.every((w, k) => fold(chars[i + k]) === fold(w))) longest = Math.max(longest, wanted.length);
    }
    if (longest < 0) continue;
    let end = i + longest;
    while (end < chars.length && alnum.test(chars[end])) end++;
    found.push([offsets[i], offsets[end]]);
  }
  return found;
}

/** What a kind of agent is called (runtime_name). */
export function runtimeName(id: string): string {
  return AGENT_RUNTIMES.find(([known]) => known === id)?.[1] ?? "An agent";
}

/** A channel name as the server tidies it, or why it can't be one (channel_name). */
export function channelName(typed: string): string | { problem: string } {
  let name = "";
  for (const letter of typed.trim().replace(/^#+/, "")) {
    // As Rust's is_alphanumeric: letters, the marks that count as letters
    // (vowel signs in Hindi or Thai), and numbers.
    if (/[\p{Alphabetic}\p{N}]/u.test(letter)) name += letter.toLowerCase();
    else if (name && !name.endsWith("-")) name += "-";
  }
  name = [...name.replace(/-+$/, "")].slice(0, MAX_CHANNEL_NAME_CHARS).join("").replace(/-+$/, "");
  return name || { problem: "A channel name needs at least one letter or number." };
}
