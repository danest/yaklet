// The sidebar: search, saved messages, channels and direct messages, and
// you at the bottom, with pausing notifications.
import { Link } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import type { Chat, ChatState } from "#/lib/chat";
import { channelTitle, isGroup, statusOf } from "#/lib/chat";
import { askPermission, permission } from "#/lib/notify";
import type { Permission } from "#/lib/notify";
import { managesPeople } from "#/lib/protocol";
import type { Channel } from "#/lib/protocol";
import type { Pane } from "./ChatApp";
import { Dot, Icon, LockMark, PersonPicture, StatusMark, nextMorning, pauseNote, useRedrawAt } from "./shared";

export function Sidebar({
  chat,
  state,
  workspaceId,
  workspaceName,
  guest,
  pane,
  show,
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
  searchBox: React.ReactNode;
}) {
  const open = pane.kind === "channel" ? pane.id : undefined;
  const role = state.me ? state.people[state.me]?.role : undefined;
  const rooms = state.channels
    .filter((c) => c.kind !== "direct" && !c.archived && !state.left.has(c.id))
    .sort((a, b) => a.name.localeCompare(b.name));
  const directs = state.channels
    .filter((c) => c.kind === "direct")
    .sort((a, b) => channelTitle(state, a).localeCompare(channelTitle(state, b)));
  const agents = Object.values(state.people)
    .filter((p) => p.agent?.owner_id === state.me && !p.removed)
    .sort((a, b) => a.name.localeCompare(b.name));
  return (
    <>
      <div className="flex items-center justify-between gap-2 px-4 pt-3 pb-2">
        <h1 className="truncate text-[16px] font-bold">{workspaceName}</h1>
        <Link to="/w/$workspaceId/settings" params={{ workspaceId }} className="shrink-0 text-[13px] font-medium text-blue no-underline hover:underline">
          Settings
        </Link>
      </div>
      {searchBox}
      <NotificationsPrompt />
      <nav className="min-h-0 flex-1 overflow-y-auto pb-3">
        <div className="pt-1">
          <PlainRow chosen={pane.kind === "saved"} onClick={() => show({ kind: "saved" })} icon={<Icon name="bookmark" size={14} />}>
            Saved for later
          </PlainRow>
        </div>
        <Heading label="Channels" add={guest ? undefined : () => show({ kind: "new-channel" })} addLabel="Make a channel" />
        {rooms.map((c) => (
          <Row key={c.id} state={state} channel={c} chosen={open === c.id} onClick={() => show({ kind: "channel", id: c.id })} />
        ))}
        {!guest && (
          <PlainRow chosen={pane.kind === "browse"} onClick={() => show({ kind: "browse" })} icon="⋯">
            Browse channels
          </PlainRow>
        )}
        <Heading label="Direct messages" add={() => show({ kind: "new-direct" })} addLabel="Message someone" />
        {directs.map((c) => (
          <Row key={c.id} state={state} channel={c} chosen={open === c.id} onClick={() => show({ kind: "channel", id: c.id })} />
        ))}
        {/* Your agents, to message. They're added, and run, in the desktop app. */}
        {!guest && agents.length > 0 && (
          <>
            <Heading label="Agents" addLabel="" />
            {agents.map((agent) => (
              <PlainRow
                key={agent.user_id}
                chosen={!!open && state.channels.find((c) => c.id === open)?.member_ids.includes(agent.user_id) === true && state.channels.find((c) => c.id === open)?.member_ids.length === 2}
                onClick={() =>
                  void chat
                    .openDirect([agent.user_id])
                    .then((direct) => show({ kind: "channel", id: direct.id }))
                    .catch((error: Error) => chat.showNotice(error.message))
                }
                icon={<PersonPicture person={agent} workspaceId={workspaceId} size={18} online={state.online.has(agent.user_id)} />}
              >
                <span className="truncate">{agent.name}</span>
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
            className="mx-2 mt-2 flex min-h-8 w-[calc(100%-1rem)] items-center gap-2 rounded-md px-2 text-[14px] text-ink-soft no-underline hover:bg-[#e9eef6]"
          >
            <span className="flex w-4 justify-center">+</span> {managesPeople(role) ? "People" : "Invite people"}
          </Link>
        )}
      </nav>
      <You chat={chat} state={state} workspaceId={workspaceId} chosen={pane.kind === "profile"} onClick={() => show({ kind: "profile" })} />
    </>
  );
}

function PlainRow({ chosen, onClick, icon, children }: { chosen: boolean; onClick: () => void; icon: React.ReactNode; children: React.ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`mx-2 flex min-h-8 w-[calc(100%-1rem)] cursor-pointer items-center gap-2 rounded-md px-2 text-left text-[14px] ${chosen ? "bg-blue-wash font-semibold text-blue-deep" : "text-ink-soft hover:bg-[#e9eef6]"}`}
    >
      <span className="flex w-4 justify-center">{icon}</span> {children}
    </button>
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
  // Direct messages count every message, channels only mentions; muted,
  // only mentions.
  const count = !unread ? 0 : muted || channel.kind !== "direct" ? unread.mentions : unread.messages;
  const group = isGroup(channel);
  const other = channel.kind === "direct" && !group ? (channel.member_ids.find((id) => id !== state.me) ?? state.me) : undefined;
  return (
    <button
      type="button"
      onClick={onClick}
      className={`mx-2 flex min-h-8 w-[calc(100%-1rem)] cursor-pointer items-center gap-2 rounded-md px-2 text-left text-[14px] ${chosen ? "bg-blue-wash font-semibold text-blue-deep" : bold ? "font-semibold text-ink hover:bg-[#e9eef6]" : "text-ink-soft hover:bg-[#e9eef6]"} ${muted && !chosen ? "opacity-70" : ""}`}
    >
      <span className="flex w-4 shrink-0 justify-center text-ink-soft">
        {channel.kind === "direct" ? (
          other ? (
            <Dot online={state.online.has(other)} />
          ) : (
            <span title={`${channel.member_ids.length} people`} className="flex size-4 items-center justify-center rounded bg-[#dfe5ee] text-[10px] font-bold text-ink-soft">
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
      {other && other !== state.me && <StatusMark status={statusOf(state, other)} />}
      {muted && <Icon name="bell-off" size={12} />}
      {!chosen && count > 0 && (
        <span className="rounded-full bg-coral px-1.5 text-[11px] font-bold text-white tabular-nums">{count > 99 ? "99+" : count}</span>
      )}
      {!chosen && bold && count === 0 && <span aria-label="unread" className="size-[7px] shrink-0 rounded-full bg-blue" />}
    </button>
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
    <div className="relative border-t border-line">
      {menu && <PauseMenu chat={chat} paused={paused} close={() => setMenu(false)} />}
      <div className={`flex items-center gap-2 px-2 py-1.5 ${chosen ? "bg-blue-wash" : ""}`}>
        <button type="button" onClick={onClick} className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 rounded-md px-2 py-1 text-left hover:bg-[#e9eef6]">
          <PersonPicture person={me} workspaceId={workspaceId} size={26} online={state.online.has(me.user_id)} />
          <span className="min-w-0">
            <span className="block truncate text-[14px] font-semibold">{me.name}</span>
            {note && <span className="block truncate text-[12px] text-ink-soft">{note}</span>}
          </span>
        </button>
        <button
          type="button"
          title="Pause notifications"
          aria-label="Pause notifications"
          aria-expanded={menu}
          onClick={() => setMenu(!menu)}
          className={`flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-md hover:bg-[#e9eef6] ${menu ? "bg-[#e9eef6]" : ""} ${paused ? "text-blue" : "text-ink-soft"}`}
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
    <div ref={menu} role="menu" className="absolute right-2 bottom-full left-2 z-30 mb-1 rounded-lg border border-line bg-paper py-1 shadow-lg">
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
          className="block w-full cursor-pointer px-3 py-1.5 text-left text-[14px] hover:bg-blue-tint"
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
