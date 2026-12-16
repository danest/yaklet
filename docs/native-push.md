# Mobile notifications

Native push is optional per deployment. Each user opts in from Account → Notify me of DMs and mentions, separately for each workspace. The server queues generic alerts for eligible unread mentions and direct messages. The payload has no message content, sender, channel ID or workspace ID. Opening a notification launches Yaklet. The Inbox shows the account’s accessible items.

## Shared store app

Companies use the shared app without a Firebase account or Apple signing identity.
Their Worker needs the publisher's public `PUSH_RELAY` origin (HTTPS, no trailing
slash) and the deployment's existing high-entropy `VAULT_KEY`. No per-company
relay credential is issued. The publisher supplies the origin in the deployment
template. To opt out, remove `PUSH_RELAY`. Existing direct-provider builds and
Web Push work separately.

### Publisher setup

1. Deploy a **separate** relay Worker from `crates/server` with
   `wrangler deploy --config wrangler.relay.toml`. Give it a stable HTTPS origin.
   Set a random sealing secret once with
   `openssl rand -hex 32 | wrangler secret put RELAY_KEY --config wrangler.relay.toml`.
2. Configure Apple and Google as described below, adding
   `--config wrangler.relay.toml` to each secret command. Keep the provider
   keys on the relay. Use isolated builds and separate origins for staging.
3. Set `YAKLET_RELAY_ORIGIN` for both [store builds](../mobile/RELEASE.md).
   The apps contact only this compiled origin and require an exact match from
   the company. A mismatch fails registration. There is no raw-token fallback.
4. Before rollout, test both providers on physical phones, set budget alerts
   and monitor aggregate HTTP status counts. Avoid request-body logging.

### Delivery and limits

The signed-in phone obtains a hash of a workspace/session-specific proof from
its server. It posts the hash and provider token directly to the publisher
without the user's login credential. The relay returns a randomized AES-GCM
handle valid for 30 days with the hash as authenticated data. Refreshing renews
the handle. The company stores the handle and derives the proof from its vault
key when dispatching. Rotating the sealing key invalidates handles until phones
refresh. Never rotate a company vault key to reset push.

The relay sees device tokens, timing, network addresses and opaque identifiers.
It receives no user identity, message text, team name or channel. Per-device
Durable Objects deduplicate event hashes for ten minutes and limit delivery to
ten attempts per minute. The edge limits requests per IP to 120 per minute per
location. Temporary failures use the workspace retry queue. Unregistered devices
are removed. Sign-out and opt-out remove the local subscription.

Enrollment is open to independent servers. This protocol assumes possession
of a provider token is private. It does not attest the app or verify company
ownership. A party with a leaked token can enroll it, and a malicious operator
can reuse a previously issued handle and its proof until expiry. Only a fixed
generic notification can be sent. Review abuse controls before public launch.

Run `node test/relay.mjs` from `web` after building the Worker. The test runs
two isolated Workers and verifies provider signatures with generated keys.

## Apple

Enable Push Notifications on the Apple app identifier and regenerate the signing profile. The device target uses the development environment for Debug and production for Release. Configure the matching environment in the Worker. Use a separate deployment for the sandbox. Debug and release use different bundle identifiers by default.

Provide the Worker secret `APNS_CONFIG` as a JSON object. Use your team ID, key ID, exact bundle identifier as the topic, and the contents of the Apple .p8 signing key as a PKCS#8 PEM string. Run this from the server directory with the four environment variables set. Add `sandbox: true` only for a development profile.

```sh
node -e 'const e=process.env; console.log(JSON.stringify({team_id:e.APNS_TEAM_ID,key_id:e.APNS_KEY_ID,topic:e.APNS_TOPIC,private_key:require("fs").readFileSync(e.APNS_KEY_FILE,"utf8")}))' | npx wrangler secret put APNS_CONFIG
```

## Android

Register the package in Firebase. Place the downloaded Android client configuration at `mobile/android/app/google-services.json`. For the debug variant, also register the package with the .debug suffix. Gradle selects the client matching the application ID. No Firebase service account belongs in the APK.

Enable FCM HTTP v1 and provision a dedicated service account authorized to send messages to this Firebase project. Set the complete service account JSON as the Worker secret `FCM_SERVICE_ACCOUNT` using `npx wrangler secret put FCM_SERVICE_ACCOUNT < "$FCM_SERVICE_ACCOUNT_FILE"` from the server directory. Leave the service account file outside the checkout. The Worker obtains short-lived tokens from Google and sends only to the configured project.

## Verify the rollout

Use isolated test accounts on two signed devices. Opt in and background the receiving app. Send a DM and a mention from the other account. Confirm one generic alert when the item stays unread. Check ordinary messages, inaccessible rooms, muting, pause, reading before dispatch, disabling notifications, revoking membership and signing out. Check the operating system permission denial and recovery flows. Repeat for each production provider before rollout. Web Push uses [a separate configuration](web-push.md).

The [local fixture](../web/test/native-push.mjs) uses generated signing keys, an isolated Worker database and intercepted HTTP. It never contacts the production providers. Run `worker-build --release` in `crates/server` and `node test/native-push.mjs` in `web`.
