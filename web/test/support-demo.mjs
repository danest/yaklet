import assert from "node:assert/strict";
import { login, post, dispose, path } from "./worker-fixture.mjs";

// Exercise the same local fixtures as the web walkthrough. All identities,
// permissions, payments and ticket transitions disappear on disposal.
try {
  const owner = await login("Ana");
  const desk = (action, fields = {}) =>
    post(path + "/support", { action, ...fields }, owner.token);
  const sample = await desk("setup");
  assert.equal(sample.mode, "demo");
  assert.equal(sample.customers.length, 4);
  assert.equal(sample.payments.length, 5);
  await desk("sample_tickets");
  await desk("sample_tickets");
  assert.equal((await desk("list")).tickets.length, 3);
  const preview = async (query) => desk("actions", { query });
  const first = await preview("T-412");
  assert.equal(first.refund.id, "pi_demo_0");
  assert.equal((await preview("T-411")).refund, null);
  await desk("execute_action", {
    query: "T-412",
    approval: {
      kind: "reply",
      text: "Demo only",
      confirmed: true,
      preview: first.preview,
    },
  });
  assert.equal((await preview("T-412")).receipts[0].state, "simulated");
  const { user_id: agent_id } = await post(
    path + "/agents",
    { name: "Atlas", runtime: "codex" },
    owner.token,
  );
  const { id: channel_id } = await post(
    path + "/dms",
    { user_id: agent_id },
    owner.token,
  );
  const agent = { agent_id, channel_id };
  const lookup = (action, query, fields = {}) =>
    desk(action, { query, agent, ...fields });
  await post(
    path + "/knowledge",
    { action: "access", agent_id, access: "read" },
    owner.token,
  );
  for (const collection of ["support_desk", "support_billing"]) {
    await post(
      path + "/knowledge",
      {
        action: "set_collection",
        collection,
        name: collection,
        base: 1,
        grants: { [owner.hello.user_id]: "manage", [agent_id]: "agent" },
      },
      owner.token,
    );
  }
  for (const [id, person, expected, events] of [
    ["T-412", "Mira Patel", "shipped", ["succeeded", "payment_failed"]],
    ["T-411", "Jon Ellis", "processing", ["processing"]],
    ["T-410", "Sana Brooks", "delivered", ["succeeded"]],
  ]) {
    const { ticket } = await lookup("ticket", id);
    const record = await lookup("customer", ticket.customer);
    const order = await lookup("order", ticket.order, {
      customer: ticket.customer,
    });
    assert.equal(order.customer_id, record.customer.id);
    assert.equal(record.customer.name, person);
    assert.equal(order.status, expected);
    assert.deepEqual(
      record.payment_events.map((p) => p.status),
      events,
    );
    assert(record.payment_events.every((p) => p.order === ticket.order));
    if (id === "T-412")
      assert.equal(
        record.payment_events
          .filter((p) => p.status === "succeeded")
          .reduce((sum, p) => sum + p.amount, 0),
        8900,
      );
  }
  await desk("set_status", { query: "T-412", base: 1, status: "resolved" });
  await desk("set_status", { query: "T-411", base: 1, status: "waiting" });
  const counts = await lookup("report", "7");
  assert.deepEqual(counts.tickets, { resolved: 1, open: 1, waiting: 1 });
  assert.deepEqual(counts.payment_events, {
    succeeded: 3,
    payment_failed: 1,
    processing: 1,
  });
  assert.deepEqual(counts.sources, { simulation: 3 });
  console.log(
    "Three sample ticket journeys, matching orders and agent report totals passed",
  );
} finally {
  await dispose();
}
