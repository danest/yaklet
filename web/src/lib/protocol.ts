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
}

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
  text: string;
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
  | { type: "pause"; until_ms?: number };

export type ServerMsg =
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
      paused_until?: number;
      saved?: number[];
    }
  | { type: "pinned"; channel_id: string; message_id: number; pinned_by?: string }
  | { type: "pins"; channel_id: string; messages: Message[] }
  | { type: "saved"; channel_id: string; message_id: number; saved: boolean }
  | { type: "saved_messages"; messages: Message[] }
  | { type: "muted"; channel_id: string; muted: boolean }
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
