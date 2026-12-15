import { createHmac } from "node:crypto";
import assert from "node:assert/strict";
process.env.YAKLET_TEST_CONNECTORS = "1";
const { worker, login, api, path, gateway, dispose, post } =
  await import("./worker-fixture.mjs");
try {
  const ana = await login("Ana"),
    bob = await login("Bob");
  async function flow(action, fields = {}, expected = 200, user = ana) {
    const r = await worker.dispatchFetch(api + path + "/workflows", {
      method: "POST",
      headers: {
        Authorization: "Bearer " + user.token,
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ ...fields, action }),
    });
    const v = await r.json();
    assert.equal(r.status, expected, JSON.stringify(v).slice(0, 200));
    return v;
  }
  await post(path + "/support", { action: "setup" }, ana.token);
  assert.equal((await flow("list")).items.length, 2);
  assert.equal((await flow("list", {}, 200, bob)).items.length, 1);
  const id = { connector: "sales", record: "DEAL-104" };
  await flow("lookup", { ...id, connector: "billing" }, 403, bob);
  await flow("lookup", { ...id, record: "../bad" }, 400);
  await flow("lookup", { ...id, url: "https://other.example.test" }, 400);
  let check = await flow("lookup", id);
  assert(!JSON.stringify(check).includes("internal"));
  const run = { ...id, confirmed: true, preview: check.preview };
  await flow("run", { ...run, confirmed: false }, 409);
  gateway.version = "2";
  await flow("run", run, 409);
  assert.equal(gateway.calls.length, 0);
  run.preview = (await flow("lookup", id)).preview;
  await flow("run", run);
  await flow("run", run, 409);
  assert.equal(gateway.calls.length, 1);
  assert.equal(gateway.calls[0].data.version, "2");
  assert.match(gateway.calls[0].key, /^[a-f0-9]{64}$/);
  gateway.status = 302;
  gateway.version = "3";
  run.preview = (await flow("lookup", id)).preview;
  await flow("run", run, 502);
  await flow("run", run, 409);
  assert.equal(gateway.calls.length, 2);
  gateway.status = 204;
  console.log("Connector access, freshness, redirect and replay checks passed");
  const policy = {
    connector: "sales",
    rule: {
      version: 0,
      paused: false,
      approval: true,
      note: "Verify owner",
      status: "Won",
    },
  };
  await flow("configure", policy, 403, bob);
  const updated = await flow("configure", policy);
  await flow("configure", policy, 409);
  gateway.version = "4";
  const blocked = await flow("lookup", id);
  assert.equal(blocked.eligible, false);
  await flow("run", { ...run, preview: blocked.preview }, 403);
  await flow("configure", {
    ...policy,
    rule: { ...updated, status: "Active" },
  });
  await flow("run", { ...run, preview: blocked.preview }, 409);
  run.preview = (await flow("lookup", id)).preview;
  const approval = await flow("run", run, 200, bob);
  assert.equal(approval.state, "awaiting approval");
  await flow("run", run, 409, bob);
  await flow("approve", { ...run, request: approval.id }, 403, bob);
  assert.equal(gateway.calls.length, 2);
  await flow("approve", { ...run, request: approval.id });
  assert.equal(gateway.calls.length, 3);
  console.log(
    "Workflow conditions, stale rules and second-person approval passed",
  );
  gateway.version = "5";
  run.preview = (await flow("lookup", id)).preview;
  const pending = await flow("run", run, 200, bob);
  assert.equal((await flow("inbox")).requests[0].id, pending.id);
  const cara = await login("Cara");
  assert.equal((await flow("inbox", {}, 200, cara)).requests.length, 0);
  await flow("decline", { request: pending.id }, 403, cara);
  gateway.version = "6";
  await flow("approve", { ...run, request: pending.id }, 409);
  await flow("decline", { request: pending.id });
  assert.equal((await flow("inbox")).requests.length, 0);
  let queue = await flow("task", { task: "Check shipment", days: 1 });
  const taskId = queue.tasks[0].id;
  assert.equal(
    (await flow("complete", { request: taskId }, 200, bob)).tasks.length,
    0,
  );
  assert.equal((await flow("inbox")).tasks.length, 1);
  assert.equal((await flow("complete", { request: taskId })).tasks.length, 0);
  console.log(
    "Private tasks, approval inbox, stale record and decline permissions passed",
  );
  await flow("activity", { period: "365" }, 400);
  assert.deepEqual(
    (await flow("activity", { period: "7" }, 200, bob)).rows,
    [],
  );
  const metrics = await flow("activity", { period: "7" });
  assert.equal(metrics.rows.length, 1);
  const stats = metrics.rows[0];
  assert.deepEqual(
    [stats.runs, stats.success, stats.unknown, stats.declined, stats.waiting],
    [3, 2, 1, 1, 0],
  );
  assert(!JSON.stringify(metrics).includes("DEAL-104"));
  console.log("Analytics match receipts without leaking private record IDs");
  const event = async (event, status = 200, age = 0) => {
    const time = Math.floor(Date.now() / 1000) - age,
      body = JSON.stringify({ event, ...id });
    const sig = createHmac("sha256", "flow_local_fixture_only")
      .update(time + "." + body)
      .digest("hex");
    const r = await worker.dispatchFetch(api + "/events/dev-team/workflows", {
      method: "POST",
      headers: { "Yaklet-Signature": "t=" + time + ",v1=" + sig },
      body,
    });
    assert.equal(r.status, status);
    return (await r.json()).state;
  };
  assert.equal(await event("test1"), "off");
  const active = (await flow("list")).items.find(
    (i) => i.connector.id === "sales",
  ).rule;
  const monitor = await flow("configure", {
    connector: "sales",
    rule: { ...active, monitor: true },
  });
  await event("test1", 400, 310);
  assert.equal(await event("test1"), "queued");
  assert.equal(await event("test1"), "duplicate");
  assert.equal((await flow("inbox")).events.length, 1);
  assert.equal((await flow("inbox", {}, 200, bob)).events.length, 0);
  const dismiss = { connector: "sales", request: "test1" };
  await flow("dismiss", dismiss, 403, bob);
  assert.equal((await flow("dismiss", dismiss)).events.length, 0);
  assert.equal(await event("test1"), "duplicate");
  await flow("configure", {
    connector: "sales",
    rule: { ...monitor, status: "Not Active" },
  });
  assert.equal(await event("test2"), "filtered");
  assert.equal(gateway.calls.length, 3);
  console.log(
    "Webhook authentication, opt-in, conditions, deduplication and human-only execution passed",
  );
} finally {
  await dispose();
}
