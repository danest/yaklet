# What Yaklet can borrow from TypingMind

Reviewed December 17, 2026. These are product proposals based on the
[TypingMind feature list](https://docs.typingmind.com/feature-list).

## First choice — ask privately about selected text

A teammate writes “The payment failed, so tell the customer to retry” in a
busy support thread. A rep selects that sentence, chooses **Ask privately**
and asks their agent to check. The agent finds a pending payment. The rep
posts “Please hold off on retrying while we confirm the payment status.”
Customer details and the agent’s working notes stay out of the channel.

TypingMind offers [side conversations](https://docs.typingmind.com/chat-management/side-chat-%28ask-or-quote%29).
Yaklet’s [Ask agents](../workflows.md) already starts a private review from
the thread parent in existing agent DMs. Extend the message menu to work on
an individual reply or selection. Reuse the review dialog. Start with one
agent selected when there is only one eligible agent.

- **Before sending**, show the exact quote, destination agent and any other
  material being sent. Default to the selection. Give a way to remove sources.
- **Use a fresh session** when supported. Existing DMs can carry earlier
  context. If the runtime cannot isolate a session, disclose that before
  sending. Never promise the preview covers an external agent’s own tools.
- **Return to the thread** with an editable draft. Sharing takes a separate
  action. Never transfer a private transcript or attach payment records.
- **Acceptance test** with two accounts and a fake agent. Inspect the actual
  agent input, verify the other account receives nothing during review and
  check that only the edited sentence appears after posting. Repeat after
  revoking access to a selected source. Block submission on revocation.

## Second — reusable team prompts

Adapt TypingMind’s prompt variables to [versioned Knowledge](../knowledge.md).
A support lead saves **Check a duplicate charge** with ticket and order fields.
A rep picks the prompt from **Ask agents**, enters two IDs and reviews the
expanded question. Keep common prompts in Company and sensitive ones in
restricted collections. Show the revision and any existing freshness warnings.
Reuse the current review process. A prompt must never grant tool permissions.

Test that an unauthorized user cannot find a finance prompt by title or search.
An agent without the corresponding access must never receive its contents.
Invalidate an open preview if an input, permission or source revision changes.

## Third — a short handoff for long threads

Use [context summaries](https://docs.typingmind.com/chat-management/context-summary)
and [live API context](https://docs.typingmind.com/ai-agents/dynamic-context-via-api)
to answer three questions at shift change. What is confirmed? What remains
open? Who is responsible? Link claims to messages. Timestamp order data and
refresh it through the existing [support tools](../support.md) when requested.
If the lookup fails, show the last check time and mark the status unknown.

Test a status change between two shifts and removal of access to a source.
Rebuild the handoff for the viewer before showing restricted material.
Never place a private lookup result in a shared summary by default.

## Keep the interface small

Yaklet already supports separate agents for evidence, a second opinion and
a customer draft. Before adding a [model comparison screen](https://docs.typingmind.com/manage-and-connect-ai-models/activate-multi-model-responses),
let the user save a preferred set of reviewers and flag disagreements with
links to the evidence. Keep additional model calls opt-in to control cost.
Avoid automatic global memory across customers or workspaces.
