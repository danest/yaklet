// The Cloudflare button clones only this directory, including all dependencies.
const source =
  "https://github.com/danest/yaklet/tree/main/deploy/cloudflare/installer";
export const button = `[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=${source})`;

export function publisher(env, preview) {
  if (preview) return { relay: "https://relay.fixture.test", button: null };

  // Chat, sign-in and WebSockets work independently of native notifications.
  const relay = env.YAKLET_RELAY_ORIGIN;
  if (relay === undefined) return { button, relay: null };
  if (
    !/^https:\/\/[a-z0-9.-]+\.[a-z]+$/.test(relay) ||
    !URL.canParse(relay) ||
    new URL(relay).origin !== relay ||
    /(^|\.)(test|invalid|example|localhost|local|example\.(com|org|net))$/.test(
      new URL(relay).hostname,
    )
  )
    throw Error(
      "Set YAKLET_RELAY_ORIGIN to the public HTTPS origin in the store apps or leave it unset",
    );
  return { relay, button };
}
