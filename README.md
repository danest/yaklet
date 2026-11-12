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

```sh
script/dev    # the API on :8787 and the web app on :3000, in one terminal
cargo run     # the desktop app, in another
```

The first run compiles the API to WebAssembly and installs the web app's
packages, so it takes a minute. That's development mode; see the next section
for what it gives you.

### Signing in with email

You can also sign in with any email address, as on a real server. Email
sending is not set up locally, so the 6-digit code is printed in the
`script/dev` log. `HOSTED=false script/dev` runs the API as one team's own
server instead of the hosted service.

### Desktop app

A release build remembers its session in a file only you can read
(`~/Library/Application Support/yaklet/session.json` on macOS). A development
build keeps one session per window in `dev-sessions.json` beside it.

`YAKLET_SERVER` (default `http://localhost:8787`) points the app at another
server, for example `YAKLET_SERVER=https://yaklet.example.workers.dev cargo run`.

### A double-clickable Mac app

```sh
crates/app/bundle-macos.sh
```

builds `target/release/yaklet.app` with its icon. The icon's source is
`crates/app/assets/icon.svg`; after changing it, rebuild `yaklet.icns` with
`crates/app/assets/make-icon.sh` (needs `cargo install resvg`).

## Development mode

Chat is about more than one person, so development mode makes it easy to be
several people on one computer and to see everything that passes between
them. You are in it whenever you run `script/dev` and `cargo run` (any debug
build). The top bar is deep orange instead of blue, in the desktop app and in
the local web app, so a development build is never mistaken for the real one.

> Keep this section up to date: when you change any of the tools below, change
> what it says here in the same commit.

### Shortcuts

| Keys | Developer menu   | What it does                                          |
| ---- | ---------------- | ----------------------------------------------------- |
| ⌘N   | New Window       | Opens another window, to sign in as someone else      |
|      | Tile Windows     | Lays every window out side by side again              |
| ⌥⌘I  | Network Panel    | Shows or hides the window's network panel             |

"Network" in a window's top bar also opens its panel.

### Being several people at once

- **One click to sign in.** The sign-in screen offers Ana, Bob and Cara, with
  no code needed. They share a workspace called "Dev Team". Ana and Bob also
  share a private #managers channel that Cara can't see, to check that private
  channels stay private.
- **A window per person.** ⌘N opens another window; sign it in as someone
  else and watch messages go back and forth. Each window has its own
  connection to the server, just as two people on two computers would. The
  windows arrange themselves side by side: two in halves, three in thirds,
  four in quarters.
- **Everyone comes back.** A development build remembers who each window was
  signed in as, so after a rebuild the same people reopen side by side.
  Closing one of several windows forgets its person; quitting with ⌘Q, or
  closing the last window, keeps everyone.
- **Start in any order.** If the app starts before the server, it waits and
  signs everyone in once the server is up.

### Seeing what is sent

- **In the terminal.** `cargo run` prints every request and socket message,
  with the time and who the window is signed in as. Session tokens and
  sign-in codes are hidden, so the log is safe to paste.

  ```
  23:02:28.081 -      → POST /dev/sign-in              200    9ms
  23:02:28.099 Ana    • socket connected to ws://localhost:8787/workspaces/dev-team/ws
  23:02:28.100 Ana    ↓ hello · 2 channels · 3 people
  23:02:55.881 Cara   ↑ send “how are you?”
  23:02:55.885 Cara   ↓ message from Cara “how are you?”
  23:02:55.885 Ana    ↓ message from Cara “how are you?”
  ```

  `→` is an HTTP request with its status and time, `↑` a message the app sent
  on its socket, `↓` one the server sent it, and `•` the socket connecting or
  dropping. A `-` in the name column is a window nobody is signed in to yet.
- **In the app.** The network panel lists the same events along the bottom of
  its window, filtered to All, HTTP or Socket. Click one to see the full
  request and response, or the full message.
- **On the server.** The `script/dev` log shows every socket message the
  server receives (`socket ⇡ from Cara: …`) and who it delivers each one to
  (`socket ⇣ to [Ana, Cara]: …`). If a message goes missing, the three logs
  together show whether it left the sender, reached the server, and was
  passed on.

### Starting over

Quit the app and stop `script/dev`, then:

```sh
rm -r crates/server/.wrangler/state                        # every local account, workspace and message
rm ~/Library/Application\ Support/yaklet/dev-sessions.json # who each window was
```

The next sign-in as Ana, Bob or Cara creates them and Dev Team again.

### How it works

| Piece                    | Where                                                       |
| ------------------------ | ----------------------------------------------------------- |
| Starting both servers    | `script/dev`: runs wrangler with `DEV_TOOLS=true`           |
| Signing in without a code | `POST /dev/sign-in` in `crates/server/src/directory.rs`; it creates the people and Dev Team the first time |
| The #managers channel    | `/internal/dev-seed` in `crates/server/src/workspace.rs`    |
| The server's socket log  | `trace` in `crates/server/src/workspace.rs`                 |
| The terminal log and network panel | `crates/app/src/devtools.rs`, fed by `api.rs` and `net.rs` |
| Windows, the Developer menu and tiling | `main` and `tile_windows` in `crates/app/src/main.rs` |
| Remembering each window's person | `crates/app/src/session.rs`                         |
| The orange bar           | `BAR` in `crates/app/src/theme.rs`; `bar` in `web/src/routes/__root.tsx` |

The app turns its tools on in debug builds (`devtools::ENABLED`), so a release
build has none of them. The server offers the code-free sign-in only when
`DEV_TOOLS` is `true` *and* the request arrived on localhost, so a deployed
server never offers it, even if the setting were copied there by mistake.
`GET /info` reports `"dev": true` when it is on, which is how the app knows to
show the three people.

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
