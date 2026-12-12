// Both the chat proxy and the server functions must see the same session.
export const COOKIE = "yaklet_session";

/** The directory issues 32 random bytes as lowercase hex. Read just that
 * format, with no URL decoding. Malformed or ambiguous cookies sign nobody in. */
export function sessionToken(header: string | null | undefined): string | undefined {
  let token: string | undefined;
  for (const part of (header ?? "").split(";")) {
    const pair = part.trim();
    if (!pair.startsWith(COOKIE + "=")) continue;
    const value = pair.slice(COOKIE.length + 1);
    if (token || !/^[a-f0-9]{64}$/.test(value)) return undefined;
    token = value;
  }
  return token;
}
