// The sidebar: search, saved messages, your labels, channels and direct
// messages, and you at the bottom, with pausing notifications.
import {desktop} from "#/lib/desktop";
import { Link } from "@tanstack/react-router";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Chat, ChatState } from "#/lib/chat";
import { agentShortcuts, channelTitle, inSidebar, isGroup, landing, rowCount, statusOf } from "#/lib/chat";
import { askPermission, permission } from "#/lib/notify";
import type { Permission } from "#/lib/notify";
import { MAX_LABELS, managesPeople } from "#/lib/protocol";
import type { Channel, Label } from "#/lib/protocol";
import type { Pane } from "./ChatApp";
import { Dot, Icon, LockMark, PersonPicture, StatusMark, nextMorning, pauseNote, titleIfCut, useRedrawAt } from "./shared";

export function Sidebar({
  chat,
  state,
  workspaceId,
  workspaceName,
  guest,
  pane,
  show,
  land,
  searchBox,
}: {
  chat: Chat;
  state: ChatState;
  workspaceId: string;
  workspaceName: string;
  /** A guest can't make channels, and sees only those they're in. */
  guest: boolean;
  pane: Pane;
  show: (pane: Pane) => void;
  /** Goes to a conversation, or to none, without choosing it: one you'd
   * closed stays closed. */
  land: (id: string | undefined) => void;
  searchBox: React.ReactNode;
}) {
  const open = pane.kind === "channel" ? pane.id : undefined;
  const role = state.me ? state.people[state.me]?.role : undefined;
  const [menu, setMenu] = useState<Menu>();
  // Under a label, a conversation is there rather than in its own section.
  const labelled = new Set(state.labels.flatMap((l) => l.channel_ids ?? []));
  const shown = (c: Channel) => inSidebar(state, c, open) && !labelled.has(c.id);
  const byTitle = (a: Channel, b: Channel) => channelTitle(state, a).localeCompare(channelTitle(state, b));
  const rooms = state.channels.filter((c) => c.kind !== "direct" && shown(c)).sort((a, b) => a.name.localeCompare(b.name));
  const directs = state.channels.filter((c) => c.kind === "direct" && shown(c)).sort(byTitle);
  // The ⋯ again closes its menu.
  const openMenu = (target: MenuFor) => (at: { x: number; y: number }, opener: HTMLElement | null) =>
    setMenu((now) => (now && now.target.kind === target.kind && now.target.id === target.id ? undefined : { target, ...at, opener }));
  // Where the focus goes once the menu's choice is drawn: the row or label
  // it was for (moved, maybe, under another label), or the next row.
  const refocus = useRef<Refocus | null>(null);
  useEffect(() => {
    const want = refocus.current;
    if (!want) return;
    refocus.current = null;
    const place = want.channel ? `[data-channel="${CSS.escape(want.channel)}"]` : `[data-label="${CSS.escape(want.label ?? "")}"]`;
    document
      .querySelector(`aside nav ${place}`)
      ?.querySelector<HTMLElement>(want.main ? "button" : "button[aria-haspopup]")
      ?.focus();
  });
  const row = (c: Channel) => <Row key={c.id} state={state} channel={c} chosen={open === c.id} onClick={() => show({ kind: "channel", id: c.id })} onMenu={openMenu({ kind: "channel", id: c.id })} />;
  const agents = agentShortcuts(state, open);
  return (
    <>
      <div className="flex items-center justify-between gap-2 min-h-11 px-4">
        <h1 className="truncate text-[13px] font-semibold" onMouseEnter={titleIfCut}>
          {workspaceName}
        </h1>
        <Link to="/w/$workspaceId/settings" params={{ workspaceId }} className="shrink-0 text-[12px] font-medium text-ink-soft no-underline hover:underline">
          Settings
        </Link>
      </div>
      {searchBox}
      {!desktop() && <NotificationsPrompt />}
      <nav className="min-h-0 flex-1 overflow-y-auto overscroll-contain pb-3">
        <div className="pt-1">
          <PlainRow chosen={pane.kind === "inbox"} onClick={() => show({kind:"inbox"})} icon={<Icon name="thread" size={14}/>}>Inbox</PlainRow>
          <PlainRow chosen={pane.kind === "library"} onClick={() => show({kind:"library"})} icon={<Icon name="search" size={14}/>}>Files & search</PlainRow>
          <PlainRow chosen={pane.kind === "saved"} onClick={() => show({ kind: "saved" })} icon={<Icon name="bookmark" size={14} />}>
            Saved for later
          </PlainRow>
        </div>
        {!guest && (
          <WorkspaceTools workspaceId={workspaceId}>
            {role === "owner" && <>
              <button className={toolLink} onClick={() => show({kind:"migration"})}>Import Slack</button>
              <button className={toolLink} onClick={() => show({kind:"usage"})}>Usage & setup</button>
            </>}
          </WorkspaceTools>
        )}
        {state.labels.map((label) => {
          // Folded, only those open or with something new show.
          const rows = (label.channel_ids ?? [])
            .map((id) => state.channels.find((c) => c.id === id))
            .filter((c): c is Channel => !!c && inSidebar(state, c, open))
            .filter((c) => !label.collapsed || c.id === open || (!!state.unread[c.id] && !state.muted.has(c.id)) || rowCount(state, c) > 0)
            .sort(byTitle);
          return (
            <div key={label.id} role="group" aria-label={label.name}>
              <LabelHeading label={label} onToggle={() => chat.toggleLabel(label.id)} onMenu={openMenu({ kind: "label", id: label.id })} />
              {rows.map(row)}
            </div>
          );
        })}
        <Heading label="Channels" add={guest ? undefined : () => show({ kind: "new-channel" })} addLabel="Make a channel" />
        {rooms.map(row)}
        {/* Where closed conversations are found again, a guest's too. */}
        {(!guest || state.closed.size > 0) && (
          <PlainRow chosen={pane.kind === "browse"} onClick={() => show({ kind: "browse" })} icon="⋯">
            Browse channels
          </PlainRow>
        )}
        <Heading label="Direct messages" add={() => show({ kind: "new-direct" })} addLabel="Message someone" />
        {directs.map(row)}
        {/* Your agents, to message. They're added, and run, in the desktop app. */}
        {!guest && state.agentsOn && agents.length > 0 && (
          <>
            <Heading label="Agents" addLabel="" />
            {agents.map((agent) => (
              <PlainRow
                key={agent.user_id}
                chosen={false}
                onClick={() =>
                  void chat
                    .openDirect([agent.user_id])
                    .then((direct) => show({ kind: "channel", id: direct.id }))
                    .catch((error: Error) => chat.showNotice(error.message))
                }
                icon={<PersonPicture person={agent} workspaceId={workspaceId} size={18} online={state.online.has(agent.user_id)} />}
              >
                <span className="truncate" onMouseEnter={titleIfCut}>
                  {agent.name}
                </span>
              </PlainRow>
            ))}
          </>
        )}
        {/* As the app's: owners and admins manage people, and members
            invite them if the workspace lets everyone. In Settings. */}
        {!guest && (managesPeople(role) || state.membersCanInvite) && (
          <Link
            to="/w/$workspaceId/settings"
            params={{ workspaceId }}
            className="mx-2 mt-2 flex min-h-8 w-[calc(100%-1rem)] items-center gap-2 rounded-md px-2 text-[13px] text-ink-soft no-underline hover:bg-line"
          >
            <span className="flex w-4 justify-center">+</span> {managesPeople(role) ? "People" : "Invite people"}
          </Link>
        )}
      </nav>
      <You chat={chat} state={state} workspaceId={workspaceId} chosen={pane.kind === "profile"} onClick={() => show({ kind: "profile" })} />
      {menu && (
        <SidebarMenu
          chat={chat}
          state={state}
          menu={menu}
          close={(after) => {
            refocus.current = after !== undefined ? after : menu.target.kind === "channel" ? { channel: menu.target.id } : { label: menu.target.id };
            setMenu(undefined);
          }}
          closeChannel={(id) => {
            // The focus goes on to the next row, this one gone.
            const rows = [...document.querySelectorAll<HTMLElement>("aside nav [data-channel]")];
            const at = rows.findIndex((r) => r.dataset.channel === id);
            const next = rows[at + 1] ?? rows[at - 1];
            chat.closeChannel(id, true);
            refocus.current = next?.dataset.channel ? { channel: next.dataset.channel, main: true } : null;
            setMenu(undefined);
            // Closing the open one goes to #general, or the first not closed.
            if (open === id) land(landing(state, id));
          }}
        />
      )}
    </>
  );
}

type MenuFor = { kind: "channel"; id: string } | { kind: "label"; id: string };

/** A row's or label's menu, opened from its ⋯ or a right-click, where:
 * the top left corner, in the window. */
type Menu = {
  target: MenuFor;
  x: number;
  y: number;
  opener: HTMLElement | null;
};

type OnMenu = (at: { x: number; y: number }, opener: HTMLElement | null) => void;

/** A row (its ⋯, or with `main` the row itself) or label to focus. */
type Refocus = { channel?: string; label?: string; main?: boolean };

/** The ⋯ on a row or label: on a computer, there as it's pointed at or
 * focused; on a phone, always. */
function MoreButton({ label, chosen, onMenu }: { label: string; chosen?: boolean; onMenu: OnMenu }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      aria-haspopup="menu"
      onClick={(event) => {
        const box = event.currentTarget.getBoundingClientRect();
        onMenu({ x: box.left, y: box.bottom + 4 }, event.currentTarget);
      }}
      className={`absolute top-1 right-1 flex size-6 cursor-pointer items-center justify-center rounded-md text-ink-soft opacity-0 group-hover:opacity-100 hover:bg-line focus-visible:opacity-100 [@media(hover:none)]:static [@media(hover:none)]:size-8 [@media(hover:none)]:opacity-100 ${chosen ? "bg-blue-wash" : "bg-line [@media(hover:none)]:bg-transparent"}`}
    >
      <Icon name="more" size={14} />
    </button>
  );
}

/** A label's heading: folds its conversations away, or shows them. */
function LabelHeading({ label, onToggle, onMenu }: { label: Label; onToggle: () => void; onMenu: OnMenu }) {
  return (
    <div
      data-label={label.id}
      className="group relative mx-2 mt-2 flex items-center"
      onContextMenu={(event) => {
        event.preventDefault();
        onMenu({ x: event.clientX, y: event.clientY }, event.currentTarget.querySelector("button"));
      }}
    >
      <button
        type="button"
        aria-expanded={!label.collapsed}
        onClick={onToggle}
        className="flex min-h-8 min-w-0 flex-1 cursor-pointer items-center gap-1.5 rounded-md px-2 text-left text-[12px] font-semibold text-ink-soft group-hover:bg-line"
      >
        <Icon name={label.collapsed ? "chevron-right" : "chevron-down"} size={12} />
        <span className="truncate" onMouseEnter={titleIfCut}>
          {label.name}
        </span>
      </button>
      <MoreButton label={`More for the label ${label.name}`} onMenu={onMenu} />
    </div>
  );
}

/** What can be done with a conversation in the sidebar (put it under a
 * label, mute it, close it) or with a label (rename it, delete it). */
function SidebarMenu({
  chat,
  state,
  menu,
  close,
  closeChannel,
}: {
  chat: Chat;
  state: ChatState;
  menu: Menu;
  /** Closes the menu, the focus going to `after`, or back to what it was for. */
  close: (after?: Refocus | null) => void;
  closeChannel: (id: string) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  // While a label is named: what's typed.
  const [naming, setNaming] = useState<string>();
  const [problem, setProblem] = useState("");
  const [place, setPlace] = useState({ left: menu.x, top: menu.y });
  const { target } = menu;
  // Kept inside the window.
  useLayoutEffect(() => {
    const size = box.current?.getBoundingClientRect();
    if (!size) return;
    setPlace({
      left: Math.max(8, Math.min(menu.x, window.innerWidth - size.width - 8)),
      top: Math.max(8, Math.min(menu.y, window.innerHeight - size.height - 8)),
    });
  }, [menu.x, menu.y, naming === undefined]);
  // The first choice takes the focus, for the keyboard.
  useEffect(() => {
    if (naming === undefined) box.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus();
  }, [naming === undefined]);
  useEffect(() => {
    const press = (event: PointerEvent) => {
      const target = event.target as Node;
      // A press on the ⋯ that opened it is the start of its click, which
      // closes it.
      const opener = menu.opener?.hasAttribute("aria-haspopup") ? menu.opener : null;
      if (!box.current?.contains(target) && !opener?.contains(target)) close(null);
    };
    const key = (event: KeyboardEvent) => {
      // Esc closes it, and so does Tab, rather than leave it open behind.
      if (event.key === "Escape" || event.key === "Tab") {
        event.stopPropagation();
        event.preventDefault();
        close();
      }
    };
    document.addEventListener("pointerdown", press);
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("pointerdown", press);
      document.removeEventListener("keydown", key, true);
    };
  }, [close, menu.opener]);
  // ↑ and ↓ go between the choices.
  const arrows = (event: React.KeyboardEvent) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const items = [...(box.current?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? [])];
    if (!items.length) return;
    event.preventDefault();
    const at = items.indexOf(document.activeElement as HTMLElement);
    const next = event.key === "ArrowDown" ? (at + 1) % items.length : (at - 1 + items.length) % items.length;
    items[next].focus();
  };
  const item = (label: React.ReactNode, onClick: () => void, extra = "") => (
    <button
      type="button"
      role="menuitem"
      onClick={onClick}
      className={`flex w-full cursor-pointer items-center gap-2 px-3 py-1.5 text-left text-[13px] hover:bg-blue-tint focus-visible:bg-blue-tint ${extra}`}
    >
      {label}
    </button>
  );
  const label = target.kind === "label" ? state.labels.find((l) => l.id === target.id) : undefined;
  const current = target.kind === "channel" ? state.labels.find((l) => l.channel_ids?.includes(target.id)) : undefined;
  let body: React.ReactNode;
  if (naming !== undefined) {
    body = (
      <form
        className="px-3 py-2"
        onSubmit={(event) => {
          event.preventDefault();
          const wrong = target.kind === "channel" ? chat.newLabel(naming, target.id) : chat.renameLabel(target.id, naming);
          if (wrong) setProblem(wrong);
          else close();
        }}
      >
        <label className="mb-1 block text-[12px] font-semibold text-ink-soft" htmlFor="label-name">
          {target.kind === "channel" ? "New label" : "Rename label"}
        </label>
        <input
          id="label-name"
          autoFocus
          value={naming}
          onChange={(event) => {
            setNaming(event.target.value);
            setProblem("");
          }}
          placeholder="Projects"
          className="min-h-8 w-full rounded-md border border-field bg-paper px-2 text-base md:text-[13px]"
        />
        {problem && <p className="mt-1 text-[13px] text-coral">{problem}</p>}
        <div className="mt-2 flex gap-3 text-[13px]">
          <button type="submit" className="cursor-pointer font-semibold text-blue">
            Save
          </button>
          <button type="button" className="cursor-pointer text-ink-soft" onClick={() => close()}>
            Cancel
          </button>
        </div>
      </form>
    );
  } else if (target.kind === "label") {
    body = (
      <>
        {item("Rename label…", () => setNaming(label?.name ?? ""))}
        {item(
          "Delete label",
          () => {
            chat.deleteLabel(target.id);
            // The focus goes to what was under it, back in its place.
            const first = label?.channel_ids?.[0];
            close(first ? { channel: first, main: true } : null);
          },
          "text-coral",
        )}
      </>
    );
  } else {
    const muted = state.muted.has(target.id);
    // Your agent's conversation stays where it is, as in the app.
    const channel = state.channels.find((c) => c.id === target.id);
    const agents = channel?.kind === "direct" && channel.member_ids.length === 2 && channel.member_ids.some((id) => state.people[id]?.agent?.owner_id === state.me);
    body = (
      <>
        {state.labels.length > 0 && <p className="px-3 pt-1 pb-0.5 text-[12px] font-semibold text-ink-soft">Move to label</p>}
        {/* However many labels there are, the rest stays in reach: past
            eight, they scroll. */}
        <div className="max-h-56 overflow-y-auto">
          {state.labels.map((l) => (
            <div key={l.id}>
              {item(
                <>
                  <span className="min-w-0 flex-1 truncate" onMouseEnter={titleIfCut}>
                    {l.name}
                  </span>
                  {current?.id === l.id && <span aria-label="(here now)">✓</span>}
                </>,
                () => {
                  chat.moveToLabel(target.id, l.id);
                  close();
                },
              )}
            </div>
          ))}
        </div>
        {state.labels.length < MAX_LABELS && item("New label…", () => setNaming(""))}
        {current &&
          item("Remove from label", () => {
            chat.moveToLabel(target.id, undefined);
            close();
          })}
        <div className="my-1 h-px bg-line" />
        {item(muted ? "Unmute" : "Mute", () => {
          chat.mute(target.id, !muted);
          close();
        })}
        {!agents && item("Close", () => closeChannel(target.id))}
      </>
    );
  }
  return (
    <div
      ref={box}
      role={naming === undefined ? "menu" : "dialog"}
      aria-label={
        target.kind === "label"
          ? `Label ${label?.name ?? ""}`
          : `Conversation ${channelTitle(state, state.channels.find((c) => c.id === target.id) ?? ({ id: target.id, kind: "public", name: "", member_ids: [] } as Channel))}`
      }
      onKeyDown={arrows}
      style={{ left: place.left, top: place.top }}
      className="floating fixed z-40 w-56 rounded-lg bg-paper py-1"
    >
      {body}
    </div>
  );
}

const toolLink = "flex min-h-8 items-center gap-2 rounded-md px-2 text-[13px] text-ink-soft no-underline hover:bg-line";

function WorkspaceTools({ workspaceId, children }: { workspaceId: string; children: React.ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="mx-2">
      <button type="button" aria-label="Workspace tools" aria-expanded={open} onClick={() => setOpen(!open)}
        className="flex min-h-8 w-full cursor-pointer items-center gap-2 rounded-md px-2 text-[13px] text-ink-soft hover:bg-line">
        <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden>
          <rect x="2" y="2" width="4.5" height="4.5" rx="1" /><rect x="9.5" y="2" width="4.5" height="4.5" rx="1" />
          <rect x="2" y="9.5" width="4.5" height="4.5" rx="1" /><rect x="9.5" y="9.5" width="4.5" height="4.5" rx="1" />
        </svg>
        Workspace tools
        <span className="ml-auto"><Icon name={open ? "chevron-down" : "chevron-right"} /></span>
      </button>
      <div hidden={!open} className="ml-4 pl-2">
        {children}
        <Link to="/w/$workspaceId/knowledge" params={{ workspaceId }}
          className={toolLink}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" aria-hidden>
            <path d="M12 6Q8 3 2 5v14q6-2 10 1 4-3 10-1V5q-6-2-10 1v14" />
          </svg>
          Knowledge
        </Link>
        <Link to="/w/$workspaceId/support" params={{ workspaceId }}
          className={toolLink}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" aria-hidden>
            <path d="M3 15v-3a9 9 0 1 1 18 0v5q0 4-5 4h-4M3 11h4v7H5q-2 0-2-2zM21 11h-4v7h4" />
          </svg>
          Support
        </Link>
        <Link to="/w/$workspaceId/workflows" params={{ workspaceId }}
          className={toolLink}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" aria-hidden>
            <path d="M3 3h7v7H3zM14 14h7v7h-7zM6 10v7h8M10 6h7v8" />
          </svg>
          Workflows
        </Link>
        <Link
          to="/w/$workspaceId/integrations"
          params={{ workspaceId }}
          search={{}}
          className={toolLink}
        >
          <span className="flex w-4 justify-center">
            <Icon name="plug" size={14} />
          </span>{" "}
          Integrations
        </Link>
      </div>
    </div>
  );
}

function PlainRow({ chosen, onClick, icon, children }: { chosen: boolean; onClick: () => void; icon: React.ReactNode; children: React.ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`mx-2 flex min-h-8 w-[calc(100%-1rem)] cursor-pointer items-center gap-2 rounded-md px-2 text-left text-[13px] ${chosen ? "bg-line font-semibold text-ink" : "text-ink-soft hover:bg-line"}`}
    >
      <span className="flex w-4 justify-center">{icon}</span> {children}
    </button>
  );
}

function Heading({ label, add, addLabel }: { label: string; add?: () => void; addLabel: string }) {
  return (
    <div className="flex min-h-9 items-center justify-between px-4 pt-2">
      <span className="text-[12px] font-semibold text-ink-soft">{label}</span>
      {add && (
        <button
          type="button"
          onClick={add}
          aria-label={addLabel}
          title={addLabel}
          className="flex size-6 cursor-pointer items-center justify-center rounded-md text-[16px] text-ink-soft hover:bg-line"
        >
          +
        </button>
      )}
    </div>
  );
}

function Row({ state, channel, chosen, onClick, onMenu }: { state: ChatState; channel: Channel; chosen: boolean; onClick: () => void; onMenu: OnMenu }) {
  const unread = state.unread[channel.id];
  const muted = state.muted.has(channel.id);
  const bold = !!unread && !muted;
  const count = rowCount(state, channel);
  const group = isGroup(channel);
  const other = channel.kind === "direct" && !group ? (channel.member_ids.find((id) => id !== state.me) ?? state.me) : undefined;
  const title = channelTitle(state, channel);
  return (
    <div
      data-channel={channel.id}
      className="group relative mx-2 flex items-center"
      onContextMenu={(event) => {
        event.preventDefault();
        onMenu({ x: event.clientX, y: event.clientY }, event.currentTarget.querySelector("button"));
      }}
    >
      <button
        type="button"
        onClick={onClick}
        className={`flex min-h-8 min-w-0 flex-1 cursor-pointer items-center gap-2 rounded-md px-2 text-left text-[13px] ${!chosen && (count > 0 || bold || (other && state.people[other]?.agent)) ? "[@media(hover:hover)]:group-hover:pr-9" : ""} ${chosen ? "bg-line font-semibold text-ink" : bold ? "font-semibold text-ink group-hover:bg-line" : "text-ink-soft group-hover:bg-line"} ${muted && !chosen ? "opacity-70" : ""}`}
      >
        <span className="flex w-4 shrink-0 justify-center text-ink-soft">
          {channel.kind === "direct" ? (
            other ? (
              <Dot online={state.online.has(other)} />
            ) : (
              <span title={`${channel.member_ids.length} people`} className="flex size-4 items-center justify-center rounded bg-line text-[10px] font-bold text-ink-soft">
                {channel.member_ids.length}
              </span>
            )
          ) : channel.kind === "private" ? (
            <LockMark />
          ) : (
            "#"
          )}
        </span>
        <span className="min-w-0 truncate" onMouseEnter={titleIfCut}>
          {title}
        </span>
        {other && other !== state.me && <StatusMark status={statusOf(state, other)} />}
        {other && state.people[other]?.agent && <span className="shrink-0 rounded bg-line px-1 text-[11px] font-semibold text-ink-soft">Agent</span>}
        <span className="flex-1" />
        {muted && <Icon name="bell-off" size={12} />}
        {!chosen && count > 0 && <span className="rounded-full bg-coral px-1.5 text-[11px] font-bold text-white tabular-nums">{count > 99 ? "99+" : count}</span>}
        {!chosen && bold && count === 0 && <span aria-label="unread" className="size-[7px] shrink-0 rounded-full bg-blue" />}
      </button>
      <MoreButton label={`More for ${title}`} chosen={chosen} onMenu={onMenu} />
    </div>
  );
}

/** You, at the bottom: your profile, and pausing notifications. */
function You({ chat, state, workspaceId, chosen, onClick }: { chat: Chat; state: ChatState; workspaceId: string; chosen: boolean; onClick: () => void }) {
  const me = state.me ? state.people[state.me] : undefined;
  const [menu, setMenu] = useState(false);
  const paused = (state.pausedUntil ?? 0) > Date.now();
  const status = state.me ? statusOf(state, state.me) : undefined;
  // Drawn again once the pause or the status is over.
  useRedrawAt(paused ? state.pausedUntil : undefined);
  useRedrawAt(status?.until_ms);
  if (!me) return null;
  const note = paused ? pauseNote(state.pausedUntil!) : status ? `${status.emoji} ${status.text ?? ""}`.trim() : undefined;
  return (
    <div className="relative border-t border-line pb-[env(safe-area-inset-bottom)]">
      {menu && <PauseMenu chat={chat} paused={paused} close={() => setMenu(false)} />}
      <div className={`flex items-center gap-2 px-2 py-1.5 ${chosen ? "bg-blue-wash" : ""}`}>
        <button type="button" onClick={onClick} className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 rounded-md px-2 py-1 text-left hover:bg-line">
          <PersonPicture person={me} workspaceId={workspaceId} size={26} online={state.online.has(me.user_id)} />
          <span className="min-w-0">
            <span className="block truncate text-[13px] font-semibold" onMouseEnter={titleIfCut}>
              {me.name}
            </span>
            {note && (
              <span className="block truncate text-[12px] text-ink-soft" onMouseEnter={titleIfCut}>
                {note}
              </span>
            )}
          </span>
        </button>
        <button
          type="button"
          title="Pause notifications"
          aria-label="Pause notifications"
          aria-expanded={menu}
          onClick={() => setMenu(!menu)}
          className={`flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-md hover:bg-line ${menu ? "bg-line" : ""} ${paused ? "text-blue" : "text-ink-soft"}`}
        >
          <Icon name="moon" size={15} />
        </button>
      </div>
    </div>
  );
}

/** The choices for pausing notifications, over the bottom of the sidebar. */
function PauseMenu({ chat, paused, close }: { chat: Chat; paused: boolean; close: () => void }) {
  const menu = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const press = (event: PointerEvent) => {
      if (!menu.current?.contains(event.target as Node) && !(event.target as HTMLElement).closest("[aria-label='Pause notifications']")) close();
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
  // When each ends is worked out as it's chosen, not as the menu opens.
  const choices: [string, () => number | undefined][] = [
    ["For 30 minutes", () => Date.now() + 30 * 60 * 1000],
    ["For 1 hour", () => Date.now() + 60 * 60 * 1000],
    ["For 2 hours", () => Date.now() + 2 * 60 * 60 * 1000],
    [new Date().getHours() < 9 ? "Until 9 this morning" : "Until tomorrow morning", () => nextMorning(new Date())],
  ];
  if (paused) choices.push(["Resume notifications", () => undefined]);
  return (
    <div ref={menu} role="menu" className="floating absolute right-2 bottom-full left-2 z-30 mb-1 rounded-lg bg-paper py-1">
      <p className="px-3 py-1 text-[12px] font-semibold text-ink-soft">Pause notifications</p>
      {choices.map(([label, until]) => (
        <button
          key={label}
          type="button"
          role="menuitem"
          onClick={() => {
            chat.pause(until());
            close();
          }}
          className="block w-full cursor-pointer px-3 py-1.5 text-left text-[13px] hover:bg-blue-tint"
        >
          {label}
        </button>
      ))}
    </div>
  );
}

/** Offers to turn on notifications, until they're on or turned down. */
function NotificationsPrompt() {
  const [now, setNow] = useState<Permission>("unsupported");
  const [hidden, setHidden] = useState(false);
  useEffect(() => {
    setNow(permission());
    try {
      setHidden(localStorage.getItem("yaklet:notifications-asked") === "no");
    } catch {
      // Asked again next time, then.
    }
  }, []);
  if (now !== "default" || hidden) return null;
  return (
    <div className="mx-3 mb-2 rounded-lg bg-blue-wash px-3 py-2 text-[13px] text-blue-deep">
      Get notified of direct messages and mentions.
      <div className="mt-1 flex gap-3">
        <button type="button" className="cursor-pointer font-semibold" onClick={() => void askPermission().then(setNow)}>
          Turn on
        </button>
        <button
          type="button"
          className="cursor-pointer"
          onClick={() => {
            setHidden(true);
            try {
              localStorage.setItem("yaklet:notifications-asked", "no");
            } catch {
              // Asked again next time.
            }
          }}
        >
          Not now
        </button>
      </div>
    </div>
  );
}
