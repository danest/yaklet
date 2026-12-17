# Cloudflare installation

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/danest/yaklet/tree/main/deploy/cloudflare/installer)

Follow the [setup instructions](installer/README.md) for a new team. Cloudflare
copies only the [installer directory](installer) to your account. It contains
the web app, compiled API and all runtime dependencies. Keep existing deployments
on their original resources and migration history.

The same HTTPS address serves the web app and phone QR code. On desktop set
both `YAKLET_SERVER` and `YAKLET_WEB_URL` to that origin. Mobile push is optional.

## Refreshing the installer

The installer is a release snapshot. Regenerate it when publishing a new version.
In a clean checkout with the repository Rust toolchain, worker-build, Node and
Wrangler 4.173.1 installed, run these commands from the repository root.

```sh
npm ci --prefix web
node --test deploy/cloudflare/publisher.test.mjs
node deploy/cloudflare/package.mjs --installer
(cd deploy/cloudflare/installer && wrangler deploy --dry-run --outdir ../../../target/template-dry)
node web/test/cloudflare-install.mjs --installer
```

Review generated files and scan for credentials before committing them.
Only the files under `installer/` go to the [Cloudflare deploy button](https://developers.cloudflare.com/workers/platform/deploy-buttons/).
The test runs the Wrangler output with local storage and exercises first sign-in,
workspace creation, one-time links, desktop and mobile sockets, access checks and
the native push configuration. It does not provision a Cloudflare account.

Leave `YAKLET_RELAY_ORIGIN` unset for a chat-only build. Once the app publisher
has configured the [shared relay](../../docs/native-push.md), the publisher can
copy `publisher.env.example` to `publisher.env`, enter the HTTPS origin used by
both store apps and run
`node --env-file=deploy/cloudflare/publisher.env deploy/cloudflare/package.mjs --installer`.
Never include provider keys or company credentials in the installer.

For local relay tests, `node deploy/cloudflare/package.mjs --preview` writes
a test package under `target/cloudflare-template` with a fixture relay and no
deploy button. It cannot overwrite the installer. Use Wrangler in that folder
with `--outdir ../template-dry` and run the smoke test without `--installer`.
