import assert from "node:assert/strict";
import { setTimeout as wait } from "node:timers/promises";
import { calls, origin, relay, request } from "./relay-fixture.mjs";
import { sent } from "./native-providers.mjs";
process.env.YAKLET_TEST_RELAY = "1";
const { worker, api, path, login, dispose, post } =
  await import("./worker-fixture.mjs");
try {
  const alice = await login("Ana"),
    bob = await login("Bob"),
    phone = await login("Bob");
  const channel_id = (
    await post(
      path + "/channels",
      { name: "sharedrelay", private: false },
      alice.token,
    )
  ).id;
  const push = (user, action, endpoint = "") =>
    post(path + "/push", { action, endpoint }, user.token);
  const register = async (user, endpoint) => {
    const { origin: host, binding } = await push(user, "relay");
    assert.equal(host, origin);
    assert.match(binding, /^[0-9a-f]{64}$/);
    const res = await request("/v1/register", { endpoint, binding });
    assert.equal(res.status, 200);
    const { endpoint: handle } = await res.json();
    assert.match(handle, /^relay:[\w-]+$/);
    assert(!handle.includes(endpoint.slice(5)));
    await push(user, "add", handle);
    return handle;
  };
  const ios = "apns:" + "ac".repeat(32),
    android = "fcm:" + "q".repeat(80);
  const first = await register(bob, ios);
  const second = await register(phone, android);
  const reject = async (endpoint) =>
    worker.dispatchFetch(api + path + "/push", {
      method: "POST",
      headers: {
        "content-type": "application/json",
        Authorization: "Bearer " + alice.token,
      },
      body: JSON.stringify({ action: "add", endpoint }),
    });
  for (const e of [first, ios, "relay:broken"])
    assert.equal((await reject(e)).status, 400);
  const binding = "1".repeat(64);
  for (const body of [
    { binding, endpoint: "https://third.party" },
    { binding, endpoint: ios, body: "custom text" },
    { binding: "", endpoint: ios },
  ])
    assert.equal((await request("/v1/register", body)).status, 400);
  assert.equal((await request("/dev/sign-in", {})).status, 404);
  assert.equal(
    (
      await request("/v1/send", {
        endpoint: first,
        proof: binding,
        event: binding,
      })
    ).status,
    403,
  );
  const notify = () =>
    alice.ask("message", {
      type: "send",
      body: "@Bob customer payment details",
      channel_id,
      client_id: crypto.randomUUID(),
    });
  await notify();
  const refreshed = await register(bob, ios);
  assert.notEqual(refreshed, first);
  for (let i = 0; i < 55 && sent.length < 2; i++) await wait(250);
  assert.deepEqual(sent.slice().sort(), [ios, android].sort());
  const a = calls.find((x) => x.endpoint === refreshed),
    b = calls.find((x) => x.endpoint === second);
  assert(a && b);
  const send = async (payload) => (await request("/v1/send", payload)).status;
  assert.equal(await send({ ...a, proof: b.proof }), 403);
  assert.equal(await send({ ...a, text: "leak" }), 400);
  assert.equal(await send(a), 204);
  assert.equal(sent.length, 2);
  for (let i = 0; i < 9; i++)
    assert.equal(
      await send({ ...a, event: i.toString().padStart(64, "0") }),
      204,
    );
  assert.equal(await send({ ...a, event: "a".repeat(64) }), 429);
  await push(bob, "remove-native");
  const dead = await register(phone, "fcm:expired" + "q".repeat(65));
  await notify();
  for (let i = 0; i < 55 && (await push(phone, "status", dead)).active; i++)
    await wait(250);
  assert.equal((await push(phone, "status", dead)).active, false);
  assert.equal(calls.length, 3);
  console.log(
    "Shared relay passed two providers, isolated session proofs, private payloads, refresh, replay, quota, opt-out and expiry",
  );
} finally {
  await dispose();
  await relay.dispose();
}
