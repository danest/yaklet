# How OpenComputer runs Claude Code and Codex in the cloud

Studied on 2026-11-23, for offering agents that run in the cloud, always on and shared by a team,
as well as on each person's computer.

**Sources:**
- A shallow clone of github.com/diggerhq/opencomputer at commit `40bd39d` (November 23, 2026).
  The code was read, not built or run. The license is Apache 2.0.
- Their site and two posts:
  - [opencomputer.dev](https://opencomputer.dev);
  - [the launch post](https://opencomputer.dev/blog/opencomputer-open-source-devin-alternative)
    (November 13, 2026);
  - [the speed post](https://opencomputer.dev/blog/cloud-agents-as-fast-as-local)
    (October 30, 2026).
- What the providers allow:
  - [Claude Code: legal and compliance](https://code.claude.com/docs/en/legal-and-compliance);
  - the [Agent SDK overview](https://platform.claude.com/docs/en/agent-sdk/overview);
  - OpenAI's [Sign in with ChatGPT](https://developers.openai.com/siwc/quickstart) docs and its
    [Codex app-server guide](https://developers.openai.com/siwc/token-sharing-open-source/codex-app-server).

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
  - In their cloud it's a Cloudflare Worker with a Durable Object per organization
    (`services/managed-agents`). A Node version in `src/gateway/` is the self-hosted and laptop
    alternative.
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
  - its own system prompt, plus a note about the workspace;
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

This is the same idea as yaklet's model relay (#36): agents get a workspace model token, never
the gateway's key. OpenComputer adds binding by socket identity, and a profile per upstream.

## 5. Bringing a subscription, as they do it

Their homepage says "Bring your own subscription: Claude Pro or Max, ChatGPT Plus or Pro". If a
plan hits its limit, the agent goes on with their tokens at API prices.

- **Claude** (`cli/src/computer-connect.ts`):
  - Their CLI runs `claude setup-token` on the person's machine and reads the `sk-ant-oat01-…`
    token off the terminal screen.
  - It sends the token to their server with a one-time code from the dashboard.
  - It's stored for the organization's computer and used through the `claude-oauth` profile.
- **ChatGPT** (`cli/src/codex-oauth.ts`):
  - Their CLI runs the Codex CLI's own browser sign-in: the same OAuth client id, the same
    localhost:1455 callback, and `codex_cli_simplified_flow`.
  - The resulting tokens go to their gateway, which calls
    `chatgpt.com/backend-api/codex/responses` with them (`services/managed-agents`).
- **Either is connected to the organization's computer, not to one person.** A thread's session
  runs as whoever started it, but everyone in the thread can steer it by default (section 7).

## 6. What the providers allow

**Anthropic** ([legal and compliance](https://code.claude.com/docs/en/legal-and-compliance)):
- **Hosting Claude Code in a product is allowed** under the Commercial Terms ("in hosted sandboxes
  or other agent infrastructure"), on two conditions:
  - The binary isn't modified, and none of its sign-in methods are removed.
  - "Customers may not pay for, resell, or intermediate Claude usage on their end users' behalf.
    Each end user must authenticate with their own Anthropic API key, Claude subscription plan
    credentials, or 3P inference provider credential."
- **On credentials:** "Developers building products or services … including those using the Agent
  SDK, should use API key authentication." Anthropic does not permit them "to route requests
  through Free, Pro, Max, or Ultra plan credentials on behalf of their users", and "developers
  may not collect, store, or intermediate Claude.ai credentials or session tokens — sign-in to a
  Claude account must complete through Anthropic's own flow."
- **What stays allowed:**
  - A company provisioning its own API key "for use by the customer's own authorized users",
    billed to the key's owner.
  - "An end user … signing in to the unmodified Claude Code binary with their own Claude
    subscription, including where a platform hosts Claude Code."
- **Plan limits** "assume ordinary, individual usage of Claude Code and the Agent SDK".
- The Agent SDK overview says the same: no claude.ai login or plan limits in third-party
  products, unless approved.

So, as far as these terms go, parts of OpenComputer's subscription model look out of bounds:
- collecting and storing `setup-token` tokens;
- driving them through the Agent SDK;
- one subscription serving a whole team's threads;
- "use ours at cost" for Claude.

They may have an agreement with Anthropic; nothing in the repository says so.

**OpenAI** ([Sign in with ChatGPT](https://developers.openai.com/siwc/quickstart)):
- **There's an official route for this.** An app registers as a client, the person signs in and
  consents to Responses API scopes, and eligible Plus and Pro usage counts against their plan.
- **Who can use it:** it's "available to all open-source partners and selected private clients".
  yaklet is MIT-licensed.
- **With Codex:** the [app-server guide](https://developers.openai.com/siwc/token-sharing-open-source/codex-app-server)
  starts `codex app-server` with a provider whose key is the person's access token (`ACCESS_TOKEN`,
  `base_url = "https://api.openai.com/v1"`). The app renews the token and restarts app-server with
  `thread/resume`.
- **How OpenComputer differs:** it reuses the Codex CLI's own OAuth client instead.

## 7. Workspaces, isolation and speed

- **One virtual machine per organization**, Ubuntu 24.04 (`deploy/vm/provision.sh`):
  - Everything lives on a `/data` volume, so the machine can be replaced.
  - It updates itself from release bundles.
  - The runner user can't reach the cloud's metadata server (an iptables rule).
  - They recommend allowing outbound traffic only.
- **Runners:**
  - Today each runner is a `systemd --user` unit, so each has its own cgroup.
  - Running each session in its own rootless Podman container is being tried out (`SP_LAUNCH=podman`,
    "for trying out only"). Until each person has their own Unix user, sessions on a host could read
    each other's environment.
- **A workspace per thread:**
  - Each person has clones of the configured repositories.
  - Each thread gets a `git worktree` of each, on branch `sp/<key>`, fetched when the thread
    starts. No thread waits for a clone: missing ones are cloned in the background, and big ones
    lazily.
  - Idle build folders (`node_modules`, `target`) are cleared after a day; idle worktrees with
    nothing unpushed are removed after 14 days.
- **State is written to disk first, then kept elsewhere:**
  - Each session's event journal is mirrored up to a Durable Object.
  - The README says session state is "persisted to a git-backed store", so another machine can
    pick a session up.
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
4. **Credentials the providers allow.**
   - **Team agents use the company's own API key**, kept in the workspace's vault and billed to the
     company. Section 6 allows this for its own people.
   - **A person's subscription only through the provider's own sign-in, for their own work:**
     - **Claude:** the person signs in to the unmodified `claude` binary on the cloud machine,
       through Anthropic's flow. yaklet never sees or stores the token. Since the SDK route asks
       for API keys, a subscription session should run the CLI itself, and answer only its owner
       ("ordinary, individual usage").
     - **Codex:** register yaklet as an open-source Sign in with ChatGPT client, and start
       `codex app-server` with the person's access token, as OpenAI's guide shows.
   - **"Use yaklet's" models** stays fine for gateways and open models. For Claude Code, paying for
     usage on someone's behalf needs an agreement with Anthropic first.
5. **Workspaces from git.**
   - A GitHub App for tokens.
   - A worktree per conversation or thread, on its own branch, ending in a push and a pull
     request.
   - Repositories cloned ahead, and cleaned up when idle, as section 7 describes.
6. **Locking the machine down.**
   - Outbound traffic only, and no access to the metadata server.
   - Each session as its own user or container.
   - Secrets in a per-session tmpfs, kept out of what's posted.

Steps 1 to 3 are worth doing first: they make today's agents always on, and shared. Steps 4 to 6
make it something a company can trust with its repositories and keys.
