// Messages: the open channel's, and each message's row, in the channel or
// its thread, with what can be done to it.
import { excerpt } from "#/lib/review";
import { createContext, lazy, Suspense, memo, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { ReactNode, RefObject } from "react";
import type { Chat, ChatState, Pending } from "#/lib/chat";
import { channelTitle, isolated } from "#/lib/chat";
import { recordIn } from "#/lib/workflows";
import {launch} from "#/lib/desktop";
import { useImages } from "./TeamEmoji";
import { formatBody, onlyEmoji } from "#/lib/format";
import type { Channel, Message, Person, Replies } from "#/lib/protocol";
import { AttachmentTile, EditBox } from "./Composer";
import { EmojiPicker } from "./EmojiPicker";
import { Files, Images, Previews, WorkView } from "./Media";
import { Icon, PersonPicture, StatusMark, dayLabel, dayOf, isTouch, timeOf, useRedrawAt } from "./shared";

/** Messages from one person within this long show as one group. */
const GROUP_MS = 5 * 60 * 1000;
const MessageTools = lazy(() => import("./MessageTools"));
const ChatWorkflow = lazy(() => import("#/components/workflows/ChatWorkflow"));
const ChatDraft = lazy(() => import("#/components/support/ChatDraft").then(({ ChatDraft }) => ({ default: ChatDraft })));

export type Place = "channel" | "thread";

/** A message being edited, and where: the same message shows in its
 * channel and in its thread, and only one of them edits it. */
export interface Editing {
  id: number;
  place: Place;
}

/** What every row of a list shares, unchanging while the list is shown,
 * so a row draws again only when what it shows changes. */
export interface RowContext {
  chat: Chat;
  channel: Channel;
  people: { id: string; name: string }[];
  workspaceId: string;
  setEditing: (editing?: Editing) => void;
  showProfile: (userId: string) => void;
  openThread: (parentId: number) => void;
}

/** What a row shows that changes, as values a row can be compared by. */
export function rowState(state: ChatState, message: Message, place: Place, editing: Editing | undefined, tabbable = false) {
  return {
    tabbable,
    me: state.me,
    peopleById: state.people,
    saved: state.saved.has(message.id),
    lit: state.lit === message.id,
    freshAfter: state.freshAfter,
    editing: editing?.id === message.id && editing.place === place,
    threadOpen: state.thread?.channel_id === message.channel_id && state.thread.parent_id === message.id,
  };
}

/** Keeps a list at its end as what's at the end grows (an agent's answer
 * writing itself, a link's preview arriving), if it was at the end. */
export function useStayAtEnd(box: RefObject<HTMLDivElement | null>, content: RefObject<HTMLDivElement | null>, atEnd: RefObject<boolean>, hold: () => boolean, moved?: () => void) {
  useEffect(() => {
    const el = box.current;
    const inner = content.current;
    if (!el || !inner || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => {
      if (atEnd.current && !hold()) el.scrollTop = el.scrollHeight;
      moved?.();
    });
    observer.observe(inner);
    return () => observer.disconnect();
  }, [box, content, atEnd, hold, moved]);
}

/** Look back only when the up-arrow shortcut is actually used. */
export function lastEditable(messages: Message[] | undefined, me?: string): Message | undefined {
  if (!messages || !me) return;
  for (let i = messages.length - 1; i >= 0; i--) {
    if (messages[i].author_id === me && !messages[i].work) return messages[i];
  }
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

export function MessageList({ context, state, editing, messages, pending }: { context: RowContext; state: ChatState; editing?: Editing; messages?: Message[]; pending: Pending[] }) {
  const { chat, channel } = context;
  const box = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const atBottom = useRef(true);
  const lit = useRef(state.lit);
  lit.current = state.lit;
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

  const [holdAtEnd] = useState(() => () => lit.current !== undefined);
  const [measure] = useState(() => () => {
    const el = box.current;
    if (el) fromBottom.current = el.scrollHeight - el.scrollTop;
  });
  useStayAtEnd(box, content, atBottom, holdAtEnd, measure);
  const [stopFollowing] = useState(() => () => {
    atBottom.current = false;
  });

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
        <div key={`day-${day}`} className="my-2 flex items-center gap-3 px-4 text-[12px] font-medium text-ink-soft">
          <span className="h-px flex-1 bg-line" />
          {dayLabel(message.sent_at_ms)}
          <span className="h-px flex-1 bg-line" />
        </div>,
      );
    }
    items.push(
      <MessageItem
        key={message.id}
        context={context}
        message={message}
        grouped={groupedWith(previous, message)}
        place="channel"
        {...rowState(state, message, "channel", editing, message === messages?.at(-1))}
      />,
    );
    previous = message;
  }

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div ref={box} onScroll={scrolled} className="min-h-0 flex-1 overflow-y-auto overscroll-contain py-2 [overflow-anchor:none]">
        <div ref={content} data-list>
        <StopFollowing.Provider value={stopFollowing}>
        {!messages && <p className="px-4 py-6 text-center text-[14px] text-ink-soft">Loading…</p>}
        {messages && !messages.length && !state.older[channel.id] && (
          <p className="px-4 pt-4 pb-2 text-[14px] text-ink-soft">
            {channel.kind === "direct"
              ? `This is the start of your conversation with ${channelTitle(state, channel)}.`
              : `Say hello in #${channel.name}.`}
          </p>
        )}
        {state.loading[channel.id] && messages && <p className="py-2 text-center text-[13px] text-ink-soft">Loading earlier messages…</p>}
        {items}
        {state.loadingNewer[channel.id] && <p className="py-2 text-center text-[13px] text-ink-soft">Loading later messages…</p>}
        {!short && pending.map((p) => <PendingRow key={p.client_id} chat={chat} connected={state.connection === "open"} pending={p} />)}
        </StopFollowing.Provider>
        </div>
      </div>
      {short && (
        <div className="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center">
          <button
            type="button"
            onClick={() => chat.jumpToPresent(channel.id)}
            className="floating appear pressable pointer-events-auto origin-bottom cursor-pointer rounded-full bg-blue px-4 py-1.5 text-[13px] font-semibold text-white"
          >
            Jump to recent messages
          </button>
        </div>
      )}
    </div>
  );
}

/** A message sent and not yet back, or refused. */
export function PendingRow({ chat, connected, pending }: { chat: Chat; connected: boolean; pending: Pending }) {
  return (
    <div className="px-4 py-0.5 pl-[60px] md:pl-[62px]">
      {pending.body && <div className={`break-words whitespace-pre-wrap ${pending.failed ? "text-coral" : "text-ink-soft"}`}>{pending.body}</div>}
      {pending.attachments && (
        <ul className="flex flex-wrap gap-2 py-1">
          {pending.attachments.map((attachment) => (
            <AttachmentTile key={attachment.key} attachment={attachment} />
          ))}
        </ul>
      )}
      {(pending.failed || !connected) && (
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

export const MessageItem = memo(function MessageItem({
  context,
  message,
  grouped,
  place,
  me,
  peopleById,
  saved,
  lit,
  freshAfter,
  editing: isEditing,
  threadOpen,
  tabbable,
}: {
  context: RowContext;
  message: Message;
  grouped: boolean;
  place: Place;
} & ReturnType<typeof rowState>) {
  const { chat, channel, people, workspaceId, setEditing, showProfile, openThread } = context;
  const author = peopleById[message.author_id];
  const mine = message.author_id === me;
  const myAgents = !!author?.agent && author.agent.owner_id === me;
  const pinned = !!message.pinned_by;
  const threadable = place === "channel" && !message.parent_id;
  const [quote, setQuote] = useState("");
  const [tools, setTools] = useState(() => {
    const target=launch()?.message;
    return !!target && message.id===target.id && target.channel_id===message.channel_id;
  });
  const [confirming, setConfirming] = useState(false);
  const [chosen, setChosen] = useState(false);
  const [picker, setPicker] = useState<HTMLElement | null>(null);
  const images = useImages();
  const mentionsMe = !!me && !!message.mentions?.includes(me);
  // New to you since you last read the channel, and someone else's.
  const freshMention = mentionsMe && !mine && freshAfter !== undefined && message.id > freshAfter;
  const big = onlyEmoji(message.body);
  const status = author?.status && (author.status.until_ms === undefined || author.status.until_ms > Date.now()) ? author.status : undefined;
  // Drawn again as the status ends: the row isn't, otherwise, by changes
  // elsewhere.
  useRedrawAt(status?.until_ms);
  const showBar = !isEditing;
  const record = !author?.agent && !isEditing && me && !peopleById[me]?.guest && recordIn(message.body ?? "");
  const [running, setRunning] = useState(false);
  const [drafting, setDrafting] = useState(false);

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
      // One stop for Tab, the newest message; ↑ and ↓ go between messages
      // from there, as Slack's do, and what can be done to one shows.
      role="article"
      aria-label={`${author?.name ?? message.author}, ${timeOf(message.sent_at_ms)}`}
      tabIndex={tabbable ? 0 : -1}
      onKeyDown={(event) => {
        if (event.target !== event.currentTarget || (event.key !== "ArrowUp" && event.key !== "ArrowDown")) return;
        const rows = [...(event.currentTarget.closest("[data-list]")?.querySelectorAll<HTMLElement>("[data-message]") ?? [])];
        const next = rows[rows.indexOf(event.currentTarget) + (event.key === "ArrowUp" ? -1 : 1)];
        if (!next) return;
        event.preventDefault();
        next.focus();
      }}
      onClick={(event) => {
        if (!showBar || !isTouch() || (event.target as HTMLElement).closest("a, button, textarea, input")) return;
        setChosen((was) => !was);
      }}
      className={`group relative isolate flex gap-2.5 px-4 hover:bg-ground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-blue ${grouped ? "py-0.5" : "pt-2 pb-0.5"} ${freshMention ? "bg-amber-100" : ""} ${chosen ? "bg-ground" : ""}`}
    >
      {/* Where a jump landed, fading after a moment. Under the row's text
          rather than its own colour, so hovering a row changes it at once
          instead of taking the fade's 700 ms. */}
      <span aria-hidden="true" className={`pointer-events-none absolute inset-0 -z-10 bg-amber-100 transition-opacity duration-700 ${lit ? "opacity-100" : "opacity-0"}`} />
      <div className="w-8 shrink-0">
        {!grouped && <PersonPicture person={author} workspaceId={workspaceId} size={32} onClick={() => showProfile(message.author_id)} />}
      </div>
      <div className="min-w-0 flex-1">
        {!grouped && (
          <div className="flex items-baseline gap-1.5">
            <button type="button" className="cursor-pointer truncate font-semibold hover:underline" onClick={() => showProfile(message.author_id)}>
              {author?.name ?? message.author}
            </button>
            <StatusMark status={status} />
            {(author?.agent || author?.app) && <span className="rounded bg-line px-1 text-[11px] font-semibold text-ink-soft">{author.agent ? "Agent" : "App"}</span>}
            {author?.external && (
              <span data-org className="truncate rounded bg-blue-wash px-1 text-[11px] font-semibold text-blue-deep" title={`From ${author.external}, another organization`}>
                {author.external}
              </span>
            )}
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
                Pinned by {message.pinned_by === me ? "you" : (peopleById[message.pinned_by!]?.name ?? "someone")}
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
          // An agent's answer isn't folded: it's what was asked for, and
          // it's written as it's read.
          <div data-review-body><Folded foldable={!big && !message.work && foldable(message.body ?? "")} className={big ? "text-[32px] leading-tight" : ""}>
            {formatBody(message.body ?? "", {
              people,
              images,
              me,
              onMention: showProfile,
              after: message.edited_at_ms ? (
                <span key="edited" className="text-[12px] text-ink-soft">
                  {" "}
                  (edited)
                </span>
              ) : undefined,
            })}
          </Folded></div>
        )}
        {message.work && (
          <WorkView
            message={message}
            work={message.work}
            agentName={author?.name ?? message.author}
            ownerName={author?.agent ? (author.agent.owner_id === me ? "you" : (peopleById[author.agent.owner_id]?.name ?? "its owner")) : "its owner"}
          />
        )}
        {author?.agent && message.work?.state === "done" && message.body?.trim() && (
          <div className="mt-1 text-xs">
            <button type="button" className="cursor-pointer rounded px-0 py-1 font-semibold text-blue hover:bg-blue-tint"
              aria-haspopup="dialog" onClick={() => setDrafting(true)}>Use draft</button>
            {drafting && <Suspense fallback={<span className="ml-2 text-ink-soft">Opening…</span>}>
              <ChatDraft workspace={workspaceId} body={message.body} close={() => setDrafting(false)} />
            </Suspense>}
          </div>
        )}
        {record && (
          <button type="button" className="mt-1 cursor-pointer rounded px-0 py-1 text-xs font-semibold text-blue hover:bg-blue-tint"
            aria-haspopup="dialog" onClick={() => setRunning(true)}>Actions for {record} <span aria-hidden>→</span></button>
        )}
        {message.images && <Images images={message.images} workspaceId={workspaceId} />}
        {message.files && <Files files={message.files} workspaceId={workspaceId} />}
        {message.previews && <Previews previews={message.previews} workspaceId={workspaceId} />}
        {message.reactions && message.reactions.length > 0 && (
          <div className="mt-1 flex flex-wrap gap-1">
            {message.reactions.map((r) => {
              const yours = !!me && r.user_ids.includes(me);
              return (
                <button
                  key={r.emoji}
                  type="button"
                  title={reactedWith(me, peopleById, r.user_ids, r.emoji)}
                  disabled={channel.archived}
                  onClick={() => chat.react(message.channel_id, message.id, r.emoji, !yours)}
                  className={`pressable flex h-6 cursor-pointer items-center gap-1 rounded-full border px-2 text-[14px] disabled:cursor-default ${yours ? "border-blue bg-blue-wash" : "border-line bg-paper hover:border-field"}`}
                >
                  {images?.has(r.emoji) ? <img className="size-5" src={images.get(r.emoji)} alt={r.emoji}/> : r.emoji}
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
        {threadable && message.replies && (
          <RepliesLink context={context} message={message} replies={message.replies} me={me ?? ""} peopleById={peopleById} open={threadOpen} freshAfter={freshAfter} />
        )}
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
      {tools && <Suspense fallback={null}><MessageTools quote={quote} chat={chat} message={message} close={() => setTools(false)} /></Suspense>}
      {running && <Suspense fallback={null}>
        <ChatWorkflow body={message.body ?? ""} workspace={workspaceId} close={() => setRunning(false)} />
      </Suspense>}
      {showBar && (
        <div
          onPointerDownCapture={(e) => setQuote(excerpt(message.body, window.getSelection(), e.currentTarget.closest("[data-message]")))}
          className={`floating-low absolute top-0 right-4 z-10 -translate-y-1/3 gap-0.5 rounded-lg bg-paper p-0.5 group-focus-visible:flex group-has-[:focus-visible]:flex group-hover:flex ${chosen || picker ? "flex" : "hidden"}`}
        >
          {button("Message actions", "more", () => { setChosen(false); setTools(true); })}
          {!channel.archived && threadable && button("Reply in thread", "thread", () => openThread(message.id))}
          {!channel.archived &&
            button(pinned ? "Unpin from this conversation" : "Pin to this conversation", "pin", () => chat.pin(message.channel_id, message.id, !pinned), pinned)}
          {me && !peopleById[me]?.guest && button("Start workflow", "plug", () => { setChosen(false); setRunning(true); })}
          {button(saved ? "Remove from saved" : "Save for later", "bookmark", () => chat.save(message.channel_id, message.id, !saved), saved)}
          {!channel.archived && mine && !message.work &&
            button("Edit", "pencil", () => {
              setChosen(false);
              setEditing({ id: message.id, place });
            })}
          {!channel.archived && (mine || myAgents) &&
            button("Delete", "trash", () => {
              setChosen(false);
              setConfirming(true);
            })}
          {!channel.archived && button("React", "smile", (el) => setPicker(picker ? null : el), !!picker)}
        </div>
      )}
      {picker && <EmojiPicker custom anchor={picker} onPick={react} onClose={() => setPicker(null)} />}
    </div>
  );
});

/** How tall a folded message shows, and how many lines it can run to
 * before it's folded: about fifteen and thirty. */
const FOLD_TO = 320;
const FOLD_LINES = 30;

/** Whether a message's text runs past about thirty lines, at the width the
 * messages have in this window: decided from the text, before it's drawn,
 * so a long message is never drawn whole and then folded, which would move
 * what's on screen (as when older messages load above). */
function foldable(body: string): boolean {
  if (body.length < 600 || typeof window === "undefined") return false;
  const column = window.innerWidth >= 768 ? window.innerWidth - 240 : window.innerWidth;
  const perLine = Math.max(30, (column - 72) / 7.5);
  let lines = 0;
  for (const line of body.split("\n")) lines += Math.max(1, Math.ceil(line.length / perLine));
  return lines > FOLD_LINES;
}

/** Lets a list stop following its end: opening a long message near the
 * bottom should show its next lines, not jump to its last. */
export const StopFollowing = createContext<(() => void) | undefined>(undefined);

/** A message's text, folded to its first lines with "Show more" when it's
 * long, so a pasted log or export doesn't push the conversation off the
 * screen. */
function Folded({ foldable, className, children }: { foldable: boolean; className: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const stopFollowing = useContext(StopFollowing);
  const folded = foldable && !open;
  return (
    <>
      <div
        className={`${className} ${folded ? "overflow-hidden" : ""}`}
        style={folded ? { maxHeight: FOLD_TO, maskImage: "linear-gradient(to bottom, black 75%, transparent)" } : undefined}
      >
        {children}
      </div>
      {foldable && (
        <button
          type="button"
          aria-expanded={open}
          className="mt-0.5 cursor-pointer text-[13px] font-semibold text-blue hover:underline"
          onClick={() => {
            // It grows downward from where it is.
            if (!open) stopFollowing?.();
            setOpen(!open);
          }}
        >
          {open ? "Show less" : "Show more"}
        </button>
      )}
    </>
  );
}

/** Who reacted with an emoji, for pointing at it. */
function reactedWith(me: string | undefined, people: Record<string, Person>, userIds: string[], emoji: string): string {
  const names = userIds.map((id) => (id === me ? "You" : isolated(people[id]?.name ?? "Someone")));
  const list = names.length <= 2 ? names.join(" and ") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
  return `${list} reacted with ${emoji}`;
}

/** Under a message with replies: who replied, how many, and when last. */
function RepliesLink({
  context,
  message,
  replies,
  me,
  peopleById,
  open,
  freshAfter,
}: {
  context: RowContext;
  message: Message;
  replies: Replies;
  me: string;
  peopleById: Record<string, Person>;
  open: boolean;
  freshAfter?: number;
}) {
  const { workspaceId, openThread } = context;
  const yours = message.author_id === me || replies.user_ids.includes(me);
  const fresh = yours && replies.user_ids[0] !== undefined && replies.user_ids[0] !== me && freshAfter !== undefined && replies.newest_id > freshAfter;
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
          <PersonPicture key={id} person={peopleById[id]} workspaceId={workspaceId} size={20} />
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
