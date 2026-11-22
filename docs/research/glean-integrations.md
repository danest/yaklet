# How Glean does integrations

Researched on 2026-11-23 for yaklet's Integrations page. The sources are Glean's own docs
(docs.glean.com, developers.glean.com) and two Glean blog posts. Google's OAuth docs are the one
outside source, used in the last section. Glean is moving its Google connectors to a new setup,
the default for deployments made on or after Aug 14, 2026, so its older and newer pages sometimes
disagree; this says where.

## 1. Connector model

- **How many:** Glean claims "275+ native and MCP-based connectors". Each is tagged Native, MCP,
  Push API, Web history or Partner built ([connectors](https://www.glean.com/connectors)).
- **Three ways to reach data**
  ([connectors-power-glean](https://docs.glean.com/connectors/connectors-power-glean),
  [key-terms](https://docs.glean.com/connectors/key-terms)):
  - **Indexed**, the default: content and its permissions are crawled or pushed into an index for
    that customer.
  - **Live, or federated:** Glean asks the source app "at request time for fresh results for the
    current user".
  - **Hybrid:** both.
- **Kinds of connector** ([about](https://docs.glean.com/connectors/about)):
  - native crawlers;
  - Push API connectors, which use Glean's Indexing API;
  - connectors built by partners;
  - web history, where the browser extension indexes page titles, private to each person;
  - tools and MCP integrations, which "retrieve current data or perform actions at request time"
    but don't make anything searchable.
- **Big apps now come in two halves:** an index the admin sets up, and live tools that act as
  each person.
  - Google Drive has "Data indexing" plus "Google Drive MCP (live tools)", built on Google's own
    Drive MCP API, which is still a Developer Preview
    ([choose-your-setup](https://docs.glean.com/connectors/native/gdrive/choose-your-setup)).
  - Slack has an indexing connector plus Real Time Search, which "does not crawl or index Slack
    message content": messages are "processed in memory only"
    ([slack-rts](https://docs.glean.com/connectors/native/slack/setup/slack-rts-connector)).
- **Their position:** a search that only asks each app live gives "latency-prone, partial
  results", so the index stays central
  ([blog, June 2025](https://www.glean.com/blog/federated-indexed-enterprise-ai)). That's their
  marketing position.

## 2. Setting up a connector

**The general flow:** admin console, then Connectors, then Add. The admin enters the credentials,
the first crawl runs ("Crawling", then "Indexing"), they check the results with a test group,
then open it to everyone ([getting-started](https://docs.glean.com/connectors/getting-started)).

### Google Drive, the previous setup

From [gdrive/setup](https://docs.glean.com/connectors/native/gdrive/setup):

- A Google Super Admin does it.
- **An admin role in Google:** they make a custom role called "Glean", with read access to org
  units, users and groups, Drive settings, domain settings, labels and reports, and give it to a
  user. That user's email goes into Glean as the "Directory admin email", and Glean's service
  account acts as them.
- **Domain-wide delegation:** in Google Admin, they paste the 21-digit ID shown in Glean's console,
  with these scopes:
  - `admin.directory.group.readonly`
  - `admin.directory.user.readonly`
  - `drive.readonly`
  - `admin.reports.audit.readonly`
  - optionally, `admin.directory.domain.readonly`, `drive.admin.labels.readonly` and
    `calendar.readonly`.

### Whose Google service account it is

- **On Glean's Google Cloud deployments,** Glean supplies the account's ID. When Glean runs in the
  customer's own cloud, "all data is stored in the customer's project in the customer's cloud
  account" ([gdrive/about](https://docs.glean.com/connectors/native/gdrive/about)).
- **On AWS deployments,** the customer makes their own Google Cloud project, a `glean-admin`
  service account and a JSON key, and uploads the key to Glean as a secret. Workload Identity
  Federation is an alternative
  ([setup-non-gcp](https://docs.glean.com/connectors/native/gdrive/setup-non-gcp)).
- **For Glean's hosted service,** the docs don't say where the account lives. Ours is an inference.

### Google Drive, the new setup

From [gdrive/new-setup](https://docs.glean.com/connectors/native/gdrive/new-setup):

1. **Connect tools:** the admin chooses one of two.
   - **Central:** Glean's own OAuth app. "Your Google Workspace admin may need to approve the app."
   - **Custom:** the customer's own OAuth client, in their own Google Cloud project. It takes the
     `https://www.googleapis.com/auth/drive` scope and the Drive MCP API turned on, which needs
     Developer Preview enrollment. They tick "Use this client for an AI-powered agent", then paste
     the client ID and secret into Glean.
2. **Indexing,** through domain-wide delegation as before.
3. **Review access,** then "Begin indexing", or "Skip for now".

Separately, "each teammate needs valid authorization for their own Google account."

### Gmail

From [gmail/new-setup](https://docs.glean.com/connectors/native/gmail/new-setup) and
[gmail/about](https://docs.glean.com/connectors/native/gmail/about). The same two halves:

- **Indexing,** through domain-wide delegation.
  - The admin chooses which users, groups or domains are indexed.
  - By default it takes about 6 months of mail and 5,000 inbox threads per person, and no
    attachments.
  - Indexed mail is "available to the mailbox owner and configured delegates".
  - Mailboxes can be included or left out by Google Group; "the exclusion rule takes priority".
- **Tools,** through the Central or a Custom app, with the `https://mail.google.com/` scope and
  the Gmail MCP API (a Developer Preview). A custom app must be marked Trusted by the Google admin.
  Each person authorizes their own account.
- **No sending:** "No tool sends email on a user's behalf." The write tools only make drafts and
  manage labels.

### Slack

- **Indexing:** a Slack admin (an Org Owner, on Enterprise Grid) makes the app in their own
  workspace from Glean's manifest. They make an app-level token with `authorizations:read`, turn
  on events, and add a second collaborator. Then they paste the client ID, client secret, signing
  secret and token into Glean, and install it
  ([slack-connector](https://docs.glean.com/connectors/native/slack/setup/slack-connector)).
- **Real Time Search:** uses "a Glean-managed Slack app"; the admin just clicks Authorize
  ([auth requirements](https://docs.glean.com/connectors/connector-auth-requirements)).

### Other connectors

From [auth requirements](https://docs.glean.com/connectors/connector-auth-requirements):

- **GitHub:** an org admin installs Glean's read-only GitHub App, and each person must also
  authorize: "Until completed, the user sees no GitHub content, public or private."
- **Jira Cloud:** a Jira admin installs a Forge "crawler app" from a link Glean makes. The docs
  disagree about whether it needs the admin scope ([Jira](https://docs.glean.com/connectors/native/jira/)).
- **Salesforce:** an integration user connects through OAuth. Each person's own connection
  "enables live, permission-aware data fetching (Live Mode) and Salesforce write tools".

## 3. What an admin connects, and what each person connects

**Glean asks each person to authorize when:**
- an admin's access can't reach the data, such as Slack DMs and private channels;
- it needs to match people across apps, as for GitHub;
- it's anything live, including every action: the Drive, Gmail and Salesforce tools.

Domain-wide delegation "doesn't replace" each person's authorization for tools.

**How it looks in the product:**
- **A settings page:** "Your settings → Connectors" lists each connection, and lets people set
  "Always allow" or "Needs approval" for each write tool
  ([tools-overview](https://docs.glean.com/tools/tools-overview)).
- **Asking when needed:** a Connect prompt that comes back to the request waiting for it
  ([human-in-the-loop](https://docs.glean.com/tools/human-in-the-loop-experience-for-tools)).
- **A banner that stays:** Slack shows one that can't be dismissed until the person connects
  ([slack-rts](https://docs.glean.com/connectors/native/slack/setup/slack-rts-connector)).
- **An API:** `checkdatasourceauth` lists the sources someone hasn't connected, each with a
  one-time URL to connect it. Glean keeps long-lived refresh tokens, so people rarely have to
  authorize again ([headless auth](https://docs.glean.com/administration/oauth/headless-connector-auth)).

The only truly personal connector is web history. **Gmail isn't personal in Glean:** the admin
indexes every mailbox, and each person sees only their own.

## 4. Permissions

**Copying who can see what:**
- Connectors bring in each item's access list, and the users, groups and memberships. Glean checks
  them on every search ([permissions SDK](https://developers.glean.com/libraries/indexing-sdk/permissions)).
- Access is kept by group, not flattened into lists of people: "Membership changes often, so a
  flattened list goes stale quickly."
- An access list naming a group Glean doesn't know matches nobody.
- People are matched across apps by email, or by the source's own user IDs plus a mapping.
- Opening a result checks again in the source app.

**How fresh it is:**
- **Google Drive:** activity, including permission changes, every 10 minutes; group memberships
  hourly; an incremental crawl every 3 hours; a full crawl every 28 days
  ([gdrive/about](https://docs.glean.com/connectors/native/gdrive/about)).
- **Jira:** permission changes wait for the next identity crawl, which admins can run by hand for
  an urgent removal ([Jira](https://docs.glean.com/connectors/native/jira/)).
- **Live tools** use the person's own token, so the source app checks access on every call.

**The AI assistant and agents:**
- "By default, a Glean agent runs under the identity of the user who invokes it"
  ([agent identity](https://docs.glean.com/administration/agent-identity/overview)).
- Their MCP server "never bypasses Glean's native identity or permission model"
  ([MCP security](https://docs.glean.com/administration/platform/mcp/security)).
- Agents that run on a schedule, or on their own, use "service credentials" an admin sets up
  instead ([independent agents](https://docs.glean.com/administration/managing-agents/independent-agents)).

## 5. Keeping data up to date

- **Kinds of crawl:** full, incremental, activity, identity, people data, and webhooks. A full
  crawl also removes what's been deleted at the source
  ([key-terms](https://docs.glean.com/connectors/key-terms)).
- **Rate limits are configurable:** calls per second, how many at once, backoff, and different
  rates at busy and quiet hours. The default schedules are changed through Glean Support
  ([crawling-types](https://docs.glean.com/connectors/crawling-types)). For Google Drive the
  defaults are 30 queries a second per person and 12,000 a minute per Google Cloud project.
- **What admins see**
  ([health](https://docs.glean.com/connectors/connectors-health-index),
  [settings](https://docs.glean.com/connectors/connectors-settings-visibility)):
  - status, "Active" or "Attention required";
  - items synced, crawl rate and change rate;
  - the phases "Crawling (1/2)" then "Indexing (2/2)";
  - "Limit to test group" while rolling it out;
  - "Stop crawl", and "Delete instance", which removes what was indexed.
- **Alerts when it breaks** ([alerts](https://docs.glean.com/administration/management/alerts/connector-failure-alerts)):
  - Expired credentials send an email a day until fixed, with the error, when it happened, a link
    to the fix and a link to the connector.
  - They "can't be turned off", since a broken connector could leave people seeing what they've
    lost access to.

## 6. Actions

From [human-in-the-loop](https://docs.glean.com/tools/human-in-the-loop-experience-for-tools)
and the [Salesforce setup](https://docs.glean.com/connectors/native/salesforce/new-setup):

- **Write tools act as the person asking:** "a write tool can never do something that person
  could not do themselves."
- **A step that writes pauses first,** in a panel showing the app, the record and the change. Some
  tools let the person edit the fields first. They can approve some, approve all, or skip.
  "Authenticating an app is not an approval."
- **Who can skip approval:** admins decide which tools may run without it, people building agents
  opt in step by step, and agents on a schedule need both.
- **In coding agents too:** Glean "continues to ask for confirmation even when Claude Code runs in
  auto mode or with permissions bypassed."
- **What should always need a person:** Glean advises approval for "destructive operations,
  permission changes, bulk updates, and external communications."

**Service credentials**
([agent identity](https://docs.glean.com/administration/agent-identity/overview),
[Google Workspace credential](https://docs.glean.com/administration/agent-identity/google-workspace)):
- Credentials "are injected server-side"; "the agent runtime never receives the raw secret",
  neither in the model's context nor in the sandbox.
- The header is added only to requests going to that app's approved domain.
- Audit logs record who or what started the run separately from what the agent did.
- The Google credential blocks deletes and permission changes.

**Central or Custom OAuth for tools**
([tools OAuth reference](https://docs.glean.com/administration/tools/tools-oauth-reference)):
- **Central:** Glean's app; scopes kept up to date for you, Glean's name on the consent screen,
  and it "runs on shared infrastructure".
- **Custom:** the customer's own app and name, and it works under the customer's Conditional
  Access rules. Choose it when "you want tokens to stay in your own deployment".
- Slack tools are Custom only.

## 7. Custom connectors, APIs and MCP

**Indexing API**
([quickstart](https://developers.glean.com/api-info/indexing/getting-started/overview),
[bulk](https://developers.glean.com/api-info/indexing/documents/bulk-indexing)):
- `adddatasource` creates a data source.
- `indexdocuments` sends changes.
- `bulkindexdocuments` "fully replaces the entire list of documents": anything left out of the
  latest upload is deleted.
- Calls use an indexing token. New documents show up in about 15 to 20 minutes, after an admin
  turns the data source on.

**Indexing SDK**, in Python ([SDK](https://developers.glean.com/libraries/indexing-sdk)):
- Ready-made connector base classes, rate limiting, and pushing users and groups.
- A test harness that requires "negative" tests: people who must *not* see a document.
- `glean-idx deploy` makes the Docker and Terraform files for the customer to run in their own AWS
  or Google Cloud.

**Glean as an MCP server**
([MCP security](https://docs.glean.com/administration/platform/mcp/security)):
- One remote server per customer.
- Sign-in, best first: Glean's OAuth server with automatic client registration; Okta-backed
  managed sign-in (beta, for Claude); the company's own identity provider; personal API tokens as
  a fallback.
- Tools include `search`, `read_document` and `chat`.
- Servers running on people's own machines are "development-only".

**The Glean plugin for Cursor, Claude Code and Codex**
([plugin](https://docs.glean.com/user-guide/mcp/glean-plugin)):
- Offers just two tools, `find_skills` and `run_tool`, which lead to everything else.
- Asks once to authorize each app behind them, then reuses that.

**MCP servers brought into Glean**
([remote MCP](https://docs.glean.com/administration/tools/connect-remote-mcp-servers-to-glean),
[MCP Gateway](https://docs.glean.com/administration/platform/mcp/mcp-gateway),
[tool access](https://docs.glean.com/administration/tools/managing-tools/tool-visibility-scoping)):
- Sign-in can be none, OAuth with an admin's shared token, OAuth per person, an API key, OAuth
  client credentials, or automatic client registration.
- The admin connecting a server to list its tools "does not authorize end users".
- The MCP Gateway asks people for any missing authorization "and retries the call once complete".
- Admins turn tools on one at a time and limit each to people or groups, separately for Chat,
  Agents and MCP.

## 8. Where it runs, and where data lives

**Two models** ([deployment models](https://docs.glean.com/get-started/prepare/about-deployment)):
- **Glean Hosted:** runs in Glean's own Google Cloud.
- **Customer Hosted** (formerly "cloud-prem"): runs in the customer's own Google Cloud or AWS
  account, in a separate network Glean controls. Glean still does upgrades and patches, and
  "doesn't support manually deploying or patching".

**Encryption:** AES-256 at rest and TLS in transit. Keys rotate every 30 days on Google Cloud and
every 90 days on AWS. Customer-managed keys exist on AWS, though Glean recommends the default
AWS keys ([AWS FAQ](https://docs.glean.com/security/cloud-prem/aws/faq)).

**What that means for connectors:**
- Customers on AWS make their own Google Cloud project for the Google connectors.
- A Custom OAuth app keeps tokens in the customer's own deployment.
- MCP traffic stays inside the customer's deployment.

## 9. What fits yaklet

**Worth copying:**
- An admin turns an integration on, and each person connects their own account.
- Central or Custom: the same idea as "use yaklet's" or "use your own".
- Credentials stay on the server and are added there. The agent never gets the secret.
- Writing actions need approval by default.
- When an integration isn't connected yet, ask to connect it, then retry.
- Alerts about a broken connection that can't be turned off.
- Turning tools on one at a time, and limiting who can use each.
- Separate service credentials for agents that run on a schedule.

**Doesn't fit:**
- **The big index.** Crawling, copying access lists, matching people across apps and tuning
  schedules is a whole platform. Calling the app live with the right person's token gets
  permissions right without any of that.
- **Domain-wide delegation for mail.** It lets the service read any mailbox, and needs a Super
  Admin. That's a lot to ask a company to grant to "yaklet's" account.
- **"Contact support" for settings.** A product people host themselves has to be self-serve.
- **MCP servers only in the cloud.** Our agents run on laptops, so a server on the laptop is
  normal. It just has to call through our server.
- **Google's rules for "use yaklet's" Gmail and Drive.** Restricted scopes in an app for anyone
  outside its own organization need Google's review, plus a security assessment by a third party
  every 12 months. An organization's own "Internal" app skips that review, which makes "use your
  own" easy for companies hosting yaklet themselves
  ([Google: restricted scopes](https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification),
  [Google: consent screen](https://developers.google.com/workspace/guides/configure-oauth-consent)).

## Recommendations for yaklet's Integrations page

1. **Two sections, Workspace and Personal.** Each card shows:
   - whether it's connected, and who connected it;
   - whose app it uses, yaklet's or the company's own;
   - which agents may use it.

   For a personal integration like Gmail, an admin turns it on for the workspace and picks whose
   app it uses; then each member connects their own account, as Glean does.
2. **"Use yaklet's" or "Use your own".** When we host it, offer both. A self-hosted server offers
   only "your own", since our OAuth app can't send people back to their domain.
   - **A guided panel** gives the redirect URI and scopes to copy, recommends Google's "Internal"
     user type, and has a "Test connection" button.
   - **If we offer our own Google app,** budget for Google's review and the yearly security
     assessment.
3. **Drive, to start: the agent acts as itself.** A service account, or a dedicated user, sees only
   the folders an admin shares with it. The page says plainly: "Every member's agents can read
   these folders." Skip domain-wide delegation and the index for now. Later, add a personal Drive
   connection with each person's own token, so each agent sees only what its owner can see.
4. **Gmail stays personal.** Each person connects their own account; never domain-wide delegation.
   - The tools: search, read, and make drafts.
   - Sending needs the owner's approval in chat. Glean ships no sending tool at all.
   - The server checks the agent's owner on every call, rather than relying on hiding the tool.
5. **Tokens never reach the agent.** Tool calls go through yaklet's server, which adds the token.
   That goes for Cloudflare too: give agents a "deploy" tool, not the token. It matters more for
   us than for Glean, since agents on laptops can read files and environment variables.
6. **Ask to connect when needed.** If an agent calls an integration its owner hasn't connected,
   the call returns "not connected" with a Connect link, posted to the owner, and tries again once
   they've connected.
7. **Approvals in the conversation.**
   - Writing tools default to "Needs approval", with a card showing the target, the record and the
     change.
   - Each person can set "Always allow" per tool. Admins can block tools, or forbid skipping
     approval.
   - This holds whatever the agent's own permission mode, such as Claude Code's bypass.
8. **Status and alerts.**
   - Each integration shows Connected, Needs attention, or Not connected (for you), with the last
     success, the last error, and a link to fix it.
   - A workspace credential that fails messages the admins every day until it's fixed.
   - A personal token that's been revoked shows that person a banner to reconnect.
9. **Limits and a record.**
   - Each tool can be turned on or off, and limited to people, groups or channels.
   - Guests' agents get no workspace integrations by default.
   - Every call is logged: who started it, which agent, which integration, and whether it used the
     workspace's credential or a person's.
10. **If we ever build an index,** keep access by group rather than lists of people, refuse access
    when a group isn't known, and test that the wrong people can't see things.
