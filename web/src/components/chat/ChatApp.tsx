// The chat in the browser: channels and direct messages down the side, the
// open one's messages, its thread beside it, and a box to write in. The
// same workspace as the desktop app, over the same live connection.
import {launch} from "#/lib/desktop";
import { TeamEmoji } from "./TeamEmoji";
import { readTarget } from "#/lib/links";
import { useRouter } from "@tanstack/react-router";
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { attentionCount, channelTitle, chatFor, isGroup, landing, statusOf, typingIn, useChat } from "#/lib/chat";
import type { Chat } from "#/lib/chat";
import type { ChatState } from "#/lib/chat";
import { managesPeople } from "#/lib/protocol";
import type { Channel, Message } from "#/lib/protocol";
import { Composer, DropZone } from "./Composer";
import { lastEditable, MessageList } from "./Messages";
import type { Editing, RowContext } from "./Messages";
import type { SiteTab } from "./Pages";
import { directWith, findShortcuts } from "./shortcuts";
import type { Shortcut } from "./shortcuts";
import { Sidebar } from "./Sidebar";
import { ThreadPanel } from "./Thread";
import { Empty, Gone, Icon, LockMark, PersonPicture, Pill, StatusMark, composing, isTouch, titleIfCut } from "./shared";

// Open the live connection without first downloading every secondary view.
const AddPeople = lazy(() => import("./Panes").then((m) => ({ default: m.AddPeople })));
const Browse = lazy(() => import("./Panes").then((m) => ({ default: m.Browse })));
const ChannelDetails = lazy(() => import("./Panes").then((m) => ({ default: m.ChannelDetails })));
const NewChannel = lazy(() => import("./Panes").then((m) => ({ default: m.NewChannel })));
const NewDirect = lazy(() => import("./Panes").then((m) => ({ default: m.NewDirect })));
const Pins = lazy(() => import("./Panes").then((m) => ({ default: m.Pins })));
const Library = lazy(() => import("./Library"));
const Usage = lazy(() => import("./Usage"));
const Migration = lazy(() => import("./Migration"));
const Checklist = lazy(() => import("./Checklist"));
const Call = lazy(() => import("./Call"));
const Inbox = lazy(() => import("./Inbox"));
const Saved = lazy(() => import("./Panes").then((m) => ({ default: m.Saved })));
const SearchResults = lazy(() => import("./Panes").then((m) => ({ default: m.SearchResults })));
const ProfileCard = lazy(() => import("./Profile").then((m) => ({ default: m.ProfileCard })));
const ProfilePane = lazy(() => import("./Profile").then((m) => ({ default: m.ProfilePane })));
const PageBoundary = lazy(() => import("./Pages").then((m) => ({ default: m.PageBoundary })));
const PageTabs = lazy(() => import("./Pages").then((m) => ({ default: m.PageTabs })));
const PageView = lazy(() => import("./Pages").then((m) => ({ default: m.PageView })));
const SiteList = lazy(() => import("./Pages").then((m) => ({ default: m.SiteList })));

export type Pane =
  | { kind: "channel"; id: string; view?: "details" | "pins" | "add-people" }
  | { kind: "browse" }
  | { kind: "new-channel" }
  | { kind: "new-direct" }
  | { kind: "search" }
  | { kind: "library" }
  | { kind: "usage" }
  | { kind: "migration" }
  | { kind: "inbox" }
  | { kind: "saved" }
  | { kind: "profile" }
  | { kind: "none" };

/** How long typing in the search box pauses before it searches (SEARCH_AFTER). */
const SEARCH_AFTER_MS = 200;

function wide(): boolean {
  return window.matchMedia("(min-width: 768px)").matches;
}

export function ChatApp({ userId, workspaceId, workspaceName, guest }: { userId: string; workspaceId: string; workspaceName: string; guest: boolean }) {
  const chat = useMemo(() => chatFor(workspaceId, userId), [workspaceId, userId]);
  const router = useRouter();
  const state = useChat(chat);
  const [pane, setPane] = useState<Pane>({ kind: "none" });
  // The site last opened in each channel, which keeps a tab of its own
  // there: kept here, as a channel's pane comes and goes.
  const [recentSites, setRecentSites] = useState<Record<string, string>>({});
  const rememberSite = (channelId: string, pageId: string) => setRecentSites((was) => (was[channelId] === pageId ? was : { ...was, [channelId]: pageId }));
  const [card, setCard] = useState<string | undefined>();
  /** The channel last open, to go back to from other panes. */
  const lastChannel = useRef<string | undefined>(undefined);
  /** Where the search was started from, to go back to. */
  const beforeSearch = useRef<Pane>({ kind: "none" });
  const [searchText, setSearchText] = useState("");
  const [chosenResult, setChosenResult] = useState(0);
  /** A person or channel chosen above the messages, instead of a message:
   * who or what, so the choice doesn't move to another as the list changes. */
  const [chosenShortcut, setChosenShortcut] = useState<Shortcut | undefined>();
  /** Whether a direct message picked in search is being made. */
  const openingDirect = useRef(false);
  /** The pane and search now, for what's answered after a wait. */
  const now = useRef({ pane, searchText: "" });
  const searchTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  /** The search box over the results, on a phone, where the sidebar's is
   * hidden once the results show: typing goes on there. */
  const phoneSearch = useCallback((box: HTMLInputElement | null) => {
    // Focus on mount, including when the results have just finished loading.
    if (!box || wide() || document.activeElement === box) return;
    box.focus();
    box.setSelectionRange(box.value.length, box.value.length);
  }, []);

  useEffect(() => {
    chat.start();
    // A notification clicked: chosen, so one you'd closed is back.
    chat.onOpen = (id) => {
      setCard(undefined);
      chat.reopen(id);
      setPane({ kind: "channel", id });
    };
    // In development, to poke at from the console (and drop the connection
    // on purpose, to see what happens).
    if (import.meta.env.DEV) (window as { yakletChat?: Chat }).yakletChat = chat;
    // Leaving the tab with something on its way, the browser asks first:
    // that's the store's, for every workspace's chat (chatFor).
    // A file dropped anywhere but where files are taken would replace the
    // page, and whatever's on its way with it.
    const stray = (event: DragEvent) => {
      if ([...(event.dataTransfer?.types ?? [])].includes("Files")) event.preventDefault();
    };
    window.addEventListener("dragover", stray);
    window.addEventListener("drop", stray);
    return () => {
      window.removeEventListener("dragover", stray);
      window.removeEventListener("drop", stray);
      // A notification from it while it finishes in the background opens
      // its workspace, at that channel.
      chat.onOpen = (id) => {
        remember(workspaceId, id);
        void router.navigate({ to: "/w/$workspaceId", params: { workspaceId } });
      };
      // Closed once what's on its way has gone, as when opening Settings.
      chat.release();
    };
  }, [chat, router, workspaceId]);

  // The channel last open here, or #general, once the channels are first
  // known. Not on a phone, where the list comes first, as in the app.
  const started = useRef(false);
  const initialThread = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (started.current || !state.channels.length) return;
    started.current = true;
    const target = launch();
    if (target) {
      if (target.tool === "inbox" || target.tool === "library") { setPane({kind:target.tool}); return; }
      if ((target.tool === "migration" || target.tool === "usage") && state.people[userId]?.role === "owner") { setPane({kind:target.tool}); return; }
      if (target.room && state.channels.some(c=>c.id===target.room)) {
        initialThread.current = target.thread;
        setPane({ kind: "channel", id: target.room });
        return;
      }
      if (target.tool === "actions") return;
    }
    if (!wide()) return;
    // Not one you've closed: opening it here isn't choosing it.
    const remembered = remember(workspaceId);
    const kept = state.channels.find((c) => c.id === remembered && !c.archived && !state.closed.has(c.id));
    const open = kept?.id ?? landing(state);
    if (open) setPane({ kind: "channel", id: open });
  }, [state, workspaceId]);

  // The messages on screen: a channel's, unless one of its other views is.
  const openId = pane.kind === "channel" && !pane.view ? pane.id : undefined;
  const channelId = pane.kind === "channel" ? pane.id : undefined;
  useEffect(() => {
    chat.open(openId);
    if (openId && initialThread.current) {
      chat.openThread(openId, initialThread.current);
      initialThread.current = undefined;
    }
    if (openId) remember(workspaceId, openId);
  }, [chat, openId, workspaceId]);
  useEffect(() => {
    if (channelId) lastChannel.current = channelId;
    // A thread goes with its channel.
    const thread = chat.get().thread;
    if (thread && thread.channel_id !== channelId) chat.closeThread();
  }, [chat, channelId]);

  // What wants your attention, in the tab's title.
  const count = attentionCount(state);
  useEffect(() => {
    const was = document.title;
    document.title = `${count ? `(${count > 99 ? "99+" : count}) ` : ""}${workspaceName} · yaklet`;
    return () => {
      document.title = was;
    };
  }, [count, workspaceName]);

  const show = useCallback(
    (next: Pane) => {
      // Going somewhere from the sidebar leaves the search, and a channel
      // chosen again goes back to its newest messages.
      if (next.kind === "channel" && !next.view && pane.kind === "channel" && pane.id === next.id && chat.get().newer[next.id]) {
        chat.jumpToPresent(next.id);
      }
      if (next.kind !== "search") {
        setSearchText("");
        chat.clearSearch();
      }
      // Chosen, so one you'd closed is back in the sidebar.
      if (next.kind === "channel") chat.reopen(next.id);
      setPane(next);
    },
    [chat, pane],
  );

  /** Back from a pane: to the channel it was opened over, on a wide screen,
   * or to the list on a phone. */
  const back = useCallback(() => {
    const last = lastChannel.current;
    setPane(wide() && last && chat.get().channels.some((c) => c.id === last) ? { kind: "channel", id: last } : { kind: "none" });
  }, [chat]);

  /** Opens a message where it was said, lit up: a reply in its thread,
   * beside what it replies to. */
  const goTo = useCallback(
    (message: Pick<Message, "channel_id" | "id" | "parent_id">) => {
      // Its channel gone since, or left: nothing to open.
      if (!chat.get().channels.some((c) => c.id === message.channel_id)) return;
      setCard(undefined);
      chat.reopen(message.channel_id);
      chat.jumpTo(message.channel_id, message.parent_id ?? message.id);
      // A reply opens in its thread; anything else isn't hidden behind one.
      if (message.parent_id) chat.openThread(message.channel_id, message.parent_id, message.id);
      else chat.closeThread();
      setPane({ kind: "channel", id: message.channel_id });
    },
    [chat],
  );

  const linked = useRef(false);
  useEffect(() => {
    if (linked.current || state.connection !== "open" || !state.me) return;
    linked.current = true;
    const target = readTarget(new URL(location.href).searchParams.get("at"));
    if (!target) return;
    if (!state.channels.some(c => c.id === target.channel_id)) chat.showNotice("You don’t have access to this conversation.");
    else goTo(target);
  }, [state, chat, goTo]);

  function searchChanged(text: string) {
    setSearchText(text);
    setChosenShortcut(undefined);
    clearTimeout(searchTimer.current);
    if (!text.trim()) {
      chat.clearSearch();
      // On a phone the box is over the results: emptied, it stays there, to
      // type again, and ‹ goes back.
      if (pane.kind === "search" && wide()) setPane(beforeSearch.current);
      return;
    }
    if (pane.kind !== "search") {
      beforeSearch.current = pane;
      setPane({ kind: "search" });
    }
    searchTimer.current = setTimeout(() => {
      chat.search(text);
      setChosenResult(0);
    }, SEARCH_AFTER_MS);
  }

  function leaveSearch() {
    clearTimeout(searchTimer.current);
    setSearchText("");
    chat.clearSearch();
    if (pane.kind === "search") setPane(beforeSearch.current);
  }

  if (state.connection === "signed-out") {
    return <Gone title="You're signed out" body="Sign in again to keep chatting." link={{ to: "/signin", label: "Sign in" }} />;
  }
  if (state.connection === "switched") {
    return (
      <Gone
        title="You're signed in as someone else"
        body="Another tab signed in to yaklet as someone else. Reload to carry on as them."
        link={{ to: `/w/${workspaceId}`, label: "Reload" }}
      />
    );
  }
  if (state.connection === "removed") {
    return <Gone title={`You're no longer in ${workspaceName}`} body="Ask someone there to invite you again." link={{ to: "/", label: "Your workspaces" }} />;
  }

  const channel = channelId ? state.channels.find((c) => c.id === channelId) : undefined;
  const results = state.search?.query === searchText ? state.search.results : [];
  const shortcuts = pane.kind === "search" ? findShortcuts(searchText, state) : [];
  // Where the chosen person or channel is now, if it's still offered, and
  // the chosen message, within those shown.
  const found = chosenShortcut ? shortcuts.findIndex((s) => s.kind === chosenShortcut.kind && s.id === chosenShortcut.id) : -1;
  const shortcutAt = found >= 0 ? found : undefined;
  const resultAt = Math.min(chosenResult, Math.max(0, results.length - 1));
  useEffect(() => {
    now.current = { pane, searchText };
  });

  /** Opens what the search offered: a direct message with someone, made if
   * it's new, or a channel (one you've left shows how to join it). */
  function openShortcut(shortcut: Shortcut) {
    if (shortcut.kind === "channel") return show({ kind: "channel", id: shortcut.id });
    const direct = directWith(state, shortcut.id);
    if (direct) return show({ kind: "channel", id: direct.id });
    // Once, however often it's pressed; and opened only if you're still
    // at this search when it's made.
    if (openingDirect.current) return;
    openingDirect.current = true;
    const from = searchText;
    void chat
      .openDirect([shortcut.id])
      .then((channel) => {
        if (now.current.pane.kind === "search" && now.current.searchText === from) show({ kind: "channel", id: channel.id });
      })
      .catch((error: Error) => chat.showNotice(error.message))
      .finally(() => {
        openingDirect.current = false;
      });
  }

  const searchField = (ref?: React.Ref<HTMLInputElement>) => (
    <div className="px-3 pb-2">
      <label className="flex min-h-8 items-center gap-2 rounded-md bg-line px-2.5 text-ink-soft focus-within:ring-2 focus-within:ring-blue">
        <Icon name="search" size={14} />
        <input
          ref={ref}
          type="search"
          value={searchText}
          placeholder="Search"
          aria-label="Search messages"
          onChange={(event) => searchChanged(event.target.value)}
          onFocus={() => {
            // Back in the box with something in it: what it finds now.
            if (searchText.trim() && pane.kind !== "search") {
              beforeSearch.current = pane;
              setPane({ kind: "search" });
              chat.search(searchText);
            }
          }}
          onKeyDown={(event) => {
            if (composing(event)) return;
            if (event.key === "ArrowDown" || event.key === "ArrowUp") {
              event.preventDefault();
              // People and channels first, then the messages: ↑ from the
              // first message goes up to them, ↓ from the last back down.
              const total = shortcuts.length + results.length;
              if (!total) return;
              const step = event.key === "ArrowDown" ? 1 : -1;
              const within = (at: number) => Math.max(0, Math.min(total - 1, at + step));
              // No messages to have chosen one of: ↓ goes to the first
              // person or channel, ↑ to the last.
              const next = shortcutAt !== undefined ? within(shortcutAt) : !results.length ? (step > 0 ? 0 : shortcuts.length - 1) : within(shortcuts.length + resultAt);
              if (next < shortcuts.length) setChosenShortcut(shortcuts[next]);
              else {
                setChosenShortcut(undefined);
                setChosenResult(next - shortcuts.length);
              }
            } else if (event.key === "Enter") {
              event.preventDefault();
              // A person or channel chosen above the messages opens.
              const shortcut = shortcutAt !== undefined ? shortcuts[shortcutAt] : undefined;
              if (shortcut) return openShortcut(shortcut);
              // The chosen result, or the search right away if the results
              // aren't for what's typed yet.
              const message = results[resultAt];
              if (message && !state.search?.loading) goTo(message);
              else if (searchText.trim()) {
                clearTimeout(searchTimer.current);
                chat.search(searchText);
              }
            } else if (event.key === "Escape") {
              event.preventDefault();
              leaveSearch();
              event.currentTarget.blur();
            }
          }}
          className="min-w-0 flex-1 border-0 bg-transparent text-base text-ink md:text-[14px]"
          style={{ outline: "none" }}
        />
      </label>
    </div>
  );
  const searchBox = state.searches && searchField();

  return (
    // The whole window, under the bar. In landscape on a phone each column
    // pads itself clear of the notch, so its own colour reaches the edge:
    // the sidebar on the left, the messages on the right, or on a phone
    // the one that's showing, on both.
    <TeamEmoji key={workspaceId} workspace={workspaceId} manage={!guest && managesPeople(state.people[userId]?.role)}>
    <div data-chat-shell className="flex h-[calc(100dvh-2.25rem-env(safe-area-inset-top))] min-h-0 bg-paper">
      <aside className={`${pane.kind === "none" ? "flex" : "hidden"} w-full shrink-0 flex-col border-r border-line bg-ground pl-[env(safe-area-inset-left)] max-md:pr-[env(safe-area-inset-right)] md:flex md:w-[calc(14rem+env(safe-area-inset-left))]`}>
        <Sidebar
          chat={chat}
          state={state}
          workspaceId={workspaceId}
          workspaceName={workspaceName}
          guest={guest}
          pane={pane}
          show={show}
          land={(id) => setPane(id ? { kind: "channel", id } : { kind: "none" })}
          searchBox={searchBox}
        />
      </aside>
      <section className={`${pane.kind === "none" ? "hidden" : "flex"} min-w-0 flex-1 flex-col pr-[env(safe-area-inset-right)] max-md:pl-[env(safe-area-inset-left)] md:flex`}>
        {state.connection !== "open" && (
          <p className="bg-amber-100 px-4 py-1 text-center text-[13px] text-amber-950">{state.connection === "connecting" ? "Connecting…" : "Reconnecting…"}</p>
        )}
        {state.notice && (
          <p role="alert" className="flex items-center justify-between gap-3 bg-coral-wash px-4 py-1.5 text-[13px] text-coral">
            {state.notice}
            <button type="button" className="cursor-pointer font-semibold" onClick={() => chat.clearNotice()}>
              Dismiss
            </button>
          </p>
        )}
        <Suspense fallback={<p className="p-6 text-ink-soft">Opening…</p>}>
          {pane.kind === "channel" && channel && (
            <ChannelPane
              key={channel.id}
              chat={chat}
              state={state}
              channel={channel}
              view={pane.view}
              show={show}
              setPane={setPane}
              toList={() => setPane({ kind: "none" })}
              workspaceId={workspaceId}
              workspaceName={workspaceName}
              guest={guest}
              showProfile={setCard}
              goTo={goTo}
              recentSite={recentSites[channel.id]}
              rememberSite={(pageId) => rememberSite(channel.id, pageId)}
            />
          )}
          {pane.kind === "channel" && !channel && state.connection === "open" && (
            <Empty back={() => setPane({ kind: "none" })}>That channel is gone, or you're no longer in it.</Empty>
          )}
          {pane.kind === "none" && <p className="flex flex-1 items-center justify-center p-6 text-ink-soft">Pick a channel, or someone to talk to.</p>}
          {pane.kind === "browse" && <Browse chat={chat} state={state} show={show} back={back} />}
          {pane.kind === "new-channel" && <NewChannel chat={chat} state={state} show={show} back={back} workspaceName={workspaceName} />}
          {pane.kind === "new-direct" && <NewDirect chat={chat} state={state} show={show} back={back} />}
          {pane.kind === "library" && <Library workspace={workspaceId} state={state} back={back} open={goTo} />}
          {pane.kind === "usage" && <Usage workspace={workspaceId} back={back} />}
          {pane.kind === "migration" && <Migration workspace={workspaceId} state={state} back={back} />}
          {pane.kind === "inbox" && <Inbox workspace={workspaceId} state={state} back={back} open={goTo} />}
          {pane.kind === "saved" && <Saved chat={chat} state={state} back={back} open={goTo} />}
          {pane.kind === "profile" && <ProfilePane chat={chat} state={state} workspaceName={workspaceName} back={back} />}
          {pane.kind === "search" && (
            <SearchResults
              chat={chat}
              state={state}
              chosen={resultAt}
              setChosen={setChosenResult}
              open={goTo}
              back={leaveSearch}
              box={<div className="pt-2 md:hidden">{searchField(phoneSearch)}</div>}
              shortcuts={shortcuts}
              chosenShortcut={shortcutAt}
              setChosenShortcut={(index) => setChosenShortcut(index === undefined ? undefined : shortcuts[index])}
              openShortcut={openShortcut}
            />
          )}
        </Suspense>
      </section>
      {card && (
        <Suspense fallback={null}>
          <ProfileCard
            chat={chat}
            state={state}
            userId={card}
            workspaceName={workspaceName}
            close={() => setCard(undefined)}
            editProfile={() => {
              setCard(undefined);
              show({ kind: "profile" });
            }}
            message={(userId) => {
              setCard(undefined);
              void chat
                .openDirect([userId])
                .then((direct) => show({ kind: "channel", id: direct.id }))
                .catch((error: Error) => chat.showNotice(error.message));
            }}
          />
        </Suspense>
      )}
    </div>
    </TeamEmoji>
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

function typingLine(names: string[]): string {
  if (names.length === 1) return `${names[0]} is typing…`;
  if (names.length === 2) return `${names[0]} and ${names[1]} are typing…`;
  return "Several people are typing…";
}

/** A channel, with its messages and thread, or one of its other views. */
function ChannelPane({
  chat,
  state,
  channel,
  view,
  show,
  setPane,
  toList,
  workspaceId,
  workspaceName,
  guest,
  showProfile,
  goTo,
  recentSite,
  rememberSite,
}: {
  chat: Chat;
  state: ChatState;
  channel: Channel;
  recentSite?: string;
  rememberSite: (pageId: string) => void;
  view?: "details" | "pins" | "add-people";
  show: (pane: Pane) => void;
  setPane: (pane: Pane) => void;
  toList: () => void;
  workspaceId: string;
  workspaceName: string;
  guest: boolean;
  showProfile: (userId: string) => void;
  goTo: (message: Message) => void;
}) {
  const [editing, setEditing] = useState<Editing | undefined>();
  const toMessages = () => setPane({ kind: "channel", id: channel.id });
  const people = useMemo(() => Object.values(state.people).filter((p) => !p.removed).map((p) => ({ id: p.user_id, name: p.name })), [state.people]);
  // The same from one change to the next, so rows draw again only when what
  // they show does.
  const context: RowContext = useMemo(
    () => ({
      chat,
      channel,
      people,
      workspaceId,
      setEditing,
      showProfile,
      openThread: (parentId: number) => chat.openThread(channel.id, parentId),
    }),
    [chat, channel, people, workspaceId, showProfile],
  );

  if (view === "details") return <ChannelDetails chat={chat} state={state} channel={channel} show={show} back={toMessages} guest={guest} workspaceName={workspaceName} />;
  if (view === "add-people") return <AddPeople chat={chat} state={state} channel={channel} back={toMessages} />;
  if (view === "pins") return <Pins chat={chat} state={state} channel={channel} back={toMessages} open={goTo} />;

  const thread = state.thread?.channel_id === channel.id ? state.thread : undefined;
  // Nobody can message someone who's been removed: in a group, once
  // everyone else has been (as the server decides, removed_from_direct).
  const others = channel.member_ids.filter((id) => id !== state.me);
  const gone = channel.kind === "direct" && others.every((id) => state.people[id]?.removed);
  const goneName = others.length === 1 ? state.people[others[0]]?.name : undefined;
  const threadBlocked = channel.archived
    ? `#${channel.name} is archived, so nobody can reply.`
    : gone
      ? `${goneName ?? "Everyone else"} ${goneName ? "is" : "are"} no longer in ${workspaceName}, so you can't reply.`
      : undefined;

  // Files dropped on the channel go in its box, if anything can be said
  // in it; on the thread, in the thread's.
  const writable = !channel.archived && !gone && !(channel.kind === "public" && state.left.has(channel.id));
  const place = channel.kind === "direct" ? channelTitle(state, channel) : `#${channel.name}`;
  return (
    <div className="flex min-h-0 min-w-0 flex-1">
      <DropZone
        className={`${thread ? "hidden lg:flex" : "flex"} min-h-0 min-w-0 flex-1 flex-col`}
        label={`Drop to add to ${place}`}
        onFiles={writable ? (files) => chat.attach(channel.id, files) : undefined}
      >
        <ChannelMessages
          chat={chat}
          state={state}
          editing={editing}
          channel={channel}
          context={context}
          show={show}
          toList={toList}
          guest={guest}
          showProfile={showProfile}
          gone={gone}
          goneName={goneName}
          recentSite={recentSite}
          rememberSite={rememberSite}
        />
      </DropZone>
      {thread && (
        <DropZone
          className="flex min-h-0 w-full flex-col border-line lg:w-[42%] lg:max-w-[460px] lg:min-w-[300px] lg:border-l"
          label="Drop to add to the reply"
          onFiles={threadBlocked ? undefined : (files) => chat.attach(channel.id, files, thread.parent_id)}
        >
          <ThreadPanel context={context} state={state} editing={editing} thread={thread} typingLine={typingLine} blocked={threadBlocked} />
        </DropZone>
      )}
    </div>
  );
}

function ChannelMessages({
  chat,
  state,
  editing,
  channel,
  context,
  show,
  toList,
  guest,
  showProfile,
  gone,
  goneName,
  recentSite,
  rememberSite,
}: {
  chat: Chat;
  state: ChatState;
  editing?: Editing;
  channel: Channel;
  context: RowContext;
  recentSite?: string;
  rememberSite: (pageId: string) => void;
  show: (pane: Pane) => void;
  toList: () => void;
  guest: boolean;
  showProfile: (userId: string) => void;
  gone: boolean;
  goneName?: string;
}) {
  const [listFor, list] = useState<string>();
  const [calling, call] = useState<string>();
  useEffect(() => {
    const target=launch();
    call(target?.tool==="call" && target.room===channel.id && !guest && channel.kind==="direct" && channel.member_ids.length===2 ? channel.id : undefined);
    list(target?.tool==="checklist" && target.room===channel.id && !guest && channel.kind!=="direct" ? channel.id : undefined);
  }, [channel.id]);
  const [peopleOpen, setPeopleOpen] = useState(false);
  // Its messages, its sites, or one of them, by its tab.
  const [showing, setShowing] = useState<SiteTab>({ kind: "messages" });
  useEffect(() => setShowing({ kind: "messages" }), [channel.id]);
  const sites = channel.pages ?? [];
  // With none left, the messages: a site made later doesn't bring the list
  // back over them.
  useEffect(() => {
    if (sites.length === 0) setShowing((was) => (was.kind === "messages" ? was : { kind: "messages" }));
  }, [sites.length]);
  const page = showing.kind === "site" ? sites.find((p) => p.id === showing.id) : undefined;
  // A site that's gone, removed here or by someone else: the list of those
  // left, if any are.
  const listing = !page && showing.kind !== "messages" && sites.length > 0;
  const lastSite = sites.find((p) => p.id === recentSite);
  const showTab = (tab: SiteTab) => {
    if (tab.kind === "site") rememberSite(tab.id);
    setShowing(tab);
  };
  const messages = state.messages[channel.id];
  const pending = state.pending.filter((p) => p.channel_id === channel.id && p.parent_id === undefined);
  const typing = typingIn(state, channel.id);
  const left = channel.kind === "public" && state.left.has(channel.id);
  const title = channelTitle(state, channel);
  const group = isGroup(channel);
  // A private channel's or group's name opens the list of who's in it; a
  // direct message's, the other person's card.
  const listed = channel.kind === "private" || group;
  const other = channel.kind === "direct" && !group ? (channel.member_ids.find((id) => id !== state.me) ?? state.me) : undefined;
  const role = state.me ? state.people[state.me]?.role : undefined;
  const hasGuests = Object.values(state.people).some((p) => p.guest && !p.removed);
  const muted = state.muted.has(channel.id);
  const count = channel.member_ids.length;

  const headerButton = (label: string, icon: Parameters<typeof Icon>[0]["name"], onClick: () => void, on = false) => (
    <button
      type="button"
      title={label}
      aria-label={label}
      onClick={onClick}
      className={`pressable flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-md hover:bg-blue-tint ${on ? "text-blue" : "text-ink-soft"}`}
    >
      <Icon name={icon} />
    </button>
  );

  return (
    <>
      <header className="relative flex min-h-11 items-center gap-1.5 border-b border-line px-2 md:px-3">
        <button type="button" onClick={toList} className="size-9 shrink-0 cursor-pointer rounded-md text-[22px] text-ink-soft hover:bg-blue-tint md:hidden" aria-label="Back">
          ‹
        </button>
        <button
          type="button"
          disabled={!listed && !other}
          onClick={() => (listed ? setPeopleOpen(!peopleOpen) : other && showProfile(other))}
          className={`flex min-w-0 shrink items-center gap-1.5 rounded-md px-1.5 py-1 enabled:cursor-pointer enabled:hover:bg-blue-tint ${peopleOpen ? "bg-blue-wash" : ""}`}
        >
          <span className="flex shrink-0 items-center text-ink-soft">{channel.kind === "public" ? "#" : channel.kind === "private" ? <LockMark /> : null}</span>
          <h2 className="truncate text-[14px] font-semibold" onMouseEnter={titleIfCut}>
            {title}
          </h2>
          {other && other !== state.me && <StatusMark status={statusOf(state, other)} />}
          {listed && (
            <>
              <span className="shrink-0 text-[13px] text-ink-soft">· {count === 1 ? "1 person" : `${count} people`}</span>
              <span className="text-ink-soft">
                <Icon name="chevron-down" size={12} />
              </span>
            </>
          )}
        </button>
        {channel.archived && <Pill>Archived</Pill>}
        {!!channel.shared_with?.length && (
          <span data-shared-with title={`Shared with ${channel.shared_with.join(", ")}: people there see what's said here`}>
            <Pill tone="blue">Shared with {channel.shared_with.join(", ")}</Pill>
          </span>
        )}
        <span dir="auto" className="hidden min-w-0 flex-1 truncate text-[13px] text-ink-soft sm:block" onMouseEnter={titleIfCut}>
          {channel.topic}
        </span>
        <span className="flex-1 sm:hidden" />
        {channel.kind === "private" && !channel.archived && !guest && (
          <button type="button" className="hidden shrink-0 cursor-pointer px-1 text-[13px] font-semibold text-blue hover:underline sm:block" onClick={() => show({ kind: "channel", id: channel.id, view: "add-people" })}>
            Add people
          </button>
        )}
        {channel.kind === "public" && !channel.archived && !(channel.name === "general") && managesPeople(role) && hasGuests && (
          <button type="button" className="hidden shrink-0 cursor-pointer px-1 text-[13px] font-semibold text-blue hover:underline sm:block" onClick={() => show({ kind: "channel", id: channel.id, view: "add-people" })}>
            Add guests
          </button>
        )}
        {!guest && !channel.archived && channel.kind==="direct" && channel.member_ids.length===2 && channel.member_ids.every(id=>!state.people[id]?.agent) && <button className="cursor-pointer rounded-md px-2 py-1 text-[13px] text-ink-soft hover:bg-ground" onClick={()=>call(channel.id)}>Call</button>}
        {!guest && channel.kind!=="direct" && !channel.shared_with?.length && <button aria-label="Channel checklist" title="Channel checklist" className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-md text-ink-soft hover:bg-ground" onClick={()=>list(listFor===channel.id?undefined:channel.id)}><svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4"><path d="m1 4 2 2 3-4M8 4h7M1 11l2 2 3-4M8 11h7"/></svg></button>}
        {headerButton("Pinned messages", "pin", () => show({ kind: "channel", id: channel.id, view: "pins" }))}
        {headerButton(muted ? "Muted · click to be notified again" : "Mute: no notifications from here", muted ? "bell-off" : "bell", () => chat.mute(channel.id, !muted), muted)}
        {channel.kind !== "direct" && headerButton("Topic, name and more", "info", () => show({ kind: "channel", id: channel.id, view: "details" }))}
        {peopleOpen && listed && (
          <PeopleList
            state={state}
            channel={channel}
            workspaceId={context.workspaceId}
            close={() => setPeopleOpen(false)}
            open={(id) => {
              setPeopleOpen(false);
              showProfile(id);
            }}
            add={
              channel.kind === "private" && !channel.archived && !guest
                ? () => {
                    setPeopleOpen(false);
                    show({ kind: "channel", id: channel.id, view: "add-people" });
                  }
                : undefined
            }
          />
        )}
      </header>
      {listFor===channel.id && <Suspense fallback={null}><Checklist key={channel.id} workspace={chat.workspaceId} state={state} channel={channel} close={()=>list(undefined)}/></Suspense>}
      {calling===channel.id && <Suspense fallback={null}><Call key={channel.id} workspace={chat.workspaceId} channel={channel.id} close={()=>call(undefined)}/></Suspense>}
      {sites.length > 0 && (
        <Suspense fallback={null}>
          <PageTabs channel={channel} showing={page ? showing : listing ? { kind: "sites" } : { kind: "messages" }} recent={lastSite} choose={showTab} />
        </Suspense>
      )}
      {page ? (
        <PageBoundary key={page.id} close={() => setShowing({ kind: "messages" })}>
          <PageView chat={chat} state={state} channel={channel} page={page} close={() => setShowing({ kind: "sites" })} />
        </PageBoundary>
      ) : listing ? (
        <SiteList
          key={channel.id}
          state={state}
          channel={channel}
          takeKeys={showing.kind === "sites" && !!showing.chosen}
          open={(id) => showTab({ kind: "site", id })}
          back={() => setShowing({ kind: "messages" })}
        />
      ) : (
        <ChannelTalk
          chat={chat}
          state={state}
          editing={editing}
          channel={channel}
          context={context}
          messages={messages}
          pending={pending}
          typing={typing}
          gone={gone}
          goneName={goneName}
          left={left}
          title={title}
        />
      )}
    </>
  );
}

/** A channel's messages, who's typing, and its message box. */
function ChannelTalk({
  chat,
  state,
  editing,
  channel,
  context,
  messages,
  pending,
  typing,
  gone,
  goneName,
  left,
  title,
}: {
  chat: Chat;
  state: ChatState;
  editing?: Editing;
  channel: Channel;
  context: RowContext;
  messages: Message[] | undefined;
  pending: ChatState["pending"];
  typing: string[];
  gone: boolean;
  goneName?: string;
  left: boolean;
  title: string;
}) {
  return (
    <>
      <MessageList context={context} state={state} editing={editing} messages={messages} pending={pending} />
      <div className="min-h-5 px-4 text-[12px] text-ink-soft">{typing.length > 0 && typingLine(typing.map((id) => state.people[id]?.name ?? "Someone"))}</div>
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
          state={state}
          channel={channel}
          placeholder={channel.kind === "direct" ? `Message ${title}` : `Message #${channel.name}`}
          editLast={() => {
            const last = lastEditable(messages, state.me);
            if (last) context.setEditing({ id: last.id, place: "channel" });
          }}
        />
      )}
    </>
  );
}

/** Who's in a private channel or group, under its name: each opens their
 * card, and more can be added. */
function PeopleList({
  state,
  channel,
  workspaceId,
  close,
  open,
  add,
}: {
  state: ChatState;
  channel: Channel;
  workspaceId: string;
  close: () => void;
  open: (userId: string) => void;
  add?: () => void;
}) {
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const press = (event: PointerEvent) => {
      const target = event.target as HTMLElement;
      if (!list.current?.contains(target) && !target.closest("header button")) close();
    };
    const key = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      close();
    };
    document.addEventListener("pointerdown", press);
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("pointerdown", press);
      document.removeEventListener("keydown", key, true);
    };
  }, [close]);
  const members = [...channel.member_ids].sort((a, b) => (state.people[a]?.name ?? "").toLowerCase().localeCompare((state.people[b]?.name ?? "").toLowerCase()));
  const rows: ReactNode[] = members.map((id) => (
    <li key={id}>
      <button type="button" onClick={() => open(id)} className="flex w-full cursor-pointer items-center gap-2.5 rounded-md px-2 py-1.5 text-left hover:bg-blue-tint">
        <PersonPicture person={state.people[id]} workspaceId={workspaceId} size={24} online={state.online.has(id)} />
        <span className="min-w-0 flex-1 truncate font-semibold">
          {state.people[id]?.name ?? "Someone"}
          {state.people[id]?.external && <span className="ml-1.5 text-[12px] font-normal text-ink-soft">{state.people[id]?.external}</span>}
        </span>
        <StatusMark status={statusOf(state, id)} />
        {id === state.me && <span className="text-[12px] text-ink-soft">you</span>}
      </button>
    </li>
  ));
  return (
    <div ref={list} className="floating absolute top-full left-2 z-30 mt-1 w-72 max-w-[calc(100vw-1rem)] rounded-lg bg-paper p-1">
      <ul className="max-h-80 overflow-y-auto">{rows}</ul>
      {add && (
        <button type="button" onClick={add} className="mt-1 w-full cursor-pointer rounded-md px-2 py-1.5 text-left text-[14px] font-semibold text-blue hover:bg-blue-tint">
          Add people
        </button>
      )}
      {isTouch() && (
        <button type="button" onClick={close} className="w-full cursor-pointer rounded-md px-2 py-1.5 text-left text-[14px] text-ink-soft">
          Close
        </button>
      )}
    </div>
  );
}
