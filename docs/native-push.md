# Mobile notifications

Native push is optional per deployment. Each user opts in from Account → Notify me of DMs and mentions, separately for each workspace. The server queues generic alerts for eligible unread mentions and direct messages. The payload has no message content, sender, channel ID or workspace ID. Opening a notification launches Yaklet. The Inbox shows the account’s accessible items.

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
