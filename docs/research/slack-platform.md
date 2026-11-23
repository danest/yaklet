# How Slack's developer platform works

Researched on 2026-11-23, for giving yaklet webhooks, an API and bots a workspace can add. We build
that next.

**Sources:**
- "Primary" means the product's own docs:
  - Slack's developer docs at docs.slack.dev (older links on api.slack.com reach the same pages)
    and Slack's help centre;
  - Microsoft Learn, and the docs of Mattermost, Rocket.Chat, Zulip and Discord;
  - Cloudflare's docs, for what yaklet runs on.
- Anything else is marked as a third party.
- Pages were read through fetch tools that summarise, asking for exact quotes for every number.
  Where a page didn't say something, this note says so. Nothing was built or run.

**In short:**
- A Slack app is a configuration: a bot user, the scopes it asks for, and the addresses Slack calls.
  Installing it gives a bot token (`xoxb-`) that acts as the bot, not as a person.
- Data moves three ways:
  - **Incoming webhooks:** a secret URL that posts to one channel.
  - **The Web API:** `POST https://slack.com/api/chat.postMessage` with a Bearer token. The answer
    is always `{"ok": …}`, with `error` when it fails.
  - **Events Slack sends out:** to a public URL, signed and retried three times. Or over a
    WebSocket the app opens itself, which Slack calls Socket Mode.
- Buttons, slash commands and shortcuts all work the same way. Slack POSTs, the app answers within
  3 seconds, and it gets a `response_url` and a `trigger_id` to follow up with.
- Mattermost, Zulip and Discord all accept Slack-format incoming webhooks. Compatibility pays most
  there.
- **For yaklet** (section 10):
  - Slack-compatible incoming webhooks;
  - a Slack-shaped API for about a dozen methods;
  - bots as members, like agents but owned by the workspace;
  - events delivered by the workspace's object on its alarm;
  - apps that dial in over a WebSocket, the way agents' hosts already do.

## 1. Apps, bots and tokens

**An app** is made at api.slack.com/apps, or from a manifest (below). It has a name and icon, the
scopes it wants, and its addresses: one for events, one for buttons and forms, one per slash
command, and the OAuth redirect. It may have a bot user.

**Tokens** ([tokens](https://docs.slack.dev/authentication/tokens)):
- **Bot, `xoxb-`.** "They're not tied to a user's identity; they're only tied to your app." The app
  stays installed even if the person who installed it is deactivated.
- **User, `xoxp-`.** "Write actions with user tokens are performed as if by the user themselves."
- **App-level, `xapp-`.** It represents the app across organizations. Socket Mode uses it to open
  connections (section 4).
- **Others:**
  - workflow tokens (`xwfp-`), which last 15 minutes;
  - configuration tokens, for the manifest API: "unique to a user and a workspace, but not an app";
  - service tokens, for the Slack CLI.
- **Rotation is optional** ([token rotation](https://docs.slack.dev/authentication/using-token-rotation)):
  - With it on, access tokens expire every 12 hours (`expires_in` 43,200) and carry an `xoxe.`
    prefix.
  - The app swaps a single-use refresh token (`xoxe-1-…`) at `oauth.v2.access` with
    `grant_type=refresh_token`.
  - "Token rotation may not be turned off once it's turned on."
- **Old kinds are gone:**
  - Legacy custom bots stopped on March 31, 2025: "API calls made by legacy custom bots will be
    rejected".
  - The real-time messaging (RTM) API is deprecated in favour of the Events API.
  - Classic apps were due to stop on November 16, 2026, but "We have paused any changes relating to
    classic apps at this time"
    ([changelog](https://docs.slack.dev/changelog/2024-09-legacy-custom-bots-classic-apps-deprecation)).

**Installing, OAuth v2** ([installing with OAuth](https://docs.slack.dev/authentication/installing-with-oauth)):
1. **The "Add to Slack" button is only a link** to `https://slack.com/oauth/v2/authorize`. It
   carries:
   - `client_id`;
   - `scope` (bot scopes, comma-separated) and `user_scope`;
   - `redirect_uri`, which "must use HTTPS" and match one configured for the app;
   - `state`;
   - `team`, a hint for which workspace.
2. **The person approves.** Slack sends them back with `code` and `state`. If `state` doesn't match,
   "consider the authorization a forgery". The code "expires after ten minutes."
3. **The app swaps the code** at `oauth.v2.access` with its `client_id` and `client_secret`. It gets:
   - `access_token` (the bot's), `scope`, `bot_user_id`, `app_id`, `team` and `enterprise`;
   - `authed_user`, holding a user token if it asked for user scopes;
   - if it asked for `incoming-webhook`, an `incoming_webhook` object with `channel`,
     `channel_id`, `configuration_url` and `url`
     ([webhooks](https://docs.slack.dev/messaging/sending-messages-using-incoming-webhooks)).
- **Scopes only grow.** "Each scope you request is additive". "There is no way to remove scopes
  from an existing token without revoking it entirely."
- The page doesn't mention PKCE.

**Scopes** are fine-grained and named `noun:verb`. Examples: `chat:write`, `chat:write.public`,
`chat:write.customize`, `channels:history`, `reactions:read`, `app_mentions:read`, `commands`,
`links:read`, `links:write`, `incoming-webhook`. Each event needs the scope that covers it
(section 4).

**Admin approval** ([help](https://slack.com/help/articles/222386767-Manage-app-approval-for-your-workspace)):
- "By default, members can install them without approval from a Workspace Owner."
- Owners can require approval. They then pre-approve or restrict apps, let members request apps,
  and name app managers.
- Approving a request approves "the scopes it will use to take actions in your workspace".
- Admins can also act through the API (`admin.apps.approve`).

**Manifests** ([guide](https://docs.slack.dev/app-manifests/configuring-apps-with-app-manifests),
[reference](https://docs.slack.dev/reference/app-manifest)):
- "YAML or JSON-formatted configurations bundles for Slack apps".
- **Where they're used:** paste one when creating an app; edit it in the app's settings; use the
  `apps.manifest.create/update/validate/export` methods; let the Slack CLI keep it in a project
  file. A link can open app creation with a manifest filled in (`new_app=1`).
- **The shape, shortened from the reference:**

```yaml
display_information: { name: Welcome Helper, description: Sends welcome messages. }
features:
  bot_user: { display_name: Welcome Helper Bot, always_online: false }
  slash_commands:
    - { command: /welcome, url: https://example.com/slack/slash/welcome, should_escape: false }
  shortcuts: [{ name: Send welcome, callback_id: send_welcome_shortcut, type: message }]
  unfurl_domains: [example.com]
oauth_config:
  scopes: { bot: [commands, chat:write], user: [reactions:read] }
  redirect_urls: [https://example.com/slack/auth]
settings:
  event_subscriptions:
    request_url: https://example.com/slack/events
    bot_events: [app_home_opened, message.im]
  interactivity: { is_enabled: true, request_url: https://example.com/slack/interactive }
  socket_mode_enabled: false
  token_rotation_enabled: false
```

**How bot messages look:**
- In events, "the presence of the `bot_id` and `bot_profile` fields" marks a bot's message
  ([bot_message](https://docs.slack.dev/reference/events/message/bot_message)).
- Slack's apps show an "APP" tag next to an app's name. That's from using Slack, not from a page
  read for this note.

## 2. Incoming webhooks

From [Sending messages using incoming webhooks](https://docs.slack.dev/messaging/sending-messages-using-incoming-webhooks):

- **A URL like `https://hooks.slack.com/services/T00000000/B00000000/XXXXXXXXXXXXXXXXXXXXXXXX`,**
  "specific to a single user and a single channel".
  - It's made in the app's settings, or handed out by the OAuth install with the `incoming-webhook`
    scope; the installer picks the channel.
  - For a private channel, they must be in it.
- **The payload is JSON:**
  - `text`, which is required; leaving it out gives `no_text`;
  - optionally `blocks` and `attachments`, at most 100 of them;
  - `thread_ts`, to reply in a thread.
- **What it can't do:**
  - "You cannot override the default channel... username, or icon". Those come from the app.
  - "Incoming webhooks do not allow you to delete a message after it's been posted."
  - It doesn't return the new message's `ts`, so you can't thread under it or edit it later
    without looking the message up.
- **Answers:**
  - Success is HTTP 200 with the plain text `ok`.
  - Errors use real HTTP statuses (400, 403, 404) with a short code: `invalid_payload`,
    `no_text`, `channel_not_found`, `channel_is_archived`, `action_prohibited`,
    `posting_to_general_channel_denied`, `no_service`, `too_many_attachments` and others.
- **Limits:**
  - "1 per second", with "Short bursts >1 allowed"
    ([rate limits](https://docs.slack.dev/apis/web-api/rate-limits)).
  - The URL "contains a secret", and "Slack actively searches out and revokes leaked secrets."
- **The older kind is what most tools still send.**
  [Legacy incoming webhooks](https://docs.slack.dev/legacy/legacy-custom-integrations/legacy-custom-integrations-incoming-webhooks)
  let the payload set `channel`, `username`, `icon_emoji` and `icon_url`. Mattermost accepts those
  fields today (section 9).

## 3. The Web API

From [Web API](https://docs.slack.dev/apis/web-api/):

- **Method style.** It's "HTTP RPC-style": `https://slack.com/api/METHOD_FAMILY.method`, "not a
  REST API". The families used most ([methods](https://docs.slack.dev/reference/methods)):
  - **`chat.*`:** `postMessage`, `update`, `delete`, `postEphemeral`, `scheduleMessage`,
    `getPermalink`;
  - **`conversations.*`:** `list`, `info`, `history`, `replies`, `members`, `join`, `open` (a
    direct message), `create`, `invite`;
  - **`users.*`:** `list`, `info`, `lookupByEmail`;
  - **`reactions.*`:** `add`, `remove`, `get`;
  - **`files.*`** (below);
  - **`auth.test`**, which "tells "you" who you are, even if you might be a bot"
    ([auth.test](https://docs.slack.dev/reference/methods/auth.test)).
- **Requests:**
  - Arguments come as a query string, as `application/x-www-form-urlencoded`, or, for "most write
    methods", as JSON with `Content-type: application/json`.
- **The token:**
  - It goes in `Authorization: Bearer`. "Tokens cannot be sent as a query parameter", nor in a
    JSON body.
  - The same page also still allows a `token` field in a form post.
- **Answers** always hold "a top-level boolean property `ok`":
  - when it fails, `error` holds "a short machine-readable error code";
  - when it succeeds, `warning` may hold a warning code.
  - Callers "should always check the value of the `ok` parameter"
    ([chat.postMessage](https://docs.slack.dev/reference/methods/chat.postMessage)).

**chat.postMessage** ([reference](https://docs.slack.dev/reference/methods/chat.postMessage)):
- **Arguments:** `channel`, and `text`, `blocks` or `attachments`.
  - Optional: `thread_ts`, `reply_broadcast`, `username`, `icon_emoji`, `icon_url`, `mrkdwn`,
    `unfurl_links`, `unfurl_media`, `metadata`, `link_names`, `parse`, `markdown_text`.
- **Scopes:**
  - `chat:write`;
  - `chat:write.public` to post where the bot isn't a member;
  - `chat:write.customize` to set the name and icon per message.
- **Length:**
  - "For best results, limit the `text` field to 4,000 characters."
  - Slack will "truncate messages containing more than 40,000 characters", with a
    `message_truncated` warning.
  - `markdown_text`, which takes standard markdown, is limited to 12,000 characters.
- **With blocks, `text` is the fallback** "to display in notifications", and what screen readers
  read.
- **The answer:** `{"ok": true, "channel": "C123ABC456", "ts": "1503435956.000247", "message":
  {…}}`. A message's id is its `ts`, a time with six decimals, unique within its channel.

**Formatting** ([formatting](https://docs.slack.dev/messaging/formatting-message-text)):
- `text` is Slack's own "mrkdwn", not markdown:
  - `*bold*`, `_italic_`, `~strike~`;
  - links as `<https://example.com|label>`;
  - mentions as `<@U123>`, `<#C123>`, `<!here>`, `<!channel>`, `<!everyone>`,
    `<!subteam^ID>`;
  - dates as `<!date^…|fallback>`.
- Only `&`, `<` and `>` are escaped.

**Pagination** ([pagination](https://docs.slack.dev/apis/web-api/pagination)):
- Lists take `cursor` and `limit` and answer with `response_metadata.next_cursor`. An empty string
  means the end; getting fewer than `limit` doesn't.
- "We recommend `100`-`200` results at a time". The maximum is 1,000 in general and 999 for
  `conversations.history`, which also takes `oldest`, `latest` and `inclusive`
  ([conversations.history](https://docs.slack.dev/reference/methods/conversations.history)).
- "Cursors expire", so they shouldn't be kept for hours.

**Rate limits** ([rate limits](https://docs.slack.dev/apis/web-api/rate-limits)):
- Limits are "per API method per workspace/team per app".
- **Tiers:** 1+, 20+, 50+ and 100+ per minute, plus "Special" for some methods.
- **chat.postMessage:** "1 message per second to a specific channel", with short bursts, and
  "several hundred messages per minute" across a workspace.
- **Over a limit:** "HTTP 429 Too Many Requests" and "a "Retry-After" header containing the number
  of seconds until you can retry."
- **Since May 29, 2025, apps sold outside the Marketplace are throttled harder.** New apps and new
  installs get 1 request a minute and 15 messages a request on `conversations.history` and
  `conversations.replies`. It's meant to "prevent bulk data exfiltration by unvetted
  applications". "Internal customer-built applications are not impacted"
  ([changelog](https://docs.slack.dev/changelog/2025/05/29/rate-limit-changes-for-non-marketplace-apps)).

**Files, "upload v2"** ([working with files](https://docs.slack.dev/messaging/working-with-files)):
1. `files.getUploadURLExternal` with `filename` and `length` returns `upload_url` and `file_id`.
2. The bytes are POSTed to `upload_url`.
3. `files.completeUploadExternal` with `files: [{id, title}]` and `channel_id` (or `channels`, and
   an `initial_comment`) shares the file. Without a channel, the file stays private.
- Slack scans each file for malware before it's shared.
- The old one-step `files.upload` stopped on November 12, 2025
  ([changelog](https://docs.slack.dev/changelog/2024-04-a-better-way-to-upload-files-is-here-to-stay)).
- The page gives no size limit.

## 4. The Events API and Socket Mode

From [Events API](https://docs.slack.dev/apis/events-api/):

- **Subscriptions.**
  - The app lists event types in its settings.
  - Bot events need "no additional scopes beyond bot"; other events "require a corresponding OAuth
    scope".
  - It only receives what its scopes cover.
- **Delivery.**
  - "One request, one event": an HTTP POST of JSON to the app's Request URL.
  - Or Socket Mode instead (below).
- **Checking the URL:**
  - When the URL is saved, Slack sends `{"token": …, "challenge": "3eZbrw1a…", "type":
    "url_verification"}`.
  - The app answers 200 with the challenge, as plain text, a form or `{"challenge": …}`
    ([url_verification](https://docs.slack.dev/reference/events/url_verification)).
- **The envelope:**
  - `type: "event_callback"`, `team_id`, `api_app_id`;
  - `event_id`, "globally unique across all workspaces";
  - `event_time` in seconds;
  - `authorizations`;
  - the `event` itself, with its own `type` and `event_ts`.
- **Signing** ([verifying requests](https://docs.slack.dev/authentication/verifying-requests-from-slack)):
  - Each request has `X-Slack-Request-Timestamp` and `X-Slack-Signature`.
  - The signature is `v0=` followed by the hex HMAC-SHA256 of `v0:<timestamp>:<raw body>`, keyed
    with the app's signing secret.
  - Use "the raw request body … before it has been deserialized".
  - Check that the time doesn't "differ from local time by more than five minutes".
  - Compare with an HMAC compare function, not plain equality.
  - The old `token` field is deprecated. Mutual TLS is offered on top.
- **The 3-second rule.** "Your app should respond to the event request with an HTTP 2xx within
  three seconds." Slack follows up to two redirects.
- **Retries:**
  - Up to 3, "nearly immediately", after 1 minute, and after 5 minutes.
  - Headers say which attempt and why: `x-slack-retry-num` and `x-slack-retry-reason`
    (`http_timeout`, `too_many_redirects`, `connection_failed`, `ssl_error`, `http_error`,
    `unknown_error`).
  - An app can refuse retries with `x-slack-no-retry: 1`.
- **When an app keeps failing,** its subscriptions are turned off if "more than 95% of delivery
  attempts within 60 minutes" fail. Apps with fewer than 1,000 events an hour are never turned off
  this way.
- **Volume:** "30,000 per workspace/team per app per 60 minutes". Past that, the app gets
  `app_rate_limited` events, one per minute it was limited.
- **Events most bots use:**
  - `message.channels`, `message.groups`, `message.im` and `message.mpim`, each needing the
    matching `*:history` scope
    ([message.channels](https://docs.slack.dev/reference/events/message.channels));
  - `app_mention`, needing `app_mentions:read`. "If your app is mentioned but not part of a
    conversation (and not invited to join), you won't receive an event", and direct messages
    aren't sent this way ([app_mention](https://docs.slack.dev/reference/events/app_mention));
  - `reaction_added` and `reaction_removed`, needing `reactions:read`, with `user`, `reaction`,
    `item {type, channel, ts}` and `item_user`
    ([reaction_added](https://docs.slack.dev/reference/events/reaction_added));
  - `member_joined_channel`, `channel_created`, `app_uninstalled` and `tokens_revoked`.

**Socket Mode** ([using Socket Mode](https://docs.slack.dev/apis/events-api/using-socket-mode)):
- **What it's for.** The app receives events and button clicks without a public address. That
  helps anyone "working behind a corporate firewall".
- **Connecting:**
  1. The app calls `apps.connections.open` with its app-level token.
  2. It gets a one-time URL, `wss://wss.slack.com/link/?ticket=…`.
  3. Slack sends `hello` once it's connected.
- **Each delivery is an envelope:** `envelope_id`, `type` (`events_api`, `interactive` or
  `slash_commands`), `payload` (what the HTTP body would have been) and
  `accepts_response_payload`.
  - The app acknowledges with `{"envelope_id": …}`, plus a `payload` where one is allowed.
  - It "still needs to acknowledge receiving each event so that Slack knows whether to retry."
- **Disconnects** come as `type: disconnect`:
  - `warning`, about 10 seconds ahead;
  - `refresh_requested`;
  - `link_disabled`.
  - The app must "handle connection refreshes once every few hours". `debug_reconnects=true`
    shortens connections to 360 seconds for testing.
- **Up to 10 connections at once;** "each payload may be sent to any of the connections".
- **Slack's advice** ([comparing](https://docs.slack.dev/apis/events-api/comparing-http-socket-mode)):
  - Socket Mode for developing and running locally, and for apps that can't take requests.
  - HTTP for production, because "short-lived connections … are inherently more reliable".
  - "Apps using Socket Mode are not currently allowed in the public Slack Marketplace."

## 5. Slash commands, buttons, modals, shortcuts and links

**Slash commands** ([implementing](https://docs.slack.dev/interactivity/implementing-slash-commands)):
- **What's sent.** Slack POSTs `application/x-www-form-urlencoded` with `team_id`, `channel_id`,
  `user_id`, `command`, `text`, `response_url`, `trigger_id` and `api_app_id`.
- **The answer** must come "within 3000 milliseconds", or the person sees `operation_timeout`.
  - It can be in the response body: `response_type` is `ephemeral` by default (only they see it),
    or `in_channel`.
  - Later messages go to `response_url`.
- Developers' commands "cannot … be invoked in message threads".
- An option turns `@` and `#` mentions in `text` into ids.

**Interactivity** ([handling user interaction](https://docs.slack.dev/interactivity/handling-user-interaction)):
- **One Request URL takes every click and form.** Each arrives as a form post with a `payload`
  field holding JSON. Types:
  - `block_actions` (a button or menu);
  - `view_submission` and `view_closed` (a modal);
  - `shortcut` and `message_action`.
- **A `block_actions` payload** ([reference](https://docs.slack.dev/reference/interaction-payloads/block_actions-payload)):
  - `user`, `team`, `channel`, `api_app_id`;
  - `container {type, message_ts, channel_id, is_ephemeral}`;
  - `message`, and `state.values` for any inputs;
  - `trigger_id` and `response_url`;
  - `actions: [{action_id, block_id, value, type, action_ts}]`.
- **Answer with 200 "within 3 seconds".**
- **`trigger_id`** opens a modal. It expires "in three seconds" and "may only be used once".
- **`response_url`** takes "up to 5 times within 30 minutes":
  - `replace_original` edits the message the button was on;
  - `delete_original` deletes it;
  - `response_type: in_channel` posts for everyone.

**Modals** ([modals](https://docs.slack.dev/surfaces/modals)):
- `views.open` takes a `trigger_id` and a view; `views.update` and `views.push` change it.
  "A modal can hold up to 3 views at a time".
- **Input blocks** collect text and choices.
- **On submit** the app answers within 3 seconds with a `response_action`: `errors` (by
  `block_id`), `update`, `push` or `clear`.
- `private_metadata` carries the app's own state through the modal.

**Shortcuts** ([implementing](https://docs.slack.dev/interactivity/implementing-shortcuts)):
- **Global shortcuts** are in the composer's shortcuts menu and in search.
- **Message shortcuts** are in a message's menu, and carry that message.
- Both send a `callback_id`, need the 3-second answer, and usually open a modal with the
  `trigger_id`.

**Link unfurling** ([unfurling](https://docs.slack.dev/messaging/unfurling-links-in-messages)):
- **By default** Slack "crawls the URL, looks for common OpenGraph and X … Card metadata". yaklet
  already does the same (`previews.rs`).
- **An app can own up to five domains.**
  - With `links:read`, it gets a `link_shared` event with `channel`, `message_ts`, `unfurl_id`,
    `source` (`composer` or `conversations_history`) and `links: [{domain, url}]`. The message
    itself isn't included.
  - It answers with `chat.unfurl` (`links:write`): a map from each URL to blocks.
- Changing domains means reinstalling the app. Without an app for a domain, the default preview
  applies.
- Posting with `unfurl_links` and `unfurl_media` false stops previews.

## 6. Block Kit

From [Block Kit](https://docs.slack.dev/block-kit/) and [blocks](https://docs.slack.dev/reference/block-kit/blocks):

- **The parts:**
  - Blocks are laid out top to bottom.
  - Block elements are usually interactive: buttons, menus, text inputs.
  - Composition objects are the text, options and confirmations inside them.
- **Surfaces:** messages, modals and the app's Home tab.
- **Blocks today:**
  - the long-standing ones: `section`, `header`, `context`, `divider`, `image`, `actions`,
    `input`, `rich_text`, `file`, `video`;
  - newer ones: `markdown`, `table`, `context_actions`, `alert`, `card`, `carousel`,
    `container`, `layout`, `data_table`, `data_visualization`, `plan`, `task_card`.
- "You can include up to 50 blocks in each message, and 100 blocks in modals or Home tabs."
- **A message carries `blocks` and a top-level `text`.** Screen readers and notifications use
  `text`, so it should say everything that matters. Or leave it out, and Slack builds it from the
  blocks.
- **Block Kit Builder** is a visual sandbox for designing them.

## 7. Agents in Slack

Slack added pieces for AI apps that line up with yaklet's agents.

- **Streaming** ([changelog, October 7, 2025](https://docs.slack.dev/changelog/2025/10/7/chat-streaming)):
  - `chat.startStream`, `chat.appendStream` and `chat.stopStream` let an app write its answer as
    it goes.
  - `appendStream` takes `markdown_text` (12,000 characters across the whole stream) or
    `chunks`, which can be task updates. It's Tier 4. A stream times out after 10 minutes, and
    appending doesn't extend it
    ([appendStream](https://docs.slack.dev/reference/methods/chat.appendStream)).
- **Agent sessions** ([agent sessions](https://docs.slack.dev/ai/agent-sessions)):
  - A session is per thread. It has a status, a title, and, while working, a stop button and
    "Working...".
  - `chat.startStream` starts one.
  - This is close to yaklet's `Work` on an agent's message.
- **An MCP server and Real-time Search** ([changelog, February 17, 2026](https://docs.slack.dev/changelog/2026/02/17/slack-mcp)):
  - Slack hosts an MCP server "built specifically for LLM consumption".
  - `assistant.search.context` searches without the app storing Slack data. It needs consent for
    private channels and direct messages.

## 8. Microsoft Teams, where it differs

From Microsoft Learn and Microsoft's developer blog.

- **Incoming webhooks are gone.**
  - Office 365 Connectors stopped working on May 18–22, 2026, after several postponements
    ([blog](https://devblogs.microsoft.com/microsoft365dev/retirement-of-office-365-connectors-within-microsoft-teams/)).
    The replacement is a Workflows (Power Automate) webhook.
  - Its posts "display with the default Workflows bot (Flow bot) identity".
  - "Workflows are linked only to specific users … Workflows can become orphan flows"
    ([incoming webhook](https://learn.microsoft.com/en-us/microsoftteams/platform/webhooks-and-connectors/how-to/add-incoming-webhook)).
  - The payload is `{"type": "message", "attachments": [{"contentType":
    "application/vnd.microsoft.card.adaptive", "content": {…}}]}`, up to 28 KB. More than four
    requests a second are throttled.
  - **The lesson:** an integration owned by one person breaks when they leave.
- **Outgoing webhooks are the simplest bot**
  ([outgoing webhook](https://learn.microsoft.com/en-us/microsoftteams/platform/webhooks-and-connectors/how-to/add-outgoing-webhook)):
  - @mentioning it in a public channel POSTs the message to a URL. The `Authorization` header holds
    `HMAC <base64 HMAC-SHA256 of the body>`, keyed with the security token Teams gives when the
    webhook is made. "The HMAC security token doesn't expire".
  - The service answers in the HTTP response, within five seconds.
  - No token, no API and no events: nothing else to build.
- **Bots run on the Bot Framework:**
  - Teams sends activities to the bot's endpoint with a JWT, which the bot checks against Bot
    Framework's published keys
    ([authentication](https://learn.microsoft.com/en-us/azure/bot-service/rest-api/bot-framework-rest-connector-authentication)).
  - To post later on its own, a bot stores a conversation reference from an earlier activity
    ([proactive messages](https://learn.microsoft.com/en-us/microsoftteams/platform/bots/how-to/conversations/send-proactive-messages)).
  - Microsoft now points bot builders to its "Teams SDK"
    ([Teams SDK](https://learn.microsoft.com/en-us/microsoftteams/platform/teams-sdk/welcome)).
    Its Bot Framework SDK repository says the SDK is "being retired with final long term support
    ending December 2025".
- **Graph is the read and admin API:**
  - Apps can't post as themselves: "Application permissions are only supported for migration"
    ([send message](https://learn.microsoft.com/en-us/graph/api/channel-post-messages)).
  - Change notifications are subscriptions that expire, at most three days for messages, and are
    renewed ([subscription](https://learn.microsoft.com/en-us/graph/api/resources/subscription)).
  - A new endpoint is checked with a `validationToken` echoed within 10 seconds. Notifications want
    a 2xx within 3 seconds, and are retried "for up to 4 hours"
    ([delivery](https://learn.microsoft.com/en-us/graph/change-notifications-delivery-webhooks)).
  - Endpoints are marked "slow" when more than 10% of notifications take longer than that over 10
    minutes, and "drop" at 15%.
  - The per-message charges for some Teams APIs ended on August 25, 2025
    ([licenses](https://learn.microsoft.com/en-us/graph/teams-licenses)).
- **Adaptive Cards** are JSON cards that any host can render, where Block Kit is Slack's alone.

## 9. Mattermost, Rocket.Chat, Zulip and Discord

**Mattermost:**
- **Its incoming webhooks are Slack-compatible**
  ([incoming](https://developers.mattermost.com/integrate/webhooks/incoming/)):
  - Hooks live at `/hooks/<key>`.
  - They take `text`, `channel`, `username`, `icon_url`, `icon_emoji`, `attachments`, `props`,
    `type`, `priority` and `silent`.
  - A body without a Content-Type is read as `payload=…` "for compatibility with Slack".
  - It translates `<url|text>`, `<!channel>`, and `@`/`#` names.
  - Its list of gaps includes `mrkdwn`, `parse`, `link_names`, `*bold*` and `<#CHANNEL_ID>`.
- **Webhook limits:**
  - `channel` may name any public channel, or a private one its creator is in.
  - Name and icon overrides are admin settings.
  - Long posts are split into several.
  - Every webhook post has a `BOT` tag "to help prevent against phishing attacks".
- **Slash commands copy Slack's**
  ([custom commands](https://developers.mattermost.com/integrate/slash-commands/custom/)):
  `response_type` `ephemeral` or `in_channel`, and a `response_url` good for "five additional
  messages within a 30-minute time period".
- **Bots** ([bot accounts](https://developers.mattermost.com/integrate/reference/bot-accounts/)):
  - Bots are users that "Can't be logged into", with a `BOT` tag and an owner.
  - They don't break "if the user leaves the company."
- **The REST API** ([API reference](https://docs.mattermost.com/api/reference/mattermost-api)):
  - It uses `Authorization: Bearer` and `X-Ratelimit-Limit/-Remaining/-Reset` headers.
  - Bots listen on a WebSocket at `/api/v4/websocket`.
- **What it's dropped** ([deprecated features](https://docs.mattermost.com/product-overview/deprecated-features)):
  - Its Apps Framework is deprecated, and people are told to use "webhooks, slash commands, OAuth2
    apps, and plugins".
  - In v12, personal tokens and sessions can no longer set `from_webhook` or name overrides, since
    that was "indistinguishable from impersonation".

**Rocket.Chat** ([integrations](https://docs.rocket.chat/docs/integrations)):
- **Incoming URLs** are `/hooks/{id}/{token}`.
- **Scripts.** Each incoming or outgoing integration can run an admin's JavaScript "in an isolated
  virtual machine" to reshape payloads. That covers any tool's format, but changes to how scripts
  run in 8.4 and 9.0 break older ones.
- Its attachments are shaped like Slack's, but no page read claimed Slack compatibility.
- **Outgoing integrations** fire on messages, files, rooms and users, with retries and backoff.

**Zulip:**
- **Bot kinds:** generic, incoming webhook and outgoing webhook, each owned by a person.
  "Anyone with the bot's API key can impersonate the bot"
  ([bots](https://zulip.com/help/bots-overview)).
- **Incoming webhooks** ([overview](https://zulip.com/api/incoming-webhooks-overview)):
  - They're addressed by query string: `…/external/<name>?api_key=…&stream=…&topic=…`, with
    `only_events` and `exclude_events` filters.
  - With no channel given, they send a direct message to the bot's owner.
- **A Slack-compatible incoming webhook** "anywhere you would use a Slack webhook", with "some
  quirks when Slack's formatting system is translated"
  ([slack_incoming](https://zulip.com/integrations/doc/slack_incoming)).
- **Outgoing webhooks** POST mentions and direct messages, in Zulip's own format or a
  Slack-compatible one. The service answers `{"content": …}` or `{"response_not_required": true}`
  within 10 seconds ([outgoing](https://zulip.com/api/zulip-outgoing-webhooks)).
- **Real-time events** ([events system](https://zulip.readthedocs.io/en/latest/subsystems/events-system.html)):
  - A client registers a queue, then long-polls with the last event id it saw, for "exactly-once
    delivery".
  - A queue idle for 10 minutes is dropped, and the client registers again.
  - They chose long polling over WebSockets because it "works everywhere".
- **Errors and limits:** `{"result": "error", "code": …, "msg": …}`, `X-RateLimit-*` headers, and
  "200 total API requests per minute" by default ([headers](https://zulip.com/api/http-headers)).

**Discord:**
- **Webhooks** ([webhook](https://docs.discord.com/developers/resources/webhook)):
  - The token is in the URL.
  - `?wait=true` returns the new message, which the webhook can then edit or delete with the same
    token.
  - A Slack-compatible variant doesn't support Slack's "`channel`, `icon_emoji`, `mrkdwn`, or
    `mrkdwn_in`".
- **Interactions**
  ([receiving and responding](https://docs.discord.com/developers/interactions/receiving-and-responding)):
  - They're signed with Ed25519 (`X-Signature-Ed25519`, `X-Signature-Timestamp`), so the app
    checks with a public key and holds no secret.
  - Discord sends a PING when the URL is saved, and sometimes deliberately bad signatures to check
    the app rejects them.
  - The first answer is due within 3 seconds. Follow-ups can use the interaction's token for 15
    minutes.

**Standard Webhooks** (third party; [spec](https://github.com/standard-webhooks/standard-webhooks/blob/main/spec/standard-webhooks.md),
[site](https://www.standardwebhooks.com/)):
- A shared format for webhook senders. OpenAI, Anthropic, Twilio and Svix are among those listed
  as using it.
- **Headers:** `webhook-id`, `webhook-timestamp` and `webhook-signature: v1,<base64 HMAC-SHA256 of
  id.timestamp.body>`, with `whsec_` secrets. Ed25519 is `v2a`.
- **Retries** at 5 seconds, 5 minutes, 30 minutes, 2 hours and on, over about three days.
- **Libraries** in nine languages, Rust among them.

## 10. What this means for yaklet

### What we already have

- **Tokens checked before an object wakes.** The Worker checks a model token (`ykm_<random>_<sig>`)
  with an HMAC of the workspace id before waking the workspace's object. The object keeps only a
  hash (`lib.rs`, `workspace/models.rs`). Bot tokens and webhook URLs can work the same way. That
  keeps the directory, a single object for the whole server, out of every API call.
- **Agents are members already:**
  - `Person.agent` holds the owner and the kind, and a badge shows.
  - Agents post with `Work` (state, steps, a question, a note).
  - The owner's app connects them over the workspace WebSocket (`ClientMsg::Host`).
  - A bot is the same idea, owned by the workspace and signed in with a token rather than a
    person's app.
- **One alarm for many jobs.** The workspace's object already runs several jobs off one alarm,
  each with its own table of what's due (unsent images, missed-message emails). Event delivery is
  one more table.
- **Fetching outside addresses safely.** `previews.rs` already fetches them with a timeout, a
  redirect limit and checks on every address. Delivery can reuse it.
- **The vault** seals secrets with `VAULT_KEY` (AES-GCM). Signing secrets belong there.
- **The Integrations page** is where owners and admins set up what the workspace uses.
- **Messages are sent only over the WebSocket today** (`post(&ws, …)`). The API needs a way to post
  without a socket.
- **Bodies are yaklet's markdown,** with mentions by name (`@Ana`), up to 4,000 characters (20,000
  for agents). yaklet already previews links the way Slack does by default.

### Is Slack compatibility worth it?

**Incoming webhooks: yes, fully.**
- Grafana, Sentry, CI and uptime monitors all have a "Slack webhook URL" field that takes any
  address. Mattermost, Zulip and Discord all did this.
- **What to accept:**
  - JSON, or a form with `payload=`;
  - `text` (mrkdwn), and standard markdown in `markdown_text`;
  - `blocks` and `attachments`, turned into text;
  - `thread_ts`;
  - the legacy `channel`, `username`, `icon_emoji` and `icon_url`.
- **Answers:** `ok` with 200, and Slack's error strings with real HTTP statuses.
- **Publish what isn't supported,** as Mattermost and Discord do.

**The Web API: Slack's shape, and about a dozen of its methods.**
- **What we copy:**
  - the URL style (`/api/chat.postMessage`);
  - Bearer tokens;
  - `{ok, error, warning}`;
  - cursor pagination;
  - 429 with `Retry-After`;
  - Slack's scope names.
- **The methods:** `auth.test`, `chat.postMessage`, `chat.update`, `chat.delete`, `reactions.add`,
  `reactions.remove`, `conversations.list/info/history/replies/members`, `users.list/info`.
- **Why it's worth it:**
  - People and models already know this API.
  - Simple scripts work as they are.
  - Slack's SDKs let the base address be changed (`base_url` in Python, `slackApiUrl` in Node;
    not checked for this note).
- **What it costs:**
  - **Message ids.** Slack's are `ts`: a time with six decimals, unique per channel, which
    `oldest` and `latest` compare as times. A compatible layer needs a stored `ts` per message,
    made when it's sent: its time in microseconds, moved on by one if taken. It also has to accept
    `ts` wherever Slack takes it.
  - **Text conversion.** mrkdwn in, so `<@U123>` becomes `@Ana` and `*b*` becomes `**b**`.
    yaklet's own text out.
- **What it doesn't promise:** that Bolt apps run unchanged. Block Kit, modals, the app directory
  and Enterprise Grid aren't worth chasing.

**Events: Slack's envelope and signing, under our own names.**
- **The body** is Slack's: `type: event_callback`, `event_id`, `event_time`, `team_id` (the
  workspace), `api_app_id`, `event`.
- **The signature** uses Slack's exact v0 algorithm, sent as `X-Yaklet-Signature` and
  `X-Yaklet-Request-Timestamp`. Any Slack verification code then works after renaming a header.
- **A later "Slack-compatible" switch per app** would also send `X-Slack-*` headers and mrkdwn text.
  Then Bolt's own checks pass too.
- **Why not Standard Webhooks:** it's the other good choice, with libraries in every language.
  Slack's scheme fits better with the rest of this API.

### Bots in channels

- **Each app gets one bot member,** like an agent:
  - a `Person` with `app: Some(App { app_id, added_by })`;
  - an id like `bot-<hex>`;
  - the name and picture whoever added it chose;
  - an **App** badge everywhere, as Slack and Mattermost do.
- **Its profile** says who added it and when, what it's for, and what it may do, in words ("Post
  messages, read #deploys").
- **It belongs to the workspace,** not to whoever added it. It keeps working when they leave. That's
  Teams' orphaned-flow lesson.
- **Where it goes:**
  - A bot reads and is told about only the channels it's in.
  - It's added like anyone else, and adding it is announced.
  - Adding a webhook for a channel adds its bot to that channel.
  - Posting to public channels it isn't in needs `chat:write.public`, as in Slack.
  - Guests can't add apps, and never see the Integrations page.
- **Per-message names and pictures,** from `username`, `icon_url` and `icon_emoji`:
  - allowed only for an app with `chat:write.customize`, or on a webhook that allows it;
  - always shown with the badge and "via <app>", never looking like a person;
  - a name that's someone's in the workspace is refused;
  - never settable from a person's own session, as Mattermost v12 decided.
- **Spam controls:**
  - `@channel`, `@everyone` and `@here` from apps are off unless allowed.
  - Mentions by apps never send yaklet's missed-mention emails.
  - An app doesn't receive events about its own messages. Slack sends them, and bots that answer
    themselves loop.

### Who adds apps

- **Phase 1:** owners and admins only, on the Integrations page.
- **Later:** a workspace setting, "Members can add apps", with requests that owners and admins
  approve, as Slack's app approval works.

### Tokens and secrets

**Bot token:** `ykb_<workspace id>_<random>_<sig>`:
- `random` is 32 random bytes in hex.
- `sig` is the first 16 bytes of an HMAC-SHA256 of `workspace.random`, keyed from `VAULT_KEY`
  with a different label from model tokens.
- So the Worker can turn a forged token away and find the workspace without the directory. The
  object keeps the token's SHA-256 and its scopes.
- It's shown once. "Regenerate" revokes it. It doesn't expire by default, which is Slack's
  default; expiring tokens can come later.

**Webhook URL:** `https://<server>/hooks/<workspace id>/<hook id>/<random>_<sig>`:
- signed the same way, and kept as a hash;
- shown once, with "Regenerate" if it leaks;
- each webhook posts to one channel, unless it's set to "may post to other channels its bot is
  in".

**Signing secret:** 32 random bytes, sealed in the vault so the server can sign with it, and shown
to admins on the app's page.

**Prefixes:** `ykb_` for bot tokens, and `yka_` kept for app-level tokens should apps ever span
workspaces. The prefixes make leaked tokens easy to recognise, and let us join secret scanning
later.

### Delivering events from the workspace's object

- **When something happens,** such as a message, an edit, a reaction or someone joining, the
  object writes one row per subscribed app that can see it to a `deliveries` table:
  - `event_id`, `app_id`, the JSON body;
  - `attempt`, `next_at_ms`, `last_error`.
  - Then it sets the alarm for the earliest row, as `wake_for_emails` does. The sender's answer
    isn't held up by an app's server.
- **The alarm sends due rows in parallel,** at most 40 a run. Workers Free allows "50 external
  subrequests … per invocation", and the email and preview jobs need some
  ([limits](https://developers.cloudflare.com/workers/platform/limits/#subrequests)). It sets the
  alarm again if more are due.
- **Each POST:**
  - is signed and waits up to 3 seconds;
  - carries `X-Yaklet-Retry-Num` and `X-Yaklet-Retry-Reason` on retries;
  - follows no redirects, needs https, and never goes to the server's own address.
  - A 2xx deletes the row. Anything else sets `next_at_ms` for the next try.
- **Retries:**
  - after 5 seconds, 1 minute, 5 minutes and 30 minutes, then the event is dropped and logged.
    That's Slack's three, plus one to cover a deploy or a laptop waking up.
  - `x-yaklet-no-retry: 1` stops them, as Slack's header does.
- **The alarm's own retries aren't enough.** Cloudflare retries an alarm that throws only 6 times,
  "starting at 2 second delays"
  ([alarms](https://developers.cloudflare.com/durable-objects/api/alarms/)). So the handler catches
  every error itself and always sets its next alarm.
- **Duplicates and order:**
  - At least once. Apps drop duplicates by `event_id`.
  - No promise of order.
- **Failing apps:**
  - If 95% of an app's attempts fail over an hour, with at least 20 attempts, its events pause.
    Admins see why on the Integrations page, with a "Resume" button.
  - The page also lists the last 50 deliveries, each with its status and how long it took.
- **Limits:**
  - 10,000 events per app per hour, below Slack's 30,000 for a small server.
  - At most 1,000 waiting per app; past that the oldest are dropped and an `app_rate_limited`
    event is sent.
- **Why not Cloudflare Queues:** it's now on the free plan, but with 10,000 operations a day and
  about 3 per message ([pricing](https://developers.cloudflare.com/queues/platform/pricing/)).
  That's roughly 3,300 deliveries a day for the whole account, and one more thing for self-hosters
  to set up. The alarm has neither problem.

### Apps that dial out (Socket Mode)

This matters most for yaklet:
- Bots run on someone's laptop or behind a firewall, the way agents do.
- Self-hosters can't receive webhooks on their laptops while they develop.

How it would work:
1. `POST /api/apps.connections.open` with the bot token returns
   `{ok, url: "wss://<server>/workspaces/<id>/apps/ws?ticket=…"}`. The ticket is used once and
   lasts 30 seconds, so clients that can't set headers can connect too.
2. The socket is one of the workspace's own hibernating WebSockets, tagged `app:<id>`. Up to 10 per
   app.
3. The server sends `hello`, then the same envelopes Slack uses: `{envelope_id, type: "events_api"
   | "interactive" | "slash_commands", payload}`. The app answers `{envelope_id}`.
4. An event with no acknowledgement within 3 seconds stays in `deliveries` and is retried. It goes
   to any one of the app's sockets.
5. **Unlike Slack:**
   - While an app with no Request URL has no socket open, its events wait, up to 1,000 or 30
     minutes, and arrive when it reconnects.
   - Older ones are dropped, and it's told with an `events_dropped` count.
   - This is Zulip's queue idea, and it suits bots on laptops that sleep.
6. `disconnect` with `refresh_requested` before deploys and every few hours, as Slack does.

**The headless agent host** in [the OpenComputer note](opencomputer-cloud-agents.md) could become
one of these apps:
- an app token with an `agents:host` scope, instead of a person's session;
- the same socket, with `ClientMsg::Host` carried inside.

### The phases

**Phase 1: webhooks and a bot token.** Useful on its own: alerts, CI and scripts post into
yaklet.
- **Protocol:**
  - an `App` on `Person`;
  - `api::App`, `api::NewApp`, `api::NewWebhook`.
- **The workspace's object:**
  - `apps`, `app_tokens` and `webhooks` tables;
  - posting without a socket;
  - a stored `ts` per message.
- **Routes in the Worker,** checked as `models_call` is, never through the directory:
  - `POST /hooks/{workspace}/{hook}/{secret}`;
  - `GET|POST /api/{method}`.
- **Methods:** `auth.test`, `chat.postMessage`, `chat.update`, `chat.delete`, `reactions.add`,
  `reactions.remove`, `conversations.list`, `conversations.info`, `conversations.history`,
  `conversations.replies`, `conversations.members`, `users.list`, `users.info`.
- **Webhooks also take `?wait=true`** (Discord's idea), which answers `{ok, channel, ts}` so a tool
  can thread its follow-ups. Plain Slack webhooks can't.
- **The Integrations page:**
  - "Add an app" (name, picture, what it's for, scopes as checkboxes);
  - the token shown once;
  - "Add an incoming webhook" for a channel, which makes an app if there isn't one;
  - "Regenerate" and "Remove".

**Phase 2: events out.**
- **On the app's page:** a Request URL, with a `url_verification` check when saved, and checkboxes
  for events.
- **Events:**
  - `message` with `message_changed` and `message_deleted` subtypes;
  - `app_mention`;
  - `reaction_added` and `reaction_removed`;
  - `member_joined_channel` and `member_left_channel`;
  - `channel_created`, `channel_archived`;
  - `app_uninstalled`, `tokens_revoked`.
- **Delivery** with the alarm, as above. Socket connections through `apps.connections.open`. The
  delivery log.
- **Streaming,** `chat.startStream`, `chat.appendStream` and `chat.stopStream`, mapped onto `Work`.
  Then an agent running anywhere shows its work like the agents yaklet runs.
- **Files:** `files.getUploadURLExternal` and `files.completeUploadExternal`, on top of the
  existing R2 upload. Up to `MAX_FILE_BYTES` (100 MB, the free plan's largest request).

**Phase 3: apps people use from the composer.**
- **Slash commands:**
  - Registered by apps, with completion in the composer.
  - Slack's form post, the 3-second answer, and `response_url` (5 uses in 30 minutes).
  - This needs ephemeral messages, which yaklet doesn't have yet.
- **Buttons:**
  - A small set of Block Kit, rendered in both the desktop app and the web: `section`, `header`,
    `context`, `divider`, `image`, `actions` with buttons.
  - Clicks go as `block_actions` to the app's interactivity URL or socket.
  - Agents' "Allow" buttons are the first users. Modals wait.
- **Manifests:** pasting a Slack-style manifest, the subset above, makes the app. That's the
  simplest way to "install" something on a self-hosted server.
- **For members:** "Members can add apps", with approval requests.
- **OAuth install** (`/oauth/v2/authorize`, `oauth.v2.access`) only when a third-party service
  needs it. Each self-hosted server is its own Slack, so such a service would first have to
  register itself with each server.
- **Maybe:**
  - an MCP endpoint per workspace, which bot tokens can use, as Slack now offers;
  - personal tokens (`ykp_`) that act as a person, for scripts, which admins can turn off.

### Limits to start with

| What | Limit | Slack's |
|---|---|---|
| Webhook posts | 1 a second per hook, bursts of 5 | 1 a second, short bursts |
| `chat.postMessage` | 1 a second per channel per app, bursts of 5; 300 a minute per app | 1 a second per channel; "several hundred" a minute |
| Reads (`conversations.*`, `users.*`) | 50 a minute per method per app; `limit` up to 200 | Tier 3, 50+; up to 999 |
| Message text | 20,000 characters, then cut with a `message_truncated` warning | 40,000, then cut |
| Blocks, attachments | 50 and 20, flattened to text | 50 and 100 |
| API request body | 1 MB | not stated |
| Events | 3-second answer; 4 retries over about 36 minutes; 10,000 an hour per app | 3 seconds; 3 retries over about 6 minutes; 30,000 |
| Sockets | 10 per app; events kept 30 minutes while none is open | 10; not kept |
| Signatures | 5 minutes either side | 5 minutes |

**Spending a self-hoster's quota.** On Workers Free, an account has "100,000 requests" a day
([limits](https://developers.cloudflare.com/workers/platform/limits/#daily-requests)). A webhook
stuck in a loop could spend it, so the per-hook limit should refuse cheaply in the Worker, before
the object wakes.

### Open questions

- Whether members, not just admins, may add apps from the start.
- Whether webhooks may name and picture each post.
- Whether events should carry yaklet's markdown or Slack's mrkdwn by default. This note says
  yaklet's, with mrkdwn behind the Slack switch.
- Whether a bot may write in direct messages it isn't in. In Slack it can't; it would need
  `conversations.open` with the person.
- Whether to show Slack-style `C…`/`U…` ids or yaklet's own hex ids in the API. This note says
  yaklet's own: tools treat ids as opaque, and only `ts` is compared.
