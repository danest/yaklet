# Workflows

In web chat, open **Workspace tools → Workflows**. Select an action, enter the record ID and
choose **Check record**. Read the current title and status before confirming.
Local development uses fictional records with suggested IDs. No external
actions run in this mode. Finance uses the restricted payments collection.

## Bring your own service

Set WORKFLOW_WORKSPACE on the API Worker to the exact workspace ID,
WORKFLOW_URL to your fixed HTTPS gateway without query or credentials,
WORKFLOW_TOKEN as a secret, and WORKFLOW_CATALOG to a JSON array like this.

```json
[{"id":"sales","name":"Sales","button":"Schedule follow-up","scope":"company","example":""}]
```

Use a restricted Knowledge collection ID for private actions. Company gives
all full members edit access. Readers can look up a record. Editors and
managers can request an operation. Choose a distinct stable ID per operation.

The gateway receives an authenticated POST (bearer token) containing
`{"operation":"lookup","connector":"sales","record":"DEAL-104"}`.
Return 200 with string fields id, title, status and version, each up to 256
bytes. Change the version when any relevant state changes. Only include
data appropriate for the collection. Yaklet checks again on confirmation.

For execution the gateway receives operation "execute", connector, record
and version. Verify the version atomically and deduplicate Idempotency-Key
before accepting the configured operation. Return 204 only after durable
acceptance. Other responses and timeouts are ambiguous. Reconcile with
your provider before proceeding. Yaklet reserves one attempt per workspace,
mode, connector, record and version. Start with a sandbox adapter. This
protocol does not install vendor credentials or native third-party adapters.

## Rules and approval

In **Manage**, choose a workflow. Leave the status empty for any record
or require an exact match, including capitalization. Add a short instruction
and optionally require approval from a different collection manager. Set
up a second manager before enabling this for your own requests. Pause a
workflow to allow lookups while blocking execution.

Each save versions the rule and expires its pending requests. Approval
checks the original requester's access, approver role, record and rule
again. When the record changes, decline the old request and start again.

## Inbox

Use **Inbox** to check approvals and add private tasks with a due date.
Choose **Review request** to fetch the latest evidence, then **Approve
action** to submit or **Decline** to close it. The requester can withdraw.
Choose **Refresh** to check for changes. Each list shows the first 50
pending requests per operation and the first 100 open tasks by due date.

## Private thread guidance

In a public internal thread open **⋯ → Watch a phrase**, enter a phrase and
select a current Company document. This preference belongs to one member,
browser and channel. The last matching message in an open thread shows
a private **Policy check**. Expand it for the source and one-time agent review. Agent messages qualify only when complete.
Matching ignores case and punctuation. This is a reason to check a claim,
not a finding that the author is wrong.

The reviewer reads the current document on a match and every minute while
the match remains visible. Use a short opening paragraph after the title.
Long, archived or stale content is withheld. Guidance can be copied with its
source. By default, the reviewer only shows guidance. It never posts publicly or\nreads restricted documents. You can separately request a one-time private\nagent review as described below.

## Policy maintenance

Keep one fact per line near the start of a Knowledge document, for example
`Fact: return window = 30 days`. Declare dependencies with
`Needs: return window`. Checks compare case-insensitive literal values in
the same collection. They consider active versions and propagate warnings
to tracked sources' dependents. Keep declarations within the first 64 lines
and 4,096 characters, with up to 220 bytes per line. Use plain text outside
code fences. **Needs review** includes missing and conflicting facts.
For ordinary prose use the existing review intervals and tracked sources.

## Private second opinions

In an internal public thread choose **Ask agents**. To start from a reply,
select its text and open **Message actions → Ask privately**. Check the
question before sending. A selection that spans multiple messages or
cannot be matched to the original text falls back to the full message.

- **Ask** assigns evidence checking, a second opinion and a customer draft
  to up to three online agents you own, in selection order.
- **Draft** asks one agent for customer-facing text. You can also choose
  **Draft customer reply** in Message actions. The answer opens in the
  private editor. Review and copy it or load a ticket to use connected
  actions. Check the recipient before sending. No draft is posted to chat.
- **Compare** sends the same request to two or three agents. Each runs
  separately and may incur provider charges. You can set a default team
  for comparisons in this channel.
  End with one proposed action, such as “Should we refund now?” Yaklet
  compares explicit recommendations to proceed, wait or decline. A
  difference in confidence alone does not trigger a disagreement. Review
  the evidence yourself when the answer lacks a clear decision.
- **Summarize** starts with the loaded messages. Use **Context** to narrow
  them. Follow numbered links to verify claims, open questions and owners.
  A valid message number alone cannot establish that a claim is correct.

Select an agent and check **Default** to remember a separate choice for
questions, summaries or customer drafts on this device. Each applies to your
account in the current workspace. Uncheck it to forget that choice. Pick
another agent for one request without changing the default. If a saved
recipient is unavailable, choose manually. Nothing sends automatically.

In **Team prompt**, choose or create a Markdown document under `prompts/`.
Use `{{ticket}}` and similar fields. Edit or restore it in Knowledge. You
and each agent need access to the selected collection. In **Context**, add
individual messages and a document. Stale or changed documents require
review. The question remains separate from these optional sources.

In **Ask** or **Draft**, select just one agent to see two more options.

- **Live support data** checks the ticket and order through Support.
  Customer name and payment events are optional. For example, in a demo
  workspace with sample tickets, check T-412 and review the two events for
  YS-1042. The order simulator and Stripe event history are labeled.
  The app checks again before sending and stops if the data changed or
  access was revoked. Events may be incomplete.
- **Agent memory** saves a short note in this browser profile, scoped to
  your account, workspace, channel and agent. Use **Include this time**
  for each request. Others with access to the profile can inspect local
  storage. Keep private records and secrets out of notes.

**Preview outgoing DMs** shows the message text sent through Yaklet.
Updated desktop hosts start a fresh agent session for each review without
Yaklet tools. Older hosts can reuse conversation history. The runtime
can have its own tools, instructions and storage. Only send data the
recipient and model provider are authorized to handle. DMs persist.

The dialog shows the first agent answer immediately after each unique
request. If another message intervenes or the session is interrupted,
check the DM. **Edit for thread** opens a draft. Remove private details
and check mentions before choosing **Post to thread**.

## Activity

Managers can see attempts, elapsed dispatch time, unknown outcomes and
approval counts by action over a rolling 1, 7 or 30 days. Scope checks
run on the server. Removed connectors and other data modes are excluded.
An accepted request may still be processing at the provider. Dispatch time
measures reservation through connector response, excluding human review.

## Simulated company

In development with no configured workflow gateway, choose **Next sample**
in any department to check a different record. Each of ten departments has
1,000 generated records plus its original example. Try SKU-1000 for a low
stock case and SKU-1002 for an in-stock case. They are generated on demand,
so an empty workspace does not acquire fake support cases or chat messages.
The Finance sample requires the Support payments grant.

After building the Worker, run `npm run test:company` in web for a full
10,000-record sweep against a disposable Worker. The shorter smoke test runs
in `npm run test:worker`. Neither suite contacts external services.

## Act from chat

Hover over a message or tap it, choose **Start workflow** and either check a
record or save a private follow-up for tomorrow. One unambiguous reference
like SKU-1000 can prefill the record ID and matching action. Verify the
suggestion before checking. No lookup happens automatically and the original
message is not sent to your connector. The task option stores the text you
approve in your inbox.

## Queue matching events

Choose **Manage → Watch incoming events** for a workflow. The status
condition and pause switch apply to incoming events too. Test this in
simulation with **Run → Simulate incoming event**. Managers can open the
matching record in **Inbox** or dismiss the item for their team. Record
checks and the normal approval rule still apply. Events never execute
connector actions and contain no approval capability.

For a connected gateway set the API Worker's WORKFLOW_WEBHOOK_SECRET to a
separate signing key. POST this JSON to `/events/{workspace}/workflows`
using the same Yaklet-Signature scheme described in [Support](support.md)
for tickets, with the workflow signing key. Use distinct event IDs.

```json
{"event":"ev-801","connector":"sales","record":"DEAL-104"}
```

Only configured connectors can trigger a fresh lookup. The inbox stores
matching IDs, collection and timestamps, without copying the gateway's
title or status. Matches and filtered deliveries reserve the event ID.
Each workflow shows the most recent 50 open events for managers. Refresh
the inbox for new arrivals. Dismissal closes an event for the team.

## Watch one reply with a specialist

After adding a phrase watch, open **Ask an agent on the next match**,
select an online agent that you own and choose **Watch once**. With the
thread open, a new matching text reply and current Company guidance go
to that agent in a DM. The private review stays out of public chat.
**Stop** or close the thread to disarm. This watch does not run in the
background or persist on reload.

Use only in trusted internal threads with an appropriately restricted
agent. The agent's provider receives the text. This uses an existing DM,
so prior conversation and tools may still be available to that agent.
The instruction asks for analysis only. The watch excludes old messages,
edited replies, attachments, texts longer than 1,200 characters and replies
from the selected reviewer. It disarms before the request goes out.
A failing or out-of-date policy check skips the request.
