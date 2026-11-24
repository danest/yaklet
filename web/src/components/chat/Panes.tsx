// The chat's other panes: browsing and making channels, messaging someone,
// a channel's details and adding people to it, pins, saved messages and
// what a search found.
import { useEffect, useState } from "react";
import type { FormEvent, ReactNode } from "react";
import type { Chat, ChatState } from "#/lib/chat";
import { channelTitle, isolated, statusOf } from "#/lib/chat";
import { mentionSuggestions } from "#/lib/emoji";
import { formatBody } from "#/lib/format";
import {
  MAX_DIRECT_PEOPLE,
  MAX_TOPIC_CHARS,
  channelName,
  isGeneral,
  managesPeople,
  mayManage,
  searchIsEmpty,
  searchMatches,
  tidyTopic,
} from "#/lib/protocol";
import type { Channel, Message, Person, SearchQuery, Shared } from "#/lib/protocol";
import { CopyBox } from "#/components/ui";
import type { Pane } from "./ChatApp";
import {
  Icon,
  LinkButton,
  LockMark,
  PaneFrame,
  PersonPicture,
  PrimaryButton,
  SectionTitle,
  StatusMark,
  composing,
  titleIfCut,
  whenSaid,
} from "./shared";

type Show = (pane: Pane) => void;

export function Browse({ chat, state, show, back }: { chat: Chat; state: ChatState; show: Show; back: () => void }) {
  const [problem, setProblem] = useState("");
  const publics = state.channels
    .filter((c) => c.kind === "public")
    .sort((a, b) => Number(!!a.archived) - Number(!!b.archived) || a.name.localeCompare(b.name));
  // Closed private channels and conversations, to find again; closed
  // public ones are among the rest.
  const closed = state.channels
    .filter((c) => c.kind !== "public" && !c.archived && state.closed.has(c.id))
    .sort((a, b) => channelTitle(state, a).localeCompare(channelTitle(state, b)));
  return (
    <PaneFrame title="Browse channels" back={back}>
      {problem && <p className="mb-2 text-[14px] text-coral">{problem}</p>}
      {closed.length > 0 && (
        <>
          <h3 className="mb-1 text-[13px] font-semibold text-ink-soft">Closed</h3>
          <ul className="mb-4 divide-y divide-line">
            {closed.map((c) => (
              <li key={c.id}>
                <button type="button" className="flex w-full cursor-pointer items-center gap-3 py-2 text-left" onClick={() => show({ kind: "channel", id: c.id })}>
                  <span className="flex w-4 shrink-0 justify-center text-ink-soft">{c.kind === "private" ? <LockMark /> : null}</span>
                  <span className="min-w-0 flex-1 truncate font-semibold">{channelTitle(state, c)}</span>
                  <span className="text-[13px] text-ink-soft">Open</span>
                </button>
              </li>
            ))}
          </ul>
          {publics.length > 0 && <h3 className="mb-1 text-[13px] font-semibold text-ink-soft">Public channels</h3>}
        </>
      )}
      <ul className="divide-y divide-line">
        {publics.map((c) => {
          const joined = !state.left.has(c.id);
          return (
            <li key={c.id} className="flex items-center gap-3 py-2">
              <button type="button" className="min-w-0 flex-1 cursor-pointer text-left" onClick={() => show({ kind: "channel", id: c.id })}>
                <span className="font-semibold">#{c.name}</span>
                {c.archived && <span className="ml-2 text-[12px] text-ink-soft">archived</span>}
                {!c.archived && joined && state.closed.has(c.id) && <span className="ml-2 text-[12px] text-ink-soft">closed</span>}
                {c.topic && (
                  <span dir="auto" className="block truncate text-[13px] text-ink-soft" onMouseEnter={titleIfCut}>
                    {c.topic}
                  </span>
                )}
              </button>
              {!c.archived && !joined && (
                <button
                  type="button"
                  className="cursor-pointer text-[14px] font-semibold text-blue"
                  onClick={() =>
                    void chat
                      .join(c.id)
                      .then(() => show({ kind: "channel", id: c.id }))
                      .catch((e: Error) => setProblem(e.message))
                  }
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

export function NewChannel({ chat, state, show, back, workspaceName }: { chat: Chat; state: ChatState; show: Show; back: () => void; workspaceName: string }) {
  const role = state.me ? state.people[state.me]?.role : undefined;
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
    <PaneFrame title="Make a channel" back={back}>
      <form onSubmit={make} className="space-y-3">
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
        <PrimaryButton type="submit" disabled={busy || typeof tidied !== "string"}>
          {busy ? "One sec…" : "Make it"}
        </PrimaryButton>
      </form>
      {managesPeople(role) && <JoinShared chat={chat} show={show} workspaceName={workspaceName} />}
    </PaneFrame>
  );
}

/** Joins a channel another organization shared, with the link it sent:
 * for owners and admins. */
function JoinShared({ chat, show, workspaceName }: { chat: Chat; show: Show; workspaceName: string }) {
  const [link, setLink] = useState("");
  const [org, setOrg] = useState(workspaceName);
  const { busy, problem, run } = useWork();
  const looksRight = link.trim().startsWith("yaklet-connect:");
  function join(event: FormEvent) {
    event.preventDefault();
    if (!looksRight || !org.trim()) return;
    void run(async () => {
      const channel = await chat.joinShared(link.trim(), org.trim());
      show({ kind: "channel", id: channel.id });
    });
  }
  return (
    <form onSubmit={join} className="mt-6 space-y-3 border-t border-line pt-5" data-join-shared>
      <SectionTitle>Join another organization's channel</SectionTitle>
      <p className="text-[13px] text-ink-soft">
        Another company shared a channel with you? Paste the link they sent, which starts with yaklet-connect:. It makes a private channel here, with you in it, to add
        whoever else should be.
      </p>
      <label className="block">
        <span className="mb-1 block text-[13px] font-semibold">Link</span>
        <input
          value={link}
          onChange={(event) => setLink(event.target.value)}
          placeholder="yaklet-connect:https://…"
          className="min-h-10 w-full rounded-lg border border-field bg-paper px-3 font-mono text-[13px]"
        />
      </label>
      <label className="block">
        <span className="mb-1 block text-[13px] font-semibold">Your organization, as they'll see it</span>
        <input value={org} onChange={(event) => setOrg(event.target.value)} className="min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base" />
      </label>
      {link.trim() && !looksRight && <p className="text-[13px] text-coral">That isn't a link to a shared channel: one starts with yaklet-connect:</p>}
      {problem && <p className="text-[14px] text-coral">{problem}</p>}
      <PrimaryButton type="submit" disabled={busy || !looksRight || !org.trim()}>
        {busy ? "Joining…" : "Join it"}
      </PrimaryButton>
    </form>
  );
}

/** A channel's sharing with other organizations, for owners and admins:
 * sharing it and its link, more links, and stopping. */
function Sharing({ chat, channel, workspaceName }: { chat: Chat; channel: Channel; workspaceName: string }) {
  const [share, setShare] = useState<Shared | null | undefined>(undefined);
  const [asking, setAsking] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [org, setOrg] = useState(workspaceName);
  const [link, setLink] = useState("");
  const { busy, problem, setProblem, run } = useWork();
  const orgs = channel.shared_with ?? [];
  const sharedKey = orgs.join("\n");
  useEffect(() => {
    let live = true;
    chat
      .shares()
      .then((all) => {
        if (!live) return;
        const found = all.find((s) => s.channel_id === channel.id) ?? null;
        setShare(found);
        if (!found) setStopping(false);
      })
      .catch((error: Error) => live && setProblem(`Couldn't tell whether it's shared: ${error.message}`));
    return () => {
      live = false;
    };
  }, [chat, channel.id, sharedKey, link]);
  const gotLink = (made: { link: string }) => {
    setLink(made.link);
    setAsking(false);
  };
  return (
    <div className="space-y-2" data-sharing>
      <SectionTitle>Other organizations</SectionTitle>
      {share ? (
        <>
          <p className="text-[14px]">
            {share.orgs.length ? `Shared with ${share.orgs.join(", ")}. ` : "Shared, waiting for someone to join with the link. "}
            Their people see what's said here, and say things too. Files stay here.
          </p>
          {!!share.unsent && (
            <p className="text-[13px] text-ink-soft">
              {share.unsent === 1 ? "1 thing waits" : `${share.unsent} things wait`} to be sent: the hub can't be reached just now.
            </p>
          )}
        </>
      ) : (
        share === null && <p className="text-[14px] text-ink-soft">Share #{channel.name} with another company's workspace, wherever it runs, as Slack Connect does.</p>
      )}
      {link && (
        <CopyBox
          heading="Send this to their owner or admin. It works once, for a week, so treat it like a password."
          text={link}
          data-share-link
        />
      )}
      {share === null && !asking && (
        <LinkButton
          onClick={() => {
            setAsking(true);
            setProblem("");
          }}
        >
          Share with another organization…
        </LinkButton>
      )}
      {share === null && asking && (
        <form
          className="space-y-2"
          onSubmit={(event) => {
            event.preventDefault();
            if (!org.trim()) return;
            void run(async () => {
              const made = await chat.shareChannel(channel.id, org.trim());
              // Shared now, before the list says so.
              setShare({ share_id: made.share_id, channel_id: channel.id, hub: "", orgs: [], made_here: true });
              gotLink(made);
            });
          }}
        >
          <label className="block">
            <span className="mb-1 block text-[13px] font-semibold">Your organization, as they'll see it</span>
            <input value={org} autoFocus onChange={(event) => setOrg(event.target.value)} className="min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base" />
          </label>
          <div className="flex items-center gap-4">
            <PrimaryButton type="submit" disabled={busy || !org.trim()}>
              {busy ? "One sec…" : "Make a link"}
            </PrimaryButton>
            <LinkButton onClick={() => setAsking(false)}>Cancel</LinkButton>
          </div>
        </form>
      )}
      {share && !stopping && (
        <div className="flex flex-wrap items-center gap-4">
          <LinkButton disabled={busy} onClick={() => void run(async () => gotLink(await chat.newShareInvite(share.share_id)))}>
            {share.orgs.length ? "A link for one more organization" : "A new link"}
          </LinkButton>
          <LinkButton
            danger
            onClick={() => {
              setStopping(true);
              setProblem("");
            }}
          >
            Stop sharing
          </LinkButton>
        </div>
      )}
      {share && stopping && (
        <div className="space-y-2 rounded-lg bg-coral-wash px-3 py-2.5 text-[14px]">
          <p>Stop sharing #{channel.name}? Everything said stays here, and theirs stays with them. With only one organization left, it stops for them too.</p>
          <div className="flex items-center gap-4">
            <PrimaryButton
              danger
              disabled={busy}
              onClick={() =>
                void run(
                  () => chat.stopSharing(share.share_id),
                  () => {
                    setStopping(false);
                    setLink("");
                    setShare(null);
                  },
                )
              }
            >
              {busy ? "One sec…" : "Stop sharing"}
            </PrimaryButton>
            <LinkButton onClick={() => setStopping(false)}>Cancel</LinkButton>
          </div>
        </div>
      )}
      {problem && <p className="text-[14px] text-coral">{problem}</p>}
    </div>
  );
}

export function NewDirect({ chat, state, show, back }: { chat: Chat; state: ChatState; show: Show; back: () => void }) {
  const [chosen, setChosen] = useState<string[]>([]);
  const [search, setSearch] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  // An agent takes messages from its owner alone, one to one, as the server
  // has it (open_direct); other people's agents aren't listed.
  const people = Object.values(state.people)
    .filter((p) => p.user_id !== state.me && !p.removed && !p.external)
    .filter((p) => !p.agent || (state.agentsOn && p.agent.owner_id === state.me))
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
    <PaneFrame title="Message someone" back={back}>
      <div className="space-y-3">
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
                  {(p.agent || p.app) && <span className="text-[12px] text-ink-soft">{p.agent ? "Agent" : "App"}</span>}
                  {on && <span className="font-bold text-blue-deep">✓</span>}
                </button>
              </li>
            );
          })}
        </ul>
        {problem && <p className="text-[14px] text-coral">{problem}</p>}
        <PrimaryButton onClick={open} disabled={busy || !chosen.length}>
          {busy ? "One sec…" : chosen.length > 1 ? "Start the group" : "Message"}
        </PrimaryButton>
      </div>
    </PaneFrame>
  );
}

/** Runs `work`, saying it's busy meanwhile and what went wrong, if
 * anything. */
function useWork() {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  async function run(work: () => Promise<unknown>, after?: () => void) {
    setBusy(true);
    setProblem("");
    try {
      await work();
      after?.();
    } catch (error) {
      setProblem((error as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return { busy, problem, setProblem, run };
}

/** A channel's topic and name, who's in it, and leaving or archiving it. */
export function ChannelDetails({
  chat,
  state,
  channel,
  show,
  back,
  guest,
  workspaceName,
}: {
  chat: Chat;
  state: ChatState;
  channel: Channel;
  show: Show;
  back: () => void;
  guest: boolean;
  workspaceName: string;
}) {
  const me = state.me ?? "";
  const role = state.people[me]?.role;
  const manage = mayManage(channel, me, role);
  const [topic, setTopic] = useState(channel.topic ?? "");
  const [name, setName] = useState(channel.name);
  // What the form was filled in from: only what's changed here is saved,
  // so someone else's change meanwhile isn't undone.
  const [from] = useState(() => ({ topic: channel.topic ?? "", name: channel.name }));
  const [archiving, setArchiving] = useState(false);
  const { busy, problem, setProblem, run } = useWork();
  const typedName = channelName(name);
  const renamed = !name.trim() ? undefined : typeof typedName === "string" ? (typedName === from.name ? undefined : `It will be called #${typedName}.`) : typedName.problem;
  const tidied = tidyTopic(topic);
  const topicCount = tidied === undefined ? MAX_TOPIC_CHARS + 1 : [...tidied].length;

  function save(event: FormEvent) {
    event.preventDefault();
    // Only what was changed here: tidied as the server would, so spaces or
    // capitals alone change nothing.
    const topicChanged = tidied === undefined || tidied !== from.topic;
    const nameChanged = typeof typedName !== "string" || typedName !== from.name;
    const change = {
      topic: topicChanged ? topic : undefined,
      name: manage && nameChanged ? name : undefined,
    };
    if (change.topic === undefined && change.name === undefined) return back();
    void run(() => chat.updateChannel(channel.id, change), back);
  }

  const publicGuests = channel.kind === "public" && channel.member_ids.length > 0;
  const listed = channel.kind === "private" || publicGuests;
  const members = [...channel.member_ids].sort((a, b) => (state.people[a]?.name ?? "").toLowerCase().localeCompare((state.people[b]?.name ?? "").toLowerCase()));
  const leavable = !isGeneral(channel) && !state.left.has(channel.id);
  const canAdd = !channel.archived && !guest && (!publicGuests || managesPeople(role));

  return (
    <PaneFrame title={`#${channel.name}`} back={back}>
      {channel.archived ? (
        <p className="text-ink-soft">#{channel.name} is archived: nothing in it can change until it's unarchived.</p>
      ) : (
        <form onSubmit={save} className="space-y-1.5">
          <label className="block">
            <span className="mb-1 block text-[13px] font-semibold">Topic</span>
            {/* All of a long topic in sight as it's changed, wrapping; Return
                still saves, as a topic is one line. */}
            <textarea
              value={topic}
              autoFocus
              rows={2}
              dir="auto"
              onChange={(event) => setTopic(event.target.value)}
              onKeyDown={(event) => {
                if (event.key !== "Enter" || event.shiftKey || composing(event)) return;
                event.preventDefault();
                event.currentTarget.form?.requestSubmit();
              }}
              className="block max-h-40 min-h-10 w-full resize-none rounded-lg border border-field bg-paper px-3 py-2 text-base [field-sizing:content]"
            />
          </label>
          <p className={`text-[12px] ${topicCount > MAX_TOPIC_CHARS ? "text-coral" : "text-ink-soft"}`}>
            Shown beside its name, to everyone. {topicCount} of {MAX_TOPIC_CHARS} characters.
          </p>
          {manage && (
            <label className="block pt-2">
              <span className="mb-1 block text-[13px] font-semibold">Name</span>
              <input value={name} onChange={(event) => setName(event.target.value)} className="min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base" />
              {renamed && <span className="mt-1 block text-[12px] text-ink-soft">{renamed}</span>}
            </label>
          )}
          <div className="flex items-center gap-4 pt-2">
            <PrimaryButton type="submit" disabled={busy}>
              {busy ? "One sec…" : "Save"}
            </PrimaryButton>
            <LinkButton onClick={back}>Cancel</LinkButton>
          </div>
        </form>
      )}
      {problem && <p className="mt-2 text-[14px] text-coral">{problem}</p>}

      {listed && (
        <>
          <SectionTitle>
            {publicGuests ? `Guests in #${channel.name}` : `In #${channel.name}`} · {members.length}
          </SectionTitle>
          <ul className="space-y-1.5">
            {members.map((id) => {
              const you = id === me;
              const myAgent = state.people[id]?.agent?.owner_id === me;
              return (
                <li key={id} className="flex items-center gap-2.5">
                  <PersonPicture person={state.people[id]} workspaceId={chat.workspaceId} size={24} online={state.online.has(id)} />
                  <span className="min-w-0 flex-1 truncate font-semibold">
                    {state.people[id]?.name ?? "Someone"}
                    {you && " (you)"}
                    {state.people[id]?.external && <span className="ml-1.5 text-[12px] font-normal text-ink-soft">{state.people[id]?.external}</span>}
                  </span>
                  {/* Your agent you can take out as you can leave. */}
                  {!you && ((manage && !channel.archived) || myAgent) && (
                    <LinkButton danger onClick={() => void run(() => chat.takeOut(channel.id, id))}>
                      Take out
                    </LinkButton>
                  )}
                </li>
              );
            })}
          </ul>
          {canAdd && (
            <div className="mt-3">
              <LinkButton onClick={() => show({ kind: "channel", id: channel.id, view: "add-people" })}>
                {publicGuests ? "Add guests" : "Add people"}
              </LinkButton>
            </div>
          )}
        </>
      )}

      {managesPeople(role) && !guest && channel.kind !== "direct" && !isGeneral(channel) && !channel.archived && (
        <Sharing chat={chat} channel={channel} workspaceName={workspaceName} />
      )}

      {(leavable || manage) && (
        <>
          <SectionTitle>Leaving and archiving</SectionTitle>
          <div className="flex flex-col gap-3">
            {leavable && (
              <div>
                <LinkButton
                  onClick={() =>
                    void run(
                      () => chat.leave(channel),
                      () => {
                        const general = state.channels.find(isGeneral);
                        show(general ? { kind: "channel", id: general.id } : { kind: "none" });
                      },
                    )
                  }
                >
                  Leave #{channel.name}
                </LinkButton>
                <p className="text-[12px] text-ink-soft">
                  {channel.kind === "private" ? "Someone in it would have to add you back." : "It leaves your sidebar. Browse channels to join it again."}
                </p>
              </div>
            )}
            {manage &&
              (channel.archived ? (
                <LinkButton onClick={() => void run(() => chat.updateChannel(channel.id, { archived: false }), back)}>
                  Unarchive #{channel.name}
                </LinkButton>
              ) : archiving ? (
                <div className="space-y-2 rounded-lg bg-coral-wash px-3 py-2.5 text-[14px]">
                  <p>
                    Archive #{channel.name}? It leaves everyone's sidebar, and nobody can say anything in it. Everything in it stays, to read and search,
                    and it can be unarchived.
                  </p>
                  <div className="flex items-center gap-4">
                    <PrimaryButton danger disabled={busy} onClick={() => void run(() => chat.updateChannel(channel.id, { archived: true }), back)}>
                      {busy ? "One sec…" : `Archive #${channel.name}`}
                    </PrimaryButton>
                    <LinkButton onClick={() => setArchiving(false)}>Cancel</LinkButton>
                  </div>
                </div>
              ) : (
                <LinkButton
                  danger
                  onClick={() => {
                    setArchiving(true);
                    setProblem("");
                  }}
                >
                  Archive #{channel.name}
                </LinkButton>
              ))}
          </div>
        </>
      )}
    </PaneFrame>
  );
}

/** People to add to a private channel, or guests to a public one. */
export function AddPeople({ chat, state, channel, back }: { chat: Chat; state: ChatState; channel: Channel; back: () => void }) {
  const me = state.me ?? "";
  const role = state.people[me]?.role;
  const { problem, run } = useWork();
  const members = channel.member_ids;
  const names = members.map((id) => state.people[id]?.name ?? "Someone").sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
  // Every member is in a public channel already: only guests are added to one.
  const isPublic = channel.kind === "public";
  const addable = Object.values(state.people)
    .filter((p) => p.user_id !== me && !p.removed && !p.external && !members.includes(p.user_id))
    // Agents only by their owners, while agents are on.
    .filter((p) => !p.agent || (state.agentsOn && p.agent.owner_id === me))
    .filter((p) => !isPublic || !!p.guest)
    // Only owners and admins add guests.
    .filter((p) => managesPeople(role) || !p.guest)
    .sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
  const title = isPublic ? `Add guests to #${channel.name}` : `Add people to #${channel.name}`;
  const intro = isPublic
    ? names.length
      ? `Every member is in this channel, and these guests: ${names.map(isolated).join(", ")}.`
      : "Every member is in this channel. No guests yet."
    : `In this channel: ${names.map(isolated).join(", ")}.`;
  return (
    <PaneFrame title={title} back={back}>
      <p className="text-ink-soft">{intro}</p>
      {addable.length === 0 ? (
        <p className="mt-3">{isPublic ? "Every guest is already here." : "Everyone in the workspace is already here."}</p>
      ) : (
        <ul className="mt-3 max-w-md">
          {addable.map((p) => (
            <li key={p.user_id}>
              <button
                type="button"
                onClick={() => void run(() => chat.addToChannel(channel.id, p.user_id))}
                className="flex min-h-9 w-full cursor-pointer items-center gap-2.5 rounded-lg px-2 text-left hover:bg-blue-tint active:bg-blue-wash"
              >
                <PersonPicture person={p} workspaceId={chat.workspaceId} size={28} online={state.online.has(p.user_id)} />
                <span className="font-semibold">{p.name}</span>
                {(p.agent || p.app) && <span className="text-[12px] text-ink-soft">{p.agent ? "Agent" : "App"}</span>}
                {p.guest && <span className="text-[12px] text-ink-soft">Guest</span>}
              </button>
            </li>
          ))}
        </ul>
      )}
      {problem && <p className="mt-2 text-[14px] text-coral">{problem}</p>}
      <div className="mt-3">
        <LinkButton onClick={back}>Done</LinkButton>
      </div>
    </PaneFrame>
  );
}

/** Where a message was said, in a few words. */
function placeOf(state: ChatState, message: Message): string {
  const channel = state.channels.find((c) => c.id === message.channel_id);
  const place = !channel ? "a channel you've left" : channel.kind === "direct" ? `Direct message with ${channelTitle(state, channel)}` : `#${channel.name}`;
  return message.parent_id ? `Reply in ${place}` : place;
}

/** One message in a list of them, as pins and saved messages are: who
 * said it, where and when, and what. */
function SummaryRow({ state, message, open, action, workspaceId }: { state: ChatState; message: Message; open: () => void; action?: ReactNode; workspaceId: string }) {
  const people = Object.values(state.people).map((p) => ({ id: p.user_id, name: p.name }));
  return (
    <li className="flex gap-2.5 rounded-lg border border-line p-3">
      <PersonPicture person={state.people[message.author_id]} workspaceId={workspaceId} size={32} />
      <div className="min-w-0 flex-1">
        <button type="button" onClick={open} className="block w-full cursor-pointer truncate text-left text-[13px]">
          <span className="font-semibold">{state.people[message.author_id]?.name ?? message.author}</span>
          <span className="text-ink-soft">
            {" "}
            · {placeOf(state, message)} · {whenSaid(message.sent_at_ms)}
          </span>
        </button>
        {/* The text opens it too, but a link in it is just a link. */}
        <div
          className="line-clamp-3 cursor-pointer text-[14px] break-words"
          onClick={(event) => {
            if (!(event.target as HTMLElement).closest("a, button")) open();
          }}
        >
          {message.body ? formatBody(message.body, { people, me: state.me }) : <span className="text-ink-soft">{attachments(message)}</span>}
        </div>
        {action && <div className="mt-1">{action}</div>}
      </div>
    </li>
  );
}

function attachments(message: Message): string {
  const images = message.images?.length ?? 0;
  const files = message.files?.length ?? 0;
  const parts = [images && (images === 1 ? "1 image" : `${images} images`), files && (files === 1 ? "1 file" : `${files} files`)].filter(Boolean);
  return parts.join(", ");
}

/** The open channel's pinned messages, the most recently pinned first,
 * each opening where it was said. */
export function Pins({ chat, state, channel, back, open }: { chat: Chat; state: ChatState; channel: Channel; back: () => void; open: (message: Message) => void }) {
  useEffect(() => {
    chat.loadPins(channel.id);
    return () => chat.closePins();
  }, [chat, channel.id]);
  const place = channel.kind === "direct" ? "this conversation" : `#${channel.name}`;
  const pins = state.pins?.channel_id === channel.id ? state.pins.messages : undefined;
  return (
    <PaneFrame title={`Pinned in ${place}`} back={back}>
      {!pins ? (
        <p className="text-ink-soft">Loading…</p>
      ) : pins.length === 0 ? (
        <p className="text-ink-soft">Nothing's pinned here yet. Point at a message and choose the pin to keep it here for everyone.</p>
      ) : (
        <ul className="space-y-2">
          {pins.map((m) => (
            <SummaryRow
              key={m.id}
              state={state}
              message={m}
              workspaceId={chat.workspaceId}
              open={() => open(m)}
              action={!channel.archived && <LinkButton onClick={() => chat.pin(m.channel_id, m.id, false)}>Unpin</LinkButton>}
            />
          ))}
        </ul>
      )}
    </PaneFrame>
  );
}

/** The messages you've saved, newest saved first. */
export function Saved({ chat, state, back, open }: { chat: Chat; state: ChatState; back: () => void; open: (message: Message) => void }) {
  useEffect(() => {
    chat.loadSaved();
    return () => chat.closeSaved();
  }, [chat]);
  const saved = state.savedMessages;
  return (
    <PaneFrame title="Saved for later" back={back}>
      {!saved ? (
        <p className="text-ink-soft">Loading…</p>
      ) : saved.length === 0 ? (
        <p className="text-ink-soft">Nothing saved yet. Point at a message and choose the bookmark to find it here later.</p>
      ) : (
        <ul className="space-y-2">
          {saved.map((m) => (
            <SummaryRow
              key={m.id}
              state={state}
              message={m}
              workspaceId={chat.workspaceId}
              open={() => open(m)}
              action={<LinkButton onClick={() => chat.save(m.channel_id, m.id, false)}>Remove</LinkButton>}
            />
          ))}
        </ul>
      )}
    </PaneFrame>
  );
}

/** The most of a message a search result shows (RESULT_CHARS). */
const RESULT_CHARS = 280;

/** Some of a long message, from a little before the first thing found,
 * with where things were found moved to match (snippet). */
export function snippet(body: string, found: [number, number][]): { text: string; found: [number, number][] } {
  const chars = [...body];
  if (chars.length <= RESULT_CHARS) return { text: body, found };
  // Some sixty characters before the first match, from the start of a word.
  const first = found[0]?.[0] ?? 0;
  const beforeChars = [...body.slice(0, first)];
  let start = 0;
  if (beforeChars.length > 60) {
    const lead = beforeChars.slice(0, beforeChars.length - 60).join("").length;
    const space = body.slice(lead, first).search(/\s/u);
    start = space < 0 ? lead : lead + space + 1;
  }
  const rest = [...body.slice(start)];
  const end = start + rest.slice(0, RESULT_CHARS).join("").length;
  const shown = body.slice(start, end).trimEnd();
  const before = start > 0 ? "…" : "";
  const after = start + shown.length < body.length ? "…" : "";
  const moved = found
    .filter(([s, e]) => s >= start && e <= start + shown.length)
    .map(([s, e]) => [s - start + before.length, e - start + before.length] as [number, number]);
  return { text: before + shown + after, found: moved };
}

/** Text with parts lit up. */
function Lit({ text, found }: { text: string; found: [number, number][] }) {
  const parts: ReactNode[] = [];
  let at = 0;
  for (const [start, end] of found) {
    if (start > at) parts.push(text.slice(at, start));
    parts.push(
      <mark key={start} className="rounded-sm bg-[#fdf0c4] text-ink">
        {text.slice(start, end)}
      </mark>,
    );
    at = end;
  }
  parts.push(text.slice(at));
  return <>{parts}</>;
}

/** What the search box offers above the messages it finds, as Slack's
 * does: someone to message, new or not, or a channel to open. */
export type Shortcut = { kind: "person"; id: string } | { kind: "channel"; id: string };

/** Most people, and most channels, offered above a search's messages. */
const MOST_SHORTCUTS = 5;

/** People and channels whose names fit what's typed, as the app finds them
 * (find_shortcuts): people as an @mention does, those you could message
 * (not someone else's agent); then channels whose name, or a word of it,
 * starts with it, those it starts first, archived ones aside. Up to five of
 * each, and none while the search is narrowed with in:, from: or a phrase. */
export function findShortcuts(typed: string, state: ChatState): Shortcut[] {
  const text = typed.trim();
  if (!text || text.includes(":") || text.includes('"')) return [];
  const people = Object.values(state.people)
    .filter((p) => p.user_id !== state.me && !p.removed && !p.external)
    .filter((p) => !p.agent || (state.agentsOn && p.agent.owner_id === state.me))
    .map((p) => ({ id: p.user_id, name: p.name }));
  const found: Shortcut[] = mentionSuggestions(text.replace(/^@/, ""), people)
    .slice(0, MOST_SHORTCUTS)
    .map((p) => ({ kind: "person", id: p.id }));
  const wanted = text.replace(/^#+/, "").toLowerCase().replaceAll(" ", "-");
  if (!wanted) return found;
  const fitting: { first: boolean; channel: Channel }[] = [];
  for (const channel of state.channels) {
    if (channel.kind === "direct" || channel.archived) continue;
    if (channel.name.startsWith(wanted)) fitting.push({ first: true, channel });
    else if (channel.name.split("-").slice(1).some((word) => word.startsWith(wanted))) fitting.push({ first: false, channel });
  }
  fitting.sort((a, b) => Number(b.first) - Number(a.first) || (a.channel.name < b.channel.name ? -1 : a.channel.name > b.channel.name ? 1 : 0));
  return [...found, ...fitting.slice(0, MOST_SHORTCUTS).map(({ channel }) => ({ kind: "channel" as const, id: channel.id }))];
}

/** Your direct message with just `userId`, if there is one. */
export function directWith(state: ChatState, userId: string): Channel | undefined {
  return state.channels.find(
    (c) => c.kind === "direct" && !c.group && c.member_ids.includes(userId) && c.member_ids.every((id) => id === userId || id === state.me),
  );
}

function ShortcutRow({
  chat,
  state,
  shortcut,
  chosen,
  choose,
  open,
}: {
  chat: Chat;
  state: ChatState;
  shortcut: Shortcut;
  chosen: boolean;
  choose: () => void;
  open: () => void;
}) {
  const look = `flex min-h-10 w-full cursor-pointer items-center gap-2.5 rounded-lg px-3 text-left ${chosen ? "bg-blue-wash" : "hover:bg-blue-tint"}`;
  const hint = (text: string) => <span className={`shrink-0 text-[12px] ${chosen ? "text-blue-deep" : "text-ink-soft"}`}>{text}</span>;
  if (shortcut.kind === "person") {
    const person = state.people[shortcut.id];
    return (
      <button type="button" onClick={open} onPointerEnter={choose} className={look}>
        <PersonPicture person={person} workspaceId={chat.workspaceId} size={24} online={state.online.has(shortcut.id)} />
        <span className="flex min-w-0 flex-1 items-center gap-1.5">
          <span className="truncate font-semibold">{person?.name ?? "Someone"}</span>
          <StatusMark status={statusOf(state, shortcut.id)} />
          {(person?.agent || person?.app) && <span className="rounded bg-[#e8ecf2] px-1 text-[11px] font-semibold text-ink-soft">{person.agent ? "Agent" : "App"}</span>}
        </span>
        {hint(directWith(state, shortcut.id) ? "Direct message" : "Message")}
      </button>
    );
  }
  const channel = state.channels.find((c) => c.id === shortcut.id);
  if (!channel) return null;
  return (
    <button type="button" onClick={open} onPointerEnter={choose} className={look}>
      <span className="flex w-6 justify-center text-ink-soft">{channel.kind === "private" ? <Icon name="lock" size={14} /> : "#"}</span>
      <span className="flex min-w-0 flex-1 items-baseline gap-2">
        {/* A long name is cut short rather than run over the hint; the
            topic gives way first. */}
        <span className="min-w-0 truncate font-semibold">{channel.name}</span>
        {channel.topic && (
          <span dir="auto" className="min-w-0 flex-1 truncate text-[12px] text-ink-soft" onMouseEnter={titleIfCut}>
            {channel.topic}
          </span>
        )}
      </span>
      {hint(state.left.has(channel.id) ? "Not in it · Join" : "Channel")}
    </button>
  );
}

export function SearchResults({
  chat,
  state,
  chosen,
  setChosen,
  open,
  back,
  box,
  shortcuts,
  chosenShortcut,
  setChosenShortcut,
  openShortcut,
}: {
  chat: Chat;
  state: ChatState;
  chosen: number;
  setChosen: (index: number) => void;
  open: (message: Message) => void;
  back: () => void;
  /** The search box, on a phone, where the sidebar's is out of sight. */
  box?: ReactNode;
  /** People and channels to open, above the messages. */
  shortcuts: Shortcut[];
  chosenShortcut?: number;
  setChosenShortcut: (index?: number) => void;
  openShortcut: (shortcut: Shortcut) => void;
}) {
  const search = state.search;
  const parsed: SearchQuery | undefined = search?.parsed;
  const people = shortcuts.filter((s) => s.kind === "person");
  const channels = shortcuts.filter((s) => s.kind === "channel");
  const section = (title: string, list: Shortcut[], offset: number) =>
    list.length > 0 && (
      <section className="mb-3">
        <h3 className="mb-1 px-1 text-[12px] font-semibold text-ink-soft">{title}</h3>
        <ul>
          {list.map((shortcut, index) => (
            <li key={`${shortcut.kind}-${shortcut.id}`}>
              <ShortcutRow
                chat={chat}
                state={state}
                shortcut={shortcut}
                chosen={chosenShortcut === offset + index}
                choose={() => setChosenShortcut(offset + index)}
                open={() => openShortcut(shortcut)}
              />
            </li>
          ))}
        </ul>
      </section>
    );
  let body: ReactNode;
  if (!search || !parsed || searchIsEmpty(parsed)) body = <p className="text-ink-soft">Type a word to look for, or in:#channel or from:name.</p>;
  else if (!search.results.length && state.connection !== "open") body = <p className="text-ink-soft">You're offline. It searches once you're back.</p>;
  else if (!search.results.length && search.loading) body = <p className="text-ink-soft">Searching…</p>;
  else if (!search.results.length) body = <p className="text-ink-soft">Nothing found for “{search.query}”. Check the spelling, or try fewer words.</p>;
  else
    body = (
      <>
        <ul className="space-y-1.5">
          {search.results.map((found, index) => {
            const lit = snippet(found.body, searchMatches(found.body, parsed));
            return (
              <li key={found.id}>
                <button
                  type="button"
                  onClick={() => open(found)}
                  onPointerEnter={() => {
                    setChosenShortcut(undefined);
                    setChosen(index);
                  }}
                  className={`flex w-full cursor-pointer gap-2.5 rounded-lg border p-3 text-left ${index === chosen && chosenShortcut === undefined ? "border-blue bg-blue-tint" : "border-line"}`}
                >
                  <PersonPicture person={state.people[found.author_id]} workspaceId={chat.workspaceId} size={32} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[13px]">
                      <span className="font-semibold">{state.people[found.author_id]?.name ?? found.author}</span>
                      <span className="text-ink-soft">
                        {" "}
                        · {placeOf(state, found)} · {whenSaid(found.sent_at_ms)}
                      </span>
                    </span>
                    {found.body && (
                      <span className="block text-[14px] break-words whitespace-pre-wrap">
                        <Lit text={lit.text} found={lit.found} />
                      </span>
                    )}
                    {found.files?.map((file) => (
                      <span key={file.id} className="flex items-center gap-1 text-[13px]">
                        📎 <Lit text={file.name} found={searchMatches(file.name, parsed)} />
                      </span>
                    ))}
                    {!!found.images?.length && (
                      <span className="block text-[13px] text-ink-soft">🖼 {found.images.length === 1 ? "1 image" : `${found.images.length} images`}</span>
                    )}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
        {search.more && (
          <div className="mt-3">
            <LinkButton disabled={search.loading} onClick={() => chat.search(search.query, search.results.at(-1)?.id)}>
              {search.loading ? "Loading…" : "Show older results"}
            </LinkButton>
          </div>
        )}
      </>
    );
  return (
    <PaneFrame
      title={
        <span className="flex items-center gap-2">
          <Icon name="search" /> Search
        </span>
      }
      back={back}
      wide
    >
      {box && <div className="-mx-4 -mt-4 mb-1 md:hidden">{box}</div>}
      <p className="mb-3 text-[13px] text-ink-soft">Narrow it with in:#channel, from:name, or "exact words"</p>
      {section("People", people, 0)}
      {section("Channels", channels, people.length)}
      {shortcuts.length > 0 && <h3 className="mb-1 px-1 text-[12px] font-semibold text-ink-soft">Messages</h3>}
      {body}
    </PaneFrame>
  );
}
