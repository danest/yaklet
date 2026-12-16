# Slack features for small teams

Reviewed on 2026-12-16 against Yaklet at `ce46767` and the local web UI changes.
This is a source audit with hands-on checks of the web interface. Native behavior
comes from the Rust code and project documentation. No paid Slack account, live
deployment or physical phone was used.

## Who can switch today?

A team that works mainly in text on laptops can try Yaklet now. The riskiest
switches are teams that depend on phone alerts, have years of history in Slack,
or frequently start calls in a channel. Test with one project before retiring
an existing workspace.

Slack's [plan comparison](https://slack.com/help/articles/115003205446-Slack-plans-and-features-by-plan)
and [Free limits](https://slack.com/help/articles/27204752526611-Feature-limitations-on-the-free-version-of-Slack3)
show 90 days of visible history, deletion past a year, ten integrations and
one-to-one huddles on Free. Yaklet already has custom sidebar sections,
shared channels between Yaklet servers and searchable local workspace history.
I found no equivalent age cutoff for chat messages. Keep the distinction between
history stored by each workspace and the [Connect hub's catch-up window](../connect.md).

## What exists and where it falls short

| Everyday need | Yaklet today | Missing or incomplete |
| --- | --- | --- |
| Send messages | Public and private channels, DMs and groups, formatting, mentions, reactions, editing, typing, status, file and voice messages | Custom emoji, scheduled delivery, video recording and a central draft list |
| Catch up | Synced unread counts, mention badges, thread participation, saved messages and pins | [Activity](https://slack.com/help/articles/19693583638803-Get-your-work-done-from-the-Activity-view) for chat, manual mark unread, [follow or mute a thread](https://slack.com/help/articles/115000769927-Use-threads-to-organize-discussions) without posting |
| Get notified | Mac and browser alerts while running, mute, pause and optional missed-message email | [Phone alerts](https://slack.com/help/articles/201355156-Configure-your-Slack-notifications) with the tab closed, quiet hours, keyword and per-channel notification levels |
| Share a decision | Search results jump to a message, including a reply | Stable [message links and forwarding](https://slack.com/help/articles/203274767-Forward-messages-in-Slack), opening the right message after sign-in |
| Find older work | Access-filtered full text, filenames, exact phrases, sender, channel and DM filters | [Date and saved/pinned filters](https://slack.com/help/articles/202528808-Search-in-Slack-Search-in-Slack-), file browser and search by file type |
| Follow through | Private tasks and due dates in Workflows, saved messages, approvals | Delivered [reminders](https://slack.com/help/articles/208423427-Set-a-reminder-Set-a-reminder) linked to a message, [scheduled messages](https://slack.com/help/articles/201457107-Send-schedule-and-draft-messages), shared lists with owners |
| Talk live | Async voice notes, local desktop dictation and uploaded media | [Huddles and screen sharing](https://slack.com/help/articles/4402059015315-Use-huddles-in-Slack). Try a configured meeting link first and measure demand for built-in media |
| Switch tools | Public channel JSON export, guest roles, scoped knowledge, webhooks and a subset of Slack's bot API | Slack import, full backup and restore with file bytes and access lists, guided deployment, an app directory and a general event API |
| Work together | Versioned Markdown knowledge and interactive channel pages | Live coediting and lightweight shared checklists. The task inbox is personal, and Workflow Activity is a manager report |

Implementation references include [chat](../../web/src/lib/chat.ts),
[web notifications](../../web/src/lib/notify.ts), [server history and read positions](../../crates/server/src/workspace.rs),
[search parsing](../../crates/protocol/src/lib.rs), [workflows](../workflows.md)
and the [feature guide](../../README.md). Web chat adapts to narrow screens.
There is no dedicated iOS or Android client in this checkout. The web app
contains the new support and workflow screens. The desktop client runs agents.

## Recommended build order

1. **Share a message.** Add Copy link to a message and a reply. Reuse the existing
   jump behavior. Test signed-out return, old history, deleted messages and lost
   channel access. A link must never grant access or include private message text.
2. **Catch up.** One sidebar Inbox with mentions, replies and DMs. Follow or mute
   a thread and mark a message unread. Keep manager reports in Workflows.
   Test that reading one thread leaves unrelated replies unread on both devices.
3. **Reach a phone.** Add opt-in background web push for DMs and mentions on
   supported devices. Reuse message links, suppress duplicates, respect quiet
   hours, hide sensitive previews and revoke subscriptions on sign-out. Test
   real devices with the app closed before promising delivery.
4. **Make switching inexpensive.** Provide a guided self-host setup, a usage
   screen and a restartable import of [Slack's public-channel export](https://slack.com/help/articles/201658943-Export-your-workspace-data).
   Preview identity mapping, unsupported records and unavailable file links.
   Preserve timestamps and threads. Re-importing the same archive must add zero
   duplicates. Never assume the archive contains private conversations or file bytes.
5. **Improve asynchronous work.** Add date filters and file discovery, then
   message reminders and scheduled sends. Recheck permissions at delivery.
   Include cancellation, timezone changes and duplicate delivery in the tests.

## What “no per-seat fee” can mean

Keep basic chat functional with AI disabled and optional sign-in links.
Offer a self-hosted path and consider a flat workspace plan for managed hosting.
No hosted price or free capacity has been validated here. Track storage, writes,
requests, email and optional model usage before choosing a price.

The current architecture uses one SQLite-backed Durable Object per workspace,
with uploads in R2. Cloudflare's [object limits](https://developers.cloudflare.com/durable-objects/platform/limits/)
include a 1 GB per-object Free limit. [R2 Standard pricing](https://developers.cloudflare.com/r2/pricing/)
includes 10 GB-month of free storage, with separate operation allowances.
[Daily usage limits](https://developers.cloudflare.com/durable-objects/platform/pricing/)
can matter before storage fills. See the [existing setup estimates](free-cloudflare-setup.md).
Measure a chat-only workspace and a busy one with agents separately. The
10,000-record simulation tested lookup correctness, not hosting cost or retention.
