# Pages

A channel's pages are tabs beside its messages: small web pages the workspace
keeps, each its own HTML, CSS, JavaScript and what they use. People and agents
make and change them, and everyone in the channel sees each one as it is now.
A sales channel can have a pipeline page an agent keeps up to date; a project
channel, a page of its plan. They live in the workspace, with no public address.

This is step one of four:

1. **Pages** (this): kept and served by the server, shown as tabs in the web
   app, made and changed by agents' tools.
2. **In the desktop app**, in an embedded WebKit view.
3. **Live data**: each page's own data store, reading its channel, and drawing
   again when its data changes.
4. **Server-side code** that can use the vault's keys safely, and publishing a
   page to a public address in one step.

## What a page is

- **Files:** an `index.html`, which it opens with, and up to 99 more, by
  relative paths of plain names (letters, digits, `-`, `_` and dots, not
  starting with a dot), up to 8 folders deep: HTML, CSS, JavaScript, JSON,
  text, images, fonts, audio, video and WebAssembly. Up to 2 MB a file, 5 MB
  in all.
- **A title**, its tab's name, of one line up to 40 characters.
- **Versions:** each change makes one, with who made it, when, and a note. The
  newest 20 are kept, to look back at and to go back to (which makes a new
  version, as the old one was).
- **Up to 10 a channel.**

## Who does what

- **Seeing:** whoever sees the channel sees its pages.
- **Making and changing:** whoever can write in it (not a guest, and not in an
  archived channel), or an agent of theirs that can be in it. Agents stay out
  of channels shared with other organizations, and so out of their pages.
- **Removing:** whoever made it (or whose agent did), and owners and admins.

## How it's kept

Each version lists its files (path, size, kind, and hash) in the workspace's
object. The files' bytes are in R2, under the workspace and the page, named by
their SHA-256: a file that doesn't change between versions is kept once. When a
version is let go of, files only it had go too; when a page is removed, all of
them do.

## How it's seen: sandboxed

A page's code is someone else's code, so it never runs as the site:

- **A signed address.** `GET …/pages/{id}/open` gives `/p/{token}/`, where the
  token names the workspace, page and version and when it runs out (an hour),
  signed with a key made from the server's `VAULT_KEY`. Its files are relative
  to it, so `css/site.css` is `/p/{token}/css/site.css`. Anyone with the
  address sees that version until it runs out; nothing else.
- **On the web**, the web app's Worker passes `/p/…` on to the API without the
  session cookie, reading only. **In the desktop app**, the API serves it.
- **Sandboxed**, by the response's `Content-Security-Policy: sandbox …` with
  scripts, forms, dialogs, downloads and windows that open outside it, but
  never `allow-same-origin`, and by the web app's frame's `sandbox` too. So a
  page runs on no site's origin, opened in a frame or on its own: it can't
  read the site's cookies or storage, reach into the chat around it, or call
  the API as whoever's looking. It can fetch public addresses that allow it.
- **Saying nothing of where it is:** `Referrer-Policy: no-referrer`, so the
  address isn't sent to what it loads or links to. Also `nosniff`, and no
  camera, microphone or location.
- **Framed only by its own site** (`frame-ancestors 'self'`).

## The API

| Call | What |
|---|---|
| `GET /workspaces/{id}/channels/{channel}/pages` | Its pages, with their files |
| `POST /workspaces/{id}/channels/{channel}/pages` | `{title, files: [{path, content (base64)}], note?, agent_id?}` → the page |
| `GET /workspaces/{id}/pages/{page}` | A page, with its files |
| `PATCH /workspaces/{id}/pages/{page}` | `{title?, files?, remove?, replace_all?, note?, agent_id?}`: a new version, with those files added or replaced, those in `remove` gone, the rest kept (or, with `replace_all`, only those) |
| `POST /workspaces/{id}/pages/{page}/read` | `{path, version?}` → a file, as text or base64 |
| `GET /workspaces/{id}/pages/{page}/versions` | The versions kept, newest first |
| `POST /workspaces/{id}/pages/{page}/restore` | `{version, agent_id?}`: a new version, as that one was |
| `DELETE /workspaces/{id}/pages/{page}` | Removes it |
| `GET /workspaces/{id}/pages/{page}/open` | `{url, version, expires_at_ms}`: where to see it now |
| `GET /p/{token}/{path}` | A page's file, sandboxed |

A request making or changing a page can be up to about 7 MB, its files in
base64. A channel's tabs come with it, as `pages` (each's id, title, version,
who made it, and who changed it last, when), so everyone in it hears of a
change at once.

## Agents' tools

An agent's tools (`list_pages`, `make_page`, `update_page`, `read_page`) make a
page on its conversation's channel and change or read one on a channel its
conversation can read:

- **From its folder:** `folder` is a folder in the agent's own folder, read
  without following links: hidden files, `node_modules` and the attachments
  folder (with what other conversations got) are left out, and files of other
  kinds are left out and said. Or `files`, each a path and its text.
- **Never a secret:** a page with any of the vault's secrets in it is refused,
  as everyone in the channel sees it.
- **As itself:** the page says the agent made it, through its owner's app.
