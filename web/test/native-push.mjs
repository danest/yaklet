import assert from "node:assert/strict";
import { setTimeout as wait } from "node:timers/promises";
process.env.YAKLET_TEST_NATIVE_PUSH = "1";
const { api, path, worker, login, post, dispose } =
  await import("./worker-fixture.mjs");
const { sent, exchanges: before } = await import("./native-providers.mjs");
try {
  const a = await login("Ana");
  const b = await login("Bob");
  const room = async (name, hidden = false) =>
    (await post(path + "/channels", { name, private: hidden }, a.token)).id;
  const visible = await room("mobilealerts"),
    hidden = await room("privatealerts", true);
  const send = (body, channel_id = visible) =>
    a.ask("message", {
      type: "send",
      body,
      channel_id,
      client_id: crypto.randomUUID(),
    });
  const bind = async (endpoint, user = b, other = {}) =>
    post(path + "/push", { action: "add", endpoint, ...other }, user.token);
  const active = async (endpoint, user = b) =>
    (await bind(endpoint, user, { action: "status" })).active;
  for (const endpoint of [
    "apns:../test",
    "fcm:foo/bar",
    "apns:",
    "fcm:" + "a".repeat(4200),
  ]) {
    const res = await worker.dispatchFetch(api + path + "/push", {
      method: "POST",
      headers: {
        Authorization: "Bearer " + b.token,
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ action: "add", endpoint }),
    });
    assert.equal(res.status, 400);
  }
  const ios = "apns:" + "ab".repeat(32),
    android = "fcm:" + "a".repeat(80),
    old = "apns:" + "11".repeat(32);
  await bind(old);
  await bind(ios);
  assert(!(await active(old)));
  assert(await active(ios));
  assert(!(await active(ios, a)));
  const phone = async (endpoint) => {
    const user = await login("Bob");
    await bind(endpoint, user);
    return user;
  };
  const g = await phone(android);
  const expired = "fcm:expired" + "x".repeat(60),
    gone = "apns:" + "ee".repeat(32);
  const dead = await phone(expired),
    bad = await phone(gone);
  const removed = await phone("fcm:" + "b".repeat(80));
  assert(
    (
      await worker.dispatchFetch(api + "/auth/logout", {
        method: "POST",
        headers: {
          Authorization: "Bearer " + removed.token,
          "Content-Type": "application/json",
        },
        body: "{}",
      })
    ).ok,
  );
  await send("@Bob private customer details");
  await send("Ordinary chat");
  await send("@Bob confidential", hidden);
  for (let i = 0; i < 45 && sent.length < 4; i++) await wait(300);
  await wait(400);
  assert.deepEqual(sent.sort(), [ios, android, expired, gone].sort());
  assert(!(await active(expired, dead)));
  assert(!(await active(gone, bad)));
  assert(await active(android, g));
  assert(await active(ios));
  assert.equal((await import("./native-providers.mjs")).exchanges - before, 1);
  await bind("", g, { action: "remove-native" });
  assert(await active(ios));
  assert(!(await active(android, g)));
  console.log(
    "Native notification delivery, signatures, privacy, eligibility, logout, rotation and expiry passed",
  );
} finally {
  await dispose();
}
