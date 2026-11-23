import {
  Link,
  createFileRoute,
  notFound,
  useRouter,
} from "@tanstack/react-router";
import { useState } from "react";
import type { FormEvent } from "react";
import { AiCard } from "#/components/AiCard";
import { Avatar } from "#/components/Avatar";
import { Button, Card, Field, Page, Problem } from "#/components/ui";
import { SOMETHING_WRONG } from "#/lib/messages";
import type {
  Channel,
  GuestAccess,
  Invite,
  Member,
  Role,
  SignInLink,
} from "#/lib/types";
import {
  createInvite,
  getServerInfo,
  getWorkspace,
  makeMemberLink,
  makeOwnLink,
  removeMember,
  transferOwnership,
  revokeInvite,
  updateMember,
  updateWorkspace,
} from "#/server/yaklet";

const ROLE_NAMES: Record<Role, string> = {
  owner: "Owner",
  admin: "Admin",
  member: "Member",
};

const managesPeople = (role: Role) => role === "owner" || role === "admin";

/** "guest" or "single-channel guest", with when their access ends. */
function guestKind(access: GuestAccess) {
  const kind = access.single_channel ? "single-channel guest" : "guest";
  if (access.until_ms === undefined) return kind;
  const until = new Date(access.until_ms).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
  });
  return `${kind} until ${until}`;
}

/** A channel's mark before its name: # for public, a lock for private. */
function ChannelMark({ kind }: { kind: Channel["kind"] }) {
  if (kind !== "private") return <span aria-hidden="true">#</span>;
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 16 16"
      width="12"
      height="12"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
    >
      <rect x="3" y="7" width="10" height="7" rx="1.5" />
      <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
    </svg>
  );
}

/** How long a guest's access lasts, in days, if it ends. */
const GUEST_LENGTHS: [number | null, string][] = [
  [null, "No end"],
  [7, "1 week"],
  [30, "30 days"],
  [90, "90 days"],
];

/**
 * Whether `mine` may remove someone with `theirs`: owners anyone else but
 * owners, whom only the primary owner removes; admins only members.
 */
function mayRemove(mine: Role, theirs: Role, primary: boolean) {
  if (theirs === "owner") return primary;
  return mine === "owner" || (mine === "admin" && theirs === "member");
}

// The workspace's settings: people and invites. What agents use is on the
// Integrations page.
// The workspace route above has found the workspace, or sent you away.
export const Route = createFileRoute("/w/$workspaceId/settings")({
  head: () => ({ meta: [{ title: "Settings · yaklet" }] }),
  loader: async ({ params, context }) => {
    // A guest has none of this to see.
    if (context.workspace.guest) {
      return {
        members: [],
        invites: [],
        channels: [],
        ai: null,
        links: false,
        sendsEmail: true,
      };
    }
    const [data, info] = await Promise.all([
      getWorkspace({ data: { workspaceId: params.workspaceId } }),
      getServerInfo(),
    ]);
    if (!data) throw notFound();
    return { ...data, links: info.links === true, sendsEmail: info.sends_email };
  },
  component: WorkspacePage,
});

function WorkspacePage() {
  const { me, workspace } = Route.useRouteContext();
  const { members, invites, channels, ai, links, sendsEmail } = Route.useLoaderData();
  const manager = managesPeople(workspace.role);
  const canInvite = manager || workspace.members_can_invite === true;

  if (workspace.guest) {
    return (
      <Page>
        <div className="space-y-3">
          <Link
            to="/w/$workspaceId"
            params={{ workspaceId: workspace.id }}
            className="text-sm font-medium text-blue no-underline hover:underline"
          >
            ← Back to the chat
          </Link>
          <Card>
            <h1 className="text-[22px] font-bold break-words">
              {workspace.name}
            </h1>
            <p className="mt-1 text-sm text-ink-soft">
              You’re a {guestKind(workspace.guest)} here: you see only the
              channels you’re in, and the people there.
            </p>
          </Card>
        </div>
      </Page>
    );
  }

  return (
    <Page>
      <div className="space-y-3">
        <div>
          <Link
            to="/w/$workspaceId"
            params={{ workspaceId: workspace.id }}
            className="text-sm font-medium text-blue no-underline hover:underline"
          >
            ← Back to the chat
          </Link>
          <h1 className="mt-0.5 text-[22px] font-bold break-words">
            {workspace.name}
          </h1>
        </div>

        {canInvite && (
          <InvitePeople
            workspaceId={workspace.id}
            invites={invites}
            canCancel={manager}
            channels={manager ? channels : []}
            links={links && !sendsEmail}
            sendsEmail={sendsEmail}
          />
        )}

        <OtherDevice />

        {manager && (
          <WhoCanInvite
            workspaceId={workspace.id}
            everyone={workspace.members_can_invite === true}
          />
        )}

        {ai && <AiCard workspaceId={workspace.id} ai={ai} manager={manager} />}

        <Card>
          <h2 className="text-[15px] font-semibold">Integrations</h2>
          <p className="mt-0.5 text-sm text-ink-soft">
            Web search, models, Cloudflare and other keys for your agents, set
            up once for everyone, with what’s left to spend.
          </p>
          <Link
            to="/w/$workspaceId/integrations"
            params={{ workspaceId: workspace.id }}
            className="mt-2 inline-block text-sm font-medium text-blue no-underline hover:underline"
          >
            Open Integrations →
          </Link>
        </Card>

        <Card>
          <h2 className="text-[15px] font-semibold">
            {members.length === 1
              ? "Just you so far"
              : `${members.length} people`}
          </h2>
          <ul className="mt-2.5 space-y-2.5">
            {members.map((member) => (
              <MemberRow
                key={member.user_id}
                workspaceId={workspace.id}
                workspaceName={workspace.name}
                member={member}
                you={member.user_id === me.user.id}
                mine={workspace.role}
                primary={members.some(
                  (one) => one.primary && one.user_id === me.user.id,
                )}
                links={links}
              />
            ))}
          </ul>
        </Card>
      </div>
    </Page>
  );
}

/** Someone in the workspace: their role, and what you may change about them. */
function MemberRow({
  workspaceId,
  workspaceName,
  member,
  you,
  mine,
  primary,
  links,
}: {
  workspaceId: string;
  workspaceName: string;
  member: Member;
  you: boolean;
  mine: Role;
  /** Whether you're the primary owner. */
  primary: boolean;
  /** Whether this server makes sign-in links for others. */
  links: boolean;
}) {
  const router = useRouter();
  const [confirming, setConfirming] = useState(false);
  const [link, setLink] = useState<SignInLink | null>(null);
  // For someone ranked below you, as the server allows.
  const linkable =
    links &&
    !you &&
    managesPeople(mine) &&
    rank(member.role, member.primary === true) < rank(mine, primary);

  async function makeLink() {
    setProblem("");
    try {
      const result = await makeMemberLink({
        data: { workspaceId, userId: member.user_id },
      });
      if (!result.ok) return setProblem(result.error);
      setLink(result.value);
    } catch {
      setProblem(SOMETHING_WRONG);
    }
  }
  const [handingOver, setHandingOver] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  // Nobody removes or changes the primary owner; only they, other owners.
  const removable =
    !you && !member.primary && mayRemove(mine, member.role, primary);
  const changeable =
    mine === "owner" &&
    !member.primary &&
    !member.guest &&
    (member.role !== "owner" || primary);

  async function handOver() {
    setBusy(true);
    setProblem("");
    try {
      const result = await transferOwnership({
        data: { workspaceId, userId: member.user_id },
      });
      if (!result.ok) return setProblem(result.error);
      setHandingOver(false);
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  async function change(role: Role) {
    setProblem("");
    try {
      const result = await updateMember({
        data: { workspaceId, userId: member.user_id, role },
      });
      if (!result.ok) setProblem(result.error);
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    }
  }

  async function remove() {
    setBusy(true);
    setProblem("");
    try {
      const result = await removeMember({
        data: { workspaceId, userId: member.user_id },
      });
      if (!result.ok) return setProblem(result.error);
      setConfirming(false);
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  return (
    <li>
      <div className="flex items-center gap-2.5">
        <Avatar id={member.user_id} />
        <div className="min-w-0 flex-1">
          <div className="truncate font-semibold">
            {member.name}
            {you && <span className="font-normal text-ink-soft"> (you)</span>}
          </div>
          <div className="truncate text-[13px] text-ink-soft">
            {member.email}
          </div>
        </div>
        {member.guest ? (
          <>
            <span className="shrink-0 rounded-full bg-sidebar px-2 py-0.5 text-xs font-semibold text-ink-soft first-letter:uppercase">
              {guestKind(member.guest)}
            </span>
            {managesPeople(mine) && (
              <button
                type="button"
                className="min-h-6 shrink-0 cursor-pointer text-sm text-blue underline-offset-4 hover:underline"
                onClick={() => change("member")}
              >
                Make member
              </button>
            )}
          </>
        ) : member.primary ? (
          <span className="shrink-0 rounded-full bg-blue-wash px-2 py-0.5 text-xs font-semibold text-blue-deep">
            Primary owner
          </span>
        ) : changeable ? (
          <select
            aria-label={`${member.name}’s role`}
            className="min-h-8 shrink-0 cursor-pointer rounded-lg border border-field bg-paper px-2 text-sm"
            value={member.role}
            onChange={(event) => change(event.target.value as Role)}
          >
            <option value="member">Member</option>
            <option value="admin">Admin</option>
            {primary && <option value="owner">Owner</option>}
          </select>
        ) : (
          member.role !== "member" && (
            <span className="shrink-0 rounded-full bg-blue-wash px-2 py-0.5 text-xs font-semibold text-blue-deep">
              {ROLE_NAMES[member.role]}
            </span>
          )
        )}
        {linkable && !link && (
          <button
            type="button"
            className="min-h-6 shrink-0 cursor-pointer text-sm text-blue underline-offset-4 hover:underline"
            onClick={makeLink}
          >
            Sign-in link
          </button>
        )}
        {removable && !confirming && (
          <button
            type="button"
            className="min-h-6 shrink-0 cursor-pointer text-sm font-semibold text-coral underline-offset-4 hover:underline"
            onClick={() => {
              setConfirming(true);
              setHandingOver(false);
            }}
          >
            Remove
          </button>
        )}
      </div>
      {primary && !you && !member.guest && !handingOver && (
        <button
          type="button"
          className="mt-0.5 ml-11 min-h-6 cursor-pointer text-[13px] text-blue underline-offset-4 hover:underline"
          onClick={() => {
            setHandingOver(true);
            setConfirming(false);
          }}
        >
          Make primary owner…
        </button>
      )}
      {handingOver && (
        <div className="mt-2 ml-11 rounded-lg bg-blue-wash px-3 py-2.5 text-sm">
          <p>
            Make {member.name} the primary owner of {workspaceName}? They become
            an owner if they aren’t, and only they can then make or unmake
            owners or hand it on. You stay an owner.
          </p>
          <div className="mt-2 flex items-center gap-4">
            <Button busy={busy} onClick={handOver}>
              Make {member.name} primary owner
            </Button>
            <Button variant="quiet" onClick={() => setHandingOver(false)}>
              Cancel
            </Button>
          </div>
        </div>
      )}
      {link && (
        <div className="mt-2 ml-11">
          <LinkToSend
            link={link}
            what={`Send ${member.name} this link, and only them: whoever has it signs in as them, once`}
          />
        </div>
      )}
      {confirming && (
        <div className="mt-2 ml-11 rounded-lg bg-coral-wash px-3 py-2.5 text-sm">
          <p>
            Remove {member.name} from {workspaceName}? They’re signed out of it
            right away and can’t come back unless they’re invited again. What
            they’ve said stays.
          </p>
          <div className="mt-2 flex items-center gap-4">
            <button
              type="button"
              disabled={busy}
              className="pressable min-h-9 cursor-pointer rounded-lg bg-coral px-3 font-semibold text-white disabled:opacity-60"
              onClick={remove}
            >
              {busy ? "One sec…" : `Remove ${member.name}`}
            </button>
            <Button variant="quiet" onClick={() => setConfirming(false)}>
              Cancel
            </Button>
          </div>
        </div>
      )}
      <Problem>{problem}</Problem>
    </li>
  );
}

/** Whether only owners and admins can invite people, or everyone. */
function WhoCanInvite({
  workspaceId,
  everyone,
}: {
  workspaceId: string;
  everyone: boolean;
}) {
  const router = useRouter();
  const [problem, setProblem] = useState("");

  async function choose(membersCanInvite: boolean) {
    if (membersCanInvite === everyone) return;
    setProblem("");
    try {
      const result = await updateWorkspace({
        data: { workspaceId, membersCanInvite },
      });
      if (!result.ok) setProblem(result.error);
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    }
  }

  return (
    <Card>
      <h2 className="text-[15px] font-semibold">Who can invite people</h2>
      <div className="mt-2 space-y-1">
        {[
          {
            value: false,
            title: "Owners and admins",
            text: "Only they can invite people.",
          },
          {
            value: true,
            title: "Everyone",
            text: "Anyone in the workspace can invite people.",
          },
        ].map((option) => (
          <label
            key={option.title}
            className="flex cursor-pointer gap-2.5 rounded-lg px-2.5 py-2 hover:bg-blue-tint"
          >
            <input
              type="radio"
              name="who-can-invite"
              className="mt-1"
              checked={everyone === option.value}
              onChange={() => choose(option.value)}
            />
            <span>
              <span className="block font-semibold">{option.title}</span>
              <span className="block text-sm text-ink-soft">{option.text}</span>
            </span>
          </label>
        ))}
      </div>
      <Problem>{problem}</Problem>
    </Card>
  );
}

function InvitePeople({
  workspaceId,
  invites,
  canCancel,
  channels,
  links,
  sendsEmail,
}: {
  workspaceId: string;
  invites: Invite[];
  /** Whether invitations come with a link to send: no email here. */
  links: boolean;
  sendsEmail: boolean;
  /** Owners and admins see who's waiting to join, and can cancel. */
  canCancel: boolean;
  /** Where a guest can be invited to; none for those who can't. */
  channels: Channel[];
}) {
  const router = useRouter();
  const [email, setEmail] = useState("");
  const [inviteAs, setInviteAs] = useState<"member" | "multi" | "single">(
    "member",
  );
  const asGuest = inviteAs !== "member";
  const single = inviteAs === "single";
  const [guestChannels, setGuestChannels] = useState<string[]>([]);
  const [search, setSearch] = useState("");
  const [days, setDays] = useState<number | null>(null);
  const guestable = channels
    .filter(
      (channel) =>
        channel.kind !== "direct" &&
        !channel.archived &&
        !(channel.kind === "public" && channel.name === "general"),
    )
    .sort((a, b) => a.name.localeCompare(b.name));
  const typed = search.trim().toLowerCase().replace(/^#/, "");
  const found = guestable.filter(
    (channel) => !typed || channel.name.includes(typed),
  );
  const picked = guestChannels
    .map((id) => guestable.find((channel) => channel.id === id))
    .filter((channel) => channel !== undefined);
  function pick(id: string) {
    setGuestChannels((chosen) =>
      single
        ? [id]
        : chosen.includes(id)
          ? chosen.filter((one) => one !== id)
          : [...chosen, id],
    );
  }
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const [sentTo, setSentTo] = useState("");
  const [notEmailed, setNotEmailed] = useState(false);
  const [link, setLink] = useState<SignInLink | null>(null);

  async function invite(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    setSentTo("");
    setNotEmailed(false);
    setLink(null);
    if (asGuest && guestChannels.length === 0) {
      setBusy(false);
      return setProblem(
        single
          ? "Pick the channel they’ll be in."
          : "Pick the channels they’ll be in.",
      );
    }
    const guest = asGuest
      ? {
          channel_ids: single ? guestChannels.slice(0, 1) : guestChannels,
          single_channel: single,
          until_ms:
            days === null ? undefined : Date.now() + days * 24 * 60 * 60 * 1000,
        }
      : undefined;
    try {
      const result = await createInvite({
        data: { workspaceId, email, guest },
      });
      if (!result.ok) return setProblem(result.error);
      setSentTo(result.value.email);
      setNotEmailed(result.value.emailed === false);
      setLink(result.value.link ?? null);
      setEmail("");
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  async function revoke(inviteId: string) {
    try {
      const result = await revokeInvite({ data: { workspaceId, inviteId } });
      if (!result.ok) setProblem(result.error);
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    }
  }

  return (
    <Card>
      <h2 className="text-[15px] font-semibold">Invite people</h2>
      <p className="mt-0.5 text-sm text-ink-soft">
        {links
          ? "You’ll get a link to send them, which signs them in, and the invitation is waiting for them."
          : "They sign in with the email you enter here and the invitation is waiting for them."}
      </p>
      <form onSubmit={invite} className="mt-3 flex flex-wrap items-end gap-2">
        <div className="min-w-48 flex-1">
          <Field
            label="Their email address"
            type="email"
            name="invite-email"
            placeholder="name@company.com"
            required
            value={email}
            onChange={(event) => setEmail(event.target.value)}
          />
        </div>
        <Button type="submit" busy={busy}>
          Send invite
        </Button>
        {guestable.length > 0 && (
          <fieldset className="mt-1 w-full space-y-2 text-sm">
            <label className="flex items-center gap-2">
              <span className="font-semibold">Invite as</span>
              <select
                className="min-h-8 cursor-pointer rounded-lg border border-field bg-paper px-2"
                value={inviteAs}
                onChange={(event) => {
                  const kind = event.target.value as typeof inviteAs;
                  setInviteAs(kind);
                  // One channel only: the first picked stays.
                  if (kind === "single")
                    setGuestChannels((chosen) => chosen.slice(0, 1));
                }}
              >
                <option value="member">Member</option>
                <option value="multi">Multi-channel guest</option>
                <option value="single">Single-channel guest</option>
              </select>
            </label>
            {asGuest && (
              <div className="space-y-2">
                <p className="text-ink-soft">
                  {single
                    ? "A single-channel guest is in one channel only, and sees only the people there."
                    : "A guest sees only the channels they’re in, and the people there."}{" "}
                  They can’t have agents or invite anyone.
                </p>
                <div className="font-semibold">
                  {single ? "Add to a channel" : "Add to channels"}
                </div>
                {picked.length > 0 && (
                  <ul className="flex flex-wrap gap-1.5">
                    {picked.map((channel) => (
                      <li
                        key={channel.id}
                        className="flex items-center gap-1 rounded-md bg-blue-wash py-0.5 pr-1 pl-2 font-semibold text-blue-deep"
                      >
                        <ChannelMark kind={channel.kind} />
                        {channel.name}
                        <button
                          type="button"
                          aria-label={`Take #${channel.name} off`}
                          className="ml-0.5 cursor-pointer rounded px-1 hover:bg-blue-tint"
                          onClick={() =>
                            setGuestChannels((chosen) =>
                              chosen.filter((id) => id !== channel.id),
                            )
                          }
                        >
                          ×
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
                <input
                  type="search"
                  aria-label="Search for a channel"
                  placeholder="Search for a channel"
                  className="min-h-9 w-full rounded-lg border border-field bg-paper px-3"
                  value={search}
                  onChange={(event) => setSearch(event.target.value)}
                />
                <ul
                  role="listbox"
                  aria-multiselectable={!single}
                  aria-label="Channels"
                  className="max-h-52 overflow-y-auto rounded-lg border border-line bg-paper py-1"
                >
                  {found.map((channel) => {
                    const chosen = guestChannels.includes(channel.id);
                    return (
                      <li
                        key={channel.id}
                        role="option"
                        aria-selected={chosen}
                        tabIndex={0}
                        className={`flex cursor-pointer items-center gap-2 px-3 py-1.5 hover:bg-blue-tint ${chosen ? "bg-blue-wash" : ""}`}
                        onClick={() => pick(channel.id)}
                        onKeyDown={(event) => {
                          if (event.key === "Enter" || event.key === " ") {
                            event.preventDefault();
                            pick(channel.id);
                          }
                        }}
                      >
                        <span className="flex w-4 justify-center text-ink-soft">
                          <ChannelMark kind={channel.kind} />
                        </span>
                        <span className="font-semibold">{channel.name}</span>
                        {chosen && (
                          <span className="ml-auto font-semibold text-blue-deep">
                            ✓
                          </span>
                        )}
                      </li>
                    );
                  })}
                  {found.length === 0 && (
                    <li className="px-3 py-1.5 text-ink-soft">
                      No channel by that name.
                    </li>
                  )}
                </ul>
                <label className="flex items-center gap-2">
                  <span className="font-semibold">Their access ends</span>
                  <select
                    className="min-h-8 cursor-pointer rounded-lg border border-field bg-paper px-2"
                    value={days ?? ""}
                    onChange={(event) =>
                      setDays(
                        event.target.value ? Number(event.target.value) : null,
                      )
                    }
                  >
                    {GUEST_LENGTHS.map(([length, name]) => (
                      <option key={name} value={length ?? ""}>
                        {name}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
            )}
          </fieldset>
        )}
      </form>
      <Problem>{problem}</Problem>
      {sentTo && (
        <p
          role="status"
          className="mt-2 rounded-lg bg-mint-wash px-3 py-2 text-sm font-medium text-mint"
        >
          Invited {sentTo}.
          {notEmailed &&
            !link &&
            (sendsEmail
              ? " They weren’t emailed this time; they’ll see the invitation when they sign in with that address."
              : " They have an account here already, so there’s no link: they’ll see the invitation when they sign in as before.")}
        </p>
      )}
      {sentTo && link && (
        <div className="mt-2">
          <LinkToSend
            link={link}
            what={`Send ${sentTo} this link, however you like: it signs them in, once, to join`}
          />
        </div>
      )}

      {canCancel && invites.length > 0 && (
        <>
          <h3 className="mt-4 text-[13px] font-semibold text-ink-soft">
            Waiting to join
          </h3>
          <ul className="mt-1 divide-y divide-line">
            {invites.map((pending) => (
              <li
                key={pending.id}
                className="flex items-center justify-between gap-3 py-1 text-sm"
              >
                <span className="min-w-0 truncate">{pending.email}</span>
                <Button
                  variant="quiet"
                  className="shrink-0"
                  aria-label={`Cancel the invitation for ${pending.email}`}
                  onClick={() => revoke(pending.id)}
                >
                  Cancel invite
                </Button>
              </li>
            ))}
          </ul>
        </>
      )}
    </Card>
  );
}

/** How high a role is here, for who may make sign-in links for whom: the
 * primary owner, owners, admins, then members and guests. */
function rank(role: Role, primary: boolean): number {
  if (primary) return 3;
  return role === "owner" ? 2 : role === "admin" ? 1 : 0;
}

/** A sign-in link to send, with when it runs out, to copy. */
function LinkToSend({ link, what }: { link: SignInLink; what: string }) {
  const [copied, setCopied] = useState(false);
  const until = new Date(link.expires_at_ms).toLocaleString(undefined, {
    weekday: "short",
    hour: "numeric",
    minute: "2-digit",
  });
  return (
    <div className="rounded-lg bg-mint-wash p-3 text-sm" data-sign-in-link>
      <p className="font-semibold">
        {what}, until {until}. Treat it like a password.
      </p>
      <div className="mt-1.5 flex flex-wrap items-center gap-2">
        <code className="min-w-0 flex-1 rounded bg-paper px-2 py-1 font-mono text-[12px] break-all">
          {link.link}
        </code>
        <Button
          type="button"
          variant="plain"
          onClick={() =>
            void navigator.clipboard
              .writeText(link.link)
              .then(() => setCopied(true))
              .catch(() => setCopied(false))
          }
        >
          {copied ? "Copied" : "Copy"}
        </Button>
      </div>
    </div>
  );
}

/** A sign-in link for yourself, to sign in on another device, or in the
 * desktop app, without a code. */
function OtherDevice() {
  const [link, setLink] = useState<SignInLink | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  async function make() {
    setBusy(true);
    setProblem("");
    try {
      const result = await makeOwnLink();
      if (!result.ok) return setProblem(result.error);
      setLink(result.value);
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Card>
      <h2 className="text-[15px] font-semibold">Sign in on another device</h2>
      <p className="mt-0.5 text-sm text-ink-soft">
        A link that signs you in once, without a code: open it there, or paste
        it into the yaklet app.
      </p>
      {link ? (
        <div className="mt-2">
          <LinkToSend link={link} what="Your sign-in link works once" />
        </div>
      ) : (
        <Button
          variant="plain"
          busy={busy}
          className="mt-2"
          onClick={() => void make()}
        >
          Make a sign-in link
        </Button>
      )}
      <Problem>{problem}</Problem>
    </Card>
  );
}
