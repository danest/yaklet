# How OpenComputer runs Claude Code and Codex in the cloud

Studied on 2026-11-23, for offering agents that run in the cloud, always on and shared by a team,
as well as on each person's computer.

**Sources:**
- A shallow clone of github.com/diggerhq/opencomputer at commit `40bd39d` (committed November 21,
  and still the latest on November 23, 2026). The code was read, not built or run. The license is
  Apache 2.0. The part that stores and routes subscriptions in their cloud is not in it: it's an
  overlay their deploy replaces at build time (`services/managed-agents/src/computer/model-access.ts`).
- Their site and two posts:
  - [opencomputer.dev](https://opencomputer.dev);
  - [the launch post](https://opencomputer.dev/blog/opencomputer-open-source-devin-alternative)
    (November 13, 2026);
  - [the speed post](https://opencomputer.dev/blog/cloud-agents-as-fast-as-local)
    (October 30, 2026).
- What the providers allow:
  - [Claude Code: legal and compliance](https://code.claude.com/docs/en/legal-and-compliance);
  - the [Agent SDK overview](https://code.claude.com/docs/en/agent-sdk/overview) and Anthropic's
    [Consumer Terms](https://www.anthropic.com/legal/consumer-terms);
  - OpenAI's [Sign in with ChatGPT](https://developers.openai.com/siwc/quickstart) docs, its
    [open-source overview](https://developers.openai.com/siwc/token-sharing-open-source),
    [sign-in flow](https://developers.openai.com/siwc/token-sharing-open-source/sign-in),
    [self-hosted machines](https://developers.openai.com/siwc/token-sharing-open-source/self-hosted-vms)
    and [Codex app-server guide](https://developers.openai.com/siwc/token-sharing-open-source/codex-app-server);
  - OpenAI's [Terms of Use](https://openai.com/policies/terms-of-use/), and Codex's
    [authentication](https://learn.chatgpt.com/docs/auth) and
    [CI](https://learn.chatgpt.com/docs/auth/ci-cd-auth) guides.
- A fact-check of this note against the code and those pages, on November 23, 2026.

The product is `@Computer`: mention it in a Slack thread with a task, and it works on the task
while the thread watches and steers. The result is a pull request. The agent part is called
**Calvin** and lives in `computer/`; paths below are under it unless they say otherwise. The
repository's `SELFHOSTING.md` is about their older product, sandboxes as full virtual machines
under QEMU, not about this.

## 1. The shape

Three pieces, with a small contract between them (`src/protocol.ts`):

```
Slack ──HTTPS──▶ gateway ◀──WebSocket, dialed out── host agent ──▶ one runner per thread ──▶ the agent
```

- **Gateway.** Slack's endpoint, the table of sessions, secrets, people, and GitHub App tokens.
  - It's a Cloudflare Worker with a Durable Object per organization (`services/managed-agents`), in
    their cloud and in the documented self-hosting. A Node version in `src/gateway/` is what a
    laptop and their checks use.
  - It keeps nothing a session needs while running, so it can restart at any time.
- **Host agent**, on a virtual machine: one per organization, sized to its plan.
  - It dials out to the gateway over a WebSocket, so the machine needs no open ports.
  - It makes a workspace for each thread, starts a runner per active thread, finds runners again
    after it restarts, stops idle ones, and hands git short-lived GitHub tokens.
- **Runner:** one agent session per process. It posts to Slack itself, so streamed text doesn't
  pass through the gateway.

The contract is JSON, one object per WebSocket frame or socket line. Unknown message types are
ignored, so either side can be newer (`PROTOCOL_VERSION = 5`):
- **Gateway to host:** `welcome`, `deliver` (a message for a session, with its credentials and
  secrets), `action` (a button clicked), `stop`, `secrets`, `people`.
- **Host to gateway:** `hello` (its sessions and the model profiles it has), `session` (status
  reports), `token` (asking for a GitHub token), `spawn`, `secret-request`, `preview`.

**This is the shape yaklet already has.** yaklet's server is Workers plus a Durable Object per
workspace, and the desktop app is a host that dials out over the workspace's WebSocket. It says
which agents it runs (`ClientMsg::Host`) and writes their answers as they work. What OpenComputer
adds is a host that isn't anyone's laptop.

## 2. How Claude Code runs

`src/runner/harness/claude/`.

- **It runs through the Claude Agent SDK** (`@anthropic-ai/claude-agent-sdk`). Each thread gets
  one long-lived `query()`, fed by streaming input from an inbox (`process.ts`).
- **Messages sent while it works steer it:** they're picked up at the next tool step. `!! <text>`
  interrupts it and starts again with that text.
- **What it's started with:**
  - Claude Code's own system prompt (`preset: 'claude_code'`) with Calvin's text appended, and the
    workspace's `AGENTS.md`;
  - `settingSources: ['project']`;
  - the permission mode (`default`, `acceptEdits`, `plan`, `auto` or `bypassPermissions`);
  - `resume` with the SDK's session id, so a restarted runner carries on the same conversation;
  - an MCP server of their own tools: `send_file`, `spawn_thread`, `request_secret`,
    `checkout_repo`, previews.
- **Approvals become Slack buttons:** permission prompts, `AskUserQuestion` and plan approval.
  Replying in the thread counts as an answer.
- **Spare runners:** a pool keeps Claude Code started and parked (`SP_POOL_SIZE`, default 2). A
  new thread's first message claims one and skips the start-up.
- **Long conversations are summarised in a fork:** past 120,000 tokens, between turns, and the
  fork replaces the conversation only if no message arrived meanwhile (`shadow.ts`).

## 3. How Codex runs

`src/runner/harness/codex/`.

- **It runs as `codex app-server`,** a pinned Codex binary, driven over JSON-RPC on stdin and
  stdout (`app-server.ts`): `thread/start`, `turn/start`, deltas, approvals.
- **Each session has its own `CODEX_HOME`**, named by a hash of the session's key, with mode 700.
- **Codex never logs in.** No `auth.json` is written (`config.ts`). It's configured with a custom
  model provider whose address is a port on 127.0.0.1 and whose key is a placeholder:

  ```toml
  model_provider = "calvin"
  approval_policy = "never"
  sandbox_mode = "danger-full-access"
  [model_providers.calvin]
  base_url = "http://127.0.0.1:<port>/v1"
  env_key = "CALVIN_MODEL_KEY"
  ```

- **The port passes connections to the model proxy** (next section), but only from processes in
  the runner's own cgroup (`loopback.ts`, `peer.ts`). Every runner runs as the same Unix user, so
  anything else on the machine could otherwise use that runner's model access.
- **A thread picks its agent:** its first message can start with `+codex`. The default is
  Claude Code.

## 4. Credentials never in the session: the model proxy

`modelproxy/` (Go, one static binary, documented in its README).

- **Sessions only ever see a placeholder.**
  - A session's model client (Claude Code, Codex, anything that takes a base address) connects to
    the proxy's Unix socket.
  - The proxy knows which session is calling from the socket's peer credentials. It removes the
    placeholder, puts on the session's real credential, and forwards the request.
  - So the key is never in the session's environment, files or logs.
- **The host binds each session to a profile** over a control socket: which upstream and which
  credential. Profiles are configuration, not code. Four ship:
  - `anthropic-key`: `api.anthropic.com` with `X-Api-Key`;
  - `claude-oauth`: the same upstream with a Bearer token, for a Claude subscription;
  - `openrouter`;
  - `openai-key`: Responses over HTTP and WebSocket.
- **Any compatible gateway is one more JSON entry.** A profile has an allowlist of routes, and
  anything else gets a 404.
- **The proxy also:**
  - caps how many requests can be in flight;
  - reports rate-limit headers back to the host;
  - refuses with a clear reason (an unknown caller, the wrong credential, an unbound session, an
    unknown route);
  - restarts without dropping connections.
- **Session secrets are handled the same way.** `!secret NAME` opens a private Slack form, scoped
  to the session, the person or the workspace, and stored with AES-GCM in the organization's
  Durable Object.
  - On the machine they go to a per-session tmpfs directory that Claude Code sources before each
    command (`CLAUDE_ENV_FILE`).
  - Known values are replaced by `[secret:NAME]` in anything posted.

**Telling sessions apart isn't keeping them apart.** The proxy's README says so: "Sessions that run
as plain units of one user, without containers, can move between each other's units: there this is
routing, not isolation". `peer.ts` says the same: a session's shell "can move itself into another
runner's cgroup and then pass this check". So while sessions run as one Unix user, any of them can
use another's model credential, which may be a teammate's plan or key. It becomes a boundary only
with a container or a Unix user per session.

This is the same idea as yaklet's model relay (#36): agents get a workspace model token, never
the gateway's key. OpenComputer adds binding by socket identity, and a profile per upstream.

## 5. Bringing a subscription, as they do it

Their homepage says "Bring your own subscription: Claude Pro or Max, ChatGPT Plus or Pro". When a
plan hits its limit, it offers a choice: "Switch to our tokens" at API prices, or wait for the
reset.

- **Claude** (`cli/src/computer-connect.ts`):
  - Their CLI runs `claude setup-token` on the person's machine and reads the `sk-ant-oat01-…`
    token off the terminal screen.
  - It sends the token to their server with a one-time code from the dashboard.
  - There are paste routes too: a dashboard form for the token, and `!claude connect` in Slack.
- **ChatGPT** (`cli/src/codex-oauth.ts`):
  - Their CLI re-implements the Codex CLI's browser sign-in. It uses Codex's own OAuth client id
    (`app_EMoamEEZ73f0CkXaXp7hrann`), its own listener on 127.0.0.1:1455, and
    `codex_cli_simplified_flow`, and it sets the originator to `codex_cli_rs` or `opencode`.
  - The result is shaped as Codex's `auth.json`. There's also `!codex connect`, which asks to
    "paste the auth.json `codex login` wrote".
- **Whose plan a thread runs on.** In their cloud, a person connects their own plan, and the
  threads they own run on it (the dashboard's "Agent for your threads"; "the owner's ChatGPT seat"
  in `model-access.ts`). Teammates who steer those threads, which anyone in the thread can by
  default (section 8), use that person's plan too. One organization seems to allow one connected
  subscription ("Another member already connected a subscription for this organization").
- **Where the ChatGPT calls leave from.** For @Computer, Codex's requests leave from the machine's
  model proxy ("Calvin never holds a ChatGPT token (the proxy does)", `serve.ts`). Their gateway
  calls `chatgpt.com/backend-api/codex/responses` itself only for their separate serverless agents.
- **The Node gateway** uses one pasted setup-token for every thread of every person
  (`src/gateway/main.ts`). The documented self-hosting uses an Anthropic API key, so it can't
  connect a subscription at all.

## 6. What the providers allow

**Anthropic** ([legal and compliance](https://code.claude.com/docs/en/legal-and-compliance)):
- **Hosting Claude Code in a product is allowed** under the Commercial Terms ("in hosted sandboxes
  or other agent infrastructure"), on two conditions:
  - The binary isn't modified, and none of its sign-in methods are removed.
  - "Customers may not pay for, resell, or intermediate Claude usage on their end users' behalf.
    Each end user must authenticate with their own Anthropic API key, Claude subscription plan
    credentials, or 3P inference provider credential."
- **On credentials:** "Developers building products or services … including those using the Agent
  SDK, should use API key authentication." "Anthropic does not permit third-party developers to
  offer Claude.ai login into their own applications, or to route requests through Free, Pro, Max,
  or Ultra plan credentials on behalf of their users. Moreover, developers may not collect, store,
  or intermediate Claude.ai credentials or session tokens — sign-in to a Claude account must
  complete through Anthropic's own flow."
- **What stays allowed:**
  - A company provisioning its own API key "for use by the customer's own authorized users",
    billed to the key's owner.
  - "An end user … signing in to the unmodified Claude Code binary with their own Claude
    subscription, including where a platform hosts Claude Code."
- **The Agent SDK overview:** "Unless previously approved, Anthropic does not allow third party
  developers to offer claude.ai login or rate limits for their products, including agents built on
  the Claude Agent SDK."
- **Sharing a plan:** the [Consumer Terms](https://www.anthropic.com/legal/consumer-terms), which
  cover Free, Pro, Max and Ultra: "You may not share your Account login information, Anthropic API
  key, or Account credentials with anyone else. You also may not make your Account available to
  anyone else." Plan limits "assume ordinary, individual usage". Team and Enterprise plans come
  under the Commercial Terms instead, and the routing ban above names only the consumer plans.
- **For questions about a use case,** the legal page says to contact sales.

**OpenAI:**
- **Accounts aren't to be shared:** "You may not share your account credentials or make your
  account available to anyone else" ([Terms of Use](https://openai.com/policies/terms-of-use/)).
- **Automation should use API keys:** "Use API key authentication for programmatic Codex CLI
  workflows, such as CI/CD jobs" ([authentication](https://learn.chatgpt.com/docs/auth)). The
  [CI guide](https://learn.chatgpt.com/docs/auth/ci-cd-auth) says "The right way to authenticate
  automation is with an API key", and its account-login pattern "does not apply to … generic OAuth
  clients outside Codex".
- **There's an official route for using a plan in another app,**
  [Sign in with ChatGPT](https://developers.openai.com/siwc/quickstart):
  - ChatGPT plan usage is "available to all open-source partners and selected private clients".
  - But it covers "open-source and locally hosted apps. If you're interested in offering it in a
    paid or remotely hosted app, complete the interest form"
    ([overview](https://developers.openai.com/siwc/token-sharing-open-source)).
  - Each person's first sign-in registers a client for them (`client_id=dynamic_agent_client`,
    with an `agent_name_hint` and a required `ext_agent_host_id`), "bound to the authenticated user
    and the workspace" ([sign-in](https://developers.openai.com/siwc/token-sharing-open-source/sign-in)).
  - The callback must be on 127.0.0.1. For a remote machine, the guide says to "Complete OAuth
    locally" and copy the credential over, and "Host-specific usage attribution and revocation of
    ChatGPT plan access for transferred sessions are not yet available"
    ([self-hosted machines](https://developers.openai.com/siwc/token-sharing-open-source/self-hosted-vms)).
  - With Codex, the [app-server guide](https://developers.openai.com/siwc/token-sharing-open-source/codex-app-server)
    starts `codex app-server` with a provider whose key is the person's access token
    (`ACCESS_TOKEN`, `base_url = "https://api.openai.com/v1"`).
  - Business plans can take part too: admins allow each app and set how much of each member's
    allowance it may use ([help](https://learn.chatgpt.com/docs/sign-in-with-chatgpt)).

**On a plain reading of these pages, parts of OpenComputer's subscription model look out of bounds:**
- collecting and storing Claude setup-tokens and ChatGPT `auth.json` files;
- driving a Claude plan through the Agent SDK;
- reusing the Codex CLI's own OAuth client, presenting itself as Codex or OpenCode, in a paid,
  hosted product;
- teammates steering threads that run on one person's plan;
- "use ours at cost" for Claude, which runs Claude Opus 5.5 through OpenRouter on their key.

They may have agreements with Anthropic and OpenAI; nothing in the repository says so.

**The same reading reaches yaklet's desktop app today.** yaklet runs Claude through
`claude-agent-acp` (`crates/app/src/agents.rs`), an ACP adapter "powered by the Claude Agent SDK",
and it runs on whatever the person's `claude` is signed in with, which may be a plan. The legal page
also says it doesn't stop a person signing in to the unmodified binary with their own plan, and the
SDK runs that binary, so this is a question to put to Anthropic, not a settled answer. Until then,
the options are:
- an API key for Claude agents;
- an adapter that drives the `claude` CLI itself;
- asking Anthropic.

## 7. Workspaces, isolation and speed

- **One virtual machine per organization**, Ubuntu 24.04 (`deploy/vm/provision.sh`):
  - Everything lives on a `/data` volume, so the machine can be replaced.
  - It updates itself from release bundles.
  - The runner user can't reach the cloud's metadata server (an iptables rule).
  - They recommend allowing outbound traffic only.
- **Runners:**
  - Today each runner is a `systemd --user` unit, so each has its own cgroup.
  - Running each session in its own rootless Podman container is being rolled out: Calvin's README
    still says "for trying out only", but `provision.sh` has a one-time migration from systemd to
    Podman, and the main README says "Each session is isolated with rootless Podman". Until then,
    sessions on a host could read each other's environment.
- **A workspace per thread:**
  - Each person has clones of the configured repositories.
  - Each thread gets a `git worktree` of each, on branch `sp/<key>`, fetched when the thread
    starts. No thread waits for a clone: missing ones are cloned in the background, and those
    marked `"clone": "lazy"` are partly cloned when a thread checks them out.
  - Idle build folders (`node_modules`, `target`) are cleared after a day; idle worktrees with
    nothing unpushed are removed after 14 days.
- **State is written to disk first, then kept elsewhere:**
  - Each session's event journal is mirrored up to a Durable Object per session (`SessionLog`), with
    large events spilled to R2 (`services/managed-agents/src/computer/session-log.ts`).
  - The README says state is "persisted to a git-backed store", the homepage that "Another VM can
    pick up the same session", and the launch post that session files are "backed up to a repo after
    each turn". No code for a git-backed store was found at this commit.
- **Why one shared machine, not a sandbox per session** (the launch post):
  - They tried three setups: the agent in a Durable Object with a separate sandbox; agent and
    sandbox together in microVMs; and agent and sandbox together in a durable machine.
  - The first was slow from a network round trip on every `grep` and `bash`. The second suffered
    disk latency spikes from keeping the disk in S3.
  - The durable machine was "up to 3x faster": first push in 24 s against 53–72 s for others.
  - Heavy builds and preview environments can go to a sandbox, but not on every turn.
- **Cost:** at about 640 session-hours a month (four engineers keeping an agent busy all day), they
  say one always-on 4-vCPU machine is cheaper than an E2B sandbox per session.

## 8. Built for a team

- **Who can drive a session.** It runs as its owner: their repositories, secrets and credentials.
  - By default anyone in the thread can steer it. The owner can restrict that to themselves or to
    named people (`!access`).
  - Others' messages are kept as context. Mentioning the bot asks the owner, with **Allow**.
- **It knows when to stay quiet.** Each message reaches it with who sent it and whether it
  mentions the bot, and it can answer `<no-reply/>`.
- **Settings:** a model tier per thread (`+smart`, `+fast`); `!status`, `!diff`, `!restart`,
  `!done`.
- **Their pricing:**
  - $20 a month for 2,000 "work minutes" for the whole Slack workspace, metered by the second
    while it works. Waiting is free.
  - Models on your own plan or key, or theirs at API prices.
  - Self-hosting is free under Apache 2.0.

## 9. What this means for yaklet

yaklet already has most of this:
- agents as members of a workspace;
- a host that dials out and runs them over ACP (`claude-agent-acp`, `codex-acp`, OpenCode, Gemini
  and Goose);
- answers that show their work as they go, with approvals;
- the model relay, the vault and sites.

What's missing is a host that's always on and isn't someone's laptop.

1. **A headless host.**
   - Take the agent host out of the desktop app (`agent_host.rs`, `acp.rs`, `agents.rs`) into a
     crate, and build a Linux binary, say `yaklet-host`.
   - It speaks the same WebSocket protocol, authenticated with a host token minted per workspace.
   - It runs on one machine per workspace: the company's own (self-hosted) or one we run (hosted).
   - OpenComputer's numbers argue for one durable machine with good disks, not a sandbox per turn.
     Cloudflare Containers would keep the hosted version on our own platform, as long as the whole
     agent runs inside the container (their finding on round trips).
2. **Team agents.**
   - Today an agent belongs to a person and answers only them.
   - A cloud agent could belong to the workspace, with a setting for who may give it work:
     everyone, some people, or its owner. That is OpenComputer's "drivers".
   - Approvals go to whoever asked, or to its drivers.
3. **Model access without credentials in the session.**
   - Extend the model relay to bind each session to a credential by who's calling, as
     oc-modelproxy does.
   - Allow Anthropic and OpenAI API keys, Bedrock and Vertex, alongside the gateways it relays now.
   - The agent holds only a token that's useless elsewhere.
   - This keeps a key out of an agent's reach only once each session runs as its own user or in its
     own container (step 6). Until then, sessions on one machine can use each other's.
4. **Credentials the providers allow.**
   - **Team agents use the company's own API key**, kept in the workspace's vault and billed to the
     company. That's allowed "for use by the customer's own authorized users". A workspace's
     guests may be from outside the company, so whether a team agent serves guests should be a
     setting, off by default.
   - **Personal plans need care:**
     - **Claude:** the safe route is an API key. A person signing in to the unmodified `claude`
       binary with their own plan is allowed, but yaklet runs Claude through the Agent SDK (section
       6), so ask Anthropic before offering plans, on the desktop or in the cloud. If it's done, the
       sign-in must be the binary's own flow, the credential stays in the binary's own store, which
       yaklet's code never reads, and it should answer only its owner.
     - **Codex:** OpenAI's open-source Sign in with ChatGPT flow fits the desktop app, or a machine a
       company runs itself, once yaklet's source is public (today the repository is private and has
       no LICENSE file; MIT appears only in `Cargo.toml` and the README). A cloud host that yaklet
       runs is "remotely hosted" and needs OpenAI's approval through the interest form. Sign-in
       would happen in the desktop app, then move to the host with its own host id. yaklet runs
       Codex through `codex-acp` today, not `codex app-server`.
     - **One person's plan is never shared:** no teammates driving it, on either provider.
   - **"Use yaklet's" models:** none of the pages cited covers gateways or open models; check each
     provider's terms. For Claude Code, paying for usage on someone's behalf needs an agreement with
     Anthropic first.
5. **Workspaces from git.**
   - A GitHub App for tokens.
   - A worktree per conversation or thread, on its own branch, ending in a push and a pull
     request.
   - Repositories cloned ahead, and cleaned up when idle, as section 7 describes.
6. **Locking the machine down.**
   - Outbound traffic only, and no access to the metadata server.
   - Each session as its own user or container: the boundary step 3 depends on.
   - Secrets in a per-session tmpfs, kept out of what's posted.

Steps 1 to 3 with company API keys are worth doing first: they make today's agents always on, and
shared. Step 6 has to come with them before a team agent shares a machine with anything that holds
another credential. Personal plans wait on the providers' answers.
