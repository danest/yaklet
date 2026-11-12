// Server functions: the only code that talks to the yaklet API.
//
// The API session token lives in an HttpOnly cookie, so it never reaches
// JavaScript in the browser. Each function reads the cookie and calls the API
// Worker over its service binding.

import { createServerFn } from "@tanstack/react-start";
import {
  deleteCookie,
  getCookie,
  setCookie,
} from "@tanstack/react-start/server";
import { env } from "cloudflare:workers";
import type {
  Invite,
  Me,
  Member,
  Result,
  ServerInfo,
  User,
  Workspace,
} from "#/lib/types";

const COOKIE = "yaklet_session";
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

async function api<T>(
  method: string,
  path: string,
  body?: unknown,
): Promise<Result<T>> {
  const headers = new Headers();
  const token = getCookie(COOKIE);
  if (token) headers.set("Authorization", `Bearer ${token}`);
  if (body !== undefined) headers.set("Content-Type", "application/json");

  let response: Response;
  try {
    response = await callApi(path, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    return {
      ok: false,
      error: "The yaklet server is not answering. Try again in a moment.",
    };
  }

  if (response.status === 204) return { ok: true, value: undefined as T };
  const data = (await response.json().catch(() => null)) as any;
  if (!response.ok) {
    return {
      ok: false,
      error: data?.error ?? "Something went wrong. Try again.",
    };
  }
  return { ok: true, value: data as T };
}

const text = (value: unknown) => (typeof value === "string" ? value : "");

export const getServerInfo = createServerFn({ method: "GET" }).handler(
  async (): Promise<ServerInfo> => {
    const info = await api<ServerInfo>("GET", "/info");
    return info.ok
      ? info.value
      : { hosted: false, sends_email: true, can_create_workspace: false };
  },
);

/** The signed-in person with their workspaces and invites, or null. */
export const getMe = createServerFn({ method: "GET" }).handler(
  async (): Promise<Me | null> => {
    if (!getCookie(COOKIE)) return null;
    const me = await api<Me>("GET", "/me");
    return me.ok ? me.value : null;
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
    setCookie(COOKIE, session.value.token, {
      httpOnly: true,
      sameSite: "lax",
      secure: !import.meta.env.DEV,
      path: "/",
      maxAge: NINETY_DAYS,
    });
    return { ok: true, value: session.value.user };
  });

export const signOut = createServerFn({ method: "POST" }).handler(async () => {
  await api<void>("POST", "/auth/logout");
  deleteCookie(COOKIE, { path: "/" });
});

export const updateName = createServerFn({ method: "POST" })
  .validator((data: { name: string }) => ({ name: text(data?.name) }))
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

/** Members of a workspace, plus its pending invites if the caller owns it. */
export const getWorkspace = createServerFn({ method: "GET" })
  .validator((data: { workspaceId: string }) => ({
    workspaceId: text(data?.workspaceId),
  }))
  .handler(
    async ({
      data,
    }): Promise<{ members: Member[]; invites: Invite[] } | null> => {
      const id = encodeURIComponent(data.workspaceId);
      const members = await api<Member[]>("GET", `/workspaces/${id}/members`);
      if (!members.ok) return null;
      // Only owners may list invites; for everyone else this simply fails.
      const invites = await api<Invite[]>("GET", `/workspaces/${id}/invites`);
      return {
        members: members.value,
        invites: invites.ok ? invites.value : [],
      };
    },
  );

export const createInvite = createServerFn({ method: "POST" })
  .validator((data: { workspaceId: string; email: string }) => ({
    workspaceId: text(data?.workspaceId),
    email: text(data?.email),
  }))
  .handler(({ data }) =>
    api<Invite>(
      "POST",
      `/workspaces/${encodeURIComponent(data.workspaceId)}/invites`,
      {
        email: data.email,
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
