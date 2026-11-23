import {
  Link,
  createFileRoute,
  notFound,
  useRouter,
} from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import type { FormEvent, ReactNode } from "react";
import { AiCard } from "#/components/AiCard";
import { Button, Card, Field, Page, Problem } from "#/components/ui";
import { SOMETHING_WRONG } from "#/lib/messages";
import { APP_SCOPES, GATEWAY_NAMES } from "#/lib/types";
import type {
  AiSettings,
  App,
  Balance,
  ModelGateway,
  ModelSource,
  Models,
  Role,
  Secret,
  Sites,
  WebTools,
} from "#/lib/types";
import {
  addWebhook,
  createApp,
  getBalances,
  newAppToken,
  newWebhookAddress,
  removeApp,
  removeWebhook,
  setAppScopes,
  getIntegrations,
  removeCloudflare,
  removeSecret,
  setCloudflare,
  setModels,
  setSecret,
  setWebTools,
} from "#/server/yaklet";

// The services a workspace's agents use, set up once for everyone: what's
// set up, with whether it's on and what's left to spend, and "Add an
// integration" for the rest. Each opens (?open=…) to what it's for, how to
// get its key step by step, and what agents may do with it.

/** Something the workspace's agents can use. */
type IntegrationId =
  | "apps"
  | "tinyfish"
  | "openrouter"
  | "vercel"
  | "cloudflare-ai"
  | "provided-models"
  | "cloudflare"
  | "other-keys";

const IDS: IntegrationId[] = [
  "apps",
  "tinyfish",
  "provided-models",
  "openrouter",
  "vercel",
  "cloudflare-ai",
  "cloudflare",
  "other-keys",
];

/** Which gateway each model integration is. */
const GATEWAYS: Partial<Record<IntegrationId, ModelGateway>> = {
  openrouter: "open_router",
  vercel: "vercel",
  "cloudflare-ai": "cloudflare",
};

const gatewayId = (gateway: ModelGateway): IntegrationId =>
  gateway === "open_router"
    ? "openrouter"
    : gateway === "vercel"
      ? "vercel"
      : "cloudflare-ai";

const KINDS: Record<IntegrationId, string> = {
  apps: "API",
  tinyfish: "Web search",
  openrouter: "Models",
  vercel: "Models",
  "cloudflare-ai": "Models",
  "provided-models": "Models",
  cloudflare: "Sites",
  "other-keys": "Vault",
};

const ABOUT: Record<IntegrationId, string> = {
  apps: "Your own tools and scripts post into channels: incoming webhooks that take Slack’s messages, and a bot token for an API shaped like Slack’s.",
  tinyfish:
    "Every agent here can search the web and read pages, whatever its owner has installed. Free within TinyFish’s daily allowance.",
  openrouter:
    "Agents here can use models from many companies with one OpenRouter key, paid from its credits.",
  vercel:
    "Agents here can use models from many companies with one key, paid from your Vercel team’s AI Gateway Credits.",
  "cloudflare-ai":
    "Agents here can use Workers AI models through your Cloudflare account’s AI Gateway.",
  "provided-models":
    "Agents here can use models without a key of your own, up to a monthly limit.",
  cloudflare:
    "Everyone sees what’s deployed in your company’s Cloudflare account, and agents can deploy Workers and Pages sites to it.",
  "other-keys":
    "Any other key or token agents use, given to them by a name their tools look for.",
};

/** Each badge's letters and color. */
const BADGES: Record<IntegrationId, [string, string]> = {
  apps: ["{ }", "#334155"],
  tinyfish: ["TF", "#0e7c86"],
  openrouter: ["OR", "#6d4ed8"],
  vercel: ["▲", "#111111"],
  "cloudflare-ai": ["AI", "#d9661e"],
  "provided-models": ["y", "#1f5fbf"],
  cloudflare: ["CF", "#f38020"],
  "other-keys": ["🔑", "#51607a"],
};

/** The vault's names for the Cloudflare integration's token and account. */
const CLOUDFLARE_TOKEN = "CLOUDFLARE_API_TOKEN";
const CLOUDFLARE_ACCOUNT = "CLOUDFLARE_ACCOUNT_ID";

const managesPeople = (role: Role) => role === "owner" || role === "admin";

/** When something happened, as "Nov 22, 9:27 PM". */
const when = (ms: number) =>
  new Date(ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });

/** Tokens as people read them: 1.2M, 340k, 900. */
function tokens(n: number) {
  if (n >= 1_000_000)
    return `${(n / 1_000_000).toFixed(n >= 10_000_000 ? 0 : 1)}M`;
  if (n >= 1_000) return `${Math.round(n / 1_000)}k`;
  return String(n);
}

/** Dollars as people read them, with "under $0.01" for less. */
function dollars(n: number) {
  return n < 0.01 ? "under $0.01" : `$${n.toFixed(2)}`;
}

/** A key as it can be: printable ASCII, not the page that makes them. */
const looksLikeKey = (key: string) =>
  /^[\x21-\x7e]{1,512}$/.test(key) && !key.includes("://");

interface Data {
  names: Record<string, string>;
  vault: Secret[] | null;
  sites: Sites | null;
  models: Models | null;
  web: WebTools | null;
  hosted: boolean;
  ai: AiSettings | null;
  apps: App[] | null;
  channels: { id: string; name: string; kind: string }[];
}

/** Whether the workspace's agents are on: off, what they use is out of
 * sight. */
const agentsOn = (data: Data) => data.ai?.features.agents !== false;

/** Whether an integration is for agents: all but Cloudflare's sites and
 * apps. */
const forAgents = (id: IntegrationId) => id !== "cloudflare" && id !== "apps";

export const Route = createFileRoute("/w/$workspaceId/integrations")({
  head: () => ({ meta: [{ title: "Integrations · yaklet" }] }),
  validateSearch: (
    search: Record<string, unknown>,
  ): { open?: IntegrationId } =>
    typeof search.open === "string" &&
    IDS.includes(search.open as IntegrationId)
      ? { open: search.open as IntegrationId }
      : {},
  loader: async ({ params, context }): Promise<Data | null> => {
    // A guest has none of this.
    if (context.workspace.guest) return null;
    const data = await getIntegrations({
      data: { workspaceId: params.workspaceId },
    });
    if (!data) throw notFound();
    return data;
  },
  component: IntegrationsPage,
});

/** What's set up, from what the server said, in the order it's listed. */
function addedOf(data: Data): IntegrationId[] {
  const added: IntegrationId[] = [];
  if (data.apps && data.apps.length > 0) added.push("apps");
  if (data.web && data.web.source !== "off") added.push("tinyfish");
  if (data.models?.source === "own" && data.models.gateway)
    added.push(gatewayId(data.models.gateway));
  if (data.models?.source === "provided") added.push("provided-models");
  if (data.vault?.some((secret) => secret.name === CLOUDFLARE_TOKEN))
    added.push("cloudflare");
  if (otherKeys(data.vault).length > 0) added.push("other-keys");
  return agentsOn(data) ? added : added.filter((id) => !forAgents(id));
}

/** What could be set up here, set up or not. */
function availableOf(data: Data): IntegrationId[] {
  const all: IntegrationId[] = [];
  if (data.apps) all.push("apps");
  if (data.web) all.push("tinyfish");
  if (data.models) {
    if (data.models.provided) all.push("provided-models");
    all.push("openrouter", "vercel", "cloudflare-ai");
  }
  if (data.vault) all.push("cloudflare", "other-keys");
  return agentsOn(data) ? all : all.filter((id) => !forAgents(id));
}

/** The vault's secrets that aren't an integration's. */
const otherKeys = (vault: Secret[] | null) =>
  (vault ?? []).filter(
    (secret) =>
      secret.name !== CLOUDFLARE_TOKEN && secret.name !== CLOUDFLARE_ACCOUNT,
  );

function nameOf(id: IntegrationId, hosted: boolean) {
  switch (id) {
    case "apps":
      return "Apps and webhooks";
    case "tinyfish":
      return "TinyFish";
    case "provided-models":
      return hosted ? "yaklet’s models" : "This server’s models";
    case "cloudflare":
      return "Cloudflare";
    case "other-keys":
      return "Other keys";
    default:
      return GATEWAY_NAMES[GATEWAYS[id]!];
  }
}

/** This month's use of the workspace's models, and its limit. */
function modelsUsed(models: Models) {
  const limits = [
    models.monthly_tokens,
    models.source === "provided" ? models.server_monthly_tokens : undefined,
  ].filter((one): one is number => one !== undefined);
  const limit = limits.length ? Math.min(...limits) : undefined;
  return `${tokens(models.used_tokens)} tokens this month${
    limit !== undefined ? ` of ${tokens(limit)}` : ""
  }${models.used_cost > 0 ? `, about ${dollars(models.used_cost)}` : ""}.`;
}

/** How an integration is doing, in a line. */
function statusOf(id: IntegrationId, data: Data): string {
  const whose = data.hosted ? "yaklet’s" : "this server’s";
  const { web, models } = data;
  switch (id) {
    case "apps": {
      const apps = data.apps ?? [];
      if (apps.length === 0) return "Not set up.";
      const hooks = apps.reduce((n, app) => n + app.webhooks.length, 0);
      return `${apps.length} ${apps.length === 1 ? "app" : "apps"}: ${apps.map((app) => app.name).join(", ")}${hooks ? `, with ${hooks} ${hooks === 1 ? "webhook" : "webhooks"}` : ""}.`;
    }
    case "tinyfish": {
      if (!web || web.source === "off") return "Not set up.";
      const what =
        web.search && web.pages
          ? "searching the web and reading pages"
          : web.search
            ? "searching the web"
            : "reading pages";
      if (web.source === "provided" && !web.on)
        return `Off: ${whose} TinyFish key isn’t provided any more. Use your own instead.`;
      if (web.source === "provided")
        return `On: ${what}, with ${whose} key. Today, ${web.searches_today} of ${web.provided_daily_searches ?? 0} searches and ${web.pages_today} of ${web.provided_daily_pages ?? 0} pages.`;
      return `On: ${what}, with the workspace’s key. Today, ${web.searches_today} ${web.searches_today === 1 ? "search" : "searches"} and ${web.pages_today} ${web.pages_today === 1 ? "page" : "pages"}.`;
    }
    case "provided-models":
      if (models?.source === "own" && models.gateway)
        return `Not set up. Agents use ${GATEWAY_NAMES[models.gateway]} now: this would take its place, and its key would be removed from the server.`;
      if (!models || models.source !== "provided") return "Not set up.";
      if (!models.provided)
        return `Off: ${whose} models aren’t provided any more. Use a gateway of your own instead.`;
      return `On, through ${models.provided ? GATEWAY_NAMES[models.provided] : "its gateway"}. ${modelsUsed(models)}`;
    case "cloudflare": {
      const sites = data.sites;
      if (!data.vault?.some((secret) => secret.name === CLOUDFLARE_TOKEN))
        return "Not set up.";
      if (!sites) return "Cloudflare couldn’t be asked just now.";
      if (sites.problem) return sites.problem;
      const count =
        sites.sites.length === 0
          ? "nothing"
          : sites.sites.length === 1
            ? "1 site"
            : `${sites.sites.length} sites`;
      return `${sites.account ? `${sites.account}: ` : ""}${count} deployed.`;
    }
    case "other-keys": {
      const keys = otherKeys(data.vault);
      if (keys.length === 0) return "Nothing in the vault yet.";
      return `${keys.length} ${keys.length === 1 ? "key" : "keys"}: ${keys.map((secret) => secret.name).join(", ")}`;
    }
    default: {
      const gateway = GATEWAYS[id]!;
      if (!models) return "Not set up.";
      if (models.source !== "own" || models.gateway !== gateway) {
        if (models.source === "own" && models.gateway)
          return `Not set up. Agents use ${GATEWAY_NAMES[models.gateway]} now: this would take its place, and its key would be removed from the server.`;
        if (models.source === "provided")
          return `Not set up. Agents use ${whose} models now: this would take their place.`;
        return "Not set up.";
      }
      return `On, with the workspace’s key. ${modelsUsed(models)}`;
    }
  }
}

/** Which balance is an integration's. */
const balanceOf = (id: IntegrationId, balances: Balance[] | null) =>
  balances?.find(
    (balance) =>
      balance.integration ===
      (id === "tinyfish" ? "tinyfish" : GATEWAYS[id] ? "models" : ""),
  );

function IntegrationsPage() {
  const { workspace } = Route.useRouteContext();
  const data = Route.useLoaderData();
  const { open } = Route.useSearch();
  const manager = managesPeople(workspace.role);
  // What's left to spend, asked once the page shows: services can take a
  // few seconds.
  const [balances, setBalances] = useState<Balance[] | null>(null);
  const [asking, setAsking] = useState(false);
  const router = useRouter();
  const [round, setRound] = useState(0);
  const hasData = !!data;
  useEffect(() => {
    if (!manager || !hasData) return;
    let current = true;
    setAsking(true);
    getBalances({ data: { workspaceId: workspace.id } })
      .then((result) => {
        if (current) setBalances(result.ok ? result.value : null);
      })
      .catch(() => {
        if (current) setBalances(null);
      })
      .finally(() => {
        if (current) setAsking(false);
      });
    return () => {
      current = false;
    };
  }, [manager, workspace.id, round, hasData]);
  /** After a change: the page's data again, and what's left. */
  const refresh = async () => {
    await router.invalidate();
    setRound((n) => n + 1);
  };

  if (!data) {
    return (
      <Page>
        <BackToChat workspaceId={workspace.id} />
        <Card>
          <h1 className="text-[22px] font-bold">Integrations</h1>
          <p className="mt-1 text-sm text-ink-soft">
            Guests don’t have agents, so there’s nothing here for you.
          </p>
        </Card>
      </Page>
    );
  }

  return (
    <Page>
      <div className="space-y-3">
        {open ? (
          <Link
            to="/w/$workspaceId/integrations"
            params={{ workspaceId: workspace.id }}
            search={{}}
            className="text-sm font-medium text-blue no-underline hover:underline"
          >
            ← Integrations
          </Link>
        ) : (
          <BackToChat workspaceId={workspace.id} />
        )}
        {open && !agentsOn(data) && forAgents(open) ? (
          <Card>
            <h1 className="text-[22px] font-bold">
              {nameOf(open, data.hosted)}
            </h1>
            <p className="mt-1 text-sm text-ink-soft">
              Agents are off in this workspace, so what they use is out of
              sight. An owner or admin can turn them back on under AI, on
              Integrations or in Settings.
            </p>
          </Card>
        ) : open ? (
          <Detail
            key={open}
            id={open}
            data={data}
            manager={manager}
            balance={balanceOf(open, balances)}
            asking={asking}
            workspaceId={workspace.id}
            refresh={refresh}
          />
        ) : (
          <List
            data={data}
            manager={manager}
            balances={balances}
            workspaceId={workspace.id}
          />
        )}
      </div>
    </Page>
  );
}

function BackToChat({ workspaceId }: { workspaceId: string }) {
  return (
    <Link
      to="/w/$workspaceId"
      params={{ workspaceId }}
      className="text-sm font-medium text-blue no-underline hover:underline"
    >
      ← Back to the chat
    </Link>
  );
}

function Badge({ id, size = 32 }: { id: IntegrationId; size?: number }) {
  const [letters, color] = BADGES[id];
  return (
    <span
      aria-hidden="true"
      className="flex shrink-0 items-center justify-center font-bold text-white"
      style={{
        width: size,
        height: size,
        borderRadius: size / 4,
        background: color,
        fontSize: size * 0.38,
      }}
    >
      {letters}
    </span>
  );
}

/** What's set up, and for owners and admins, the rest to add. */
function List({
  data,
  manager,
  balances,
  workspaceId,
}: {
  data: Data;
  manager: boolean;
  balances: Balance[] | null;
  workspaceId: string;
}) {
  const added = addedOf(data);
  const available = availableOf(data).filter((id) => !added.includes(id));
  const [picking, setPicking] = useState(added.length === 0);
  return (
    <>
      <div>
        <h1 className="text-[22px] font-bold">Integrations</h1>
        <p className="mt-0.5 text-sm text-ink-soft">
          The services your workspace’s agents use, set up once for everyone
          here: nobody needs them on their own computer. Keys stay on the
          server, or in the vault for tools agents run themselves.
        </p>
      </div>
      {data.ai && (
        <AiCard workspaceId={workspaceId} ai={data.ai} manager={manager} />
      )}
      {added.length > 0 ? (
        <Card>
          <h2 className="text-[15px] font-semibold">Set up</h2>
          <ul className="mt-2 space-y-2">
            {added.map((id) => (
              <Row
                key={id}
                id={id}
                data={data}
                workspaceId={workspaceId}
                detail={statusOf(id, data)}
                balance={balanceOf(id, balances)}
                action="Manage"
              />
            ))}
          </ul>
        </Card>
      ) : (
        <p className="text-sm text-ink-soft">Nothing’s set up yet.</p>
      )}
      {!manager && (
        <p className="text-sm text-ink-soft">
          Owners and admins set up integrations.
        </p>
      )}
      {manager && available.length > 0 && !picking && (
        <Button type="button" onClick={() => setPicking(true)}>
          Add an integration
        </Button>
      )}
      {manager && available.length > 0 && picking && (
        <Card>
          <h2 className="text-[15px] font-semibold">Add an integration</h2>
          <ul className="mt-2 space-y-2">
            {available.map((id) => (
              <Row
                key={id}
                id={id}
                data={data}
                workspaceId={workspaceId}
                detail={ABOUT[id]}
                action="Set up"
              />
            ))}
          </ul>
        </Card>
      )}
    </>
  );
}

function Row({
  id,
  data,
  workspaceId,
  detail,
  balance,
  action,
}: {
  id: IntegrationId;
  data: Data;
  workspaceId: string;
  detail: string;
  balance?: Balance;
  action: string;
}) {
  return (
    <li>
      <Link
        to="/w/$workspaceId/integrations"
        params={{ workspaceId }}
        search={{ open: id }}
        data-integration={id}
        className="flex items-center gap-3 rounded-lg border border-line px-3 py-2.5 text-ink no-underline hover:bg-blue-tint"
      >
        <Badge id={id} />
        <span className="min-w-0 flex-1">
          <span className="flex items-baseline gap-2">
            <span className="font-semibold">{nameOf(id, data.hosted)}</span>
            <span className="text-[12px] text-ink-soft">{KINDS[id]}</span>
          </span>
          <span className="block text-[13px] text-ink-soft">{detail}</span>
          {balance && (
            <span
              className={`block text-[13px] ${balance.low ? "text-coral" : ""}`}
              data-balance
            >
              {balance.said}
            </span>
          )}
        </span>
        <span className="shrink-0 text-[13px] font-medium text-blue">
          {action}
        </span>
      </Link>
    </li>
  );
}

/** One integration: what it's for, how it's doing, how to set it up, and
 * what agents may do with it. */
function Detail({
  id,
  data,
  manager,
  balance,
  asking,
  workspaceId,
  refresh,
}: {
  id: IntegrationId;
  data: Data;
  manager: boolean;
  balance?: Balance;
  asking: boolean;
  workspaceId: string;
  refresh: () => Promise<void>;
}) {
  const added = addedOf(data).includes(id);
  const props = { data, manager, added, workspaceId, refresh };
  // Models come from one place at a time: what this would take the place of.
  const status = statusOf(id, data);
  const replacing = status.startsWith("Not set up. ")
    ? status.slice("Not set up. ".length)
    : "";
  return (
    <>
      <div className="flex items-center gap-3">
        <Badge id={id} size={44} />
        <div>
          <h1 className="text-[22px] leading-tight font-bold">
            {nameOf(id, data.hosted)}
          </h1>
          <p className="text-sm text-ink-soft">{KINDS[id]}</p>
        </div>
      </div>
      <p className="text-sm">{ABOUT[id]}</p>
      {!added && replacing && (
        <p className="rounded-lg bg-blue-tint px-3 py-2 text-sm" data-replacing>
          {replacing}
        </p>
      )}
      {added && (
        <Card>
          <h2 className="text-[15px] font-semibold">Now</h2>
          <p className="mt-1 text-sm" data-now>
            {statusOf(id, data)}
          </p>
          {balance ? (
            <p
              className={`mt-1 text-sm ${balance.low ? "font-medium text-coral" : ""}`}
              data-balance
            >
              {balance.said}
            </p>
          ) : (
            asking &&
            manager &&
            (id === "tinyfish" || GATEWAYS[id]) && (
              <p className="mt-1 text-sm text-ink-soft">
                Asking what’s left to spend…
              </p>
            )
          )}
        </Card>
      )}
      {id === "tinyfish" && data.web && <TinyFish web={data.web} {...props} />}
      {GATEWAYS[id] && data.models && (
        <Gateway gateway={GATEWAYS[id]!} models={data.models} {...props} />
      )}
      {id === "provided-models" && data.models && (
        <ProvidedModels models={data.models} {...props} />
      )}
      {id === "cloudflare" && <Cloudflare {...props} />}
      {id === "apps" && data.apps && <Apps apps={data.apps} {...props} />}
      {id === "other-keys" && data.vault && (
        <Vault
          workspaceId={workspaceId}
          secrets={otherKeys(data.vault)}
          manager={manager}
          names={data.names}
          refresh={refresh}
        />
      )}
      {manager && added && id !== "other-keys" && id !== "apps" && (
        <Remove
          id={id}
          data={data}
          workspaceId={workspaceId}
          refresh={refresh}
        />
      )}
    </>
  );
}

interface DetailProps {
  data: Data;
  manager: boolean;
  added: boolean;
  workspaceId: string;
  refresh: () => Promise<void>;
}

type Step = { text: ReactNode; link?: [string, string] };

/** Numbered steps, each with a link to where it's done. */
function Steps({ steps }: { steps: Step[] }) {
  return (
    <ol className="mt-2 space-y-2.5 text-sm">
      {steps.map((step, n) => (
        <li key={n} className="flex gap-2.5">
          <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-blue-wash text-[12px] font-semibold text-blue-deep">
            {n + 1}
          </span>
          <span className="min-w-0">
            {step.text}
            {step.link && (
              <>
                {" "}
                <a
                  href={step.link[1]}
                  target="_blank"
                  rel="noreferrer"
                  className="font-medium text-blue whitespace-nowrap"
                >
                  {step.link[0]} ↗
                </a>
              </>
            )}
          </span>
        </li>
      ))}
    </ol>
  );
}

/** Runs a change, saying what went wrong, then shows what's true now. */
function useSave(refresh: () => Promise<void>) {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  async function save(
    change: () => Promise<{ ok: true } | { ok: false; error: string }>,
  ) {
    setBusy(true);
    setProblem("");
    try {
      const result = await change();
      if (!result.ok) {
        setProblem(result.error);
        return false;
      }
      await refresh();
      return true;
    } catch {
      setProblem(SOMETHING_WRONG);
      return false;
    } finally {
      setBusy(false);
    }
  }
  return { busy, problem, setProblem, save };
}

function KeySet({
  at,
  by,
  names,
}: {
  at?: number;
  by?: string;
  names: Record<string, string>;
}) {
  if (!at) return null;
  return (
    <p className="mt-1 text-[13px] text-ink-soft" suppressHydrationWarning>
      The key was saved {when(at)}
      {by && names[by] ? ` by ${names[by]}` : ""}. It’s never shown again.
    </p>
  );
}

function TinyFish({
  web,
  data,
  manager,
  added,
  workspaceId,
  refresh,
}: DetailProps & { web: WebTools }) {
  const { busy, problem, setProblem, save } = useSave(refresh);
  // The switches say what went wrong beside them.
  const switches = useSave(refresh);
  const [key, setKey] = useState("");
  // Before it's set up, what it will let agents do.
  const [draft, setDraft] = useState({ search: web.search, pages: web.pages });
  const chosen = added ? { search: web.search, pages: web.pages } : draft;
  const whose = data.hosted ? "yaklet’s" : "this server’s";
  const own = web.source === "own";

  async function toggle(which: "search" | "pages") {
    const next = { ...chosen, [which]: !chosen[which] };
    if (!next.search && !next.pages) {
      return switches.setProblem(
        "Agents need to be able to do one of them: remove TinyFish instead.",
      );
    }
    if (!added) {
      switches.setProblem("");
      return setDraft(next);
    }
    // Only the one changed, so another admin's change to the other stays.
    await switches.save(() =>
      setWebTools({
        data: { workspaceId, source: web.source, [which]: next[which] },
      }),
    );
  }

  async function addKey(event: FormEvent) {
    event.preventDefault();
    const trimmed = key.trim();
    if (!looksLikeKey(trimmed))
      return setProblem("Paste the TinyFish key: it has no spaces.");
    if (
      await save(() =>
        setWebTools({
          data: {
            workspaceId,
            source: "own",
            key: trimmed,
            ...(added ? {} : draft),
          },
        }),
      )
    )
      setKey("");
  }

  return (
    <>
      <Card>
        <h2 className="text-[15px] font-semibold">What agents can do</h2>
        <fieldset
          className="mt-2 space-y-1.5 text-sm"
          disabled={!manager || switches.busy}
        >
          <legend className="sr-only">What agents can do</legend>
          <Check
            checked={chosen.search}
            onChange={() => void toggle("search")}
            title="Search the web"
            text="The best results for what they ask, with a snippet of each."
          />
          <Check
            checked={chosen.pages}
            onChange={() => void toggle("pages")}
            title="Read web pages"
            text="Pages from the conversation, or that a search found, as text."
          />
        </fieldset>
        {manager && web.used_today && web.used_today.length > 0 && (
          <>
            <h3 className="mt-4 text-[13px] font-semibold text-ink-soft">
              Today, each person’s agents
            </h3>
            <ul className="mt-1 divide-y divide-line text-sm">
              {web.used_today.map((one) => (
                <li key={one.user_id} className="flex items-center gap-3 py-1">
                  <span className="min-w-0 flex-1 truncate">
                    {data.names[one.user_id] ?? "Someone who left"}
                  </span>
                  <span className="text-ink-soft">
                    {one.searches} {one.searches === 1 ? "search" : "searches"}
                  </span>
                  <span className="w-20 text-right">
                    {one.pages} {one.pages === 1 ? "page" : "pages"}
                  </span>
                </li>
              ))}
            </ul>
          </>
        )}
        <Problem>{switches.problem}</Problem>
      </Card>
      {/* Not over the workspace's own key: switching would remove it. */}
      {manager && web.provided && web.source === "off" && (
        <Card>
          <h2 className="text-[15px] font-semibold">No TinyFish account?</h2>
          <p className="mt-1 text-sm">
            Use {whose} key: this workspace may make{" "}
            {web.provided_daily_searches} searches and read{" "}
            {web.provided_daily_pages} pages a day with it.
          </p>
          <Button
            type="button"
            className="mt-3"
            busy={busy}
            onClick={() =>
              void save(() =>
                setWebTools({
                  data: {
                    workspaceId,
                    source: "provided",
                    ...(added ? {} : draft),
                  },
                }),
              )
            }
          >
            Use {whose} key
          </Button>
        </Card>
      )}
      {manager && (
        <Card>
          <h2 className="text-[15px] font-semibold">
            {own
              ? "Replace the key"
              : web.provided
                ? "Or use your own TinyFish account"
                : "Get your key"}
          </h2>
          {own && (
            <KeySet
              at={web.key_set_at_ms}
              by={web.key_set_by}
              names={data.names}
            />
          )}
          <Steps
            steps={[
              {
                text: "Sign up or sign in at TinyFish. It’s free: searches and pages cost nothing within its daily allowance, which everyone using one key shares.",
                link: ["Open TinyFish", "https://agent.tinyfish.ai"],
              },
              {
                text: "Open API Keys, and create a key.",
                link: ["Open API Keys", "https://agent.tinyfish.ai/api-keys"],
              },
              {
                text: "Paste it here. It stays on the server: agents never see it.",
              },
            ]}
          />
          <form onSubmit={addKey} className="mt-3 space-y-3 text-sm">
            <Field
              label="TinyFish API key"
              type="password"
              autoComplete="off"
              placeholder="Paste the key"
              value={key}
              onChange={(event) => setKey(event.target.value)}
            />
            <Button type="submit" busy={busy}>
              {own ? "Replace the key" : "Add TinyFish"}
            </Button>
          </form>
        </Card>
      )}
      {manager && <Problem>{problem}</Problem>}
    </>
  );
}

function Check({
  checked,
  onChange,
  title,
  text,
}: {
  checked: boolean;
  onChange: () => void;
  title: string;
  text: string;
}) {
  return (
    <label className="flex cursor-pointer items-start gap-2.5 rounded-lg px-1 py-1 hover:bg-blue-tint">
      <input
        type="checkbox"
        className="mt-1"
        checked={checked}
        onChange={onChange}
      />
      <span>
        <span className="block font-semibold">{title}</span>
        <span className="block text-ink-soft">{text}</span>
      </span>
    </label>
  );
}

const GATEWAY_STEPS: Record<ModelGateway, Step[]> = {
  open_router: [
    {
      text: "Sign in at OpenRouter, and buy credits: they pay for agents’ models.",
      link: ["Open Credits", "https://openrouter.ai/settings/credits"],
    },
    {
      text: "Open Keys, and create a key. Give it a credit limit to cap what agents here can spend.",
      link: ["Open Keys", "https://openrouter.ai/settings/keys"],
    },
    {
      text: "Paste it here. It stays on the server: agents get a token that only works for model calls.",
    },
  ],
  vercel: [
    {
      text: "In your Vercel team’s dashboard, open the AI Gateway tab, and add credits: they pay for agents’ models.",
      link: ["Open Vercel", "https://vercel.com/dashboard"],
    },
    {
      text: "In AI Gateway, open API Keys, and create a key.",
      link: [
        "Open API Keys",
        "https://vercel.com/d?to=%2F%5Bteam%5D%2F%7E%2Fai%2Fapi-keys",
      ],
    },
    {
      text: "Paste it here. It stays on the server: agents get a token that only works for model calls.",
    },
  ],
  cloudflare: [
    {
      text: "In Cloudflare’s dashboard, open AI → AI Gateway, and create a gateway. Its name is its gateway ID.",
      link: ["Open Cloudflare", "https://dash.cloudflare.com"],
    },
    {
      text: "Fill in the gateway ID below, and the account ID, from the account’s home page (⋯ → Copy account ID).",
    },
    {
      text: "Create an API token with Workers AI: Read, for that account.",
      link: [
        "Open API Tokens",
        "https://dash.cloudflare.com/profile/api-tokens",
      ],
    },
    { text: "Paste it here. It stays on the server." },
  ],
};

/** The monthly limit, as typed: a number, nothing, or what's wrong. */
function monthlyOf(limit: string): number | undefined | string {
  if (limit.trim() === "") return undefined;
  const n = Number(limit.replace(/[,_\s]/g, ""));
  return Number.isFinite(n) && n >= 0
    ? n
    : "The monthly limit is a number of tokens, or empty for none.";
}

function Gateway({
  gateway,
  models,
  data,
  manager,
  added,
  workspaceId,
  refresh,
}: DetailProps & { gateway: ModelGateway; models: Models }) {
  const { busy, problem, setProblem, save } = useSave(refresh);
  const [key, setKey] = useState("");
  const [account, setAccount] = useState(added ? (models.account ?? "") : "");
  const [gatewayIdTyped, setGatewayId] = useState(
    added ? (models.gateway_id ?? "") : "",
  );
  // The workspace's limit, whichever of these it was set with: saving
  // without it would remove it.
  const [limit, setLimit] = useState(
    models.monthly_tokens !== undefined ? String(models.monthly_tokens) : "",
  );
  if (!manager) return null;
  const name = GATEWAY_NAMES[gateway];

  async function submit(event: FormEvent) {
    event.preventDefault();
    const monthly = monthlyOf(limit);
    if (typeof monthly === "string") return setProblem(monthly);
    const trimmed = key.trim();
    if (trimmed && !looksLikeKey(trimmed))
      return setProblem(`Paste the ${name} key: it has no spaces.`);
    if (!added && !trimmed) return setProblem(`Paste the ${name} key first.`);
    if (gateway === "cloudflare" && (!account.trim() || !gatewayIdTyped.trim()))
      return setProblem("Fill in the account ID and the gateway ID.");
    if (
      await save(() =>
        setModels({
          data: {
            workspaceId,
            source: "own" as ModelSource,
            gateway,
            key: trimmed || undefined,
            account: gateway === "cloudflare" ? account.trim() : undefined,
            gatewayId:
              gateway === "cloudflare" ? gatewayIdTyped.trim() : undefined,
            monthlyTokens: monthly,
          },
        }),
      )
    )
      setKey("");
  }

  return (
    <Card>
      <h2 className="text-[15px] font-semibold">
        {added ? "Change it" : "Get your key"}
      </h2>
      {added && (
        <KeySet
          at={models.key_set_at_ms}
          by={models.key_set_by}
          names={data.names}
        />
      )}
      <Steps steps={GATEWAY_STEPS[gateway]} />
      <form onSubmit={submit} className="mt-3 space-y-3 text-sm">
        <Field
          label={gateway === "cloudflare" ? "API token" : `${name} key`}
          type="password"
          autoComplete="off"
          placeholder={
            added ? "Paste a new one to replace it" : "Paste the key"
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
                value={gatewayIdTyped}
                onChange={(event) => setGatewayId(event.target.value)}
              />
            </div>
          </div>
        )}
        <Field
          label="Most tokens a month, for the whole workspace"
          inputMode="numeric"
          placeholder="No limit"
          value={limit}
          onChange={(event) => setLimit(event.target.value)}
        />
        <Button type="submit" busy={busy}>
          {added ? "Save" : `Add ${name}`}
        </Button>
      </form>
      <Problem>{problem}</Problem>
    </Card>
  );
}

function ProvidedModels({
  models,
  data,
  manager,
  added,
  workspaceId,
  refresh,
}: DetailProps & { models: Models }) {
  const { busy, problem, setProblem, save } = useSave(refresh);
  // The workspace's limit, whichever of these it was set with: saving
  // without it would remove it.
  const [limit, setLimit] = useState(
    models.monthly_tokens !== undefined ? String(models.monthly_tokens) : "",
  );
  if (!manager) return null;
  const whose = data.hosted ? "yaklet’s" : "this server’s";
  const through = models.provided ? GATEWAY_NAMES[models.provided] : "gateway";

  async function submit(event: FormEvent) {
    event.preventDefault();
    const monthly = monthlyOf(limit);
    if (typeof monthly === "string") return setProblem(monthly);
    await save(() =>
      setModels({
        data: { workspaceId, source: "provided", monthlyTokens: monthly },
      }),
    );
  }

  return (
    <Card>
      <h2 className="text-[15px] font-semibold">
        {added ? "Limit" : "Use them"}
      </h2>
      <p className="mt-1 text-sm">
        No key needed: agents use {whose} {through}
        {models.server_monthly_tokens !== undefined
          ? `, up to ${tokens(models.server_monthly_tokens)} tokens a month for this workspace`
          : ""}
        .
      </p>
      <form onSubmit={submit} className="mt-3 space-y-3 text-sm">
        <Field
          label="Most tokens a month, for the whole workspace"
          inputMode="numeric"
          placeholder="No limit of its own"
          value={limit}
          onChange={(event) => setLimit(event.target.value)}
        />
        <Button type="submit" busy={busy}>
          {added ? "Save" : `Use ${whose} models`}
        </Button>
      </form>
      <Problem>{problem}</Problem>
    </Card>
  );
}

function Cloudflare({
  data,
  manager,
  added,
  workspaceId,
  refresh,
}: DetailProps) {
  const { busy, problem, setProblem, save } = useSave(refresh);
  const [token, setToken] = useState("");
  const [account, setAccount] = useState("");

  async function submit(event: FormEvent) {
    event.preventDefault();
    const trimmed = token.trim();
    if (!looksLikeKey(trimmed) || trimmed.length < 8)
      return setProblem("Paste the Cloudflare API token: it has no spaces.");
    if (account.trim() && !/^[0-9a-f]{32}$/i.test(account.trim()))
      return setProblem(
        "An account ID is 32 letters and digits, from the account’s home page.",
      );
    // What the steps also have you copy, in the token's box.
    if (/^[0-9a-f]{32}$/i.test(trimmed) || trimmed === account.trim())
      return setProblem(
        "That’s the account ID, not the API token: paste the token.",
      );
    let accountProblem = "";
    const done = await save(async () => {
      const result = await setCloudflare({
        data: {
          workspaceId,
          token: trimmed,
          account: account.trim() || undefined,
        },
      });
      if (result.ok && result.value.accountProblem)
        accountProblem = result.value.accountProblem;
      return result;
    });
    if (!done) return;
    setToken("");
    if (accountProblem)
      setProblem(
        `The token’s saved, but not the account ID: ${accountProblem}`,
      );
    else setAccount("");
  }

  const hasAccount = !!data.vault?.some(
    (secret) => secret.name === CLOUDFLARE_ACCOUNT,
  );

  return (
    <>
      {added && data.sites && <SitesList sites={data.sites} />}
      {manager && (
        <Card>
          <h2 className="text-[15px] font-semibold">
            {added ? "Replace the token" : "Get your token"}
          </h2>
          {hasAccount && (
            <p className="mt-1 text-sm">
              An account ID is saved, as <code>{CLOUDFLARE_ACCOUNT}</code>, for
              a token that reaches more than one account.{" "}
              <Button
                type="button"
                variant="quiet"
                disabled={busy}
                onClick={() =>
                  void save(() =>
                    removeSecret({
                      data: { workspaceId, name: CLOUDFLARE_ACCOUNT },
                    }),
                  )
                }
              >
                Remove the account ID
              </Button>
            </p>
          )}
          <Steps
            steps={[
              {
                text: "In Cloudflare’s dashboard, open API Tokens and create a token from the “Edit Cloudflare Workers” template, for your company’s account.",
                link: [
                  "Open API Tokens",
                  "https://dash.cloudflare.com/profile/api-tokens",
                ],
              },
              {
                text: "If the token can reach more than one account, fill in the account ID, from the account’s home page (⋯ → Copy account ID).",
              },
              { text: "Paste the token here." },
            ]}
          />
          <form onSubmit={submit} className="mt-3 space-y-3 text-sm">
            <Field
              label="API token"
              type="password"
              autoComplete="off"
              placeholder={
                added ? "Paste a new one to replace it" : "Paste the token"
              }
              value={token}
              onChange={(event) => setToken(event.target.value)}
            />
            <Field
              label="Account ID (if more than one)"
              placeholder="Not needed for one account"
              value={account}
              onChange={(event) => setAccount(event.target.value)}
            />
            <Button type="submit" busy={busy}>
              {added ? "Replace the token" : "Add Cloudflare"}
            </Button>
          </form>
          <p className="mt-3 text-[13px] text-ink-soft">
            It’s kept in the vault as <code>{CLOUDFLARE_TOKEN}</code>, with the
            account as <code>{CLOUDFLARE_ACCOUNT}</code>: the names wrangler
            looks for. Owners’ and admins’ agents get them; the desktop app’s
            Vault can choose others.
          </p>
          <Problem>{problem}</Problem>
        </Card>
      )}
    </>
  );
}

/** What's deployed in the company's Cloudflare account, with its addresses. */
function SitesList({ sites }: { sites: Sites }) {
  return (
    <Card>
      <h2 className="text-[15px] font-semibold">Sites</h2>
      <p className="mt-0.5 text-sm text-ink-soft">
        What’s deployed in your company’s Cloudflare account
        {sites.account ? `, ${sites.account}` : ""}, by people and agents.
      </p>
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

/** This site's address, once the page is in a browser: where apps call. */
function useOrigin() {
  const [origin, setOrigin] = useState("");
  useEffect(() => setOrigin(window.location.origin), []);
  return origin;
}

/** Something shown this once, such as a token, to copy now. */
function ShownOnce({ label, value }: { label: string; value: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="mt-2 rounded-lg bg-mint-wash p-3 text-sm" data-shown-once>
      <p className="font-semibold">
        {label}: copy it now, it won’t be shown again.
      </p>
      <div className="mt-1.5 flex flex-wrap items-center gap-2">
        <code className="min-w-0 flex-1 break-all rounded bg-paper px-2 py-1 font-mono text-[12px]">
          {value}
        </code>
        <Button
          type="button"
          variant="plain"
          onClick={() =>
            void navigator.clipboard
              .writeText(value)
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

/**
 * Apps and webhooks: each app a bot member with a token for the API, and
 * webhooks that post to a channel. Owners and admins add and change them;
 * everyone else sees what's here.
 */
function Apps({
  apps,
  data,
  manager,
  workspaceId,
  refresh,
}: DetailProps & { apps: App[] }) {
  const origin = useOrigin();
  const { busy, problem, setProblem, save } = useSave(refresh);
  const [name, setName] = useState("");
  const [about, setAbout] = useState("");
  const [scopes, setScopes] = useState<string[]>(["chat:write"]);
  // What's shown once: an app's new token, a webhook's new address.
  const [shown, setShown] = useState<{
    appId: string;
    label: string;
    value: string;
  } | null>(null);

  async function add(event: FormEvent) {
    event.preventDefault();
    if (!name.trim()) return setProblem("Give the app a name.");
    let made: { app: App; token: string } | undefined;
    const done = await save(async () => {
      const result = await createApp({
        data: { workspaceId, name: name.trim(), about, scopes },
      });
      if (result.ok) made = result.value;
      return result;
    });
    if (done && made) {
      setShown({
        appId: made.app.user_id,
        label: `${made.app.name}’s token`,
        value: made.token,
      });
      setName("");
      setAbout("");
      setScopes(["chat:write"]);
    }
  }

  const channelName = (id: string) =>
    data.channels.find((channel) => channel.id === id)?.name ?? "a channel";

  return (
    <>
      <Card>
        <h2 className="text-[15px] font-semibold">How apps post</h2>
        <ul className="mt-2 list-disc space-y-1.5 pl-5 text-sm">
          <li>
            <span className="font-semibold">Incoming webhooks:</span> paste a
            webhook’s address into any tool with a “Slack webhook URL” box, such
            as Grafana, Sentry or your CI. It posts to its channel; add{" "}
            <code>?wait=true</code> to get the message’s <code>ts</code> back.
          </li>
          <li>
            <span className="font-semibold">The API:</span> calls shaped as
            Slack’s, with the app’s token:{" "}
            <code className="break-all">
              {origin || ""}/api/chat.postMessage
            </code>
            . Slack’s libraries work with their base address set to{" "}
            <code className="break-all">{origin || ""}/api/</code>.
          </li>
          <li>
            Each app is a member with an App badge. It sees the public channels,
            and private ones it’s added to, and can never mention everyone.
          </li>
        </ul>
        {origin && (
          <pre className="mt-3 overflow-x-auto rounded-lg bg-[#f1f3f7] p-3 font-mono text-[12px]">
            {`curl ${origin}/api/chat.postMessage \\\n  -H "Authorization: Bearer $TOKEN" \\\n  -d channel=general -d text="Deployed!"`}
          </pre>
        )}
      </Card>
      {apps.map((app) => (
        <AppCard
          key={app.user_id}
          app={app}
          data={data}
          manager={manager}
          workspaceId={workspaceId}
          refresh={refresh}
          origin={origin}
          channelName={channelName}
          shown={shown?.appId === app.user_id ? shown : null}
          show={setShown}
        />
      ))}
      {manager && (
        <Card>
          <h2 className="text-[15px] font-semibold">Add an app</h2>
          <form onSubmit={add} className="mt-2 space-y-3 text-sm">
            <Field
              label="Name"
              placeholder="Deploy Bot"
              value={name}
              onChange={(event) => setName(event.target.value)}
            />
            <Field
              label="What it’s for (optional)"
              placeholder="Says when we deploy"
              value={about}
              onChange={(event) => setAbout(event.target.value)}
            />
            <fieldset className="space-y-1">
              <legend className="mb-1 text-[13px] font-semibold">
                What its token may do
              </legend>
              {APP_SCOPES.map(([scope, meaning]) => (
                <label
                  key={scope}
                  className="flex cursor-pointer items-start gap-2.5 rounded-lg px-1 py-0.5 hover:bg-blue-tint"
                >
                  <input
                    type="checkbox"
                    className="mt-1"
                    checked={scopes.includes(scope)}
                    onChange={() =>
                      setScopes(
                        scopes.includes(scope)
                          ? scopes.filter((one) => one !== scope)
                          : [...scopes, scope],
                      )
                    }
                  />
                  <span>
                    {meaning}{" "}
                    <code className="text-[12px] text-ink-soft">{scope}</code>
                  </span>
                </label>
              ))}
              <p className="text-[13px] text-ink-soft">
                A webhook needs none of these: it posts to its own channel.
              </p>
            </fieldset>
            <Button type="submit" busy={busy}>
              Add the app
            </Button>
          </form>
          <Problem>{problem}</Problem>
        </Card>
      )}
    </>
  );
}

function AppCard({
  app,
  data,
  manager,
  workspaceId,
  refresh,
  origin,
  channelName,
  shown,
  show,
}: {
  app: App;
  data: Data;
  manager: boolean;
  workspaceId: string;
  refresh: () => Promise<void>;
  origin: string;
  channelName: (id: string) => string;
  shown: { label: string; value: string } | null;
  show: (shown: { appId: string; label: string; value: string } | null) => void;
}) {
  const { busy, problem, save } = useSave(refresh);
  const [channel, setChannel] = useState("");
  const [removing, setRemoving] = useState(false);

  async function token() {
    let made = "";
    const done = await save(async () => {
      const result = await newAppToken({
        data: { workspaceId, appId: app.user_id },
      });
      if (result.ok) made = result.value.token;
      return result;
    });
    if (done)
      show({
        appId: app.user_id,
        label: `${app.name}’s new token`,
        value: made,
      });
  }

  async function hook(event: FormEvent) {
    event.preventDefault();
    if (!channel) return;
    let path = "";
    const done = await save(async () => {
      const result = await addWebhook({
        data: { workspaceId, appId: app.user_id, channelId: channel },
      });
      if (result.ok) path = result.value.path ?? "";
      return result;
    });
    if (done) {
      show({
        appId: app.user_id,
        label: `The webhook for #${channelName(channel)}`,
        value: `${origin}${path}`,
      });
      setChannel("");
    }
  }

  async function newAddress(hookId: string, channelId: string) {
    let path = "";
    const done = await save(async () => {
      const result = await newWebhookAddress({
        data: { workspaceId, appId: app.user_id, hookId },
      });
      if (result.ok) path = result.value.path ?? "";
      return result;
    });
    if (done)
      show({
        appId: app.user_id,
        label: `The webhook for #${channelName(channelId)}’s new address`,
        value: `${origin}${path}`,
      });
  }

  return (
    <Card>
      <div
        className="flex items-start justify-between gap-3"
        data-app={app.user_id}
      >
        <div className="min-w-0">
          <h2 className="text-[15px] font-semibold">
            {app.name}{" "}
            <span className="rounded bg-[#e8ecf2] px-1 text-[11px] font-semibold text-ink-soft">
              App
            </span>
          </h2>
          {app.about && <p className="text-sm">{app.about}</p>}
          <p className="text-[13px] text-ink-soft" suppressHydrationWarning>
            Added by {data.names[app.added_by] ?? "someone"},{" "}
            {when(app.added_at_ms)}
            {app.used_at_ms
              ? ` · last used ${when(app.used_at_ms)}`
              : " · not used yet"}
          </p>
        </div>
      </div>
      {shown && <ShownOnce label={shown.label} value={shown.value} />}
      <fieldset className="mt-3 space-y-1 text-sm" disabled={!manager || busy}>
        <legend className="mb-1 text-[13px] font-semibold">
          What its token may do
        </legend>
        {APP_SCOPES.map(([scope, meaning]) => (
          <label
            key={scope}
            className="flex cursor-pointer items-start gap-2.5 rounded-lg px-1 py-0.5 hover:bg-blue-tint"
          >
            <input
              type="checkbox"
              className="mt-1"
              checked={app.scopes.includes(scope)}
              onChange={() =>
                void save(() =>
                  setAppScopes({
                    data: {
                      workspaceId,
                      appId: app.user_id,
                      scopes: app.scopes.includes(scope)
                        ? app.scopes.filter((one) => one !== scope)
                        : [...app.scopes, scope],
                    },
                  }),
                )
              }
            />
            <span>{meaning}</span>
          </label>
        ))}
      </fieldset>
      {manager && (
        <>
          <h3 className="mt-4 text-[13px] font-semibold">Incoming webhooks</h3>
          {app.webhooks.length === 0 && (
            <p className="text-sm text-ink-soft">None yet.</p>
          )}
          <ul className="mt-1 divide-y divide-line text-sm">
            {app.webhooks.map((webhook) => (
              <li
                key={webhook.id}
                className="flex flex-wrap items-center gap-x-3 gap-y-1 py-1.5"
              >
                <span className="min-w-0 flex-1">
                  #{channelName(webhook.channel_id)}
                  <span
                    className="block text-[12px] text-ink-soft"
                    suppressHydrationWarning
                  >
                    {webhook.used_at_ms
                      ? `Last used ${when(webhook.used_at_ms)}`
                      : "Not used yet"}
                  </span>
                </span>
                <Button
                  type="button"
                  variant="quiet"
                  disabled={busy}
                  onClick={() =>
                    void newAddress(webhook.id, webhook.channel_id)
                  }
                >
                  New address
                </Button>
                <Button
                  type="button"
                  variant="quiet"
                  className="text-coral"
                  disabled={busy}
                  onClick={() =>
                    void save(() =>
                      removeWebhook({
                        data: {
                          workspaceId,
                          appId: app.user_id,
                          hookId: webhook.id,
                        },
                      }),
                    )
                  }
                >
                  Remove
                </Button>
              </li>
            ))}
          </ul>
          <form
            onSubmit={hook}
            className="mt-2 flex flex-wrap items-end gap-2 text-sm"
          >
            <label className="min-w-40 flex-1">
              <span className="mb-1 block text-[13px] font-semibold">
                Add a webhook for
              </span>
              <select
                className="min-h-10 w-full cursor-pointer rounded-lg border border-field bg-paper px-2"
                value={channel}
                onChange={(event) => setChannel(event.target.value)}
              >
                <option value="">A channel…</option>
                {data.channels.map((one) => (
                  <option key={one.id} value={one.id}>
                    {one.kind === "private" ? "🔒 " : "#"}
                    {one.name}
                  </option>
                ))}
              </select>
            </label>
            <Button type="submit" busy={busy} disabled={!channel}>
              Add webhook
            </Button>
          </form>
          <div className="mt-4 flex flex-wrap items-center gap-3">
            <Button
              type="button"
              variant="plain"
              busy={busy}
              onClick={() => void token()}
            >
              New token
            </Button>
            {!removing ? (
              <Button
                type="button"
                variant="quiet"
                className="text-coral"
                onClick={() => setRemoving(true)}
              >
                Remove {app.name}
              </Button>
            ) : (
              <span className="flex flex-wrap items-center gap-2 rounded-lg bg-coral-wash px-3 py-1.5 text-sm">
                Remove {app.name}? Its token and webhooks stop working.
                <Button
                  type="button"
                  autoFocus
                  busy={busy}
                  onClick={() =>
                    void save(() =>
                      removeApp({ data: { workspaceId, appId: app.user_id } }),
                    )
                  }
                >
                  Remove
                </Button>
                <Button
                  type="button"
                  variant="quiet"
                  onClick={() => setRemoving(false)}
                >
                  Cancel
                </Button>
              </span>
            )}
          </div>
        </>
      )}
      <Problem>{problem}</Problem>
    </Card>
  );
}

/** Removing a set-up integration, asked first. */
function Remove({
  id,
  data,
  workspaceId,
  refresh,
}: {
  id: IntegrationId;
  data: Data;
  workspaceId: string;
  refresh: () => Promise<void>;
}) {
  const { busy, problem, save } = useSave(refresh);
  const [asking, setAsking] = useState(false);
  const what =
    id === "tinyfish"
      ? "Agents lose web search, and the workspace’s key is removed from the server."
      : id === "cloudflare"
        ? "The token and account are removed from the vault: agents started after this can’t deploy."
        : id === "provided-models"
          ? "Agents can’t use the workspace’s models."
          : "Agents can’t use the workspace’s models, and its key is removed from the server.";
  async function remove() {
    const done = await save(() =>
      id === "tinyfish"
        ? setWebTools({ data: { workspaceId, source: "off" } })
        : id === "cloudflare"
          ? removeCloudflare({ data: { workspaceId } })
          : setModels({ data: { workspaceId, source: "off" } }),
    );
    if (done) setAsking(false);
  }
  // Asked, focus goes to the answer; cancelled, back to the question.
  const opener = useRef<HTMLButtonElement>(null);
  const wasAsking = useRef(false);
  useEffect(() => {
    if (wasAsking.current && !asking) opener.current?.focus();
    wasAsking.current = asking;
  }, [asking]);
  return (
    <div>
      {!asking ? (
        <Button
          ref={opener}
          type="button"
          variant="quiet"
          className="text-coral"
          onClick={() => setAsking(true)}
        >
          Remove {nameOf(id, data.hosted)}
        </Button>
      ) : (
        <div
          role="group"
          aria-label={`Remove ${nameOf(id, data.hosted)}`}
          className="flex flex-wrap items-center gap-3 rounded-lg bg-coral-wash px-3 py-2 text-sm"
        >
          <span className="min-w-0 flex-1">
            Remove {nameOf(id, data.hosted)}? {what}
          </span>
          <Button
            type="button"
            autoFocus
            busy={busy}
            onClick={() => void remove()}
          >
            Remove
          </Button>
          <Button
            type="button"
            variant="quiet"
            onClick={() => setAsking(false)}
          >
            Cancel
          </Button>
        </div>
      )}
      <Problem>{problem}</Problem>
    </div>
  );
}

/**
 * Other keys: secrets the workspace's agents use, by the names their tools
 * look for. Everyone sees what's here, never a value; owners and admins
 * add, replace and remove them.
 */
function Vault({
  workspaceId,
  secrets,
  manager,
  names,
  refresh,
}: {
  workspaceId: string;
  secrets: Secret[];
  manager: boolean;
  names: Record<string, string>;
  refresh: () => Promise<void>;
}) {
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
      await refresh();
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
      await refresh();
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
      await refresh();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setChanging("");
    }
  }

  return (
    <Card>
      <h2 className="text-[15px] font-semibold">The vault</h2>
      <p className="mt-0.5 text-sm text-ink-soft">
        As an agent starts, its owner’s app gets the keys it may use, as
        environment variables by these names: a tool’s docs say which name it
        looks for, such as <code>GITHUB_TOKEN</code> for GitHub’s{" "}
        <code>gh</code>. Nobody sees a value once it’s saved, and they’re hidden
        in whatever agents write. An agent that runs commands can use them as it
        likes, so give each token only what it needs.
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
                      type="button"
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
                      type="button"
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
                  <Button
                    type="button"
                    variant="quiet"
                    onClick={() => setReplacing("")}
                  >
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
                    type="button"
                    busy={changing === secret.name}
                    onClick={() => remove(secret.name)}
                  >
                    Remove {secret.name}
                  </Button>
                  <Button
                    type="button"
                    variant="quiet"
                    onClick={() => setRemoving("")}
                  >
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
            placeholder="GITHUB_TOKEN"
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
              placeholder="Opens pull requests on our GitHub"
              value={note}
              onChange={(event) => setNote(event.target.value)}
            />
          </div>
          <div className="flex flex-wrap items-center gap-3 sm:col-span-2">
            <Button type="submit" busy={busy}>
              Add the key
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
