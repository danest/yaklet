# Research

Notes on how other products do things yaklet is building, kept so decisions can point back to
them. Each note says when it was researched and where its sources are; products change, so check
the dates.

| Note | What it's for |
|---|---|
| [TypingMind](typingmind.md) | Private questions from a message selection, team prompts and permission-aware handoffs. |
| [Slack for small teams](slack-small-teams.md) | Everyday chat coverage, gaps, suggested build order and the cost of self-hosting. |
| [Glean: integrations](glean-integrations.md) | The Integrations page: what admins connect and what each person connects, their app or yours, permissions, agents never holding credentials, approvals before acting. |
| [Viktor: integrations](viktor-integrations.md) | The Integrations page too: each connection owned by whoever connects it, shared or private, a Connect button in chat, off/automatic/ask per tool, and how it compares with Glean. |
| [OpenCode: how it builds its agent](opencode-harness.md) | yaklet's own agent: the loop, tools, instructions to the model, asking before acting, long conversations, gateways, ACP. |
| [OpenComputer: Claude Code and Codex in the cloud](opencomputer-cloud-agents.md) | Agents that run in the cloud for a whole team: a host that dials out, Claude Code through the Agent SDK and Codex as app-server, a model proxy so sessions never hold keys, a worktree per thread, and what Anthropic and OpenAI allow with subscriptions. |
| [Running yaklet free on Cloudflare](free-cloudflare-setup.md) | What a small team needs to run yaklet on its own Workers Free account: what's free and what isn't (email, R2 needs a card), how big a team stays free, and the simplest setup: a prebuilt API, `npm create yaklet`, then one Worker and a Deploy button. |
| [Shared channels between servers](shared-channels-federation.md) | Sharing a channel with another company's yaklet, as Slack Connect does: Slack, Teams, Matrix, XMPP, ActivityPub, Mattermost, Rocket.Chat and Zulip compared, servers signing their requests, and a small protocol where the channel's owner orders it and the other server dials in. |
| [Slack: the developer platform](slack-platform.md) | Webhooks, an API and bots a workspace can add: Slack's apps, tokens, incoming webhooks, Web API, signed events and Socket Mode, buttons and Block Kit; what Teams, Mattermost, Zulip and Discord do differently; a phased design for yaklet, with Slack-compatible webhooks and events delivered from the workspace's object. |
