/**
 * The web app's Worker. Everything goes to TanStack Start, except `/api/…`,
 * which it passes on to the yaklet API as whoever's signed in here: the
 * chat in the browser opens its live connection there, and fetches images
 * and files. The browser can't set the API's Authorization header itself
 * (not on a WebSocket), and the session cookie is httpOnly, so it never sees
 * the token; this adds it.
 */
import {
  createServerEntry,
  createStartHandler,
  defaultStreamHandler,
} from "@tanstack/react-start/server";
import { env } from "cloudflare:workers";
import {mobile} from "./server/mobile";
import {desktopEntry} from "./server/desktop";
import { sessionToken } from "./server/session";

// As TanStack Start's own entry: errors become its error page.
const start = createServerEntry({
  fetch: createStartHandler(defaultStreamHandler),
});

/**
 * What the chat may reach through `/api`, and how: only the routes it uses,
 * each with its methods and the query it takes, so this door opens on
 * nothing else the session can do (the vault, models, sites, agents,
 * export). The settings page reaches what it manages through the web app's
 * own server functions, as it always has; those check the person's role in
 * the API as any request does. Each a workspace's route.
 */
const ALLOWED: [RegExp, string[], string[]?][] = [
  // Knowledge calls authenticate with the workspace session and recheck collection access.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/(knowledge|support|inbox|library|schedule|migration|push|calls|checklist|emoji|usage|workflows)$/, ["POST"]],
  // The live connection.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/ws$/, ["GET"]],
  // Whether you're still in it, and making a channel.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/channels$/, ["GET", "POST"]],
  // A channel's topic and name, and archiving it.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/channels\/[A-Za-z0-9_-]+$/, ["PATCH"]],
  // Joining a channel, and adding people to one.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/channels\/[A-Za-z0-9_-]+\/members$/, ["POST"]],
  // Leaving one, and taking people out.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/channels\/[A-Za-z0-9_-]+\/members\/[A-Za-z0-9_-]+$/, ["DELETE"]],
  // Starting a direct message.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/dms$/, ["POST"]],
  // Sharing a channel with another organization, joining one, and the
  // shares here (docs/connect.md).
  [/^\/workspaces\/[A-Za-z0-9_-]+\/channels\/[A-Za-z0-9_-]+\/share$/, ["POST"]],
  [/^\/workspaces\/[A-Za-z0-9_-]+\/shares$/, ["GET"]],
  [/^\/workspaces\/[A-Za-z0-9_-]+\/shares\/join$/, ["POST"]],
  [/^\/workspaces\/[A-Za-z0-9_-]+\/shares\/[A-Za-z0-9_-]+\/invites$/, ["POST"]],
  [/^\/workspaces\/[A-Za-z0-9_-]+\/shares\/[A-Za-z0-9_-]+$/, ["DELETE"]],
  // What you've written about yourself, and your status.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/(profile|status)$/, ["POST"]],
  // Your picture: choosing one, and going back to the default figure. Not
  // an agent's (?agent_id=), which the chat doesn't change.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/pictures$/, ["POST", "DELETE"], ["width", "height"]],
  // Sharing an image or a file in a message.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/(images|files)$/, ["POST"], ["channel_id", "name", "width", "height", "preview_id"]],
  // Images, files and profile pictures.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/(images|files|pictures)\/[A-Za-z0-9_-]+$/, ["GET", "HEAD"]],
  // A channel's pages (docs/pages.md): an address to see one by, its
  // versions, going back to one, renaming and removing it.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/pages\/[A-Za-z0-9_-]+\/(open|versions)$/, ["GET"]],
  [/^\/workspaces\/[A-Za-z0-9_-]+\/pages\/[A-Za-z0-9_-]+\/restore$/, ["POST"]],
  // Publishing one at a public address, and taking it away: owners and
  // admins, as the API checks.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/pages\/[A-Za-z0-9_-]+\/publish$/, ["POST", "DELETE"]],
  // A page's values, and its channel's newest messages, which the page asks
  // for through its frame, as whoever's looking.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/pages\/[A-Za-z0-9_-]+\/data$/, ["GET", "PUT"]],
  [/^\/workspaces\/[A-Za-z0-9_-]+\/pages\/[A-Za-z0-9_-]+\/channel$/, ["POST"]],
  // What a page asks of the vault, allowing it (owners and admins, as the
  // API checks), and its requests with it.
  [/^\/workspaces\/[A-Za-z0-9_-]+\/pages\/[A-Za-z0-9_-]+\/requests$/, ["GET"]],
  [/^\/workspaces\/[A-Za-z0-9_-]+\/pages\/[A-Za-z0-9_-]+\/requests\/allow$/, ["POST", "DELETE"]],
  [/^\/workspaces\/[A-Za-z0-9_-]+\/pages\/[A-Za-z0-9_-]+\/fetch$/, ["POST"]],
  [/^\/workspaces\/[A-Za-z0-9_-]+\/pages\/[A-Za-z0-9_-]+$/, ["PATCH", "DELETE"]],
];

/** The most a body passed on can be, as the largest upload. */
const MAX_BODY = 110 * 1024 * 1024;

export default {
  async fetch(request: Request, ...rest: unknown[]): Promise<Response> {
    const url = new URL(request.url);
    if (url.pathname === "/.well-known/yaklet.json" || url.pathname.startsWith("/mobile/v1/")) {
      return mobile(request, (path, init) => import.meta.env.DEV
        ? fetch((import.meta.env.VITE_YAKLET_API ?? "http://localhost:8787") + path, init)
        : env.API.fetch("https://api" + path, init), import.meta.env.DEV);
    }
    // Apps' calls and webhooks, with their own token or secret: passed on as
    // they are, never with the cookie.
    if (url.pathname.startsWith("/desktop/")) {
      return desktopEntry(request, async (authorization) => {
        const init = {headers:{authorization},redirect:"manual" as const};
        const res = import.meta.env.DEV
          ? await fetch((import.meta.env.VITE_YAKLET_API ?? "http://localhost:8787") + "/me",init)
          : await env.API.fetch("https://api/me",init);
        await res.body?.cancel();
        return res.status===200;
      },!import.meta.env.DEV);
    }
    if (APP_CALL.test(url.pathname) || HOOK.test(url.pathname)) return passApp(request, url);
    if (PAGE.test(url.pathname)) return passPage(request, url);
    if (url.pathname.startsWith("/api/")) return pass(request, url);
    const result = await (start.fetch as (request: Request, ...rest: unknown[]) => Promise<Response>)(
      request,
      ...rest,
    );
    // Documents and server functions can carry account details, invitations
    // and one-time links. Static assets and sandboxed pages have separate rules.
    const response = new Response(result.body, result);
    response.headers.set("Cache-Control", "private, no-store");
    response.headers.set("Referrer-Policy", "strict-origin");
    response.headers.set("X-Content-Type-Options", "nosniff");
    response.headers.append("Content-Security-Policy", "frame-ancestors 'none'; base-uri 'self'; object-src 'none'");
    return response;
  },
};

/** Passes `/api/{path}` on to the API, signed in as the cookie says. */
async function pass(request: Request, url: URL): Promise<Response> {
  const path = url.pathname.slice("/api".length);
  const route = ALLOWED.find(([pattern]) => pattern.test(path));
  if (!route) return problem(404, "Not here.");
  if (!route[1].includes(request.method)) return problem(405, "Not that way.");
  const token = sessionToken(request.headers.get("Cookie"));
  if (!token) return problem(401, "Sign in first.");
  // Only this site's pages, not another's: the cookie is sent with any
  // request a browser makes here, so anything that changes something, or
  // opens a live connection, must come from a page of ours.
  const upgrade = request.headers.get("Upgrade")?.toLowerCase() === "websocket";
  const changes = !["GET", "HEAD"].includes(request.method);
  if ((upgrade || changes) && request.headers.get("Origin") !== url.origin) {
    return problem(403, "Not from this site.");
  }
  const length = Number(request.headers.get("Content-Length") ?? 0);
  if (length > MAX_BODY) return problem(413, "That's too big.");

  const headers = new Headers();
  headers.set("Authorization", `Bearer ${token}`);
  for (const name of ["Content-Type", "Content-Length", "Upgrade", "Range", "If-None-Match"]) {
    const value = request.headers.get(name);
    if (value) headers.set(name, value);
  }
  // The API limits some things per visitor address, so pass it on.
  const ip = request.headers.get("CF-Connecting-IP");
  if (ip) headers.set("CF-Connecting-IP", ip);
  const init: RequestInit = { method: request.method, headers, redirect: "manual" };
  if (changes && !upgrade) {
    init.body = request.body;
    // A streamed body needs this to be sent on as it comes.
    (init as RequestInit & { duplex?: string }).duplex = "half";
  }
  // Only the query the route takes: anything else could ask the API for
  // more than the chat does.
  const query = new URLSearchParams();
  for (const name of route[2] ?? []) {
    const value = url.searchParams.get(name);
    if (value !== null) query.set(name, value);
  }
  const target = `${path}${query.size ? `?${query}` : ""}`;
  // Deployed, over the service binding, which never leaves Cloudflare; in
  // development, the API's own address.
  if (import.meta.env.DEV) {
    const base = import.meta.env.VITE_YAKLET_API ?? "http://localhost:8787";
    return fetch(`${base}${target}`, init);
  }
  return env.API.fetch(`https://api${target}`, init);
}

/** An app's call to yaklet's API, shaped as Slack's: `/api/chat.postMessage`. */
const APP_CALL = /^\/api\/[A-Za-z]+\.[A-Za-z.]+$/;
/** An incoming webhook's address. */
const HOOK = /^\/hooks\/[A-Za-z0-9_-]+\/[A-Za-z0-9_-]+\/[A-Za-z0-9_]+$/;
/** The most an app's call or a webhook's message can be, as the API takes. */
const MAX_APP_BODY = 1024 * 1024;

/**
 * Passes an app's call or a webhook's message on to the API, as it came:
 * its own Authorization, body and query, and no cookie, so the address an
 * app is given can be this site's as well as the API's.
 */
async function passApp(request: Request, url: URL): Promise<Response> {
  if (!["GET", "POST"].includes(request.method)) return problem(405, "Not that way.");
  const length = Number(request.headers.get("Content-Length") ?? 0);
  if (length > MAX_APP_BODY) return problem(413, "That's too big.");
  const headers = new Headers();
  for (const name of ["Authorization", "Content-Type"]) {
    const value = request.headers.get(name);
    if (value) headers.set(name, value);
  }
  const ip = request.headers.get("CF-Connecting-IP");
  if (ip) headers.set("CF-Connecting-IP", ip);
  const init: RequestInit = { method: request.method, headers, redirect: "manual" };
  // Streamed on as it comes: the API reads at most 1 MB of it, whatever
  // it says its length is.
  if (request.method === "POST") {
    init.body = request.body;
    (init as RequestInit & { duplex?: string }).duplex = "half";
  }
  const target = `${url.pathname}${url.search}`;
  if (import.meta.env.DEV) {
    const base = import.meta.env.VITE_YAKLET_API ?? "http://localhost:8787";
    return fetch(`${base}${target}`, init);
  }
  return env.API.fetch(`https://api${target}`, init);
}

/** A page's file, by the address the API signed (docs/pages.md). Not a
 * published page's: those are only on pages' own site, never this one. */
const PAGE = /^\/p\/[A-Za-z0-9._-]+(\/[A-Za-z0-9._\/-]*)?$/;

/**
 * How every page's file goes out from here, whatever the API said: sandboxed,
 * so its code runs on no site's origin and can't reach this one's session,
 * even should the API's own headers be lost on the way (docs/pages.md).
 */
const PAGE_HEADERS: Record<string, string> = {
  "Content-Security-Policy":
    "sandbox allow-scripts allow-forms allow-popups allow-popups-to-escape-sandbox allow-modals allow-downloads; frame-ancestors 'self'",
  "X-Content-Type-Options": "nosniff",
  "Referrer-Policy": "no-referrer",
  "Permissions-Policy":
    "camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), hid=(), fullscreen=(), display-capture=(), picture-in-picture=()",
};

/**
 * Passes a page's file on from the API, by its signed address: never with
 * the cookie, reading only, and sandboxed here whatever comes back.
 */
async function passPage(request: Request, url: URL): Promise<Response> {
  const answer = await fetchPage(request, url).catch(() => problem(502, "The page couldn't be reached."));
  const sandboxed = new Response(answer.body, answer);
  for (const [name, value] of Object.entries(PAGE_HEADERS)) sandboxed.headers.set(name, value);
  sandboxed.headers.delete("Set-Cookie");
  return sandboxed;
}

async function fetchPage(request: Request, url: URL): Promise<Response> {
  if (!["GET", "HEAD"].includes(request.method)) return problem(405, "Not that way.");
  const headers = new Headers();
  // A video's player asks for parts, and a browser asks whether it has
  // the file already.
  for (const name of ["Range", "If-None-Match"]) {
    const value = request.headers.get(name);
    if (value) headers.set(name, value);
  }
  // A page's root without its slash is sent to it: the browser follows.
  const init: RequestInit = { method: request.method, headers, redirect: "manual" };
  const target = url.pathname;
  if (import.meta.env.DEV) {
    const base = import.meta.env.VITE_YAKLET_API ?? "http://localhost:8787";
    return fetch(`${base}${target}`, init);
  }
  return env.API.fetch(`https://api${target}`, init);
}

function problem(status: number, error: string): Response {
  return Response.json({ error }, { status, headers: { "Cache-Control": "private, no-store" } });
}
