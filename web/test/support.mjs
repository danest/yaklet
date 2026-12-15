import assert from "node:assert/strict";
import { createHmac } from "node:crypto";
process.env.YAKLET_TEST_CONNECTORS = "1";
const { login, worker, api, path, post, dispose, orders, actions } =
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
    { time = now, extra = "", workspace = "dev-team", ticket = false } = {},
  ) {
    const body = JSON.stringify(event);
    const sig = createHmac(
      "sha256",
      ticket ? "local_ticket_secret" : "whsec_local_fixture_only",
    )
      .update(time + "." + body)
      .digest("hex");
    const res = await worker.dispatchFetch(
      api + "/events/" + workspace + (ticket ? "/tickets" : "/stripe"),
      {
        method: "POST",
        headers: {
          [ticket ? "Yaklet-Signature" : "Stripe-Signature"]:
            "t=" + time + ",v1=bad,v1=" + sig,
        },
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
  const ticket = {
    id: "T-412",
    customer: "cus_M",
    order: "YS-1042",
    subject: "Two charges?",
    message: "Please check.",
  };
  await deliver(ticket, 400, { ticket: true, extra: " " });
  await deliver(ticket, 200, { ticket: true });
  await deliver(ticket, 200, { ticket: true });
  await deliver({ ...ticket, customer: "cus_other" }, 409, { ticket: true });
  await deliver({ ...ticket, id: "T-111", message: "" }, 400, { ticket: true });
  const getTicket = { action: "ticket", query: ticket.id };
  const resolve = {
    action: "set_status",
    base: 1,
    query: ticket.id,
    status: "resolved",
  };
  await request(resolve, 403, bob);
  await request({ action: "create_ticket", ticket }, 403, bob);
  await request({ action: "sample_tickets" }, 403);
  await request({ ...resolve, status: "bill" }, 400);
  await request(resolve);
  await request({ ...resolve, status: "open" }, 409);
  await request({ ...resolve, status: "open", base: 2 });
  const detail = await request(getTicket);
  assert.equal(detail.version, 3);
  assert.equal(detail.changes[0].by_id, owner.hello.user_id);
  assert.equal(detail.status, "open");
  assert.equal((await request({ action: "list" })).tickets.length, 1);
  await request({
    action: "create_ticket",
    ticket: { ...ticket, id: "T-413" },
  });
  assert.equal(
    (await request({ action: "list", query: "YS-1042" })).tickets.length,
    2,
  );
  console.log(
    "Ticket signatures, duplicate intake, transitions and concurrent edits passed",
  );
  const report = { action: "report", query: "7" };
  await request({ ...report, query: "365" }, 400);
  const before = await request(report);
  assert.deepEqual(before.tickets, { open: 2 });
  assert.deepEqual(before.sources, { manual: 1, webhook: 1 });
  assert.deepEqual(before.payment_events, { succeeded: 1 });
  assert.equal((await request(report, 200, bob)).payment_events, null);
  assert(!JSON.stringify(before).includes("cus_M"));
  await deliver({
    ...payment,
    id: "evt_older",
    created: now - 9 * 86400,
    type: "payment_intent.payment_failed",
  });
  assert.deepEqual((await request(report)).payment_events, { succeeded: 1 });
  assert.deepEqual(
    (await request({ ...report, query: "all" })).payment_events,
    { succeeded: 1, payment_failed: 1 },
  );
  await request({ ...resolve, base: 3 });
  assert.deepEqual((await request(report)).tickets, { open: 1, resolved: 1 });
  const limited = await request({ action: "list" }, 200, bob);
  assert.equal(limited.customers.length, 1);
  assert.deepEqual(limited.payments, []);
  await change("support_billing", 1, { [bob.hello.user_id]: "read" });
  assert.equal(
    (await request({ action: "list" }, 200, bob)).payments.length,
    2,
  );
  await change("support_billing", 2);
  assert.equal((await request({ action: "list" }, 200, bob)).billing, false);
  await change("support_desk", 2);
  await request({ action: "list" }, 403, bob);
  const { user_id: agent_id } = await post(
    path + "/agents",
    { name: "Desk agent", runtime: "codex" },
    owner.token,
  );
  const dm = await post(path + "/dms", { user_id: agent_id }, owner.token);
  const agent = { agent_id, channel_id: dm.id };
  const lookup = {
    action: "order",
    query: "YS-1042",
    customer: "cus_M",
    agent,
  };
  await request(lookup, 403);
  await post(
    path + "/knowledge",
    { action: "access", agent_id, access: "read" },
    owner.token,
  );
  await request(lookup, 403);
  await change("support_desk", 3, { [agent_id]: "agent" });
  await request(
    {
      ...lookup,
      agent: {
        agent_id,
        channel_id: owner.hello.channels.find((c) => c.name === "general").id,
      },
    },
    403,
  );
  await request({ ...lookup, query: "../../accounts" }, 400);
  assert.equal(orders.calls, 0);
  assert.deepEqual((await request({ ...getTicket, agent })).ticket, ticket);
  await request({ ...resolve, base: 3, agent }, 403);
  const result = await request(lookup);
  assert.equal(result.status, "processing");
  assert(!("notes" in result || "amount" in result));
  orders.status = "shipped";
  assert.equal((await request(lookup)).status, "shipped");
  assert.equal(orders.calls, 2);
  await request({ ...lookup, customer: "cus_wrong" }, 404);
  for (const status of ["redirect", "offline", "huge", "unexpected"]) {
    orders.status = status;
    const error = await request(lookup, 502);
    assert(!JSON.stringify(error).includes("private"));
  }
  assert.equal(orders.calls, 7);
  const find = { action: "customer", query: "cus_M", agent };
  await request({ action: "list", agent }, 403);
  assert.deepEqual((await request(find)).payment_events, []);
  assert.equal((await request({ ...report, agent })).payment_events, null);
  await change("support_billing", 3, { [agent_id]: "agent" });
  assert.equal((await request(find)).payment_events[0].id, "pi_M");
  assert.deepEqual((await request({ ...report, agent })).payment_events, {
    succeeded: 1,
  });
  const readActions = { action: "actions", query: ticket.id };
  const initial = await request(readActions);
  assert.equal(initial.ready, true);
  assert.equal(initial.buttons.reply, false);
  const configure = {
    action: "configure_actions",
    buttons: { ...initial.buttons, reply: true, task: true, refund: true },
  };
  const execute = (kind, preview, text = "", query = ticket.id) => ({
    action: "execute_action",
    query,
    approval: { kind, preview, text, confirmed: true },
  });
  await request(execute("reply", initial.preview, "Hello"), 403);
  await request({ ...configure, agent }, 403);
  await request(configure);
  await request(configure, 409);
  await request(execute("reply", initial.preview, "Hello"), 409);
  const { preview, refund } = await request(readActions);
  assert.equal(refund.id, "pi_M");
  const send = execute("reply", preview, "  Hello Mira  ");
  await request({ ...send, agent }, 403);
  await request(
    { ...send, approval: { ...send.approval, confirmed: false } },
    400,
  );
  await request(execute("reply", preview, " "), 400);
  await request(execute("unknown", preview), 403);
  assert.equal(actions.calls.length, 0);
  await request(send);
  await request(send, 409);
  assert.deepEqual(actions.calls[0].body, {
    action: "reply",
    mode: "test",
    ticket_id: "T-412",
    customer_id: "cus_M",
    order_id: "YS-1042",
    text: "Hello Mira",
  });
  assert.match(actions.calls[0].key, /^[a-f0-9]{64}$/);
  const pay = execute("refund", preview);
  await request({ ...pay, approval: { ...pay.approval, amount: 1 } }, 400);
  await Promise.all([request(pay), request(pay, 409)]);
  const other = await request({ ...readActions, query: "T-413" });
  await request(execute("refund", other.preview, "", "T-413"), 409);
  assert.equal(actions.calls.length, 2);
  assert.deepEqual(actions.calls[1].body, {
    action: "refund",
    mode: "test",
    ticket_id: "T-412",
    customer_id: "cus_M",
    order_id: "YS-1042",
    payment_intent_id: "pi_M",
    amount: 8900,
    currency: "usd",
  });
  for (const status of [302, 503]) {
    actions.status = status;
    const task = execute("task", preview, "Verify shipment " + status);
    assert(!JSON.stringify(await request(task, 502)).includes("private"));
    await request(task, 409);
  }
  assert.equal(actions.calls.length, 4);
  assert.equal((await request(readActions)).receipts[0].state, "unconfirmed");
  await change("support_desk", 4, { [bob.hello.user_id]: "read" });
  await request(send, 403, bob);
  await change("support_desk", 5, { [bob.hello.user_id]: "edit" });
  const limitedActions = await request(readActions, 200, bob);
  assert.equal(limitedActions.refund, null);
  assert(!JSON.stringify(limitedActions).includes("pi_M"));
  assert(!limitedActions.receipts.some((r) => r.kind === "refund"));
  await request(configure, 403, bob);
  await request(execute("refund", limitedActions.preview), 403, bob);
  actions.status = 204;
  await request(
    execute("task", limitedActions.preview, "Check shipping"),
    200,
    bob,
  );
  await change("support_desk", 6);
  await request(
    execute("task", limitedActions.preview, "Check carrier"),
    403,
    bob,
  );
  await request({ ...resolve, status: "open", base: 4 });
  await request(execute("reply", preview, "Changed"), 409);
  await request({ ...resolve, base: 5 });
  assert.equal(actions.calls.length, 5);
  console.log(
    "Action permissions, approvals, replay protection, provider failures and receipt filtering passed",
  );
  await request({ ...report, agent }, 403);
  for (let i = 0; i < 101; i++)
    await request({
      action: "create_ticket",
      ticket: { ...ticket, id: "count-" + i },
    });
  assert.equal((await request({ action: "list" })).tickets.length, 100);
  assert.deepEqual((await request(report)).tickets, { open: 102, resolved: 1 });
  console.log(
    "Report periods, complete counts and restricted agent aggregates passed",
  );
  await request(lookup, 403);
  console.log("Order freshness, response filtering and DM permissions passed");
  await deliver({ ...profile, id: "evt_gone", type: "customer.deleted" });
  assert.equal((await request({ action: "list" })).customers.length, 0);
  console.log("Signed Stripe events and customer/payment access passed");
} finally {
  await dispose();
}
