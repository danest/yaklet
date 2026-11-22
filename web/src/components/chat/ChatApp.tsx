// The chat in the browser: channels and direct messages down the side, the
// open one's messages, and a box to write in. The same workspace as the
// desktop app, over the same live connection.
import { Link } from "@tanstack/react-router";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { FormEvent, KeyboardEvent, ReactNode } from "react";
import { avatarColors } from "#/components/Avatar";
import { Chat, channelTitle, typingIn, useChat } from "#/lib/chat";
import type { ChatState, Pending } from "#/lib/chat";
import { formatBody, onlyEmoji } from "#/lib/format";
import { MAX_BODY_CHARS, MAX_DIRECT_PEOPLE, channelName } from "#/lib/protocol";
import type { Channel, FileInfo, ImageInfo, Message, Person } from "#/lib/protocol";

type Pane = { kind: "channel"; id: string } | { kind: "browse" } | { kind: "new-channel" } | { kind: "new-direct" } | { kind: "none" };

/** Messages from one person within this long show as one group. */
const GROUP_MS = 5 * 60 * 1000;

/** A touch screen, with nothing to hover with and no Shift-Return: there a
 * tap on your message shows what you can do with it, and Return in the box
 * starts a new line, leaving sending to the Send button. */
function isTouch(): boolean {
  return typeof window !== "undefined" && window.matchMedia("(hover: none)").matches;
}

/** Whether a key press is part of typing with an input method (Japanese,
 * Chinese…): Safari ends the composition before the Return that confirms
 * it arrives, flagging it only with keyCode 229. */
function composing(event: KeyboardEvent<HTMLTextAreaElement>): boolean {
  return event.nativeEvent.isComposing || event.keyCode === 229;
}

export function ChatApp({ workspaceId, workspaceName, guest }: { workspaceId: string; workspaceName: string; guest: boolean }) {
  const chat = useMemo(() => new Chat(workspaceId), [workspaceId]);
  const state = useChat(chat);
  const [pane, setPane] = useState<Pane>({ kind: "none" });

  useEffect(() => {
    chat.start();
    // In development, to poke at from the console (and drop the connection
    // on purpose, to see what happens).
    if (import.meta.env.DEV) (window as { yakletChat?: Chat }).yakletChat = chat;
    return () => chat.close();
  }, [chat]);

  // The channel last open here, or #general, once the channels are first
  // known. Not on a phone, where the list comes first, as in the app.
  const started = useRef(false);
  useEffect(() => {
    if (started.current || !state.channels.length) return;
    started.current = true;
    if (!window.matchMedia("(min-width: 768px)").matches) return;
    const remembered = remember(workspaceId);
    const open =
      state.channels.find((c) => c.id === remembered && !c.archived) ??
      state.channels.find((c) => c.kind === "public" && c.name === "general");
    if (open) setPane({ kind: "channel", id: open.id });
  }, [state.channels, workspaceId]);

  const openId = pane.kind === "channel" ? pane.id : undefined;
  useEffect(() => {
    chat.open(openId);
    if (openId) remember(workspaceId, openId);
  }, [chat, openId, workspaceId]);

  // Seen again: read what came while it wasn't.
  useEffect(() => {
    const seen = () => {
      if (document.visibilityState === "visible" && openId) chat.read(openId);
    };
    document.addEventListener("visibilitychange", seen);
    return () => document.removeEventListener("visibilitychange", seen);
  }, [chat, openId]);

  if (state.connection === "signed-out") {
    return <Gone title="You're signed out" body="Sign in again to keep chatting." link={{ to: "/signin", label: "Sign in" }} />;
  }
  if (state.connection === "removed") {
    return <Gone title={`You're no longer in ${workspaceName}`} body="Ask someone there to invite you again." link={{ to: "/", label: "Your workspaces" }} />;
  }

  const channel = openId ? state.channels.find((c) => c.id === openId) : undefined;
  const show = (next: Pane) => setPane(next);

  return (
    <div className="flex h-[calc(100dvh-2.75rem)] min-h-0 bg-paper">
      <aside
        className={`${pane.kind === "none" ? "flex" : "hidden"} w-full shrink-0 flex-col border-r border-line bg-[#f5f7fb] md:flex md:w-60`}
      >
        <Sidebar
          state={state}
          workspaceId={workspaceId}
          workspaceName={workspaceName}
          guest={guest}
          pane={pane}
          show={show}
        />
      </aside>
      <section className={`${pane.kind === "none" ? "hidden" : "flex"} min-w-0 flex-1 flex-col md:flex`}>
        {state.connection !== "open" && (
          <p className="bg-[#fdf0c4] px-4 py-1 text-center text-[13px] text-[#7a5300]">
            {state.connection === "connecting" ? "Connecting…" : "Reconnecting…"}
          </p>
        )}
        {state.notice && (
          <p role="alert" className="flex items-center justify-between gap-3 bg-coral-wash px-4 py-1.5 text-[13px] text-coral">
            {state.notice}
            <button type="button" className="cursor-pointer font-semibold" onClick={() => chat.clearNotice()}>
              Dismiss
            </button>
          </p>
        )}
        {pane.kind === "channel" && channel && (
          <ChannelView key={channel.id} chat={chat} state={state} channel={channel} back={() => show({ kind: "none" })} workspaceId={workspaceId} />
        )}
        {pane.kind === "channel" && !channel && state.connection === "open" && (
          <Empty back={() => show({ kind: "none" })}>That channel is gone, or you're no longer in it.</Empty>
        )}
        {pane.kind === "none" && (
          <p className="flex flex-1 items-center justify-center p-6 text-ink-soft">Pick a channel, or someone to talk to.</p>
        )}
        {pane.kind === "browse" && <Browse chat={chat} state={state} show={show} />}
        {pane.kind === "new-channel" && <NewChannel chat={chat} show={show} />}
        {pane.kind === "new-direct" && <NewDirect chat={chat} state={state} show={show} />}
      </section>
    </div>
  );
}

/** Remembers, or says, the channel last open in a workspace on this browser. */
function remember(workspaceId: string, channelId?: string): string | undefined {
  const key = `yaklet:open:${workspaceId}`;
  try {
    if (channelId) localStorage.setItem(key, channelId);
    else return localStorage.getItem(key) ?? undefined;
  } catch {
    // Storage isn't available here: nothing's remembered.
  }
  return undefined;
}

// --- The sidebar ---

function Sidebar({
  state,
  workspaceId,
  workspaceName,
  guest,
  pane,
  show,
}: {
  state: ChatState;
  workspaceId: string;
  workspaceName: string;
  /** A guest can't make channels, and sees only those they're in. */
  guest: boolean;
  pane: Pane;
  show: (pane: Pane) => void;
}) {
  const open = pane.kind === "channel" ? pane.id : undefined;
  const rooms = state.channels
    .filter((c) => c.kind !== "direct" && !c.archived && !state.left.has(c.id))
    .sort((a, b) => a.name.localeCompare(b.name));
  const directs = state.channels
    .filter((c) => c.kind === "direct")
    .sort((a, b) => channelTitle(state, a).localeCompare(channelTitle(state, b)));
  const me = state.me ? state.people[state.me] : undefined;
  return (
    <>
      <div className="flex items-center justify-between gap-2 border-b border-line px-4 py-3">
        <h1 className="truncate text-[16px] font-bold">{workspaceName}</h1>
        <Link
          to="/w/$workspaceId/settings"
          params={{ workspaceId }}
          className="shrink-0 text-[13px] font-medium text-blue no-underline hover:underline"
        >
          Settings
        </Link>
      </div>
      <nav className="min-h-0 flex-1 overflow-y-auto pb-3">
        <Heading label="Channels" add={guest ? undefined : () => show({ kind: "new-channel" })} addLabel="Make a channel" />
        {rooms.map((c) => (
          <Row key={c.id} state={state} channel={c} chosen={open === c.id} onClick={() => show({ kind: "channel", id: c.id })} />
        ))}
        {!guest && (
        <button
          type="button"
          onClick={() => show({ kind: "browse" })}
          className={`mx-2 flex min-h-8 w-[calc(100%-1rem)] cursor-pointer items-center gap-2 rounded-md px-2 text-left text-[14px] ${pane.kind === "browse" ? "bg-blue-wash font-semibold text-blue-deep" : "text-ink-soft hover:bg-[#e9eef6]"}`}
        >
          <span className="w-4 text-center">⋯</span> Browse channels
        </button>
        )}
        <Heading label="Direct messages" add={() => show({ kind: "new-direct" })} addLabel="Message someone" />
        {directs.map((c) => (
          <Row key={c.id} state={state} channel={c} chosen={open === c.id} onClick={() => show({ kind: "channel", id: c.id })} />
        ))}
      </nav>
      {me && (
        <div className="flex items-center gap-2 border-t border-line px-4 py-2.5">
          <PersonPicture person={me} workspaceId={workspaceId} size={26} online={state.online.has(me.user_id)} />
          <span className="truncate text-[14px] font-semibold">{me.name}</span>
        </div>
      )}
    </>
  );
}

function Heading({ label, add, addLabel }: { label: string; add?: () => void; addLabel: string }) {
  return (
    <div className="flex min-h-11 items-center justify-between px-4 pt-3">
      <span className="text-[12px] font-semibold text-ink-soft">{label}</span>
      {add && (
      <button
        type="button"
        onClick={add}
        aria-label={addLabel}
        title={addLabel}
        className="flex size-6 cursor-pointer items-center justify-center rounded-md text-[16px] text-ink-soft hover:bg-[#e9eef6]"
      >
        +
      </button>
      )}
    </div>
  );
}

function Row({ state, channel, chosen, onClick }: { state: ChatState; channel: Channel; chosen: boolean; onClick: () => void }) {
  const unread = state.unread[channel.id];
  const muted = state.muted.has(channel.id);
  const bold = !!unread && !muted;
  const other = channel.kind === "direct" && !channel.group
    ? channel.member_ids.find((id) => id !== state.me) ?? state.me
    : undefined;
  return (
    <button
      type="button"
      onClick={onClick}
      className={`mx-2 flex min-h-8 w-[calc(100%-1rem)] cursor-pointer items-center gap-2 rounded-md px-2 text-left text-[14px] ${chosen ? "bg-blue-wash font-semibold text-blue-deep" : bold ? "font-semibold text-ink hover:bg-[#e9eef6]" : "text-ink-soft hover:bg-[#e9eef6]"}`}
    >
      <span className="flex w-4 shrink-0 justify-center text-ink-soft">
        {channel.kind === "direct" ? (
          other ? (
            <Dot online={state.online.has(other)} />
          ) : (
            <span
              title={`${channel.member_ids.length} people`}
              className="flex size-4 items-center justify-center rounded bg-[#dfe5ee] text-[10px] font-bold text-ink-soft"
            >
              {channel.member_ids.length}
            </span>
          )
        ) : channel.kind === "private" ? (
          <LockMark />
        ) : (
          "#"
        )}
      </span>
      <span className="min-w-0 flex-1 truncate">{channelTitle(state, channel)}</span>
      {unread && unread.mentions > 0 && (
        <span className="rounded-full bg-coral px-1.5 text-[11px] font-bold text-white">{unread.mentions}</span>
      )}
    </button>
  );
}

function Dot({ online }: { online: boolean }) {
  return (
    <span
      aria-label={online ? "online" : "away"}
      className={`inline-block size-2 rounded-full ${online ? "bg-[#2e8540]" : "border border-ink-soft"}`}
    />
  );
}

function LockMark() {
  return (
    <svg aria-hidden="true" viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
      <rect x="3" y="7" width="10" height="7" rx="1.5" />
      <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
    </svg>
  );
}

/** Someone's picture, or their default figure, with whether they're online. */
function PersonPicture({ person, workspaceId, size, online }: { person?: Person; workspaceId: string; size: number; online?: boolean }) {
  const id = person?.user_id ?? "someone";
  const [background, figure] = avatarColors(id);
  return (
    <span className="relative inline-flex shrink-0" style={{ width: size, height: size }}>
      {person?.picture ? (
        <img
          src={`/api/workspaces/${encodeURIComponent(workspaceId)}/pictures/${person.picture.id}`}
          alt=""
          width={size}
          height={size}
          className="rounded-[26%] object-cover"
          style={{ width: size, height: size }}
        />
      ) : (
        <svg aria-hidden="true" width={size} height={size} viewBox="0 0 100 100">
          <rect width="100" height="100" rx="26" fill={background} />
          <circle cx="50" cy="40" r="17" fill={figure} />
          <path d="M13 100C13 79 29 66 50 66s37 13 37 34Z" fill={figure} />
        </svg>
      )}
      {online !== undefined && (
        <span
          className={`absolute -right-0.5 -bottom-0.5 size-2.5 rounded-full border-2 border-paper ${online ? "bg-[#2e8540]" : "bg-[#c4ccd8]"}`}
        />
      )}
    </span>
  );
}

// --- A channel ---

function ChannelView({ chat, state, channel, back, workspaceId }: { chat: Chat; state: ChatState; channel: Channel; back: () => void; workspaceId: string }) {
  const messages = state.messages[channel.id];
  const pending = state.pending.filter((p) => p.channel_id === channel.id);
  const typing = typingIn(state, channel.id);
  const [editing, setEditing] = useState<number | undefined>();
  const left = channel.kind === "public" && state.left.has(channel.id);
  const title = channelTitle(state, channel);
  const people = useMemo(
    () => Object.values(state.people).filter((p) => !p.removed).map((p) => ({ id: p.user_id, name: p.name })),
    [state.people],
  );
  const lastMine = [...(messages ?? [])].reverse().find((m) => m.author_id === state.me && !m.work);
  // Nobody can message someone who's been removed: in a group, once
  // everyone else has been (as the server decides, removed_from_direct).
  const others = channel.member_ids.filter((id) => id !== state.me);
  const gone = channel.kind === "direct" && others.every((id) => state.people[id]?.removed);
  const goneName = others.length === 1 ? state.people[others[0]]?.name : undefined;

  return (
    <>
      <header className="flex min-h-12 items-center gap-2 border-b border-line px-3 md:px-4">
        <button type="button" onClick={back} className="cursor-pointer px-1 text-[18px] text-ink-soft md:hidden" aria-label="Back">
          ‹
        </button>
        <span className="flex shrink-0 items-center text-ink-soft">
          {channel.kind === "public" ? "#" : channel.kind === "private" ? <LockMark /> : null}
        </span>
        <h2 className="truncate text-[16px] font-bold">{title}</h2>
        {channel.topic && <span className="hidden min-w-0 flex-1 truncate text-[13px] text-ink-soft sm:block">{channel.topic}</span>}
        {channel.kind === "private" && (
          <span className="ml-auto shrink-0 text-[13px] text-ink-soft">
            {channel.member_ids.length} {channel.member_ids.length === 1 ? "person" : "people"}
          </span>
        )}
      </header>
      <MessageList
        chat={chat}
        state={state}
        channel={channel}
        messages={messages}
        pending={pending}
        people={people}
        editing={editing}
        setEditing={setEditing}
        workspaceId={workspaceId}
      />
      <div className="min-h-5 px-4 text-[12px] text-ink-soft">
        {typing.length > 0 && typingLine(typing.map((id) => state.people[id]?.name ?? "Someone"))}
      </div>
      {channel.archived ? (
        <p className="border-t border-line px-4 py-3 text-center text-[14px] text-ink-soft">#{channel.name} is archived: nothing in it can change.</p>
      ) : gone ? (
        <p className="border-t border-line px-4 py-3 text-center text-[14px] text-ink-soft">
          {goneName ? `${goneName} is no longer in this workspace.` : "Everyone else has left this conversation."}
        </p>
      ) : left ? (
        <div className="flex items-center justify-center gap-3 border-t border-line px-4 py-3 text-[14px]">
          You left #{channel.name}.
          <button type="button" className="cursor-pointer font-semibold text-blue" onClick={() => void chat.join(channel.id).catch(() => {})}>
            Join again
          </button>
        </div>
      ) : (
        <Composer
          key={channel.id}
          chat={chat}
          channel={channel}
          placeholder={channel.kind === "direct" ? `Message ${title}` : `Message #${channel.name}`}
          editLast={() => lastMine && setEditing(lastMine.id)}
        />
      )}
    </>
  );
}

function typingLine(names: string[]): string {
  if (names.length === 1) return `${names[0]} is typing…`;
  if (names.length === 2) return `${names[0]} and ${names[1]} are typing…`;
  return "Several people are typing…";
}

function MessageList({
  chat,
  state,
  channel,
  messages,
  pending,
  people,
  editing,
  setEditing,
  workspaceId,
}: {
  chat: Chat;
  state: ChatState;
  channel: Channel;
  messages?: Message[];
  pending: Pending[];
  people: { id: string; name: string }[];
  editing?: number;
  setEditing: (id?: number) => void;
  workspaceId: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  const atBottom = useRef(true);
  /** How far the top of what's shown is from the bottom of the list. */
  const fromBottom = useRef(0);
  const shownFirst = useRef<number | undefined>(undefined);
  const count = messages?.length ?? 0;
  const firstId = messages?.[0]?.id;

  // Older messages arriving at the top keep what's on screen in place; new
  // ones at the bottom are followed if you were at the bottom. The
  // browser's own anchoring is off (overflow-anchor), so it's done once.
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const before = shownFirst.current;
    if (before !== undefined && firstId !== undefined && firstId < before) {
      el.scrollTop = el.scrollHeight - fromBottom.current;
    } else if (atBottom.current) {
      el.scrollTop = el.scrollHeight;
    }
    shownFirst.current = firstId;
    fromBottom.current = el.scrollHeight - el.scrollTop;
  }, [count, firstId, pending.length]);

  function scrolled() {
    const el = box.current;
    if (!el) return;
    atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
    fromBottom.current = el.scrollHeight - el.scrollTop;
    if (el.scrollTop < 300) chat.loadHistory(channel.id, true);
  }

  const items: ReactNode[] = [];
  let previous: Message | undefined;
  for (const message of messages ?? []) {
    const day = dayOf(message.sent_at_ms);
    if (!previous || dayOf(previous.sent_at_ms) !== day) {
      items.push(
        <div key={`day-${day}`} className="my-3 flex items-center gap-3 px-4 text-[12px] font-semibold text-ink-soft">
          <span className="h-px flex-1 bg-line" />
          {dayLabel(message.sent_at_ms)}
          <span className="h-px flex-1 bg-line" />
        </div>,
      );
      previous = undefined;
    }
    const grouped =
      !!previous &&
      previous.author_id === message.author_id &&
      message.sent_at_ms - previous.sent_at_ms < GROUP_MS &&
      !previous.work &&
      !message.work;
    items.push(
      <MessageItem
        key={message.id}
        chat={chat}
        state={state}
        message={message}
        grouped={grouped}
        people={people}
        editing={editing === message.id}
        setEditing={setEditing}
        workspaceId={workspaceId}
      />,
    );
    previous = message;
  }

  return (
    <div ref={box} onScroll={scrolled} className="min-h-0 flex-1 overflow-y-auto py-2 [overflow-anchor:none]">
      {!messages && <p className="px-4 py-6 text-center text-[14px] text-ink-soft">Loading…</p>}
      {messages && !state.older[channel.id] && (
        <p className="px-4 pt-4 pb-2 text-[14px] text-ink-soft">
          {channel.kind === "direct" ? `This is the start of your conversation with ${channelTitle(state, channel)}.` : `This is the very start of #${channel.name}.`}
        </p>
      )}
      {state.loading[channel.id] && messages && <p className="py-2 text-center text-[13px] text-ink-soft">Loading earlier messages…</p>}
      {items}
      {pending.map((p) => (
        <div key={p.client_id} className="px-4 py-0.5 pl-[60px] md:pl-[64px]">
          <div className={`break-words whitespace-pre-wrap ${p.failed ? "text-coral" : "text-ink-soft"}`}>{p.body}</div>
          {(p.failed || state.connection !== "open") && (
            <div className="flex flex-wrap gap-x-3 text-[12px]">
              <span className={p.failed ? "text-coral" : "text-ink-soft"}>{p.failed ?? "It goes once you're connected again."}</span>
              {p.failed && (
                <button type="button" className="cursor-pointer font-semibold text-blue" onClick={() => chat.resend(p.client_id)}>
                  Send again
                </button>
              )}
              <button type="button" className="cursor-pointer text-ink-soft" onClick={() => chat.forget(p.client_id)}>
                Discard
              </button>
            </div>
          )}
        </div>
      ))}
    </div>
  );
}

function MessageItem({
  chat,
  state,
  message,
  grouped,
  people,
  editing,
  setEditing,
  workspaceId,
}: {
  chat: Chat;
  state: ChatState;
  message: Message;
  grouped: boolean;
  people: { id: string; name: string }[];
  editing: boolean;
  setEditing: (id?: number) => void;
  workspaceId: string;
}) {
  const author = state.people[message.author_id];
  const mine = message.author_id === state.me;
  const [confirming, setConfirming] = useState(false);
  const [chosen, setChosen] = useState(false);
  const mentionsMe = !!state.me && !!message.mentions?.includes(state.me);
  const big = onlyEmoji(message.body);
  const actions = mine && !editing && !message.work;
  return (
    <div
      onClick={(event) => {
        if (!actions || !isTouch() || (event.target as HTMLElement).closest("a, button, textarea")) return;
        setChosen((was) => !was);
      }}
      className={`group relative flex gap-2.5 px-4 hover:bg-[#f7f9fc] ${grouped ? "py-0.5" : "pt-2 pb-0.5"} ${mentionsMe ? "bg-[#fffaeb]" : ""} ${chosen && actions ? "bg-[#f7f9fc]" : ""}`}
    >
      <div className="w-9 shrink-0">
        {!grouped && <PersonPicture person={author} workspaceId={workspaceId} size={36} />}
      </div>
      <div className="min-w-0 flex-1">
        {!grouped && (
          <div className="flex items-baseline gap-2">
            <span className="font-semibold">{author?.name ?? message.author}</span>
            {author?.agent && <span className="rounded bg-[#e8ecf2] px-1 text-[11px] font-semibold text-ink-soft">Agent</span>}
            <time className="text-[12px] text-ink-soft" dateTime={new Date(message.sent_at_ms).toISOString()}>
              {timeOf(message.sent_at_ms)}
            </time>
          </div>
        )}
        {editing ? (
          <EditBox
            initial={message.body}
            save={(body) => {
              if (body.trim() && body.trim() !== message.body) chat.edit(message.channel_id, message.id, body);
              setEditing(undefined);
            }}
            cancel={() => setEditing(undefined)}
          />
        ) : (
          <div className={big ? "text-[32px] leading-tight" : ""}>
            {message.body && formatBody(message.body, { people, me: state.me })}
            {message.edited_at_ms && <span className="text-[12px] text-ink-soft"> (edited)</span>}
          </div>
        )}
        {message.work && <WorkState work={message.work} />}
        {message.images?.map((image) => (
          <ImageCard key={image.id} image={image} workspaceId={workspaceId} />
        ))}
        {message.files?.map((file) => (
          <FileCard key={file.id} file={file} workspaceId={workspaceId} />
        ))}
        {message.reactions && message.reactions.length > 0 && (
          <div className="mt-1 flex flex-wrap gap-1">
            {message.reactions.map((r) => {
              const yours = !!state.me && r.user_ids.includes(state.me);
              return (
                <button
                  key={r.emoji}
                  type="button"
                  title={r.user_ids.map((id) => state.people[id]?.name ?? "Someone").join(", ")}
                  onClick={() => chat.react(message.channel_id, message.id, r.emoji, !yours)}
                  className={`flex cursor-pointer items-center gap-1 rounded-full border px-2 text-[13px] ${yours ? "border-blue bg-blue-wash" : "border-line bg-paper"}`}
                >
                  {r.emoji} <span className="text-[12px]">{r.user_ids.length}</span>
                </button>
              );
            })}
          </div>
        )}
        {message.replies && (
          <div className="mt-0.5 text-[13px] font-semibold text-blue">
            {message.replies.count} {message.replies.count === 1 ? "reply" : "replies"}
          </div>
        )}
        {confirming && (
          <div className="mt-1 flex items-center gap-3 rounded-md bg-coral-wash px-3 py-1.5 text-[13px]">
            Delete this message? It can't be undone.
            <button type="button" className="cursor-pointer font-semibold text-coral" onClick={() => chat.remove(message.channel_id, message.id)}>
              Delete
            </button>
            <button type="button" className="cursor-pointer" onClick={() => setConfirming(false)}>
              Cancel
            </button>
          </div>
        )}
      </div>
      {actions && (
        <div
          className={`absolute top-0 right-4 -translate-y-1/2 gap-0.5 rounded-md border border-line bg-paper p-0.5 shadow-sm group-hover:flex ${chosen ? "flex" : "hidden"}`}
        >
          <button
            type="button"
            className="min-h-7 cursor-pointer rounded px-2 py-0.5 text-[12px] hover:bg-blue-tint"
            onClick={() => {
              setChosen(false);
              setEditing(message.id);
            }}
          >
            Edit
          </button>
          <button
            type="button"
            className="min-h-7 cursor-pointer rounded px-2 py-0.5 text-[12px] text-coral hover:bg-coral-wash"
            onClick={() => {
              setChosen(false);
              setConfirming(true);
            }}
          >
            Delete
          </button>
        </div>
      )}
    </div>
  );
}

function WorkState({ work }: { work: NonNullable<Message["work"]> }) {
  const label = { working: "Working…", done: "", stopped: "Stopped", failed: "Failed" }[work.state];
  return (
    <div className="mt-1 text-[13px] text-ink-soft">
      {work.steps && work.steps.length > 0 && (
        <ul className="space-y-0.5">
          {work.steps.map((step, n) => (
            <li key={n} className="flex items-center gap-1.5">
              <span>{step.status === "done" ? "✓" : step.status === "failed" ? "✕" : "…"}</span>
              {step.title}
            </li>
          ))}
        </ul>
      )}
      {work.asking && <p className="mt-1 text-ink">Asking: {work.asking} (answer in the desktop app that runs it)</p>}
      {label && <p>{label}{work.note ? `: ${work.note}` : ""}</p>}
    </div>
  );
}

function ImageCard({ image, workspaceId }: { image: ImageInfo; workspaceId: string }) {
  const src = `/api/workspaces/${encodeURIComponent(workspaceId)}/images/${image.id}`;
  const scale = Math.min(1, 360 / Math.max(image.width, 1), 280 / Math.max(image.height, 1));
  return (
    <a href={src} target="_blank" rel="noopener noreferrer" className="mt-1 block w-fit">
      <img
        src={src}
        alt={image.name}
        loading="lazy"
        width={Math.round(image.width * scale)}
        height={Math.round(image.height * scale)}
        className="rounded-md border border-line"
      />
    </a>
  );
}

function FileCard({ file, workspaceId }: { file: FileInfo; workspaceId: string }) {
  const src = `/api/workspaces/${encodeURIComponent(workspaceId)}/files/${file.id}`;
  return (
    <a
      href={src}
      download={file.name}
      className="mt-1 flex w-fit max-w-full items-center gap-2.5 rounded-md border border-line px-3 py-2 text-ink no-underline hover:bg-blue-tint"
    >
      <span className="rounded bg-blue-wash px-1.5 py-0.5 text-[11px] font-bold text-blue-deep">
        {(file.name.split(".").pop() ?? "file").slice(0, 4).toUpperCase()}
      </span>
      <span className="min-w-0">
        <span className="block truncate text-[14px] font-semibold">{file.name}</span>
        <span className="text-[12px] text-ink-soft">{size(file.size)}</span>
      </span>
    </a>
  );
}

function size(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

// --- Writing ---

function Composer({ chat, channel, placeholder, editLast }: { chat: Chat; channel: Channel; placeholder: string; editLast: () => void }) {
  const draftKey = `yaklet:draft:${chat.workspaceId}:${channel.id}`;
  const [text, setText] = useState(() => {
    try {
      return localStorage.getItem(draftKey) ?? "";
    } catch {
      return "";
    }
  });
  const box = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    try {
      if (text) localStorage.setItem(draftKey, text);
      else localStorage.removeItem(draftKey);
    } catch {
      // A draft not kept is no great loss.
    }
  }, [text, draftKey]);
  useEffect(() => box.current?.focus(), []);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 240)}px`;
  }, [text]);

  const tooLong = [...text].length > MAX_BODY_CHARS;
  function submit() {
    if (tooLong || !text.trim()) return;
    if (chat.send(channel.id, text)) setText("");
  }
  function keyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === "Enter" && !event.shiftKey && !composing(event) && !isTouch()) {
      event.preventDefault();
      submit();
    } else if (event.key === "ArrowUp" && !text) {
      event.preventDefault();
      editLast();
    }
  }
  return (
    <div className="px-3 pb-3 md:px-4">
      <div className="flex items-end gap-2 rounded-lg border border-field bg-paper px-3 py-2 focus-within:border-blue focus-within:ring-1 focus-within:ring-blue">
        <textarea
          ref={box}
          rows={1}
          enterKeyHint={isTouch() ? "enter" : "send"}
          value={text}
          placeholder={placeholder}
          onChange={(event) => {
            setText(event.target.value);
            if (event.target.value) chat.typing(channel.id);
          }}
          onKeyDown={keyDown}
          className="max-h-60 min-h-6 flex-1 resize-none border-0 bg-transparent text-base md:text-[15px]"
          // The box round it shows it's focused; the site's focus outline
          // (styles.css, outside Tailwind's layers) would draw a second.
          style={{ outline: "none" }}
        />
        <button
          type="button"
          onClick={submit}
          disabled={!text.trim() || tooLong}
          className="cursor-pointer rounded-md bg-blue px-3 py-1 text-[14px] font-semibold text-white disabled:cursor-default disabled:opacity-40"
        >
          Send
        </button>
      </div>
      {tooLong && (
        <p className="mt-1 text-[12px] text-coral">
          {[...text].length - MAX_BODY_CHARS} characters too long.
        </p>
      )}
    </div>
  );
}

function EditBox({ initial, save, cancel }: { initial: string; save: (body: string) => void; cancel: () => void }) {
  const [text, setText] = useState(initial);
  return (
    <div className="mt-0.5">
      <textarea
        autoFocus
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && !event.shiftKey && !composing(event) && !isTouch()) {
            event.preventDefault();
            save(text);
          } else if (event.key === "Escape" && !composing(event)) {
            cancel();
          }
        }}
        className="w-full resize-y rounded-md border border-blue bg-paper px-2 py-1 text-base ring-1 ring-blue md:text-[15px]"
        style={{ outline: "none" }}
        rows={Math.min(8, text.split("\n").length + 1)}
      />
      <div className="flex gap-3 text-[12px] text-ink-soft">
        {isTouch() ? "" : "Return to save, Esc to cancel"}
        <button type="button" className="cursor-pointer font-semibold text-blue" onClick={() => save(text)}>
          Save
        </button>
        <button type="button" className="cursor-pointer" onClick={cancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}

// --- Other panes ---

function Browse({ chat, state, show }: { chat: Chat; state: ChatState; show: (pane: Pane) => void }) {
  const [problem, setProblem] = useState("");
  const publics = state.channels
    .filter((c) => c.kind === "public")
    .sort((a, b) => Number(!!a.archived) - Number(!!b.archived) || a.name.localeCompare(b.name));
  return (
    <PaneFrame title="Browse channels" back={() => show({ kind: "none" })}>
      {problem && <p className="mb-2 text-[14px] text-coral">{problem}</p>}
      <ul className="divide-y divide-line">
        {publics.map((c) => {
          const joined = !state.left.has(c.id);
          return (
            <li key={c.id} className="flex items-center gap-3 py-2">
              <button type="button" className="min-w-0 flex-1 cursor-pointer text-left" onClick={() => show({ kind: "channel", id: c.id })}>
                <span className="font-semibold">#{c.name}</span>
                {c.archived && <span className="ml-2 text-[12px] text-ink-soft">archived</span>}
                {c.topic && <span className="block truncate text-[13px] text-ink-soft">{c.topic}</span>}
              </button>
              {!c.archived && !joined && (
                <button
                  type="button"
                  className="cursor-pointer text-[14px] font-semibold text-blue"
                  onClick={() => void chat.join(c.id).then(() => show({ kind: "channel", id: c.id })).catch((e: Error) => setProblem(e.message))}
                >
                  Join
                </button>
              )}
            </li>
          );
        })}
      </ul>
    </PaneFrame>
  );
}

function NewChannel({ chat, show }: { chat: Chat; show: (pane: Pane) => void }) {
  const [name, setName] = useState("");
  const [isPrivate, setPrivate] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const tidied = name.trim() ? channelName(name) : undefined;
  async function make(event: FormEvent) {
    event.preventDefault();
    if (!tidied || typeof tidied !== "string") return;
    setBusy(true);
    setProblem("");
    try {
      // What was typed: the server tidies it the same way, and has the last word.
      const channel = await chat.createChannel(name, isPrivate);
      show({ kind: "channel", id: channel.id });
    } catch (error) {
      setProblem((error as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <PaneFrame title="Make a channel" back={() => show({ kind: "none" })}>
      <form onSubmit={make} className="max-w-md space-y-3">
        <label className="block">
          <span className="mb-1 block text-[13px] font-semibold">Name</span>
          <input
            autoFocus
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="e.g. plans"
            className="min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base"
          />
        </label>
        <p className="text-[13px] text-ink-soft">
          {typeof tidied === "string" ? `It will be called #${tidied}.` : tidied ? tidied.problem : "Lowercase, with dashes for spaces."}
        </p>
        <label className="flex cursor-pointer items-center gap-2 text-[14px]">
          <input type="checkbox" checked={isPrivate} onChange={(event) => setPrivate(event.target.checked)} />
          Private: only the people added can see it
        </label>
        {problem && <p className="text-[14px] text-coral">{problem}</p>}
        <button type="submit" disabled={busy || typeof tidied !== "string"} className="cursor-pointer rounded-lg bg-blue px-4 py-2 font-semibold text-white disabled:opacity-40">
          {busy ? "One sec…" : "Make it"}
        </button>
      </form>
    </PaneFrame>
  );
}

function NewDirect({ chat, state, show }: { chat: Chat; state: ChatState; show: (pane: Pane) => void }) {
  const [chosen, setChosen] = useState<string[]>([]);
  const [search, setSearch] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  // An agent takes messages from its owner alone, one to one, as the server
  // has it (open_direct); other people's agents aren't listed.
  const people = Object.values(state.people)
    .filter((p) => p.user_id !== state.me && !p.removed)
    .filter((p) => !p.agent || p.agent.owner_id === state.me)
    .filter((p) => !search.trim() || p.name.toLowerCase().includes(search.trim().toLowerCase()))
    .sort((a, b) => a.name.localeCompare(b.name));
  const agentChosen = chosen.some((id) => state.people[id]?.agent);
  /** Whether `person` can join those chosen: up to MAX_DIRECT_PEOPLE with
   * you, and an agent only alone. */
  const allowed = (person: Person) =>
    chosen.length === 0 || (!agentChosen && !person.agent && chosen.length < MAX_DIRECT_PEOPLE - 1);
  async function open() {
    if (!chosen.length) return;
    setBusy(true);
    setProblem("");
    try {
      const channel = await chat.openDirect(chosen);
      show({ kind: "channel", id: channel.id });
    } catch (error) {
      setProblem((error as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <PaneFrame title="Message someone" back={() => show({ kind: "none" })}>
      <div className="max-w-md space-y-3">
        {chosen.length > 0 && (
          <div className="flex flex-wrap gap-1.5">
            {chosen.map((id) => (
              <span key={id} className="flex items-center gap-1 rounded-md bg-blue-wash py-0.5 pr-1 pl-2 text-[14px] font-semibold text-blue-deep">
                {state.people[id]?.name}
                <button type="button" aria-label="Take off" className="cursor-pointer px-1" onClick={() => setChosen(chosen.filter((c) => c !== id))}>
                  ×
                </button>
              </span>
            ))}
          </div>
        )}
        <input
          autoFocus
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          placeholder="Find someone"
          className="min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base"
        />
        <ul className="max-h-80 overflow-y-auto rounded-lg border border-line">
          {people.map((p) => {
            const on = chosen.includes(p.user_id);
            return (
              <li key={p.user_id}>
                <button
                  type="button"
                  disabled={!on && !allowed(p)}
                  onClick={() => setChosen(on ? chosen.filter((c) => c !== p.user_id) : [...chosen, p.user_id])}
                  className={`flex w-full cursor-pointer items-center gap-2.5 px-3 py-1.5 text-left hover:bg-blue-tint disabled:opacity-40 ${on ? "bg-blue-wash" : ""}`}
                >
                  <PersonPicture person={p} workspaceId={chat.workspaceId} size={24} online={state.online.has(p.user_id)} />
                  <span className="flex-1 font-semibold">{p.name}</span>
                  {p.agent && <span className="text-[12px] text-ink-soft">Agent</span>}
                  {on && <span className="font-bold text-blue-deep">✓</span>}
                </button>
              </li>
            );
          })}
        </ul>
        {problem && <p className="text-[14px] text-coral">{problem}</p>}
        <button type="button" onClick={open} disabled={busy || !chosen.length} className="cursor-pointer rounded-lg bg-blue px-4 py-2 font-semibold text-white disabled:opacity-40">
          {busy ? "One sec…" : chosen.length > 1 ? "Start the group" : "Message"}
        </button>
      </div>
    </PaneFrame>
  );
}

function PaneFrame({ title, back, children }: { title: string; back: () => void; children: ReactNode }) {
  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <header className="flex min-h-12 items-center gap-2 border-b border-line px-3 md:px-4">
        <button type="button" onClick={back} className="cursor-pointer px-1 text-[18px] text-ink-soft md:hidden" aria-label="Back">
          ‹
        </button>
        <h2 className="text-[16px] font-bold">{title}</h2>
      </header>
      <div className="p-4">{children}</div>
    </div>
  );
}

function Empty({ back, children }: { back: () => void; children: ReactNode }) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center text-ink-soft">
      {children}
      <button type="button" onClick={back} className="cursor-pointer font-semibold text-blue md:hidden">
        Back
      </button>
    </div>
  );
}

function Gone({ title, body, link }: { title: string; body: string; link: { to: string; label: string } }) {
  return (
    <div className="mx-auto max-w-md p-8 text-center">
      <h1 className="text-[22px] font-bold">{title}</h1>
      <p className="mt-2 text-ink-soft">{body}</p>
      <a href={link.to} className="mt-4 inline-block font-semibold text-blue">
        {link.label}
      </a>
    </div>
  );
}

// --- Times ---

function dayOf(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
}

function dayLabel(ms: number): string {
  const d = new Date(ms);
  const today = new Date();
  const yesterday = new Date(Date.now() - 86_400_000);
  if (dayOf(ms) === dayOf(today.getTime())) return "Today";
  if (dayOf(ms) === dayOf(yesterday.getTime())) return "Yesterday";
  return d.toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
    year: d.getFullYear() === today.getFullYear() ? undefined : "numeric",
  });
}

function timeOf(ms: number): string {
  return new Date(ms).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
}
