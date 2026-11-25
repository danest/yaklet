# Pages

A channel's pages are its **sites**, beside its messages: small web pages the
workspace keeps, each its own HTML, CSS, JavaScript and what they use. People and agents
make and change them, and everyone in the channel sees each one as it is now.
A sales channel can have a pipeline page an agent keeps up to date; a project
channel, a page of its plan. They live in the workspace, with no public address
unless an owner or admin publishes one.

All four steps:

1. **Pages**: kept and served by the server, shown under "Sites" in the web
   app, made and changed by agents' tools.
2. **In the desktop app**, in an embedded WebKit view.
3. **Live data** (this): each page's own values, reading its channel, and
   drawing again as they change.
4. **Publishing** a page to a public address in one step, and **requests
   with the vault's keys**, made by yaklet so the page never sees them.

## Finding one

Under a channel's name are three tabs at most, however many sites it has:

- **Messages.**
- **Sites**, with how many there are: the list of them, the newest (the one
  changed last) first, each with its version, who changed it and when, and
  whether it's published. With more than eight, a box finds one by name, and
  Return opens the first it shows. Escape goes back to the messages.
- **The site last opened in the channel**, by its name, to go back and forth
  between it and the messages in one click. Opening another from the list
  puts that one here instead.

A channel opens at its messages, as does going to one of its messages (from
search or a notification); the site last opened there keeps its tab. A site
removed while it's shown, here or by someone else, leaves its list showing,
or the messages if it was the last; a site made after the last was removed
doesn't bring the list back over them.

## What a page is

- **Files:** an `index.html`, which it opens with, and up to 99 more, by
  relative paths of plain names (letters, digits, `-`, `_` and dots, not
  starting with a dot), up to 8 folders deep: HTML, CSS, JavaScript, JSON,
  text, images, fonts, audio, video and WebAssembly. Up to 2 MB a file, 5 MB
  in all.
- **A title**, its name in the list of sites, of one line up to 40
  characters.
- **Up to 100 a channel.**
- **Versions:** each change makes one, with who made it, when, and a note. The
  newest 20 are kept, to look back at and to go back to (which makes a new
  version, as the old one was).
- **Up to 10 a channel.**

## Who does what

- **Seeing:** whoever sees the channel sees its pages.
- **Making and changing:** whoever can write in it (not a guest, and not in an
  archived channel), or an agent of theirs that can be in it. Agents stay out
  of channels shared with other organizations, and so out of their pages.
- **Removing:** whoever made it (or whose agent did), and owners and admins,
  but not in an archived channel, which nobody changes.
- **One change at a time** in a workspace: a change waits for the one before
  it (up to a minute and a half), so two never interleave while their files
  are stored, and the workspace holds one page's files at most. Who's making
  a change is checked again once its files are stored, which can take a
  while; a change that fails lets go of what it stored.

## How it's kept

Each version lists its files (path, size, kind, and hash) in the workspace's
object, and in R2 beside them as its manifest (`v{version}.json`), written
before the version is. The files' bytes are in R2, under the workspace and the
page, named by their SHA-256: a file that doesn't change between versions is
kept once, and not stored again. When a version is let go of, its manifest and
files only it had go too; when a page is removed, all of them do.

## How it's seen: sandboxed

A page's code is someone else's code, so it never runs as the site:

- **A signed address.** `GET …/pages/{id}/open` gives `/p/{token}/`, where the
  token names the workspace, page and version and when it runs out (an hour),
  signed with a key made from the server's `VAULT_KEY`. Its files are relative
  to it, so `css/site.css` is `/p/{token}/css/site.css`. Anyone with the
  address sees that version until it runs out; nothing else.
- **Served by the Worker** from R2, by the version's manifest, never waking
  the workspace's object, however often a page asks for its files: with an
  `ETag` (its hash), byte ranges (for video), a folder's `index.html` for the
  folder, and the root sent on to itself with its slash.
- **On the web**, the web app's Worker passes `/p/…` on to the API without the
  session cookie, reading only, and sets the sandbox headers below itself on
  whatever comes back. **In the desktop app**, the API (or `PAGES_URL`)
  serves it to the page's own view.
- **On a site of its own**, with `PAGES_URL` set (say a second domain on the
  API's Worker, `https://pages.example`): `open` gives addresses there, so a
  page opened on its own is on no site of yaklet's at all. Recommended for a
  server people use.
- **Sandboxed**, by the response's `Content-Security-Policy: sandbox …` with
  scripts, forms, dialogs, downloads and windows that open outside it, but
  never `allow-same-origin`, and by the web app's frame's `sandbox` too. So a
  page runs on no site's origin, opened in a frame or on its own: it can't
  read the site's cookies or storage, reach into the chat around it, or call
  the API as whoever's looking, but for what the app answers it for them
  (its values and its channel; see Live data). It can fetch public addresses
  that allow it.
- **Saying nothing of where it is:** `Referrer-Policy: no-referrer`, so the
  address isn't sent to what it loads or links to. Also `nosniff`, and no
  camera, microphone or location.
- **Framed only by its own site**, and the web app's (`APP_URL`), for pages
  on a site of their own (`frame-ancestors`).
- **Open to its own requests:** `Access-Control-Allow-Origin: *`, never with
  credentials, so a page on no origin can load its own modules, fonts, JSON
  and WebAssembly. The address is all the access there is anyway.

## Live data

A page keeps **values**: data by key, any JSON, which everyone who sees it
sees and can set, and which it hears of as they change, without being loaded
again. So an agent keeps a pipeline page's numbers current by setting them,
not by rewriting its files, and a page people click on (a vote, a checklist,
a counter) is the same for everyone at once. A page can also read its
**channel's newest messages**, and hear each new one.

```html
<script src=".yaklet/page.js"></script>
<script type="module">
  const values = await yaklet.data.get();          // {key: value, …}
  await yaklet.data.set("deals", { won: 4 });     // for everyone; null removes it
  yaklet.data.onChange(({ key, value, updated_by, resync }) => draw());
  const said = await yaklet.channel.messages({ limit: 20 }); // [{id, author, text, sent_at_ms}]
  yaklet.channel.onMessage(({ id, text, edited, deleted }) => show(id));
</script>
```

- **The client** is `.yaklet/page.js`, served beside every page's files (its
  path starts with a dot, so it's never one of them).
- **Through the app showing it.** The page holds no key to anything. It asks
  the app around it, which asks yaklet **as whoever's looking**, so yaklet
  checks every right as for anything they do:
  - **On the web,** the page says hello to the web app with its own address,
    which has its token, that no other site knows (the frame says nothing of
    where it is), and gets a port of its own (a `MessageChannel`); every
    question, answer and piece of news goes through it, and it goes when the
    frame goes anywhere else. So a site a link takes the frame to hears
    nothing, and asks nothing; nor does a frame in the page, or any other
    window.
  - **In the desktop app,** by its IPC, only from pages' addresses (the view
    goes nowhere else); each question carries the address it came from, and
    news goes only to the page shown, so nothing reaches another page loaded
    later. What's sent is read as JSON there, never as code.
  - **About that page only,** a few questions at once and up to 20 a second
    (each up to 512 KB); past that, the page is told to slow down.
- **Values:**
  - **Setting:** whoever can say something in the channel (not in an archived
    one), or an agent of theirs that's in it, as itself. Each value says who
    set it and when, and everyone in the channel hears the change at once.
  - **Limits:** up to 500 a page, 16 KB each and 1 MB in all (in bytes),
    with keys of one line of what's seen, up to 100 bytes. Set up to 40
    times in ten seconds per person (or agent) and page, and 120 by everyone
    together, as a page's code runs for each of them; read (values or
    channel) up to 100 times, and 1,000 by everyone.
  - **Heard again after a reconnect:** a change `{resync: true}` says to read
    them all again, as what changed meanwhile wasn't heard.
  - **Removed** with the page.
- **Its channel:** its newest messages, up to 100, oldest first (no thread
  replies), each as who said what, when. A page reads them **only while
  whoever wrote its current files (or the owner of the agent that did) can
  see the channel**: renaming it, or going back to a version, doesn't make
  them anyone else's. So someone who's left, or been removed, can't leave a
  page behind that goes on reading it; it starts again once someone who's
  there changes its files. The app tells it of new messages (and edits, an
  agent's answer as it's written, say, and deletions) only once yaklet has
  said it may read them, and asks again whenever the channel changes (someone
  leaving it), and every two minutes.
- **Agents:** `page_data` reads a page's values (on any channel the
  conversation can read), and `set_page_data` sets one of its own channel's
  pages' values, never with a vault secret in it.

## Requests with the vault's keys

A page can call an API with one of the vault's keys (a CRM's, say) without
ever seeing it:

1. **It asks**, in a `yaklet.json` at its root, which secret it would send
   where, how, and in what:

   ```json
   { "requests": [{
       "secret": "HUBSPOT_TOKEN",
       "url": "https://api.hubapi.com/crm/v3/",
       "methods": ["GET"],
       "header": "Authorization", "prefix": "Bearer "
   }] }
   ```

   - `url` is where its requests start: https, written in plain ASCII (so a
     look-alike can't pass for another; the bar shows it as it's read, host
     first), to a host on the internet (not a private network's), with no
     query, fragment or password. A request's path must be it, or under it
     by whole segments (`/v1/files` has `/v1/files/a`, not
     `/v1/files_admin`).
   - `methods`: GET (if none are said), POST, PUT, PATCH or DELETE.
   - **Where the secret goes:** a header (`header`, after an optional
     `prefix` of plain text, as `"Bearer "`), or a query parameter (`query`,
     a plain name). yaklet puts it there; the page never names it, and can't
     put it anywhere else.
   - `allow_headers`: headers its requests may set besides the few any may
     (`Accept`, `Accept-Language`, `Content-Type`, `If-Match`,
     `If-None-Match`, `If-Modified-Since`, `If-Unmodified-Since`,
     `Idempotency-Key`, `Prefer`), as an API needs (`"Notion-Version"`).
   - **Its secret:** 20 characters or more, at least 10 of them different,
     on one line of plain characters: anything that says back what a page
     sends could otherwise tell it whether it guessed the secret.
   - Up to 10.
2. **An owner or admin allows it**, in one step: the page's bar says what it
   asks, and **Allow**, which allows **the version they saw** (refused if it
   changed in between). Once anyone changes the page, it asks again (the bar
   says it was allowed for an earlier version), as the code that uses the
   key is new. **Take back** undoes it, even in an archived channel.
3. **It asks yaklet** to make each request, through the app showing it, as
   whoever's looking:

   ```js
   const answer = await yaklet.fetch("https://api.hubapi.com/crm/v3/objects/deals?limit=10");
   const deals = await answer.json();
   ```

   yaklet checks it's one the page was allowed, puts the secret where the
   ask says (in place of any such header or parameter the page set), and
   makes it, giving back the status, kind and body (up to 1 MB). `secret`
   in `fetch`'s options picks which ask's, if more than one match. A
   redirect isn't followed; its address comes back. Each gets 15 seconds;
   the page waits 25. A body is text (a string, or `URLSearchParams`).

- **What a page's request can't have:** a path with anything encoded that
  could climb out on some servers (an encoded slash, dot, backslash or `%`,
  `%u…`, or a `;`); any header but those above; an `Accept` that asks for a
  charset; `_method` in its query or body, which some frameworks read as
  another method; a body on a GET. No ask can name a header that asks for
  part of an answer (`Range`), another charset or encoding of it, another
  method or path (`X-HTTP-Method-Override`, `X-Original-URL` and the like),
  or the connection's own (`Host`, `Cookie`, `cf-…`, `x-forwarded-…` and so
  on).
- **Who:** anyone who sees the page, but a guest; anything but a GET, only
  whoever can say something in its channel (not an archived one). **Allowing
  a page lets everyone who sees it make those requests**, through the page or
  not: allow only what everyone in the channel may do and see, with a key
  that can do only that.
- **An answer with the secret in it isn't given at all**, nor one in a
  charset other than UTF-8 (in which it could pass unseen): yaklet looks for
  it whatever its letters' case, with NULs between its characters (as
  UTF-16 writes it), as addresses, JSON and HTML escape it (each alone and
  all together, twice), in base64 however it lines up, across lines, and,
  for a secret of several lines, any of them; in the body, its kind and a
  redirect's address. That's as well as it can tell: an API can say a
  secret back some other way, or a piece of it. Allow only APIs that don't
  say credentials back.
- **Not too often:** 30 requests in ten seconds and 40 a minute per person
  and page, then 120 a minute per page, for everyone looking at it, so a page
  open on many screens doesn't run up the account the key is for; two at
  once per person, and a few at once in the workspace. Kept in memory, they
  start again when a workspace that's been idle is woken. Better, an agent
  keeps what's slow or costly in the page's values.
- **Kept as allowed:** the approval stays if the secret's value is replaced,
  or whoever allowed it stops being an admin; take it back if that matters.
- On a development server, `http://localhost` and `http://127.0.0.1` are
  allowed too, for trying a page out against a pretend service. Private
  networks' addresses (however written) are refused; a name that leads to
  one can't be told from here, and Cloudflare's network, which the server's
  requests go out through, doesn't reach them.

## Published

An owner or admin can **publish** a page (Publish, in its bar, asked once
more): it gets a public address, `/s/{id}/`, that shows **the version they
published** to anyone, without signing in. The id is random (128 bits), so
the address is unlisted: only those it's given to find it.

- **That version, until an owner or admin publishes another:** changes anyone
  makes to the page afterwards (people, or their agents) aren't public until
  then. The bar says which version is public, and offers **Publish version
  N** for the newest. The version published is kept, however many changes
  come after, so its address goes on working.
- **Only on pages' own site,** so a page anyone can see is never on yaklet's
  (where a page could look like yaklet asking you to sign in): publishing
  needs `PAGES_URL`, and a public address is served only there. Better still,
  a domain of its own, not a subdomain of yours. On a development server
  without it, on the server's own address.
- **Unpublished** by owners and admins (even in an archived channel), and by
  whoever can change the page, as that only shows it to fewer; its address
  goes first, and if that fails, it's said, and nothing changes, so nothing
  is ever said to be unpublished while it's public. Removing the page
  unpublishes it too.
- **The same sandbox** as any page's address, framed by any site (it's public
  anyway), with `Cache-Control: no-cache` and ETags, so a browser asks each
  time and is told cheaply when nothing changed; `X-Robots-Tag: noindex`.
- **Served by the Worker** without waking the workspace: a pointer in R2
  (`.published/{id}.json`, apart from every workspace's files, as no
  workspace's name starts with a dot) says which workspace, page and version;
  an isolate keeps it (or that there's none) 5 seconds, and only an id of the
  shape they're made in (32 hex digits) is looked for.
- **Static:** a published page has no app around it, so `.yaklet/page.js`
  has no data or channel there; framed by another site, it would ask that
  site, which has nothing of yaklet's to answer with.
- Not published in an archived channel; members and guests see the public
  link, but don't publish.

## In the desktop app

The same tabs, under a channel's name: Messages, Sites, and the site last
opened there. A page is shown where the messages are, in a WebKit view (through
[wry](https://github.com/tauri-apps/wry)) placed over the window each frame,
with the same bar: its version, who changed it and when, Open in the browser,
Versions (to go back to one), and Remove (asked once more). It's opened again
when it changes, and its address renewed before it runs out without loading
it again.

The view is a browser of its own, and kept to the page:

- **Keeping nothing:** no cookies or storage of its own between pages
  (incognito), and never signed in to anything.
- **Never given** the camera, microphone, location or the like, whatever the
  page asks (WebKit's default would grant them, and the app has the
  microphone, for talking instead of typing). Nor full screen or picture in
  picture, where it could look like anything; nor files dropped on it; nor a
  link's force-click preview, which would load it past these rules. It
  doesn't bring the app forward when it's made.
- **Moving only within pages' addresses**, on the site its address is on,
  with `..` and the like resolved first, or to a blank frame. It can't take
  the view to another site, nor frame one; it isn't refused anything else it
  loads (scripts, images, data from public addresses).
- **Opening in the browser only what a click asks for:** a click on a link
  to another site opens it there (a script the app runs in the page, seeing
  the click first, makes it a new window, which WebKit asks the app for only
  on a click or a key press: scripts can't open windows by themselves), at
  most one a second. Nothing a page does by itself reaches the browser.
- **Hidden while something's open over it** (a card, a menu, a picker, a
  preview), as it's drawn above the window; gone when the page isn't shown.
- **The keyboard comes back:** WebKit keeps it once the page is clicked, and
  the window's own view doesn't take it back by itself, so the app does, on
  any press in the window outside the page, whenever the window's own focus
  moves (to the search box, say), when something's open over the page, and
  when the page goes. So nothing typed for yaklet reaches a page.
- **Like Safari,** a page can reach addresses on this computer's network
  (WebKit has no protection for private networks), as the web app's frame
  can.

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
| `GET /workspaces/{id}/pages/{page}/open` | `{url, version, expires_at_ms, published_url?}`: where to see it now |
| `GET /workspaces/{id}/pages/{page}/data` | Its values, by key |
| `PUT /workspaces/{id}/pages/{page}/data` | `{key, value, agent_id?}`: sets one (`null` removes it), heard as `page_data` |
| `POST /workspaces/{id}/pages/{page}/channel` | `{limit?}` → `{readable, why_not?, messages}` |
| `GET /p/{token}/.yaklet/page.js` | The client, for its data and channel |
| `POST /workspaces/{id}/pages/{page}/publish` | Owners and admins: publishes the version it's at; `{url}`, its public address (the same, published already) |
| `DELETE /workspaces/{id}/pages/{page}/publish` | Takes the public address away (owners and admins, and whoever can change it) |
| `GET /s/{id}/{path}` | A published page's file, sandboxed, on pages' own site (and `HEAD`, `Range`, `If-None-Match`) |
| `GET /workspaces/{id}/pages/{page}/requests` | What it asks of the vault, and whether it's allowed |
| `POST /workspaces/{id}/pages/{page}/requests/allow` | Owners and admins: `{version}`, allows it, at the version they saw |
| `DELETE /workspaces/{id}/pages/{page}/requests/allow` | Takes it back |
| `POST /workspaces/{id}/pages/{page}/fetch` | `{url, method?, headers?, body?, secret?}` → `{status, content_type?, location?, body, base64?}` |
| `GET /p/{token}/{path}` | A page's file, sandboxed (and `HEAD`, `Range`, `If-None-Match`) |

A request making or changing a page can be up to about 7 MB, its files in
base64. A channel's sites come with it, as `pages` (each's id, title, version,
who made it, and who changed it last, when), so everyone in it hears of a
change at once.

## Agents' tools

An agent's tools (`list_pages`, `make_page`, `update_page`, `read_page`,
`page_data`, `set_page_data`) make and change pages, and set their values, on
its conversation's own channel, and list and read them (and their values) on
any channel its conversation can read:

- **Only its own channel's pages changed:** so what it reads elsewhere (a
  message, another page, the web) can't have it put code on pages across the
  workspace.
- **Not in shared channels:** agents stay out of channels shared with other
  organizations, and so out of their pages.
- **From its folder:** `folder` is a folder in the agent's own folder, read
  away from the window. Hidden files, `node_modules` and the attachments
  folder (with what other conversations got) are left out, and so are links.
  Each file is read only where it really is (its open file says), never
  waiting on a pipe. Files of other kinds are left out and said, the first
  50. A folder with more than 5,000 things in it is refused. Or `files`, each
  a path and its text.
- **Never a secret:** a page with any of the vault's secrets in its files,
  title or note is refused, as everyone in the channel sees them.
- **As itself:** the page says the agent made it, through its owner's app.
