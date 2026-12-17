import assert from "node:assert/strict";
import { after, test } from "node:test";
import { createServer } from "vite";
const vite = await createServer({
  configFile: false,
  resolve: { tsconfigPaths: true },
  server: { middlewareMode: true, watch: null, hmr: false, ws: false },
});
after(() => vite.close());
const { draftSuggestion } = await vite.ssrLoadModule("/src/lib/support.ts");
const live = await vite.ssrLoadModule("/src/lib/reviewSupport.ts");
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
    for (const ids of [["a", "b"], ["a", "a"], ["a", "gone"], ["a"]]) {
      r.saveMemory(key, JSON.stringify(ids));
      assert.deepEqual(r.savedTeam(key, ["a", "b"]), ids[1] === "b" ? ids : []);
    }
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

const target = { agent_id: "a", channel_id: "dm" };
const query = { ticket: "T-412", name: false, payments: false };
const order = {
  source: "Orders",
  id: "Y1",
  status: "shipped",
  customer_id: "C",
  checked_ms: 1234,
};
const event = {
  customer: "C",
  order: "Y1",
  status: "succeeded",
  currency: "usd",
  amount: 8900,
};
const demo = {
  ticket: {
    ticket: { id: "T-412", order: "Y1", customer: "C" },
    status: "open",
    version: 1,
  },
  order,
  customer: {
    customer: { id: "C", name: "Mira", email: "private" },
    payment_access: true,
    payment_events: [
      event,
      { ...event, order: "Y2", status: "unrelated" },
      { ...event, customer: "wrong", status: "private" },
    ],
  },
};
const load = (q = {}, values = demo) =>
  live.lookup("w", target, { ...query, ...q }, async (w, p) => {
    assert.equal(w, "w");
    assert.deepEqual(p.agent, target);
    return values[p.action];
  });
test("support context is minimal by default and restricts events to this order and customer", async () => {
  const minimal = await load({}, { ...demo, customer: undefined });
  assert.doesNotMatch(minimal.text, /Mira|succeeded|private/);
  const full = await load({ payments: true, name: true });
  assert.match(full.text, /succeeded USD\s89.00/);
  assert.match(full.text, /Mira/);
  assert.doesNotMatch(full.text, /unrelated|private/);
});
test("access loss, cross-customer responses and stale orders fail closed", async () => {
  await assert.rejects(
    load(
      { payments: true },
      { ...demo, customer: { ...demo.customer, payment_access: false } },
    ),
    /payment access/,
  );
  await assert.rejects(
    load({}, { ...demo, order: { ...order, customer_id: "other" } }),
    /do not match/,
  );
  const initial = await load();
  assert.equal(live.unchanged(initial, { ...initial, checked: 2345 }), true);
  for (const changed of [
    { version: 2 },
    { customer: "other" },
    { agent: { ...target, agent_id: "other" } },
    await load({}, { ...demo, order: { ...order, status: "delivered" } }),
  ])
    assert.equal(live.unchanged(initial, { ...initial, ...changed }), false);
});
test("confidence differences alone never trigger a disagreement", () => {
  const original = [
    "Unclear: [1] shows one succeeded and one failed USD 89.00 charge, and [2] says the two bank entries may not both have posted. Do not refund yet; first confirm which charges actually settled.",
    "Disputed: the provided events show one succeeded charge and one failed payment [1]; two banking entries do not establish two completed charges because their posting status is unknown [2]. Do not refund yet; verify whether both entries posted and reconcile them with the payment records.",
  ];
  assert.match(r.compareDecisions(original), /No clear comparison/);
  const waiting = original.map((a) => "Decision: Wait\n" + a);
  assert.match(r.compareDecisions(waiting), /recommend waiting/);
  assert.match(
    r.compareDecisions([
      waiting[0],
      "Decision: Proceed\nUnclear but issue it now.",
    ]),
    /different actions/,
  );
});
test("compare only explicit decisions and never claim agreement on partial answers", () => {
  const one = "Decision: Proceed\nSupported. [1]";
  const two = "**Decision:** Decline\nSupported, but do not proceed.";
  assert.match(r.compareDecisions([one, two]), /different actions/);
  assert.match(
    r.compareDecisions([one, two, "Decision: Unknown"]),
    /different actions/,
  );
  assert.match(r.compareDecisions([one, one, one]), /All three/);
  for (const x of [
    "Decision: Unknown",
    "Quoted: Decision: Wait",
    "Decision: Wait or proceed",
    "Decision: Wait\nDecision: Proceed",
    "Decision: Proceed\n**Decision:** Wait",
    "Unclear.",
  ]) {
    assert.match(r.compareDecisions([one, x]), /No clear/);
  }
  assert.equal(r.compareDecisions([one, ""]), undefined);
  assert.equal(r.compareDecisions([one]), undefined);
});
test("customer drafts give one clear role even when a team prompt is selected", () => {
  const draft = r.assignment("Draft", 0, "Use our return policy.");
  assert.equal(draft, r.assignment("Draft", 1, "Use our return policy."));
  assert.match(draft, /Use our return policy/);
  assert.match(draft, /addressed directly to the customer/);
  assert.match(draft, /Omit internal IDs/);
  assert.doesNotMatch(
    draft,
    /Check the evidence|propose a next step|Decision:/,
  );
});
test("a generated ticket ID cannot redirect or populate a dedicated customer draft", () => {
  const text = "Please refer to T-999.";
  assert.deepEqual(draftSuggestion(text, "T-412"), { ticket: "T-412", text });
  assert.equal(draftSuggestion(text, "").ticket, "");
  assert.equal(draftSuggestion(text).ticket, "T-999");
});
test("reviewer defaults isolate people, workspaces and modes and fail closed when offline", () => {
  const map = new Map(),
    original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  try {
    Object.defineProperty(globalThis, "localStorage", {
      configurable: true,
      value: {
        getItem: (k) => map.get(k),
        setItem: (k, v) => map.set(k, v),
        removeItem: (k) => map.delete(k),
      },
    });
    const selection = (
      mode = "Draft",
      ids = ["a", "b"],
      user = "u",
      workspace = "w",
      channel = "c",
    ) => r.reviewerSelection(workspace, user, channel, mode, ids);
    r.saveMemory(selection().key, "a");
    r.saveMemory(selection("Ask").key, "b");
    assert.deepEqual(selection().chosen, ["a"]);
    assert.deepEqual(selection("Ask").chosen, ["b"]);
    assert.deepEqual(selection("Summarize").chosen, []);
    assert.deepEqual(selection("Draft", undefined, "other").chosen, []);
    assert.deepEqual(selection("Draft", undefined, "u", "other").chosen, []);
    assert.deepEqual(selection("Draft", ["b"]).chosen, []);
    assert.ok(selection("Draft", ["b"]).unavailable);
    assert.deepEqual(selection("Draft", undefined, "u", "w", "other").chosen, [
      "a",
    ]);
    r.saveMemory(selection("Compare").key, JSON.stringify(["b", "a"]));
    assert.deepEqual(selection("Compare").chosen, ["b", "a"]);
    assert.deepEqual(
      selection("Compare", undefined, "u", "w", "other").chosen,
      [],
    );
    assert.deepEqual(selection("Compare", ["a"]).chosen, []);
    r.saveMemory(selection().key, "");
    assert.deepEqual(selection().chosen, []);
    assert.deepEqual(selection("Draft", ["b"]).chosen, ["b"]);
  } finally {
    if (original) Object.defineProperty(globalThis, "localStorage", original);
    else delete globalThis.localStorage;
  }
});
