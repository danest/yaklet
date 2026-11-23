# yaklet Connect

Sharing a channel between workspaces on different yaklet servers, as Slack
Connect does: a company on yaklet's hosted service, one on its own Cloudflare
account and one running yaklet on a laptop can all talk in one channel.

This is the protocol, version 1. The research behind it is
[docs/research/shared-channels-federation.md](research/shared-channels-federation.md).

## The shape of it

- **Every shared channel lives on a hub.** A hub keeps the channel's events in
  order and passes them to every workspace in it. Each workspace keeps its own
  copy of the channel, for its own people's search, history and unread counts.
- **Workspaces only ever connect out to a hub.** A hub never connects to a
  workspace. So a workspace behind a firewall, or on a laptop with no public
  address, takes part fully, and no workspace has to accept connections from
  other companies.
- **yaklet runs a hub** on its hosted service, the default for every server.
  The hub is part of the same open-source server, so a company that wants no
  one in the middle turns it on in its own deployment (`CONNECT_HUB = "on"`)
  and uses its own.
- **A hub keeps a rolling window** of each channel's events, 30 days, enough
  for a workspace that was away to catch up. The long history lives in each
  workspace's own copy.
- **A hub is someone else's server** to every workspace but its own, so a
  workspace reads what one says with a limit, tidies it, and keeps it to
  the shared channel.

## Hub

One Durable Object per shared channel (`Hub`, named by the share's id), behind
`/connect/…` on any server with `CONNECT_HUB = "on"`.

| Call | Who | What |
|---|---|---|
| `POST /connect/shares` | any server | Makes a share: `{name, org}` → `{share_id, member_id, secret, invite}` |
| `POST /connect/shares/{id}/invites` | a member | A new invite code, used once, for a week |
| `POST /connect/shares/{id}/join` | anyone with an invite | `{invite, org}` → `{member_id, secret, name, members}` |
| `POST /connect/shares/{id}/events` | a member | Adds an event; answers its `seq` |
| `GET /connect/shares/{id}/events?after=N` | a member | Events after `seq` N, oldest first, up to 500 |
| `GET /connect/shares/{id}/live` | a member | A WebSocket: every new event, as it's added |
| `POST /connect/shares/{id}/leave` | a member | Leaves; the share ends when one member is left |

- **Making a share** is open to any server, unless the hub sets a
  `CONNECT_HUB_KEY` secret: then it needs `Authorization: Bearer <key>`,
  which a server sharing through it sends from its own `CONNECT_HUB_KEY`.
  Joining needs only an invite. A server whose hub is itself calls it
  directly, not over the internet (a Worker can't always fetch its own
  address).
- **Limits:** 300 events a minute from each member; messages as long as a
  workspace's (4,000 characters, its note of files included); 50 members
  and 20 unused invites a share; a page of events about 1 MB at most.
- **Tidying up:** expired invites go every day. A share nobody joined ends
  once its invites have run out. An ended share keeps its events for the
  window, for a member that was away to hear the end; then everything goes
  but a note that it ended, which answers 410. A share's object makes its
  tables only when the share's made, so a call naming one that never was
  keeps nothing.

**Members prove who they are** with the secret the hub gave them when they
made or joined the share: each request carries `X-Connect-Member`,
`X-Connect-Time` (milliseconds) and `X-Connect-Signature`, an HMAC-SHA256 of
`method\npath\ntime\nsha256(body)` with the secret, in hex, where the path
has its query, if there is one. The hub keeps no
secrets: each member's is made from the hub server's own key (`VAULT_KEY`), the
share and the member, and made again to check a signature. It refuses times
more than five minutes off and compares signatures in constant time. The
workspace keeps its secret sealed with its vault key.

An invite link is `yaklet-connect:<hub address>/<share id>/<invite code>`. The
code is all it takes to join, once, within a week, while whoever made it is
still in the share, so it's shared like a password, to the other company's
owner or admin. The hub's address in a link is only that: `http(s)://`, a
host and a port, nothing more.

## Events

```json
{ "seq": 41, "id": "m1:c3a9…:207", "member": "m1", "at_ms": 1795437875035,
  "kind": "message", "author": { "id": "u7", "name": "Ana" },
  "body": "Deploy's out", "thread": "m2:9f…:88" }
```

- `id` is made by the sending workspace: its member id, then an id of its own.
  Sending the same `id` twice adds it once, so a retry is safe.
- `seq` is the hub's: one more than the last. A workspace remembers the last
  it applied and asks for those after it when it reconnects.
- Kinds, all naming messages by their event `id`:
  - `message`: `author`, `body`, and `thread` for a reply;
  - `edit`: `of`, `body`;
  - `delete`: `of`;
  - `react` and `unreact`: `of`, `author`, `emoji`;
  - `joined` and `left`: a member's `org`, from the hub; `member` says which.
  - A kind a workspace doesn't know (a later version's) is skipped, its
    `seq` counted.
- Only the workspace that sent a message edits or deletes it. Each workspace
  applies an event to its own copy once, by `id`.

## A workspace

- **Sharing:** an owner or admin shares a channel, any but #general or a
  direct message. The workspace makes a share at its hub (`CONNECT_HUB_URL`)
  and shows an invite link. A private channel's share is seen, and changed,
  only by owners and admins in it.
- **Joining:** an owner or admin of the other workspace pastes the link. Their
  workspace joins at the hub and makes the channel on its side, private, with
  whoever joined it in it, to add others to.
- **People from elsewhere** appear as people with their company's name beside
  theirs, each with an id made from the share, their workspace's member id
  and their id there. Only those who see the shared channel see them, and
  they're in that channel alone: no direct messages, no other channels.
  They can be mentioned by name there; they get no email from this side.
  A name that reads as `@here` or `@channel` gets their organization's
  after it. A share makes at most 2,000 of them; past that, the rest from
  a workspace are one, "Others at" it, so a hub can't flood a workspace.
- **Live while anyone's here:** while someone in the workspace is connected,
  it keeps a WebSocket open to the hub for each share. When the last person
  leaves it closes them, so the workspace can sleep; when someone comes back,
  it opens them and asks for what it missed.
- **Sending:** a message, edit, deletion or reaction in a shared channel is
  saved here first, as any is, then sent to the hub, in order. If the hub
  can't be reached it waits, and the workspace tries again a little later
  each time (2 seconds, then 5, 15, 30, then every minute), by its alarm, so
  even after it's left memory; with nobody connected, after a few tries,
  every 10 minutes. Files stay here: the others' copy says how many there
  were, the text shortened if need be to fit the note. A reply to something said before the
  channel was shared goes on its own. One share's hub being away doesn't
  hold up another's.
- **Hearing:** a workspace applies the hub's events in `seq` order, each
  once, its own only counted, with the time they were said. One that
  arrives with some missing before it waits while the workspace asks for
  those first.
- **Leaving:** either side's owner or admin stops sharing, even with the hub
  away, which is told when it's back. A share ends here only when the hub
  itself says so, not when something in front of it refuses a request.
  Each keeps its copy of what was said; the channel becomes an
  ordinary one there, and the people from elsewhere leave it. A shared
  channel is archived only once it's stopped. A workspace that joins again
  starts where it left off, in a new channel, and never hears its own old
  messages as someone else's.
- **AI:** agents stay out of shared channels: they can't post there, and
  the desktop app doesn't hand them what's said there.

In the apps, owners and admins share a channel from its details (**Other
organizations**) and join one from **Create a channel**. Through the API:

| Call | What |
|---|---|
| `POST /workspaces/{id}/channels/{channel}/share` | `{org}` → `{share_id, link}`; again, another link |
| `POST /workspaces/{id}/shares/join` | `{link, org}` → the channel made here |
| `GET /workspaces/{id}/shares` | Each shared channel: its hub, the other organizations, whether it's live, and what's waiting to be sent |
| `POST /workspaces/{id}/shares/{share}/invites` | Another link |
| `DELETE /workspaces/{id}/shares/{share}` | Stops sharing |

## What's not in version 1

Files and images, pins, typing,
direct messages with people elsewhere, more than one hub per channel, events
signed by their author's server (so even a hub can't forge one), and a hub
pushing to workspaces that can be reached rather than waiting for them.
