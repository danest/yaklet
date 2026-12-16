export function publisher(env, preview) {
  // A preview must never direct users to a real repo or send device data
  // to a production relay, even on a configured release machine.
  if (preview) return { relay: "https://relay.fixture.test", button: null };

  const repo = env.YAKLET_TEMPLATE_REPO;
  const relay = env.YAKLET_RELAY_ORIGIN;
  if (
    !repo ||
    !/^https:\/\/github\.com\/[\w-]+\/[\w.-]+$/.test(repo) ||
    new URL(repo).href !== repo
  )
    throw Error("Set YAKLET_TEMPLATE_REPO to the public GitHub template URL");
  if (
    !relay ||
    !/^https:\/\/[a-z0-9.-]+\.[a-z]+$/.test(relay) ||
    !URL.canParse(relay) ||
    new URL(relay).origin !== relay ||
    /(^|\.)(test|invalid|example|localhost|local|example\.(com|org|net))$/.test(
      new URL(relay).hostname,
    )
  )
    throw Error(
      "Set YAKLET_RELAY_ORIGIN to the canonical public HTTPS origin in the store apps",
    );
  return {
    relay,
    button: `[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=${repo})`,
  };
}
