import assert from "node:assert/strict";
import { path, login, post, dispose, worker, api } from "./worker-fixture.mjs";
try {
  const ana = await login("Ana"),
    bob = await login("Bob");
  const call = (action, fields = {}, user = ana) =>
    post(path + "/workflows", { ...fields, action }, user.token);
  await post(path + "/support", { action: "setup" }, ana.token);
  const { items, mode } = await call("list");
  assert.equal(mode, "demo");
  assert.equal(items.length, 10);
  assert.equal((await call("list", {}, bob)).items.length, 9);
  const totals = new Map();
  for (const { connector: c } of items) {
    const prefix = c.example.split("-")[0];
    const initial = await call("lookup", {
      connector: c.id,
      record: c.example,
    });
    const id = { connector: c.id, record: prefix + "-1000" };
    const result = await call("lookup", id);
    assert.equal(initial.record.status, result.record.status);
    assert.notEqual(initial.preview, result.preview);
    for (const bad of ["0999", "2000", "1000abc", "01000"]) {
      const r = await worker.dispatchFetch(api + path + "/workflows", {
        method: "POST",
        headers: {
          Authorization: "Bearer " + ana.token,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          action: "lookup",
          connector: c.id,
          record: prefix + "-" + bad,
        }),
      });
      assert.equal(r.status, 404);
      await r.text();
    }
    for (let i = 1000; i < 1000 + Number(process.env.COMPANY_SIZE ?? 15); i++) {
      const record = prefix + "-" + i;
      const v = await call("lookup", { connector: c.id, record });
      assert.equal(v.record.id, record);
      assert.equal(v.record.status === initial.record.status, i % 3 !== 0);
      if (c.id === "inventory")
        assert.equal(
          v.record.status === "In stock",
          parseInt(v.record.title.split(" · ")[1]) >= 50,
        );
      if (i % 3 !== 0 && i < 1010) {
        const run = await call("run", {
          connector: c.id,
          record,
          confirmed: true,
          preview: v.preview,
        });
        assert.equal(run.state, "simulated");
        totals.set(c.id, (totals.get(c.id) ?? 0) + 1);
      }
    }
  }
  const report = await call("activity", { period: "30" });
  assert.equal(report.rows.length, 10);
  for (const row of report.rows) assert.equal(row.success, totals.get(row.id));
  console.log(
    "Verified",
    10 * Number(process.env.COMPANY_SIZE ?? 15),
    "department records, malformed IDs, current status and",
    report.rows.reduce((a, r) => a + r.success, 0),
    "simulated actions against activity.",
  );
} finally {
  await dispose();
}
