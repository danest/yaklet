// The chat's state in the browser: one live connection to a workspace,
// through the web app's /api pass-through (src/worker.ts), and what the
// server has said over it. React reads it with useChat.
import { useSyncExternalStore } from "react";
import {
  TYPING_EVERY_MS,
  TYPING_FOR_MS,
} from "#/lib/protocol";
import type {
  Channel,
  ClientMsg,
  Message,
  Person,
  ServerMsg,
  Unread,
} from "#/lib/protocol";

export type Connection = "connecting" | "open" | "reconnecting" | "signed-out" | "removed";

/** A message sent and not yet back from the server. */
export interface Pending {
  client_id: string;
  channel_id: string;
  body: string;
  sent_at_ms: number;
  /** Why it couldn't be sent, if the server said. */
  failed?: string;
}

export interface ChatState {
  connection: Connection;
  me?: string;
  channels: Channel[];
  people: Record<string, Person>;
  online: Set<string>;
  unread: Record<string, Unread>;
  /** Public channels you've left. */
  left: Set<string>;
  muted: Set<string>;
  pausedUntil?: number;
  saved: Set<number>;
  membersCanInvite: boolean;
  /** Each channel's messages, oldest first, without thread replies. */
  messages: Record<string, Message[]>;
  /** Whether a channel has older messages than those loaded. */
  older: Record<string, boolean>;
  /** Channels whose messages are being loaded. */
  loading: Record<string, boolean>;
  pending: Pending[];
  /** Who's typing where: channel, then person, then until when. */
  typing: Record<string, Record<string, number>>;
  /** Something the server said went wrong, to show once. */
  notice?: string;
}

const EMPTY: ChatState = {
  connection: "connecting",
  channels: [],
  people: {},
  online: new Set(),
  unread: {},
  left: new Set(),
  muted: new Set(),
  saved: new Set(),
  membersCanInvite: false,
  messages: {},
  older: {},
  loading: {},
  pending: [],
  typing: {},
};

/** The shortest and longest waits before connecting again. */
const RETRY_FIRST_MS = 1000;
const RETRY_MOST_MS = 30_000;

export class Chat {
  readonly workspaceId: string;
  private state: ChatState = EMPTY;
  private listeners = new Set<() => void>();
  private socket?: WebSocket;
  private retryMs = RETRY_FIRST_MS;
  private retryTimer?: ReturnType<typeof setTimeout>;
  private closed = false;
  private sends = 0;
  private typingSaid: Record<string, number> = {};
  private readSaid: Record<string, number> = {};
  /** The channel open on screen, read as messages come while it's seen. */
  private opened?: string;

  constructor(workspaceId: string) {
    this.workspaceId = workspaceId;
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  get = () => this.state;

  private set(change: Partial<ChatState>) {
    this.state = { ...this.state, ...change };
    for (const listener of this.listeners) listener();
  }

  // --- The connection ---

  connect() {
    this.closed = false;
    const scheme = location.protocol === "https:" ? "wss" : "ws";
    const socket = new WebSocket(
      `${scheme}://${location.host}/api/workspaces/${encodeURIComponent(this.workspaceId)}/ws`,
    );
    this.socket = socket;
    socket.onmessage = (event) => {
      try {
        this.hear(JSON.parse(event.data) as ServerMsg);
      } catch (error) {
        console.error("couldn't read what the server said", error);
      }
    };
    socket.onclose = () => {
      if (this.socket !== socket || this.closed) return;
      this.set({ connection: "reconnecting" });
      void this.retry();
    };
  }

  /** Closes the connection for good, as the page is left. */
  close() {
    this.closed = true;
    clearTimeout(this.retryTimer);
    this.socket?.close();
  }

  /** Waits, then connects again, unless signed out or removed meanwhile. */
  private async retry() {
    // A refused connection doesn't say why in a browser: ask.
    try {
      const answer = await fetch(`/api/workspaces/${encodeURIComponent(this.workspaceId)}/channels`);
      if (answer.status === 401) return this.set({ connection: "signed-out" });
      if (answer.status === 404) return this.set({ connection: "removed" });
    } catch {
      // Offline: try again later.
    }
    clearTimeout(this.retryTimer);
    this.retryTimer = setTimeout(() => this.connect(), this.retryMs);
    this.retryMs = Math.min(this.retryMs * 2, RETRY_MOST_MS);
  }

  private say(msg: ClientMsg): boolean {
    if (this.socket?.readyState !== WebSocket.OPEN) return false;
    this.socket.send(JSON.stringify(msg));
    return true;
  }

  // --- What the server says ---

  private hear(msg: ServerMsg) {
    const s = this.state;
    switch (msg.type) {
      case "hello": {
        this.retryMs = RETRY_FIRST_MS;
        const people: Record<string, Person> = {};
        for (const person of msg.people) people[person.user_id] = person;
        const unread: Record<string, Unread> = {};
        for (const one of msg.unread ?? []) unread[one.channel_id] = one;
        // Back after being away: what's loaded may have missed things, so
        // channels load afresh as they're opened.
        this.set({
          connection: "open",
          me: msg.user_id,
          channels: msg.channels,
          people,
          online: new Set(msg.online ?? []),
          unread,
          left: new Set(msg.left ?? []),
          muted: new Set(msg.muted ?? []),
          pausedUntil: msg.paused_until,
          saved: new Set(msg.saved ?? []),
          membersCanInvite: msg.members_can_invite ?? false,
          messages: {},
          older: {},
          loading: {},
        });
        this.readSaid = {};
        if (this.opened) this.loadHistory(this.opened);
        return;
      }
      case "history": {
        if (msg.request) return;
        const known = s.messages[msg.channel_id] ?? [];
        const merged = mergeMessages(known, msg.messages.filter((m) => !m.parent_id));
        this.set({
          messages: { ...s.messages, [msg.channel_id]: merged },
          older: msg.before !== undefined || !known.length
            ? { ...s.older, [msg.channel_id]: msg.more }
            : s.older,
          loading: { ...s.loading, [msg.channel_id]: false },
        });
        if (this.opened === msg.channel_id && document.visibilityState === "visible") {
          this.read(msg.channel_id);
        }
        return;
      }
      case "message": {
        const { type: _, ...message } = msg;
        const pending = message.client_id
          ? s.pending.filter((p) => p.client_id !== message.client_id)
          : s.pending;
        // Someone's typing ends when what they typed arrives.
        const typing = withoutTyping(s.typing, message.channel_id, message.author_id);
        if (message.parent_id) return this.set({ pending, typing });
        const loaded = s.messages[message.channel_id];
        // Unread where it isn't being looked at, unless it's yours or the
        // channel's one you've left.
        const seen = this.opened === message.channel_id && document.visibilityState === "visible";
        const counts = message.author_id !== s.me && !seen && !s.left.has(message.channel_id);
        const before = s.unread[message.channel_id];
        const unread = counts
          ? {
              ...s.unread,
              [message.channel_id]: {
                channel_id: message.channel_id,
                messages: (before?.messages ?? 0) + 1,
                mentions: (before?.mentions ?? 0) + (s.me && message.mentions?.includes(s.me) ? 1 : 0),
                newest: message.id,
                after: before?.after ?? message.id - 1,
              },
            }
          : s.unread;
        this.set({
          pending,
          typing,
          unread,
          messages: loaded
            ? { ...s.messages, [message.channel_id]: mergeMessages(loaded, [message]) }
            : s.messages,
        });
        if (seen) this.read(message.channel_id);
        return;
      }
      case "edited": {
        const { type: _, ...message } = msg;
        this.changeMessage(message.channel_id, message.id, () => message);
        return;
      }
      case "deleted":
        this.set({
          messages: mapChannel(s.messages, msg.channel_id, (list) =>
            list.filter((m) => m.id !== msg.message_id),
          ),
        });
        return;
      case "reactions":
        this.changeMessage(msg.channel_id, msg.message_id, (m) => ({ ...m, reactions: msg.reactions }));
        return;
      case "previews":
        this.changeMessage(msg.channel_id, msg.message_id, (m) => ({ ...m, previews: msg.previews }));
        return;
      case "replies":
        this.changeMessage(msg.channel_id, msg.message_id, (m) => ({ ...m, replies: msg.replies }));
        return;
      case "pinned":
        this.changeMessage(msg.channel_id, msg.message_id, (m) => ({ ...m, pinned_by: msg.pinned_by }));
        return;
      case "channel": {
        const { type: _, ...channel } = msg;
        const others = s.channels.filter((c) => c.id !== channel.id);
        // A private channel or group that no longer lists you is gone.
        const mine = channel.kind === "public" || (s.me ? channel.member_ids.includes(s.me) : true);
        this.set({ channels: mine ? [...others, channel] : others });
        return;
      }
      case "channel_gone":
        this.set({ channels: s.channels.filter((c) => c.id !== msg.channel_id) });
        return;
      case "joined": {
        const left = new Set(s.left);
        if (msg.joined) left.delete(msg.channel_id);
        else left.add(msg.channel_id);
        this.set({ left });
        return;
      }
      case "person": {
        const { type: _, ...person } = msg;
        this.set({ people: { ...s.people, [person.user_id]: person } });
        return;
      }
      case "presence": {
        const online = new Set(s.online);
        if (msg.online) online.add(msg.user_id);
        else online.delete(msg.user_id);
        this.set({ online });
        return;
      }
      case "typing": {
        if (msg.parent_id || msg.user_id === s.me) return;
        const here = { ...(s.typing[msg.channel_id] ?? {}), [msg.user_id]: Date.now() + TYPING_FOR_MS };
        this.set({ typing: { ...s.typing, [msg.channel_id]: here } });
        setTimeout(() => this.set({}), TYPING_FOR_MS + 50);
        return;
      }
      case "read": {
        const unread = { ...s.unread };
        if (msg.unread && msg.unread.messages > 0) unread[msg.channel_id] = msg.unread;
        else delete unread[msg.channel_id];
        this.set({ unread });
        return;
      }
      case "muted": {
        const muted = new Set(s.muted);
        if (msg.muted) muted.add(msg.channel_id);
        else muted.delete(msg.channel_id);
        this.set({ muted });
        return;
      }
      case "paused":
        this.set({ pausedUntil: msg.until_ms });
        return;
      case "saved": {
        const saved = new Set(s.saved);
        if (msg.saved) saved.add(msg.message_id);
        else saved.delete(msg.message_id);
        this.set({ saved });
        return;
      }
      case "settings":
        this.set({ membersCanInvite: msg.members_can_invite });
        return;
      case "error": {
        if (msg.client_id) {
          this.set({
            pending: s.pending.map((p) =>
              p.client_id === msg.client_id ? { ...p, failed: msg.message } : p,
            ),
          });
        } else {
          this.set({ notice: msg.message });
        }
        return;
      }
      default:
        return;
    }
  }

  private changeMessage(channelId: string, id: number, change: (m: Message) => Message) {
    this.set({
      messages: mapChannel(this.state.messages, channelId, (list) =>
        list.map((m) => (m.id === id ? change(m) : m)),
      ),
    });
  }

  // --- Doing things ---

  /** Loads a channel's newest messages, if they aren't, or older ones. */
  loadHistory(channelId: string, older = false) {
    const s = this.state;
    if (s.loading[channelId]) return;
    const loaded = s.messages[channelId];
    if (loaded && !older) return;
    if (older && (!loaded?.length || !s.older[channelId])) return;
    const before = older ? loaded?.[0]?.id : undefined;
    if (this.say({ type: "load_history", channel_id: channelId, before })) {
      this.set({ loading: { ...s.loading, [channelId]: true } });
    }
  }

  send(channelId: string, body: string): boolean {
    const text = body.trim();
    if (!text) return false;
    this.sends += 1;
    const client_id = `web-${Date.now().toString(36)}-${this.sends}`;
    const pending: Pending = { client_id, channel_id: channelId, body: text, sent_at_ms: Date.now() };
    if (!this.say({ type: "send", channel_id: channelId, body: text, client_id })) {
      pending.failed = "You're offline. It'll go when you send it again.";
    }
    delete this.typingSaid[channelId];
    this.set({ pending: [...this.state.pending, pending] });
    return true;
  }

  /** Sends a message that didn't go again, or forgets it. */
  resend(clientId: string) {
    const pending = this.state.pending.find((p) => p.client_id === clientId);
    this.forget(clientId);
    if (pending) this.send(pending.channel_id, pending.body);
  }

  forget(clientId: string) {
    this.set({ pending: this.state.pending.filter((p) => p.client_id !== clientId) });
  }

  edit(channelId: string, messageId: number, body: string) {
    this.say({ type: "edit", channel_id: channelId, message_id: messageId, body: body.trim() });
  }

  remove(channelId: string, messageId: number) {
    this.say({ type: "delete", channel_id: channelId, message_id: messageId });
  }

  react(channelId: string, messageId: number, emoji: string, on: boolean) {
    this.say({ type: "react", channel_id: channelId, message_id: messageId, emoji, on });
  }

  /** Says you're typing, at most every few seconds. */
  typing(channelId: string) {
    const now = Date.now();
    if (now - (this.typingSaid[channelId] ?? 0) < TYPING_EVERY_MS) return;
    this.typingSaid[channelId] = now;
    this.say({ type: "typing", channel_id: channelId });
  }

  /** Marks a channel read up to its newest loaded message. */
  read(channelId: string) {
    const newest = this.state.messages[channelId]?.at(-1)?.id;
    if (!newest || (this.readSaid[channelId] ?? 0) >= newest) return;
    if (!this.say({ type: "read", channel_id: channelId, message_id: newest })) return;
    this.readSaid[channelId] = newest;
    const { [channelId]: _, ...unread } = this.state.unread;
    this.set({ unread });
  }

  /** Says which channel is open on screen, and loads and reads it. */
  open(channelId: string | undefined) {
    this.opened = channelId;
    if (!channelId) return;
    this.loadHistory(channelId);
    this.read(channelId);
  }

  clearNotice() {
    this.set({ notice: undefined });
  }

  // --- Over HTTP, through the pass-through ---

  private async call<T>(method: string, path: string, body?: unknown): Promise<T> {
    const answer = await fetch(`/api/workspaces/${encodeURIComponent(this.workspaceId)}${path}`, {
      method,
      headers: body === undefined ? undefined : { "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const text = await answer.text();
    let data: unknown = null;
    try {
      data = text ? JSON.parse(text) : null;
    } catch {
      data = null;
    }
    if (!answer.ok) {
      const error = (data as { error?: string } | null)?.error;
      throw new Error(error ?? `Something went wrong (${answer.status}).`);
    }
    return data as T;
  }

  /** Makes a channel, which you're in, and gives it back. */
  async createChannel(name: string, isPrivate: boolean): Promise<Channel> {
    const channel = await this.call<Channel>("POST", "/channels", { name, private: isPrivate });
    this.adopt(channel);
    return channel;
  }

  /** Opens the direct message with these people, making it if it's new. */
  async openDirect(userIds: string[]): Promise<Channel> {
    const [user_id, ...user_ids] = userIds;
    const channel = await this.call<Channel>("POST", "/dms", { user_id, user_ids });
    this.adopt(channel);
    return channel;
  }

  /** Joins a public channel, or one you'd left. */
  async join(channelId: string) {
    if (!this.state.me) return;
    const channel = await this.call<Channel>("POST", `/channels/${channelId}/members`, { user_id: this.state.me });
    this.adopt(channel);
    const left = new Set(this.state.left);
    left.delete(channelId);
    this.set({ left });
  }

  private adopt(channel: Channel) {
    this.set({ channels: [...this.state.channels.filter((c) => c.id !== channel.id), channel] });
  }
}

/** Merges `incoming` into `known`, by id, oldest first. */
function mergeMessages(known: Message[], incoming: Message[]): Message[] {
  const byId = new Map<number, Message>();
  for (const m of known) byId.set(m.id, m);
  for (const m of incoming) byId.set(m.id, m);
  return [...byId.values()].sort((a, b) => a.id - b.id);
}

function mapChannel(
  messages: Record<string, Message[]>,
  channelId: string,
  change: (list: Message[]) => Message[],
): Record<string, Message[]> {
  const list = messages[channelId];
  return list ? { ...messages, [channelId]: change(list) } : messages;
}

function withoutTyping(
  typing: Record<string, Record<string, number>>,
  channelId: string,
  userId: string,
): Record<string, Record<string, number>> {
  const here = typing[channelId];
  if (!here?.[userId]) return typing;
  const { [userId]: _, ...rest } = here;
  return { ...typing, [channelId]: rest };
}

/** The chat's state, re-rendering as it changes. */
export function useChat(chat: Chat): ChatState {
  return useSyncExternalStore(chat.subscribe, chat.get, () => EMPTY);
}

/** Who's typing in a channel now, other than you. */
export function typingIn(state: ChatState, channelId: string): string[] {
  const now = Date.now();
  return Object.entries(state.typing[channelId] ?? {})
    .filter(([, until]) => until > now)
    .map(([id]) => id);
}

/** A channel's name as shown: #name, or for a direct message, who it's with. */
export function channelTitle(state: ChatState, channel: Channel): string {
  if (channel.kind !== "direct") return channel.name;
  const others = channel.member_ids.filter((id) => id !== state.me);
  if (!others.length) return `${state.people[state.me ?? ""]?.name ?? "You"} (you)`;
  return others.map((id) => state.people[id]?.name ?? "Someone").join(", ");
}
