import { COOKIE } from "./session";

// The Mac app loads this once per private WKWebView. Neither the destination
// nor the HTML/JS receives the bearer. A normal link cannot set a session.
export async function desktopEntry(
  request: Request,
  verify: (authorization: string) => Promise<boolean>,
  secure = true,
) {
  const url = new URL(request.url);
  const match = /^\/desktop(\/w\/[\w-]+(?:\/(?:support|workflows|knowledge|integrations|settings))?)$/.exec(
    url.pathname,
  );
  const auth = request.headers.get("Authorization") ?? "";
  const token = /^Bearer ([a-f0-9]{64})$/.exec(auth)?.[1];
  if (
    !match ||
    request.method !== "GET" ||
    request.headers.has("Origin") ||
    request.headers.has("Cookie") ||
    !token ||
    !(await verify(auth))
  ) {
    return new Response("Sign in again in the desktop app.", {
      status: 401,
      headers: { "Cache-Control": "no-store" },
    });
  }
  return new Response(null, {
    status: 303,
    headers: {
      Location: match[1] + url.search,
      "Cache-Control": "private, no-store",
      "Referrer-Policy": "no-referrer",
      "Set-Cookie":
        COOKIE +
        "=" +
        token +
        "; Path=/; HttpOnly; SameSite=Lax" +
        (secure ? "; Secure" : ""),
    },
  });
}
