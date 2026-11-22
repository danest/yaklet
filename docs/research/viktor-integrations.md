# How Viktor does integrations

Researched on 2026-11-23 for yaklet's Integrations page. Viktor (viktor.com, formerly
getviktor.com) is "the AI employee who lives in Slack and Microsoft Teams". It runs in Viktor's
cloud, not on people's computers.

**Sources:** "Primary" means Viktor's own pages: marketing, the docs at viktor.com/docs, and the
legal pages. Everything else is marked as a third party. Viktor's marketing FAQ sometimes
contradicts its docs; the docs are more detailed and look newer, so where they disagree this goes
with the docs.

**In short:** "9,800+ tools" is mostly Pipedream's catalogue, plus a few dozen integrations Viktor
built itself. A connection belongs to whoever connects it, who shares it with the whole workspace
or keeps it private. Tokens stay on Viktor's servers. Each tool on each connection is off, runs on
its own, or asks first.

## 1. What "9,800+ tools" means

- **Viktor's own split:** "27 native deep integrations" with "full read/write access", plus
  "9,800+ tools via managed connectors" ([integrations](https://viktor.com/integrations)). Older
  copy said "3,200+ tools"
  ([Slack Marketplace](https://slack.com/marketplace/A0A2VN5TR5K-viktor), third party). A
  co-founder said "+3000 integrations" on
  [Product Hunt](https://www.producthunt.com/p/viktor/getviktor-com) (third party).
- **The managed connectors are mostly Pipedream.** The evidence:
  - Viktor's [privacy policy](https://viktor.com/legal/privacy) (updated November 9, 2026) lists
    Pipedream and Composio as an "Integration connectivity platform (for certain connected tools)"
    holding "OAuth credentials and data transiting customer-enabled integrations". Zapier is
    listed too.
  - Viktor's [API docs](https://viktor.com/docs/public-api) show
    `{"sdk_module":"pd_gmail","name":"Gmail","kind":"pipedream"}` next to
    `{"sdk_module":"mcp_linear","kind":"mcp"}`.
  - The catalogue includes Pipedream's own utility apps, such as
    ["Helper Functions"](https://viktor.com/integrations/helper-functions), "use within your
    Pipedream workflows".
  - Viktor's logo is on [Pipedream Connect's page](https://pipedream.com/connect) (third party),
    which advertises "3,000+ APIs" and "10,000+" ready-made tools and triggers.
  - In a [talk at AI Engineer Europe 2026](https://www.ai.engineer/talks/ohKt066uFhg-viktor-ai-coworker-that-lives-in-slack)
    (third party; [summary](https://zenml.io/llmops-database/ai-employee-agent-operating-in-slack-with-multi-tool-integration)),
    the co-founder recommends Pipedream for its "managed authentication".
- **Our inference:** "3,000+" was Pipedream's count of apps, and "9,800+" is about its count of
  actions. Each app's page lists its actions: GetAccept has 5, Gmail 24, GitHub about 300.
- **The native integrations** are built differently: Google Drive is "Sign in with Google (native
  integration)", Circle uses an admin API token, and Linear goes through its MCP server.
- **A risk:** Workday agreed to buy Pipedream on November 19, 2025
  ([Workday](https://newsroom.workday.com/2025-11-19-Workday-Signs-Definitive-Agreement-to-Acquire-Pipedream)),
  which makes it a dependency to think about for anyone building on it.
- **Any API, and code:**
  - A connection's Tools tab can show tools Viktor wrote itself against the app's API, grouped as
    "Created by Viktor", with "Show code" and sometimes a "Read-only" badge.
  - A group called "API requests" sends any HTTP request to the app's API
    ([integration permissions](https://viktor.com/docs/integration-permissions)).
  - In Viktor's cloud sandbox, every connection is a Python module the agent writes scripts
    against, such as `from sdk.tools.mcp_linear import linear_create_issue`, under
    `/work/sdk/tools/` ([API docs](https://viktor.com/docs/public-api)).
  - Viktor's CTO mentions handling "thousands of tools in a way that doesn't overwhelm the agent"
    (Product Hunt). Our guess is that the Python modules are how.

## 2. Connecting a tool

- **Who:** any member, unless an admin turns off "Connect new integrations"
  ([connect your tools](https://viktor.com/docs/connect-your-tools)).
- **The Integrations page,** in the web app, has these sections:
  - tools you said you use;
  - recommended: up to 12 apps your team mentions in Slack that aren't connected;
  - needs attention: broken tokens;
  - connected;
  - all.
- **Steps:**
  1. Click the app.
  2. Give the account a nickname, unique for that app.
  3. Choose who can use it.
  4. "Continue to the app": sign in with the provider and approve.

  It's mostly one-click OAuth; some apps take a pasted API key instead
  ([Apify](https://viktor.com/integrations/apify-oauth)). You can connect several accounts of the
  same app ([manage integrations](https://viktor.com/docs/manage-integrations)).
- **When Viktor needs a tool it doesn't have:** it says why in chat and posts a button such as
  "🔌 Connect Linear". The button opens the same flow, and Viktor carries on with the request
  afterwards by itself. GitHub, Drive and OneDrive need a reply first.
- **After connecting,** Viktor "explores the new app in the background using read-only tools",
  and saves notes on how the account is laid out and its key IDs.
- **Whose OAuth apps:** not documented for the catalogue's apps.
  - Presumably Pipedream's or Viktor's. That's a guess.
  - Viktor says it has [CASA Tier 3](https://viktor.com/security), Google's security review for
    apps asking for restricted Google permissions. That suggests it has its own verified Google
    app (our inference).
  - Customers can bring their own OAuth client only for custom MCP servers
    ([custom integrations](https://viktor.com/docs/custom-integrations)).

## 3. Team or personal

- **The unit is the connection, not the app.** Each connection's Access tab offers "Everyone in
  the workspace" or "Private (Invite only)".
  - "The connector always has access."
  - Only whoever connected it can change who has access; admins can't
    ([integration permissions](https://viktor.com/docs/integration-permissions)).
- **Defaults:** Gmail, Google Calendar, Contacts, Outlook, Outlook Calendar and IMAP start private.
  Everything else starts shared with the workspace. Viktor warns before sharing Google Drive,
  Docs, Sheets or OneDrive with everyone.
- **Why it's this way:** sharing used to be all or nothing. At a large e-commerce company, someone's
  own Gmail ended up shared with the whole team, and Viktor added "scoped integrations" in
  response (the talk, third party).
- **Older claims that look out of date:**
  - the privacy policy still says "Integrations in Viktor are workspace-shared";
  - the homepage FAQ calls a per-person "Private Mode" "near-term roadmap"
    ([viktor.com](https://viktor.com));
  - [Vellum's review](https://www.vellum.ai/blog/official-viktor-breakdown) (August 22, 2026,
    from a competitor) says "All connected integrations are shared".
- **Whose credentials it uses,** for something like "send this email":
  - Viktor "acts as the requesting user and only reads what that person can see"
    ([Slack](https://viktor.com/integrations/slack)).
  - Where several accounts could do, it tells them apart by nickname and "asks you when it's
    unclear" ([manage integrations](https://viktor.com/docs/manage-integrations),
    [Academy](https://viktor.com/academy/connecting-your-tools)).
  - People not on a private connection's list can't use it, "even if they ask for it directly".
  - Runs with nobody behind them can't use private connections. Automations someone makes run as
    them.
  - Personal API keys act as their owner. Team keys "do not see access-restricted connections"
    ([API docs](https://viktor.com/docs/public-api)).

## 4. Permissions and safety

- **Every tool on every connection** is Off, Run automatically, or Ask for confirmation.
  - The tools Viktor wrote itself ask every time until switched to automatic.
  - Raw "API requests" are best left on ask
    ([integration permissions](https://viktor.com/docs/integration-permissions)).
- **Approval cards** have Approve and Reject ([approvals](https://viktor.com/docs/approvals)):
  - "Only the first click counts", and the card records who decided.
  - "Always approve this tool" is saved only if whoever clicks may edit that connection, or
    owns it.
  - Some built-in actions always need approval: joining channels, changing permissions or
    settings, spending limits, installing skills.
  - Viktor may refuse an approved action it suspects came from a prompt injection.
  - The docs don't say who may approve an ordinary card.
- **What admins control**
  ([workspace permissions](https://viktor.com/docs/workspace-permissions)):
  - "Connect new integrations" and "Edit other people's integrations";
  - locking a connection;
  - who may use Viktor at all;
  - guest access, limited to chosen guests and channels;
  - rules for Slack channels shared with other companies, where replies are shown first only to
    whoever asked, by default.
- **Audit logs** are for Enterprise, and admins only ([audit logs](https://viktor.com/docs/audit-logs)):
  - "Full" capture records every integration tool call "with the data in and out";
  - logs are kept 400 days, read only through the API, with daily digests proving they haven't
    changed;
  - there's a separate history of approvals.
- **Not leaking between people:** reading Slack is limited to what the asker can see. Each person
  has their own space in the sandbox, and their "About you" memory is used only for their own
  requests ([data and privacy](https://viktor.com/docs/data-and-privacy)). Nothing says what
  stops a private connection's results being posted in a public channel; that's a gap.

## 5. Where it runs, and where credentials live

- **Where:** AWS us-east-1 by default, with the EU on Enterprise ([security](https://viktor.com/security)).
  The privacy policy names:
  - Modal, for "application compute, sandbox execution" and files;
  - PlanetScale for its database, Cloudflare R2 for files, and Vercel for the web app.
- **Credentials:** "A backend tool gateway injects API keys and OAuth tokens at execution time, so
  the model never sees them." API keys are kept in an AES-256 vault, with access logged and keys
  rotated. The managed connectors' OAuth tokens are held by Pipedream, Composio or Zapier.
- **Other secrets:**
  - Saved website logins are typed in on Viktor's side: "Password never entered Viktor's context"
    ([Viktor's screen](https://viktor.com/docs/viktors-screen)).
  - Webhook signing secrets are shown once, through a link.
  - Keys an agent needs while coding are asked for by name, for one command, hidden from the agent
    and masked in what it sees
    ([workspace permissions](https://viktor.com/docs/workspace-permissions)). That's the closest
    thing to how we hand agents the Cloudflare token.
- **Certification:** SOC 2 Type 1, with Type 2 and ISO 27001 in progress. CASA Tier 3, by Viktor's
  own account.
- **Keeping data:** deleted about 30 days after a request, and backups expire after about 35 days.
  How long data is kept can't be configured ([enterprise](https://viktor.com/enterprise)).
- **No self-hosting, and no bring-your-own model keys,** are documented anywhere. Vellum, a
  competitor, also describes it as cloud only.

## 6. Memory and knowledge

- **Memory is "skills":** folders, each with a SKILL.md
  ([skills](https://viktor.com/docs/skills)).
  - Shared skills are used for everyone, and each person has a private "About you" skill.
  - A refiner rewrites skills every night.
  - Viktor keeps up the skills made for each integration.
- **What's indexed** (privacy policy):
  - Turbopuffer holds "embeddings and text excerpts of workspace content";
  - ClickHouse indexes messages for search;
  - Viktor reads about 90 days of history when it joins a channel.
- **Integration data** seems to be fetched live, apart from the notes from exploring. Nothing says
  Drive or CRM contents are indexed ahead of time, and the Shopify page says Shopify data isn't
  stored.
- **Disconnecting:** what Viktor learned from an integration may stay in its memory until a "Clean
  Workspace" wipe (homepage FAQ).

## 7. Pricing and credits

- **Credits are shared by the workspace, with no charge per person:** $2.50 per 1,000, and the
  Team plan is $100 a month for 40,000
  ([plans and credits](https://viktor.com/docs/plans-and-credits), [pricing](https://viktor.com/pricing)).
- **What credits pay for:** "model costs, passed through", with "No markup on model costs".
  - Every integration is on every plan, and integration calls aren't priced separately, though the
    Academy guide says each tool action "adds a small cost".
  - Scheduled jobs use credits too.
- **Models:**
  - Claude Opus 4.6 is the main one; GPT-5.4 was tried and dropped (the talk and Product Hunt,
    third party).
  - The privacy policy lists Anthropic, OpenAI and Google, and Kimi K3 running on Modal.
  - Admins pick a default for each channel: Ultra, Smart, Balanced or Cheap
    ([settings](https://viktor.com/docs/settings-overview)).
  - There are no bring-your-own model keys.

## 8. Custom integrations and automations

- **A custom API:** an https base URL, the methods allowed (one tool per method), and a bearer token
  or header key ([custom integrations](https://viktor.com/docs/custom-integrations)).
  - Set up through chat, Viktor reads the API's docs, and also handles basic auth, a key in the
    query string, and HMAC signing.
  - Credentials go in through a "Connect {name}" link, good for 24 hours.
- **Custom MCP servers,** remote only:
  - sign-in is worked out for you, or uses your own OAuth client, or a client ID and secret with no
    sign-in;
  - servers on a laptop or a private network aren't supported, and Zapier's MCP server is blocked.
- **No integration at all:** a browser in Viktor's cloud, with secure sign-in.
- **Triggers** ([event triggers](https://viktor.com/docs/event-triggers)):
  - app events, such as a HubSpot deal won;
  - signed webhooks;
  - listening in Slack or Teams, owned by whoever set it up;
  - Gmail, checked on a schedule (at most every 15 minutes).

  Each runs the agent, or a cheap Python script. The limits: 240 events a minute per source, and
  scripts stop after 10 minutes. Test runs can't write.
- **Viktor's own API:** an MCP server, a public API, and an OpenAI- and Anthropic-compatible
  endpoint. Scripts sent through the API run "as the key owner's identity", against the connected
  integrations.

## 9. What fits yaklet

**Worth copying:**
- each connection has an owner, who controls who may use it;
- mailboxes private by default, and a warning before sharing something like Drive;
- several accounts of one app, each with a nickname, and asking when it's unclear which;
- a Connect button in chat, after which the agent carries on;
- off, automatic or ask, for each tool;
- approval cards that record who decided;
- runs with nobody behind them only get their creator's private connections;
- one-time links for entering secrets;
- a record of every tool call.

**Doesn't fit:**
- **Python modules in a cloud sandbox:** our agents run on laptops, so the same thing would mean
  sending tokens to the laptop.
- **A browser in the cloud with a vault of logins:** an agent on someone's computer already has
  their own browser.
- **Credits that pass model costs through,** for people bringing their own agents and models. For
  our own agent, with "use yaklet's" models, credits like this do fit.
- **A central index of embeddings:** a heavy thing for a company hosting yaklet itself.
- **Relying on Pipedream or Composio:** they're hosted only, so a self-hosted yaklet can't use
  them; and Workday now owns Pipedream.

## Recommendations for yaklet's Integrations page

1. **Make the connection the unit:** each has an owner, a nickname, and who may use it.
   - Workspace connections, such as Drive and Cloudflare, are admin-only.
   - Personal ones, such as Gmail, are "only my agents", and start that way.
   - Show Needs attention, Connected, and All.
2. **OAuth integrations run as MCP tools on yaklet's server,** so tokens never reach a laptop.
   - **That changes the vault:** today it hands secret values to the owner's app when an agent
     starts (`crates/server/src/workspace/vault.rs`). That's fine for keys a command-line tool
     like wrangler needs.
   - **For those keys,** copy Viktor: give the secret to one command, not the whole agent, and
     mask it in what the agent sees.
3. **Check identity on every MCP call.** A personal connection works only when the calling agent's
   owner owns the connection. Scheduled runs use it only if that owner made them.
4. **A "connect" MCP tool** posts a "Connect Gmail" button in the thread, and the agent carries on
   once it's connected.
5. **Off, automatic or ask, per tool,** with writing tools on ask by default.
   - Approval cards in chat, where the first click counts.
   - "Always approve" is saved only by someone allowed to edit that connection.
6. **Don't share Drive the way Viktor does.** A shared connection gives every member the view of
   Drive that whoever connected it has. For the workspace's Drive, let the admin pick shared drives
   or folders, with a service account or Google's domain-wide delegation, so access matches
   Google's own, as Glean does.
7. **Two ways to set up each provider:**
   - **"Use yaklet's":** our own verified OAuth apps. Gmail and full Drive need Google's review and
     a CASA assessment.
   - **"Use your own":** the admin pastes an OAuth client ID and secret. Viktor offers this only for
     custom MCP servers; we should for every integration.
   - **Avoid connector platforms that are only hosted.** Some can be self-hosted, such as Nango, but
     we haven't looked at them closely yet.
8. **Custom integrations:**
   - a custom API (base URL, methods, a bearer or header key) and remote MCP servers;
   - secrets entered through a one-time link, never in chat;
   - a record of every tool call: the agent, its owner, the connection, what went in and came out,
     and who approved it.

## Where Viktor and Glean differ

| | Glean | Viktor |
|---|---|---|
| **Who connects** | Admins connect data sources; each person signs in for what acts as them. | Any member connects anything, unless an admin restricts it; each connection is shared or private. |
| **Data** | Indexed ahead of time, copying each source's permissions. | Mostly fetched live; a shared connection acts with its connector's rights for everyone. |
| **Approvals** | Before writing, across the board. | Set per tool: off, automatic or ask; some built-in actions always ask. |
| **Credentials** | Kept on the server, away from the model. | The same. |
| **Self-hosting** | No ("Customer Hosted" still runs under Glean's control). | No. |

Neither can be self-hosted, which is where yaklet can stand apart.
