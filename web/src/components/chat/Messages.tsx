// Messages: the open channel's, and each message's row, in the channel or
// its thread, with what can be done to it.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import type { Chat, ChatState, Pending } from "#/lib/chat";
import { channelTitle, statusOf } from "#/lib/chat";
import { formatBody, onlyEmoji } from "#/lib/format";
import type { Channel, FileInfo, ImageInfo, Message, Replies } from "#/lib/protocol";
import { EditBox } from "./Composer";
import { EmojiPicker } from "./EmojiPicker";
import { Icon, PersonPicture, StatusMark, dayLabel, dayOf, fileSize, isTouch, timeOf } from "./shared";

/** Messages from one person within this long show as one group. */
const GROUP_MS = 5 * 60 * 1000;

export type Place = "channel" | "thread";

/** What a message row needs to know beyond the message. */
export interface RowContext {
  chat: Chat;
  state: ChatState;
  channel: Channel;
  people: { id: string; name: string }[];
  workspaceId: string;
  editing?: number;
  setEditing: (id?: number) => void;
  showProfile: (userId: string) => void;
  openThread: (parentId: number) => void;
}

/** Whether `message` follows on from `previous`, under the same name. */
export function groupedWith(previous: Message | undefined, message: Message): boolean {
  return (
    !!previous &&
    previous.author_id === message.author_id &&
    message.sent_at_ms - previous.sent_at_ms < GROUP_MS &&
    dayOf(previous.sent_at_ms) === dayOf(message.sent_at_ms) &&
    !previous.work &&
    !message.work
  );
}

export function MessageList({ context, messages, pending }: { context: RowContext; messages?: Message[]; pending: Pending[] }) {
  const { chat, state, channel } = context;
  const box = useRef<HTMLDivElement>(null);
  const atBottom = useRef(true);
  /** How far the top of what's shown is from the bottom of the list. */
  const fromBottom = useRef(0);
  const shownFirst = useRef<number | undefined>(undefined);
  const count = messages?.length ?? 0;
  const firstId = messages?.[0]?.id;
  const short = !!state.newer[channel.id];

  // Older messages arriving at the top keep what's on screen in place; new
  // ones at the bottom are followed if you were at the bottom. The
  // browser's own anchoring is off (overflow-anchor), so it's done once.
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const before = shownFirst.current;
    if (before !== undefined && firstId !== undefined && firstId < before) {
      el.scrollTop = el.scrollHeight - fromBottom.current;
    } else if (atBottom.current && state.lit === undefined) {
      el.scrollTop = el.scrollHeight;
    }
    shownFirst.current = firstId;
    fromBottom.current = el.scrollHeight - el.scrollTop;
  }, [count, firstId, pending.length, state.lit]);

  // A message gone to, as from a search, is scrolled to.
  useLayoutEffect(() => {
    if (state.lit === undefined) return;
    const row = box.current?.querySelector<HTMLElement>(`[data-message="${state.lit}"]`);
    if (!row) return;
    row.scrollIntoView({ block: "center" });
    const el = box.current!;
    atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
    fromBottom.current = el.scrollHeight - el.scrollTop;
  }, [state.lit, count]);

  function scrolled() {
    const el = box.current;
    if (!el) return;
    atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
    fromBottom.current = el.scrollHeight - el.scrollTop;
    if (el.scrollTop < 300) chat.loadHistory(channel.id, true);
    if (short && el.scrollHeight - el.scrollTop - el.clientHeight < 300) chat.loadNewer(channel.id);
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
    }
    items.push(<MessageItem key={message.id} context={context} message={message} grouped={groupedWith(previous, message)} place="channel" />);
    previous = message;
  }

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div ref={box} onScroll={scrolled} className="min-h-0 flex-1 overflow-y-auto py-2 [overflow-anchor:none]">
        {!messages && <p className="px-4 py-6 text-center text-[14px] text-ink-soft">Loading…</p>}
        {messages && !state.older[channel.id] && (
          <p className="px-4 pt-4 pb-2 text-[14px] text-ink-soft">
            {channel.kind === "direct"
              ? `This is the start of your conversation with ${channelTitle(state, channel)}.`
              : `This is the very start of #${channel.name}.${messages.length ? "" : " Say hello."}`}
          </p>
        )}
        {state.loading[channel.id] && messages && <p className="py-2 text-center text-[13px] text-ink-soft">Loading earlier messages…</p>}
        {items}
        {state.loadingNewer[channel.id] && <p className="py-2 text-center text-[13px] text-ink-soft">Loading later messages…</p>}
        {!short && pending.map((p) => <PendingRow key={p.client_id} chat={chat} state={state} pending={p} />)}
      </div>
      {short && (
        <div className="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center">
          <button
            type="button"
            onClick={() => chat.jumpToPresent(channel.id)}
            className="pointer-events-auto cursor-pointer rounded-full bg-blue px-4 py-1.5 text-[13px] font-semibold text-white shadow-md"
          >
            Jump to recent messages
          </button>
        </div>
      )}
    </div>
  );
}

/** A message sent and not yet back, or refused. */
export function PendingRow({ chat, state, pending }: { chat: Chat; state: ChatState; pending: Pending }) {
  return (
    <div className="px-4 py-0.5 pl-[60px] md:pl-[62px]">
      <div className={`break-words whitespace-pre-wrap ${pending.failed ? "text-coral" : "text-ink-soft"}`}>{pending.body}</div>
      {(pending.failed || state.connection !== "open") && (
        <div className="flex flex-wrap gap-x-3 text-[12px]">
          <span className={pending.failed ? "text-coral" : "text-ink-soft"}>{pending.failed ?? "It goes once you're connected again."}</span>
          {pending.failed && (
            <button type="button" className="cursor-pointer font-semibold text-blue" onClick={() => chat.resend(pending.client_id)}>
              Send again
            </button>
          )}
          <button type="button" className="cursor-pointer text-ink-soft" onClick={() => chat.forget(pending.client_id)}>
            Discard
          </button>
        </div>
      )}
    </div>
  );
}

export function MessageItem({ context, message, grouped, place }: { context: RowContext; message: Message; grouped: boolean; place: Place }) {
  const { chat, state, channel, people, workspaceId, editing, setEditing, showProfile, openThread } = context;
  const author = state.people[message.author_id];
  const me = state.me;
  const mine = message.author_id === me;
  const myAgents = !!author?.agent && author.agent.owner_id === me;
  const saved = state.saved.has(message.id);
  const pinned = !!message.pinned_by;
  const threadable = place === "channel" && !message.parent_id;
  const isEditing = editing === message.id;
  const [confirming, setConfirming] = useState(false);
  const [chosen, setChosen] = useState(false);
  const [picker, setPicker] = useState<HTMLElement | null>(null);
  const mentionsMe = !!me && !!message.mentions?.includes(me);
  // New to you since you last read the channel, and someone else's.
  const freshMention = mentionsMe && !mine && state.freshAfter !== undefined && message.id > state.freshAfter;
  const lit = state.lit === message.id;
  const big = onlyEmoji(message.body);
  const status = statusOf(state, message.author_id);
  const showBar = !isEditing;

  // Tapped elsewhere on a phone: the buttons go.
  useEffect(() => {
    if (!chosen) return;
    const away = (event: PointerEvent) => {
      if (!(event.target as HTMLElement).closest(`[data-message="${message.id}"]`)) setChosen(false);
    };
    document.addEventListener("pointerdown", away);
    return () => document.removeEventListener("pointerdown", away);
  }, [chosen, message.id]);

  function react(emoji: string) {
    setPicker(null);
    setChosen(false);
    chat.toggleReaction(message, emoji);
  }

  const button = (label: string, icon: Parameters<typeof Icon>[0]["name"], onClick: (el: HTMLElement) => void, on = false) => (
    <button
      type="button"
      title={label}
      aria-label={label}
      aria-pressed={on || undefined}
      onClick={(event) => onClick(event.currentTarget)}
      className={`flex size-8 cursor-pointer items-center justify-center rounded-md text-ink-soft hover:bg-blue-tint ${on ? "bg-blue-wash" : ""}`}
    >
      <Icon name={icon} />
    </button>
  );

  return (
    <div
      data-message={message.id}
      onClick={(event) => {
        if (!showBar || !isTouch() || (event.target as HTMLElement).closest("a, button, textarea, input")) return;
        setChosen((was) => !was);
      }}
      className={`group relative flex gap-2.5 px-4 transition-colors duration-700 hover:bg-[#f7f9fc] ${grouped ? "py-0.5" : "pt-2 pb-0.5"} ${lit ? "bg-[#fff3c4]" : freshMention ? "bg-[#fffaeb]" : ""} ${chosen ? "bg-[#f7f9fc]" : ""}`}
    >
      <div className="w-9 shrink-0">
        {!grouped && <PersonPicture person={author} workspaceId={workspaceId} size={36} onClick={() => showProfile(message.author_id)} />}
      </div>
      <div className="min-w-0 flex-1">
        {!grouped && (
          <div className="flex items-baseline gap-1.5">
            <button type="button" className="cursor-pointer truncate font-semibold hover:underline" onClick={() => showProfile(message.author_id)}>
              {author?.name ?? message.author}
            </button>
            <StatusMark status={status} />
            {author?.agent && <span className="rounded bg-[#e8ecf2] px-1 text-[11px] font-semibold text-ink-soft">Agent</span>}
            <time className="shrink-0 text-[12px] text-ink-soft" dateTime={new Date(message.sent_at_ms).toISOString()}>
              {timeOf(message.sent_at_ms)}
            </time>
          </div>
        )}
        {(pinned || saved) && (
          <div className="flex items-center gap-1.5 text-[12px] text-ink-soft">
            {pinned && (
              <>
                <Icon name="pin" size={12} />
                Pinned by {message.pinned_by === me ? "you" : (state.people[message.pinned_by!]?.name ?? "someone")}
              </>
            )}
            {pinned && saved && <span>·</span>}
            {saved && (
              <span className="flex items-center gap-1 text-blue">
                <Icon name="bookmark" size={12} />
                Saved for later
              </span>
            )}
          </div>
        )}
        {isEditing ? (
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
            {message.body && formatBody(message.body, { people, me })}
            {message.edited_at_ms && <span className="text-[12px] text-ink-soft"> (edited)</span>}
          </div>
        )}
        {message.work && <WorkState work={message.work} />}
        {message.images?.map((image) => <ImageCard key={image.id} image={image} workspaceId={workspaceId} />)}
        {message.files?.map((file) => <FileCard key={file.id} file={file} workspaceId={workspaceId} />)}
        {message.reactions && message.reactions.length > 0 && (
          <div className="mt-1 flex flex-wrap gap-1">
            {message.reactions.map((r) => {
              const yours = !!me && r.user_ids.includes(me);
              return (
                <button
                  key={r.emoji}
                  type="button"
                  title={reactedWith(state, r.user_ids, r.emoji)}
                  disabled={channel.archived}
                  onClick={() => chat.react(message.channel_id, message.id, r.emoji, !yours)}
                  className={`flex h-6 cursor-pointer items-center gap-1 rounded-full border px-2 text-[14px] disabled:cursor-default ${yours ? "border-blue bg-blue-wash" : "border-line bg-paper hover:border-field"}`}
                >
                  {r.emoji}
                  <span className={`text-[12px] font-semibold tabular-nums ${yours ? "text-blue" : "text-ink-soft"}`}>{r.user_ids.length}</span>
                </button>
              );
            })}
            {!channel.archived && (
              <button
                type="button"
                title="Add a reaction"
                aria-label="Add a reaction"
                onClick={(event) => setPicker(picker ? null : event.currentTarget)}
                className="flex h-6 w-8 cursor-pointer items-center justify-center rounded-full border border-line text-ink-soft hover:border-field"
              >
                <Icon name="smile" size={14} />
              </button>
            )}
          </div>
        )}
        {threadable && message.replies && <RepliesLink context={context} message={message} replies={message.replies} />}
        {confirming && (
          <div className="mt-1 flex flex-wrap items-center gap-3 rounded-md bg-coral-wash px-3 py-1.5 text-[13px]">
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
      {showBar && (
        <div
          className={`absolute top-0 right-4 z-10 -translate-y-1/3 gap-0.5 rounded-lg border border-line bg-paper p-0.5 shadow-sm group-hover:flex ${chosen || picker ? "flex" : "hidden"}`}
        >
          {!channel.archived && threadable && button("Reply in thread", "thread", () => openThread(message.id))}
          {!channel.archived &&
            button(pinned ? "Unpin from this conversation" : "Pin to this conversation", "pin", () => chat.pin(message.channel_id, message.id, !pinned), pinned)}
          {button(saved ? "Remove from saved" : "Save for later", "bookmark", () => chat.save(message.channel_id, message.id, !saved), saved)}
          {!channel.archived && mine && !message.work &&
            button("Edit", "pencil", () => {
              setChosen(false);
              setEditing(message.id);
            })}
          {!channel.archived && (mine || myAgents) &&
            button("Delete", "trash", () => {
              setChosen(false);
              setConfirming(true);
            })}
          {!channel.archived && button("React", "smile", (el) => setPicker(picker ? null : el), !!picker)}
        </div>
      )}
      {picker && <EmojiPicker anchor={picker} onPick={react} onClose={() => setPicker(null)} />}
    </div>
  );
}

/** Who reacted with an emoji, for pointing at it. */
function reactedWith(state: ChatState, userIds: string[], emoji: string): string {
  const names = userIds.map((id) => (id === state.me ? "You" : (state.people[id]?.name ?? "Someone")));
  const list = names.length <= 2 ? names.join(" and ") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
  return `${list} reacted with ${emoji}`;
}

/** Under a message with replies: who replied, how many, and when last. */
function RepliesLink({ context, message, replies }: { context: RowContext; message: Message; replies: Replies }) {
  const { state, workspaceId, openThread } = context;
  const me = state.me ?? "";
  const open = state.thread?.channel_id === message.channel_id && state.thread.parent_id === message.id;
  const yours = message.author_id === me || replies.user_ids.includes(me);
  const fresh = yours && replies.user_ids[0] !== undefined && replies.user_ids[0] !== me && state.freshAfter !== undefined && replies.newest_id > state.freshAfter;
  const day = dayLabel(replies.newest_at_ms);
  const when = day === "Today" || day === "Yesterday" ? day.toLowerCase() : day;
  return (
    <button
      type="button"
      onClick={() => openThread(message.id)}
      className={`-ml-1 mt-1 flex max-w-full cursor-pointer items-center gap-2 rounded-md border px-1 py-0.5 text-left ${open ? "border-blue-wash bg-blue-wash" : "border-transparent hover:border-line hover:bg-paper"}`}
    >
      <span className="flex gap-0.5">
        {replies.user_ids.slice(0, 3).map((id) => (
          <PersonPicture key={id} person={state.people[id]} workspaceId={workspaceId} size={20} />
        ))}
      </span>
      <span className="shrink-0 text-[13px] font-semibold text-blue">{replies.count === 1 ? "1 reply" : `${replies.count} replies`}</span>
      {fresh && <span aria-label="new" className="size-[7px] shrink-0 rounded-full bg-blue" />}
      <span className="min-w-0 truncate text-[12px] text-ink-soft">
        Last reply {when} at {timeOf(replies.newest_at_ms)}
      </span>
    </button>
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
      {label && (
        <p>
          {label}
          {work.note ? `: ${work.note}` : ""}
        </p>
      )}
    </div>
  );
}

function ImageCard({ image, workspaceId }: { image: ImageInfo; workspaceId: string }) {
  const src = `/api/workspaces/${encodeURIComponent(workspaceId)}/images/${image.id}`;
  const scale = Math.min(1, 360 / Math.max(image.width, 1), 280 / Math.max(image.height, 1));
  return (
    <a href={src} target="_blank" rel="noopener noreferrer" className="mt-1 block w-fit max-w-full">
      <img
        src={src}
        alt={image.name}
        loading="lazy"
        width={Math.round(image.width * scale)}
        height={Math.round(image.height * scale)}
        className="h-auto max-w-full rounded-md border border-line"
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
        <span className="text-[12px] text-ink-soft">{fileSize(file.size)}</span>
      </span>
    </a>
  );
}
