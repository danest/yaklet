// Server functions: the only code that talks to the yaklet API.
//
// The API session token lives in an HttpOnly cookie, so it never reaches
// JavaScript in the browser. Each function reads the cookie and calls the API
// Worker over its service binding.

import { createServerFn } from "@tanstack/react-start";
import {
  deleteCookie,
  getRequestHeader,
  setCookie,
} from "@tanstack/react-start/server";
import { env } from "cloudflare:workers";
import { COOKIE, sessionToken } from "./session";
import { SOMETHING_WRONG, UNREACHABLE } from "#/lib/messages";
import type {
  AiSettings,
  App,
  Balance,
  Channel,
  GuestInvite,
  Invite,
  Me,
  ModelGateway,
  ModelSource,
  Models,
  Member,
  Result,
  Role,
  Secret,
  Sites,
  ServerInfo,
  SignInLink,
  User,
  WebSource,
  WebTools,
  Webhook,
  Workspace,
} from "#/lib/types";

const NINETY_DAYS = 60 * 60 * 24 * 90;

/**
 * Deployed, the web app reaches the API Worker over its service binding,
 * which never leaves Cloudflare. In local development the two dev servers
 * are separate processes, so it calls the API's local address instead.
 */
function callApi(path: string, init: RequestInit): Promise<Response> {
  if (import.meta.env.DEV) {
    const base = import.meta.env.VITE_YAKLET_API ?? "http://localhost:8787";
    return fetch(`${base}${path}`, init);
  }
  // The host is ignored: a service binding always reaches the API Worker.
  return env.API.fetch(`https://api${path}`, init);
}

/** Sends one request to the API on behalf of the visitor. */
async function send(
  method: string,
  path: string,
  body?: unknown,
): Promise<Response> {
  const headers = new Headers();
  const token = sessionToken(getRequestHeader("Cookie"));
  if (token) headers.set("Authorization", `Bearer ${token}`);
  if (body !== undefined) headers.set("Content-Type", "application/json");
  // The API limits sign-in attempts per visitor address. A request over the
  // service binding doesn't carry that address, so pass it on. Local
  // development has no such header, so it is left out there.
  const ip = getRequestHeader("CF-Connecting-IP");
  if (ip) headers.set("CF-Connecting-IP", ip);

  return callApi(path, {
    method,
    redirect: "manual",
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
}

/** Runs an action and turns any failure into a message to show. */
async function api<T>(
  method: string,
  path: string,
  body?: unknown,
): Promise<Result<T>> {
  let response: Response;
  try {
    response = await send(method, path, body);
  } catch {
    return {
      ok: false,
      error: "The yaklet server is not answering. Try again in a moment.",
    };
  }

  if (response.status === 204) return { ok: true, value: undefined as T };
  const data = (await response.json().catch(() => null)) as any;
  if (!response.ok) {
    return { ok: false, error: data?.error ?? SOMETHING_WRONG };
  }
  return { ok: true, value: data as T };
}

/**
 * Reads something a page needs before it can show anything. A success or a
 * refusal (4xx) comes back. Anything else, such as no answer at all or a 5xx
 * during a deploy, is thrown, and the page says the server can't be reached.
 */
async function read<T>(
  path: string,
): Promise<{ ok: true; value: T } | { ok: false; status: number }> {
  const response = await send("GET", path).catch(() => null);
  if (!response || response.status >= 500) throw new Error(UNREACHABLE);
  if (!response.ok) return { ok: false, status: response.status };
  const value = await response.json().catch(() => undefined);
  if (value === undefined) throw new Error(UNREACHABLE);
  return { ok: true, value: value as T };
}

const text = (value: unknown) => (typeof value === "string" ? value : "");

export const getServerInfo = createServerFn({ method: "GET" }).handler(
  async (): Promise<ServerInfo> => {
    const info = await read<ServerInfo>("/info");
    // The API never refuses this, so a refusal means something is wrong.
    if (!info.ok) throw new Error(UNREACHABLE);
    return info.value;
  },
);

/**
 * The signed-in person with their workspaces and invites, or null when
 * nobody is signed in. Throws when the API can't tell, so an outage or a
 * deploy never looks like being signed out.
 */
export const getMe = createServerFn({ method: "GET" }).handler(
  async (): Promise<Me | null> => {
    if (!sessionToken(getRequestHeader("Cookie"))) return null;
    const me = await read<Me>("/me");
    if (me.ok) return me.value;
    // Only a 401 means the session is over.
    if (me.status === 401) return null;
    throw new Error(UNREACHABLE);
  },
);

export const requestCode = createServerFn({ method: "POST" })
  .validator((data: { email: string }) => ({ email: text(data?.email) }))
  .handler(({ data }) => api<void>("POST", "/auth/code", data));

export const verifyCode = createServerFn({ method: "POST" })
  .validator((data: { email: string; code: string }) => ({
    email: text(data?.email),
    code: text(data?.code),
  }))
  .handler(async ({ data }): Promise<Result<User>> => {
    const session = await api<{ token: string; user: User }>(
      "POST",
      "/auth/verify",
      data,
    );
    if (!session.ok) return session;
    return { ok: true, value: keepSession(session.value) };
  });

/** Signs in with a session the API gave, keeping it in the cookie. */
function keepSession(session: { token: string; user: User }): User {
  setCookie(COOKIE, session.token, {
    httpOnly: true,
    sameSite: "lax",
    secure: !import.meta.env.DEV,
    path: "/",
    maxAge: NINETY_DAYS,
  });
  return session.user;
}

/** Signs in with a sign-in link someone made, or the token in one. */
export const signInWithLink = createServerFn({ method: "POST" })
  .validator((data: { link: string }) => ({ link: text(data?.link) }))
  .handler(async ({ data }): Promise<Result<User>> => {
    const session = await api<{ token: string; user: User }>(
      "POST",
      "/auth/link",
      data,
    );
    if (!session.ok) return session;
    return { ok: true, value: keepSession(session.value) };
  });

/** Whose account a sign-in link is for, without using it. */
export const peekSignInLink = createServerFn({ method: "POST" })
  .validator((data: { link: string }) => ({ link: text(data?.link) }))
  .handler(({ data }) => api<{ email: string }>("POST", "/auth/link/peek", data));

/** Signs in with the server's setup link, as `email`. */
export const setUpServer = createServerFn({ method: "POST" })
  .validator((data: { token: string; email: string }) => ({
    token: text(data?.token),
    email: text(data?.email),
  }))
  .handler(async ({ data }): Promise<Result<User>> => {
    const session = await api<{ token: string; user: User }>(
      "POST",
      "/auth/setup",
      data,
    );
    if (!session.ok) return session;
    return { ok: true, value: keepSession(session.value) };
  });

/** A sign-in link for yourself, to sign in on another device. */
export const makeOwnLink = createServerFn({ method: "POST" }).handler(() =>
  api<SignInLink>("POST", "/me/sign-in-link"),
);

/** A sign-in link for someone in the workspace, by an owner or admin. */
export const makeMemberLink = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string; userId: string }) => ({
    workspaceId: text(data?.workspaceId),
    userId: text(data?.userId),
  }))
  .handler(({ data }) =>
    api<SignInLink>(
      "POST",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/members/${encodeURIComponent(data.userId)}/sign-in-link`,
    ),
  );

export const signOut = createServerFn({ method: "POST" }).handler(async () => {
  await api<void>("POST", "/auth/logout");
  deleteCookie(COOKIE, { path: "/" });
});

export const updateName = createServerFn({ method: "POST" })
  .validator((data: { name: string }) => ({ name: text(data?.name) }))
  .handler(({ data }) => api<User>("PATCH", "/me", data));

/** Whether you're emailed about direct messages and mentions you miss. */
export const setEmailMissed = createServerFn({ method: "POST" })
  .validator((data: { on: boolean }) => ({ email_missed: data?.on === true }))
  .handler(({ data }) => api<User>("PATCH", "/me", data));

export const createWorkspace = createServerFn({ method: "POST" })
  .validator((data: { name: string }) => ({ name: text(data?.name) }))
  .handler(({ data }) => api<Workspace>("POST", "/workspaces", data));

export const acceptInvite = createServerFn({ method: "POST" })
  .validator((data: { inviteId: string }) => ({
    inviteId: text(data?.inviteId),
  }))
  .handler(({ data }) =>
    api<Workspace>(
      "POST",
      `/invites/${encodeURIComponent(data.inviteId)}/accept`,
    ),
  );

/** Members of a workspace, plus its pending invites for owners and admins. */
export const getWorkspace = createServerFn({ method: "GET" })
  .validator((data: { workspaceId: string }) => ({
    workspaceId: text(data?.workspaceId),
  }))
  .handler(
    async ({
      data,
    }): Promise<{
      members: Member[];
      invites: Invite[];
      channels: Channel[];
      ai: AiSettings | null;
    } | null> => {
      const id = encodeURIComponent(data.workspaceId);
      const [members, invites, channels, ai] = await Promise.all([
        read<Member[]>(`/workspaces/${id}/members`),
        // Only owners and admins may list invites; everyone else is refused.
        read<Invite[]>(`/workspaces/${id}/invites`),
        // Where a guest can be invited to.
        read<Channel[]>(`/workspaces/${id}/channels`).catch(() => null),
        read<AiSettings>(`/workspaces/${id}/ai`).catch(() => null),
      ]);
      if (!members.ok) return null;
      return {
        members: members.value,
        invites: invites.ok ? invites.value : [],
        ai: ai?.ok ? ai.value : null,
        // Only what a guest can be invited into, and only what the form shows.
        channels: channels?.ok
          ? channels.value
              .filter(
                (channel) => channel.kind !== "direct" && !channel.archived,
              )
              .map(({ id, kind, name }) => ({ id, kind, name }))
          : [],
      };
    },
  );

/** What the Integrations page shows: web search, models, the vault and
 * what's deployed, with people's names for who set what. */
export const getIntegrations = createServerFn({ method: "GET" })
  .validator((data: { workspaceId: string }) => ({
    workspaceId: text(data?.workspaceId),
  }))
  .handler(
    async ({
      data,
    }): Promise<{
      names: Record<string, string>;
      vault: Secret[] | null;
      sites: Sites | null;
      models: Models | null;
      web: WebTools | null;
      hosted: boolean;
      ai: AiSettings | null;
      apps: App[] | null;
      channels: { id: string; name: string; kind: string }[];
    } | null> => {
      const id = encodeURIComponent(data.workspaceId);
      // All at once: the sites can take a few seconds when Cloudflare's
      // asked afresh.
      const [members, vault, sites, models, web, info, ai, apps, channels] =
        await Promise.all([
          read<Member[]>(`/workspaces/${id}/members`),
          // A server without a vault key has none.
          read<Secret[]>(`/workspaces/${id}/vault`).catch(() => null),
          // Read with the vault's token: none without a vault.
          read<Sites>(`/workspaces/${id}/sites`).catch(() => null),
          read<Models>(`/workspaces/${id}/models`).catch(() => null),
          read<WebTools>(`/workspaces/${id}/web`).catch(() => null),
          read<ServerInfo>("/info").catch(() => null),
          read<AiSettings>(`/workspaces/${id}/ai`).catch(() => null),
          read<App[]>(`/workspaces/${id}/apps`).catch(() => null),
          read<Channel[]>(`/workspaces/${id}/channels`).catch(() => null),
        ]);
      if (!members.ok) return null;
      return {
        ai: ai?.ok ? ai.value : null,
        apps: apps?.ok ? apps.value : null,
        // Where a webhook can post: channels, not direct messages.
        channels: channels?.ok
          ? channels.value
              .filter(
                (channel) => channel.kind !== "direct" && !channel.archived,
              )
              .map(({ id, name, kind }) => ({ id, name, kind }))
          : [],
        names: Object.fromEntries(
          members.value.map((member) => [member.user_id, member.name]),
        ),
        vault: vault?.ok ? vault.value : null,
        sites: vault?.ok && sites?.ok ? sites.value : null,
        models: models?.ok ? models.value : null,
        web: web?.ok ? web.value : null,
        hosted: info?.ok ? info.value.hosted : false,
      };
    },
  );

const appPath = (workspaceId: string, rest = "") =>
  `/workspaces/${encodeURIComponent(workspaceId)}/apps${rest}`;
const plainId = (value: unknown) =>
  typeof value === "string" && /^[A-Za-z0-9_-]+$/.test(value) ? value : "";

/** Adds an app; its token comes back this once. Owners and admins only. */
export const createApp = createServerFn({ method: "POST" })
  .validator(
    (data: {
      workspaceId: string;
      name: string;
      about: string;
      scopes: string[];
    }) => ({
      workspaceId: text(data?.workspaceId),
      name: text(data?.name),
      about: text(data?.about),
      scopes: Array.isArray(data?.scopes) ? data.scopes.map(text) : [],
    }),
  )
  .handler(({ data }) =>
    api<{ app: App; token: string }>("POST", appPath(data.workspaceId), {
      name: data.name,
      about: data.about,
      scopes: data.scopes,
    }),
  );

/** Changes what an app's token may do. Owners and admins only. */
export const setAppScopes = createServerFn({ method: "POST" })
  .validator(
    (data: { workspaceId: string; appId: string; scopes: string[] }) => ({
      workspaceId: text(data?.workspaceId),
      appId: plainId(data?.appId),
      scopes: Array.isArray(data?.scopes) ? data.scopes.map(text) : [],
    }),
  )
  .handler(({ data }) =>
    api<App>("PATCH", appPath(data.workspaceId, `/${data.appId}`), {
      scopes: data.scopes,
    }),
  );

/** Removes an app: its token and webhooks stop working. */
export const removeApp = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string; appId: string }) => ({
    workspaceId: text(data?.workspaceId),
    appId: plainId(data?.appId),
  }))
  .handler(({ data }) =>
    api<void>("DELETE", appPath(data.workspaceId, `/${data.appId}`)),
  );

/** A new token for an app, this once; the old one stops working. */
export const newAppToken = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string; appId: string }) => ({
    workspaceId: text(data?.workspaceId),
    appId: plainId(data?.appId),
  }))
  .handler(({ data }) =>
    api<{ token: string }>(
      "POST",
      appPath(data.workspaceId, `/${data.appId}/token`),
    ),
  );

/** Adds an incoming webhook for a channel; its address comes back once. */
export const addWebhook = createServerFn({ method: "POST" })
  .validator(
    (data: { workspaceId: string; appId: string; channelId: string }) => ({
      workspaceId: text(data?.workspaceId),
      appId: plainId(data?.appId),
      channelId: text(data?.channelId),
    }),
  )
  .handler(({ data }) =>
    api<Webhook>("POST", appPath(data.workspaceId, `/${data.appId}/webhooks`), {
      channel_id: data.channelId,
    }),
  );

/** A new address for a webhook, this once; the old one stops working. */
export const newWebhookAddress = createServerFn({ method: "POST" })
  .validator(
    (data: { workspaceId: string; appId: string; hookId: string }) => ({
      workspaceId: text(data?.workspaceId),
      appId: plainId(data?.appId),
      hookId: plainId(data?.hookId),
    }),
  )
  .handler(({ data }) =>
    api<Webhook>(
      "POST",
      appPath(
        data.workspaceId,
        `/${data.appId}/webhooks/${data.hookId}/secret`,
      ),
    ),
  );

export const removeWebhook = createServerFn({ method: "POST" })
  .validator(
    (data: { workspaceId: string; appId: string; hookId: string }) => ({
      workspaceId: text(data?.workspaceId),
      appId: plainId(data?.appId),
      hookId: plainId(data?.hookId),
    }),
  )
  .handler(({ data }) =>
    api<void>(
      "DELETE",
      appPath(data.workspaceId, `/${data.appId}/webhooks/${data.hookId}`),
    ),
  );

/** Turns the workspace's AI features on or off: what's left out stays as
 * it is. Owners and admins only. */
export const setAi = createServerFn({ method: "POST" })
  .validator(
    (data: { workspaceId: string; agents?: boolean; voice?: boolean }) => ({
      workspaceId: text(data?.workspaceId),
      agents: typeof data?.agents === "boolean" ? data.agents : undefined,
      voice: typeof data?.voice === "boolean" ? data.voice : undefined,
    }),
  )
  .handler(({ data }) =>
    api<AiSettings>(
      "PUT",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/ai`,
      { agents: data.agents, voice: data.voice },
    ),
  );

/** What's left to spend at each service the workspace uses with its own
 * key, as each says: owners and admins. Asked after the page shows, as
 * the services can take a few seconds. */
export const getBalances = createServerFn({ method: "GET" })
  .validator((data: { workspaceId: string }) => ({
    workspaceId: text(data?.workspaceId),
  }))
  .handler(({ data }) =>
    api<Balance[]>(
      "GET",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/balances`,
    ),
  );

/** Changes where the workspace's agents get models. Owners and admins only. */
export const setModels = createServerFn({ method: "POST" })
  .validator(
    (data: {
      workspaceId: string;
      source: ModelSource;
      gateway?: ModelGateway;
      key?: string;
      account?: string;
      gatewayId?: string;
      monthlyTokens?: number;
    }) => ({
      workspaceId: text(data?.workspaceId),
      source: (["off", "provided", "own"] as const).includes(data?.source)
        ? data.source
        : "off",
      gateway: (["open_router", "vercel", "cloudflare"] as const).includes(
        data?.gateway as ModelGateway,
      )
        ? data.gateway
        : undefined,
      key: data?.key ? text(data.key) : undefined,
      account: data?.account ? text(data.account) : undefined,
      gatewayId: data?.gatewayId ? text(data.gatewayId) : undefined,
      monthlyTokens:
        typeof data?.monthlyTokens === "number" &&
        Number.isFinite(data.monthlyTokens) &&
        data.monthlyTokens >= 0
          ? Math.floor(data.monthlyTokens)
          : undefined,
    }),
  )
  .handler(({ data }) =>
    api<Models>(
      "PUT",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/models`,
      {
        source: data.source,
        gateway: data.gateway,
        key: data.key,
        account: data.account,
        gateway_id: data.gatewayId,
        monthly_tokens: data.monthlyTokens,
      },
    ),
  );

/** Turns web search on or off for the workspace's agents, changes whose
 * TinyFish key it uses, or what agents may do with it. Owners and admins
 * only. */
export const setWebTools = createServerFn({ method: "POST" })
  .validator(
    (data: {
      workspaceId: string;
      source: WebSource;
      key?: string;
      search?: boolean;
      pages?: boolean;
    }) => ({
      workspaceId: text(data?.workspaceId),
      source: (["off", "provided", "own"] as const).includes(data?.source)
        ? data.source
        : "off",
      key: data?.key ? text(data.key) : undefined,
      search: typeof data?.search === "boolean" ? data.search : undefined,
      pages: typeof data?.pages === "boolean" ? data.pages : undefined,
    }),
  )
  .handler(({ data }) =>
    api<WebTools>(
      "PUT",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/web`,
      {
        source: data.source,
        key: data.key,
        search: data.search,
        pages: data.pages,
      },
    ),
  );

/** The vault's names for the Cloudflare integration's token and account,
 * as wrangler and Sites look for them. */
const CLOUDFLARE_TOKEN = "CLOUDFLARE_API_TOKEN";
const CLOUDFLARE_ACCOUNT = "CLOUDFLARE_ACCOUNT_ID";
const CLOUDFLARE_NOTE =
  "From the Cloudflare integration: deploys to the company’s account.";

/** Sets up Cloudflare: its token, and the account if the token reaches
 * more than one, kept in the vault by the names its tools look for. A new
 * one is for owners' and admins' agents; one there keeps who may use it.
 * The token is saved first: if the account then isn't, it says why.
 * Owners and admins only. */
export const setCloudflare = createServerFn({ method: "POST" })
  .validator(
    (data: { workspaceId: string; token: string; account?: string }) => ({
      workspaceId: text(data?.workspaceId),
      token: text(data?.token).trim(),
      account: data?.account ? text(data.account).trim() : undefined,
    }),
  )
  .handler(async ({ data }): Promise<Result<{ accountProblem?: string }>> => {
    const id = encodeURIComponent(data.workspaceId);
    const vault = await api<Secret[]>("GET", `/workspaces/${id}/vault`);
    if (!vault.ok) return vault;
    const there = new Set(vault.value.map((secret) => secret.name));
    const put = (name: string, value: string) =>
      api<Secret>(
        "PUT",
        `/workspaces/${id}/vault/${name}`,
        there.has(name)
          ? { value }
          : { value, note: CLOUDFLARE_NOTE, agents: "admins" },
      );
    const token = await put(CLOUDFLARE_TOKEN, data.token);
    if (!token.ok) return token;
    if (data.account) {
      const account = await put(CLOUDFLARE_ACCOUNT, data.account);
      if (!account.ok)
        return { ok: true, value: { accountProblem: account.error } };
    }
    return { ok: true, value: {} };
  });

/** Takes the Cloudflare integration's token and account out of the vault.
 * Owners and admins only. */
export const removeCloudflare = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string }) => ({
    workspaceId: text(data?.workspaceId),
  }))
  .handler(async ({ data }): Promise<Result<void>> => {
    const id = encodeURIComponent(data.workspaceId);
    const vault = await api<Secret[]>("GET", `/workspaces/${id}/vault`);
    if (!vault.ok) return vault;
    for (const name of [CLOUDFLARE_TOKEN, CLOUDFLARE_ACCOUNT]) {
      if (!vault.value.some((secret) => secret.name === name)) continue;
      const removed = await api<void>(
        "DELETE",
        `/workspaces/${id}/vault/${name}`,
      );
      if (!removed.ok) return removed;
    }
    return { ok: true, value: undefined };
  });

/** Adds a secret to the vault or changes one. Owners and admins only. */
export const setSecret = createServerFn({ method: "POST" })
  .validator(
    (data: {
      workspaceId: string;
      name: string;
      value: string;
      /** Adding it: its note, and never over one that's there. */
      add?: { note: string };
    }) => ({
      workspaceId: text(data?.workspaceId),
      name: text(data?.name),
      value: text(data?.value),
      add: data?.add ? { note: text(data.add.note) } : undefined,
    }),
  )
  // Replacing it changes only its value. Added here, it's for the agents of
  // owners and admins; the desktop app can choose others.
  .handler(({ data }) =>
    api<Secret>(
      "PUT",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/vault/${encodeURIComponent(data.name)}`,
      data.add
        ? {
            value: data.value,
            note: data.add.note,
            agents: "admins",
            only_new: true,
          }
        : { value: data.value },
    ),
  );

/** Takes a secret out of the vault. Owners and admins only. */
export const removeSecret = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string; name: string }) => ({
    workspaceId: text(data?.workspaceId),
    name: text(data?.name),
  }))
  .handler(({ data }) =>
    api<void>(
      "DELETE",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/vault/${encodeURIComponent(data.name)}`,
    ),
  );

export const createInvite = createServerFn({ method: "POST" })
  .validator(
    (data: { workspaceId: string; email: string; guest?: GuestInvite }) => ({
      workspaceId: text(data?.workspaceId),
      email: text(data?.email),
      guest: data?.guest
        ? {
            channel_ids: Array.isArray(data.guest.channel_ids)
              ? data.guest.channel_ids.map(text)
              : [],
            single_channel: data.guest.single_channel === true,
            until_ms:
              typeof data.guest.until_ms === "number"
                ? data.guest.until_ms
                : undefined,
          }
        : undefined,
    }),
  )
  .handler(({ data }) =>
    api<Invite>(
      "POST",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/invites`,
      {
        email: data.email,
        guest: data.guest,
      },
    ),
  );

export const revokeInvite = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string; inviteId: string }) => ({
    workspaceId: text(data?.workspaceId),
    inviteId: text(data?.inviteId),
  }))
  .handler(({ data }) =>
    api<void>(
      "DELETE",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/invites/${encodeURIComponent(data.inviteId)}`,
    ),
  );

/** Gives someone another role. Owners only. */
export const updateMember = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string; userId: string; role: Role }) => ({
    workspaceId: text(data?.workspaceId),
    userId: text(data?.userId),
    role: text(data?.role),
  }))
  .handler(({ data }) =>
    api<Member>(
      "PATCH",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/members/${encodeURIComponent(data.userId)}`,
      { role: data.role },
    ),
  );

/** Hands a workspace's primary ownership to someone in it. Its primary owner only. */
export const transferOwnership = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string; userId: string }) => ({
    workspaceId: text(data?.workspaceId),
    userId: text(data?.userId),
  }))
  .handler(({ data }) =>
    api<Workspace>(
      "POST",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/primary-owner`,
      { user_id: data.userId },
    ),
  );

/** Removes someone from a workspace. Owners anyone else, admins members. */
export const removeMember = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string; userId: string }) => ({
    workspaceId: text(data?.workspaceId),
    userId: text(data?.userId),
  }))
  .handler(({ data }) =>
    api<void>(
      "DELETE",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/members/${encodeURIComponent(data.userId)}`,
    ),
  );

/** Changes who can invite people. Owners and admins only. */
export const updateWorkspace = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string; membersCanInvite: boolean }) => ({
    workspaceId: text(data?.workspaceId),
    membersCanInvite: data?.membersCanInvite === true,
  }))
  .handler(({ data }) =>
    api<Workspace>(
      "PATCH",
      `/workspaces/${encodeURIComponent(data.workspaceId)}`,
      { members_can_invite: data.membersCanInvite },
    ),
  );
