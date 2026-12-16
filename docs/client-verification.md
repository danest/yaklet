# Two-person client verification

Local run on 2026-12-16 using synthetic data. Ana was an owner and Bob a
member. Each had an isolated macOS app process and a browser profile. The
two browser sizes were 1280 × 800 and 390 × 844. The smaller viewport
exercises responsive layout, without a phone OS, touch keyboard or radio.
Yaklet has a native Mac app and a web client. It has no native iOS or
Android target in this repository.

## What passed in the UI

Each cell lists the channel message ID, thread reply ID and DM ID sent by
Ana and checked on Bob's receiving client. The same reply and DM were
delivered to multiple open clients. All IDs refer to one local fixture.

| Sender → receiver | Mac | Desktop web | Mobile layout |
| --- | --- | --- | --- |
| Mac | 22 / 33 / 37 | 23 / 33 / 37 | 24 / 33 / 37 |
| Desktop web | 25 / 34 / 39 | 26 / 34 / 39 | 27 / 34 / 39 |
| Mobile layout | 28 / 35 / 40 | 29 / 35 / 40 | 30 / 35 / 40 |

Bob sent DMs 38, 41 and 42 back from Mac, desktop and mobile layout.
All six DMs appeared in order in both native logs and all four web views.
For a repeat run, use distinct bodies and compare the new IDs. Check Mac
delivery in the window or debug log, and browser receipt in the conversation.
A sender echo alone is insufficient.

- Assign a channel checklist item on desktop web, complete it in the mobile
  layout and verify it on Mac and desktop. Add another item on Mac and
  check both browser widths. Allow time for checklist polling.
- Reply to the last channel message from mobile web with a mention and
  attach a tracking file. Open the thread on desktop and in native chat.
  Find the file in Mac **Files & search**. Compare its name and byte size.
- Edit a desktop reply on mobile, pin it on desktop and react with a team
  PNG from another account. Click the reaction on Mac. All four browser
  views showed the edited text, pin, PNG and updated count of two.
- Follow the [media instructions](calls.md). Browser-to-browser calls in
  all four width combinations carried synthetic audio and moving test video
  both ways. A direct WebKit-to-browser attempt stalled. Using a temporary
  loopback TURN relay, Mac to Mac and Mac to each browser width connected
  and displayed the test pattern in both directions. The relay was scoped
  to this test and removed. A recorded browser clip sent in the DM played
  on mobile web and in the Mac workspace view.

## Repeatable checks

From the repository root run `cargo test -p yaklet -p yaklet-server -p yaklet-protocol`
and `cargo clippy -p yaklet --all-targets -- -D warnings`. From `web` run

```sh
npm run typecheck
FUZZ_CASES=10000 npm test
npm run build
npm run test:desktop
COMPANY_SIZE=1000 npm run test:worker
```

The optional speech test also passed separately with the checksum-verified
Whisper model and a synthetic spoken phrase. When the model is available,
run `cargo test -p yaklet whisper_hears -- --ignored` from the root.

The desktop test requires an active macOS session and observes native read
receipts on startup and live delivery. The Worker suite runs the compiled
server with disposable storage. Its [paired scenario](../web/test/client-pair.mjs)
checks retries, live delivery, thread state on another login, per-user saves,
task assignment, file contents and access after membership removal. Other
suites cover knowledge, stale data, simulated tickets, payments and orders,
approvals, workflows, inbox, search, timers, migration, signed push requests,
call signaling, checklists, emoji, usage and large synthetic teams.

## Remaining device and deployment checks

The shared tools inside the Mac app use a private WebKit view. Set the
[trusted web origin](../README.md#workspace-tools-on-mac) and configure
a TURN relay before deployment. Hardware capture, screen selection, OS push
delivery, real iOS and Android browsers, network changes and production
integrations remain separate checks. The workflow and permission suites
use the API. They do not certify each screen in every client combination.
