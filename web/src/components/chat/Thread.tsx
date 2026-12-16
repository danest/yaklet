// The open thread, beside its channel (or over it on a narrow screen): the
// message it's about, its replies, and a box to reply in.
import { lazy, Suspense, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { channelTitle, typingIn } from "#/lib/chat";
import type { ChatState, Thread } from "#/lib/chat";
import { Specialists } from "./Specialists";
import { Reviewer } from "./Reviewer";
import { Composer } from "./Composer";
import { lastEditable, MessageItem, PendingRow, StopFollowing, groupedWith, rowState, useStayAtEnd } from "./Messages";
import type { Editing, RowContext } from "./Messages";
import { Icon } from "./shared";

const ThreadCapture = lazy(() => import("../knowledge/ThreadCapture"));

export function ThreadPanel({
  context,
  state,
  editing,
  thread,
  typingLine,
  blocked,
}: {
  context: RowContext;
  state: ChatState;
  editing?: Editing;
  thread: Thread;
  typingLine: (names: string[]) => string;
  blocked?: string;
}) {
  const { chat, channel } = context;
  const [capturing, setCapturing] = useState<number>();
  const [toolsFor, setToolsFor] = useState<number>();
  const toolsOpen = toolsFor === thread.parent_id;
  const toolsButton = useRef<HTMLButtonElement>(null);
  const canCapture = thread.loaded && channel.kind === "public" && !channel.shared_with?.length &&
    !channel.member_ids.length && state.me && state.people[state.me] && !state.people[state.me].guest;
  const box = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const atBottom = useRef(true);
  const lit = useRef(state.lit);
  lit.current = state.lit;
  const [holdAtEnd] = useState(() => () => lit.current !== undefined);
  useStayAtEnd(box, content, atBottom, holdAtEnd);
  const [stopFollowing] = useState(() => () => {
    atBottom.current = false;
  });
  const pending = state.pending.filter((p) => p.channel_id === thread.channel_id && p.parent_id === thread.parent_id);
  const typing = typingIn(state, thread.channel_id, thread.parent_id);
  const place = channel.kind === "direct" ? channelTitle(state, channel) : `#${channel.name}`;
  const count = thread.replies.length;

  // Esc closes it, unless something in it is using Esc already, or it's
  // ending an input method's conversion.
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
      // Focus can fall back to the document when a dialog button disappears.
      if (document.querySelector("dialog[open]")) return;
      if (toolsOpen) {
        setToolsFor(undefined);
        toolsButton.current?.focus();
        return;
      }
      chat.closeThread();
    };
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  }, [chat, toolsOpen]);

  // Opened at the end; new replies followed if the end was in view.
  useLayoutEffect(() => {
    const el = box.current;
    if (el && atBottom.current && state.lit === undefined) el.scrollTop = el.scrollHeight;
  }, [count, pending.length, thread.loaded, state.lit]);

  useLayoutEffect(() => {
    if (state.lit === undefined) return;
    box.current?.querySelector<HTMLElement>(`[data-message="${state.lit}"]`)?.scrollIntoView({ block: "center" });
  }, [state.lit, count]);

  const items: ReactNode[] = [];
  let previous = undefined as (typeof thread.replies)[number] | undefined;
  for (const reply of thread.replies) {
    items.push(
      <MessageItem
        key={reply.id}
        context={context}
        message={reply}
        grouped={groupedWith(previous, reply)}
        place="thread"
        {...rowState(state, reply, "thread", editing, reply === thread.replies.at(-1))}
      />,
    );
    previous = reply;
  }

  return (
    <aside aria-label="Thread" className="flex min-h-0 flex-1 flex-col">
      <header className="flex min-h-11 shrink-0 items-center gap-1 border-b border-line pr-2 pl-4">
        <div className="@container flex min-w-0 flex-1">
          <div className="flex min-w-0 flex-col justify-center leading-tight @min-[10rem]:flex-row @min-[10rem]:items-baseline @min-[10rem]:gap-2">
            <h2 className="text-[14px] font-semibold">Thread</h2>
            <span title={place} className="truncate text-xs text-ink-soft">{place}</span>
          </div>
        </div>
        {canCapture && thread.parent && !channel.archived && (
          <div className="shrink-0 text-[13px]"><Specialists key={thread.parent_id} chat={chat} state={state} seed={thread.parent.body} /></div>
        )}
        {canCapture && thread.parent && (
          <button type="button" ref={toolsButton} title="Thread tools" aria-label="Thread tools" aria-expanded={toolsOpen}
            className="flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-md text-ink-soft hover:bg-blue-tint aria-expanded:bg-blue-wash aria-expanded:text-blue"
            onClick={() => setToolsFor(toolsOpen ? undefined : thread.parent_id)}>
            <Icon name="more" size={18} />
          </button>
        )}
        {canCapture && capturing === thread.parent_id && thread.parent && (
          <Suspense fallback={<span>Opening…</span>}>
            <ThreadCapture workspace={context.workspaceId} channel={channel.name} messages={[thread.parent, ...thread.replies]}
              close={() => setCapturing(undefined)}
              saved={() => { setCapturing(undefined); chat.showNotice("Saved to Company knowledge."); }} />
          </Suspense>
        )}
        <button
          type="button"
          onClick={() => chat.closeThread()}
          title="Close (Esc)"
          aria-label="Close the thread"
          className="flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-md text-ink-soft hover:bg-blue-tint"
        >
          <Icon name="close" />
        </button>
      </header>
      {canCapture && state.me && thread.parent && (
        <div key={thread.parent_id} className="max-h-[42%] overflow-y-auto overscroll-contain">
          {toolsOpen && (
            <button type="button" className="flex min-h-10 w-full cursor-pointer items-center gap-2 border-b border-line px-4 text-[13px] font-semibold text-blue hover:bg-blue-tint"
              onClick={() => setCapturing(thread.parent_id)}>
              <Icon name="bookmark" size={14} />Save to Knowledge
            </button>
          )}
          {!channel.archived && (
            <Reviewer toolsOpen={toolsOpen} closeTools={() => { setToolsFor(undefined); toolsButton.current?.focus(); }} state={state} chat={chat} user={state.me} workspace={context.workspaceId} thread={thread} />
          )}
        </div>
      )}
      <div
        ref={box}
        onScroll={() => {
          const el = box.current;
          if (el) atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
        }}
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain py-2"
      >
        <div ref={content} data-list>
        <StopFollowing.Provider value={stopFollowing}>
        {thread.parent ? (
          <MessageItem
            context={context}
            message={thread.parent}
            grouped={false}
            place="thread"
            {...rowState(state, thread.parent, "thread", editing, !thread.replies.length)}
          />
        ) : (
          <p className="px-4 py-6 text-center text-[14px] text-ink-soft">Loading…</p>
        )}
        <div className="flex items-center gap-2.5 px-4 pt-2.5 pb-1">
          <span className="shrink-0 text-[12px] text-ink-soft">
            {!thread.loaded ? "Loading replies…" : count === 0 ? "No replies yet" : count === 1 ? "1 reply" : `${count} replies`}
          </span>
          <span className="h-px flex-1 bg-line" />
        </div>
        {items}
        {pending.map((p) => (
          <PendingRow key={p.client_id} chat={chat} connected={state.connection === "open"} pending={p} />
        ))}
        </StopFollowing.Provider>
        </div>
      </div>
      {blocked ? (
        <p className="border-t border-line px-4 py-3 text-center text-[14px] text-ink-soft">{blocked}</p>
      ) : (
        <Composer
          key={`${thread.channel_id}/${thread.parent_id}`}
          chat={chat}
          state={state}
          channel={channel}
          parentId={thread.parent_id}
          placeholder="Reply…"
          editLast={() => {
            const last = lastEditable(thread.replies, state.me);
            if (last) context.setEditing({ id: last.id, place: "thread" });
          }}
        />
      )}
      <div className="-mt-2 min-h-5 px-4 pb-1 text-[12px] text-ink-soft">
        {typing.length > 0 && typingLine(typing.map((id) => state.people[id]?.name ?? "Someone"))}
      </div>
    </aside>
  );
}
