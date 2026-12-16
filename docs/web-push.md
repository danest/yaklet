# Background alerts

Web Push is off until the API operator sets a VAPID identity. Use HTTPS. Generate
one persistent P-256 key per deployment. In the API Worker directory, pipe the
private JWK straight into the secret store, then set PUSH_CONTACT to a monitored
mailto URI in Wrangler vars and redeploy. Keep the key private.

```sh
node -e 'console.log(JSON.stringify(require("node:crypto").generateKeyPairSync("ec",{namedCurve:"prime256v1"}).privateKey.export({format:"jwk"})))' | npx wrangler secret put PUSH_JWK
```

Open Inbox → Background alerts on each device. On iPhone install to the Home
Screen first. Chrome/FCM, Mozilla and Apple endpoints are accepted. Turn alerts
off and on again to update quiet hours or after changing timezone or DST.
Session end removes the binding. Re-enable after logging in again.

The worker signs empty requests with [VAPID](https://www.rfc-editor.org/rfc/rfc8292.html).
A service worker shows a generic alert and tries to open the newest accessible
unread mention or DM. Several alerts can coalesce. Delivery is best effort.
Check foreground, closed app, quiet hours, mute and sign-out on real devices
before rollout. The automated test uses a local provider and ephemeral key.
