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
