# yaklet

An open-source, Slack-like team chat for small businesses. The desktop app is
native Rust ([gpui](https://gpui.rs)); the server is a single Cloudflare Worker
that fits in Cloudflare's free plan.

**Status: early.** You can sign in by email, create a workspace, invite people,
and chat in public channels, private channels and direct messages from the
desktop app. No file uploads yet, and no chat in the browser.

## Layout

| Folder            | What it is                                                               |
| ----------------- | ------------------------------------------------------------------------ |
| `crates/server`   | The API: a Cloudflare Worker with two Durable Objects: one directory (accounts, workspaces, invites) and one object per workspace (channels, direct messages, messages) |
| `web`             | Web app (TanStack Start on Cloudflare): sign in, workspaces, invites     |
| `crates/app`      | Desktop chat app (gpui, pinned to a Zed commit)                          |
| `crates/protocol` | Message and API types shared by the Rust crates                          |

## Self-hosted or hosted

The same code runs both. The `HOSTED` setting in `crates/server/wrangler.toml`
decides who may sign up:

- `HOSTED = "false"` (default): your team's own server. The first person to
  sign in creates the one workspace. After that, only people with an account
  or an invitation can sign in.
- `HOSTED = "true"`: a public service. Anyone can sign up and create workspaces.

## Run it locally

You need [rustup](https://rustup.rs), Node.js and a recent
[wrangler](https://developers.cloudflare.com/workers/wrangler/)
(`npm install -g wrangler@latest`; 4.160 works, 4.129 is too old). The Rust
version is pinned in `rust-toolchain.toml` and installs itself on first build.

1. Start the API (first run compiles it to WebAssembly):

   ```sh
   cd crates/server
   wrangler dev
   ```

2. Start the web app in another terminal and open <http://localhost:3000>:

   ```sh
   cd web
   npm install
   npm run dev
   ```

3. Sign in with any email address. Email sending is not set up locally, so the
   6-digit code is printed in the API terminal from step 1.

### Desktop app

```sh
cargo run
```

Sign in with your email and the 6-digit code, the same as on the web. The app
remembers the session in a file only you can read
(`~/Library/Application Support/yaklet/session.json` on macOS).

`YAKLET_SERVER` (default `http://localhost:8787`) points the app at another
server, for example `YAKLET_SERVER=https://yaklet.example.workers.dev cargo run`.

### A double-clickable Mac app

```sh
crates/app/bundle-macos.sh
```

builds `target/release/yaklet.app` with its icon. The icon's source is
`crates/app/assets/icon.svg`; after changing it, rebuild `yaklet.icns` with
`crates/app/assets/make-icon.sh` (needs `cargo install resvg`).

## Deploy to Cloudflare

Deploy the API first, then the web app, which reaches the API through a
service binding:

```sh
cd crates/server && wrangler deploy
cd ../../web && npm install && npm run deploy
```

### Sending email

Until email is set up, sign-in codes and invitations are written to the API's
log; read them with `wrangler tail` in `crates/server`. To send real email,
follow the comments next to `EMAIL_FROM` in `crates/server/wrangler.toml`.

## API

The routes and their JSON bodies are documented in
`crates/protocol/src/api.rs`.

## License

MIT. `crates/app/src/text_input.rs` is adapted from Zed's gpui examples (Apache-2.0).
