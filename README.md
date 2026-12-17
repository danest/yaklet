# yaklet

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/danest/yaklet/tree/main/deploy/cloudflare/installer)

[Set up your own workspace](deploy/cloudflare/installer/README.md) with one Worker and an R2 bucket.

An open-source, Slack-like team chat for small businesses. The desktop app is
native Rust ([gpui](https://gpui.rs)); the server is a single Cloudflare Worker
that fits in Cloudflare's free plan.

**Status: early.** You can sign in by email, create a workspace, invite people,
and chat in public channels, private channels and direct messages from the
desktop app, sharing images, GIFs and files such as PDFs (read right in the
app) as you go and editing or deleting what you sent, with Mac notifications
for direct messages and @mentions. The web app has the chat too, for anyone
without the desktop app (see [Chat in the browser](#chat-in-the-browser)).

The [iOS and Android apps](mobile/README.md) use SwiftUI and Jetpack Compose
for live chat. They open the shared workspace tools inside the app.

## Web workspace

Choose **System**, **Light**, **Dark** or **Tokyo Night** from Appearance beside
Sign out. Your choice stays in this browser. The dark blue palette is inspired
by [Tokyo Night](https://github.com/tokyo-night/tokyo-night-vscode-theme).

- **Inbox** collects mentions, DMs, replies and reminders. Message actions
  include Copy link, Forward, Mark unread, thread preferences and Remind me.
  Type a text message and use the clock beside Send to schedule it.
- **Files & search** filters history by attachment type, sender, conversation,
  saved status, pins and local dates. Open a result to see it in context.
- Use the checklist in a local channel header to assign tasks. Open a DM
  for [voice and screen sharing](docs/calls.md). The camera button records a
  short clip. The emoji picker includes workspace images managed by admins.
- Owners can open **Workspace tools → Usage & setup** to check server
  configuration and attachment totals. See [deployment](#deploy-to-cloudflare)
  for setup and [Web Push](docs/web-push.md) for optional alerts.
- **Import Slack** accepts an extracted public channel export up to 100 MB.
  It preserves supported text, timestamps and threads in new public channels.
  Select only history everyone in this workspace may read. Imports can be
  resumed using the same Slack channel IDs and timestamps. Keep the original
  archive for files, reactions and excluded records.

## Layout

| Folder            | What it is                                                               |
| ----------------- | ------------------------------------------------------------------------ |
| `crates/server`   | The API: a Cloudflare Worker with two Durable Objects: one directory (accounts, workspaces, invites) and one object per workspace (channels, direct messages, messages) |
| `web`             | Web app (TanStack Start on Cloudflare): sign in, the chat, workspaces' settings |
| `crates/app`      | Desktop chat app using [standalone GPUI](https://github.com/zed-industries/gpui) and its [platform backend](https://gpui.rs/docs/) |
| `crates/protocol` | Message and API types shared by the Rust crates                          |

## Self-hosted or hosted

The same code runs both. The `HOSTED` setting in `crates/server/wrangler.toml`
decides who may sign up:

- `HOSTED = "false"` (default): your team's own server. The first person to
  sign in creates the one workspace. After that, only people with an account
  or an invitation can sign in.
- `HOSTED = "true"`: a public service. Anyone can sign up and create workspaces.

## Run it locally

You need [rustup](https://rustup.rs), Node.js (22.23+, 24.22+ or 26.12+)
and a recent
[wrangler](https://developers.cloudflare.com/workers/wrangler/)
(`npm install -g wrangler@latest`; 4.160 works, 4.129 is too old). The Rust
version is pinned in `rust-toolchain.toml` and installs itself on first build.

```sh
script/dev    # the API on :8787 and the web app on :3000, in one terminal
cargo run     # the desktop app, in another
```

`script/app` runs the desktop app as `cargo run` does, but as a Mac app, which
it needs to be to post notifications (see [Notifications](#notifications)).

The first run compiles the API to WebAssembly and installs the web app's
packages, so it takes a minute. That's development mode; see the next section
for what it gives you.

### Signing in with email

You can also sign in with any email address, as on a real server. Nothing is
really sent in development: the email with the 6-digit code lands in the
development inbox (see [Reading the emails](#reading-the-emails)).
`HOSTED=false script/dev` runs the API as one team's own server instead of the
hosted service.

### Mobile apps

With `script/dev` running, follow the [simulator setup and two-client tests](mobile/README.md).
Use separate devices for Ana and Bob. Both connect to the same local Dev Team as the Mac and web apps.

### Desktop app

A release build remembers its session in a file only you can read
(`~/Library/Application Support/yaklet/session.json` on macOS). A development
build keeps one session per window in `dev-sessions.json` beside it.

`YAKLET_SERVER` (default `http://localhost:8787`) points the app at another
server, for example `YAKLET_SERVER=https://yaklet.example.workers.dev cargo run`.
Set while building, it becomes the app's default, which is how a bundled app
opened from Finder finds your server:
`YAKLET_SERVER=https://chat.example.com crates/app/bundle-macos.sh`.

### Workspace tools on Mac

Deploy the web app with the same API as the Mac app. Set both origins when
building the bundle, for example

```sh
YAKLET_SERVER=https://api.example.com YAKLET_WEB_URL=https://chat.example.com crates/app/bundle-macos.sh
```

Only set `YAKLET_WEB_URL` to your own trusted Yaklet site. It receives the
Mac session over HTTPS to open a private WebKit view in the window. A debug
build using the local API on port 8787 defaults to http://localhost:3000
while the web dev server runs. Without a configured site, native chat works
but the workspace views need that setting.

Open **Inbox**, **Files & search**, or **Workspace tools** in the sidebar.
Use the checklist in a channel or **Call** in a one-to-one conversation.
Both people join from the same DM. **Chat & clips** opens the shared
composer for scheduling, custom emoji and clips. Finish drafts there before
choosing **Back to chat**. That returns to native chat and discards the
private view. Agent hosting continues while you use the tools. Calls and
recording depend on WebKit and device permissions. Use a browser with
screen capture support for screen sharing. Mac notifications require the
app to be running. On phones use the responsive web app.

Drag over messages to select their text, across as many as you like; hold
the drag above or below the list to scroll to more. Double-click takes a word,
triple-click a message, Shift-click extends, and ⌘A with nothing typed selects
the whole channel. Copy with ⌘C or Edit › Copy: within one message you get
just the text, across several each name and time comes along, and pictures
come as their file names. The message box keeps the cursor, so you can paste
straight into it, line breaks and all. In the box, Return sends and
Shift-Return starts a new line; it grows to ten lines, then scrolls.

A message the server hasn't confirmed isn't lost: if the connection drops
first, or the server refuses it, its text and images go back in the box with
a note saying why, ready to send again. Each send carries an id, so sending
the same message twice posts it once. The app pings the server every 20
seconds and reconnects after 45 seconds of silence, waiting a little longer
after each failure, up to 30 seconds.

A channel opens on its latest 100 messages. Scrolling up loads the 100
before those as you near the top, keeping your place, until a note says
you've reached the start.

Click a private channel's name, above its messages, to see who's in it.
Clicking someone there shows their profile, with a button to message them,
and Add people at the bottom adds more. Esc or a click anywhere else closes
the list.

### Chat in the browser

Open a workspace in the web app and you're in its chat: channels and direct
messages down the side, the open one's messages, and a box to write in. It's
the same workspace as the desktop app, over the same live connection, so a
message sent from either shows in both at once. So far it has:

- Public and private channels and direct messages, bold when there's
  something unread, with a count when it mentions you, and a green dot by
  whoever's online.
- History that loads 100 at a time as you scroll up, keeping your place,
  with a line between days and one person's messages run together.
- Sending (Return; Shift-Return for a new line), editing (hover, or ↑ in
  an empty box; Return saves, Esc cancels) and deleting your own messages.
  A message sent while the connection's down waits, and goes once it's
  back, with the same id, so it's never posted twice; one the server
  refuses stays, with **Send again**. Drafts are kept per channel in the
  browser.
- Formatting as in the app (bold, italic, strikethrough, code, quotes and
  lists), links, and @mentions; a new one of you is lit up.
- `@an` suggests people (and `@channel`, `@here`, `@everyone`), `:ta`
  suggests emoji, and a finished `:tada:` becomes 🎉, as in the app; the
  smiley beside the box opens the emoji picker. Its emoji, names and
  categories are the app's, written out by `cargo run -p yaklet --example
  emoji_data > web/src/lib/emoji-data.json` (run it again when the `emojis`
  crate is updated), and load only once they're wanted.
- Who's typing, under the messages, or under a thread's box.
- Threads: **Reply in thread** on a message, or its replies link (who
  replied, how many, when last, and a dot when one's new to you), opens it
  beside the channel; Esc closes it. Replies wait for the connection as
  messages do, and drafts are kept per thread.
- Pointing at a message offers what the app's toolbar does: reply in
  thread, pin, save for later, edit or delete yours (and your agents'), and
  react with any emoji. Click a reaction to add yours or take it back.
- **Pinned messages** (the pin in the channel's header) and **Saved for
  later** (top of the sidebar), each opening the message where it was said.
- Search (the box at the top of the sidebar), with `in:#channel`,
  `in:@person`, `from:name` and `"exact words"`, as in the app: ↑ and ↓
  choose a result, Return opens it lit up in its channel (a reply, in its
  thread), loading the messages around it if it's far back, with **Jump to
  recent messages** to come back. Esc leaves the search. People and
  channels whose names fit come first, as in the app: choose someone to
  message them, new or not, or a channel to open.
- A channel's details (the ⓘ in its header): its topic, its name and
  archiving (for whoever made it, and owners and admins), who's in a
  private channel, adding and taking people out, adding guests to a public
  one, and leaving it. A private channel's or group's name lists who's in
  it.
- Muting a channel or conversation (the bell in its header), and pausing
  notifications (the moon by your name).
- Closing conversations and sorting the sidebar under labels, as in the
  app: a row's ⋯ (always there on a phone), or a right-click, opens its
  menu, and **Browse channels** lists what's closed.
- Profiles: click someone's picture or name for their card (status, role,
  bio, and **Message**). Click your own name at the bottom of the sidebar to
  change your picture (its middle square, as in the app), name, bio and
  status, with the app's presets and **Clear after**, and whether you're
  emailed about what you miss. Statuses show beside names.
- Browser notifications for direct messages and mentions, as the app's:
  not from muted conversations, not while paused, and taken away once read.
  The sidebar offers to turn them on; the browser asks first. The tab's
  title counts what's waiting for you, as the Dock icon does.
- Making channels (**+** beside Channels), joining public ones (**Browse
  channels**), and starting a direct message or group (**+** beside Direct
  messages).
- Images and files: the paperclip beside the box, pasting, or dropping them
  on a channel or thread. They start uploading as soon as they're added,
  with how far each has got, and a message sent before they're up goes once
  they are. As in the app, an image is told by its first bytes: PNG, JPEG,
  GIF and WebP go as they are, BMP, icons and TIFF as a PNG, and HEIC or
  AVIF photos as a JPEG when the browser can read them (Safari reads HEIC);
  anything else goes as a file, and so does an image over 25 MB, as in the
  app. Up to 10 images and 10 files a message; files up to 100 MB. If an
  upload fails, the message says so, and **Send again** uploads it again.
  Opening **Settings** with something still on its way lets it finish; closing
  the tab, the browser asks first.
- In a message: one image fitted, several as squares, each opening full
  size (← and → step through them, Esc closes); files as cards with the
  app's badges, downloading on a click; sounds (WAV, MP3, M4A/AAC, FLAC,
  AIFF) to play, with how far they've got, their length, and how fast every
  sound plays (1×, 1.5×, 2×); and link previews, a link straight to a
  picture shown as the picture.
- Voice messages: the microphone beside the box records, and Return (or
  **Send as voice message**) sends it, as the app's are: a WAV file, 16 kHz,
  one channel, so the app plays it too. Whatever's in the box goes as its
  text; the browser doesn't write down what you said, which the app does on
  your computer. Recording stops at 5 minutes; nothing's sent if nothing was
  heard.
- An agent's work, as the app shows it: what it's doing, its steps (click
  to unfold), what it's asking its owner, and how it ended. Your agents are
  listed in the sidebar, to message.

Adding agents and running them, answering what they ask, and talking
instead of typing stay in the desktop app: they need your computer.

On a phone the list of channels comes first, and a channel or thread fills
the screen, with ‹ (or ✕) to go back. Tap a message to see what you can do
with it; Return starts a new line there, and **Send** sends. Searching moves
the box above the results, so typing goes on there. A guest sees only their
channels, and makes none.

With the keyboard, Shift-Tab back from the box reaches the newest message,
and ↑ and ↓ go between messages, each showing what can be done to it. Each
person's chat is their own in a tab: signing out closes it, and whoever signs
in next starts afresh, without the last person's drafts. If another tab signs
in as someone else, this one stops and asks for a reload.

Like the desktop app, the page pings the server every 20 seconds and
reconnects after 45 seconds of silence, or sooner when the browser comes
back online or to the tab and the ping goes unanswered. A browser can't send
a WebSocket ping, so it sends `ping` as text, and Cloudflare answers `pong`
without waking the workspace.

**Settings**, beside the workspace's name, is where owners and admins manage
people and invitations. **Workspace tools** groups Knowledge, Support,
[Workflows](docs/workflows.md) and Integrations in the web sidebar.

The page can't sign in to the API itself: the session cookie is
`httpOnly`, and a browser can't set a WebSocket's `Authorization` header. So
the web app's Worker passes `/api/workspaces/{id}/…` on to the API, adding
the signed-in person's token. Only what the chat uses goes through (the
live connection, channels and their members, direct messages, your profile,
status and picture, sharing images and files, and fetching images, files and
pictures), each route with only its own methods and query; the vault,
models, web search, balances, sites, agents and export don't, which
**Settings** and **Integrations** reach through the web app's own server
functions instead. Anything that changes something
or opens the live connection must come from the web app's own pages (its
`Origin`), so another site can't use your session.

### Images and files

Add images and files to a message with the paperclip beside the box (⌘- or
Shift-click to pick several), by pasting (a screenshot, or files copied in
Finder), or by dropping them on the channel. They all start uploading as
soon as they're added, so Enter sends right away; if
one is still uploading, the message goes when it's done. Click an image in
a message to see it full size: ← and → step through the others sent with it,
⌘C copies, ⌘S saves to Downloads, ⌘O opens it in Preview, Esc closes.
GIFs play, unless Reduce Motion is on in System Settings.

Up to 10 images a message, 25 MB each. The server keeps PNG, JPEG, GIF and
WebP, which browsers can show too. The app converts the rest before sending:
HEIC and AVIF photos from iPhones and Macs to JPEG (with macOS's `sips`),
TIFF, BMP and ICO to PNG.

Anything that isn't a picture (a PDF, a Word or Excel file, a ZIP, an SVG)
goes as it is, as a file: up to 10 a message, 100 MB each, which is as much
as Cloudflare lets one request carry. Pictures are told from other files by
their bytes, not their names. A file shows as a card with its name, kind and
size, and most with a picture of it too: a PDF's or a document's first page,
a spreadsheet's first sheet, a slide, a frame of a video. The sender's app
makes that picture with macOS's Quick Look as the file is added (giving up
after 5 seconds, as Quick Look never finishes with some files) and uploads it
with the file, so everyone sees it without downloading anything. Plain and
rich text get no picture: Quick Look draws them dark when the Mac is in Dark
Mode.

Click a file to read it in the app, over the channel: a PDF page by page
(drawn by macOS as they come into view, a few kept at a time), text and CSV
files as text (the first 100 KB), RTF as its words, and anything else as
Quick Look's picture of how it starts. There, Save (⌘S) copies it to
Downloads, Open (⌘O) opens it in whichever app the Mac picks, and Esc closes.
The arrow on a card saves it without opening it. A file is downloaded once,
and marked as downloaded, so macOS checks it as it would anything from the
internet before it runs. The server only ever hands a file out as a
download, never as a page.

The bytes go to an R2 bucket (`FILES` in `crates/server/wrangler.toml`), and
the workspace's Durable Object records which channel each image and file
belongs to. Only people who can see that channel can fetch it, and one nobody
has sent yet is visible only to whoever uploaded it; one still unsent a day
later is deleted. The app keeps fetched images in `~/Library/Caches/yaklet/images`,
deleting those not shown for a month, and those shown longest ago past 1 GB,
as it starts. Signing out deletes them all.

### Talking instead of typing

Hold Space in an empty message box (or reply box), talk, and let go: what
you said is written into the box, to fix or send. A quick tap still types a
space, and Esc while it's held cancels. The mic button beside the box does
the same, from one press to the next. If the box loses focus or the window
goes to the back while Space is held, that counts as letting go. What you
said goes where you said it: if you've moved to another channel or thread
while it's written down, it waits in that one's draft. Silence and the
room's hum write nothing.

It's written down on this computer, by Whisper (whisper.cpp, with Metal on a
Mac), and the sound never leaves it: it costs nothing, and works offline. The
first time, the app downloads the speech model it needs once, about 574 MB,
the multilingual large-v3-turbo, from a pinned version on Hugging Face to
`~/Library/Application Support/yaklet/models`; it's checked against its
known size and SHA-256 before it's kept, and if it ever won't load and no
longer matches, it's removed and offered again. One window downloads it at
a time. It's loaded as you start talking, so it's ready as you let go, once
for the whole app, and let go after 10 minutes unused, as it holds most of
a gigabyte. macOS asks once for the microphone; if it hears pure silence,
it says to check the microphone's permission. Talking stops at 5 minutes.

**Voice messages.** While it's listening, however it started, press Return
(or **Send as voice message** in the strip above the box) to send what
you're saying as it is:
the recording goes in the channel or thread as a voice message, a WAV file
(16 kHz, one channel, about 2 MB a minute), with what Whisper wrote down as
the message's text, so it can be read, searched, and read by agents. Anyone
plays it in the message: play and pause, how far it's got, how long it is,
and how fast (1×, 1.5×, 2×, for every sound), or saves it. Other sound files
shared play the same way: WAV, MP3, M4A/AAC, FLAC and AIFF. Others, such as
Opus or WebM recordings from phones and browsers, show as files, and so does
any file that turns out not to play. One sound plays at a time, and stops
when you open another channel. Nothing's sent if nothing was heard; if a
voice message can't be sent, what you said goes in the box as text.

With a Japanese, Chinese or Korean input method on, the input method takes
Space first, so use the mic button. Holding Space has been checked on macOS;
on Windows and Linux, the mic button is the sure way until it's tried there.

### Formatting

Type the marks people use in Slack, and they're hidden when the message is
shown:

| Type                     | Shows                                         |
| ------------------------ | --------------------------------------------- |
| `*bold*` or `**bold**`       | **bold**                                  |
| `_italic_`                   | *italic*                                  |
| `~struck~` or `~~struck~~`   | ~~struck through~~                        |
| `` `code` ``                 | code, in a monospace font, tinted         |
| ```` ```…``` ````            | a block of code, monospace and tinted     |
| `> ` starting a line         | a quoted line, with a bar before it       |
| `- ` or `* ` starting a line | a bulleted list                           |

⌘B, ⌘I and ⌘⇧X put `*`, `_` or `~` round what's selected in the box, or
take them off again; with nothing selected, they put a pair to type between.
A mark needs a space, punctuation or the edge of the line outside it and
something other than a space inside, so `2*3*4`, `2**3**4` and
`snake_case` stay as they are, and nothing is formatted inside code or a
link. Mentions and links are found in the message as it was typed, as the
server finds them, and drawn where they end up. Formatting is only
how a message is shown: it's sent and kept as typed, so search finds the
words either way, and copying a message copies what's shown.

### Links, emoji and reactions

Web addresses in messages (`https://…`, `http://…` or `www.…`) are links:
blue, underlined while pointed at, and opened in your browser with a click.
A drag over one selects it instead.

A moment after a message with links is sent, the server previews up to three
of them. A page gets a card with its site, title, description and picture,
from its Open Graph tags; a link straight to a picture or GIF shows the
picture. The workspace's Durable Object does the fetching, so the sites see
the server rather than the people reading, and it copies each picture into
R2 beside shared images, visible to the same people. It only fetches public
web addresses, follows up to 5 redirects (checking each the same way), gives
up after 6 seconds, reads at most 512 KB of a page and copies pictures up to
5 MB. It previews one link at a time, and two messages at once at most; in a
burst of messages with links, the rest go without.

Emoji: type `:tada:` and it becomes 🎉; after `:` and two letters, matching
emoji are suggested above the box (↑ ↓ to choose, Return or Tab to add, Esc
to close). The smiley on the right of the box opens yaklet's emoji picker
beside it: search by name, the ones you've picked lately first, then every
emoji by category, with tabs to jump between them. A message of only a few
emoji shows them big. Names are GitHub's, as most chat apps use. Emoji newer
than the Mac can draw aren't offered, since they'd show as a box: macOS 26.4
draws Unicode 17's, 15.4 Unicode 16's and 14.4 Unicode 15.1's.

Reactions: point at a message and click the smiley at its top right to pick
one. Under the message each emoji shows how many reacted, outlined in blue
when one is yours; click it to add yours or take it back, point at it to see
who, or use the smiley after them for another. A message can have up to 20
different emoji.

### Pinned messages

Point at a message and click the pin to pin it to its channel or direct
message, for everyone in it: it says "Pinned by" whoever did, and the pin at
the top right of the channel lists everything pinned there, the most recently
pinned first. Click one to go to it, or **Unpin** it. Anyone who can write in
a channel can pin and unpin, up to 100 messages a channel; deleting a pinned
message unpins it, and nothing can be pinned in an archived channel.

### Saved for later

Point at a message and click the bookmark to save it for later, just for you:
it says "Saved for later", on all your devices, and nobody else knows. **Saved**,
at the top of the sidebar, lists what you've saved from every channel and
direct message, the most recently saved first. Click one to go to it, or
**Remove** it. You can save up to 500 messages, in archived channels too;
deleting a message takes it off everyone's list, and being taken out of a
private channel, or the workspace, forgets what you saved there.

### Editing and deleting messages

Point at a message you sent for a pencil and a bin beside the smiley. The
pencil opens it for changing in place: Return saves, Shift-Return starts a new
line and Escape leaves it as it was. Up in an empty box does the same for your
latest message in the channel. Everyone sees the change, marked "(edited)";
mentions are found again, and if its links changed they're previewed again.
Saving it empty asks whether to delete it instead.

The bin asks first, then deletes the message for everyone, with its images
and link previews (their bytes leave R2 a moment later), and its replies if
it has any; the question says how many. It stops counting as unread, and
anyone notified about it has the notification taken away. Only whoever sent a
message can change or delete it.

### Threads

Point at a message for a speech bubble beside the pencil, and click it to
reply in a thread: the message and its replies open beside the channel, with
a box of their own just under the last reply, or at the bottom once there
are more replies than fit, which then scroll above it. Return sends, Shift-Return starts a new line, and `@` and
`:` suggest as in the main box. Escape, or the cross, closes the thread, and
what you'd typed waits there for next time; if the message is deleted, it
moves to the channel's box instead. Replies are text, emoji and
mentions for now; images and files go in the channel.

In the channel, a message with replies says how many, who wrote them and when
the last one was, and clicking that opens the thread. A blue dot there means
replies are new since you opened the channel, in a thread you're in: one you
started or have replied in. Replies can be reacted to, edited and deleted like
any message; Up in the reply box with nothing typed edits your latest reply.

Replies stay out of the channel's own list, so a busy thread doesn't bury
everything else. They count as unread, and notify you, only if you're in
their thread or they mention you. Search finds them too, and opening one
opens its thread with it lit up.

### Who's here, and who's typing

A green dot on someone's picture means they have yaklet open in this
workspace, on any of their computers: in the direct messages in the sidebar,
at the top of a direct message, in a private channel's or group's list of
people and when choosing people. Their profile says "Online now" or "Offline". The dot
goes once they've closed it everywhere, or signed out. A computer that goes
to sleep or drops off the network without closing it can still show online
for a few minutes, until its connection times out.

While someone writes in a channel, or in a thread's reply box, everyone else
who can see it reads "Ana is typing…" under their box ("Ana and Bob are
typing…", or "Several people are typing…"). It goes when they send it, or a
few seconds after they stop. The app says so every 3 seconds while you type,
and straight away after you've sent something, and the server passes it on
to the others in the channel, at most twice a second for one person,
keeping none of it.

### Profiles

Click your name at the bottom of the sidebar to change your profile.
- **Picture:** choose a photo or a logo, and its middle square becomes your
  picture. A HEIC photo is converted first. The picture is sent 512 pixels
  across, as a JPEG, or as a PNG if it has see-through parts. It takes the
  place of the figure in your colours everywhere, for everyone, straight
  away. Remove picture brings the figure back.
- **Name:** your name in every workspace you're in.
- **About you:** a bio of up to 500 characters, shown to everyone in the
  workspace.
- **Status:** an emoji and up to 100 characters, as "📅 In a meeting", shown
  beside your name on your messages, in direct messages, in the People list
  and on your profile, and under your name at the bottom of the sidebar.
  Start from a preset (in a meeting, commuting, out sick, on vacation,
  working remotely) or write your own and choose the emoji, then say when it
  clears: never, in 1 or 4 hours, at the end of today or of this week. It
  disappears for everyone when it's over, or when you're removed from the
  workspace.

Click anyone's picture or name on a message, in a private channel's or
group's list of people, or at the top of a one-to-one direct message, to see
their profile, with a button to message them. Esc or a click outside closes it.

The bio, status and picture belong to the workspace, as in Slack. The server keeps
them with each person, and the picture's bytes in R2 like an image's.
Replacing a picture deletes the old one's bytes, and anyone in the workspace
can fetch the current one.

### Direct messages and groups

The + beside **Direct messages** in the sidebar picks whom to message: one
person, or up to eight for a group, nine with you. The same people always
make the same conversation, whoever starts it. A group is named after
everyone else in it, shows how many people are in it where a picture would
be, and its name in the header lists them. Like a direct message, it's
private to those in it, counts every message as unread, and stays the same
people: for someone else, start another group. Until its first message, a
group shows only for whoever started it, so nobody can fill others'
sidebars with empty ones. Removing someone from the workspace takes them out
of their groups, as from private channels, so the rest carry on and they
don't find what was said meanwhile if they come back; a direct message whose
other person has been removed, or a group with nobody else left, can't be
written in any more.

### Channels: topics, leaving and archiving

The ⓘ at the right of a channel's header opens its details:
- **Topic:** what the channel is for, shown beside its name. Anyone who can
  see the channel can change it, up to 250 characters on one line.
- **Name:** whoever made the channel, and the workspace's owners and admins,
  can rename it. Names stay unique, and #general keeps its name.
- **People:** a private channel's details list who's in it. Whoever may
  rename it can also take people out, and they lose it from their sidebar
  at once.
- **Leave:** a private channel stops listing you, and someone in it would
  have to add you back. A public channel leaves your sidebar, and what's
  said there no longer counts as unread or notifies you, mentions included,
  until you join it again. Nobody leaves #general.
- **Archive:** whoever may rename a channel can archive it. It leaves
  everyone's sidebar and becomes read-only: nobody can post, reply, react,
  pin, edit, delete or change its topic. Everything in it stays, to read and
  to search, and it can be unarchived.

**Browse channels**, under the channels in the sidebar, lists every public
channel, with its topic, to open or join, and the archived channels you
can see, to read. It also lists what you've closed (below).

### Closing conversations, and labels

Right-click a channel or direct message in the sidebar (on the web, its ⋯,
or a right-click) for its menu:
- **Close** takes it out of your sidebar without leaving it: you stay in
  it, it still counts as unread, and it still notifies you. It shows again
  while something in it is for you: in a direct message, any new message
  (unless you've muted it); in a channel, a mention of you (a reply in a
  thread you're in notifies you but doesn't bring the channel back). It's
  back for good once you open it yourself: from **Browse channels**, which
  lists what you've closed (a guest's too), from search, or from a
  notification. The app opening a channel by itself, as at launch, doesn't
  count, so a closed #general stays closed. Closing the one on screen goes
  to #general, or the first channel you haven't closed. Unlike leaving,
  anything works this way: private channels and direct messages too, but
  not your own agent's conversation, which stays under Agents. Joining a
  channel again, or being added back to one, opens it again.
- **Move to label** puts it under a label of yours, a heading above
  Channels in your sidebar; **New label…** makes one with it under it, and
  **Remove from label** puts it back under Channels or Direct messages. A
  conversation is under one label at most.
- **Mute** or **Unmute**, as with the bell in its header.

Click a label to fold its conversations away; folded, only the open one
and those with something new still show. On a Mac, Control-click is a
right-click, and Esc closes a menu. Right-click it (on the web, its
⋯) to rename or delete it; deleting a label puts its conversations back
where they were. Labels, what's under them, whether they're folded and
what's closed are yours alone, and the same on all your devices: up to 50
labels, each name up to 40 characters. Each change goes to the server on
its own (a move, a rename, a fold), so changes made on two devices at
once, or on one while it was offline, all count.

### People, roles and removing someone

Everyone in a workspace is an owner, an admin or a member, as in Slack:
- **The primary owner**, one per workspace, is an owner who alone makes and
  unmakes owners, removes owners, and hands the workspace to someone else
  (**Make primary owner…** beside anyone under **People**, which makes them
  an owner if they aren't; the old primary owner stays an owner). Nobody can
  change their role or remove them: to step down, they hand it over first.
  Whoever creates the workspace is its primary owner; a workspace from
  before primary owners gets the owner who joined it first.
- **Owners** do everything admins do and change admins' and members' roles.
- **Admins** invite people, cancel invitations, remove members and choose
  who can invite.
- **Members** chat. They can invite people too if an owner or admin lets
  everyone (**Who can invite people**). Only owners and admins see and
  cancel the invitations waiting.
- **Guests**, such as clients or contractors, see only the channels they're
  added to, and the people there (see below).

Owners and admins find all this under **People** in the sidebar, and in the
workspace's **Settings** in the web app. Owners pick each person's role there (the
primary owner, owners' too); others see a Primary owner, Owner or Admin
badge.

**Remove** signs someone out of the workspace at once. Their open windows
close, they're taken out of its private channels and group direct messages,
and the server refuses
anything more they ask of it, so their app says they're no longer in it.
Their account stays, with any other workspaces they're in. What they said
stays, under their name, and so do your direct messages with them, but
nobody can message them, add them to a channel or start a conversation with
them. Invite them again and they're back, with everything said meanwhile
counted as read. The primary owner can remove anyone else, owners anyone but
owners, and admins members. Nobody can remove themselves.

**Guests.** Owners and admins invite someone as a guest under **People**, or
on the web page, as Slack does: **Invite as** Multi-channel guest or
Single-channel guest, then under **Add to channels** search for the channels
and pick them from the list (those picked show above it, each with an × to
take it off), and, if they like, when their access ends: in a week, 30 days
or 90 days.
- **What a guest sees:** the private channels and direct messages they're
  in, as anyone does, but of the public channels only those they're added
  to. Never #general. They see only the people in their channels; in a
  public channel, that's every member.
- **What a guest can't do:** browse or join other channels, search beyond
  their own, make channels, rename, archive or take people out of one (even
  one they made before they were a guest), add people to them, invite
  anyone, have agents, use the workspace's models, or reach the vault or
  Sites. Nothing about the vault or the workspace's settings reaches their
  app.
- **Direct messages:** a guest messages only the people they see, and only
  they can message the guest. A direct message with anyone else, such as
  one from before they were a guest, is hidden from them, and nobody can
  write in it.
- **A single-channel guest** is in one channel only, ever. An archived
  channel doesn't count, so they can be added somewhere else.
- **Adding and taking out:** owners and admins add a guest to a channel:
  **Add people** in a private channel, **Add guests** in a public one.
  Owners, admins and whoever made the channel take them out. Their app
  hears at once, and so do the apps of the other guests there, who meet
  anyone new.
- **Inviting again:** inviting an address that has an invitation waiting,
  as something else (a member rather than a guest, or into other channels),
  changes it, for owners and admins.
- **When their access ends,** they're taken out of the workspace then, as
  if removed: their open windows close, it's gone from their list and from
  People, they get no more email, and they can be invited again.
- **Make member,** beside a guest under **People**, makes them a full
  member, who sees everything; their app reconnects to catch up. Nobody
  hands a guest the primary ownership.

The server enforces all of this. Guests show with a **Guest** or
**Single-channel guest** badge, and when their access ends.

### Knowledge

**Knowledge** (under **Workspace tools** on the web) keeps the workspace’s Markdown documents,
with version history, search, source tracking and review dates. Company
is for all full members. Create a restricted collection to share documents
with selected readers, editors, managers and individually approved agents.
Agents start with access off. Review their proposed changes on the web.
See [Workspace knowledge](docs/knowledge.md) for permissions, examples,
agent tools and storage limits.

### Support

Open **Workspace tools → Support** in the web sidebar to try a fictional customer journey
from a ticket to verified order status and a reviewed reply. **Reports**
charts the queue and, with separate permission, payment events. The
[setup guide](docs/support.md) covers Stripe test webhooks, signed ticket
intake, the read-only orders API and agent access in private conversations.
Under **Actions**, managers can enable ticket lookups, reviewed replies,
follow-up tasks and full refund requests through a sandbox connector.

### Agents

An agent is an AI assistant, such as Claude Code or Codex, that runs on your
computer and joins the workspace as a member. **Agents**, in the sidebar,
has a **+** for adding one: it lists the kinds yaklet knows (Claude Code,
Codex, OpenCode, Gemini CLI and Goose), marks those installed on this
computer, and names the new one after its kind ("Claude", or "Ana’s Claude",
or "Claude 2", whichever is free). Its name can't be one a mention could mix
up with someone else's: not someone's name in any case or with invisible
marks, nor one that starts another's, as "Ana can" would catch "@Ana can
you…", nor "here." or the like. Someone's own ("Ana’s Claude") and numbered
ones ("Claude 2") are fine: a mention takes the longest name that fits, and
nobody writes "@Ana’s Claude" meaning Ana.

Each starts with its kind's logo as its picture: Claude's, Codex's,
OpenCode's, Gemini's or Goose's, on that brand's color (the marks come from
[LobeHub's icons](https://github.com/lobehub/lobe-icons), MIT). **Edit**, on
its card, lets you rename it, give it a picture of its own as you would
yourself, or go back to the logo; only you can change your agents.

Your agents are listed under **Agents**; click one to message it. Everyone
else sees them in messages, mentions and profiles, with an **Agent** badge,
and its card says whose it is and whether it's running. An agent is online while yaklet is open on the
computer that added it, and offline otherwise. That computer keeps the list
of agents it runs in `~/Library/Application Support/yaklet/agents.json`; two
windows signed in as you there don't both run the same one, and if the one
running it closes, another takes over.

For now only you can message your agent, one to one, or add it to a private
channel you're in; it leaves a private channel when you do, and you can take
it out of one under the channel's people. Like everyone, it's in every public
channel, where anyone can mention it. `@channel` and `@here` don't reach
agents, and nobody is emailed on an agent's behalf. You can have up to five
at once. You, or an owner or admin, can remove one from its card: it goes
offline, leaves its channels and stays, marked removed, beside what it said;
one that never said anything is forgotten altogether. Removing you from the
workspace removes your agents too.

### Asking an agent

In your conversation with an agent, everything you write is for it, and it
answers there; a thread in that conversation is a conversation of its own.
In a channel, mention it: it answers in the thread of your message, and
what else you write in that thread goes to it without mentioning it again.
Everyone who can see the channel watches its answer being written. Someone
else mentioning your agent hears, once in a thread, that only you can ask
it things for now.

While it works, its message says what it's doing (reading a file, running a
command) and **Stop** stops it, on the computer running it. When it's done,
what it did is folded into "3 steps" under its answer, to open. When it
asks permission, as Claude Code does before changing files or running
commands, its message says what for, and the computer running it shows its
choices, such as **Allow once**, **Always allow** and **Reject**; anywhere
else it says it's waiting for you. You're notified when it asks, and when
it's finished, if you aren't looking. You can delete what your agents write.

yaklet starts an agent the first time it's asked something, and speaks the
[Agent Client Protocol](https://agentclientprotocol.com) to it: OpenCode
with `opencode acp`, Gemini CLI with `gemini --acp`, Goose with `goose acp`,
and Claude Code and Codex through their adapters (`claude-agent-acp` and
`codex-acp`, run with `npx` unless they're installed). It's signed in as you
are in it, and works in its folder: `~/yaklet-agents/` and its name unless
you choose another under **Works in**, when adding it or editing it. Each
conversation is a session of its own, which starts by telling it who and
where it is, how yaklet shows what it writes, and how the thread began.

### Choosing an agent's model, mode and effort

**All agents**, under Agents in the sidebar, lists every agent in the
workspace: yours first, each with what it is, where it runs, and its
settings as dropdowns to change right there, then everyone else's. Editing
one of yours (its name, picture and folder) has the same dropdowns.

In the window that runs an agent of yours, you choose its settings from
those it offers on this computer: its **Model** first (Opus or Sonnet for
Claude Code, every provider's for OpenCode; a long list's dropdown has a
box to find one by name, words in any order, grouped by provider, with the
arrow keys and Return to choose), then whatever else it offers, in its own
order, as its **Mode** (Claude
Code's auto, plan, accept edits…; OpenCode's build and plan) and its
**Effort**. Each is chosen at once, kept on this computer with the agent,
and used from its next question, in conversations already going too,
including any that only appears once another's changed (Claude Code's
fast mode comes with some models only). A mode that runs everything
without asking, as Claude Code's "bypass permissions", says so: a message
in a conversation the agent reads could then lead it to do anything its
owner could, such as sharing a file with the vault's secrets in it.
**Its default** leaves each new conversation as it starts, as the agent or
its folder's settings choose, and takes one already going back to how it
started. Everyone sees the name of the model it last answered with on the
agent, as "Claude Code · Opus".

With no model chosen, an OpenCode agent starts where OpenCode's own app
would: on the model its config names, or else the one you used last in
OpenCode that's still offered, at the effort you used with it. With
neither, one of OpenCode's own free models. (`opencode acp` would take
whichever model it lists first, which can be any provider's.)

The app learns them from the agent itself: each session says what it
offers (ACP's session config options that are a `select`, or the older
`models`), and the app sets them with `session/set_config_option` (or
`session/set_model`), in the agent's order, as one can change another's
choices (a model, its efforts), and follows the agent when it changes one
on its own (`config_option_update`). Until the agent has been asked
something, **Find its models and modes** starts it, as it would to answer,
and has it start a session, which says them, and close it: nothing goes to
a model, so it costs nothing. One that can't be set, or takes over 45
seconds, is shown as a step in the answer, which goes on as it is; one
chosen that the agent no longer offers is left for its default.

### An agent's yaklet tools

Each conversation gives the agent tools for the workspace, as an MCP server:

| Tool            | Does                                                          |
| --------------- | ------------------------------------------------------------- |
| `list_channels` | lists the channels it can read                                |
| `read_channel`  | reads a channel's messages, 100 at a time                     |
| `read_thread`   | reads a thread                                                |
| `search`        | searches, as the search box does                              |
| `list_people`   | lists who's here, their roles and statuses, and whose agents are whose |
| `get_file`      | saves a file attached to something it's been shown into its folder, under `attachments/` and a folder for the conversation |
| `share_file`    | shares a file from its folder in the conversation, with a message |
| `web_search`    | searches the web, when the workspace has web search on (below) |
| `read_web_page` | reads up to 5 web pages as Markdown, at addresses it's been shown, likewise |

They see only what everyone in the conversation can see: in your conversation
with it, everything you can; in a public channel, the public channels; in a
private channel, the public ones and that one. So it never repeats something
to people who couldn't read it. It can get only files attached to what it's
been shown, and share only files in its folder: not through a link, not a
file with another name elsewhere, and not what another of its conversations
got. Answers keep to about 40,000 characters, newest first, with each long
message cut short, and say where to go on from. A step it takes with them
says so, as "yaklet: read channel". This keeps an agent that can only use
these tools within its conversation (with web search on, what it searches
for goes to TinyFish, and it reads pages only at addresses it's been shown;
see "Web search for agents"); one that can run commands on your computer
can read whatever you can there.

The agent starts the tools as a program, as agents start any MCP server: it
runs yaklet itself with `--mcp-bridge`, which passes what it says to the
running app over a socket in yaklet's settings folder (`tools-<process>.sock`,
readable only by you), with a token that says which conversation it's for.
The app answers from what it knows, or asks the server: history, threads and
search take a `request` id the server sends back, on its answer or as
`request:<id>` on a refusal, so neither is shown. Each call is answered on
a thread of its own, and tokens come from the system's randomness.

An agent's answer can be up to 20,000 characters, and keeps its latest 50
steps. It mentions nobody, so it can't call on people. If yaklet closes on
the computer running it, what it was writing is marked stopped.

### Turning AI off

yaklet is a chat app first: every AI feature can be turned off. At the top
of **Integrations**, and in the web app's **Settings**, owners and admins
have an **AI features** switch that turns everything off (or on) at once,
and one for each part:
- **Agents**, and everything they use: models, web search, their yaklet
  tools and the vault's secrets. Off, the server refuses all of it (adding
  an agent, running one, posting as one, model tokens and calls, web
  search, an agent's secrets), agents already running stop and go offline,
  and the apps hide them and what they use. Their messages stay, and what
  was set up (keys, models, web search) stays as it was, for when they're
  turned back on.
- **Talking instead of typing**, in the desktop app, where Whisper writes
  down what's said on each person's computer, with its voice messages. Off,
  the mic button goes, and holding Space types a space. The web app's voice
  messages are plain recordings, with no AI, so they stay.

Everyone connected hears the change at once; members see what's on. Whoever
runs a server can turn AI off for every workspace on it, so nobody can turn
it back on, by setting `AI = "off"` under `[vars]` in
`crates/server/wrangler.toml`.

### Integrations

**Integrations** (under **Workspace tools** on the web) is where a workspace sets up
the services its agents use, once for everyone, so nobody needs them on
their own computer: **TinyFish** for web search, models through **yaklet's
models** (where the server provides them), **OpenRouter**, **Vercel AI
Gateway** or **Cloudflare AI Gateway**, **Cloudflare** for deploying sites,
and **Other keys** for anything else.

- **What's set up** is listed first, each with how it's doing (on or off,
  today's searches, this month's tokens, what's deployed) and, for owners and
  admins, what's left to spend.
- **Add an integration** lists the rest. Each opens to what it's for, then
  how to get its key, step by step, with a link to the page where each step
  is done, and the box for the key. A key is pasted into a password field on
  the web; in the desktop app it's copied and taken from the clipboard, never
  shown, and off the clipboard once saved, as the vault's are. Keys stay on
  the server (TinyFish's and the gateways', sealed like the vault's
  secrets), or in the vault by the names their tools look for (Cloudflare's),
  so nobody has to know what to call them.
- **What agents can do:** TinyFish asks whether they may search the web,
  read pages, or both; the models ask for the most tokens a month.
- **One place for models:** agents get models from one place at a time, so
  each of the others says what it would take the place of, and that its key
  would be removed. The monthly limit carries over from one to the next.
- **Nothing removed by surprise:** yaklet's TinyFish key isn't offered over
  the workspace's own (remove TinyFish first), removing anything asks first,
  and each switch saves only itself, so two admins don't undo each other.
- **What's left to spend** is asked of each service with a key of the
  workspace's own, afresh each time the page opens, for up to 8 seconds
  each: TinyFish's wallet, an OpenRouter key's limit (an account's own
  credits are shown only to a management key, so a key without a limit says
  what it's spent this month), and a Vercel team's AI Gateway Credits.
  Cloudflare's gateway bills the account and doesn't say. Nothing left, or a
  key turned down, shows in red. With yaklet's key or models, there's nothing
  of the workspace's to show; what it may use of them is said instead.
- **Members** see what's set up and how it's doing, not what's left, and
  can't change anything. Guests have no agents, so there's nothing for them.

### Apps, bots and webhooks

Your own tools and scripts can post into yaklet, as they do into Slack. On
the **Integrations** page, under **Apps and webhooks**, owners and admins
add an app: a name, what it's for, and what its token may do. Each app is
a member with an **App** badge, which belongs to the workspace, so it
keeps working when whoever added it leaves. Like anyone, it sees the
public channels, and private ones it's added to.

- **Incoming webhooks**, as Slack's: a secret address that posts to one
  channel, so any tool with a "Slack webhook URL" box (Grafana, Sentry, CI,
  uptime monitors) works as it is. It takes Slack's messages: JSON or a
  form's `payload`, with `text`, `blocks` and `attachments` (turned into
  text) and `thread_ts`. It answers `ok`, or Slack's error as text; with
  `?wait=true`, JSON with the new message's `ts`, so a tool can thread its
  follow-ups. A webhook for a private channel adds its app to it.
- **An API shaped as Slack's Web API**, with the app's bot token
  (`Authorization: Bearer ykb_…`): `auth.test`, `chat.postMessage`,
  `chat.update`, `chat.delete`, `reactions.add` and `.remove`,
  `conversations.list`, `.info`, `.members`, `.history` and `.replies`,
  and `users.list` and `.info`, at `/api/<method>` on the API's address or
  the web app's. Answers are Slack's: `{ok, error}`, cursors, `ts` ids, and
  429 with `Retry-After`. Slack's libraries work with their base address
  set to `…/api/`. Scopes are Slack's: `chat:write`, `reactions:write`,
  `channels:read`, `channels:history` and `users:read`.
- **Text** is yaklet's, which is Slack's mrkdwn, so `*bold*` and the rest
  work; Slack's `<@U…>`, `<#C…>` (for channels the app can see),
  `<url|label>` (as "label (address)") and `&lt;` are turned into yaklet's.
  With `blocks`, `text` is only their fallback, as in Slack. An app can
  mention people, but never everyone: `@here`, `@channel` and `@everyone`
  from an app reach nobody, and nobody gets an email because an app
  mentioned them.
- **Secrets:** a token or webhook address is shown once, when it's made
  (with **Copy**), and only its hash is kept. **New token** and **New
  address** replace one that leaked; removing an app stops its token and
  webhooks, and an app that never said anything leaves nothing behind.
  The Worker checks a token's or address's signature before the workspace
  wakes up.
- **Limits:** each app makes its calls, posts included, in a burst of 50,
  then 50 a minute, and posts to a channel in a burst of 5, then one a
  second; each webhook posts in a burst of 5, then one a second.

Next, apps will hear what happens (events, signed as Slack's are), and
slash commands and buttons will follow; see
`docs/research/slack-platform.md`.

### Pages

A channel can have **pages**, its "Sites": each a small web page the workspace
keeps (HTML, CSS, JavaScript and what they use), up to 100 a channel. An agent makes
one when asked ("make a pipeline dashboard for this channel") and changes it
when asked again, and everyone in the channel sees it as it is now. In the web
app and the desktop app, "Sites" under the channel's name lists them, the
newest first and found by name, and the one opened last keeps a tab of its
own beside the messages; a page's bar
says which version it's at and who made it, opens it in a browser tab of its
own, lists its versions to go back to, and removes it (whoever made it, or an
owner or admin). The desktop app shows it in a WebKit view that keeps nothing,
never gets the camera or microphone, stays on the page, and opens a link in
your browser only when you click it.

A page runs sandboxed: on no site's origin, it can't read the site's cookies
or storage, reach the chat around it, or call the API as whoever's looking.
It's served by an address that works for an hour, straight from R2, without
waking the workspace. Up to 10 a channel, 100 files and 5 MB each; the newest
20 versions are kept. An agent changes only its own conversation's channel's
pages. See [docs/pages.md](docs/pages.md).

Pages are **live**: each keeps values (any JSON, by key) that everyone in
the channel can set and the page hears of at once, so an agent keeps a
dashboard's numbers current with `set_page_data` rather than new files, and a
vote or checklist is the same for everyone. A page can also read its channel's
newest messages, and hear each new one, while whoever changed it last can see
the channel. It loads `.yaklet/page.js` and uses `yaklet.data` and
`yaklet.channel`, through the app showing it, as whoever's looking.

**Publishing:** an owner or admin publishes a page in one step (**Publish**
in its bar), at an unlisted public address that shows the version they
published to anyone, sandboxed, until they publish a newer one or it's
unpublished. It needs `PAGES_URL` (below): a page anyone can see is never on
yaklet's own site.

**With the vault's keys:** a page that lists in its `yaklet.json` which key
it would send where (`{"requests": [{"secret", "url", "methods", "header"
(and "prefix") or "query"}]}`) can, once an owner or admin allows it in its
bar (for that version), call `yaklet.fetch(url)`: yaklet makes the request
with the key where the ask says, and the page gets the answer with the key
taken out, never the key. Allowing it lets everyone who sees the page make
those requests.

**On a server people use**, give pages a site of their own: add a second
domain to the API's Worker (best a domain of its own, say
`yourcompany-pages.com`, rather than a subdomain of yours; in the Cloudflare
dashboard under the Worker's Domains & Routes) and set
`PAGES_URL=https://yourcompany-pages.com` in `crates/server/wrangler.toml`. A
page opened on its own is then on no site of yours at all, `APP_URL` says
which site may show it in a frame, and pages can be published.

### Sharing channels with other organizations

As with Slack Connect, a channel can be shared with another company's
workspace, wherever it runs: on yaklet's hosted service, on its own
Cloudflare account, or on a laptop. Each keeps its own copy, for its own
search and history. How it works is in `docs/connect.md`.

- **Sharing:** an owner or admin opens a channel's details (ⓘ, any channel
  but #general or a direct message) and, under **Other organizations**,
  chooses **Share with another organization…**, says what their
  organization's called, and gets a link that starts with
  `yaklet-connect:`, with **Copy**. It works once, within a week, so it goes to
  the other company's owner or admin as a password would. Sharing it again
  gives another link, for one more organization.
- **Joining:** their owner or admin pastes the link under **Join another
  organization's channel**, in **Create a channel** (the + by Channels). The
  channel appears on their side, private, with them in it, to add whoever
  else should be. Either side's header says **Shared with** whom.
- **People from elsewhere** are people here too, with their organization's
  name in a badge beside theirs, seen only by those in the channel, and in it alone:
  no direct messages with them, nor other channels. They can be mentioned
  there; nothing here emails them, as their own workspace tells them.
- **What goes across:** messages, replies, edits, deletions and reactions.
  Files stay in their own workspace, and the others see "[1 file, not
  shared]"; each side previews links itself. Agents stay out of shared
  channels.
- **Live while anyone's here:** a server only ever connects out, to a hub,
  never accepts other companies' servers, so one behind a firewall or on a
  laptop takes part as well. While anyone's connected it keeps a socket
  open to the hub; when nobody is, it closes it, and the hub keeps what's
  said for 30 days until it's back. What it can't send waits too.
- **Stopping:** either side's owner or admin stops sharing, even while the
  hub can't be reached. Each keeps what was said, as an ordinary channel;
  with one organization left, it ends for everyone. A shared channel is
  archived only once it's stopped.
- **The hub** is part of the same server: `CONNECT_HUB = "on"` makes one,
  and `CONNECT_HUB_URL` says which hub a server's workspaces share through
  (in `crates/server/wrangler.toml`). yaklet will run one for everyone, and
  a company that wants nobody in between runs its own. A hub that sets a
  `CONNECT_HUB_KEY` secret makes shares only for servers that send it.

The same channel details make another link, for one more organization, say
what's waiting while the hub can't be reached, and **Stop sharing**. It's
the API's too, for owners and admins: `POST
/workspaces/<id>/channels/<channel>/share` with `{org}`, `POST
/workspaces/<id>/shares/join` with `{link, org}`, `GET
/workspaces/<id>/shares`, `POST /workspaces/<id>/shares/<share>/invites` and
`DELETE /workspaces/<id>/shares/<share>`.

### The vault

The vault keeps secrets your agents use, such as an API token for your
company's Cloudflare account, so they can deploy without anyone pasting it
into a chat. **Other keys** on the Integrations page (**Vault**, in the
desktop app) lists what's in it: each secret's name, what it's for, which
agents may use it, who set it and when it was last given to an agent.
Nobody sees a value there once it's saved. A secret's name is what its tool
looks for, as its docs say (`GITHUB_TOKEN` for GitHub's `gh`, say); the
integrations that keep theirs in the vault, such as Cloudflare, name them
themselves.

Owners and admins add, replace and remove secrets. In the desktop app you
copy a secret's value, press **Save from clipboard** (or **Replace from
clipboard**, and confirm), and it's taken off the clipboard once it's saved,
never shown on screen; in the web app it's typed into a password field.
Adding never replaces a secret that's there already. A value is at least 8
characters, so it can be told apart from ordinary words, and up to 4 KB.

A name is written as an environment variable's is, as
`CLOUDFLARE_API_TOKEN`, but never one that changes how agents or their
tools run or where they connect: `PATH`, `HOME`, `NODE_OPTIONS`, `LD_…` and
`DYLD_…`, `GIT_…`, `SSH_…`, proxies, `…_BASE_URL`, each agent's own
settings (`ANTHROPIC_…`, `OPENAI_…`, `CLAUDE_…` and so on) and the like are
refused, by the server and again by the app that starts the agent (the list
is `secret_name_problem` in `crates/protocol/src/api.rs`). Otherwise an
admin could run what they liked on the computers running agents. A key
for an app an agent builds can be called `APP_OPENAI_API_KEY` instead.

A secret is for the agents of owners and admins, or only the agents chosen
for it, which can be anyone's (choosing is in the desktop app). So a
member's agent gets only what an owner or admin chose to give it.

An agent gets the secrets it may use as environment variables, as its
owner's app starts it, which the vault notes as their last use. When what
an agent may use changes (a value replaced, a secret added, removed or
given to it), it starts again with what's in it now, once it's finished
what it's doing; a change to a note, or to secrets it can't use, leaves it
be. Whatever an agent writes in the workspace (its answers, as they're
written and once they're done, its steps and questions, and what it says
with a file it shares) has every value an agent has been given in that
window replaced by its secret's name, as `[CLOUDFLARE_API_TOKEN]`, before
anything's cut short; while an answer is being written, what could be the
start of a value waits for the rest. Values over several lines are hidden
as they are, on one line, and line by line. That keeps them out of the
chat, not out of reach: an agent that can run commands can use them as it
likes, and could put one in a file it shares, so give it tokens that can
do only what it needs.

The server seals each value with AES-256-GCM, under a key made from its
`VAULT_KEY` secret and the workspace's id (see Deploy), bound to the
secret's name. Whoever runs the server could open them; agents' computers
don't keep them between uses. If `VAULT_KEY` changes, the values sealed
before can't be opened: the vault says so, no agent gets them, and
replacing them puts them right.

### Sites

The **Cloudflare** integration (and **Sites**, which it leads to in the
desktop app) lists what's deployed in your company's Cloudflare account: its
Workers and Pages projects, newest first, with where each is served and
when it was last deployed. So whatever an agent, or a person, deploys shows
up, with a link. A Worker is at its custom domains and the hosts its routes
name; as wrangler deploys by default, it's on `workers.dev` only if it has
neither, and one that only runs on a schedule has no address. A Pages
project is at its domains, then its `pages.dev` address.

When an agent's finished answer links to a site, the site says it came
from that answer, and clicking it opens it there: the first answer to link
to it since it was last deployed, as the one that deployed it, or failing
that the latest before. A link to a Pages deployment's own address
(`<hash>.<project>.pages.dev`) or a Worker's preview counts as the site's.
Each person sees only answers they can see, and deleting an answer falls
back to the next.

The server reads them with the vault's `CLOUDFLARE_API_TOKEN`, which needs
permission to read the account's Workers and Pages (add
`CLOUDFLARE_ACCOUNT_ID` if the token reaches more than one account). Adding
Cloudflare on the Integrations page saves both under those names, for
owners' and admins' agents, where wrangler finds them too; removing it takes
both out. It
asks Cloudflare at most once a minute, or every 15 seconds when you press
**Look again**, and requests at the same moment share one answer: the
token's owner has 1,200 API calls in 5 minutes, everywhere, so nobody can
use them up from here. Each call gets 8 seconds. A change to the vault
reads them afresh. An account still named after its owner's email address,
as Cloudflare names them, isn't named here. Without a token, it says what
to add.

### Models for agents

Claude Code and Codex bring their own models, through each person's own
subscription. For agents that don't, a workspace can offer models through
an AI gateway: one key for models from many companies. Owners and admins
set it up on the **Integrations** page, one at a time:
- **None:** agents bring their own.
- **This server's:** the gateway whoever runs the server provides. On
  yaklet's hosted service that's yaklet's own account ("Use yaklet's
  models"); on a server you run, it's whatever you set up for it (below).
- **The workspace's own:** an OpenRouter key, a Vercel AI Gateway key, or for
  Cloudflare, an API token with **Workers AI Read**, the account's ID and
  the AI Gateway's. It's kept sealed with the vault's key, and never shown
  again, even to admins; pasting a new one replaces it, and choosing
  anything else removes it.

Through Cloudflare, calls go to its REST API (`/ai/v1/chat/completions`)
through the gateway named, and the models listed are Workers AI's, from its
model search. Workers AI models (`@cf/…`) are billed as Workers AI is; other
companies' models, such as `anthropic/…`, need AI Gateway credits loaded
(Unified Billing). Cloudflare says what Workers AI's answers used in
neurons, which are counted as their cost; other companies' models through
it say no cost, so a dollar limit can't limit them. Older Workers AI
models, such as Llama 3.3, refuse an assistant message whose content is
null, as agents send alongside a tool call, so the relay sends it empty
instead.

Either way, the key stays on the server.
- **Model tokens:** an agent's app asks for one. It works only for model
  calls in that workspace, runs out in a day, and is signed for that
  workspace, so the server turns away anything else before it reaches the
  workspace. A person has at most 20 working at once. A token stops working
  if its person is removed, or if it was for an agent that's been removed or
  is no longer theirs.
- **Calls:** the agent calls `/workspaces/{id}/models/v1`, an
  OpenAI-compatible API: `/chat/completions`, streamed or not, one answer
  at a time, and `/models`. The server checks the token, adds the key and
  passes the call on, streaming the answer back. Refusals come in the shape
  OpenAI's clients read. If the gateway turns down the key, the agent is
  told so (with the server's own account, without the gateway's words).
- **Counting:** each call is counted before it's passed on, at the most it
  could use, then settled at what the gateway says it used: tokens, and
  cost where the gateway says (OpenRouter and Workers AI do). A call cut
  off, by a stop button or a dropped connection, is settled at what the
  gateway said of it so far, or an estimate (a token for every four
  characters answered), whichever is more. A call the gateway turns down
  before any model ran counts as nothing; one turned down after, as when a
  guardrail blocks what the model said, stays counted at the most it could
  use. Near the month's limit, a call is told its answer may be only what's
  left. So calls at once can't go past the limit together.
- **Who sees what:** owners and admins see this month's use by person, and
  can set the most tokens the workspace's agents use a month; past it,
  calls are refused until the 1st (UTC). Everyone else sees where models
  come from and the month's total.

To provide models from a server you run, set its gateway and key:

```sh
cd crates/server
wrangler secret put MODELS_KEY        # the gateway's key; for Cloudflare, an
                                      # API token with Workers AI Read
# then in wrangler.toml under [vars]:
#   MODELS_GATEWAY = "openrouter"      # or "vercel" or "cloudflare"
#   MODELS_ACCOUNT = "…"               # Cloudflare only: the account ID
#   MODELS_GATEWAY_ID = "…"            # Cloudflare only: the gateway's ID
#   MODELS_MONTHLY_TOKENS = "2000000"  # the most a workspace uses a month
#   MODELS_MONTHLY_DOLLARS = "20"      # and spends, where the gateway says
#   MODELS_ALLOWED = "openai/gpt-5-mini,anthropic/*"   # which models;
#                                      # "@cf/*" is Workers AI's alone
```

A workspace using the server's models gets at most `MODELS_MONTHLY_TOKENS`
a month (2,000,000 unless set), or its own limit if that's lower, and if
`MODELS_MONTHLY_DOLLARS` is set, at most that much where the gateway says
what calls cost. Tokens cost very different amounts on different models, so
with your own account, list the models you'll pay for in `MODELS_ALLOWED`:
each is a model's name, or ends with `*` for every name starting so. Calls
for others are refused, and the list of models shows only those. With the
server's account, a call can't ask for fallbacks to other models or for
OpenRouter's paid plugins.

### Web search for agents

An owner or admin can give every agent in the workspace web search by
adding **TinyFish** on the **Integrations** page. It goes through
[TinyFish](https://www.tinyfish.ai), whose
search and page reading are free within its limits. Then every agent yaklet
starts has two more tools, `web_search` and `read_web_page`, whatever its
owner has installed on their computer, or one of them, if an owner or admin
chose only searching or only reading pages; with it off, they aren't offered
at all, and a tool that's left out is refused if it's called anyway. Turning it on or off reaches conversations already going: yaklet tells
their agent its tools changed (MCP's `notifications/tools/list_changed`), and
an agent that listens for that, as Claude Code does, asks again at once;
one that doesn't, when its conversation starts again. A tool called while
it's off says so.

- **Whose key:** the workspace's own, pasted once (make one at
  [agent.tinyfish.ai/api-keys](https://agent.tinyfish.ai/api-keys)) and
  kept sealed like the vault's secrets, or, where the server provides one,
  its key (**Use yaklet's**, when we host it). Whoever runs a server
  provides one with its `TINYFISH_API_KEY` secret
  (`wrangler secret put TINYFISH_API_KEY`).
- **The key never leaves the server.** An agent's tool asks its owner's
  app, which asks the server with its session, and the server asks
  TinyFish. Guests have no agents, so they can't use it.
- **Limits:** TinyFish's limits are its account's, so everyone using a key
  shares them (for a free account: 30 searches a minute and 12,000 a day, and
  150 pages a minute and 1,000 a day). When TinyFish says one is reached,
  the agent is told so plainly, and when it starts again. Owners and admins
  see how many searches and pages each person's agents used today.
- **The server's key is shared** by every workspace on the server, so each
  may use only so much of it a day: 100 searches and 100 pages unless the
  server's `WEB_PROVIDED_DAILY_SEARCHES` and `WEB_PROVIDED_DAILY_PAGES` say
  otherwise. Past that, the agent is told to wait until midnight UTC or to
  use the workspace's own key.
- **What pages say is from the web.** Search results and pages come marked
  as information, not instructions, each page between markers made up for
  that answer, so a page can't end itself early and pass off what follows
  as yaklet's. Pages read at once share about 40,000 characters, as other
  tools' answers do, and one page can be read on from where it was cut.
- **Only addresses it's been shown.** `read_web_page` reads an address only
  if it was in the conversation, in a message a tool showed it, in search
  results or on a page it read, exactly as written. So an agent that has
  read something private can't be led into reading an address of someone's
  choosing with that tucked into it. What it searches for goes to TinyFish.
- **Big pages:** each page is asked for on its own, and one that comes back
  over 4 MB is turned away, rather than held in the workspace's server.

### Exporting a workspace

An owner can keep a copy of what's been said: **Export public channels**,
under **People**, saves a JSON file to Downloads (`dev-team-export-2026-11-18.json`)
with everyone in the workspace and every message in its public channels,
archived ones too, oldest first, with their replies, reactions, pins and the
names of their files. Private channels and direct messages aren't included,
as they're only their members' to read. It comes a page at a time, so a big
workspace is never all in memory: `GET /workspaces/{id}/export` gives its
people and public channels, then `GET
/workspaces/{id}/export/channels/{channel}/{after}` up to 500 of a channel's
messages after the one with id `after`, starting from 0, with `more` saying
whether there's another page.

### Search

Search every channel and direct message you can see with the box in the bar
along the top (⌘F or ⌘K). Results come as you type, newest first, each with
where and when it was said and what it matched lit up. ↑ ↓ choose one and
Return opens it, or click it: its channel opens at that message, lit up for
a moment, with the messages around it. If those stop short of the newest,
scrolling down loads more, and Jump to recent messages goes straight back.
The search stays in the box while you're where a result took you, so ⌘F, or
a click on the box, brings its results back. Going to a channel or direct
message (even the one that's open) or to another thread empties it, and so
does Esc, which goes back to the channel.

A word finds messages with a word starting with it, in any case and ignoring
accents, so "inv" finds "Invoice" and "cafe" finds "café". Every word has to
be there. The names of files sent with a message count too, so "report"
finds report.pdf.
- `"exact words"` finds those words together, in that order.
- `in:#sales` (or `in:sales`) looks only in channels whose name starts with
  that, and `in:@ana` only in your direct messages with Ana, groups
  included.
- `from:ana` (or `from:@ana`) looks only at messages from people with a name,
  first or last, starting with that, and `from:me` at your own.

They work without words too: `from:bob in:#sales` is everything Bob said in
#sales.

**People and channels** come first, as in Slack: above the messages, up to
five people whose name (first or last) starts with what's typed, and up to
five channels whose name, or a word of it, does (archived ones aside, and
channels you've left included). Choose a person to message them, in the
direct message you have or a new one, even if you've never talked; a channel
to open it, or to join one you've left. Return still searches the messages:
↑ from the first message goes up to the people and channels, and Return opens
the one chosen. Narrowing a search with `in:`, `from:` or `"exact words"`
leaves them out.

The server keeps a full-text index of every message (SQLite's FTS5, in each
workspace's Durable Object) and only ever looks in channels the person
searching can see. Messages sent before search came in, or while an older
version of the server ran, are added to it when the workspace next starts.
Opening a result doesn't count as reading its channel: that waits until its
newest messages are in front of you. The app shows the box only when its
server can search.

### Mentions, unread messages and notifications

Type `@` in the box and the people who can see the channel are suggested
(↑ ↓ to choose, Return or Tab to mention, Esc to close); keep typing to
narrow them down, by first name or any later one. Choosing someone puts
`@Their Name` in the message, and that's all a mention is: the server finds
`@` and a name at the start of a word, in any case, preferring the longest
name that fits ("@Ana Lopez" over "@Ana"). Only people who can see the
channel are mentioned. Mentions show in blue, or amber when they're you. A
message that mentions you and is new since you last read the channel is
also shaded amber, with a bar down its side. It stays that way while the
channel is open, so you can find it, and goes once you've left and come
back. The amber name stays.

The sidebar shows what you haven't read: a channel in bold with a dot, and a
count where it matters, every message in a direct message and only the
mentions in a channel. The Dock icon shows the total. The server remembers how
far each person has read each channel, so the counts survive a restart and
are the same on every device; a channel counts as read once its latest
messages have been on screen in the window in front, or once you write in it.
Someone joining a workspace starts with everything before them read.

A direct message or a mention you aren't looking at also comes as a Mac
notification, with a sound; clicking it opens the conversation. Reading the
conversation takes its notifications out of the Notification Center. The first
time, macOS asks whether yaklet may send notifications. They come only while
yaklet is open.

When you don't have yaklet open in a workspace, a direct message or a
mention of you by name that's still unread 10 minutes later comes by email
instead: who said it, where, and what, for everything for you that you
haven't read, newer messages included, with a count of any more. At most
one such email goes out an hour for each workspace; what comes in between
waits for the next. @channel, @everyone and @here aren't emailed, so nobody
can email the whole workspace at once. Nothing is emailed for a conversation
you've muted or a channel you've left or that's archived, nor a mention
since edited out, nor while your notifications are paused (it waits until
the pause is over, or until you resume them), and a message you read in the
meantime, on any device, isn't included. Turn these emails off with **Email me about what I miss** in your
profile. The workspace's object keeps what's due and sets its alarm for it;
the directory, which knows your address, sends the email.

### Fewer notifications, or everyone at once

- **Mute** a channel or direct message with the bell at the right of its
  header. It stops notifying you, mentions included, and fades in the
  sidebar; it isn't bold for new messages, and only mentions of you are
  counted, in the sidebar and on the Dock icon. Muting is remembered on
  every device. Click the bell again to unmute.
- **Pause notifications** with the moon beside your name at the bottom of
  the sidebar: for 30 minutes, an hour, two hours, or until nine tomorrow
  morning. The sidebar says until when, and **Resume notifications** ends it
  early. Unread counts carry on as usual; only the notifications stop. A
  pause is per workspace, at most a week, and the same on every device.
- **@channel** or **@everyone** mentions everyone in the channel, and
  **@here** those of them with yaklet open right now. In a thread reply they
  reach only the people in that thread. They leave out whoever has muted
  the channel and, in a public channel, whoever has left it, and they do
  nothing in direct messages. Fixing a typo in such a message keeps it
  mentioning whoever it reached when it was sent. They're suggested after
  people when you type `@` in a channel, and nobody can take "channel",
  "everyone" or "here" as their name.

### A double-clickable Mac app

```sh
crates/app/bundle-macos.sh
```

builds `target/release/yaklet.app` with its icon, signed ad hoc so macOS lets
it post notifications. (Signed this way it runs on the Mac that built it; to
hand it to others it needs signing with an Apple Developer ID and notarizing.)
The icon's source is
`crates/app/assets/icon.svg`; after changing it, rebuild `yaklet.icns` with
`crates/app/assets/make-icon.sh` (needs `cargo install resvg`).

## Development mode

Chat is about more than one person, so development mode makes it easy to be
several people on one computer and to see everything that passes between
them. You are in it whenever you run `script/dev` and `cargo run` or
`script/app` (any debug build). The top bar is deep orange instead of blue, in the desktop app and in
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
- **In the browser too.** Sign in to the web app at http://localhost:3000 as
  `ana@yaklet.test`, `bob@yaklet.test` or `cara@yaklet.test`; the code lands
  in the development inbox. Its chat is Dev Team as well, so a browser tab
  and an app window talk to each other. Locally the web app passes `/api` on
  to `http://localhost:8787` (or `VITE_YAKLET_API`). In the browser's
  console, `yakletChat` is the page's chat: `yakletChat.get()` is what it
  knows, and `yakletChat.socket.close()` drops the connection, to watch it
  come back.

### Agents without a model

`script/fake-agents/goose` is a pretend Goose: it answers without a model,
asks permission to run `ls -la` each time (running nothing), and with "slow"
in a question takes a while after it's allowed, to try **Stop**. With
"quick" in a question it answers without asking, and with "crash" it dies
halfway, to try what happens then. "env:CLOUDFLARE_API_TOKEN" makes it say
that environment variable, a few characters at a time, to see a vault
secret arrive, hidden. It offers three pretend models, in two groups, a
mode and an effort, and "which model" makes it say what it's using; a
`.goose-model` file in its folder sets the model a session starts with.
"make a page" makes a page with yaklet's tools, a counter, on the
conversation's channel, and "change the page" changes it; with
"env:NAME" too, the page has that variable on it, to see the vault's
secrets kept off pages ("note-env:NAME" puts it in the version's note, and
"page:ID" changes that page instead). "set the value KEY=VALUE" sets one of
the page's values (VALUE as JSON, or env:NAME), and "read the values" says
them.
Start the app with it found first, then add a Goose agent:

```sh
PATH="$PWD/script/fake-agents:$PATH" script/app
```

It needs Node.js. Each agent's folder is under `~/yaklet-agents`.

### Talking without a microphone

A development build hears a WAV file instead of the microphone when
`YAKLET_FAKE_MIC` names one, so talking can be tried without speaking:

```sh
say -o /tmp/said.wav --data-format=LEI16@48000 "Deploy the stats dashboard"
YAKLET_FAKE_MIC=/tmp/said.wav script/app
```

`cargo test -p yaklet whisper_hears -- --ignored` checks transcription
and shutdown with audio from `say` once the model is downloaded.
`YAKLET_SILENT_PLAYBACK=1` plays
voice messages at no volume, so trying them makes no sound.

### Sites without a Cloudflare account

`script/fake-cloudflare` is a pretend Cloudflare API on port 8799, with a
couple of Workers and a Pages project. Run it, then put two secrets in the
vault: `CLOUDFLARE_API_TOKEN` (any value) and `CLOUDFLARE_API_BASE` set to
`http://localhost:8799`. Only a development server follows
`CLOUDFLARE_API_BASE`, and only to an address on the same computer; a
deployed one always asks Cloudflare. Keep it set while the token is a
pretend one, or the server sends it to the real Cloudflare, which refuses
it. Besides a Worker on a custom domain, one on a route, one on
`workers.dev`, one that only runs on a schedule and a Pages project, it
counts the calls it answers, at `/__count`.

### Models without a gateway account

`script/fake-gateway` is a pretend AI gateway on port 8798, on this
computer only. It answers chat
completions, streamed or not, with what they used, and lists two models. It
says "You said: …" back; given tools, `[tool:NAME {"arg": 1}]` in a message
makes it call NAME; and after a tool, it says what the tool said. To have
the development server provide models through it, put this in
`crates/server/.dev.vars`, which git ignores, and restart `script/dev`:

```sh
MODELS_GATEWAY=openrouter
MODELS_KEY=pretend-server-key
MODELS_BASE=http://127.0.0.1:8798
```

Then add **yaklet's models** on the **Integrations** page. Only a
development server follows `MODELS_BASE`, and only to an address on the same
computer; it keeps each gateway's own path, so the pretend one can tell them
apart, and a workspace's own key goes there too. It says what's left as the
real ones do: an OpenRouter key has $74.50 of a $100 monthly limit, or no
limit with `unlimited` in the key; a Vercel team has $95.50 of credits, or
none with `broke` in the key; and `bad-key` is turned down. `GET /__requests` shows
what the last calls were sent, headers and all. To try a real gateway, set
`MODELS_GATEWAY` and `MODELS_KEY` to a real one and remove `MODELS_BASE`.
For Cloudflare, that's an API token with Workers AI Read, and
`MODELS_ACCOUNT` and `MODELS_GATEWAY_ID`; with `MODELS_ALLOWED=@cf/*`, only
Workers AI's models, which need no AI Gateway credits.

### Web search without a TinyFish account

`script/fake-tinyfish` is a pretend TinyFish on port 8799, on this computer
only: searches find three results about what was searched for, and pages
read say their address. To have the development server use it, put this in
`crates/server/.dev.vars` and restart `script/dev`:

```sh
TINYFISH_API_KEY=pretend-server-key
TINYFISH_BASE=http://127.0.0.1:8799
```

Then add **TinyFish** on the **Integrations** page and press **Use yaklet's
key**, or paste any key as the workspace's own: its wallet has $21.44 in it.
To see what goes wrong: a key of `bad-key` is turned down, a search with
`busy` in it hits the per-minute limit and one with `spent` the day's
allowance, and a page whose address has `missing` in it isn't found; a
wallet's empty with `broke` in the key, overdrawn with `overdrawn`, and
missing, as for an account from before wallets, with `legacy`. Only a development server follows
`TINYFISH_BASE`, and only to an address on the same computer.
`GET /__requests` shows what the last calls were sent, the key included.

### Sharing a channel between servers

`script/dev` runs the API as its own Connect hub (`CONNECT_HUB=on`, with
`CONNECT_HUB_URL` its own address), so a channel shared on it goes through
it. To be the other organization, start a second server beside it, with
its own data, and sign in there as anyone:

```sh
cd crates/server
npx wrangler dev --port 8789 --inspector-port 9340 --var DEV_TOOLS:true \
  --persist-to /tmp/yaklet-other
```

Ana shares a channel on the first; on the second, an owner or admin (make
Cara one from Ana's account there) joins with the link. Stopping the first
server is the hub going away: what the second says waits, and goes when it's
back. Hub and workspace log what goes wrong in the terminal.

### Without email

`script/dev` "sends" email to its inbox. To try a server without email, start
one beside it with email off, a setup token, and data of its own:

```sh
cd crates/server
npx wrangler dev --port 8790 --inspector-port 9341 --var DEV_TOOLS:true \
  --var EMAIL_SENDING:off --var SETUP_TOKEN:try-me-with-sixteen \
  --persist-to /tmp/yaklet-no-email
```

Open `http://localhost:3000/signin?setup=try-me-with-sixteen` against it (a web app with
`VITE_YAKLET_API=http://localhost:8790`), or sign in with the setup token
through the API (`POST /auth/setup`). Links point at `http://localhost:3000`,
the development web app.

### Notifications

macOS lets only an app post notifications, so `cargo run`, which starts a bare
program, gets the counts in the sidebar and on the Dock but no notifications.
`script/app` builds the same development build into
`target/debug/yaklet.app`, signs it, and runs it, with its log in the terminal
as usual. It's called "yaklet dev" in the menu bar and in System Settings ›
Notifications, apart from a release build.

To try them: sign in as two people (⌘N), click into one window, and send the
other person a direct message or an @mention from it. The other window isn't
in front, so it notifies; click the notification to open the conversation.
Each window counts on the Dock separately, so with several people signed in
the Dock shows them added up.

If macOS never asks, or notifications stop, check System Settings ›
Notifications › yaklet dev. macOS remembers a refusal for good, including one
from a bundle that wasn't signed.

### A long conversation

`script/seed-long-thread` (with `script/dev` running) fills `#long-thread`
with 1200 messages from Ana, Bob and Cara, sent through the server as if
they'd typed them: short and long ones, lists over several lines, emoji,
other alphabets, a very long unbroken reference, a few links (which get
previews) and reactions on about one in ten. Every hundredth message says
how far along it is, such as `— message 300 of 1200 —`. Use it to see how
scrolling, loading older messages and selecting cope with a big history.
`script/seed-long-thread 3000 big` puts 3000 in `#big` instead; running it
again adds more. Needs Node.

### The worst case

`script/seed-worst-case` (with `script/dev` running) gives Ana two new
workspaces. **Northwind Industries Holdings AG** is the worst data real
people send:

- names that are long, hyphenated, accented, one letter, emoji or Arabic;
- an unbreakable email and link, the longest topic and status;
- ten files with long names, a panorama and a tall image;
- twenty reactions, a group message of nine, ten pages on one channel;
- 120 unread, and the longest message the server takes.

**J** has nothing in it, for the empty states. Switch between them and Dev
Team to compare the worst case with the demo data, at the narrowest window
and on a phone. `DESIGN.md` says what this found and the rules it led to.
Running it again does nothing once they're there; against another server,
`script/seed-worst-case http://localhost:8788`. Needs Node.

### Reading the emails

A development server never sends email. Everything it would send, such as
sign-in codes and invitations, is kept in its inbox at
<http://localhost:8787/dev/mail>, much like Rails' letter_opener: emails down
the side, the chosen one as a mail app would show it, or as plain text. It
updates by itself as emails arrive. Open it from **Mail** in the desktop app's
title bar or from the sign-in screen; the `script/dev` log also prints a link
for each one (`✉ “Your yaklet sign-in code is 482913” to dana@example.com`).
Emails about missed messages are due after 30 seconds on a development
server, not 10 minutes, and at most one a minute rather than an hour, so
they're quick to try: DM Bob from Ana, close Bob's window (or never open
one), and watch the inbox.
<http://localhost:8787/dev/mail/previews> shows each kind of email with
made-up details, to check a change to one without making it happen. The
emails themselves are in `crates/server/src/mail.rs`.

To try inviting someone: as Ana (the owner of Dev Team), pick **People** in
the sidebar and invite an address such as `dana@example.com`. Open another
window, sign in with that address using the code from the inbox, and join.
To try removing someone, remove Dana there: her window says she's no longer
in Dev Team. Bob and Cara are members; make one an admin to see what admins
see.

### Seeing what is sent

- **In the terminal.** `cargo run` prints every request and socket message,
  with the time and who the window is signed in as. The app hides session
  tokens, sign-in codes, webhook paths and signed page URLs. Logs can still
  include private messages and names. Review them before sharing.

  ```
  23:02:28.081 -      → POST /dev/sign-in              200    9ms
  23:02:28.099 Ana    • socket connected to ws://localhost:8787/workspaces/dev-team/ws
  23:02:28.100 Ana    ↓ hello · 2 channels · 3 people · 1 unread
  23:02:55.881 Cara   ↑ send “how are you?”
  23:02:55.885 Cara   ↓ message from Cara “how are you?”
  23:02:55.885 Ana    ↓ message from Cara “how are you?”
  23:02:55.886 Ana    ↑ read up to message 1203
  ```

  `→` is an HTTP request with its status and time, `↑` a message the app sent
  on its socket, `↓` one the server sent it, and `•` the socket connecting or
  dropping. A `-` in the name column is a window nobody is signed in to yet.
  Image uploads and downloads are HTTP requests (`POST` and
  `GET /workspaces/…/images`), as are other files' (`…/files`), and a
  message with them ends in `+ 2 images` or `+ 1 file`. Link previews arrive as `↓ previews · 2 links` just after
  their message, and reactions as `↑ react 🎉` and
  `↓ reactions · 🎉 2 👍 1`. Opening a channel loads its latest page
  (`↓ history · 100 messages · more before`); scrolling up asks for the one
  before (`↑ load history before message 1101`). A send the server turns
  down comes back as `↓ refused: …`, and the message goes back in the box.
  Editing shows as `↑ edit message 1203 to “…”` and `↓ edited message 1203 to
  “…”`, deleting as `↑ delete message 1203` and `↓ deleted message 1203`.
  The hello says how many channels have something unread; a message that
  mentions people ends in `· mentions 2`. Reading a channel sends
  `↑ read up to message 1203`, and the server tells that person's other
  windows and devices with `↓ read up to message 1203`.
  A search sends `↑ search “invoice”` and gets back
  `↓ search results · 30 messages · more`; opening a result loads the
  messages around it (`↑ load history around message 1203`, and then
  `↑ load history after message 1302` as you scroll down). A reply goes out
  as `↑ reply to message 1203: “…”` and comes back as `↓ reply from Bob “…”`,
  followed by `↓ message 1203 has 3 replies`; opening a thread sends
  `↑ load thread of message 1203` and gets `↓ thread of message 1203 · 3
  replies`. The hello says how many people are online, and then they come
  and go as `↓ Bob is online` and `↓ Bob is offline`. Typing goes out as
  `↑ typing` (or `↑ typing a reply to message 1203`) and comes in as
  `↓ Bob is typing`. A new role comes in as `↓ person Bob · admin`, someone
  removed as `↓ person Dana · removed`, and a change to who can invite as
  `↓ settings · everyone can invite`. The removed person's window logs
  `• socket refused: not in the workspace`. Leaving or joining a public
  channel comes back as `↓ left channel …` or `↓ joined channel …`, and a
  channel archived as `↓ channel #sales · archived`. Muting goes out as
  `↑ mute` and comes back as `↓ muted channel …`, closing as `↑ close` and
  `↓ closed channel …` (opening it again, `↑ reopen` and `↓ reopened
  channel …`), a label change as `↑ move to label`, `↑ new label “…”`,
  `↑ fold label` and the like, answered with `↓ labels · 2`, and pausing as
  `↑ pause notifications` and `↓ notifications paused`. Pinning is
  `↑ pin message 1203` and `↓ Bob pinned message 1203`, and opening the
  pins `↑ load pins` and `↓ pins · 3 messages`. Web search being turned on
  or off reaches everyone as `↓ web search on` or `↓ web search off`, and an
  agent's searches and pages read are HTTP requests
  (`POST /workspaces/…/web/search` and `…/web/pages`).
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
rm -r crates/server/.wrangler/state                        # every local account, workspace, message and image
rm ~/Library/Application\ Support/yaklet/dev-sessions.json # who each window was
rm ~/Library/Application\ Support/yaklet/agents.json       # which agents this computer runs
rm -r ~/yaklet-agents                                      # the folders they work in
rm -r ~/Library/Caches/yaklet/images                       # images the app has fetched
```

The next sign-in as Ana, Bob or Cara creates them and Dev Team again.

### How it works

| Piece                    | Where                                                       |
| ------------------------ | ----------------------------------------------------------- |
| Starting both servers    | `script/dev`: runs wrangler with `DEV_TOOLS=true`, which rebuilds the API when `crates/server/src` or `crates/protocol/src` changes (`watch_dir` in `crates/server/wrangler.toml`) |
| Signing in without a code | `POST /dev/sign-in` in `crates/server/src/directory.rs`; it creates the people and Dev Team the first time |
| The #managers channel    | `/internal/dev-seed` in `crates/server/src/workspace.rs`    |
| The server's socket log  | `trace` in `crates/server/src/workspace.rs`                 |
| The terminal log and network panel | `crates/app/src/devtools.rs`, fed by `api.rs` and `net.rs` |
| Windows, the Developer menu and tiling | `main` and `tile_windows` in `crates/app/src/main.rs` |
| Remembering each window's person | `crates/app/src/session.rs`                         |
| Finding installed agents, and which this computer runs | `crates/app/src/agents.rs` |
| Running agents and their answers | `crates/app/src/agent_host.rs`, speaking `crates/app/src/acp.rs` |
| Talking instead of typing | `crates/app/src/voice.rs` (the microphone, Whisper and the model); holding Space in `text_input.rs`; the mic button and strip in `chat.rs` |
| Voice messages | `send_voice_message`, `post_voice_message`, `sound_card`, `toggle_sound` and `play_sound` in `chat.rs`; `write_wav`, `read_sound` (off the main thread, panics caught) and `Playing` (rodio) in `voice.rs` |
| Choosing an agent's model, mode and effort | `read_settings` and `set_setting` in `acp.rs`; `find_settings` in `agent_host.rs`; `settings_picker` in `chat.rs`; the model's name in `update_agent` in `crates/server/src/workspace.rs` |
| Apps and webhooks        | `crates/server/src/workspace/apps.rs` (managing apps, the API's methods, webhooks, Slack's text); `hook_call` and `bot_call` in `crates/server/src/lib.rs`; `passApp` in `web/src/worker.ts`; `Apps` in `web/src/routes/w.$workspaceId.integrations.tsx`; `render_apps` in `crates/app/src/chat/integrations.rs` |
| Email, or sign-in links instead | `email_on`, sign-in links (`make_link`, `use_link`), the setup link (`set_up`) and `send` (Resend or Email Service) in `crates/server/src/directory.rs`; `web/src/routes/signin.tsx` and `LinkToSend` and `OtherDevice` in `web/src/routes/w.$workspaceId.settings.tsx`; `crates/app/src/chat/links.rs` and the link screen in `crates/app/src/main.rs` |
| Pages | `crates/server/src/workspace/pages.rs` (keeping them); `crates/server/src/lib.rs` (signed addresses, serving them sandboxed); `crates/protocol/src/pages.rs` (shapes, limits, paths); `docs/pages.md`; on the web, `web/src/components/chat/Pages.tsx` and `passPage` in `web/src/worker.ts`; in the desktop app, `crates/app/src/chat/page_view.rs` (tabs, and the WebKit view); agents' tools in `crates/app/src/agent_tools.rs` and `crates/app/src/chat/agent_pages.rs` |
| Sharing channels (Connect) | `crates/server/src/hub.rs` (the hub); `crates/server/src/workspace/connect.rs` (sharing, joining, sending to and hearing from the hub); `crates/protocol/src/connect.rs` (what they say); `docs/connect.md`; in the apps, `crates/app/src/chat/sharing.rs` and `Sharing` and `JoinShared` in `web/src/components/chat/Panes.tsx` |
| Turning AI off           | `crates/server/src/workspace/ai.rs` (`agents_on` is the server's check); `set_ai` and `render_ai_switches` in `crates/app/src/chat.rs` and `chat/integrations.rs`; `web/src/components/AiCard.tsx` |
| Integrations             | `crates/app/src/chat/integrations.rs`; `web/src/routes/w.$workspaceId.integrations.tsx`; what's left to spend in `crates/server/src/workspace/balances.rs`, with each service's in `web.rs` and `models.rs` |
| Sites                    | `crates/server/src/workspace/sites.rs`; the **Sites** pane in `chat.rs`; `SitesList` in `web/src/routes/w.$workspaceId.integrations.tsx`; `script/fake-cloudflare` |
| Models for agents        | `crates/server/src/workspace/models.rs` (settings, tokens, the relay and its use); `models_call` in `crates/server/src/lib.rs`; `Gateway` and `ProvidedModels` in `web/src/routes/w.$workspaceId.integrations.tsx`; `script/fake-gateway` |
| Web search for agents    | `crates/server/src/workspace/web.rs`; the web tools in `crates/app/src/agent_tools.rs` and `mcp.rs`; `TinyFish` in `web/src/routes/w.$workspaceId.integrations.tsx`; `script/fake-tinyfish` |
| The vault                | `crates/server/src/workspace/vault.rs`; the **Vault** pane in `chat.rs`; `Vault` in `web/src/routes/w.$workspaceId.integrations.tsx` |
| Agents' yaklet tools     | `crates/app/src/mcp.rs` (the server and `--mcp-bridge`), `crates/app/src/agent_tools.rs` (what they see), answered in `chat.rs` |
| The pretend Goose        | `script/fake-agents/goose`                                  |
| The chat in the browser  | `web/src/components/chat/ChatApp.tsx` (the screens), `web/src/lib/chat.ts` (the live connection and what it's said), `web/src/lib/protocol.ts` (mirrors `crates/protocol`), `web/src/lib/format.tsx`; the `/api` pass-through in `web/src/worker.ts` |
| The orange bar           | `BAR` in `crates/app/src/theme.rs`; `bar` in `web/src/routes/__root.tsx` |
| The development inbox    | `/dev/mail` routes and `deliver` in `crates/server/src/directory.rs`; the page and the emails in `crates/server/src/mail.rs` |
| The **Mail** link        | `dev_inbox` in `GET /info`, read in `crates/app/src/main.rs` and `web/src/routes/signin.tsx` |
| The long conversation    | `script/seed-long-thread`                                   |
| The worst-case workspace | `script/seed-worst-case`                                    |
| Running as an app, for notifications | `script/app`, which builds with `crates/app/bundle-macos.sh debug` |
| Notifications and the Dock count | `crates/app/src/notify.rs`                          |

The app turns its tools on in debug builds (`devtools::ENABLED`), so a release
build has none of them. The server offers the code-free sign-in only when
`DEV_TOOLS` is `true` *and* the request arrived on localhost, so a deployed
server never offers it, even if the setting were copied there by mistake.
`GET /info` reports `"dev": true` when it is on, which is how the app knows to
show the three people.

## Checking changes locally

Run `cargo test --workspace --locked` from the repository root. In `web`,
run `npm ci` once, then `npm test` for the chat and session checks.
`npm run typecheck` generates the Worker types under `.cloudflare/types`
and checks the web app. Vite also generates these types on startup.
For a longer run with more generated inputs, start at the repository root.

```sh
PROPTEST_CASES=4096 cargo test --workspace --locked
cd web
FUZZ_CASES=20000 FUZZ_SEED=42137 npm test
```

The web tests print the seed and case count needed to reproduce a failure.
Change the seed to explore another set of inputs.

To test the API end to end, install `worker-build` with
`cargo install "worker-build@^0.9"` and run `npm run test:worker` in `web`.
It builds the Rust Worker and runs it with disposable SQLite and file
storage in Miniflare. It checks two users' views of public and private
conversations, then reports local timings for pins, search, history and
threads. You don't need a running server or Cloudflare account.

On a Mac, run `npm run test:desktop` in `web` with the same prerequisites.
Add `-- --release` to check the optimized build. The check builds the
desktop app and Worker, opens a real window with a temporary home folder
and signs in to a disposable workspace. Leave that window in front until
it closes. The check times startup through the first read receipt, verifies
a second message arrives live and asks macOS to quit the app.

## Deploy to Cloudflare

For a new self-hosted team, use the [single-Worker installation template](deploy/cloudflare/README.md).
It packages the web app, API, mobile gateway and desktop API together. Native
push is optional and disabled until the app publisher configures a relay.
The first owner enters their setup token on the sign-in page.

### Separate API and web deployments

Deploy the API with Wrangler first. The web app reaches it through a
service binding. Its deploy script builds with Vite and uses the local
Cloudflare CLI (`cf`) to deploy that build. To verify the target and
bindings without uploading the web app, run `npm run deploy -- --dry-run`
in `web` after installing its dependencies.

```sh
cd crates/server && wrangler r2 bucket create yaklet-files   # once, for shared images
openssl rand -hex 32 | wrangler secret put VAULT_KEY         # once, for the vault
wrangler deploy
cd ../../web && npm ci && npm run deploy
```

R2's free tier stores 10 GB, and downloads are never charged for. Keep
`VAULT_KEY` somewhere safe as well: the vault's secrets can't be read
without it, so changing or losing it loses them. Without it, the server has
no vault. A development server has a key of its own.

### Email, or links instead

Email is optional. A team's own server works without it, so it costs
nothing: people sign in with links instead of codes.

- **The setup link** sets the server up. Give it a secret of 16 characters
  or more, `openssl rand -hex 24 | wrangler secret put SETUP_TOKEN`, then
  open `<APP_URL>/signin?setup=<that string>`, give your address, and make
  the workspace. With a setup token, a new server is set up only this way,
  email or not, so nobody else can sign in first and own it. Without one,
  and without email, it can't be set up. Later the link signs an owner back
  in who can't otherwise, so keep it as safe as `VAULT_KEY`.
- **Invitations**, without email, are made by owners and admins, and each
  comes with a link to send however you like (chat, text, in person). It
  signs them in once, within a week, and stops working if the invitation is
  taken back. Someone already in a workspace here gets no link: they sign
  in as before. Someone removed gets one, as they've no other way back.
- **Someone signed out**, or on a new computer: an owner or admin makes them a
  sign-in link, under Settings in the web app or People in the desktop app.
  Admins make links for members and guests, owners for admins too, and the
  primary owner for owners too. Each works once, for a day, and only while
  whoever made it still ranks above them; a change of role or leaving ends
  the links made by or for someone.
- **Another device of yours:** Settings › Sign in on another device (web) or
  your profile (desktop) makes a link for yourself. Paste it into the
  desktop app's sign-in screen, or open it in a browser.

Opening a link says whose account it signs in as, and signs in only when
asked. Links are only hashed on the server, one-time, and expire. Whoever has
one signs in as that person, so an owner or admin who makes one could sign in
as them: that's the cost of no email, as with a self-hosted server whose
admins reset passwords. The hosted service never makes links for others, as
its accounts span workspaces; it sends codes by email.

**To send email**, set `EMAIL_FROM` in `crates/server/wrangler.toml` to an
address on your domain, `APP_URL` to where the web app lives (so emails and
links point there), and either:

- **Resend**, free for a few thousand emails a month: add your domain at
  [resend.com](https://resend.com), then `wrangler secret put RESEND_API_KEY`.
- **Cloudflare Email Service**, on Workers Paid ($5 a month): `wrangler email
  sending enable yourdomain.com` (or the dashboard, Compute › Email Service ›
  Email Sending › Onboard Domain, which adds SPF, DKIM and DMARC), then
  uncomment the `[[send_email]]` binding.

Then `wrangler deploy`. Email counts as on only with `EMAIL_FROM` and one of
those. Sign-in codes, invitations and missed messages then go by email, and
links for yourself and for people below you still work alongside.
`EMAIL_SENDING = "off"` turns it off again. Email bodies are never logged.

### A test deployment

Besides production, `crates/server/wrangler.toml` and `web/cloudflare.config.ts`
describe **Active Test**, a deployment of its own to try things out as the
team would: its own API Worker (`yaklet-active-test`), web app
(`yaklet-active-test-web`), file bucket and Durable Objects, so nothing in it
touches production. It's one team's own server (`HOSTED = "false"`): whoever
signs in first creates its workspace, and everyone after is invited. Its
agents get models through the `yaklet-test` AI Gateway, Workers AI's only.
To set one up on your account:

1. Create an AI Gateway named `yaklet-test` (dashboard: **AI** → **AI Gateway**,
   or the `ai-gateway/gateways` API). Only a gateway named `default` is made
   by itself; any other has to exist first, or every model call fails.
2. Deploy the API, and give it its secrets:

   ```sh
   cd crates/server
   wrangler r2 bucket create yaklet-active-test-files     # once
   wrangler deploy --env active-test
   # once, its secrets:
   openssl rand -hex 32 | wrangler secret put VAULT_KEY --env active-test
   wrangler secret put MODELS_KEY --env active-test       # a token with Workers AI Read
   wrangler secret put MODELS_ACCOUNT --env active-test   # the account's ID
   wrangler secret put APP_URL --env active-test          # the web app's address, with https://
   ```

   `APP_URL` is a whole address, such as `https://active-test.yaklet.app`:
   without `https://`, invitations lose their Join button.
3. Deploy the web app. Set `CLOUDFLARE_ENV` when building so the web
   Worker uses the active-test API. Check the binding in the dry run.

   ```sh
   cd ../../web
   npm ci
   CLOUDFLARE_ENV=active-test npm run deploy -- --dry-run
   CLOUDFLARE_ENV=active-test npm run deploy
   ```

4. **Sign in right away**, with a team address. Until a workspace exists,
   whoever signs in first owns it, with its models and its email, and the
   addresses can be found. Check it's taken:
   `curl https://active-test-api.yaklet.app/info` should say
   `"can_create_workspace":false`.

Keep its `VAULT_KEY` somewhere safe, as for production. What's particular to
an account is set as secrets, not in the files. The models token runs out
when it was made to (the one in use now, on 2026-12-22): after that, agents'
model calls are turned down until a new one is put in `MODELS_KEY`.

It lives at **https://active-test.yaklet.app**, with its API at
`active-test-api.yaklet.app` (and their `workers.dev` addresses), and sends
sign-in codes and invitations from `no-reply@yaklet.app`, the only sender its
email binding allows. Those need yaklet.app on the account and onboarded for
Email Sending (`wrangler email sending enable yaklet.app`). Elsewhere, change
both addresses, the API's route and `EMAIL_FROM` under `[env.active-test]` in
`crates/server/wrangler.toml` and the web app's `domains` in
`web/cloudflare.config.ts`, or drop the routes and read the
codes with `wrangler tail --env active-test`. A Mac app that reaches it:
`YAKLET_SERVER=https://active-test-api.yaklet.app crates/app/bundle-macos.sh`.

A plain `wrangler deploy` or `secret put` in `crates/server`, or
`npm run deploy` in `web/`, still goes to production; wrangler warns that
several environments are defined, which `--env=""` quiets.

## API

The routes and their JSON bodies are documented in
`crates/protocol/src/api.rs`.

## License

MIT. `crates/app/src/text_input.rs` is adapted from Zed's gpui examples (Apache-2.0).

### Workspace appearance

Use the half-circle in the web workspace bar to follow the system or choose
Light, Dark or Tokyo Night. The preference is stored in this browser.
The night palette is inspired by [Tokyo Night](https://github.com/tokyo-night/tokyo-night-vscode-theme).
