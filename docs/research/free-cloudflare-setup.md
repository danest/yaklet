# Running yaklet free on a team's own Cloudflare account

Researched on 2026-11-23, to find out what a small team needs to run yaklet on the Workers Free
plan, and how to make setting it up as simple as we can.

**Sources:** "Primary" means Cloudflare's own docs at developers.cloudflare.com, mostly the
[Workers limits](https://developers.cloudflare.com/workers/platform/limits/),
[Workers pricing](https://developers.cloudflare.com/workers/platform/pricing/),
[Durable Objects pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/) and
[limits](https://developers.cloudflare.com/durable-objects/platform/limits/) pages. Third parties
are marked. What yaklet does comes from `crates/server/wrangler.toml`, `web/wrangler.jsonc` and
`crates/server/src` as of commit `3be38a4`. The usage estimates are ours: nothing was deployed or
measured for this note.

**In short:**
- Everything yaklet binds works on the Free plan except one thing: **sending sign-in codes and
  invitations by email.** Cloudflare's Email Sending needs Workers Paid to reach any address.
- **R2 is free up to 10 GB, but needs a card on file** to turn on.
- **A 10-person team stays well inside the free limits. So does a 50-person team, if agents are
  used lightly.** The limit a team reaches first is SQLite rows written, and an agent's progress
  updates are what use them up fastest.
- **The hard part of setting it up is Rust,** not Cloudflare. The API is built with `worker-build`,
  and Cloudflare's build machines don't have Rust. Publish the built API with each release, and a
  Node-only setup script can do the rest.

## 1. Does everything yaklet uses work on the Free plan?

**What yaklet binds:**
- the API Worker (`yaklet`, Rust): two SQLite-backed Durable Object classes, `Directory` and
  `Workspace`, and one R2 bucket, `FILES`;
- WebSockets on `Workspace`, accepted with the Hibernation API (`accept_websocket_with_tags`) and
  answered with an auto-response for the web chat's `"ping"`;
- Durable Object alarms in both classes: the directory's outbox, and the workspace's emails,
  unsent images and clean-up;
- an optional `send_email` binding, `EMAIL`, commented out by default;
- the web Worker (`yaklet-web`, TanStack Start): static assets, and a service binding `API` to the
  `yaklet` Worker.

There are no cron triggers, KV, D1, Queues or Workers AI bindings. Models and web search are plain
`fetch` calls from the workspace's object.

| Feature | On Workers Free? | Source |
|---|---|---|
| Durable Objects, SQLite backend | Yes. Only the SQLite backend is available on Free, which is what yaklet uses. | [DO pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/) |
| WebSocket Hibernation API and auto-responses | Yes, as part of Durable Objects. Auto-responses aren't charged and don't wake the object. | [DO pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/) |
| Durable Object alarms | Yes. Each `setAlarm()` counts as one row written. | [DO pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/) |
| R2 | Yes: 10 GB-month, 1 million Class A and 10 million Class B operations a month, egress free. Turning R2 on needs a checkout flow, which asks for a card or PayPal even at $0. | [R2 pricing](https://developers.cloudflare.com/r2/pricing/), [R2 get started](https://developers.cloudflare.com/r2/get-started/); card: [Cloudflare community](https://community.cloudflare.com/t/why-using-r2-free-tier-involves-giving-card-info/945179), [dev.to](https://dev.to/yeagoo/cloudflare-r2-hands-on-guide-set-up-free-10gb-storage-zero-egress-object-storage-and-325n) (third party) |
| Service bindings between two Workers | Yes. On Standard pricing a call over a service binding isn't billed as another request. The docs don't say how Free's daily count treats them. | [Workers pricing](https://developers.cloudflare.com/workers/platform/pricing/#service-bindings) |
| workers.dev | Yes, free. Cloudflare says it's "intended for personal or hobby projects that aren't business-critical". | [workers.dev](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/) |
| Custom domains | Yes, but they need an active zone, so the domain has to be on Cloudflare. A zone can be on the free plan; registering the domain itself costs money. | [Custom domains](https://developers.cloudflare.com/workers/configuration/routing/custom-domains/) |
| Static assets (the web app's JS and CSS) | Yes, free and unlimited. They don't count as requests. | [Static assets billing](https://developers.cloudflare.com/workers/static-assets/billing-and-limitations/) |
| Cron triggers | Not used. Free allows 5 per account. | [Workers limits](https://developers.cloudflare.com/workers/platform/limits/) |
| Email Service, `send_email` binding | **Only to verified destination addresses.** Sending to anyone else needs Workers Paid (3,000 emails a month included, then $0.35 per 1,000). Email Service also needs the domain on Cloudflare DNS. | [Email pricing](https://developers.cloudflare.com/email-service/platform/pricing/), [Email Service](https://developers.cloudflare.com/email-service/), [Send emails](https://developers.cloudflare.com/email-service/get-started/send-emails/) |

### The free limits that matter

| Limit | Workers Free | What uses it in yaklet |
|---|---|---|
| Worker requests | 100,000 a day, reset at 00:00 UTC. Past it, Error 1027. | Each HTTP call to either Worker, and each WebSocket connection (one request for the upgrade). Messages on an open socket don't count. |
| CPU time per Worker request | 10 ms | The Rust API Worker mostly routes and streams, so it should use little. TanStack's server rendering is the risk: Cloudflare says rendering "typically" takes 10–20 ms. |
| Subrequests | 50 external, 1,000 to Cloudflare services, per request | Link previews, models and web search from the workspace's object. Each socket message is its own invocation, so this shouldn't bind. |
| Durable Object requests | 100,000 a day | Every call into an object. Most API calls make two: the directory checks the session, then the workspace answers. **Incoming WebSocket messages count 20 to 1.** Outgoing messages and protocol pings are free. |
| Durable Object duration | 13,000 GB-s a day | An object is billed 128 MB while it's active, so this is about 104,000 object-seconds a day (29 hours). A hibernating object isn't billed. |
| SQLite rows read | 5 million a day | Loading channels, history, unread counts, search. |
| SQLite rows written | **100,000 a day** | Each message, its four indexes and its search entry; read markers; agents' progress. See below. |
| SQLite storage | 5 GB per account. The limits table says 10 GB per object, but the FAQ says 1 GB per object on Free. | All of a workspace's messages are in one object, so plan for 1 GB. |
| Worker size | 64 MiB, with no compressed limit | The API is 2.0 MB of WebAssembly (0.68 MB gzipped); the web Worker's server code is 1.5 MB (0.34 MB gzipped). |
| Request body | 100 MB on a Free zone | yaklet allows files up to 100 MiB, and the web Worker passes up to 110 MiB. Uploads just under 100 MiB may be refused by Cloudflare first. |
| R2 | 10 GB-month, 1 M Class A, 10 M Class B a month | Images, files, profile pictures, link-preview pictures. |

On Free, going past any Durable Objects limit makes "further operations of that type fail with an
error" until 00:00 UTC
([DO pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/)). So the whole
team is offline until then, not billed. R2 is different: past 10 GB it bills the card on file. SQLite
storage on Free is never billed, only capped
([changelog](https://developers.cloudflare.com/changelog/post/2025-12-12-durable-objects-sqlite-storage-billing/)).

The Durable Objects limits page gives 30 seconds of CPU per request, with no separate Free value.
The [Durable Objects FAQ](https://developers.cloudflare.com/durable-objects/reference/faq/) says
objects "have the same per invocation CPU limits as any Workers do", so the 10 ms might apply to
them too. Nothing in yaklet's objects should take long, but the export and
search are worth watching.

### How big a team stays free

**Our assumptions, for each person on a working day:**
- 40 messages sent;
- 120 typing notices (one every 3 seconds while typing, `TYPING_EVERY_MS`, about 9 seconds a message);
- 60 other socket messages: opening threads, loading history, reactions;
- 15 socket connections (waking a laptop, changing networks, reloading a page);
- 30 other API calls (channels, members, settings, profile);
- 40 images, files or pictures opened, and 3 uploaded, averaging 0.5 MB;
- 10 web pages loaded, for people using the browser.

**Per person, that's about:**
- **Worker requests:** 15 + 30 + 40 + 3 + 10 ≈ **100**. If service-binding calls count on Free, add
  about 25.
- **Durable Object requests:** 30 (connections, two each) + 60 (API calls, two each) + 40 (files) +
  9 (uploads: check, store, post) + 20 (pages) + 11 (220 socket messages ÷ 20) ≈ **170**.
- **Rows written:** a message writes its row, four index entries (`messages_by_channel`,
  `_by_client_id`, `_by_parent`, `_by_replier`), its FTS5 search entry (several rows), the sender's
  read marker and any mentions. We guess 10–20 rows; call it 15. So 40 × 15 = 600, plus about 200 for
  read markers and 50 for the rest ≈ **850**.
- **Duration:** a few milliseconds of active time per event, and a second or two for each link
  preview fetched. Under 20 object-seconds a person, so a 50-person team uses about 1% of the
  allowance.

| | 10 people | 50 people | Free limit |
|---|---|---|---|
| Worker requests a day | 1,000 (1%) | 5,000 (5%) | 100,000 |
| DO requests a day | 1,700 (2%) | 8,500 (9%) | 100,000 |
| Rows written a day | 8,500 (9%) | 42,500 (43%) | 100,000 |
| Messages stored a year (250 working days) | 100,000, about 0.1 GB | 500,000, about 0.5 GB | 1 GB in the workspace's object |
| Files stored a year | about 3.75 GB | about 19 GB | 10 GB of R2, then $0.015 per GB-month |
| R2 reads a month | 12,000 | 60,000 | 10 million |

The 1 KB a message is a guess: a row, its indexes and its search entry for a message of about 100
characters. Agents' messages are longer.

**Agents change the picture.** An agent running on someone's computer sends a `Progress` update
every 400 ms (`PROGRESS_EVERY` in `crates/app/src/agent_host.rs`). Each one updates the message
and its search entry (`progress` in `crates/server/src/workspace.rs`), about 6 rows. A one-minute
run is 150 updates, so **about 900 rows written**, plus 7 or 8 Durable Object requests. With about
10 model calls through yaklet's relay, each a Worker and an object request, a run comes to about
1,000 rows. So:
- a 10-person team has room for about 90 runs a day;
- a 50-person team has room for about 55;
- past that, writes fail until midnight UTC.

Model calls streamed through the workspace's object also keep it active. At about 10 seconds a
call, a run is about 12.5 GB-s, so duration only binds at about 1,000 runs a day.

**Our estimate:** requests would let about 500 people stay free. Rows written limit it to about 100
people without agents, and about 50 with modest agent use. Writing an agent's progress to memory,
and to SQLite and the search index only when it finishes (or every few seconds), would cut a run
to tens of rows. That would make rows written stop mattering for small teams.

**Before relying on these numbers,** measure on Active Test. The Durable Objects page in the
dashboard shows rows read and written per day, and Workers Logs show CPU time per request.

## 2. What breaks on Free, and what to do

### Sign-in codes and invitations

Every sign-in needs a 6-digit code sent by email (`POST /auth/code`), and invitations go by email.
On Free, Email Sending can reach only the account's verified destination addresses. Sending to
anyone else throws `E_RECIPIENT_PLAN_RESTRICTED`
([Workers API](https://developers.cloudflare.com/email-service/api/send-emails/workers-api/)).
yaklet sends from `wait_until` and only logs a failure, so on Free a code would look sent but never
arrive. Without `EMAIL_FROM`, the code is written to the log, which the owner can read with
`wrangler tail` and pass on. That works, but nobody would want it every day.

The options, simplest first:

1. **No email: links the owner shares.** Today, sign-in links don't exist; this would be new.
   - Setup makes a one-time owner link from a `SETUP_TOKEN` secret. Opening it creates the
     workspace and its owner. This also closes the race the README warns about, where whoever signs
     in first on a fresh server owns it.
   - Inviting someone gives the owner a link to send however they like. Opening it signs that
     person in.
   - An admin can make a new sign-in link for someone who's signed out, which also covers a lost
     laptop.

   Nothing to set up and nothing to pay. The trade-off: whoever has the link gets in, so links
   should be single-use and short-lived.
2. **Verified destination addresses: free, but clumsy.**
   - The team needs a domain on Cloudflare with Email Routing on. It sends from an address on that
     domain.
   - The owner adds each teammate's address in the dashboard, and each teammate clicks the link in
     Cloudflare's verification email.
   - The limit is 200 addresses per account
     ([Email limits](https://developers.cloudflare.com/email-service/platform/limits/),
     [destination addresses](https://developers.cloudflare.com/email-service/configuration/email-routing-addresses/)).
   - Email Routing needs the domain's MX records. If the company's mail is already on Google
     Workspace or Microsoft 365, onboarding fails with error 2008
     ([domains](https://developers.cloudflare.com/email-service/configuration/domains/)), so it
     needs a domain of its own.

   This works with today's code if the binding has no destination restriction.
3. **A free email service, called with `fetch`.**
   - Resend's free plan sends 3,000 emails a month, at most 100 a day
     ([pricing](https://resend.com/pricing), [quotas](https://resend.com/docs/knowledge-base/account-quotas-and-limits),
     third party).
   - Brevo's free plan sends 300 a day
     ([Brevo help](https://help.brevo.com/hc/en-us/articles/208580669-FAQs-What-are-the-limits-of-the-Free-plan),
     third party).
   - Both need a domain whose DNS can be anywhere, not only on Cloudflare.
   - This is a small change: an `EMAIL_PROVIDER` setting and a key secret, sent from the directory
     as today. It fits "their account or ours" too.
4. **Workers Paid, $5 a month.** Cloudflare Email Sending works as it does now, with 3,000 emails a
   month included, and every daily cap above goes away.
5. **Passkeys, later.** After the first sign-in, a passkey needs no email. That's easy in the web
   app, but the desktop app would need to hand off to the browser. It's worth doing eventually, but
   doesn't help the first sign-in.

**Recommendation:** make option 1 the default for a self-hosted server, so email is optional.
Offer option 3 or option 4 in setup for teams that want codes by email.

### Files, if there's no card

R2 can't be turned on without a payment method. Today `FILES` is required: images, files, profile
pictures and link-preview pictures all go there.
- **To do:** make the binding optional. Without it, `/info` says there are no files, the apps hide
  the attach buttons, and link previews go without their picture.
- That gives a team with no card and no domain a working chat. `wrangler deploy` would otherwise
  fail on the missing bucket.

### Other things that cost money, or need an account

- **A custom domain:** registering the domain costs money. workers.dev is free.
- **Models for agents through Workers AI:** Workers AI includes 10,000 Neurons a day. Some large
  models need Paid now
  ([changelog](https://developers.cloudflare.com/changelog/post/2026-07-28-models-require-workers-paid/)).
  Other gateways (OpenRouter, Vercel) bill with their own accounts.
- **Web search:** TinyFish is its own account, and optional.
- **Hitting a daily cap:** limits reset at 00:00 UTC, which is the afternoon for a team in the
  Americas. A team that hits a cap regularly should move to Paid.

## 3. The simplest way to set it up

### What's required today

| Setting | Kind | Required? | Can it be made for them? |
|---|---|---|---|
| `FILES` bucket `yaklet-files` | R2 binding | Yes (needs R2 on, so a card) | Yes. `wrangler r2 bucket create`, or `wrangler deploy` creates a missing bucket itself since 4.45, in beta ([changelog](https://developers.cloudflare.com/changelog/post/2025-10-24-automatic-resource-provisioning/)). |
| `HOSTED` | var | Set already to `"false"` | Nothing to do. |
| `VAULT_KEY` | secret | Optional, but without it there's no vault and no model tokens (`model_token_signature`) | Yes: 32 random bytes in hex. It must be kept, since losing it loses the vault. |
| `APP_URL` | var | Optional: invitations lose their Join button without it | Yes: the web app's address, known once it's deployed. |
| `EMAIL_FROM` and `[[send_email]] EMAIL` | var and binding | Optional: without them codes go to the log | No. Needs a domain, and Paid (see above). |
| `MODELS_GATEWAY`, `MODELS_ACCOUNT`, `MODELS_GATEWAY_ID`, `MODELS_ALLOWED`, `MODELS_MONTHLY_TOKENS`, `MODELS_MONTHLY_DOLLARS`, `MODELS_KEY` (secret) | vars and a secret | Optional | Partly. The account ID comes from `wrangler whoami`; the token has to be made in the dashboard. |
| `TINYFISH_API_KEY` (secret), `WEB_PROVIDED_DAILY_SEARCHES`, `WEB_PROVIDED_DAILY_PAGES` | secret and vars | Optional | No. |
| `DEV_TOOLS`, `MODELS_BASE`, `TINYFISH_BASE` | vars | Development only; never set when deployed | Nothing to do. |

So a working server needs only the bucket. A useful one needs `VAULT_KEY` and `APP_URL` too, and
both can be made automatically.

### A "Deploy to Cloudflare" button

The button clones a public repository into the person's GitHub or GitLab. Then it creates the
resources from the Wrangler config, asks for the secrets listed in `.dev.vars.example`, and builds
and deploys with Workers Builds
([Deploy buttons](https://developers.cloudflare.com/workers/platform/deploy-buttons/)). For yaklet
as it is, it doesn't work:
- **No Rust:** the build image lists Node, Python, Go, Ruby, Bun and package managers, with no
  Rust ([build image](https://developers.cloudflare.com/workers/ci-cd/builds/build-image/)).
  `wrangler deploy` runs yaklet's `[build]` command, which fails with `cargo: not found`
  ([Cloudflare community](https://community.cloudflare.com/t/workers-do-not-come-with-cargo/767757),
  third party).
- **Building Rust there anyway** means installing rustup in the build command. Then rustup
  installs 1.100.0 from `rust-toolchain.toml`, and the build compiles `worker-build` and about 130
  crates with LTO on 2 vCPUs, within a 20-minute limit
  ([build limits](https://developers.cloudflare.com/workers/ci-cd/builds/limits-and-pricing/)).
  - Cargo resolves the whole workspace, so it would also fetch the desktop app's `gpui` from Zed's
    repository, which takes 409 MB in the local cache here.
  - It might fit, but it would be slow and fragile, and no cargo cache is documented.
- **One button per Worker:** a button deploys one Worker. A subdirectory has to be "fully isolated
  within that subdirectory, including any dependencies". `crates/server` isn't: it needs
  `../protocol`, the workspace's `Cargo.toml` and `Cargo.lock`.
- **Two buttons:** the web app would need a second button. Its service binding names `yaklet`, so
  renaming the API Worker on the button's form would break it.
- **No R2:** the bucket is made automatically, but only if R2 is already on (a card).
- **Secrets have to be typed in:** the form can describe `VAULT_KEY` ("generate a random string
  using `openssl rand -hex 32`", as Cloudflare's own example does), but it can't generate it.
- **The repository must be public.** It is private today.

Something the button does well: the team gets its own copy of the repository, and pushing to it
redeploys. That's a reasonable way to take updates.

**The button becomes workable** once the API is prebuilt and the two Workers are one: then it's one
Node-only Worker, with a `.dev.vars.example` for `VAULT_KEY`.

### Prebuilt release artifacts

The API's build output is small: `build/index.js` (37 KB), `build/index_bg.wasm` (2.0 MB) and a
shim.
- CI can build it on each release and publish it: as an npm package such as `@yaklet/server`, as a
  GitHub release asset, or on a `deploy` branch.
- The self-hosting config then has no `[build]` command, and deploying needs only Node.
- There are no CI workflows in the repository yet.

### A setup script

`npm create yaklet@latest` (a `create-yaklet` package) works on macOS, Windows and Linux, and needs
only Node:
1. Runs `npx wrangler@<pinned> login`, which opens the browser. Pin the version: the README says
   4.129 is too old.
2. Checks the account has a workers.dev subdomain, and says where to pick one if not.
3. Creates `yaklet-files`. If R2 isn't on, it links to the R2 page (which needs a card), or offers
   to set up without files.
4. Generates `VAULT_KEY` and `SETUP_TOKEN` and stores them with `wrangler secret put`. It also
   writes them to a file and tells the owner to keep it.
5. Deploys the prebuilt API, then the web app, then sets `APP_URL` to the web app's workers.dev
   address.
6. Asks, optionally, about email (a Resend key, or a domain on Paid) and models (the account ID it
   already knows, and a token).
7. Prints the web app's address and the one-time owner link.

Run again, it updates both Workers and keeps the secrets. That's the simplest path for a team with
one technical person: no Rust, no GitHub, no domain.

**The desktop app:** it uses the server it was built with (`YAKLET_SERVER` in
`crates/app/src/main.rs`), or `localhost`. A team on its own server needs a build made for it, or a
place in the app to type the server's address. The web app works as soon as it's deployed.

### Merging the API and the web app into one Worker

**What it would fix:**
- one Worker, one deploy, one address;
- `APP_URL` is simply its own origin;
- no service binding to get in the right order or name wrongly;
- one Deploy button becomes possible.

**What it would take:**
- The web Worker's entry would import the workers-rs output, pass it the API's requests, and
  re-export `Directory` and `Workspace`.
- API routes and pages would need splitting. Today both use `/`; the desktop app could move to a
  prefix such as `/api`, which the browser chat already uses.
- The merged Worker should keep the name `yaklet`. If the Durable Object classes move to another
  Worker, existing servers such as Active Test would need a `transferred_classes` migration.
- Startup (limit: 1 second) would load the WebAssembly and the server-rendering code together.
  Measure it.

It's a bigger change than the script, and it still needs the prebuilt API, so do it after.

## 4. What in today's config would stop a fresh account

1. **The `[build]` command needs Rust.** It runs `cargo install worker-build` and needs rustup,
   since `rust-toolchain.toml` pins 1.100.0 with the wasm32 target. Not a blocker for a Rust
   developer, but it is for most people running a team's chat.
2. **R2 has to be on** before `wrangler r2 bucket create` or `wrangler deploy` works, which means a
   card.
3. **The web app's service binding hard-codes `"service": "yaklet"`**
   (`web/wrangler.jsonc`, and `dist/server/wrangler.json` after a build). So the API must be
   deployed first, under exactly that name.
4. **A new account has to choose its workers.dev subdomain once.** Wrangler asks on the first
   deploy when run by hand.
5. **`[env.active-test]` names yaklet.app** in both configs: routes, `EMAIL_FROM` and
   `allowed_sender_addresses`. It also expects an AI Gateway named `yaklet-test`.
   - A plain deploy ignores it, apart from a warning about several environments.
   - But `--env active-test` or `CLOUDFLARE_ENV=active-test` would fail on any other account.
   - Moving it out of the files people deploy from (into a file of its own) would keep our domain
     out of forks.
6. **Nothing else is account-specific.** There's no `account_id`, and there are no routes at the
   top level, so both Workers go to workers.dev. The migrations from `v1` to `v3` (which create and
   then delete `Channel`) already deployed fine on a fresh Worker for Active Test.
7. **Uploads near the limit:** files up to 100 MiB (`MAX_FILE_BYTES`) against Cloudflare's 100 MB
   request limit on a Free zone. Setting the limit to 95 MB would avoid a confusing refusal.
8. **Email on Free fails quietly,** as described in section 2. If `EMAIL_FROM` is set on a Free
   account, codes to unverified addresses never arrive, and the error only reaches the log.

## Recommendations for yaklet

1. **Publish the built API with each release,** and drop the Rust build from the config people
   deploy from.
2. **Write `npm create yaklet`:** log in, create the bucket, generate `VAULT_KEY` and `SETUP_TOKEN`,
   deploy both Workers, set `APP_URL`, and print the owner link. Then replace the README's "Deploy
   to Cloudflare" steps with it.
3. **Make email optional:**
   - an owner link to start;
   - invitation and sign-in links that admins share;
   - email through Cloudflare on Paid, or through a free service with the team's own key.

   Report a failed send instead of only logging it.
4. **Make `FILES` optional,** so a team with no card can still chat.
5. **Write an agent's progress to SQLite and the search index only at the end** (or every few
   seconds), so agents don't use up rows written.
6. **Merge the two Workers** under the name `yaklet`, make the repository public, and add a Deploy
   button from a branch with the built API.
7. **Show the daily usage in Settings** (requests and rows written), with a warning near the
   limit. Say plainly that $5 a month removes every cap and turns on email.
8. **Measure on Active Test:** rows written per message and per agent run, CPU per request for the
   web Worker's server rendering, and storage per message.
