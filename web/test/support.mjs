import assert from "node:assert/strict";
import { createHmac } from "node:crypto";
process.env.YAKLET_TEST_CONNECTORS = "1";
const { login, worker, api, path, post, dispose } =
  await import("./worker-fixture.mjs");
try {
  const owner = await login("Ana"),
    bob = await login("Bob");
  async function request(fields, status = 200, user = owner) {
    const response = await worker.dispatchFetch(api + path + "/support", {
      method: "POST",
      headers: {
        Authorization: "Bearer " + user.token,
        "Content-Type": "application/json",
      },
      body: JSON.stringify(fields),
    });
    const data = await response.json();
    assert.equal(response.status, status, JSON.stringify(data).slice(0, 200));
    assert.match(response.headers.get("cache-control"), /no-store/);
    return data;
  }
  const now = Math.floor(Date.now() / 1000);
  async function deliver(
    event,
    status = 200,
    { time = now, extra = "", workspace = "dev-team" } = {},
  ) {
    const body = JSON.stringify(event);
    const sig = createHmac("sha256", "whsec_local_fixture_only")
      .update(time + "." + body)
      .digest("hex");
    const res = await worker.dispatchFetch(
      api + "/events/" + workspace + "/stripe",
      {
        method: "POST",
        headers: { "Stripe-Signature": "t=" + time + ",v1=bad,v1=" + sig },
        body: body + extra,
      },
    );
    assert.equal(res.status, status, await res.text());
  }
  const profile = {
    type: "customer.created",
    id: "evt_person",
    livemode: false,
    created: now,
    data: {
      object: {
        id: "cus_M",
        name: "Mira",
        email: "mira@example.test",
        address: "never_store",
      },
    },
  };
  const payment = {
    type: "payment_intent.succeeded",
    id: "evt_payment",
    livemode: false,
    created: now,
    data: {
      object: {
        id: "pi_M",
        customer: "cus_M",
        amount: 8900,
        currency: "usd",
        client_secret: "never_store",
        metadata: { order_id: "YS-1042", notes: "never_store" },
      },
    },
  };
  await deliver(profile, 409);
  await request({ action: "setup" }, 403, bob);
  assert.equal((await request({ action: "setup" })).mode, "test");
  await deliver(profile, 400, { time: now - 305 });
  await deliver(profile, 400, { extra: " " });
  await deliver(profile, 404, { workspace: "other" });
  await deliver({ ...profile, livemode: true }, 400);
  await deliver(payment);
  await deliver(payment);
  await deliver(profile);
  await deliver({
    ...profile,
    id: "evt_old",
    created: now - 100,
    data: { object: { id: "cus_M", name: "Old" } },
  });
  const list = await request({ action: "list" });
  assert.equal(list.customers[0].name, "Mira");
  assert.equal(list.payments.length, 1);
  assert.equal(list.payments[0].amount, 8900);
  assert.equal(JSON.stringify(list).includes("never_store"), false);
  assert.equal(
    (await request({ action: "list", query: "YS-1042" })).payments[0].id,
    "pi_M",
  );
  assert.equal(
    (await request({ action: "list", query: "MIRA@EXAMPLE.TEST" })).customers
      .length,
    1,
  );
  await request({ action: "list" }, 403, bob);
  const grants = { [owner.hello.user_id]: "manage" };
  const change = (collection, base, extra = {}) =>
    post(
      path + "/knowledge",
      {
        action: "set_collection",
        name: collection,
        collection,
        base,
        grants: { ...grants, ...extra },
      },
      owner.token,
    );
  await change("support_desk", 1, { [bob.hello.user_id]: "read" });
  const limited = await request({ action: "list" }, 200, bob);
  assert.equal(limited.customers.length, 1);
  assert.deepEqual(limited.payments, []);
  await change("support_billing", 1, { [bob.hello.user_id]: "read" });
  assert.equal(
    (await request({ action: "list" }, 200, bob)).payments.length,
    1,
  );
  await change("support_billing", 2);
  assert.equal((await request({ action: "list" }, 200, bob)).billing, false);
  await change("support_desk", 2);
  await request({ action: "list" }, 403, bob);
  await deliver({ ...profile, id: "evt_gone", type: "customer.deleted" });
  assert.equal((await request({ action: "list" })).customers.length, 0);
  console.log("Signed Stripe events and customer/payment access passed");
} finally {
  await dispose();
}
