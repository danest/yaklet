# Cloudflare install template

The publisher builds one standalone repository for new installations. A company
can launch [Deploy to Cloudflare](https://developers.cloudflare.com/workers/platform/deploy-buttons/)
from its README, authorize Cloudflare and GitHub, name its resources and supply
two private values. See the [company instructions](install.md). The generated
template has no Rust compilation or second Worker to configure. Existing
two-Worker installations keep their original resources and migration history.

## Publisher settings

Leave [publisher.env.example](publisher.env.example) unchanged for local testing.
Run `node deploy/cloudflare/package.mjs --preview` with no accounts or domains.
Preview builds ignore any publisher settings in your shell.

For a release, copy the example to `deploy/cloudflare/publisher.env` and
replace both URLs. These are public settings shared by every installation.
Company-specific secrets stay in Cloudflare. The packager rejects the example
values and does not copy the filled-in file into the template.

## Publisher release

1. Set up the [shared relay](../../docs/native-push.md) once. Use the same
   canonical `YAKLET_RELAY_ORIGIN` as the shared phone builds. Set
   `YAKLET_TEMPLATE_REPO` to the full public GitHub URL reserved for the
   standalone template. Do not expose a private checkout.
2. Install the repository's Rust toolchain, worker-build, Node, Wrangler 4.173.1
   and the web dependencies with `npm ci --prefix web`. Run from the repository root.

```sh
node --env-file=deploy/cloudflare/publisher.env deploy/cloudflare/package.mjs
(cd target/cloudflare-template && wrangler deploy --dry-run --outdir ../template-dry)
node web/test/cloudflare-install.mjs
```

3. Inspect the generated files in `target/cloudflare-template`. Publish only
   those files, including the hidden `.dev.vars.example` and `.gitignore`,
   to the designated template repo after approval. Exclude Wrangler state.
   The public artifacts include compiled server code and browser JavaScript.
   The packager does not publish, deploy or change repository visibility.
4. Test the actual button in a fresh Cloudflare account with R2 enabled. Verify
   first sign-in, file storage, device registration and real push before rollout.
   The desktop client takes the new HTTPS origin as both `YAKLET_SERVER` and
   `YAKLET_WEB_URL`.

## Local checks

Use `node deploy/cloudflare/package.mjs --preview` in step 2 to build with a
non-routable fixture relay and omit the public button. Never publish that output.
The optional `--prebuilt` flag reuses existing release artifacts for local
iteration. Always rebuild before publishing. Smoke tests run against the exact
dry-run JS and Wasm with disposable storage, exercising the first-run page,
owner authentication, workspace creation, phone discovery, single-use links,
desktop and mobile sockets, relay configuration and denial of anonymous access.
The [relay test](../../web/test/relay.mjs) separately uses intercepted provider
calls. Neither test uses a real Cloudflare account.
