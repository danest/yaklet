# Shared channels between yaklet servers

Researched on 2026-11-23, for letting two companies, each on its own yaklet, share a channel: the
thing Slack calls Connect. One company may be on yaklet's hosted service, another on its own
Cloudflare account, and a third may be a development server on someone's laptop.

**Sources:** each section lists its own. "Primary" means the product's or standard's own
documentation or code; "third party" means anyone else. Products change, so check the dates.

## 1. Slack Connect

**Sources (all primary):** Slack's help center:
[working with external people](https://slack.com/help/articles/115004151203),
[inviting organizations](https://slack.com/help/articles/360035092414),
[approving invitations](https://slack.com/help/articles/115005912706),
[accepting them](https://slack.com/help/articles/360049769934),
[adding a third organization](https://slack.com/help/articles/360055052254),
[data and retention](https://slack.com/help/articles/115004152843),
[data residency](https://slack.com/help/articles/360035633934),
[removing an organization](https://slack.com/help/articles/360026489273),
[disconnecting one](https://slack.com/help/articles/360063030933),
[profile fields shown](https://slack.com/help/articles/4417558556691),
[DMs](https://slack.com/help/articles/1500001422062) and
[their settings](https://slack.com/help/articles/360060326994),
[the connections page](https://slack.com/help/articles/6705229084563),
[file sharing](https://slack.com/help/articles/1500005777562),
[joining other organizations' channels](https://slack.com/help/articles/360050528953),
[EKM](https://slack.com/help/articles/360019110974) and
[AI features](https://slack.com/help/articles/25076892548883); and Slack's developer docs
([Slack Connect](https://docs.slack.dev/apis/slack-connect/),
[its methods](https://docs.slack.dev/apis/slack-connect/using-slack-connect-api-methods/),
[the conversation object](https://docs.slack.dev/reference/objects/conversation-object),
[`conversations.inviteShared`](https://docs.slack.dev/reference/methods/conversations.inviteShared)).
api.slack.com now redirects to docs.slack.dev.

Slack is one system, so Connect isn't a protocol between servers. But it settles the questions
any protocol has to answer: who owns a channel, who approves, and what each side keeps.

- **Starting:**
  - Someone invites another organization by email or with a shareable link, and chooses "Can post
    & invite" or "Can only post". With the API's `external_limited` (the default), "The channel
    will be set as private in the guest workspace."
  - Admins on either side may have to approve: "Your admins may need to approve invitations you
    send. Depending on each company's Slack settings, people may also need admin approval to
    accept your invitation." Settings say when approval is needed, where requests go, and when
    invitations are accepted automatically, and can differ per external organization.
  - On the other side, "only one person needs to accept it", choosing which workspace it joins.
  - Both organizations need a paid plan.
  - A third organization joins only if "someone from the invited organization must allow
    additional organizations to join the channel." At most 250 organizations per channel.
- **One organization owns the channel:** "Your organization owns any channels created in your
  workspace… only the organization that owns a channel can… Invite organizations; Remove other
  organizations; Manage posting permissions; Continue using the channel if external organizations
  have been removed or disconnected." The API calls it the host (`conversation_host_id`). Nothing
  documents moving the host.
- **Each side keeps its own copy and its own rules:**
  - "Channel names may differ… One workspace might set the channel as private, while the other…
    public. Data retention settings may differ."
  - "Your… retention settings will only apply to messages and files… sent by your members. Any
    content sent by external people will be retained or deleted based on their organization's
    retention settings."
  - "Messages can only be edited or deleted by someone from the organization from where they were
    sent."
  - "Each organization's messages will live in their respective data regions. The search index…
    will live in each organization's region." With EKM, each organization's messages are encrypted
    with its own keys.
- **Removing and disconnecting:**
  - Removed from a channel: "The company that owns the channel can continue using it.
    Organizations with permission to post, invite, and more can see an archived copy…
    Organizations with permission only to post will not get an archived copy. Files added by
    members from other organizations will no longer be accessible."
  - Disconnecting from an organization altogether "can't be undone". Fully permitted organizations
    "retain an archived read-only copy". DMs are "archived for all participants, with all message
    history intact".
  - In the API: "The host organization retains the original channel and original ID, while the
    invited organization get a copy… assigned a new ID", marked `"frozen_reason":
    "connection_severed"`.
- **External people:**
  - "Profile photos for external people will be marked with their organization's Slack icon."
  - Admins choose what others see: by default "Name and profile photo"; or also title, status,
    local time, pronouns and do-not-disturb.
  - For apps, "there is no single property to substantiate if the user is external": it's
    `is_stranger` plus a `team_id` that isn't theirs.
- **DMs with external people:** "To start a DM conversation, an invitation must be sent and
  accepted", unless the two already share a channel. Group DMs need everyone to share at least one
  channel. Admins can turn DMs off, choose who sends and accepts invitations, and accept only
  verified organizations (the Enterprise default).
- **Controls:**
  - a connections page listing connected and disconnected organizations, with settings per
    organization and a Disconnect button;
  - file, canvas and list sharing can be turned off for Connect;
  - Enterprise can review invitations with automation rules before they're sent;
  - with eDiscovery, "all organizations [can] read content in Slack Connect channels", but only
    your own members' messages can be edited or deleted through it.
- **Apps and AI:**
  - An app added by another organization carries that organization's icon, and only that
    organization can remove it. "Your organization's custom apps… can only be used by your
    organization, but messages posted… can be seen by everyone."
  - "Slash commands are not shared. Another team must install the app independently." There can
    be "multiple bot copies". Files reach apps as `"file_access": "check_file_info"`.
  - Slack's guide to its AI features doesn't mention Connect channels; how Slack AI treats them
    wasn't found.

## 2. Microsoft Teams

**Sources (all primary):** Microsoft Learn on
[B2B direct connect](https://learn.microsoft.com/en-us/entra/external-id/b2b-direct-connect-overview),
[cross-tenant access](https://learn.microsoft.com/en-us/entra/external-id/cross-tenant-access-overview),
[setting it up for Teams](https://learn.microsoft.com/en-us/previous-versions/microsoft-365/solutions/collaborate-teams-direct-connect),
[shared channels](https://learn.microsoft.com/en-us/microsoftteams/shared-channels),
[limits](https://learn.microsoft.com/en-us/microsoftteams/limits-specifications-teams),
[apps in shared channels](https://learn.microsoft.com/en-us/microsoftteams/platform/build-apps-for-shared-private-channels),
[external access](https://learn.microsoft.com/en-us/microsoftteams/trusted-organizations-external-meetings-chat),
[external, guest and shared-channel access compared](https://learn.microsoft.com/en-us/microsoft-365/enterprise/external-guest-access),
[chatting with other organizations](https://learn.microsoft.com/en-us/microsoftteams/communicate-with-users-from-other-organizations)
and [retention](https://learn.microsoft.com/en-us/purview/retention-policies-teams); and Microsoft
Support on sharing a channel [with people](https://support.microsoft.com/en-us/teams/teams-channels/share-a-channel-with-people-in-microsoft-teams)
and [with a team](https://support.microsoft.com/en-us/teams/teams-channels/share-a-channel-with-a-team-in-microsoft-teams).

Teams has three ways to work with another organization, and they're worth keeping apart:

- **Guests:** an account in your directory. yaklet has this.
- **External access** ("federation"): one-to-one and group chats with people in other
  organizations, who "don't have access to your teams or channels". Admins allow all domains (the
  default), only listed ones, or none, and "The organizations that you trust must also trust your
  organization." Up to 4,000 trusted domains. Files can't be shared this way.
- **Shared channels**, over Entra's B2B direct connect:
  - **Both sides must opt in.** "B2B direct connect is possible only when both organizations allow
    access to and from the other organization." It's blocked by default, can be limited to some
    users or groups, needs Entra ID P1 in both tenants, and changes "may take up to six hours".
  - **Two approvals:** sharing with a team elsewhere is accepted by that team's owner, then
    approved by the channel's owner, each within 14 days.
  - **The host keeps everything.** The channel's files are in a SharePoint site in the host's
    region and its messages in a host mailbox. The host's DLP, compliance and conditional access
    apply, and "the external organization's policies aren't used". "Admins can't place an external
    participant on hold", and "There are no audit logs in the external user's home tenant".
  - New members "can see all conversations (even old conversations)".
  - Limits: 5,000 members, and up to 50 teams per channel. Only work or school accounts.
  - Apps must be installed in the host team, and spot outsiders by comparing `user.tenant.id` with
    `channel.ownerTenantId`. The pages disagree on which kinds of app work there.
  - What external people keep when the trust is removed: not found.
- **Retention across organizations:** in external chats each organization's copy is in its own
  mailbox, but when one side's retention deletes a message, the copy in the Teams app "is deleted
  for all users in the conversation".

**The two models side by side:** Slack gives each organization its own copy under its own rules.
Teams keeps one copy in the host's tenant under the host's rules. Both make one organization the
channel's owner.

## 3. Matrix

**Sources:** the Matrix specification, v1.19 (the latest, July 8, 2026):
[overview](https://spec.matrix.org/v1.19/),
[server-server API](https://spec.matrix.org/v1.19/server-server-api/),
[room versions](https://spec.matrix.org/v1.19/rooms/) and [room version 12](https://spec.matrix.org/v1.19/rooms/v12/)
(primary). Matrix's blog on
[Project Hydra](https://matrix.org/blog/2025/08/project-hydra-improving-state-res),
[its pre-disclosure](https://matrix.org/blog/2025/07/security-predisclosure),
[faster joins](https://matrix.org/blog/2022/10/18/testing-faster-remote-room-joins),
[authenticated media](https://matrix.org/blog/2024/06/26/sunsetting-unauthenticated-media),
[Matrix on Cloudflare Workers](https://matrix.org/blog/2026/01/28/matrix-on-cloudflare-workers),
[This Week in Matrix, November 13, 2026](https://matrix.org/blog/2026/11/13/this-week-in-matrix-2026-11-13)
and the [older FAQ](https://matrix.org/docs/older/faq/) (primary). Synapse's
[notes on partial joins](https://element-hq.github.io/synapse/latest/development/synapse_architecture/faster_joins.html)
and [Dendrite's README](https://github.com/element-hq/dendrite) (primary). Element's
[post on scaling Synapse](https://element.io/blog/scaling-to-millions-of-users-requires-synapse-pro)
(the vendor). [CVE-2025-68667](https://www.cve.org/CVERecord?id=CVE-2025-68667). Third party:
[a Continuwuity contributor on Matrix and Workers](https://nexy.blog/2026/01/28/cf-matrix-workers)
and [Telodendria's developer on state resolution](https://web.archive.org/web/20240108171826id_/https://telodendria.io/blog/on-matrixs-release-cadence-and-state-resolution-v1)
(an archived copy).

**How it works:**
- **Every server in a room keeps the whole room, and none owns it:** "Room data is replicated
  across all of the homeservers whose users are participating in a given room. As such, no single
  homeserver has control or ownership over a given room." Matrix "optimises for the Availability
  and Partitioned properties of CAP theorem at the expense of Consistency."
- **Events form a graph,** not a list: each names the events it follows (`prev_events`, up to 20 in
  room version 12) and the events that allow it (`auth_events`, up to 10).
- **Every event is hashed and signed** by its server. A receiver checks the signature (dropping
  the event if it fails), the hash (keeping a redacted copy if it fails), then whether it was
  allowed by its auth events, by the state before it, and by the current state; failing the last
  makes it "soft failed".
- **State resolution** decides the room's state when branches of the graph meet, such as two
  different names set at once. Room version 12 (2025) brought version 2.1 of it.
- **Server keys** are at `GET /_matrix/key/v2/server`, with `old_verify_keys` (each with an
  expiry) and `valid_until_ts`, which receivers cap at seven days. Notary servers vouch for other
  servers' keys, even ones that are offline.
- **Requests between servers** carry `Authorization: X-Matrix origin=…,destination=…,key=…,sig=…`,
  an Ed25519 signature over the method, URI, origin, destination and body. There's no timestamp or
  nonce in what's signed.
- **Finding a server:** `/.well-known/matrix/server` (cached for a day by default), then SRV
  records, then port 8448, with a certificate from a known authority.
- **Sending:** `PUT /_matrix/federation/v1/send/{txnId}` with at most 50 events and 100 EDUs
  (typing, presence, receipts: ephemeral, with no id or place in the graph). "The sending server
  must wait and retry for a 200 OK response before sending a transaction with a different txnId."
- **Joining** goes through `make_join` and `send_join` with a server already in the room, and "can
  potentially involve anywhere from two to four homeservers". **Catching up** uses `/backfill`,
  `/get_missing_events` (a "breadth-first walk of the prev_events"), `/state` and `/state_ids`.
- **Media** is fetched, signed, from the server that holds it
  (`/_matrix/federation/v1/media/download`), since v1.11 (2024).
- **Room versions** have "no implicit ordering"; changing auth rules "would cause older servers to
  potentially end up in a split-brain situation", so rooms are upgraded into new ones.
- **Something close to a host has appeared.** Since v1.18 a room can name a **Policy Server**
  whose signature every event needs; such servers "are not required to track the DAG". And Matrix
  concedes that "in practice the creator's server can already effectively control a room by
  backdating events"; room version 12 gives room creators unlimited power.

**Why it's heavy:**
- Matrix's own FAQ: "Matrix's architecture makes homeservers orders of magnitude harder than
  clients or bridges."
- **State resolution had flaws for years.** Project Hydra (2025) fixed "state resets", where "a
  malicious participating homeserver" could corrupt a room's state (CVE-2025-49090), symptoms
  including "users being re-added into a room they have left". The work began in 2022 and was
  "paused" for "lack of funding". The fix needed a release from every server at once (Synapse,
  Dendrite, Conduit, Continuwuity, Tuwunel, ejabberd, Rocket.Chat), "the first coordinated upgrade
  since Matrix 1.0 back in 2019", and existing rooms had to be upgraded. Servers that "federate in
  private trusted networks" weren't affected.
- **Joining big rooms was slow:** Matrix HQ took "upwards of 12 minutes … now down to about 30
  seconds" with partial joins, which meant changing code that assumed "we either had all the state
  for a room, or none of it". While partly joined, Synapse enforces no soft failures, and an
  accepted event can later be rejected.
- **Servers are scarce:** Synapse runs 76% of servers. Dendrite is "in maintenance mode, meaning
  only security fixes". In December 2025 Conduit-derived servers could be made "to
  cryptographically sign arbitrary membership events" (CVE-2025-68667, scored 9.9).
- **Running it costs:** Element says each Synapse worker gets one core, and at 40 events a second
  uses about a quarter of it just keeping up. A Continuwuity contributor: "Matrix is a very chatty
  protocol", over 15 million requests a week across five servers (third party).
- **On Workers specifically:** Cloudflare published a demo homeserver on Workers in January 2026.
  Matrix's reply: it "doesn't model rooms as a replicated graph of events; it doesn't check
  permissions or uphold power levels". The hard part is exactly what the demo left out.
- **Its size:** the server-server page alone is about 200,000 characters, before the twelve room
  versions. Matrix 2.0 is expected "in the next few weeks".

## 4. XMPP and ActivityPub, for contrast

**Sources:** [RFC 6120](https://www.rfc-editor.org/rfc/rfc6120),
[XEP-0220 (dialback)](https://xmpp.org/extensions/xep-0220.html),
[XEP-0178](https://xmpp.org/extensions/xep-0178.html),
[XEP-0045 (MUC)](https://xmpp.org/extensions/xep-0045.html),
[XEP-0369 (MIX)](https://xmpp.org/extensions/xep-0369.html),
[XEP-0313 (MAM)](https://xmpp.org/extensions/xep-0313.html),
[ActivityPub](https://www.w3.org/TR/activitypub/) (all primary); the Social Web Community Group's
reports on [HTTP signatures in ActivityPub](https://swicg.github.io/activitypub-http-signature/)
and [moving to RFC 9421](https://swicg.github.io/activitypub-http-signature/RFC9421), and the
Fediverse Enhancement Proposals [FEP-1b12](https://codeberg.org/fediverse/fep/src/branch/main/fep/1b12/fep-1b12.md),
FEP-171b and FEP-5219 (community).

- **XMPP between servers:** found by SRV record (port 5269), TLS then SASL EXTERNAL with
  certificates (XEP-0178). Many servers still use dialback, which "does not provide strong
  authentication and is subject to DNS poisoning attacks".
- **XMPP group chat (MUC, XEP-0045) is the host model.** A room is `room@service`, where the
  service "is the hostname at which the multi-user chat service is running". Messages are
  "addressed to the room itself … then reflected to all occupants" on whatever server they're on.
  History comes from the room's archive (MAM, XEP-0313). Its intended successor, MIX (XEP-0369),
  keeps history on each member's own server instead, but has been Experimental since 2020 and needs
  every member's server to support it.
- **ActivityPub** delivers by POSTing to each recipient's inbox, "asynchronously" and with retries.
  The spec admits "there are no strongly agreed upon mechanisms for authentication". The fediverse
  signs with draft-cavage-12, "incompatible with the released version" (RFC 9421), and is moving
  by "double-knocking": try one, retry with the other. There's no ordering or history sync.
- **Its group proposals are also host-shaped:** FEP-1b12 (final, 2023) has a Group actor
  "distribute content among its followers"; FEP-5219 (a draft from June 2026, "inspired by
  XEP-0045") covers group chats and says "The operators of the server where a group actor is
  hosted have super-admin privileges."

## 5. Mattermost, Rocket.Chat and Zulip

**Sources:** Mattermost's
[connected workspaces](https://docs.mattermost.com/administration-guide/onboard/connected-workspaces),
[site configuration](https://docs.mattermost.com/administration-guide/configure/site-configuration-settings.html)
and [zero trust](https://docs.mattermost.com/security-guide/zero-trust) pages, and its source,
`server/platform/services/remotecluster` and `sharedchannel` in
[mattermost/mattermost](https://github.com/mattermost/mattermost) (primary).
Rocket.Chat's [releases](https://github.com/RocketChat/Rocket.Chat/releases),
[its 2020 federation guide](https://web.archive.org/web/20201125131845/https://docs.rocket.chat/guides/administrator-guides/federation)
(archived), its posts on [the shift to native federation](https://rocket.chat/blog/federation-at-rocket-chat-the-shift-to-a-native-solution)
and [federation as a built-in standard](https://rocket.chat/blog/delivering-matrix-federation-as-a-built-in-standard)
(June 10, 2026), and its docs on [configuration](https://docs.rocket.chat/docs/federation-configuration)
and [capabilities](https://docs.rocket.chat/v1/docs/federation-architecture-and-capabilities)
(primary); [Matrix welcoming Rocket.Chat](https://matrix.org/blog/2022/05/30/welcoming-rocket-chat-to-matrix)
(third party). Zulip's [issue #356](https://github.com/zulip/zulip/issues/356),
[guests](https://zulip.com/help/guest-users), [Matrix bridge](https://zulip.com/integrations/matrix)
and [features](https://zulip.com/features) (primary).

**Mattermost: its own protocol, both servers reachable.**
- Enterprise plans only (Entry, Enterprise, Enterprise Advanced), from v10.2.
- **Connecting:** an admin makes "a password-protected AES 256-bit encrypted code blob"
  (`/secure-connection create`), valid 48 hours, and sends it and the password to the other admin
  "separately", outside Mattermost. The other admin accepts it, and their server calls back to
  confirm.
- **Trust is a shared secret, not a signature:** each side keeps a token for each direction, sent
  in headers on every request, with no timestamp or nonce; it relies on TLS.
- **Both servers must reach each other.** "Ensure the remote Mattermost instance can access your
  Mattermost workspace URL." Each pushes changes to the other and pings it every minute; a server
  silent for five minutes is offline. No pull mode was found. Mattermost describes it as working
  "over HTTPS/VPN".
- **Ownership:** the hosting server marks the channel `Home`. "A channel shared by a host
  organization cannot be shared from the receiving organization to another organization." A share
  can be read-only: "Remote members can't post or reply".
- **What syncs:** posts, threads (the parent before its replies), reactions, edits, deletes,
  files, profile pictures, statuses. Post ids are kept across servers, and a server accepts edits
  and deletes only for posts that came from the server sending them. DMs, membership sync and
  syncing every user (for mentions) came in v10.10, each behind a feature flag. "A channel's
  permissions and access continues to be governed by each server separately."
- **Outsiders** become "synthetic users", `alice:remote-workspace`, their email addresses replaced.
- **Catching up:** a cursor per remote (last post created and updated), 50 posts at a time, three
  retries 15 seconds apart. After five minutes apart, a system message says so, and "a full
  synchronization will happen" when connected again.
- **Ending:** since v10.10, removing a shared channel from a connection deletes it "from both the
  local and remote Mattermost servers". Before, the channel kept working locally.

**Rocket.Chat: its own protocol, then Matrix, three times over.**
- **2019 (1.0):** its own federation, with servers found by DNS SRV records and public keys in TXT
  records, or a central hub.
- **2022 (4.7):** Matrix through a bridge in front of a separate Synapse.
- **May 2025:** the bridge deprecated. Synapse "struggled to deliver production-grade performance
  at scale", two databases caused "Syncing issues, increased infrastructure costs", and
  "federation was almost entirely Rocket.Chat-to-Rocket.Chat".
- **October 2025 to April 2026 (7.11 to 8.3):** "native federation": their own Matrix server
  inside Rocket.Chat. November 2026 (9.0) removed the old federation and the bridge, and added an
  experimental native XMPP server.
- **In their words** (June 2026): they left their own protocol because "a credible federation
  protocol needs a community around it, not a single vendor maintaining it in isolation". On
  building Matrix themselves: "The hardest part during alpha was protocol state… the room can enter
  a state it cannot recover from"; "you need roughly 30 to 40 percent of the engine working before
  integration tests are even useful"; "The first features we built… were not protocol features,
  but queues and throttling." Embedding Dendrite instead "ended when upstream development on
  Dendrite was deprioritized".
- **What it takes now:** a premium license with a federation add-on, a public name reachable over
  TLS, an Ed25519 key made outside Rocket.Chat, and `/.well-known/matrix/server` when names differ.
  Rooms go read-only if the license lapses. No end-to-end encryption across servers, and roles
  don't map onto Matrix's power levels.

**Zulip: doesn't federate.**
- The issue asking for it (#356) has been open since December 2015. Its maintainer, Tim Abbott, in
  2018: "Zulip will probably eventually have XMPP style federation, though a lot of care needs to
  go into such a feature with an auto-discovery model to avoid creating other problems (E.g. spam
  vectors)… I have no plans to work on this personally."
- Instead: guests, "a good choice for contractors or customers"; a bot that mirrors one topic to
  one Matrix room; and Matterbridge.

## 6. How servers prove who they are

**Sources (all primary):** [RFC 9421](https://www.rfc-editor.org/rfc/rfc9421),
[RFC 9530](https://www.rfc-editor.org/rfc/rfc9530), [RFC 8032](https://www.rfc-editor.org/rfc/rfc8032),
[RFC 8615](https://www.rfc-editor.org/rfc/rfc8615); Matrix's
[spec source](https://github.com/matrix-org/matrix-spec); Mastodon's
[security docs](https://docs.joinmastodon.org/spec/security/) and
[source](https://github.com/mastodon/mastodon); the AT Protocol's
[XRPC](https://atproto.com/specs/xrpc), [DID](https://atproto.com/specs/did),
[label](https://atproto.com/specs/label) and
[account migration](https://atproto.com/guides/account-migration) pages.

- **RFC 9421, HTTP Message Signatures** (February 2024):
  - A signature covers chosen parts of a request: `@method`, `@target-uri` (the whole URI), any
    headers. Its parameters are `created` (recommended), `expires`, `nonce` ("A random unique
    value"), `alg`, `keyid` and `tag` (§2.3).
  - `ed25519` is a registered algorithm, signing "with no prehash function" (§3.3.6).
  - It doesn't cover the body. To protect it, sign a `Content-Digest` header and check it "against
    the actual received content" (§7.2.8).
  - Each application "MUST specify" which parts it requires, how keys are found, and which
    algorithms it allows (§1.4). Maximum age and nonce uniqueness are left to it too (§3.2.1).
  - Against key and algorithm confusion, use "static configuration" rather than trusting `alg`
    from the request (§7.3.4, §7.3.6).
- **RFC 9530, Digest Fields:** `Content-Digest: sha-256=:…:`. It replaces RFC 3230's `Digest`, and
  warns that signing the digest without the content type "can expose the communication to
  tampering" (§6.3).
- **Ed25519 (RFC 8032):** 32-byte public keys, 64-byte signatures, and "a unique random number for
  each signature is not required". It's in Workers' Web Crypto (section 8).
- **RFC 8615** reserves `/.well-known/` for documents like a server's keys.
- **How others publish and rotate keys:**
  - **Matrix:** current and old keys, the old with expiry times, cached at most seven days; notary
    servers vouch for others' keys. Requests are signed, but without a time or nonce.
  - **Mastodon:** the key is on the actor (`actor#main-key`). Under draft-cavage the `Date` must be
    "within the past 12 hours". RFC 9421 arrived in 4.4 and is on by default in 4.5, requiring
    `created`, `@method`, `@target-uri` and a signed `Content-Digest`. Its code allows an hour of
    clock skew, defaults signatures to expire five minutes after `created`, and, when a check
    fails, fetches the key again once before refusing.
  - **AT Protocol:** short JWTs between services ("60 seconds is a good token lifetime", since
    "revocation is not implemented"), with a `jti` nonce, the key found in the DID document. After
    a key changes, services should "refresh their cache when they encounter errors", or requests
    "could fail for up to 24 hours". `did:web` has no way to recover "from loss of control of the
    domain name".
  - **Cloudflare's Web Bot Auth:** RFC 9421 with Ed25519, keys published as JWKs at
    `/.well-known/http-message-signatures-directory` (section 8).

**Common lessons:** sign a time and a nonce, refuse old signatures, sign a digest of the body,
publish several keys with expiry times, and when a signature fails, fetch the keys once more
before refusing.

## 7. What yaklet has today

- **One server is one Worker with two kinds of Durable Object** (`crates/server/src/lib.rs`):
  - the **Directory**, a single object holding accounts, sessions, workspaces, members and
    invitations (`directory.rs`);
  - one **Workspace** object per workspace, holding its channels, messages, reactions, pins and
    every open WebSocket, in its own SQLite (`workspace.rs`).
- **Sign-in is by email code;** a session is a bearer token the Directory knows. Before anything
  reaches a workspace, the Worker asks the Directory who is calling and passes their identity on.
  Nothing today lets another server, rather than a person, call in.
- **Ids are local.** A message's id "increases with every message in a workspace" (`Message.id`, an
  SQLite autoincrement); people and channels have random 16-hex ids. Nothing is unique across
  servers.
- **Mentions are found by name** among the people who can see the channel (`find_mentions`), and
  stored as user ids.
- **Files and images** are in R2, recorded by the workspace, and served at
  `/workspaces/{id}/images/{id}` and `/files/{id}` to people who can see their channel.
- **Guests already exist** (`api::GuestAccess`): someone from outside is invited into your
  workspace, signs in to your server, and sees only the channels they're added to. That covers one
  outside person. It doesn't cover two companies that each keep their own server, accounts and
  history.
- **Agents are members** with an owner (`Person.agent`), run by the owner's app, which dials out
  over the workspace's socket (`ClientMsg::Host`). Their answers grow as they work
  (`ClientMsg::Progress`).
- **The app talks JSON over one WebSocket per workspace,** with `#[serde(default)]` on new fields,
  so older and newer apps get along. The Directory already has an **outbox** that keeps what a
  workspace still has to be told and retries it from an alarm.
- **Where a server can be:**
  - yaklet's hosted service (`HOSTED = "true"`), many workspaces, reachable from the internet;
  - a company's own Cloudflare account, one workspace, reachable;
  - a development server under `wrangler dev` on `localhost`, which nothing on the internet can
    reach, though it can reach out.

## 8. What Cloudflare allows

**Sources (all primary):** Cloudflare's docs on
[Durable Objects and WebSockets](https://developers.cloudflare.com/durable-objects/best-practices/websockets/),
[the lifecycle of a Durable Object](https://developers.cloudflare.com/durable-objects/concepts/durable-object-lifecycle/),
[alarms](https://developers.cloudflare.com/durable-objects/api/alarms/),
[Durable Objects pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/),
[Workers limits](https://developers.cloudflare.com/workers/platform/limits/),
[Queues pricing](https://developers.cloudflare.com/queues/platform/pricing/) and
[the changelog entry putting Queues on the Free plan](https://developers.cloudflare.com/changelog/post/2026-02-04-queues-free-plan/),
[Web Crypto](https://developers.cloudflare.com/workers/runtime-apis/web-crypto/),
[Web Bot Auth](https://developers.cloudflare.com/bots/reference/bot-verification/web-bot-auth/),
[errors](https://developers.cloudflare.com/workers/observability/errors/) and
[custom domains](https://developers.cloudflare.com/workers/configuration/routing/custom-domains/);
and the `worker` crate 0.9 that yaklet builds with.

- **Accepting sockets is cheap; opening them isn't.**
  - A Durable Object that accepts WebSockets with the Hibernation API can sleep while they stay
    open, and isn't billed for duration while idle. yaklet's app sockets work this way.
  - "Hibernation is only supported when a Durable Object acts as a WebSocket server. Outgoing
    WebSockets do not hibernate." An open outbound socket "prevents eviction for up to 15
    minutes", and further traffic extends it.
  - So the side that **accepts** a server-to-server socket pays almost nothing while it's quiet;
    the side that **dials** keeps its object in memory and pays for the time.
  - Workers can dial: workers-rs has `WebSocket::connect(url)`.
- **What an always-open outbound socket costs.** Duration is billed at 128 MB per object. The Free
  plan includes 13,000 GB-s a day; one object awake all day is 0.128 × 86,400 ≈ 11,000 GB-s, most
  of that. The Paid plan includes 400,000 GB-s a month, then $12.50 per million: awake all month is
  about 330,000 GB-s, so about $4 a month once other use has spent the allowance. Holding it only
  while someone in the workspace is online costs a fraction of that. With no traffic for 15
  minutes the object may be evicted and the socket dropped, so the dialing side pings.
- **Alarms:** one per object, "guaranteed at-least-once execution", retried with exponential
  backoff from 2 seconds, up to 6 times. Several timers share it by keeping a schedule in storage,
  as yaklet's workspace already does for emails and clean-up. Handlers must be safe to run twice.
- **Subrequests:** the Free plan allows 50 external subrequests per invocation (Paid, 10,000 by
  default). A host that **pushes** each event to every other server spends one per server per
  event; one that is **dialed** spends none, since it writes to sockets it accepted.
- **Queues are on the Free plan now** (since February 4, 2026): 10,000 operations a day, messages
  kept 24 hours (Paid: 4 days by default, up to 14). Useful for retries, but an outbox table and the
  alarm do the same job without a new binding, and work in `wrangler dev` alike.
- **Ed25519 is in Web Crypto** in Workers (sign, verify, generate, import, export), so servers can
  sign and check requests without a library. Cloudflare's own **Web Bot Auth** signs bots' requests
  with RFC 9421 and Ed25519, and publishes keys at `/.well-known/http-message-signatures-directory`,
  a format from an IETF draft
  ([draft-meunier-http-message-signatures-directory](https://datatracker.ietf.org/doc/draft-meunier-http-message-signatures-directory/),
  primary, still a draft): the same recipe proposed below, already running at Cloudflare's scale.
- **Reaching each other:**
  - A deployed server runs on Cloudflare's network, so it can't call a development server on
    someone's `localhost`. A development server can call out to any public address.
  - A Worker fetching another Worker **on the same zone** fails (error 1042) unless the target is
    on a Custom Domain, or the caller sets `global_fetch_strictly_public`. Active Test's API is on
    a Custom Domain (`active-test-api.yaklet.app`), so a second test server on yaklet.app can
    reach it.
- **CPU:** each request or socket message gets up to 30 seconds by default. Checking an Ed25519
  signature takes well under a millisecond, so signing every request is affordable.

## 9. What this means for yaklet

### Matrix, or a small protocol of our own

**Recommendation: a small yaklet protocol in which each shared channel has one host server that
orders it, and other servers keep replicas.** It's Slack Connect's ownership, XMPP MUC's shape,
and Mattermost's `Home` channel, built on the standards everyone uses for signing requests.

Why not Matrix:
- **Its central problem isn't ours.** Matrix exists so a room has no owner and survives any server
  leaving. That's what needs the event graph, auth on every event, state resolution and room
  versions, and it's where the hard bugs have been (section 3). yaklet's users want what Slack
  gives: a channel belongs to the company that made it, which decides who's in it and can end
  sharing. In a two-company channel, the owner's server going down for a while is an acceptable
  price for a far simpler system. Matrix itself is drifting toward a host, with Policy Servers and
  room creators' unlimited power.
- **It needs a server anyone can reach,** at a public name with a certificate, which a development
  server isn't. Ours only asks that of the host.
- **It doesn't fit the platform.** The one attempt on Workers left out the replicated graph and
  the permissions, the part that matters. A real homeserver in Rust exists in the Conduit family,
  but porting it into a Durable Object would make yaklet a Matrix server with a chat app attached.
- **The people who did it say what it costs.** Rocket.Chat needed "roughly 30 to 40 percent of the
  engine working before integration tests are even useful", and found its federation "almost
  entirely Rocket.Chat-to-Rocket.Chat" anyway, which is what yaklet's would be.

What Matrix would give, and what to do about it:
- **A community and other servers to talk to.** Rocket.Chat dropped its own protocol for exactly
  this: "a credible federation protocol needs a community around it". The answer for yaklet is to
  publish the protocol as a short, plain document with test vectors, keep it small enough that
  someone could write another server without a team, and leave room for a **Matrix bridge**
  later: a piece at the edge that mirrors a shared channel into a Matrix room, rather than
  yaklet rebuilt on Matrix.
- **A reviewed security design.** Borrow its pieces, which is what the design below does: Ed25519
  server keys with expiry, signed requests, signed media fetches, idempotent transactions,
  ephemeral typing kept out of history.

Why not Mattermost's way, which is the closest product: both servers must reach each other, and
trust rests on a shared bearer token with no time or nonce. Its ownership rules, `Home` channels,
read-only shares and "only the sending server edits its posts" are worth copying.

### The shape

```
guest server ──WebSocket, dialed out, signed──▶ host server (owns the channel, orders it)
     ▲                                                  │
     └──────── events in order, files on request ───────┘
```

- **A connection** joins two workspaces on two servers. It holds each side's pinned keys and
  each side's settings: files, agents, and later DMs.
- **A shared channel** belongs to one workspace, the **host**, which keeps the true copy and puts
  every event in order. The other workspace, the **guest**, keeps a replica.
- **The guest always dials the host.** The host never has to reach the guest, so a guest can be a
  development server or behind a firewall. A server that can't be reached can't host, except for
  servers that can reach it.
- **The host's workspace object accepts the guest's socket with the Hibernation API,** as it does
  the apps' sockets, so a quiet connection costs it nothing.

### Servers and their keys

- **A server's name is its API's address,** such as `api.acme.com` or the hosted service's. A
  person is `<user_id>@<server>`: user ids are unique on a server, since accounts live in its one
  Directory.
- **Each server has an Ed25519 key pair,** made the first time it's needed and kept in the
  Directory, sealed with `VAULT_KEY` like the vault's secrets.
- **`GET /.well-known/yaklet`** (RFC 8615) says who the server is, which protocol versions and
  features it speaks, and its public keys as JWKs, each with an id and an expiry.
- **Every request between servers is signed with RFC 9421,** `alg="ed25519"`, covering
  `@method`, `@target-uri` and, with a body, `content-digest` (RFC 9530), with `created`,
  `expires` at most five minutes on, a `nonce`, and a `keyid`. The receiver remembers nonces until
  they expire, to refuse replays. The guest's WebSocket upgrade is signed the same way; frames on
  the open socket are protected by TLS and not signed one by one.
- **Keys are pinned per connection.** Accepting an invitation records the guest's keys on the
  host, and the host's on the guest, and from then on only those count. A new key is announced over the connection, signed by a pinned one;
  old keys stay valid until their expiry, as Matrix's `old_verify_keys` do. A reachable server's
  well-known document is a second check, not the only one.
- **A development server has no public name.** It goes by its address on the computer, such as
  `localhost:8787`, and its key, and others show it as unverified. Only another development server
  can reach it, so to a deployed server it can only ever be a guest. Plain `http://` and
  `localhost` addresses are allowed only on development servers, with the guard the code-free
  sign-in already has (`DEV_TOOLS` and a request from localhost).

### Who connects to whom

- **While anyone in the guest workspace is online,** its object holds the socket open: it knows,
  since it has their apps' sockets. Events arrive as they happen.
- **When nobody is,** it closes the socket and wakes every few minutes from its alarm to catch up
  over HTTP (`GET …/events?after=<seq>`), so mentions still notify and missed-message emails still
  go out. This keeps an outbound socket, which never hibernates, from keeping the object awake all
  day (section 8).
- **Later, a guest that can be reached** may give the host an address to push to. The host then
  sends events, or just a signed nudge to come and fetch them, from an outbox retried by its alarm,
  as the Directory's outbox works today. The guest needs no open socket at all. This is an
  optimisation; the pull path works everywhere.
- **Developing it:** two `script/dev` servers on different ports can share a channel, the guest
  dialing `http://localhost:8787`. A development server can host for the internet only through a
  tunnel, such as `cloudflared tunnel --url`.

### Invitations and approval

Following Slack, with both sides' owners or admins in the loop:

1. **On the host,** someone who may manage the channel (its creator, an owner or an admin)
   chooses **Share with another organization**, if the workspace allows it. They choose what the
   other side may do and how much history it sees (from now, the last 30 days, or all), and get a
   link with a single-use code, valid for seven days. yaklet can email it, as it does invitations.
2. **On the guest,** someone pastes the link. Their server fetches the host's well-known document
   and the invitation, which shows only the host workspace's name, the channel's name and topic,
   who invited them, and the terms.
3. **If they aren't an owner or admin, it's a request** to their owners and admins, shown in the
   workspace's settings. Whoever approves picks the channel's local name, such as `#acme-launch`,
   and who's in it. On the guest side a shared channel is private: only the people added see it,
   as Slack's `external_limited` channels are.
4. **The guest's server accepts** with a signed request carrying its keys, its workspace's name,
   its versions and features, and its terms (below). The code is spent and the host pins the keys.
5. **The host's owners or admins approve,** unless the inviter was one. Then the guest dials in.

Codes are long random tokens, and looking them up is limited per address, as sign-in codes are.
Sharing another channel between the same two workspaces reuses the connection: a new invitation,
but no new keys. Each side has a **Connections** page listing who it's connected with, what's
shared, when each last caught up, and buttons to pause or end a share or the whole connection.

### People from elsewhere

- **Only people in shared channels cross, never a workspace's whole list,** and only their name
  and picture to begin with, as Slack's default is. Never their email address.
- **On the other server, an outsider is a `Person`** with a local id made from their global one,
  and a new field saying which server and workspace they're from. Apps show that workspace's name
  as a badge beside their name, as Slack shows the other organization's icon. Apps from before
  the field show them as members; servers and apps ship together often enough that this is
  acceptable.
- **Pictures:** everything bytes-shaped lives on the host or comes from it. A guest pushes its
  people's pictures to the host; the guest fetches the host's people's pictures from the host.
- **Mentions:** the author's server finds `@Name` among everyone in the channel, outsiders
  included, and sends the global ids with the message. Each server notifies its own people among
  them, counts their unread mentions and emails them, as now. A server ignores a mention of anyone
  not in the channel. `@channel` and `@here` notify only the author's own side at first.
- **Leaving:** someone removed from their workspace is sent as removed, and stays a name and a
  face on what they said, as `Person.removed` does now.
- **Not at first:** status, bio, presence and typing. Typing could later be a frame on the socket
  that's never stored, as Matrix sends it outside the room's history.

### Events

Everything in a shared channel is an event, sent as one JSON object:

```json
{"v": 1, "id": "01JDA7Q3V8M4K2N6P0R5S9T1WX", "seq": 1042, "channel": "sc_6f1d…",
 "author": "a1b2c3d4e5f60718@api.acme.com", "at_ms": 1763900000000,
 "type": "message", "body": "Ship it Friday?", "parent": "01JD9…", "mentions": ["…"]}
```

- **`id` is made by the author's server,** 128 random bits or a ULID. The host takes each id once:
  sending it again gets the first one's answer, so retrying is always safe, as `client_id` is for
  apps now.
- **`seq` is given by the host,** one more than the channel's last. Every server applies events in
  `seq` order; a gap means asking for what's missing. The host stamps `at_ms` as it accepts the
  event, as a server stamps messages now.
- **Types at first:** `message`, `edit`, `delete`, `react` (on or off), `member` (joined, left,
  removed), `channel` (name, topic, archived) and `person` (name, picture). Later: `pin`,
  `previews`, files, and agents' progress.
- **What the host checks,** as it would for an app: the author belongs to the server that sent
  it, and is in the channel; the same limits as local messages (`MAX_BODY_CHARS` and the rest);
  edits and deletes come only from the author's own server, Slack's rule, except that the host's
  owners and admins can delete any message in their channel.
- **Threads** point at their parent's event id. **Reactions** are a set of (message, emoji,
  person), so applying one twice changes nothing.
- **Each server keeps its own message ids,** mapping event ids to its local `Message.id`, so apps
  and every existing route keep working unchanged.
- **Sending while the host can't be reached:** the guest keeps the message as sending, as the apps
  keep messages that haven't arrived, and sends it again with the same id when the socket is back.
  It never posts first and reorders later.

### Catching up, and limits

- **The guest remembers the last `seq` it applied** in each channel, and says so when it connects;
  the host replays from there. The guest acknowledges as it goes.
- **The host keeps a log** of each shared channel's events. Once every connected server has
  acknowledged an event and it's 30 days old, it can be trimmed. A server further behind than the
  log reaches gets a snapshot instead: the channel as it is, its latest messages, and a note that
  older history may be incomplete.
- **Limits per connection:** events a minute, file bytes a day, people added. Past them, events
  are refused with a reason the guest's apps show.
- **Moderation:** the host's owners and admins can delete any message, take an outsider out of
  the channel, pause the connection (the channel turns read-only for the other side), or end it.
  The guest's owners and admins can take their own people out, or end it from their side.
- **A server never fetches an address the other server gives it,** other than that server's own,
  so the protocol can't be used to make it call elsewhere.

### Files and images

- **The bytes live with the host.** A guest's person uploads to their own server as now; their
  server pushes the file to the host, signed, before sending the message that carries it.
- **The guest copies each file from the host** when its message arrives, from its alarm, within a
  size limit per connection, and keeps it in its own R2. Its apps only ever talk to their own
  server, and its copy of the history stays whole if the connection ends.
- **That's more generous than Slack,** where "Files added by members from other organizations
  will no longer be accessible" once an organization is removed. A host that wants Slack's rule
  can stop guests copying: they then fetch each file when someone opens it, and lose them when the
  share ends.
- **Either side can turn files off** for a connection, as Slack's admins can.
- **Link previews** are made by the host, as for its other channels, and sent as events; their
  pictures are copied like files.

### Agents

- **Agents cross as people,** with an agent badge and their owner's name.
- **Each side decides, per connection, and both start off:**
  - "Our agents may take part": they can be added to shared channels and read them.
  - "The other side's agents may post here": the host enforces it for its channels. A guest can't
    stop the host's agents in the host's channel; it can only decline to connect, or leave.
- **What no server can enforce** is what the other does with messages once they're there. So each
  side's terms can say "don't give our messages to AI". yaklet servers honor it by leaving that
  side's messages out of what their agents can read (history, threads, search), and both sides'
  apps show it. That's trust between companies, not cryptography, as with Slack's eDiscovery,
  where every organization can read the whole channel.
- **An agent's answer grows as it works.** Its steps stay on its own server, since they can show
  commands and files. The other side gets the text, sent at most every few seconds and once
  finished.
- **An agent uses its own workspace's models and integrations,** billed there; never the other
  side's.

### Ending a share, and what each side keeps

- **Either side's owners or admins can end** a share of one channel, or the whole connection.
- **The host keeps its channel.** The guest keeps a read-only copy, marked "Acme stopped sharing
  this on …", as Slack's guest keeps a frozen copy with a new id. Outsiders show as no longer
  connected, with their names on what they said.
- **Neither side can delete the other's copy.** Deletes made while connected are passed on and
  applied; after the end, nothing is.
- **Retention, when yaklet has it,** applies to each side's own copy, as Slack's does.
- **A workspace's export** includes its shared channels, with outsiders named.

### Versions

- **The well-known document and the socket's `hello`** both list the versions and features each
  server speaks. They use the highest version both have, and only features both list. The host
  sends nothing of a feature the guest didn't list.
- **Within a version, changes only add:** new fields with defaults, as the app protocol does with
  `#[serde(default)]`, and new event types, which a server that doesn't know them skips, as
  [OpenComputer's](opencomputer-cloud-agents.md) gateway and hosts ignore unknown messages. A change in meaning is a new version,
  and servers keep speaking the one before for a good while, since self-hosted servers update
  when their owners get to it.
- **The protocol lives in `crates/protocol`,** beside `api.rs`, documented well enough for someone
  to write another server.

### Where it goes in the code

- **The Worker** routes `/.well-known/yaklet` and `/federation/v1/…`, and checks signatures
  against the keys the Directory has pinned, as `authorize` checks sessions now. It passes the
  workspace a peer identity, as it passes `Identity`.
- **The Directory** keeps the server's key, connections (which workspace, which server, pinned
  keys, state, settings), pending invitations and approvals, and recent nonces.
- **The Workspace object** keeps shared channels, the event log and the id map, accepts guests'
  sockets as a host, and holds its socket and its catch-up schedule as a guest, on the alarm it
  already shares between emails and clean-up.
- **No new Cloudflare products:** no Queues, no new Durable Object class. It fits the Free plan,
  as long as guests hold their sockets only while someone's online.

### Phases

1. **Two servers, one channel, text** (the smallest useful version):
   - server keys, `/.well-known/yaklet`, and RFC 9421 signatures, tested against the RFC's own
     examples;
   - invitation links from the host, accepted on the guest with its owners' or admins' approval,
     and the host's when the inviter wasn't one;
   - messages, threads, edits, deletes and reactions; mentions and notifications for each side's
     own people;
   - outsiders with a name, picture and badge;
   - the guest dialing out while someone's online, catching up from its alarm otherwise;
   - ending a share, leaving read-only copies;
   - two development servers sharing a channel.

   Not yet: files (attaching is hidden in shared channels), agents (they can't be added), DMs,
   typing, presence.
2. **Making it whole:** files and images, link previews, pins, history on sharing, the
   Connections page with pause and limits, and exports.
3. **Agents and people:** agents in shared channels with both sides' consent; DMs and group DMs
   with people you already share a channel with, as Slack allows without an invitation; typing.
4. **Wider:**
   - **More than two organizations in a channel.** The host relays, and each event gains its
     author's server's signature, so a third server can check the host didn't put words in
     anyone's mouth: the one thing a host could otherwise forge.
   - **Pushing to guests** that can be reached, so they need no open socket.
   - Key rotation in the settings, and retention per side.
   - **A Matrix bridge,** if people ask to talk with Matrix users: an application service at the
     edge, not the core.
