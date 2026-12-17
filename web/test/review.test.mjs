import assert from "node:assert/strict";
import { after, test } from "node:test";
import { createServer } from "vite";
const vite = await createServer({
  configFile: false,
  resolve: { tsconfigPaths: true },
  server: { middlewareMode: true, watch: null, hmr: false, ws: false },
});
after(() => vite.close());
const r = await vite.ssrLoadModule("/src/lib/review.ts");
const { askPrivately } = await vite.ssrLoadModule("/src/lib/specialists.ts");
const root = { id: 1, channel_id: "c", body: "original" };
const channel = { id: "c", member_ids: [], kind: "public" };
const s = {
  me: "u",
  people: { u: {} },
  connection: "open",
  channels: [channel],
  left: new Set(),
  messages: { c: [root] },
};
test("reject changed, private, shared, guest and unavailable sources", () => {
  assert.ok(r.reviewable(s, root));
  for (const patch of [
    { connection: "closed" },
    { left: new Set(["c"]) },
    { people: { u: { guest: true } } },
    { messages: { c: [] } },
    { messages: { c: [{ ...root, body: "changed" }] } },
    ...[
      { kind: "private" },
      { archived: true },
      { shared_with: ["x"] },
      { member_ids: ["x"] },
    ].map((x) => ({ channels: [{ ...channel, ...x }] })),
  ])
    assert.equal(r.reviewable({ ...s, ...patch }, root), false);
});
test("opening a DM rechecks cancellation before sending", async () => {
  await assert.rejects(
    askPrivately(
      {
        openDirect: async () => ({ id: "dm" }),
        get: () => s,
        send: () => assert.fail(),
      },
      "a",
      "text",
      () => false,
    ),
    /cancelled/,
  );
});
test("only quote a selection wholly in this message", () => {
  const node = {};
  const row = { querySelector: () => ({ contains: (n) => n === node }) };
  const selection = {
    anchorNode: node,
    focusNode: node,
    toString: () => "gin",
  };
  assert.equal(r.excerpt("original", selection, row), "gin");
  assert.equal(r.excerpt("original", { ...selection, focusNode: {} }, row), "");
});
test("templates deduplicate fields and interpolate untrusted values once", () => {
  const txt = "{{ticket}} {{ticket}} {{order}}";
  assert.deepEqual(r.fields(txt), ["ticket", "order"]);
  assert.equal(
    r.expand(txt, { ticket: "{{order}}", order: "$&" }),
    "{{order}} {{order}} $&",
  );
  assert.equal(r.expand("{{constructor}}", {}), "{{constructor}}");
  assert.ok(!r.fits("🥝".repeat(4001)));
});
test("changed, archived or stale library items require review", () => {
  const d = { id: "a", version: 3, warnings: [], body: "x" };
  for (const patch of [
    { version: 4 },
    { archived: true },
    { body: "y" },
    { warnings: ["past due"] },
  ])
    assert.throws(() => r.verifyVersion(d, { ...d, ...patch }));
  r.verifyVersion(d, d);
});
test("revoked agent access stops before sending", async () => {
  await assert.rejects(
    askPrivately(
      { openDirect: async () => ({ id: "dm" }), send: () => assert.fail() },
      "a",
      "text",
      () => true,
      async (audience) => {
        assert.deepEqual(audience, { channel_id: "dm", agent_id: "a" });
        throw Error("revoked");
      },
    ),
    /revoked/,
  );
});
test("context includes only selected evidence in thread order", () => {
  const a = { ...root, author_id: "u", parent_id: 1, id: 2, body: "yes" };
  const b = { ...a, id: 3, body: "secret", channel_id: "other" };
  const t = {
    ...s,
    thread: {
      channel_id: "c",
      parent_id: 1,
      loaded: true,
      parent: root,
      replies: [a, b],
    },
  };
  assert.deepEqual(r.candidates(t, a), [root, a]);
  assert.deepEqual(r.candidates(s, root), [root]);
  assert.equal(
    r.evidence(
      [a],
      { u: { name: "Ana" } },
      { doc: { path: "a", version: 2, body: "ok" } },
    ),
    "[1] Ana: yes\nDocument: a v2\nok",
  );
  assert.ok(r.reviewable(t, a));
  assert.ok(!r.reviewable({ ...t, thread: { ...t.thread, replies: [] } }, a));
});
test("citations use the selected message list and reject fabricated numbers", () => {
  assert.deepEqual(r.citations("Open [2] [2] Done [1]", [root, root]), {
    numbers: [2, 1],
    invalid: false,
  });
  for (const line of ["unknown", "[0]", "[2]", "[1] [9999]"])
    assert.ok(r.citations(line, [root]).invalid);
});
test("comparison gives every agent the same assignment while specialist roles differ", () => {
  const task = (i) => r.assignment("Compare", i, "Check policy");
  assert.equal(task(0), task(2));
  assert.match(task(1), /Check policy/);
  assert.notEqual(r.assignment("Ask", 0, ""), r.assignment("Ask", 1, ""));
  assert.equal(r.assignment("Summarize", 0, "override"), r.handoff);
});
test("on-device memory uses an unambiguous workspace, account, channel and agent key", () => {
  const ids = ["a:b", "u", "c", "agent"];
  const key = r.memoryScope(...ids);
  const map = new Map();
  const original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  try {
    Object.defineProperty(globalThis, "localStorage", {
      configurable: true,
      value: {
        getItem: (k) => map.get(k),
        setItem: (k, v) => map.set(k, v),
        removeItem: (k) => map.delete(k),
      },
    });
    r.saveMemory(key, "brief");
    assert.equal(r.readMemory(key), "brief");
    for (let i = 0; i < 4; i++)
      assert.equal(r.readMemory(r.memoryScope(...ids.with(i, "changed"))), "");
    assert.notEqual(key, r.memoryScope("a", "b:u", "c", "agent"));
    r.saveMemory(key, "");
    assert.equal(map.size, 0);
  } finally {
    if (original) Object.defineProperty(globalThis, "localStorage", original);
    else delete globalThis.localStorage;
  }
});
