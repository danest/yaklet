# Research

Notes on how other products do things yaklet is building, kept so decisions can point back to
them. Each note says when it was researched and where its sources are; products change, so check
the dates.

| Note | What it's for |
|---|---|
| [Glean: integrations](glean-integrations.md) | The Integrations page: what admins connect and what each person connects, their app or yours, permissions, agents never holding credentials, approvals before acting. |
| [Viktor: integrations](viktor-integrations.md) | The Integrations page too: each connection owned by whoever connects it, shared or private, a Connect button in chat, off/automatic/ask per tool, and how it compares with Glean. |
| [OpenCode: how it builds its agent](opencode-harness.md) | yaklet's own agent: the loop, tools, instructions to the model, asking before acting, long conversations, gateways, ACP. |
| [OpenComputer: Claude Code and Codex in the cloud](opencomputer-cloud-agents.md) | Agents that run in the cloud for a whole team: a host that dials out, Claude Code through the Agent SDK and Codex as app-server, a model proxy so sessions never hold keys, a worktree per thread, and what Anthropic and OpenAI allow with subscriptions. |
