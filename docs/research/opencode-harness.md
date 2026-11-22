# How OpenCode builds its agent

Studied on 2026-11-23 for yaklet's own agent: written in Rust, running on each person's computer,
speaking ACP to the app, and reaching models through OpenRouter, Vercel AI Gateway or Cloudflare
AI Gateway.

**Source:** a shallow clone of github.com/sst/opencode at commit `10144b5` (November 23, 2026).
The code was read, not built or run. The license is MIT ("Copyright (c) 2025 opencode"), so its
logic, prompts and constants can be copied, keeping the notice.

**This is OpenCode 2.3, which differs a lot from what most write-ups describe:**
- The engine, `packages/core`, is about 91,000 lines of TypeScript built on the Effect library.
- They wrote their own model layer, `packages/ai`, about 37,000 lines. The Vercel AI SDK is only a
  fallback.
- `packages/cli-rs/crates/acp` is a Rust crate, but only a thin bridge: it starts the TypeScript
  server and talks to it over HTTP. It's still a good reference for how ACP messages look.
- Older features are gone: clearing old tool output, spotting loops, and checking edits with the
  language server.

The paths below are under `packages/`.

## 1. The loop

`core/src/session/runner/llm.ts` and `core/src/session/runner/step.ts`.

- **Each pass of a turn:**
  - takes any messages waiting from the person;
  - checks whether the conversation needs summarising;
  - calls the model.
- **Tools run while the reply is still arriving.** Each tool call starts as soon as it comes in.
  When the reply ends, it waits for them all. Every tool's output is cut down the same way (see
  section 2).
- **The turn ends when the model asks for no tools.** It goes on while any tool was called.
- **At the output limit:** when the model stops because it ran out of output, OpenCode adds: "Your
  last response hit the output token limit… Do not apologize, recap, or repeat yourself. Break the
  remaining work into smaller pieces." After two of those in a row, it gives up.
- **Bad tool input:** JSON that's malformed, or cut off by the limit, isn't run. It goes back to
  the model as an error, with part of what it sent.
- **Retries** (`core/src/model-retry.ts`):
  - It waits longer each time, from 2 seconds up to 10 between tries, up to 10 tries, with some
    randomness.
  - It follows the provider's "retry after", up to 15 minutes.
  - No network (ENOTFOUND and the like) has its own budget: up to an hour, at most 30 seconds
    between tries.
  - A timeout is tried again at most 3 times.
  - It only retries if nothing has come back yet. After that, the error goes on the message.
- **Too long:** if the provider says the conversation is too long before replying, OpenCode
  summarises it and tries once more.
- **Step limit:** off by default. When one is reached, the last request asks for a plain-text
  answer ("Tools are disabled… Respond with text only", then what's done and what's left). It sets
  `toolChoice: "none"`, but keeps sending the tool list so the provider's cache still matches.
- **Stopping:**
  - When the person stops it, each running tool is asked to stop; after 5 seconds, anything still
    running is ended.
  - Calls that didn't finish are marked "Tool execution interrupted".
  - Declining a permission ends the step, unless the person gave a reason (see section 4).
  - After a crash, the next turn first marks any tools left "running" as interrupted.
- **Messages sent mid-turn:** a "steer" message is picked up at the next step. A normal one waits
  for the turn to end (`session/inbox.ts`).

## 2. Tools

`core/src/tool/plugin/*.ts`.

**The tools:** `read`, `write`, `edit`, `patch`, `shell`, `glob`, `grep`, `webfetch`, `websearch`,
`todowrite`, `question`, `skill` and `subagent`, plus experimental image and video generation.
- There's no "bash" tool: calls to `bash` are treated as `shell`.
- There's no `list`: `read` handles folders.

**Different models get different tools** (`tool/model-policy.ts`): GPT-5 and later get `patch`,
and not `edit` or `write`. Every other model gets `edit` and `write`, and not `patch`.

| Tool | Takes | What matters |
|---|---|---|
| `read` | `path`, `offset?`, `limit?` | See below. |
| `write` | `path`, `content` | Makes any missing folders, and runs the formatter if one's set up. |
| `edit` | `path`, `oldString`, `newString`, `replaceAll?` | Matches in three steps (below). Must match exactly once unless `replaceAll`. Keeps the file's line endings. |
| `patch` | `patchText` | Codex's `*** Begin Patch` format. It's also sent as a grammar, so models that support grammars can only write valid patches. Context lines are matched exactly, then ignoring trailing spaces, then trimmed, then with unicode normalised. |
| `shell` | `command`, `workdir?`, `timeout?` (2 minutes by default), `background?` | See below. |
| `glob`, `grep` | `pattern`, `path?`, `include`, `literal`, `caseSensitive` | Uses ripgrep. 100 results by default. |
| `webfetch` | `url`, `format` (markdown by default, text, or html), `timeout?` (up to 120 seconds) | Turns HTML into markdown, up to 5 MB. |
| `todowrite` | `todos[{content, status}]` | Pending, in progress, completed or cancelled. Each call sends the whole list, which replaces the last one. |
| `subagent` | `agent`, `description`, `prompt`, `model?`, `sessionID?` | Always runs in the background; the result comes back later as a `<background-result>`. Giving a `sessionID` sends a follow-up to one already running. |

**`read`:**
- Lines come back as `N: text`.
- Limits: 2,000 lines, 50 KB, and 2,000 characters a line.
- A NUL byte means the file isn't text, and it's refused.
- Images and PDFs up to 20 MB come back as themselves.
- When there's more, it ends with `[Output truncated. Continue reading with offset: N]`.
- A missing file gets "did you mean…" suggestions: similar names, the wrong project folder, or the
  nearest folder that exists.
- After reading, it finds any `AGENTS.md` or `CLAUDE.md` nearby and adds them as instructions.

**How `edit` matches** (`edit.ts`):
1. Exactly, with Windows line endings turned into plain ones (as the model saw the file).
2. Then, with curly quotes, dashes and odd spaces made plain.
3. Then, line by line, ignoring spaces at the ends of lines.

When nothing matches, the error helps. It says "newString is already in the file, so this edit
may already be applied", or "The closest lines in the file:" and up to 12 numbered lines. That
saves the model reading the file again, and it's the best idea in OpenCode.

**`shell`:**
- Uses your `$SHELL` if it's one that works; fish and nushell aren't. Otherwise zsh on macOS, then
  bash, then sh. It runs `-c <command>`; for zsh it adds `+o nomatch`, so a pattern matching no
  files doesn't stop the command.
- Sets `AGENT=1`, `OPENCODE=1` and `OPENCODE_SESSION_ID`.
- **A command that runs out of time moves to the background, rather than being killed.** The model
  gets an ID and an output file, and a message when it finishes, with "DO NOT poll".
- Output is stdout and stderr together.

**Every tool's output is cut down the same way** (`core/src/tool-output.ts`). Over 2,000 lines or
50 KB, the whole output is saved to a file. The model sees the start and
`[showing lines 1-N of M; full output saved to <path>]`. Saved files are kept for 7 days.

## 3. What the model is told

**The main prompt** (`core/src/session/runner/prompt/system.txt`) is just 16 lines:
- "You are an AI agent running in OpenCode…"
- `# Harness`:
  - answers are shown as Markdown;
  - `<system-update>` blocks come from the harness, not the person;
  - `<background-result>` messages aren't the person speaking;
  - run tool calls that don't depend on each other at the same time.
- A line about each tool that's present.
- `# Communication`.
- `# Working in codebases`: follow the style already there, and treat changes you don't recognise
  as possibly the person's own.

**Prompts for particular models** (`core/src/plugin/optimize.ts`, `plugin/system-prompt/*.txt`):
- **GPT models** get their own prompt in place of the main one. It covers a channel for
  commentary, how a final answer reads, not starting subagents unless asked, no destructive git
  commands, and not assuming permission beyond what was asked.
- **Kimi, Trinity and Meta's "muse" models** have their own prompts.
- **Claude** gets two lines about how many code comments to write, added to the main one.
- **Gemini** gets nothing extra.

**What's added** (`core/src/instructions/builtins.ts`, `core/src/instruction-discovery.ts`):
- **The date, and an `<env>` block:** the working folder, the project's root, whether it's a git
  repository, the platform, and a temporary folder to use. Git status isn't included.
- **Instruction files:** `AGENTS.md`, or `CLAUDE.md` in a folder without one, plus
  `~/.claude/CLAUDE.md`. Each is added as `Instructions from: <path>` and its contents.
- **The instructions are fixed when the session starts.** If a file or the date changes later, a
  message saying what changed goes into the conversation instead, so the provider's cache still
  matches (`session/instruction-state.ts`). Plan mode works the same way, with `<system-update>`
  reminders near the end of the conversation.

## 4. Asking before acting

`core/src/permission.ts`.

**Rules:** each rule is an action, a pattern, and allow, ask or deny. The last rule that matches
wins; if none does, it asks.
- **The default rules allow everything,** except asking before reading `*.env` and `*.env.*`.
  `*.env.example` is allowed.
- `edit`, `write` and `patch` count as one action, `edit`.

**"Always allow" remembers a pattern for the project.**
- For shell commands, OpenCode splits the command into its parts and makes a pattern from each,
  such as `git status *`. A table says how many words make up each command: two for `git`, three
  for `bun run` or `aws`. The parser that does this is 2,600 lines.
- Commands it can't make sense of (eval, heredocs, `$(...)`) are asked about every time, and
  never remembered.
- Paths outside the project are asked about separately.

**Answers:**
- **Declining without a reason** ends the step.
- **Declining with a reason** goes back to the model as a tool error, so it reads the reason and
  carries on.
- **A decline** cancels the other questions waiting from the same message.
- **"Always"** answers any other waiting question it now covers.

**In ACP** (`cli-rs/crates/acp/src/permission.rs`):
- It sends `session/request_permission` with the options once (`allow_once`), always
  (`allow_always`) and reject (`reject_once`).
- The tool call includes what kind it is, where, and **a diff** (`{type:"diff", path, oldText,
  newText}`) for edits, writes and patches.

## 5. Long conversations

`core/src/session/compaction.ts`.

- **When:** once the conversation is within the larger of 15% or 16,000 tokens of the model's
  limit. That headroom can be configured.
- **Counting tokens:** what the provider said the last request used, plus a quarter of the
  characters of anything added since. Images count as 1,500 tokens and PDFs as 2,000.
- **The summary** follows a fixed template, with these sections: Objective; Requirements;
  Decisions; Work State (completed, active, blocked); Next Move; Relevant Files (at most 15);
  Important Context. The rules for it:
  - be brief, with exact paths and names;
  - carry forward only what the person asked for that isn't done yet;
  - note what state git is in (committed, pushed and so on);
  - "Do not mention the summary process."
- **After summarising,** the conversation starts with one message:
  `<conversation-checkpoint><summary>…</summary><recent-context>…</recent-context></conversation-checkpoint>`.
  The recent context is the last 15,000 tokens or so, word for word. A later summary updates this
  one rather than starting again.
- **Keeping the cache:** the request for a summary sends the whole conversation as usual, then
  asks for the summary, so the provider's cache is reused.
- **Done ahead:** about 60,000 tokens before it's needed, the summary is made in the background,
  ready to swap in.
- **Old tool output isn't cleared** from the conversation, since that would break the cache. It's
  only shortened in what's sent to make the summary.

## 6. Models and providers

**The model list** comes from `https://models.opencode.ai/experimental/v2.0/api.json`, a copy of
models.dev. A copy is built in, refreshed with an ETag at most every 5 minutes
(`core/src/models-dev.ts`).

**Caching** (`ai/src/cache-policy.ts`):
- At most 4 cache points are added for you: the last tool definition, the first and last parts of
  the instructions, and the last message. They're sent as `cache_control: {type:"ephemeral"}`,
  which OpenRouter honours.
- Every request carries an ID for the session, so the provider sends it to the same place:
  `prompt_cache_key`, and the headers `x-session-affinity`, `X-Session-Id` and
  `x-opencode-session`. Subagents use their parent session's ID.

**Reasoning from earlier turns** (`session/runner/to-llm-message.ts`): signed or encrypted
reasoning goes back only to the same provider and model. After switching model, reasoning is sent
as plain text.

**OpenRouter** (`ai/src/providers/openrouter.ts`, `core/src/plugin/provider/openrouter.ts`):
- `https://openrouter.ai/api/v1/chat/completions`, with `OPENROUTER_API_KEY` as the bearer token,
  and the headers `HTTP-Referer` and `X-Title`.
- The request body can carry:
  - `usage:{include:true}`, on by default;
  - `reasoning:{effort | max_tokens | enabled | exclude}`, with `max_tokens` kept at least 1,024
    and below the output limit;
  - a `provider` object for routing, and `models` for fallbacks;
  - `plugins`.
- Earlier answers go back with `reasoning_details`; `reasoning_content` and `reasoning_text` are
  left out.
- There's also a `/responses` route, with `store:false` and
  `include:["reasoning.encrypted_content"]`.

**Vercel AI Gateway** (`vercel-ai-gateway.ts`):
- `https://ai-gateway.vercel.sh/v1`, signed in with `AI_GATEWAY_API_KEY` or `VERCEL_OIDC_TOKEN`.
- **Which API each kind of model uses:**
  - GPT and Grok: `/responses`;
  - Meta's muse: `/chat/completions`;
  - everything else, Claude included: `/messages`, Anthropic's own API. "Each family uses the API
    whose Gateway translation carries its reasoning state across turns."
- Routing options go in `body.providerOptions.gateway`: `order`, `only`, `models`,
  `caching:"auto"`, `zeroDataRetention`, `byok`, `tags` and `user`.
- On `/chat/completions`, reasoning is sent as `reasoning:{enabled, max_tokens}`.

**Cloudflare AI Gateway** (`cloudflare-ai-gateway.ts`):
- `https://api.cloudflare.com/client/v4/accounts/{account}/ai/v1`, with `CLOUDFLARE_API_TOKEN` or
  `CF_AIG_TOKEN` as the bearer token, and the header `cf-aig-gateway-id` (`default` unless set).
- **OpenAI and Anthropic models** go to the provider's own API through the gateway instead:
  `https://gateway.ai.cloudflare.com/v1/{account}/{gateway}/openai` or `/anthropic/v1`, with a
  `cf-aig-authorization` header. The reason given: "Cloudflare's REST API rejects… system prompt
  blocks and `minimal` reasoning effort."
- Model names are rewritten: the provider prefix comes off, and Anthropic names have their dots
  made dashes.
- Optional headers: `cf-aig-metadata`, `cf-aig-cache-ttl`, `cf-aig-cache-key`,
  `cf-aig-skip-cache` and `cf-aig-collect-log`.
- Set up from `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_GATEWAY_ID`.

**For yaklet:** OpenAI-style chat completions work fine through OpenRouter. On Vercel and
Cloudflare, OpenCode avoids them for Claude and GPT, so the model's reasoning carries across
turns. Either do the same, or accept losing that on those two gateways.

## 7. ACP

`cli/src/acp/*`, using `@agentclientprotocol/sdk` 1.6.0, and its Rust version,
`cli-rs/crates/acp/src/agent.rs`. `opencode acp` starts a private HTTP server and turns what it
says into ACP.

**Methods:**
- `initialize`, `authenticate`
- `session/new`, `session/load`, `session/resume`, `session/fork`, `session/list`,
  `session/delete`, `session/close`
- `session/set_mode`, `session/set_config_option`, `session/prompt`
- the notification `session/cancel`
- `_session/steering`, its own extension, for messages sent mid-turn

**What it says it can do:**
- load sessions;
- MCP over HTTP, but not SSE;
- images and embedded context in prompts;
- listing, forking, resuming, closing and deleting sessions, and extra folders.

**Model, effort and mode** are config options, rather than the older modes and models fields:
`session/new` returns `model` (every model, as `provider/model`), `effort` (as `thought_level`)
and `mode` (its agents, such as Build and Plan).

**What it sends while working:**
- `agent_message_chunk` and `agent_thought_chunk`;
- `tool_call`, then `tool_call_update` as it goes from pending to in progress to completed or
  failed, with the raw input and output;
- `available_commands_update`, `config_option_update` and `usage_update`;
- `compaction_update`, and `session_info_update` while retrying.

**Tool kinds** (`tools.rs`): shell is execute; webfetch is fetch; edit, patch and write are edit;
grep and glob are search; read is read; subagent is think; anything else is other.

**Stop reasons:** cancelled, max_tokens, refusal (a content filter), and otherwise end_turn.

**Questions:** the `question` tool becomes a form, but only if the app supports forms, and it
won't ask for anything that looks like a password or key. Without forms, the model is told to make
its own assumptions.

**Missing:** it never sends `plan` updates (to-dos only appear as tool calls), and it doesn't use
the app's file or terminal abilities; everything runs locally.

## 8. Sessions and storage

**SQLite, through Drizzle, recording events.** Each change is an event in an `event` table
(`aggregate_id`, `seq`, `type`, `data`). A projector of about 1,200 lines
(`session/projector.ts`) keeps the session, message, part, inbox and instruction tables in step.
- **Resuming** rebuilds the conversation from the stored messages. ACP's `session/load` replays
  them as message chunks and tool calls (`replay.rs`).
- **Titles** come from a hidden "title" agent, run in the background on the first message.
- **Undo** (`core/src/snapshot.ts`) uses a separate, hidden git repository. It records the files
  at the start and end of every step, and which changed. `session/revert.ts` puts files back as
  they were at a given message.

## 9. MCP

`core/src/mcp/client.ts` and `core/src/tool/mcp.ts`.

- Uses `@modelcontextprotocol/client`, over stdio or Streamable HTTP, with OAuth.
- **Time limits:** 30 seconds to start, 30 seconds to list tools, and 12 hours per call by default.
  Servers the app adds through ACP get 10 minutes per call.
- Follows `listChanged` for tools, prompts and resources.
- Tools are named `<server>_<tool>`, and each is its own permission action.
- A server's `instructions` are added as `<mcp_instructions><server name=…>`.

**MCP tools default to "Code Mode".** They aren't given to the model as tools. Instead the model
calls one `execute` tool with a small JavaScript-like program, such as
`tools["server"].tool({...})`, run by OpenCode's own interpreter (`packages/codemode`). Weaker
models often call the tools directly anyway, so OpenCode turns those calls into programs. That's
how yaklet's tools are reached when the agent is OpenCode. In our own agent, offer them as tools.

## 10. What to copy, and what not

**Worth copying:**
- the edit error that shows the closest lines;
- "did you mean" when reading a missing file;
- commands that run out of time moving to the background, with a message when they finish;
- saving long output to a file, and showing the start;
- treating the provider's cache as something to protect: instruction changes as messages, the
  tool list kept on the last step, no clearing old output, summaries that reuse the cache, and a
  session ID on every request;
- a separate retry budget for no network;
- declining with a reason, which lets the model carry on;
- repairing tool input: JSON inside a string, `"20"` for 20, placeholder nulls
  (`plugin/tool-input-repair.ts`);
- running the formatter after writes;
- picking up the `AGENTS.md` files in folders the agent reads.

**Mistakes, or more than it needs:**
- Effect everywhere, and 128,000 lines between the engine and the model layer: hard to follow.
- Its own model layer for about 40 providers.
- A 2,600-line shell parser just to make permission patterns.
- Code Mode on by default.
- Default rules that allow everything.
- Checking edits with the language server, removed and not back yet (a TODO in `edit.ts`).
- No ACP `plan` updates.

## What yaklet's agent needs, in order

**1. Useful on its own:**
- **A streaming client** for OpenAI-style chat completions: tool calls as they arrive, usage,
  reasoning, the four cache points, and `prompt_cache_key`.
- **The loop:** run tools in parallel as they arrive, and go on while tools are called. At the
  output limit, ask it to carry on (at most twice). Retry before anything comes back, waiting
  longer each time as above. At the step limit, ask for a plain-text answer.
- **Tools:** read, write, edit (the three steps and the closest-lines error), shell (2 minutes,
  then the background), grep, glob and todo, with long output saved to a file past 2,000 lines or
  50 KB.
- **Asking first:** rules where the last match wins and the default is to ask;
  `session/request_permission` with diffs; "always" remembering patterns for the project. For shell
  commands, a simple table of how many words make up each command is enough.
- **ACP:**
  - `initialize`, `session/new` with MCP servers, `session/prompt`, `session/cancel` and
    `session/load`;
  - `set_config_option` for model, effort and mode;
  - `usage_update`, and `plan` from the to-do list.
- **Storage:** SQLite for sessions, messages and parts; tools left running are marked interrupted
  when a session resumes.
- **An MCP client:** stdio and Streamable HTTP, with tools offered directly as `server_tool`.

**2. Next:**
- summarising long conversations: the template, the formula for when, and the checkpoint;
- recovering when the conversation's too long;
- prompts for particular models;
- finding `AGENTS.md` and `CLAUDE.md`, with changes as messages;
- undo, through a hidden git repository;
- webfetch, subagents, and `patch` for GPT models.

**3. Later:** summaries made ahead of time, messages mid-turn, formatters, and checking edits with
the language server.
