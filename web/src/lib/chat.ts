// The chat's state in the browser: one live connection to a workspace,
// through the web app's /api pass-through (src/worker.ts), and what the
// server has said over it. React reads it with useChat.
import { useSyncExternalStore } from "react";
import { team } from "./team";
import { chatsForUser } from "./chat-session";
import { formattedText } from "#/lib/format";
import { forgetNotices, showNotice } from "#/lib/notify";
import { MAX_FILES_PER_MESSAGE, MAX_IMAGES_PER_MESSAGE, prepare, upload } from "#/lib/uploads";
import type { Prepared } from "#/lib/uploads";
import { player, VOICE_FILE } from "#/lib/voice";
import {
  MAX_LABEL_CHARS,
  MAX_LABELS,
  MAX_UNREAD_COUNTED,
  PING,
  PONG,
  TYPING_EVERY_MS,
  TYPING_FOR_MS,
  parseSearch,
  searchIsEmpty,
} from "#/lib/protocol";
import type {
  Channel,
  ClientMsg,
  FileInfo,
  ImageInfo,
  Label,
  LabelChange,
  Message,
  PageAsks,
  PageChannel,
  PageDatum,
  PageOpen,
  PageVersion,
  Person,
  SearchQuery,
  ServerMsg,
  ShareInvite,
  Shared,
  Status,
  Unread,
} from "#/lib/protocol";

export type Connection = "connecting" | "open" | "reconnecting" | "signed-out" | "removed" | "switched";

/**
 * A message sent and not yet back from the server. It goes again, with the
 * same id, each time the connection comes back, so it's never lost and the
 * server never posts it twice.
 */
export interface Pending {
  client_id: string;
  channel_id: string;
  /** In this message's thread, for a reply. */
  parent_id?: number;
  body: string;
  sent_at_ms: number;
  /** Images and files it shares: it goes once they've all uploaded. */
  attachments?: Attachment[];
  /** Why the server refused it, if it did: then it waits for you. */
  failed?: string;
}

/** An image or file added to a message, uploading as soon as it's added. */
export interface Attachment {
  key: number;
  name: string;
  /** Known once it's been looked at. */
  kind?: "image" | "file";
  size: number;
  /** How much has uploaded, from 0 to 1. */
  progress: number;
  /** A picture of an image, to show while it's being written. */
  thumbnail?: string;
  /** What the server made of it, once uploaded. */
  image?: ImageInfo;
  file?: FileInfo;
  /** Why it couldn't be sent. */
  failed?: string;
}

/** The thread open beside its channel. */
export interface Thread {
  channel_id: string;
  parent_id: number;
  /** The message it's about, once known. */
  parent?: Message;
  replies: Message[];
  loaded: boolean;
}

/** What the search box found. */
export interface Search {
  /** As typed, and as sent. */
  query: string;
  parsed: SearchQuery;
  results: Message[];
  more: boolean;
  /** Asked, and not yet answered. */
  loading: boolean;
  /** For older results than this, when that's what's asked. */
  before?: number;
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
  /** Conversations you've closed: out of the sidebar until opened again,
   * or something comes in them for you. */
  closed: Set<string>;
  /** How you sort your sidebar, the same on all your devices. */
  labels: Label[];
  pausedUntil?: number;
  saved: Set<number>;
  membersCanInvite: boolean;
  /** Whether the workspace's agents are on: off, they're out of sight. */
  agentsOn: boolean;
  /** Whether the server searches, and loads pages around a message. */
  searches: boolean;
  /** Each channel's messages, oldest first, without thread replies. */
  messages: Record<string, Message[]>;
  /** Whether a channel has older messages than those loaded. */
  older: Record<string, boolean>;
  /** Whether what's loaded of a channel stops short of its newest, as
   * after opening it at a search result. */
  newer: Record<string, boolean>;
  /** Channels whose messages are being loaded. */
  loading: Record<string, boolean>;
  loadingNewer: Record<string, boolean>;
  pending: Pending[];
  /** Who's typing where: channel (or channel/thread), then person, then until when. */
  typing: Record<string, Record<string, number>>;
  /** What's been added to each box, a channel's or a thread's, not yet sent. */
  attachments: Record<string, Attachment[]>;
  thread?: Thread;
  search?: Search;
  /** The open channel's pinned messages, newest pinned first, once loaded. */
  pins?: { channel_id: string; messages: Message[] };
  /** The messages you've saved, once loaded. */
  savedMessages?: Message[];
  /** A message being gone to, as from a search: the channel it's in, and it. */
  jump?: { channel_id: string; message_id: number };
  /** A message lit up for a moment, having been gone to. */
  lit?: number;
  /** Messages in the open channel after this one are new to you, for
   * lighting up mentions of you, and replies. */
  freshAfter?: number;
  /** Counts drafts moved between boxes, so the boxes read them again. */
  draftsMoved?: number;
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
  closed: new Set(),
  labels: [],
  saved: new Set(),
  membersCanInvite: false,
  agentsOn: true,
  searches: false,
  messages: {},
  older: {},
  newer: {},
  loading: {},
  loadingNewer: {},
  pending: [],
  typing: {},
  attachments: {},
};

/** The shortest and longest waits before connecting again. */
const RETRY_FIRST_MS = 1000;
const RETRY_MOST_MS = 30_000;
/** How long connecting may take. */
const CONNECT_TIMEOUT_MS = 10_000;
/** How often to ping, and how long to go without hearing anything before
 * the connection counts as dead, as the desktop app does (net.rs): after a
 * laptop sleeps or changes network, it can look open while nothing gets
 * through. */
const PING_EVERY_MS = 20_000;
const SILENCE_LIMIT_MS = 45_000;
/** How soon a ping must be answered after coming back online or to the tab. */
const WAKE_ANSWER_MS = 10_000;
/** How often the connection's health is checked. */
const CHECK_EVERY_MS = 5_000;
/** How long a message gone to stays lit up (LIT_FOR). */
const LIT_FOR_MS = 2500;

/** Where typing is noted, and what's added kept: a channel, or a thread in it. */
export function typingKey(channelId: string, parentId?: number): string {
  return parentId === undefined ? channelId : `${channelId}/${parentId}`;
}

export class Chat {
  readonly workspaceId: string;
  private state: ChatState = EMPTY;
  private listeners = new Set<() => void>();
  /** Those told as any page's values change (docs/pages.md). */
  private pageDataListeners = new Set<(change: Extract<ServerMsg, { type: "page_data" }>) => void>();
  private socket?: WebSocket;
  private retryMs = RETRY_FIRST_MS;
  private retryTimer?: ReturnType<typeof setTimeout>;
  private retryCheck?: AbortController;
  private checkTimer?: ReturnType<typeof setInterval>;
  private litTimer?: ReturnType<typeof setTimeout>;
  private closed = false;
  private typingSaid: Record<string, number> = {};
  private threadSeen = new Map<number, number>();
  private readSaid: Record<string, number> = {};
  /** The newest message heard of in each channel, replies too, so reading
   * the channel covers them. */
  private newestHeard: Record<string, number> = {};
  /** The channel open on screen, read as messages come while it's seen. */
  private opened?: string;
  private openedAt = 0;
  private lastHeard = 0;
  private lastPinged = 0;
  /** When a ping sent on waking must have been answered by. */
  private answerBy?: number;
  /** The channel whose pins are wanted, while they're shown. */
  private pinsFor?: string;
  /** Whether the saved messages are wanted, while they're shown. */
  private savedWanted = false;
  /** What was done while the connection was down, to send once it's back,
   * in order, as the desktop app queues it. */
  private outbox: ClientMsg[] = [];
  /** Your labels as the server last said; the state's have the changes
   * made here and not yet answered on top. */
  private labelsHeard: Label[] = [];
  /** Changes to your labels sent and not yet answered, in order. Sent again
   * on reconnecting: each is the same done twice. */
  private labelChanges: { request: string; change: LabelChange }[] = [];
  /** A reply to light up once its thread loads. */
  private threadLight?: number;
  /** Stops each upload going on, by its attachment's key. */
  private uploads = new Map<number, () => void>();
  /** What each attachment was made ready as, to upload again if it fails. */
  private prepared = new Map<number, { channelId: string; prepared: Prepared }>();
  /** When each upload last said how far it had got. */
  private progressAt = new Map<number, number>();
  private nextAttachment = 1;
  /** Messages said on this connection, by id, so each is said once. */
  private said = new Set<string>();
  private started = false;
  /** Let go of by the page, to close once nothing's on its way. */
  private released = false;
  /** What opens a channel, as a clicked notification asks. */
  onOpen?: (channelId: string) => void;

  /** Who this chat is for: a hello for anyone else ends it. */
  readonly userId?: string;

  constructor(workspaceId: string, userId?: string) {
    this.workspaceId = workspaceId;
    this.userId = userId;
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  get = () => this.state;

  private set(change: Partial<ChatState>) {
    this.state = { ...this.state, ...change };
    for (const listener of this.listeners) listener();
    if (this.released && !this.busy()) this.close();
  }

  /** Whether something's on its way: an upload, or a message not yet sent. */
  busy(): boolean {
    return this.uploads.size > 0 || this.outbox.length > 0 || this.labelChanges.length > 0 || this.state.pending.some((p) => !p.failed);
  }

  /** The page is done with the chat: it closes now, or once what's on its
   * way has gone, so a message sent just before opening Settings isn't
   * lost. */
  release() {
    this.released = true;
    // Nothing's on screen any more: nothing's read as it comes.
    this.opened = undefined;
    if (!this.busy()) this.close();
  }

  // --- The connection ---

  /** Opens the connection, and keeps it open until close(). */
  start() {
    this.released = false;
    // Still open from before, as when coming back from Settings.
    if (this.started && !this.closed) return;
    // Opened again after closing: whatever it last said about the
    // connection is out of date until it's connected.
    if (this.started) this.set({ connection: "connecting" });
    this.started = true;
    this.closed = false;
    this.connect();
    clearInterval(this.checkTimer);
    this.checkTimer = setInterval(() => this.check(), CHECK_EVERY_MS);
    window.addEventListener("online", this.wake);
    window.addEventListener("focus", this.wake);
    document.addEventListener("visibilitychange", this.wake);
  }

  private connect() {
    if (this.closed) return;
    this.retryCheck?.abort();
    clearTimeout(this.retryTimer);
    // Never two at once: one already there (a wake and a retry both
    // connecting) is let go of first.
    const old = this.socket;
    if (old) {
      old.onclose = null;
      old.onmessage = null;
      old.close();
    }
    const scheme = location.protocol === "https:" ? "wss" : "ws";
    const socket = new WebSocket(
      `${scheme}://${location.host}/api/workspaces/${encodeURIComponent(this.workspaceId)}/ws`,
    );
    this.socket = socket;
    this.openedAt = Date.now();
    this.answerBy = undefined;
    socket.onopen = () => {
      this.lastHeard = Date.now();
      this.lastPinged = Date.now();
    };
    socket.onmessage = (event) => {
      if (this.socket !== socket) return;
      this.lastHeard = Date.now();
      this.answerBy = undefined;
      if (event.data === PONG) return;
      try {
        this.hear(JSON.parse(event.data) as ServerMsg);
      } catch (error) {
        console.error("couldn't read what the server said", error);
      }
    };
    socket.onclose = (event) => {
      if (this.socket !== socket) return;
      // Explicit revocation needs no retry. An expired guest also gets
      // 4001 ("session ended"), so ask the API in that case as usual.
      if (event.code === 4001 && event.reason === "signed out") return this.endSession("signed-out");
      if (event.code === 4003) return this.endSession("removed");
      this.dropped();
    };
  }

  /** The connection's gone, or given up on: connect again, after a wait. */
  private dropped() {
    const socket = this.socket;
    this.socket = undefined;
    if (socket && socket.readyState !== WebSocket.CLOSED) {
      socket.onclose = null;
      socket.close();
    }
    if (this.closed) return;
    this.set({ connection: "reconnecting" });
    void this.retry();
  }

  /** Gives up on a connection that's stopped answering, and pings. */
  private check() {
    const socket = this.socket;
    if (this.closed || !socket) return;
    const now = Date.now();
    if (socket.readyState === WebSocket.CONNECTING) {
      if (now - this.openedAt > CONNECT_TIMEOUT_MS) this.dropped();
      return;
    }
    if (socket.readyState !== WebSocket.OPEN) return;
    if (now - this.lastHeard > SILENCE_LIMIT_MS || (this.answerBy !== undefined && now > this.answerBy)) {
      this.dropped();
      return;
    }
    if (now - this.lastPinged >= PING_EVERY_MS) {
      socket.send(PING);
      this.lastPinged = now;
    }
  }

  /** Back online, or back to the tab: find out soon whether the connection
   * still works, or connect now rather than at the end of a long wait. */
  private wake = () => {
    if (this.closed || document.visibilityState !== "visible") return;
    // Seen again: what came while it wasn't is read.
    if (this.opened && this.looking(this.opened)) this.read(this.opened);
    const socket = this.socket;
    if (socket?.readyState === WebSocket.OPEN) {
      if (this.answerBy === undefined) {
        socket.send(PING);
        this.lastPinged = Date.now();
        this.answerBy = Date.now() + WAKE_ANSWER_MS;
      }
    } else if (!socket && this.state.connection === "reconnecting") {
      this.retryMs = RETRY_FIRST_MS;
      this.connect();
    }
  };

  /** Closes the connection for good, as the page is left. */
  close() {
    this.closed = true;
    this.retryCheck?.abort();
    this.opened = undefined;
    for (const cancel of this.uploads.values()) cancel();
    this.uploads.clear();
    clearTimeout(this.retryTimer);
    clearInterval(this.checkTimer);
    clearTimeout(this.litTimer);
    window.removeEventListener("online", this.wake);
    window.removeEventListener("focus", this.wake);
    document.removeEventListener("visibilitychange", this.wake);
    const socket = this.socket;
    this.socket = undefined;
    socket?.close();
  }

  /** Waits, then connects again, unless signed out or removed meanwhile. */
  private async retry() {
    // A refused connection doesn't say why in a browser: ask.
    // A replacement socket can itself drop before the last check returns.
    this.retryCheck?.abort();
    const check = new AbortController();
    this.retryCheck = check;
    try {
      const answer = await fetch(`/api/workspaces/${encodeURIComponent(this.workspaceId)}/channels`, {
        signal: check.signal,
      });
      if (check.signal.aborted || this.closed || this.socket) return;
      // Signed out: closed for good, so signing in again starts afresh.
      if (answer.status === 401) return this.endSession("signed-out");
      if (answer.status === 404) return this.endSession("removed");
    } catch {
      // Offline: try again later.
    }
    // Closed, or connected meanwhile (back online, or back to the tab).
    if (check.signal.aborted || this.closed || this.socket) return;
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
        // Someone else, on a chat that was another person's: nothing of
        // theirs carries over, to show, to send again or to do.
        // Someone else, as when another tab signed in as them: this chat
        // was for the last person, and the page still shows their things
        // (what's typed, the top bar), so it ends here, asking for a reload.
        if ((this.userId && this.userId !== msg.user_id) || (s.me && s.me !== msg.user_id)) {
          return this.endSession("switched");
        }
        const people: Record<string, Person> = {};
        for (const person of msg.people) people[person.user_id] = person;
        // Nothing counts unread in a channel you've left or that's archived.
        const quiet = new Set([...(msg.left ?? []), ...msg.channels.filter((c) => c.archived).map((c) => c.id)]);
        const unread: Record<string, Unread> = {};
        for (const one of msg.unread ?? []) if (!quiet.has(one.channel_id)) unread[one.channel_id] = one;
        // Back after being away: what's loaded may have missed things, so
        // channels load afresh as they're opened, and an open thread, the
        // pins and what's saved load again.
        this.set({
          connection: "open",
          me: msg.user_id,
          channels: msg.channels,
          people,
          online: new Set(msg.online ?? []),
          unread,
          left: new Set(msg.left ?? []),
          muted: new Set(msg.muted ?? []),
          closed: new Set(msg.closed ?? []),
          labels: this.labelChanges.reduce((labels, { change }) => changeLabels(labels, change), msg.labels ?? []),
          pausedUntil: msg.paused_until,
          saved: new Set(msg.saved ?? []),
          membersCanInvite: msg.members_can_invite ?? false,
          agentsOn: msg.ai?.agents ?? true,
          searches: msg.search ?? false,
          messages: {},
          older: {},
          newer: {},
          loading: {},
          loadingNewer: {},
          jump: undefined,
          thread: this.state.thread ? { ...this.state.thread, loaded: false } : undefined,
        });
        this.readSaid = {};
        // What was sent and never heard back goes again; the server answers
        // with the one it has, if it got it.
        this.said.clear();
        for (const box of new Set(this.state.pending.map((p) => typingKey(p.channel_id, p.parent_id)))) this.flush(box);
        if (this.opened) this.loadHistory(this.opened);
        const thread = this.state.thread;
        if (thread) this.say({ type: "load_thread", channel_id: thread.channel_id, parent_id: thread.parent_id });
        if (this.pinsFor) this.say({ type: "load_pins", channel_id: this.pinsFor });
        if (this.savedWanted) this.say({ type: "load_saved" });
        // A search on its way, or never sent, goes now.
        if (this.state.search?.loading) this.say({ type: "search", query: this.state.search.query, before: this.state.search.before });
        // Label changes not answered go again, made to the labels just heard.
        this.labelsHeard = msg.labels ?? [];
        for (const { request, change } of this.labelChanges) this.say({ type: "change_labels", change, request });
        // And what was done meanwhile.
        const outbox = this.outbox;
        this.outbox = [];
        for (const msg of outbox) this.act(msg);
        return;
      }
      case "history":
        if (msg.request) return;
        this.heardHistory(msg);
        return;
      case "thread": {
        if (msg.request) return;
        const thread = s.thread;
        if (!thread || thread.channel_id !== msg.channel_id || thread.parent_id !== msg.parent.id) return;
        const arrived = new Set(msg.replies.map((m) => m.client_id).filter(Boolean));
        for (const reply of msg.replies) this.heard(msg.channel_id, reply.id);
        this.set({
          thread: { ...thread, parent: msg.parent, replies: msg.replies, loaded: true },
          pending: arrived.size ? this.settled(arrived) : s.pending,
        });
        if (this.threadLight !== undefined) {
          this.lightUp(this.threadLight);
          this.threadLight = undefined;
        }
        if (this.looking(msg.channel_id)) this.read(msg.channel_id);
        return;
      }
      case "message": {
        const { type: _, ...message } = msg;
        this.heardMessage(message);
        return;
      }
      case "page_data":
        for (const listener of this.pageDataListeners) listener(msg);
        return;
      case "edited": {
        const { type: _, ...message } = msg;
        this.changeMessage(message.channel_id, message.id, () => message);
        return;
      }
      case "deleted": {
        const gone = (list: Message[]) => list.filter((m) => m.id !== msg.message_id);
        const thread = s.thread;
        const threadGone = thread?.channel_id === msg.channel_id && thread.parent_id === msg.message_id;
        this.putBackReply(msg.channel_id, msg.message_id);
        const saved = new Set(s.saved);
        saved.delete(msg.message_id);
        this.set({
          messages: mapChannel(s.messages, msg.channel_id, gone),
          thread: threadGone ? undefined : thread && thread.channel_id === msg.channel_id ? { ...thread, replies: gone(thread.replies) } : thread,
          // A deleted message is unpinned with it, and no longer saved.
          pins: s.pins && { ...s.pins, messages: gone(s.pins.messages) },
          saved,
          savedMessages: s.savedMessages && gone(s.savedMessages),
          search: s.search && { ...s.search, results: gone(s.search.results) },
        });
        forgetNotices(msg.channel_id, msg.message_id, true);
        return;
      }
      case "reactions":
        this.changeMessage(msg.channel_id, msg.message_id, (m) => ({ ...m, reactions: msg.reactions }));
        return;
      case "previews":
        this.changeMessage(msg.channel_id, msg.message_id, (m) => ({ ...m, previews: msg.previews }));
        return;
      case "replies":
        this.changeMessage(msg.channel_id, msg.message_id, (m) => ({ ...m, replies: msg.replies }));
        return;
      case "pinned": {
        this.changeMessage(msg.channel_id, msg.message_id, (m) => ({ ...m, pinned_by: msg.pinned_by }));
        // Unpinned: off the list of pins. Pinned: on it, at the top, if
        // it's known here.
        const pins = this.state.pins;
        if (pins?.channel_id === msg.channel_id) {
          const others = pins.messages.filter((m) => m.id !== msg.message_id);
          const message = msg.pinned_by ? this.find(msg.channel_id, msg.message_id) : undefined;
          this.set({
            pins: { ...pins, messages: message ? [{ ...message, pinned_by: msg.pinned_by }, ...others] : others },
          });
          // Pinned elsewhere, and not known here: the list again.
          if (msg.pinned_by && !message) this.say({ type: "load_pins", channel_id: msg.channel_id });
        }
        return;
      }
      case "pins":
        if (this.pinsFor === msg.channel_id) {
          this.set({ pins: { channel_id: msg.channel_id, messages: msg.messages } });
        }
        return;
      case "saved_messages":
        this.set({ savedMessages: msg.messages });
        return;
      case "search_results": {
        if (msg.request) return;
        const search = s.search;
        if (!search || search.query !== msg.query) return;
        this.set({
          search: {
            ...search,
            results: msg.before !== undefined ? mergeMessages(search.results, msg.messages, "newest") : msg.messages,
            more: msg.more,
            loading: false,
          },
        });
        return;
      }
      case "channel": {
        const { type: _, ...channel } = msg;
        const others = s.channels.filter((c) => c.id !== channel.id);
        // A private channel or group that no longer lists you is gone.
        const mine = channel.kind === "public" || (s.me ? channel.member_ids.includes(s.me) : true);
        this.set({ channels: mine ? [...others, channel] : others });
        if (!mine) this.letGo(channel.id, true);
        else if (channel.archived) this.forgetUnread(channel.id);
        return;
      }
      case "channel_gone":
        this.set({ channels: s.channels.filter((c) => c.id !== msg.channel_id) });
        this.letGo(msg.channel_id, true);
        return;
      case "joined": {
        const left = new Set(s.left);
        if (msg.joined) left.delete(msg.channel_id);
        else left.add(msg.channel_id);
        this.set({ left });
        if (!msg.joined) this.forgetUnread(msg.channel_id);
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
        if (msg.user_id === s.me) return;
        const key = typingKey(msg.channel_id, msg.parent_id);
        const here = { ...(s.typing[key] ?? {}), [msg.user_id]: Date.now() + TYPING_FOR_MS };
        this.set({ typing: { ...s.typing, [key]: here } });
        setTimeout(() => this.set({}), TYPING_FOR_MS + 50);
        return;
      }
      case "read": {
        // Behind what's been marked read here, whose own read is on its
        // way: what it says is unread is out of date.
        if ((this.readSaid[msg.channel_id] ?? 0) > msg.message_id) return;
        this.readSaid[msg.channel_id] = msg.message_id;
        const unread = { ...s.unread };
        if (msg.unread && msg.unread.messages > 0 && !this.hushed(msg.channel_id)) unread[msg.channel_id] = msg.unread;
        else delete unread[msg.channel_id];
        this.set({ unread });
        // Read here or elsewhere: its notifications go.
        forgetNotices(msg.channel_id, msg.message_id);
        return;
      }
      case "muted": {
        const muted = new Set(s.muted);
        if (msg.muted) muted.add(msg.channel_id);
        else muted.delete(msg.channel_id);
        this.set({ muted });
        return;
      }
      case "closed": {
        const closed = new Set(s.closed);
        if (msg.closed) closed.add(msg.channel_id);
        else closed.delete(msg.channel_id);
        this.set({ closed });
        return;
      }
      case "labels": {
        this.labelsHeard = msg.labels;
        // Answered: that change and those before it are in.
        const at = msg.request ? this.labelChanges.findIndex((c) => c.request === msg.request) : -1;
        if (at >= 0) this.labelChanges.splice(0, at + 1);
        this.showLabels();
        return;
      }
      case "paused":
        this.set({ pausedUntil: msg.until_ms });
        return;
      case "saved": {
        const saved = new Set(s.saved);
        if (msg.saved) saved.add(msg.message_id);
        else saved.delete(msg.message_id);
        const list = s.savedMessages?.filter((m) => m.id !== msg.message_id);
        const message = msg.saved ? this.find(msg.channel_id, msg.message_id) : undefined;
        this.set({ saved, savedMessages: list && (message ? [message, ...list] : list) });
        // Saved elsewhere, and not known here: the list again.
        if (list && msg.saved && !message && this.savedWanted) this.say({ type: "load_saved" });
        return;
      }
      case "settings":
        this.set({ membersCanInvite: msg.members_can_invite });
        return;
      case "ai":
        this.set({ agentsOn: msg.features.agents ?? true });
        return;
      case "error": {
        if (msg.client_id) {
          this.set({
            pending: s.pending.map((p) =>
              p.client_id === msg.client_id ? { ...p, failed: msg.message } : p,
            ),
          });
        } else {
          // A search the server refused isn't waiting any more.
          this.set({ notice: msg.message, search: s.search && { ...s.search, loading: false } });
        }
        return;
      }
      default:
        return;
    }
  }

  /** A page of a channel's messages: the newest, or those around one gone
   * to, in place of what's loaded; or older or newer ones, to go either
   * side of it, if they still follow on from it. */
  private heardHistory(msg: Extract<ServerMsg, { type: "history" }>) {
    const s = this.state;
    const id = msg.channel_id;
    const list = msg.messages.filter((m) => !m.parent_id);
    for (const m of msg.messages) this.heard(id, m.id);
    if (msg.before !== undefined) {
      const stored = s.messages[id];
      const loading = { ...s.loading, [id]: false };
      // Its first message was deleted meanwhile, say: ask again from the
      // one that's first now.
      if (!stored || stored[0]?.id !== msg.before) return this.set({ loading });
      return this.set({
        messages: { ...s.messages, [id]: [...list, ...stored] },
        older: { ...s.older, [id]: msg.more },
        loading,
      });
    }
    if (msg.after !== undefined) {
      const stored = s.messages[id];
      const loadingNewer = { ...s.loadingNewer, [id]: false };
      if (!stored || stored.at(-1)?.id !== msg.after) return this.set({ loadingNewer });
      this.set({
        messages: { ...s.messages, [id]: mergeMessages(stored, list) },
        newer: { ...s.newer, [id]: msg.newer },
        loadingNewer,
      });
      // Caught up with the newest: they're read.
      if (!msg.newer && this.looking(id)) this.read(id);
      return;
    }
    // The newest, or those around a message gone to. Not those for a jump
    // left since, nor the newest while on the way to a message.
    const jump = s.jump?.channel_id === id ? s.jump.message_id : undefined;
    const wanted = msg.around !== undefined ? msg.around === jump : jump === undefined;
    if (!wanted) return;
    const change: Partial<ChatState> = {
      messages: { ...s.messages, [id]: list },
      older: { ...s.older, [id]: msg.more },
      newer: { ...s.newer, [id]: msg.newer },
      loading: { ...s.loading, [id]: false },
      loadingNewer: { ...s.loadingNewer, [id]: false },
    };
    // Opened before any were loaded: new to you is what the server says is
    // unread, or else nothing here.
    if (this.opened === id && s.freshAfter === undefined) {
      const unread = s.unread[id];
      const newest = list.at(-1)?.id ?? 0;
      change.freshAfter = msg.around !== undefined ? unread?.after : Math.min(unread?.after ?? newest, newest);
    }
    // Yours that arrived while the connection was down, if these are the
    // newest; around a message, that can't be told.
    if (msg.around === undefined) {
      const arrived = new Set(msg.messages.map((m) => m.client_id).filter(Boolean));
      if (arrived.size) change.pending = this.settled(arrived);
    } else {
      change.jump = undefined;
      // Or the one after, if it was deleted meanwhile.
      const shown = list.find((m) => m.id >= msg.around!) ?? list.at(-1);
      if (shown) this.lightUp(shown.id);
    }
    this.set(change);
    if (this.looking(id)) this.read(id);
  }

  /** A message someone just sent, here or in a thread. */
  private heardMessage(message: Message) {
    const s = this.state;
    const id = message.channel_id;
    const confirmed = message.client_id ? s.pending.find((p) => p.client_id === message.client_id) : undefined;
    for (const attachment of confirmed?.attachments ?? []) this.letGoOf(attachment);
    if (message.client_id) this.said.delete(message.client_id);
    const pending = confirmed ? s.pending.filter((p) => p !== confirmed) : s.pending;
    // Someone's typing ends when what they typed arrives.
    const typing = withoutTyping(s.typing, typingKey(id, message.parent_id), message.author_id);
    this.heard(id, message.id);
    const mine = message.author_id === s.me;
    const looking = this.looking(id);
    const change: Partial<ChatState> = { pending, typing };
    if (mine) {
      // The server counts a message read for whoever sent it, but not a
      // reply: that doesn't read the channel.
      if (!message.parent_id) this.readSaid[id] = Math.max(this.readSaid[id] ?? 0, message.id);
    } else if (!looking) {
      // A reply only if it's for you: in a thread you're in, or
      // mentioning you.
      const forMe =
        !message.parent_id || (!!s.me && (!!message.mentions?.includes(s.me) || !!message.thread_people?.includes(s.me)));
      if (forMe) this.noteUnread(message, change);
    }
    if (message.parent_id) {
      const thread = s.thread;
      if (thread?.channel_id === id && thread.parent_id === message.parent_id && thread.loaded && !thread.replies.some((r) => r.id === message.id)) {
        change.thread = { ...thread, replies: [...thread.replies, message] };
      }
    } else {
      // New since the open channel was opened, before its messages came:
      // everything before it was read.
      if (this.opened === id && s.freshAfter === undefined) change.freshAfter = message.id - 1;
      // Not after those around a message gone to, which stop short of the
      // newest: it comes with the rest once they're loaded.
      const loaded = s.messages[id];
      if (loaded && !s.newer[id]) change.messages = { ...s.messages, [id]: mergeMessages(loaded, [message]) };
    }
    this.set(change);
    if (looking && !mine) this.read(id);
  }

  /** Counts a message you haven't seen, into `change`, and tells you about
   * it if it's a direct message or mentions you (note_unread). */
  private noteUnread(message: Message, change: Partial<ChatState>) {
    const s = this.state;
    const id = message.channel_id;
    if (this.hushed(id)) return;
    const before = s.unread[id];
    if (message.id <= (before?.newest ?? 0)) return;
    const mentionsMe = !!s.me && !!message.mentions?.includes(s.me);
    change.unread = {
      ...s.unread,
      [id]: {
        channel_id: id,
        messages: Math.min((before?.messages ?? 0) + 1, MAX_UNREAD_COUNTED),
        mentions: Math.min((before?.mentions ?? 0) + (mentionsMe ? 1 : 0), MAX_UNREAD_COUNTED),
        newest: message.id,
        // The first unread: everything before it was read.
        after: before?.after ?? message.id - 1,
      },
    };
    // Counted, but quiet; and an agent's answer is told of when it's
    // written, not as it starts.
    if (s.muted.has(id) || this.paused() || message.work?.state === "working") return;
    const channel = s.channels.find((c) => c.id === id);
    if (!channel) return;
    const author = s.people[message.author_id]?.name ?? message.author;
    const group = isGroup(channel);
    // Plain: a notification's own system may not keep the marks invisible.
    const place = channelTitle(s, channel).replace(/[\u2068\u2069]/g, "");
    let title: string;
    if (message.parent_id) {
      title = channel.kind === "direct" ? (group ? `${author} replied in ${place}` : `${author} replied`) : `${author} replied in #${channel.name}`;
    } else if (channel.kind === "direct") {
      title = group ? `${author} in ${place}` : author;
    } else if (mentionsMe) {
      title = `${author} in #${channel.name}`;
    } else {
      return;
    }
    showNotice({
      pushWorkspace: channel.kind === "direct" || mentionsMe ? this.workspaceId : undefined,
      channelId: id,
      messageId: message.id,
      title,
      body: noticeText(message),
      open: () => this.onOpen?.(id),
    });
  }

  /** Whether notifications are paused now. */
  paused(): boolean {
    return (this.state.pausedUntil ?? 0) > Date.now();
  }

  /** Whether a channel stays quiet: you've left it, or it's archived. */
  private hushed(channelId: string): boolean {
    return this.state.left.has(channelId) || !!this.state.channels.find((c) => c.id === channelId)?.archived;
  }

  /** Whether you're looking at a channel's newest messages now. */
  private looking(channelId: string): boolean {
    const s = this.state;
    // In front, as the desktop app's window must be: a tab showing on
    // another screen while you work elsewhere isn't being read.
    return (
      this.opened === channelId &&
      document.visibilityState === "visible" &&
      document.hasFocus() &&
      !s.newer[channelId] &&
      s.jump?.channel_id !== channelId
    );
  }

  /** Notes the newest message heard of in a channel, so reading it covers
   * that too, replies and all. */
  private heard(channelId: string, messageId: number) {
    this.newestHeard[channelId] = Math.max(this.newestHeard[channelId] ?? 0, messageId);
  }

  /** A message as known here, wherever it's shown. */
  private find(channelId: string, id: number): Message | undefined {
    const s = this.state;
    return (
      s.messages[channelId]?.find((m) => m.id === id) ??
      (s.thread?.parent?.id === id ? s.thread.parent : s.thread?.replies.find((m) => m.id === id)) ??
      s.search?.results.find((m) => m.id === id) ??
      s.pins?.messages.find((m) => m.id === id) ??
      s.savedMessages?.find((m) => m.id === id)
    );
  }

  /** Changes a message wherever it's shown. */
  private changeMessage(channelId: string, id: number, change: (m: Message) => Message) {
    const s = this.state;
    const each = (list: Message[]) => list.map((m) => (m.id === id && m.channel_id === channelId ? change(m) : m));
    const thread = s.thread;
    this.set({
      messages: mapChannel(s.messages, channelId, each),
      thread:
        thread?.channel_id === channelId
          ? { ...thread, parent: thread.parent?.id === id ? change(thread.parent) : thread.parent, replies: each(thread.replies) }
          : thread,
      pins: s.pins && { ...s.pins, messages: each(s.pins.messages) },
      savedMessages: s.savedMessages && each(s.savedMessages),
      search: s.search && { ...s.search, results: each(s.search.results) },
    });
  }

  /** Forgets everything of the person this chat was for: what they were
   * sending, did offline, added, opened and looked for. */
  endSession(connection: "signed-out" | "removed" | "switched") {
    this.close();
    for (const channel of this.state.channels) forgetNotices(channel.id, Number.MAX_SAFE_INTEGER);
    if (connection !== "removed") player.forget();
    this.labelsHeard = [];
    this.labelChanges = [];
    for (const pending of this.state.pending) for (const attachment of pending.attachments ?? []) this.letGoOf(attachment);
    for (const list of Object.values(this.state.attachments)) for (const attachment of list) this.letGoOf(attachment);
    this.outbox = [];
    this.said.clear();
    this.readSaid = {};
    this.newestHeard = {};
    this.typingSaid = {};
    this.pinsFor = undefined;
    this.savedWanted = false;
    this.threadLight = undefined;
    // A file still being prepared will now find no attachment and stop.
    this.state = EMPTY;
    this.set({ connection });
  }

  /** Forgets what's open in a channel you've left, or, `gone`, can no
   * longer see at all, with what's unread in it. */
  private letGo(channelId: string, gone = false) {
    const s = this.state;
    this.set({
      thread: s.thread?.channel_id === channelId ? undefined : s.thread,
      pins: s.pins?.channel_id === channelId ? undefined : s.pins,
      savedMessages: gone ? s.savedMessages?.filter((m) => m.channel_id !== channelId) : s.savedMessages,
    });
    this.forgetUnread(channelId);
  }

  /** A channel left, archived or gone counts nothing unread, and its
   * notifications go (let_go_of_channels). */
  private forgetUnread(channelId: string) {
    if (this.state.unread[channelId]) {
      const { [channelId]: _, ...unread } = this.state.unread;
      this.set({ unread });
    }
    forgetNotices(channelId, Number.MAX_SAFE_INTEGER);
  }

  /** The draft of a reply to a message that was deleted goes in its
   * channel's box, after what's typed there. */
  private putBackReply(channelId: string, parentId: number) {
    const me = this.state.me;
    if (!me) return;
    try {
      const replyKey = draftKey(this.workspaceId, me, channelId, parentId);
      const reply = localStorage.getItem(replyKey);
      if (!reply?.trim()) return;
      const channelKey = draftKey(this.workspaceId, me, channelId);
      const typed = localStorage.getItem(channelKey) ?? "";
      localStorage.setItem(channelKey, typed ? `${typed}\n${reply}` : reply);
      localStorage.removeItem(replyKey);
      this.set({
        draftsMoved: (this.state.draftsMoved ?? 0) + 1,
        notice: "What you were replying to was deleted, so your reply is in the channel's box.",
      });
    } catch {
      // Storage isn't available here: there was no draft kept.
    }
  }

  private lightUp(messageId: number) {
    clearTimeout(this.litTimer);
    this.litTimer = setTimeout(() => this.set({ lit: undefined }), LIT_FOR_MS);
    this.set({ lit: messageId });
  }

  // --- Doing things ---

  /** Loads a channel's newest messages, if they aren't, or older ones.
   * Whether it asked. */
  loadHistory(channelId: string, older = false): boolean {
    const s = this.state;
    if (s.loading[channelId]) return false;
    const loaded = s.messages[channelId];
    if (loaded && !older) return false;
    if (!loaded && s.jump?.channel_id === channelId) return false;
    if (older && (!loaded?.length || !s.older[channelId])) return false;
    const before = older ? loaded?.[0]?.id : undefined;
    if (!this.say({ type: "load_history", channel_id: channelId, before })) return false;
    this.set({ loading: { ...s.loading, [channelId]: true } });
    return true;
  }

  /** Loads the page after the newest loaded, when what's loaded stops
   * short of the newest. */
  loadNewer(channelId: string) {
    const s = this.state;
    const newest = s.messages[channelId]?.at(-1)?.id;
    if (newest === undefined || !s.newer[channelId] || s.loadingNewer[channelId]) return;
    if (!this.say({ type: "load_history", channel_id: channelId, after: newest })) return;
    this.set({ loadingNewer: { ...s.loadingNewer, [channelId]: true } });
  }

  /** Goes to a message in its channel, loading those around it if they
   * aren't, and lights it up. */
  jumpTo(channelId: string, messageId: number) {
    const s = this.state;
    if (s.messages[channelId]?.some((m) => m.id === messageId)) {
      this.set({ jump: undefined });
      this.lightUp(messageId);
      return;
    }
    const { [channelId]: _, ...messages } = s.messages;
    this.set({ messages, jump: { channel_id: channelId, message_id: messageId }, lit: undefined });
    this.say({ type: "load_history", channel_id: channelId, around: messageId });
  }

  /** Loads a channel's newest messages in place of those around a message
   * gone to, as "Jump to recent messages" does. */
  jumpToPresent(channelId: string) {
    const s = this.state;
    const { [channelId]: _, ...messages } = s.messages;
    this.set({
      messages,
      jump: undefined,
      lit: undefined,
      freshAfter: undefined,
      newer: { ...s.newer, [channelId]: false },
      loading: { ...s.loading, [channelId]: false },
    });
    this.loadHistory(channelId);
  }

  /** Sends a message, or a reply in a thread: now if connected, or as soon
   * as it is. */
  send(channelId: string, body: string, parentId?: number): boolean {
    const text = body.trim();
    const key = typingKey(channelId, parentId);
    const attachments = this.state.attachments[key] ?? [];
    if (!text && !attachments.length) return false;
    // What didn't upload is taken out first.
    if (attachments.some((a) => a.failed)) return false;
    this.toPresent(channelId, parentId);
    const client_id = `web-${crypto.randomUUID()}`;
    const pending: Pending = {
      client_id,
      channel_id: channelId,
      parent_id: parentId,
      body: text,
      sent_at_ms: Date.now(),
      attachments: attachments.length ? attachments : undefined,
    };
    const { [key]: _, ...rest } = this.state.attachments;
    delete this.typingSaid[key];
    this.set({ pending: [...this.state.pending, pending], attachments: rest });
    this.sendPending(pending);
    return true;
  }

  /** From among older messages, as a search result leaves a channel, back
   * to the newest, which what's sent there joins (as the app does). */
  private toPresent(channelId: string, parentId?: number) {
    if (parentId === undefined && this.state.newer[channelId]) this.jumpToPresent(channelId);
  }

  /** Sends a voice message: the recording, as the app's, with what's in
   * the box as its text. */
  sendVoice(channelId: string, wav: Blob, body: string, parentId?: number) {
    this.toPresent(channelId, parentId);
    const attachment: Attachment = { key: this.nextAttachment++, name: VOICE_FILE, kind: "file", size: wav.size, progress: 0 };
    const pending: Pending = {
      client_id: `web-voice-${crypto.randomUUID()}`,
      channel_id: channelId,
      parent_id: parentId,
      body: body.trim(),
      sent_at_ms: Date.now(),
      attachments: [attachment],
    };
    delete this.typingSaid[typingKey(channelId, parentId)];
    this.set({ pending: [...this.state.pending, pending] });
    this.startUpload(attachment.key, channelId, { kind: "file", name: VOICE_FILE, blob: wav, contentType: "audio/wav" });
  }

  /** Sends a message once all it shares has uploaded, and the connection's
   * there; it goes again with the same id each time it comes back. */
  private sendPending(pending: Pending) {
    this.flush(typingKey(pending.channel_id, pending.parent_id));
  }

  /** Says a box's waiting messages in the order they were sent: one still
   * uploading holds back those after it, as the app keeps it in the box. */
  private flush(box: string) {
    for (const pending of this.state.pending) {
      if (typingKey(pending.channel_id, pending.parent_id) !== box || pending.failed) continue;
      const attachments = pending.attachments ?? [];
      if (attachments.some((a) => !a.image && !a.file)) return;
      if (this.said.has(pending.client_id)) continue;
      const said = this.say({
        type: "send",
        channel_id: pending.channel_id,
        body: pending.body,
        client_id: pending.client_id,
        parent_id: pending.parent_id,
        image_ids: attachments.flatMap((a) => (a.image ? [a.image.id] : [])),
        file_ids: attachments.flatMap((a) => (a.file ? [a.file.id] : [])),
      });
      if (!said) return;
      this.said.add(pending.client_id);
    }
  }

  /** Sends a message the server refused again, as it was, without what
   * didn't upload. */
  resend(clientId: string) {
    const pending = this.state.pending.find((p) => p.client_id === clientId);
    if (!pending) return;
    // What failed to upload goes up again; what can't go at all (too many,
    // or not readable) is left out.
    const retry: Attachment[] = [];
    const kept: Attachment[] = [];
    for (const attachment of pending.attachments ?? []) {
      if (!attachment.failed) kept.push(attachment);
      else if (this.prepared.has(attachment.key)) {
        const again = { ...attachment, failed: undefined, progress: 0 };
        kept.push(again);
        retry.push(again);
      } else this.letGoOf(attachment);
    }
    if (!pending.body && !kept.length) return this.forget(clientId);
    const again = { ...pending, failed: undefined, attachments: kept.length ? kept : undefined };
    this.said.delete(clientId);
    this.set({ pending: this.state.pending.map((p) => (p.client_id === clientId ? again : p)) });
    for (const attachment of retry) {
      const ready = this.prepared.get(attachment.key);
      if (ready) this.startUpload(attachment.key, ready.channelId, ready.prepared);
    }
    this.sendPending(again);
  }

  forget(clientId: string) {
    const pending = this.state.pending.find((p) => p.client_id === clientId);
    for (const attachment of pending?.attachments ?? []) this.letGoOf(attachment);
    this.set({ pending: this.state.pending.filter((p) => p.client_id !== clientId) });
  }

  // --- Images and files ---

  /** Adds images and files to a box, a channel's or a thread's, and starts
   * uploading them. Says what's wrong, if some can't be added. */
  attach(channelId: string, files: File[], parentId?: number) {
    const key = typingKey(channelId, parentId);
    const have = this.state.attachments[key] ?? [];
    const room = Math.max(0, MAX_IMAGES_PER_MESSAGE + MAX_FILES_PER_MESSAGE - have.length);
    if (files.length > room) this.showNotice(`A message can have up to ${MAX_IMAGES_PER_MESSAGE} images and ${MAX_FILES_PER_MESSAGE} files.`);
    const added: Attachment[] = files.slice(0, room).map((file) => ({ key: this.nextAttachment++, name: file.name || "Pasted image", size: file.size, progress: 0 }));
    if (!added.length) return;
    this.set({ attachments: { ...this.state.attachments, [key]: [...have, ...added] } });
    added.forEach((attachment, index) => {
      void prepare(files[index]).then(
        (prepared) => {
          // Taken out meanwhile.
          if (!this.findAttachment(attachment.key)) return;
          // Counted with those it goes with: still in the box, or in the
          // message it was sent with meanwhile.
          const all = this.listOf(attachment.key);
          const same = all.filter((a) => a.key !== attachment.key && a.kind === prepared.kind).length;
          if (prepared.kind === "image" ? same >= MAX_IMAGES_PER_MESSAGE : same >= MAX_FILES_PER_MESSAGE) {
            this.changeAttachment(attachment.key, { kind: prepared.kind });
            this.failAttachment(attachment.key, `A message can have up to ${MAX_IMAGES_PER_MESSAGE} images and ${MAX_FILES_PER_MESSAGE} files.`);
            return;
          }
          this.changeAttachment(attachment.key, {
            kind: prepared.kind,
            name: prepared.name,
            size: prepared.blob.size,
            thumbnail: prepared.kind === "image" ? URL.createObjectURL(prepared.blob) : undefined,
          });
          this.startUpload(attachment.key, channelId, prepared);
        },
        (error: Error) => this.failAttachment(attachment.key, error.message),
      );
    });
  }

  private startUpload(key: number, channelId: string, prepared: Prepared) {
    this.prepared.set(key, { channelId, prepared });
    // How far it's got, ten times a second at most, as the app shows it.
    const { done, cancel } = upload(this.workspaceId, channelId, prepared, (progress) => {
      const now = Date.now();
      if (now - (this.progressAt.get(key) ?? 0) < 100) return;
      this.progressAt.set(key, now);
      this.changeAttachment(key, { progress });
    });
    this.uploads.set(key, cancel);
    done.then(
      (info) => {
        this.uploads.delete(key);
        this.changeAttachment(key, prepared.kind === "image" ? { image: info as ImageInfo, progress: 1 } : { file: info as FileInfo, progress: 1 });
        // A message waiting for it goes, once the rest are up too.
        const waiting = this.state.pending.find((p) => p.attachments?.some((a) => a.key === key));
        if (waiting) this.sendPending(waiting);
      },
      (error: Error) => {
        this.uploads.delete(key);
        if (error.message === "cancelled") return;
        this.failAttachment(key, error.message);
      },
    );
  }

  /** What's waiting to be sent, without those that arrived (by their
   * ids), whose pictures are let go of. */
  private settled(arrived: Set<string | undefined>): Pending[] {
    for (const pending of this.state.pending) {
      if (arrived.has(pending.client_id)) for (const attachment of pending.attachments ?? []) this.letGoOf(attachment);
    }
    return this.state.pending.filter((p) => !arrived.has(p.client_id));
  }

  /** Takes something added out of a box, stopping its upload. */
  removeAttachment(channelId: string, key: number, parentId?: number) {
    const box = typingKey(channelId, parentId);
    const attachment = this.state.attachments[box]?.find((a) => a.key === key);
    if (attachment) this.letGoOf(attachment);
    const left = (this.state.attachments[box] ?? []).filter((a) => a.key !== key);
    const { [box]: _, ...rest } = this.state.attachments;
    this.set({ attachments: left.length ? { ...rest, [box]: left } : rest });
  }

  private letGoOf(attachment: Attachment) {
    this.uploads.get(attachment.key)?.();
    this.uploads.delete(attachment.key);
    this.prepared.delete(attachment.key);
    this.progressAt.delete(attachment.key);
    if (attachment.thumbnail) URL.revokeObjectURL(attachment.thumbnail);
  }

  /** Says something added couldn't be sent; a message it went with says so
   * too, and waits for you: to send again, or discard. */
  private failAttachment(key: number, problem: string) {
    const name = this.findAttachment(key)?.name ?? "it";
    this.changeAttachment(key, { failed: problem });
    const failed = `Couldn't send ${name}. ${problem}`;
    this.set({
      pending: this.state.pending.map((p) => (p.attachments?.some((a) => a.key === key) ? { ...p, failed } : p)),
    });
  }

  /** The attachments something added goes with: its box's, or its message's. */
  private listOf(key: number): Attachment[] {
    for (const list of Object.values(this.state.attachments)) if (list.some((a) => a.key === key)) return list;
    return this.state.pending.find((p) => p.attachments?.some((a) => a.key === key))?.attachments ?? [];
  }

  private findAttachment(key: number): Attachment | undefined {
    for (const list of Object.values(this.state.attachments)) {
      const found = list.find((a) => a.key === key);
      if (found) return found;
    }
    return this.state.pending.flatMap((p) => p.attachments ?? []).find((a) => a.key === key);
  }

  /** Changes something added, in its box or in the message it went with. */
  private changeAttachment(key: number, change: Partial<Attachment>) {
    const each = (list: Attachment[]) => list.map((a) => (a.key === key ? { ...a, ...change } : a));
    const attachments: Record<string, Attachment[]> = {};
    for (const [box, list] of Object.entries(this.state.attachments)) attachments[box] = list.some((a) => a.key === key) ? each(list) : list;
    this.set({
      attachments,
      pending: this.state.pending.map((p) => (p.attachments?.some((a) => a.key === key) ? { ...p, attachments: each(p.attachments) } : p)),
    });
  }

  /** Says something done, or keeps it to say once connected again. */
  private act(msg: ClientMsg) {
    if (!this.say(msg)) this.outbox.push(msg);
  }

  edit(channelId: string, messageId: number, body: string) {
    this.act({ type: "edit", channel_id: channelId, message_id: messageId, body: body.trim() });
  }

  remove(channelId: string, messageId: number) {
    this.act({ type: "delete", channel_id: channelId, message_id: messageId });
  }

  react(channelId: string, messageId: number, emoji: string, on: boolean) {
    this.act({ type: "react", channel_id: channelId, message_id: messageId, emoji, on });
  }

  /** Reacts with `emoji`, or takes it back if you had. */
  toggleReaction(message: Message, emoji: string) {
    const me = this.state.me;
    const yours = !!me && !!message.reactions?.find((r) => r.emoji === emoji)?.user_ids.includes(me);
    this.react(message.channel_id, message.id, emoji, !yours);
  }

  pin(channelId: string, messageId: number, pinned: boolean) {
    this.act({ type: "pin", channel_id: channelId, message_id: messageId, pinned });
  }

  save(channelId: string, messageId: number, saved: boolean) {
    this.act({ type: "save", channel_id: channelId, message_id: messageId, saved });
  }

  /** Asks for a channel's pins, now and each time the connection comes
   * back, until closePins. */
  loadPins(channelId: string) {
    this.pinsFor = channelId;
    if (this.state.pins?.channel_id !== channelId) this.set({ pins: undefined });
    this.say({ type: "load_pins", channel_id: channelId });
  }

  closePins() {
    this.pinsFor = undefined;
  }

  /** Asks for what you've saved, now and each time the connection comes
   * back, until closeSaved. */
  loadSaved() {
    this.savedWanted = true;
    this.say({ type: "load_saved" });
  }

  closeSaved() {
    this.savedWanted = false;
  }

  mute(channelId: string, muted: boolean) {
    const set = new Set(this.state.muted);
    if (muted) set.add(channelId);
    else set.delete(channelId);
    this.set({ muted: set });
    this.act({ type: "mute", channel_id: channelId, muted });
  }

  /** Closes a conversation, out of the sidebar, or opens it again. */
  closeChannel(channelId: string, closed: boolean) {
    const set = new Set(this.state.closed);
    if (closed) set.add(channelId);
    else set.delete(channelId);
    this.set({ closed: set });
    this.act({ type: "close", channel_id: channelId, closed });
  }

  /** Your labels as the server last said, with the changes made here it
   * hasn't answered yet. */
  private showLabels() {
    this.set({ labels: this.labelChanges.reduce((labels, { change }) => changeLabels(labels, change), this.labelsHeard) });
  }

  /** Makes a change to your labels: here at once, and on the server and
   * your other devices once it's heard (or once connected again). */
  changeLabel(change: LabelChange) {
    const request = `label-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
    this.labelChanges.push({ request, change });
    this.say({ type: "change_labels", change, request });
    this.showLabels();
  }

  /** Puts a conversation under a label, or under none. */
  moveToLabel(channelId: string, labelId: string | undefined) {
    this.changeLabel({ op: "move", channel_id: channelId, label_id: labelId });
  }

  /** A new label, with `channelId` under it. Says what's wrong with the
   * name, if anything. */
  newLabel(name: string, channelId: string): string | undefined {
    const tidy = labelName(name);
    if (typeof tidy !== "string") return tidy.problem;
    if (this.state.labels.length >= MAX_LABELS) return `You can have up to ${MAX_LABELS} labels.`;
    const id = `l${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
    this.changeLabel({ op: "create", label_id: id, name: tidy, channel_id: channelId });
    return undefined;
  }

  renameLabel(labelId: string, name: string): string | undefined {
    const tidy = labelName(name);
    if (typeof tidy !== "string") return tidy.problem;
    this.changeLabel({ op: "rename", label_id: labelId, name: tidy });
    return undefined;
  }

  deleteLabel(labelId: string) {
    this.changeLabel({ op: "delete", label_id: labelId });
  }

  /** Folds a label's conversations away, or shows them again. */
  toggleLabel(labelId: string) {
    const label = this.state.labels.find((l) => l.id === labelId);
    if (label) this.changeLabel({ op: "fold", label_id: labelId, collapsed: !label.collapsed });
  }

  /** Opens again a conversation you'd closed, now you've chosen it. */
  reopen(channelId: string) {
    if (this.state.closed.has(channelId)) this.closeChannel(channelId, false);
  }

  /** Pauses notifications until then, or resumes them. */
  pause(until?: number) {
    this.set({ pausedUntil: until });
    this.act({ type: "pause", until_ms: until });
  }

  /** Says you're typing, in a channel or a thread's box, at most every
   * few seconds. */
  typing(channelId: string, parentId?: number) {
    const key = typingKey(channelId, parentId);
    const now = Date.now();
    if (now - (this.typingSaid[key] ?? 0) < TYPING_EVERY_MS) return;
    this.typingSaid[key] = now;
    this.say({ type: "typing", channel_id: channelId, parent_id: parentId });
  }

  /** Marks a channel read up to its newest message: loaded, unread or
   * heard of, replies and all. */
  read(channelId: string) {
    // The channel cursor also passes replies in collapsed threads. Record
    // only the thread actually open in this chat for the personal Inbox.
    const thread = this.state.thread;
    const reply = thread?.replies.at(-1);
    if (thread?.loaded && thread.channel_id === channelId && reply && reply.id > (this.threadSeen.get(thread.parent_id) ?? 0)) {
      this.threadSeen.set(thread.parent_id, reply.id);
      void team(this.workspaceId, "inbox", { action: "seen", channel: channelId, id: reply.id }).catch(() => {
        if (this.threadSeen.get(thread.parent_id) === reply.id) this.threadSeen.delete(thread.parent_id);
      });
    }
    const newest = Math.max(
      this.state.messages[channelId]?.at(-1)?.id ?? 0,
      this.state.unread[channelId]?.newest ?? 0,
      this.newestHeard[channelId] ?? 0,
    );
    if (!newest) return;
    if (this.state.unread[channelId]) {
      const { [channelId]: _, ...unread } = this.state.unread;
      this.set({ unread });
      forgetNotices(channelId, newest);
    }
    if ((this.readSaid[channelId] ?? 0) >= newest) return;
    if (!this.say({ type: "read", channel_id: channelId, message_id: newest })) return;
    this.readSaid[channelId] = newest;
  }

  /** Says which channel's messages are on screen, and loads and reads it:
   * at its newest, unless it's being gone to. */
  open(channelId: string | undefined) {
    const s = this.state;
    if (channelId !== this.opened) {
      // New to you: what's unread, or else nothing loaded so far.
      const unread = channelId ? s.unread[channelId] : undefined;
      const loaded = channelId ? s.messages[channelId] : undefined;
      // A message lit up elsewhere doesn't hold this one off its newest.
      const here = !!channelId && (s.jump?.channel_id === channelId || !!s.messages[channelId]?.some((m) => m.id === s.lit));
      const lit = here ? s.lit : undefined;
      if (lit === undefined) clearTimeout(this.litTimer);
      this.set({ freshAfter: unread ? unread.after : loaded ? (loaded.at(-1)?.id ?? 0) : undefined, lit });
    }
    this.opened = channelId;
    if (!channelId) return;
    if (this.state.newer[channelId] && this.state.jump?.channel_id !== channelId && this.state.lit === undefined) {
      this.jumpToPresent(channelId);
      return;
    }
    this.loadHistory(channelId);
    if (this.looking(channelId)) this.read(channelId);
  }

  /** Opens the thread of a message, beside its channel, and lights up the
   * reply `light` once it's loaded. */
  openThread(channelId: string, parentId: number, light?: number) {
    const s = this.state;
    if (s.thread?.channel_id === channelId && s.thread.parent_id === parentId) {
      if (light !== undefined && s.thread.loaded) this.lightUp(light);
      else this.threadLight = light;
      return;
    }
    this.threadLight = light;
    const parent = this.find(channelId, parentId);
    this.set({ thread: { channel_id: channelId, parent_id: parentId, parent, replies: [], loaded: false } });
    this.say({ type: "load_thread", channel_id: channelId, parent_id: parentId });
  }

  closeThread() {
    this.set({ thread: undefined });
  }

  /** Looks for what's typed, or for more of what's shown, older than
   * `before`. */
  search(query: string, before?: number) {
    const parsed = parseSearch(query);
    if (searchIsEmpty(parsed)) {
      this.set({ search: { query, parsed, results: [], more: false, loading: false } });
      return;
    }
    // What was found before stays until the answer comes, rather than
    // flashing empty with each letter typed.
    const was = this.state.search;
    // Not connected, it stays asked for, and goes once the connection's back.
    this.set({
      search: { query, parsed, results: was?.results ?? [], more: was?.more ?? false, loading: true, before },
    });
    this.say({ type: "search", query, before });
  }

  clearSearch() {
    this.set({ search: undefined });
  }

  clearNotice() {
    this.set({ notice: undefined });
  }

  /** Says something went wrong, as the server's problems are said. */
  showNotice(notice: string) {
    this.set({ notice });
  }

  // --- Over HTTP, through the pass-through ---

  private async call<T>(method: string, path: string, body?: unknown): Promise<T> {
    const answer = await fetch(`/api/workspaces/${encodeURIComponent(this.workspaceId)}${path}`, {
      method,
      headers: body === undefined ? undefined : { "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    return answerOf<T>(answer);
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

  /** Adds someone to a private channel, or a guest to a public one. */
  async addToChannel(channelId: string, userId: string) {
    this.adopt(await this.call<Channel>("POST", `/channels/${channelId}/members`, { user_id: userId }));
  }

  // --- Pages, a channel's tabs (docs/pages.md) ---

  /** Where to see a page now. */
  async openPage(pageId: string): Promise<PageOpen> {
    return this.call<PageOpen>("GET", `/pages/${pageId}/open`);
  }

  /** A page's versions that are kept, newest first. */
  async pageVersions(pageId: string): Promise<PageVersion[]> {
    return this.call<PageVersion[]>("GET", `/pages/${pageId}/versions`);
  }

  /** Makes a page as it was at `version`, as a new version. */
  async restorePage(pageId: string, version: number) {
    await this.call<unknown>("POST", `/pages/${pageId}/restore`, { version });
  }

  /** Renames a page. */
  async renamePage(pageId: string, title: string) {
    await this.call<unknown>("PATCH", `/pages/${pageId}`, { title });
  }

  /** Removes a page, for everyone. */
  async removePage(pageId: string) {
    await this.call<null>("DELETE", `/pages/${pageId}`);
  }

  /** Publishes a page at a public address, for anyone: owners and admins. */
  async publishPage(pageId: string): Promise<{ url: string }> {
    return this.call<{ url: string }>("POST", `/pages/${pageId}/publish`);
  }

  /** Takes a page's public address away. */
  async unpublishPage(pageId: string) {
    await this.call<null>("DELETE", `/pages/${pageId}/publish`);
  }

  /** What a page asks of the vault, and whether it's allowed. */
  async pageAsks(pageId: string): Promise<PageAsks> {
    return this.call<PageAsks>("GET", `/pages/${pageId}/requests`);
  }

  /** Allows what a page asks, at the version it was seen at (refused if
   * it's changed since): owners and admins. */
  async allowPageAsks(pageId: string, version: number): Promise<PageAsks> {
    return this.call<PageAsks>("POST", `/pages/${pageId}/requests/allow`, { version });
  }

  /** Takes away what a page was allowed. */
  async forbidPageAsks(pageId: string) {
    await this.call<null>("DELETE", `/pages/${pageId}/requests/allow`);
  }

  /** A request a page makes with what it was allowed, as whoever's looking. */
  async pageFetch(pageId: string, fetch: { url: string; method?: string; headers?: Record<string, string>; body?: string; secret?: string }): Promise<unknown> {
    return this.call<unknown>("POST", `/pages/${pageId}/fetch`, fetch);
  }

  /** A page's values. */
  async pageData(pageId: string): Promise<PageDatum[]> {
    return this.call<PageDatum[]>("GET", `/pages/${pageId}/data`);
  }

  /** Sets one of a page's values, as you, for everyone; `null` removes it. */
  async setPageDatum(pageId: string, key: string, value: unknown): Promise<PageDatum> {
    return this.call<PageDatum>("PUT", `/pages/${pageId}/data`, { key, value });
  }

  /** A page's channel's newest messages, if the page may read them. */
  async pageChannel(pageId: string, limit?: number): Promise<PageChannel> {
    return this.call<PageChannel>("POST", `/pages/${pageId}/channel`, { limit });
  }

  /** Tells `listener` as any page's values change; stops when called. */
  onPageData(listener: (change: Extract<ServerMsg, { type: "page_data" }>) => void) {
    this.pageDataListeners.add(listener);
    return () => {
      this.pageDataListeners.delete(listener);
    };
  }

  // --- Channels shared with other organizations ---

  /** Shares a channel with another organization, as `org`: a link to send
   * them. Again, another link. */
  async shareChannel(channelId: string, org: string): Promise<ShareInvite> {
    return this.call<ShareInvite>("POST", `/channels/${channelId}/share`, { org });
  }

  /** Another link to a shared channel, for one more organization. */
  async newShareInvite(shareId: string): Promise<ShareInvite> {
    return this.call<ShareInvite>("POST", `/shares/${shareId}/invites`);
  }

  /** The channels shared here, for owners and admins. */
  async shares(): Promise<Shared[]> {
    return this.call<Shared[]>("GET", "/shares");
  }

  /** Joins a channel another organization shared, with its link. */
  async joinShared(link: string, org: string): Promise<Channel> {
    const channel = await this.call<Channel>("POST", "/shares/join", { link, org });
    this.adopt(channel);
    return channel;
  }

  /** Stops sharing a channel here. It stays, as an ordinary channel. */
  async stopSharing(shareId: string) {
    await this.call<null>("DELETE", `/shares/${shareId}`);
  }

  /** Takes someone out of a channel. */
  async takeOut(channelId: string, userId: string) {
    await this.call<null>("DELETE", `/channels/${channelId}/members/${encodeURIComponent(userId)}`);
  }

  /** Leaves a channel: a public one stays to join again, a private one goes. */
  async leave(channel: Channel) {
    if (!this.state.me) return;
    await this.takeOut(channel.id, this.state.me);
    // The server says so too; this is in case it's slow to.
    if (channel.kind === "public") {
      const left = new Set(this.state.left);
      left.add(channel.id);
      this.set({ left });
    } else {
      this.set({ channels: this.state.channels.filter((c) => c.id !== channel.id) });
    }
    this.letGo(channel.id, channel.kind !== "public");
  }

  /** Changes a channel's topic, name or whether it's archived. */
  async updateChannel(channelId: string, change: { name?: string; topic?: string; archived?: boolean }) {
    this.adopt(await this.call<Channel>("PATCH", `/channels/${channelId}`, change));
  }

  /** Sets your status here, or clears it. Everyone hears of it. */
  async setStatus(status: Status | null) {
    await this.call<Person>("POST", "/status", { status });
  }

  /** Changes what you've written about yourself here. */
  async setBio(bio: string) {
    await this.call<Person>("POST", "/profile", { bio });
  }

  /** Makes an image your picture here: a PNG or JPEG, square. */
  async setPicture(image: Blob, width: number, height: number) {
    const answer = await fetch(
      `/api/workspaces/${encodeURIComponent(this.workspaceId)}/pictures?width=${width}&height=${height}`,
      { method: "POST", headers: { "Content-Type": image.type }, body: image },
    );
    await answerOf<Person>(answer);
  }

  /** Goes back to the default figure. */
  async removePicture() {
    await this.call<Person>("DELETE", "/pictures");
  }

  private adopt(channel: Channel) {
    this.set({ channels: [...this.state.channels.filter((c) => c.id !== channel.id), channel] });
  }
}

/** What the API answered, or why it refused, as an Error to show. */
async function answerOf<T>(answer: Response): Promise<T> {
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

/** Each page has distinct IDs in order, oldest first for history and
 * newest first for search. A replay replaces the old copy of a message. */
export function mergeMessages(known: Message[], incoming: Message[], first: "oldest" | "newest" = "oldest"): Message[] {
  if (!incoming.length) return known;
  const before = (a: Message, b: Message) => first === "oldest" ? a.id < b.id : a.id > b.id;
  if (!known.length || before(known[known.length - 1], incoming[0])) return known.concat(incoming);
  if (before(incoming[incoming.length - 1], known[0])) return incoming.concat(known);
  const merged: Message[] = [];
  let i = 0;
  let j = 0;
  while (i < known.length && j < incoming.length) {
    if (before(known[i], incoming[j])) merged.push(known[i++]);
    else {
      if (known[i].id === incoming[j].id) i++;
      merged.push(incoming[j++]);
    }
  }
  while (i < known.length) merged.push(known[i++]);
  while (j < incoming.length) merged.push(incoming[j++]);
  return merged;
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
  key: string,
  userId: string,
): Record<string, Record<string, number>> {
  const here = typing[key];
  if (!here?.[userId]) return typing;
  const { [userId]: _, ...rest } = here;
  return { ...typing, [key]: rest };
}

/** The most of a message a notification shows (NOTICE_CHARS). */
const NOTICE_CHARS = 300;

/** What a notification says of a message: its text, or what it shares. */
export function noticeText(message: Message): string {
  const body = formattedText(message.body).trim();
  if (!body) {
    const images = message.images?.length ?? 0;
    const files = message.files ?? [];
    const pictures = images === 1 ? "an image" : `${images} images`;
    if (!images) return files.length === 1 ? `Shared ${files[0].name}` : `Shared ${files.length} files`;
    if (!files.length) return `Shared ${pictures}`;
    return files.length === 1 ? `Shared ${pictures} and a file` : `Shared ${pictures} and ${files.length} files`;
  }
  const chars = [...body];
  return chars.length > NOTICE_CHARS ? `${chars.slice(0, NOTICE_CHARS).join("")}…` : body;
}

/** A person's chat for a workspace: the same one while they're in it, so
 * coming back from Settings, or from another workspace, finds it as they
 * left it, with what was on its way sent meanwhile. Another person's are
 * closed and forgotten first. */
export function chatFor(workspaceId: string, userId: string): Chat {
  const chats = chatsForUser(userId);
  let chat = chats.get(workspaceId);
  if (!chat) {
    chat = new Chat(workspaceId, userId);
    chats.set(workspaceId, chat);
  }
  return chat;
}

/** Where a box's draft is kept in this browser: per person, so someone
 * signing in after you never sees yours, and per channel or thread. */
export function draftKey(workspaceId: string, me: string, channelId: string, parentId?: number): string {
  return `yaklet:draft:${me}:${workspaceId}:${channelId}${parentId === undefined ? "" : `:${parentId}`}`;
}

/** The chat's state, re-rendering as it changes. */
export function useChat(chat: Chat): ChatState {
  return useSyncExternalStore(chat.subscribe, chat.get, () => EMPTY);
}

/** Who's typing in a channel, or in a thread's box, now, other than you. */
export function typingIn(state: ChatState, channelId: string, parentId?: number): string[] {
  const now = Date.now();
  return Object.entries(state.typing[typingKey(channelId, parentId)] ?? {})
    .filter(([, until]) => until > now)
    .map(([id]) => id);
}

/** A channel's name as shown: #name, or for a direct message, who it's with. */
export function channelTitle(state: ChatState, channel: Channel): string {
  if (channel.kind !== "direct") return channel.name;
  const others = channel.member_ids.filter((id) => id !== state.me);
  if (!others.length) return `${state.people[state.me ?? ""]?.name ?? "You"} (you)`;
  const names = others.map((id) => state.people[id]?.name ?? "Someone");
  return names.length > 1 ? names.map(isolated).join(", ") : names[0];
}

/** A name kept to its own direction among others, as an Arabic name in a
 * list of English ones: without it, the comma after it lands on its wrong
 * side. */
export function isolated(name: string): string {
  return `\u2068${name}\u2069`;
}

/** A direct message with more than one other person, or made as a group. */
export function isGroup(channel: Channel): boolean {
  return channel.kind === "direct" && (!!channel.group || channel.member_ids.length > 2);
}

/** What someone says they're up to now, if anything. */
export function statusOf(state: ChatState, userId: string, now = Date.now()): Status | undefined {
  const status = state.people[userId]?.status;
  return status && (status.until_ms === undefined || status.until_ms > now) ? status : undefined;
}

/** `labels` with `change` made to them, as the server makes it (the
 * protocol's change_labels): each done twice is the same as once, and one
 * about a label that isn't there changes nothing. */
export function changeLabels(labels: Label[], change: LabelChange): Label[] {
  const has = (list: Label[], id: string) => list.some((l) => l.id === id);
  const put = (list: Label[], channelId: string, labelId: string | undefined) =>
    list.map((label) => {
      const others = (label.channel_ids ?? []).filter((id) => id !== channelId);
      return { ...label, channel_ids: label.id === labelId ? [...others, channelId] : others };
    });
  switch (change.op) {
    case "create": {
      const made = has(labels, change.label_id) ? labels : [...labels, { id: change.label_id, name: change.name }];
      return change.channel_id ? put(made, change.channel_id, change.label_id) : made;
    }
    case "rename":
      return labels.map((l) => (l.id === change.label_id ? { ...l, name: change.name } : l));
    case "delete":
      return labels.filter((l) => l.id !== change.label_id);
    case "move":
      return change.label_id === undefined || has(labels, change.label_id) ? put(labels, change.channel_id, change.label_id) : labels;
    case "fold":
      return labels.map((l) => (l.id === change.label_id ? { ...l, collapsed: change.collapsed || undefined } : l));
  }
}

/** Where to go when the open conversation goes, or to start: #general,
 * unless it's closed, or else the first channel not closed (a guest has
 * no #general), or else the first conversation not closed. */
export function landing(state: ChatState, except?: string): string | undefined {
  const shown = (c: Channel) => c.id !== except && !c.archived && !state.left.has(c.id) && !state.closed.has(c.id);
  const rooms = state.channels.filter((c) => c.kind !== "direct" && shown(c)).sort((a, b) => a.name.localeCompare(b.name));
  return (rooms.find((c) => c.kind === "public" && c.name === "general") ?? rooms[0] ?? state.channels.find(shown))?.id;
}

/** Characters that take no space and draw nothing, as the protocol's
 * is_invisible, and control characters: taken out of names. */
const INVISIBLE = /[\u00AD\u061C\u115F\u1160\u180E\u200B\u200C\u200E\u200F\u202A-\u202E\u2060-\u206F\u3164\uFEFF\uFFA0\uFFF0-\uFFFB]|\p{Cc}/gu;

/** A label's name as the server keeps it: without invisible characters,
 * spaces collapsed, at most MAX_LABEL_CHARS characters, not empty. */
export function labelName(typed: string): string | { problem: string } {
  const name = typed
    .replace(/[\n\r\t]/g, " ")
    .replace(INVISIBLE, "")
    .split(/\s+/)
    .filter(Boolean)
    .join(" ");
  if (!name) return { problem: "A label needs a name." };
  if ([...name].length > MAX_LABEL_CHARS) return { problem: `A label's name can be up to ${MAX_LABEL_CHARS} characters.` };
  return name;
}

/** The number on a conversation's row: in a direct message every message
 * unread, in a channel, or muted, only mentions of you. */
export function rowCount(state: ChatState, channel: Channel): number {
  const unread = state.unread[channel.id];
  if (!unread) return 0;
  return state.muted.has(channel.id) || channel.kind !== "direct" ? unread.mentions : unread.messages;
}

/** Whether a conversation has a row in the sidebar: not one you've left,
 * nor an archived one, as Browse channels has those, nor one you've
 * closed, unless it's open or has something for you. */
export function inSidebar(state: ChatState, channel: Channel, openId: string | undefined): boolean {
  if (channel.archived || state.left.has(channel.id)) return false;
  return !state.closed.has(channel.id) || channel.id === openId || rowCount(state, channel) > 0;
}

/** Already listed DMs, including those organized under a label, have
 * unread counts and menus of their own. Only offer shortcuts for the rest. */
export function agentShortcuts(state: ChatState, openId?: string) {
  if (!state.me) return [];
  const listed = new Set(state.channels
    .filter((c) => c.kind === "direct" && !isGroup(c) && inSidebar(state, c, openId))
    .flatMap((c) => c.member_ids));
  return Object.values(state.people)
    .filter((p) => p.agent?.owner_id === state.me && !p.removed && !listed.has(p.user_id))
    .sort((a, b) => a.name.localeCompare(b.name));
}

/** How many things want your attention, for the tab's title: every direct
 * message unread, and in channels the mentions of you; muted, only those. */
export function attentionCount(state: ChatState): number {
  let count = 0;
  for (const channel of state.channels) count += rowCount(state, channel);
  return count;
}
