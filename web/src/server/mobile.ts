// The mobile client uses the web origin for discovery, API and tools.
// A deployment never instructs the phone to send its token to another host.
export async function mobile(
  request: Request,
  send: (path: string, init: RequestInit) => Promise<Response>,
  development = false,
) {
  const url = new URL(request.url);
  const reply = (error: string, status: number) =>
    Response.json(
      { error },
      { status, headers: { "Cache-Control": "no-store" } },
    );
  if (url.pathname === "/.well-known/yaklet.json" && request.method === "GET") {
    return Response.json(
      { yaklet: 1 },
      { headers: { "Cache-Control": "no-store" } },
    );
  }
  const path = url.pathname.slice("/mobile/v1".length);
  const auth = request.headers.get("Authorization");
  const upgrade = request.headers.get("Upgrade")?.toLowerCase() === "websocket";
  const login =
    /^\/auth\/(code|link|verify)$/.test(path) ||
    (development && path === "/dev/sign-in" && url.hostname === "localhost");
  const ws = /^\/workspaces\/[\w-]+\/ws$/.test(path);
  const post =
    login ||
    path === "/auth/logout" ||
    /^\/workspaces\/[\w-]+\/(dms|push|inbox)$/.test(path);
  if (url.search || (!post && !ws && path !== "/me"))
    return reply("Unknown route", 404);
  if (request.method !== (post ? "POST" : "GET") || ws !== upgrade)
    return reply("Wrong method", 405);
  if (!login && !auth?.startsWith("Bearer "))
    return reply("Sign in first", 401);
  const headers = new Headers();
  if (!login && auth) headers.set("Authorization", auth);
  if (ws) headers.set("Upgrade", "websocket");
  const ip = request.headers.get("CF-Connecting-IP");
  if (ip) headers.set("CF-Connecting-IP", ip);
  const init: RequestInit & { duplex?: "half" } = {
    method: request.method,
    headers,
    redirect: "manual",
  };
  if (post) {
    if (Number(request.headers.get("Content-Length") ?? 0) > 65536)
      return reply("Too large", 413);
    if (
      request.headers.get("Content-Type")?.split(";")[0].trim() !==
      "application/json"
    )
      return reply("Expected JSON", 415);
    headers.set("Content-Type", "application/json");
    init.body = request.body;
    init.duplex = "half";
  }
  const response = await send(path, init);
  if (response.status >= 300 && response.status < 400)
    return reply("Unexpected redirect", 502);
  if (response.status === 101) return response;
  const result = new Response(response.body, response);
  result.headers.delete("Set-Cookie");
  result.headers.set("Cache-Control", "private, no-store");
  return result;
}
