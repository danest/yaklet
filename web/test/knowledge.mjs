import assert from "node:assert/strict";
import { api, path, worker, login, post, dispose } from "./worker-fixture.mjs";

async function request(user, action, args = {}, status = 200) {
  const res = await worker.dispatchFetch(api + path + "/knowledge", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: "Bearer " + user.token,
    },
    body: JSON.stringify({ action, ...args }),
  });
  const data = await res.json();
  assert.equal(
    res.status,
    status,
    action + " " + JSON.stringify(data).slice(0, 300),
  );
  assert.match(res.headers.get("cache-control"), /no-store/);
  return data;
}

const draft = {
  path: "operations/refunds.md",
  body: "# Refunds\nAnnual renewal ERR->409",
  note: "Initial policy",
  review_days: 30,
};
try {
  const ana = await login("Ana");
  const bob = await login("Bob");
  const a = (action, args, status) => request(ana, action, args, status);
  const b = (action, args, status) => request(bob, action, args, status);
  const company = await a("list");
  assert.ok(company.manager);
  const policy = await a("save", { draft });
  assert.equal(
    (await b("search", { query: "annual ren" })).hits[0].document.id,
    policy.id,
  );
  assert.equal(
    (await a("search", { literal: true, query: "ERR->409" })).hits[0].line,
    2,
  );
  await a("save", { draft }, 409);
  await a("save", { draft: { ...draft, path: "../policy.md" } }, 400);
  const guide = await a("save", {
    draft: {
      ...draft,
      path: "guide.md",
      body: "See policy",
      sources: [policy.id],
    },
  });
  const downstream = await a("save", {
    draft: {
      ...draft,
      path: "checklist.md",
      body: "Read the guide",
      sources: [guide.id],
    },
  });
  await a("review", { id: policy.id, base: 1 });
  assert.deepEqual((await b("read", { id: guide.id })).warnings, []);
  const edit = { ...draft, id: policy.id, base: 2, body: "New policy" };
  await a("save", { draft: edit });
  await b("save", { draft: edit }, 409);
  assert.equal((await b("search", { query: "annual" })).hits.length, 0);
  assert.match((await a("read", { id: guide.id })).warnings[0], /changed/);
  assert.match(
    (await a("read", { id: downstream.id })).warnings[0],
    /Source needs review/,
  );
  await a("review", { id: guide.id, base: 1 });
  assert.deepEqual((await a("read", { id: downstream.id })).warnings, []);
  assert.deepEqual((await a("read", { id: guide.id })).warnings, []);
  await a("archive", { id: policy.id, base: 3 });
  assert.match((await b("read", { id: guide.id })).warnings[0], /no longer/);
  await a("restore", { id: policy.id, base: 4, version: 1 });
  assert.equal((await a("history", { id: policy.id })).length, 5);
  assert.equal((await a("read", { id: policy.id })).body, draft.body);
  const { user_id: agent_id } = await post(
    path + "/agents",
    { name: "Archivist", runtime: "codex" },
    ana.token,
  );
  const channel_id = ana.hello.channels.find((c) => c.name === "general").id;
  const agent = { agent_id, channel_id };
  const dm = await post(path + "/dms", { user_id: agent_id }, ana.token);
  const direct = { agent_id, channel_id: dm.id };
  await a("collections", { agent }, 403);
  await a("access", { agent_id, access: "read" });
  await a("propose", { agent, draft }, 403);
  const grants = { [ana.hello.user_id]: "manage" };
  const collection = await a("set_collection", {
    name: "Finance",
    base: 0,
    grants,
  });
  const privateDoc = await a("save", {
    collection,
    draft: { ...draft, body: "Restricted ledger", path: "ledger.md" },
  });
  const id = privateDoc.id;
  assert.equal((await b("list")).collections.length, 1);
  assert.equal((await b("search", { query: "ledger" })).hits.length, 0);
  for (const action of [
    "read",
    "history",
    "review",
    "archive",
    "list",
    "search",
  ]) {
    await b(action, { collection, id, base: 1, query: "ledger" }, 404);
  }
  await b("read", { id }, 404);
  await a("save", { draft: { ...draft, path: "leak.md", sources: [id] } }, 404);
  await a("read", { collection, id, agent: direct }, 404);
  const allow = { ...grants, [bob.hello.user_id]: "read", [agent_id]: "agent" };
  await a("set_collection", {
    collection,
    name: "Finance",
    base: 1,
    grants: allow,
  });
  assert.equal((await b("read", { collection, id })).body, "Restricted ledger");
  await b("save", { collection, draft }, 403);
  await b("review", { collection, id, base: 1 }, 403);
  await b("archive", { collection, id, base: 1 }, 403);
  await b("restore", { collection, id, base: 1, version: 1 }, 403);
  await a(
    "set_collection",
    { collection, name: "Finance", base: 1, grants },
    409,
  );
  assert.equal((await a("collections", { agent })).length, 1);
  assert.equal((await a("collections", { agent: direct })).length, 2);
  await a("search", { collection, agent, query: "ledger", literal: true }, 404);
  assert.equal(
    (
      await a("search", {
        collection,
        agent: direct,
        query: "ledger",
        literal: true,
      })
    ).hits.length,
    1,
  );
  await b("access", { agent_id, access: "read" }, 403);
  await b(
    "set_collection",
    { collection, name: "Finance", base: 2, grants: allow },
    403,
  );
  await a("read", { collection, id, agent }, 404);
  assert.equal(
    (await a("read", { collection, id, agent: direct })).body,
    "Restricted ledger",
  );
  await a("set_collection", { collection, name: "Finance", base: 2, grants });
  await a("read", { collection, id, agent: direct }, 404);
  await b("read", { collection, id }, 404);
  await a("access", { agent_id, access: "propose" });
  await a("save", { agent, draft }, 403);
  const idea = { ...draft, path: "pending.md", body: "proposed answer" };
  await a("propose", { agent: direct, draft: idea }, 403);
  const { pending_review: proposal } = await a("propose", {
    agent,
    draft: idea,
  });
  assert.equal((await b("search", { query: "proposed" })).hits.length, 0);
  await a("decide", { proposal, accept: true });
  assert.equal(
    (await a("search", { query: "proposed" })).hits[0].document.agent,
    "Archivist",
  );
  // Review must never apply a draft based on a superseded document.
  const { pending_review: stale } = await a("propose", {
    agent,
    draft: { ...draft, id: policy.id, base: 5 },
  });
  await a("review", { id: policy.id, base: 5 });
  await b("decide", { proposal: stale, accept: true }, 403);
  await a("decide", { proposal: stale, accept: true }, 409);
  await a("decide", { proposal: stale, accept: false });
  assert.equal((await a("list")).proposals.length, 0);
  // Change a full member into an invited guest in the disposable dev team.
  const room = await post(
    path + "/channels",
    { name: "visitors", private: false },
    ana.token,
  );
  await a("set_collection", {
    collection,
    name: "Finance",
    base: 3,
    grants: allow,
  });
  const removed = await worker.dispatchFetch(
    api + path + "/members/" + bob.hello.user_id,
    {
      method: "DELETE",
      headers: { Authorization: "Bearer " + ana.token },
    },
  );
  assert.equal(removed.status, 204);
  await b("list", {}, 404);
  const invite = await post(
    path + "/invites",
    { email: "bob@yaklet.test", guest: { channel_ids: [room.id] } },
    ana.token,
  );
  const accepted = await worker.dispatchFetch(
    api + "/invites/" + invite.id + "/accept",
    { method: "POST", headers: { Authorization: "Bearer " + bob.token } },
  );
  assert.ok(accepted.ok, "accept guest invite " + accepted.status);
  await b("list", {}, 403);
  await a(
    "read",
    { agent: { agent_id, channel_id: room.id }, id: policy.id },
    403,
  );
  assert.ok(!(await a("list", { collection })).grants[bob.hello.user_id]);
  await a("access", { agent_id, access: "off" });
  await a("read", { id: policy.id, agent }, 403);
  const declare = (path, body, scope = "company") =>
    a("save", { collection: scope, draft: { ...draft, path, body } });
  const first = await declare("returns.md", "Fact: window = 30 days");
  await declare("customer-policy.md", "Fact: Window = 30 DAYS");
  await declare("internal.md", "Fact: window = 90 days", collection);
  const missing = await declare(
    "required.md",
    "Needs: window\nNeeds: cancellation",
  );
  assert.deepEqual((await a("read", { id: first.id })).warnings, []);
  assert.match(
    (await a("read", { id: missing.id })).warnings[0],
    /Missing guidance for cancellation/,
  );
  const other = await declare("macros.md", "Fact: window = 14 days");
  assert.match(
    (await a("read", { id: first.id })).warnings[0],
    /Conflicting values/,
  );
  assert.equal((await a("read", { id: missing.id })).warnings.length, 2);
  await a("archive", { id: other.id, base: 1 });
  assert.deepEqual((await a("read", { id: first.id })).warnings, []);
  console.log(
    "Knowledge checks, scoped facts, gaps and automatic resolution passed",
  );
} finally {
  await dispose();
}
