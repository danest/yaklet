import {
  Link,
  createFileRoute,
  notFound,
  redirect,
  useRouter,
} from "@tanstack/react-router";
import { useState } from "react";
import type { FormEvent } from "react";
import { Avatar } from "#/components/Avatar";
import { Button, Card, Field, Page, Problem } from "#/components/ui";
import { SOMETHING_WRONG } from "#/lib/messages";
import { GATEWAY_NAMES } from "#/lib/types";
import type {
  Invite,
  Member,
  ModelGateway,
  ModelSource,
  Models,
  Role,
  Secret,
  Sites,
} from "#/lib/types";
import {
  createInvite,
  getWorkspace,
  removeMember,
  transferOwnership,
  removeSecret,
  revokeInvite,
  setModels,
  setSecret,
  updateMember,
  updateWorkspace,
} from "#/server/yaklet";

const ROLE_NAMES: Record<Role, string> = {
  owner: "Owner",
  admin: "Admin",
  member: "Member",
};

const managesPeople = (role: Role) => role === "owner" || role === "admin";

/**
 * Whether `mine` may remove someone with `theirs`: owners anyone else but
 * owners, whom only the primary owner removes; admins only members.
 */
function mayRemove(mine: Role, theirs: Role, primary: boolean) {
  if (theirs === "owner") return primary;
  return mine === "owner" || (mine === "admin" && theirs === "member");
}

export const Route = createFileRoute("/w/$workspaceId")({
  beforeLoad: ({ context, params }) => {
    if (!context.me) throw redirect({ to: "/signin" });
    const workspace = context.me.workspaces.find(
      (candidate) => candidate.id === params.workspaceId,
    );
    if (!workspace) throw notFound();
    return { me: context.me, workspace };
  },
  loader: async ({ params }) => {
    const data = await getWorkspace({
      data: { workspaceId: params.workspaceId },
    });
    if (!data) throw notFound();
    return data;
  },
  component: WorkspacePage,
});

function WorkspacePage() {
  const { me, workspace } = Route.useRouteContext();
  const { members, invites, vault, sites, models, hosted } =
    Route.useLoaderData();
  const manager = managesPeople(workspace.role);
  const canInvite = manager || workspace.members_can_invite === true;

  return (
    <Page>
      <div className="space-y-3">
        <div>
          <Link
            to="/"
            className="text-sm font-medium text-blue no-underline hover:underline"
          >
            ← All workspaces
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
          />
        )}

        {manager && (
          <WhoCanInvite
            workspaceId={workspace.id}
            everyone={workspace.members_can_invite === true}
          />
        )}

        {models && (
          <ModelsCard
            workspaceId={workspace.id}
            models={models}
            manager={manager}
            hosted={hosted}
            names={Object.fromEntries(
              members.map((member) => [member.user_id, member.name]),
            )}
          />
        )}

        {sites && <SitesCard sites={sites} />}

        {vault && (
          <Vault
            workspaceId={workspace.id}
            secrets={vault}
            manager={manager}
            names={Object.fromEntries(
              members.map((member) => [member.user_id, member.name]),
            )}
          />
        )}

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
}: {
  workspaceId: string;
  workspaceName: string;
  member: Member;
  you: boolean;
  mine: Role;
  /** Whether you're the primary owner. */
  primary: boolean;
}) {
  const router = useRouter();
  const [confirming, setConfirming] = useState(false);
  const [handingOver, setHandingOver] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  // Nobody removes or changes the primary owner; only they, other owners.
  const removable =
    !you && !member.primary && mayRemove(mine, member.role, primary);
  const changeable =
    mine === "owner" && !member.primary && (member.role !== "owner" || primary);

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
        {member.primary ? (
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
      {primary && !you && !handingOver && (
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

/** When something happened, as "Nov 22, 9:27 PM". */
const when = (ms: number) =>
  new Date(ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });

/** Dollars as people read them, with "under $0.01" for less. */
function dollars(n: number) {
  return n < 0.01 ? "under $0.01" : `$${n.toFixed(2)}`;
}

/** Tokens as people read them: 1.2M, 340k, 900. */
function tokens(n: number) {
  if (n >= 1_000_000)
    return `${(n / 1_000_000).toFixed(n >= 10_000_000 ? 0 : 1)}M`;
  if (n >= 1_000) return `${Math.round(n / 1_000)}k`;
  return String(n);
}

/**
 * Where the workspace's agents get AI models: this server's gateway, the
 * workspace's own, or none. Owners and admins choose, and see who used how
 * much this month; everyone else sees where they come from.
 */
function ModelsCard({
  workspaceId,
  models,
  manager,
  hosted,
  names,
}: {
  workspaceId: string;
  models: Models;
  manager: boolean;
  /** On the hosted service, what the server provides is yaklet's. */
  hosted: boolean;
  names: Record<string, string>;
}) {
  const router = useRouter();
  const [source, setSource] = useState<ModelSource>(models.source);
  const [gateway, setGateway] = useState<ModelGateway>(
    models.source === "own" && models.gateway ? models.gateway : "open_router",
  );
  const [key, setKey] = useState("");
  const [account, setAccount] = useState(models.account ?? "");
  const [gatewayId, setGatewayId] = useState(models.gateway_id ?? "");
  const [limit, setLimit] = useState(
    models.monthly_tokens === undefined ? "" : String(models.monthly_tokens),
  );
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const [saved, setSaved] = useState(false);
  const providedName = models.provided ? GATEWAY_NAMES[models.provided] : "";
  const whose = hosted ? "yaklet’s" : "this server’s";
  const keyKept =
    models.source === "own" &&
    models.gateway === gateway &&
    models.key_set_at_ms;

  const where =
    models.source === "off"
      ? "Agents here bring their own models, as Claude Code and Codex do."
      : models.source === "provided"
        ? `Agents here can use ${whose} models, through ${providedName}.`
        : `Agents here can use the workspace’s own ${models.gateway ? GATEWAY_NAMES[models.gateway] : "gateway"}.`;
  // With the server's models, its limit applies too: whichever is less.
  const limits = [
    models.monthly_tokens,
    models.source === "provided" ? models.server_monthly_tokens : undefined,
  ].filter((one): one is number => one !== undefined);
  const effective = limits.length ? Math.min(...limits) : undefined;
  const used =
    models.source === "off"
      ? ""
      : ` ${tokens(models.used_tokens)} tokens used this month${
          effective !== undefined ? ` of ${tokens(effective)}` : ""
        }${models.used_cost > 0 ? `, about ${dollars(models.used_cost)}` : ""}.`;

  async function save(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    setSaved(false);
    const monthly =
      limit.trim() === "" ? undefined : Number(limit.replace(/[,_\s]/g, ""));
    if (monthly !== undefined && !(Number.isFinite(monthly) && monthly >= 0)) {
      setBusy(false);
      return setProblem(
        "The monthly limit is a number of tokens, or empty for none.",
      );
    }
    try {
      const result = await setModels({
        data: {
          workspaceId,
          source,
          gateway: source === "own" ? gateway : undefined,
          key: source === "own" && key ? key : undefined,
          account:
            source === "own" && gateway === "cloudflare" ? account : undefined,
          gatewayId:
            source === "own" && gateway === "cloudflare"
              ? gatewayId
              : undefined,
          monthlyTokens: monthly,
        },
      });
      if (!result.ok) return setProblem(result.error);
      setKey("");
      setSaved(true);
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card>
      <h2 className="text-[15px] font-semibold">Models for agents</h2>
      <p className="mt-0.5 text-sm text-ink-soft">
        {where}
        {used} Agents get a token that only works for model calls; the key stays
        on the server.
      </p>
      {manager && (
        <form onSubmit={save} className="mt-3 space-y-3 text-sm">
          <fieldset className="space-y-1.5">
            <label className="flex cursor-pointer items-center gap-2">
              <input
                type="radio"
                name="models-source"
                checked={source === "off"}
                onChange={() => setSource("off")}
              />
              None: agents bring their own
            </label>
            {models.provided && (
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="radio"
                  name="models-source"
                  checked={source === "provided"}
                  onChange={() => setSource("provided")}
                />
                Use {whose} models, through {providedName}
              </label>
            )}
            <label className="flex cursor-pointer items-center gap-2">
              <input
                type="radio"
                name="models-source"
                checked={source === "own"}
                onChange={() => setSource("own")}
              />
              Use the workspace’s own gateway key
            </label>
          </fieldset>
          {source === "own" && (
            <div className="space-y-2 rounded-lg bg-blue-tint p-3">
              <label className="flex items-center gap-2">
                <span className="font-semibold">Gateway</span>
                <select
                  className="min-h-8 cursor-pointer rounded-lg border border-field bg-paper px-2"
                  value={gateway}
                  onChange={(event) =>
                    setGateway(event.target.value as ModelGateway)
                  }
                >
                  {(Object.keys(GATEWAY_NAMES) as ModelGateway[]).map((one) => (
                    <option key={one} value={one}>
                      {GATEWAY_NAMES[one]}
                    </option>
                  ))}
                </select>
              </label>
              <Field
                label={gateway === "cloudflare" ? "API token" : "API key"}
                type="password"
                autoComplete="off"
                placeholder={
                  keyKept
                    ? `Set ${new Date(models.key_set_at_ms ?? 0).toLocaleDateString()}${
                        models.key_set_by && names[models.key_set_by]
                          ? ` by ${names[models.key_set_by]}`
                          : ""
                      }; paste a new one to change it`
                    : `Paste the ${GATEWAY_NAMES[gateway]} key`
                }
                value={key}
                onChange={(event) => setKey(event.target.value)}
              />
              {gateway === "cloudflare" && (
                <div className="flex flex-wrap gap-2">
                  <div className="min-w-40 flex-1">
                    <Field
                      label="Account ID"
                      value={account}
                      onChange={(event) => setAccount(event.target.value)}
                    />
                  </div>
                  <div className="min-w-40 flex-1">
                    <Field
                      label="Gateway ID"
                      value={gatewayId}
                      onChange={(event) => setGatewayId(event.target.value)}
                    />
                  </div>
                </div>
              )}
            </div>
          )}
          {source !== "off" && (
            <Field
              label="Most tokens a month, for the whole workspace"
              inputMode="numeric"
              placeholder={
                source === "provided" &&
                models.server_monthly_tokens !== undefined
                  ? `None of its own: ${whose} limit, ${tokens(models.server_monthly_tokens)}, applies`
                  : "No limit"
              }
              value={limit}
              onChange={(event) => setLimit(event.target.value)}
            />
          )}
          {models.source === "own" && source !== "own" && (
            <p className="text-ink-soft">
              Saving this removes the workspace’s key from the server.
            </p>
          )}
          <div className="flex items-center gap-3">
            <Button type="submit" busy={busy}>
              Save
            </Button>
            {saved && <span className="text-mint">Saved.</span>}
          </div>
          <Problem>{problem}</Problem>
        </form>
      )}
      {manager && models.usage && models.usage.length > 0 && (
        <>
          <h3 className="mt-4 text-[13px] font-semibold text-ink-soft">
            This month
          </h3>
          <ul className="mt-1 divide-y divide-line text-sm">
            {models.usage.map((one) => (
              <li key={one.user_id} className="flex items-center gap-3 py-1">
                <span className="min-w-0 flex-1 truncate">
                  {names[one.user_id] ?? "Someone who left"}
                </span>
                <span className="text-ink-soft">
                  {one.calls} {one.calls === 1 ? "call" : "calls"}
                </span>
                <span className="w-14 text-right">{tokens(one.tokens)}</span>
                {one.cost > 0 && (
                  <span className="w-16 text-right text-ink-soft">
                    {dollars(one.cost)}
                  </span>
                )}
              </li>
            ))}
          </ul>
        </>
      )}
    </Card>
  );
}

/** What's deployed in the company's Cloudflare account, with its addresses. */
function SitesCard({ sites }: { sites: Sites }) {
  return (
    <Card>
      <h2 className="text-[15px] font-semibold">Sites</h2>
      <p className="mt-0.5 text-sm text-ink-soft">
        What’s deployed in your company’s Cloudflare account
        {sites.account ? `, ${sites.account}` : ""}, by people and agents.
      </p>
      {sites.problem && (
        <p className="mt-2 rounded-lg bg-blue-tint px-3 py-2 text-sm">
          {sites.problem}
        </p>
      )}
      {sites.sites.length === 0 && !sites.problem && (
        <p className="mt-2 text-sm text-ink-soft">Nothing’s deployed yet.</p>
      )}
      {sites.sites.length > 0 && (
        <ul className="mt-3 divide-y divide-line">
          {sites.sites.map((site) => (
            <li key={`${site.kind}-${site.name}`} className="py-2 text-sm">
              <span className="font-semibold">{site.name}</span>{" "}
              <span className="rounded bg-line px-1.5 text-[11px] text-ink-soft">
                {site.kind === "pages" ? "Pages" : "Worker"}
              </span>
              <span className="mt-0.5 flex flex-wrap gap-x-3">
                {(site.urls ?? []).map((url) => (
                  <a
                    key={url}
                    href={url}
                    target="_blank"
                    rel="noreferrer"
                    className="text-blue"
                  >
                    {url.replace(/^https:\/\//, "")}
                  </a>
                ))}
              </span>
              <span
                className="block text-[12px] text-ink-soft"
                suppressHydrationWarning
              >
                {site.updated_at_ms
                  ? `Deployed ${when(site.updated_at_ms)}`
                  : ""}
                {site.from ? " · from an agent’s answer in yaklet" : ""}
                {(site.urls ?? []).length === 0
                  ? " · no address of its own"
                  : ""}
              </span>
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}

/**
 * The vault: secrets the workspace's agents use. Everyone sees what's in it,
 * never a value; owners and admins add, replace and remove secrets.
 */
function Vault({
  workspaceId,
  secrets,
  manager,
  names,
}: {
  workspaceId: string;
  secrets: Secret[];
  manager: boolean;
  /** People's names by id, for who changed what. */
  names: Record<string, string>;
}) {
  const router = useRouter();
  const [name, setName] = useState("");
  const [value, setValue] = useState("");
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  // The secret whose value is being replaced, or confirmed for removal.
  const [replacing, setReplacing] = useState("");
  const [removing, setRemoving] = useState("");
  const [newValue, setNewValue] = useState("");
  // The secret being replaced or removed just now.
  const [changing, setChanging] = useState("");

  async function add(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    try {
      const result = await setSecret({
        data: { workspaceId, name: name.trim(), value, add: { note } },
      });
      if (!result.ok) return setProblem(result.error);
      setName("");
      setValue("");
      setNote("");
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  async function replace(secret: Secret) {
    setProblem("");
    setChanging(secret.name);
    try {
      // Its note, and who may use it, stay as they are.
      const result = await setSecret({
        data: { workspaceId, name: secret.name, value: newValue },
      });
      if (!result.ok) return setProblem(result.error);
      setReplacing("");
      setNewValue("");
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setChanging("");
    }
  }

  async function remove(secretName: string) {
    setProblem("");
    setChanging(secretName);
    try {
      const result = await removeSecret({
        data: { workspaceId, name: secretName },
      });
      if (!result.ok) return setProblem(result.error);
      setRemoving("");
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setChanging("");
    }
  }

  return (
    <Card>
      <h2 className="text-[15px] font-semibold">Vault</h2>
      <p className="mt-0.5 text-sm text-ink-soft">
        Secrets your agents use, such as an API token for your company’s
        Cloudflare account. Nobody sees a value here once it’s saved. As an
        agent starts, its owner’s app gets the ones it may use, and they’re
        hidden in whatever agents write. An agent that runs commands can use
        them as it likes, so give each token only what it needs.
      </p>
      {secrets.length > 0 && (
        <ul className="mt-3 divide-y divide-line">
          {secrets.map((secret) => (
            <li key={secret.name} className="py-2 text-sm">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="min-w-0">
                  <code className="font-mono font-semibold break-all">
                    {secret.name}
                  </code>
                  {secret.note && (
                    <span className="block text-ink-soft">{secret.note}</span>
                  )}
                  {secret.damaged && (
                    <span className="block text-coral">
                      It can’t be opened, as the server’s key changed, so no
                      agent gets it. Replace it to use it again.
                    </span>
                  )}
                  <span
                    className="block text-[12px] text-ink-soft"
                    suppressHydrationWarning
                  >
                    {secret.agents
                      ? `${secret.agents.length} chosen agent${secret.agents.length === 1 ? "" : "s"}`
                      : "Owners’ and admins’ agents"}
                    {" · "}set by {names[secret.updated_by] ?? "someone"},{" "}
                    {when(secret.updated_at_ms)}
                    {secret.used_at_ms
                      ? ` · last used ${when(secret.used_at_ms)}`
                      : " · not used yet"}
                  </span>
                </div>
                {manager && (
                  <div className="flex shrink-0 gap-1">
                    <Button
                      variant="quiet"
                      aria-label={`Replace ${secret.name}`}
                      aria-expanded={replacing === secret.name}
                      onClick={() => {
                        setReplacing(
                          replacing === secret.name ? "" : secret.name,
                        );
                        setNewValue("");
                        setRemoving("");
                      }}
                    >
                      Replace
                    </Button>
                    <Button
                      variant="quiet"
                      aria-label={`Remove ${secret.name}`}
                      aria-expanded={removing === secret.name}
                      onClick={() => {
                        setRemoving(
                          removing === secret.name ? "" : secret.name,
                        );
                        setReplacing("");
                      }}
                    >
                      Remove
                    </Button>
                  </div>
                )}
              </div>
              {replacing === secret.name && (
                <form
                  className="mt-2 flex flex-wrap items-end gap-2"
                  onSubmit={(event) => {
                    event.preventDefault();
                    void replace(secret);
                  }}
                >
                  <div className="min-w-48 flex-1">
                    <Field
                      label={`New value for ${secret.name}`}
                      type="password"
                      name={`replace-${secret.name}`}
                      autoComplete="new-password"
                      required
                      minLength={8}
                      value={newValue}
                      onChange={(event) => setNewValue(event.target.value)}
                    />
                  </div>
                  <Button type="submit" busy={changing === secret.name}>
                    Save
                  </Button>
                  <Button variant="quiet" onClick={() => setReplacing("")}>
                    Cancel
                  </Button>
                </form>
              )}
              {removing === secret.name && (
                <div className="mt-2 flex flex-wrap items-center gap-3 rounded-lg bg-coral-wash px-3 py-2">
                  <span>
                    Remove {secret.name}? Agents started after this won’t have
                    it.
                  </span>
                  <Button
                    busy={changing === secret.name}
                    onClick={() => remove(secret.name)}
                  >
                    Remove {secret.name}
                  </Button>
                  <Button variant="quiet" onClick={() => setRemoving("")}>
                    Cancel
                  </Button>
                </div>
              )}
            </li>
          ))}
        </ul>
      )}
      {secrets.length === 0 && !manager && (
        <p className="mt-2 text-sm text-ink-soft">Nothing in it yet.</p>
      )}
      {manager && (
        <form onSubmit={add} className="mt-3 grid gap-2 sm:grid-cols-2">
          <Field
            label="Name"
            name="secret-name"
            placeholder="CLOUDFLARE_API_TOKEN"
            autoComplete="off"
            required
            value={name}
            onChange={(event) =>
              setName(
                event.target.value.toUpperCase().replace(/[^A-Z0-9_]/g, "_"),
              )
            }
          />
          <Field
            label="Value"
            type="password"
            name="secret-value"
            autoComplete="new-password"
            required
            minLength={8}
            value={value}
            onChange={(event) => setValue(event.target.value)}
          />
          <div className="sm:col-span-2">
            <Field
              label="What it’s for (optional)"
              name="secret-note"
              placeholder="Deploys to the company Cloudflare account"
              value={note}
              onChange={(event) => setNote(event.target.value)}
            />
          </div>
          <div className="sm:col-span-2 flex flex-wrap items-center gap-3">
            <Button type="submit" busy={busy}>
              Add secret
            </Button>
            <span className="text-[12px] text-ink-soft">
              For owners’ and admins’ agents. Choose others in the desktop app.
            </span>
          </div>
        </form>
      )}
      <Problem>{problem}</Problem>
    </Card>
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
}: {
  workspaceId: string;
  invites: Invite[];
  /** Owners and admins see who's waiting to join, and can cancel. */
  canCancel: boolean;
}) {
  const router = useRouter();
  const [email, setEmail] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const [sentTo, setSentTo] = useState("");
  const [notEmailed, setNotEmailed] = useState(false);

  async function invite(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    setSentTo("");
    setNotEmailed(false);
    try {
      const result = await createInvite({ data: { workspaceId, email } });
      if (!result.ok) return setProblem(result.error);
      setSentTo(result.value.email);
      setNotEmailed(result.value.emailed === false);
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
        They sign in with the email you enter here and the invitation is waiting
        for them.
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
      </form>
      <Problem>{problem}</Problem>
      {sentTo && (
        <p
          role="status"
          className="mt-2 rounded-lg bg-mint-wash px-3 py-2 text-sm font-medium text-mint"
        >
          Invited {sentTo}.
          {notEmailed &&
            " They weren’t emailed this time; they’ll see the invitation when they sign in with that address."}
        </p>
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
