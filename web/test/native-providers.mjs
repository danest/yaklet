import { generateKeyPairSync, verify } from "node:crypto";
import assert from "node:assert/strict";
import { Response } from "miniflare";
const apple = generateKeyPairSync("ec", { namedCurve: "prime256v1" });
const google = generateKeyPairSync("rsa", { modulusLength: 2048 });
const secret = (pair, params) => ({
  type: "text",
  value: JSON.stringify({
    ...params,
    private_key: pair.privateKey.export({ type: "pkcs8", format: "pem" }),
  }),
});
export const credentials = {
  APNS_CONFIG: secret(apple, {
    key_id: "TESTKEY",
    team_id: "TESTTEAM",
    topic: "chat.yaklet.Yaklet",
  }),
  FCM_SERVICE_ACCOUNT: secret(google, {
    project_id: "yaklet-test",
    client_email: "test@example.test",
  }),
};
export const sent = [];
export let exchanges = 0;
function claims(token, pair, alg) {
  const [head, body, sig] = token.split(".");
  const decoded = (s) => JSON.parse(Buffer.from(s, "base64url"));
  assert.equal(decoded(head).alg, alg);
  assert(
    verify(
      "sha256",
      Buffer.from(head + "." + body),
      { key: pair.publicKey, dsaEncoding: "ieee-p1363" },
      Buffer.from(sig, "base64url"),
    ),
  );
  assert(Math.abs(decoded(body).iat - Date.now() / 1000) < 90);
  return decoded(body);
}
export async function deliver(req) {
  assert.equal(req.method, "POST");
  const auth = req.headers.get("authorization");
  if (req.url === "https://oauth2.googleapis.com/token") {
    const c = claims(
      new URLSearchParams(await req.text()).get("assertion"),
      google,
      "RS256",
    );
    assert.equal(c.aud, req.url);
    assert.equal(c.iss, "test@example.test");
    assert.equal(c.scope, "https://www.googleapis.com/auth/firebase.messaging");
    exchanges++;
    return Response.json({ access_token: "test-only", expires_in: 3600 });
  }
  const data = await req.json();
  const notice = {
    title: "Yaklet",
    body: "You have a new mention or direct message.",
  };
  if (req.url.startsWith("https://api.push.apple.com/3/device/")) {
    assert.equal(claims(auth.slice(7), apple, "ES256").iss, "TESTTEAM");
    assert.equal(req.headers.get("apns-topic"), "chat.yaklet.Yaklet");
    assert.equal(req.headers.get("apns-push-type"), "alert");
    assert.deepEqual(data, { aps: { alert: notice, sound: "default" } });
    const token = req.url.split("/").pop();
    sent.push("apns:" + token);
    return token.startsWith("ee")
      ? Response.json({ reason: "Unregistered" }, { status: 410 })
      : new Response(null, { status: 200 });
  }
  assert.equal(
    req.url,
    "https://fcm.googleapis.com/v1/projects/yaklet-test/messages:send",
  );
  assert.equal(auth, "Bearer test-only");
  assert.deepEqual(data.message.notification, notice);
  assert(!data.message.data);
  sent.push("fcm:" + data.message.token);
  if (data.message.token.startsWith("expired"))
    return Response.json(
      { error: { details: [{ errorCode: "UNREGISTERED" }] } },
      { status: 404 },
    );
  return Response.json({ name: "accepted" });
}
