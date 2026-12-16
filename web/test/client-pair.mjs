// One continuous conversation across independent sessions against disposable
// Wasm, SQLite and R2. Browser geometry and native rendering are tested separately.
import assert from "node:assert/strict";
import { api, path, worker, login, post, dispose } from "./worker-fixture.mjs";

const call = (user, resource, data) =>
  post(path + "/" + resource, data, user.token);
const fetchAs = (user, resource, method = "GET") =>
  worker.dispatchFetch(api + path + "/" + resource, {
    method,
    headers: { Authorization: "Bearer " + user.token },
  });

// Listen before sending. An echo to the author alone is not delivery.
async function exchange(from, to, type, request) {
  const [received, echo] = await Promise.all([
    to.ask(type),
    from.ask(type, request),
  ]);
  assert.equal(received.channel_id, request.channel_id);
  assert.equal(received.client_id, undefined);
  if (type === "message" || type === "edited") {
    assert.equal(received.id, echo.id);
    assert.equal(received.author_id, from.hello.user_id);
    assert.equal(received.body, request.body);
    if (type === "message") assert.equal(received.parent_id, request.parent_id);
  } else {
    assert.equal(received.message_id, request.message_id);
  }
  return received;
}

try {
  const ana = await login("Ana");
  const bob = await login("Bob");
  const channel_id = ana.hello.channels.find((c) => c.name === "general").id;
  const send = (body, extra = {}) => ({
    type: "send",
    channel_id,
    body,
    client_id: crypto.randomUUID(),
    ...extra,
  });
  const question = send("@Bob can you check YS-1042?");
  const root = await exchange(ana, bob, "message", question);
  assert.ok(root.mentions.includes(bob.hello.user_id));
  assert.equal((await ana.ask("message", question)).id, root.id);
  const inbox = (user, filter) =>
    call(user, "inbox", { action: "list", filter });
  assert.deepEqual(
    (await inbox(bob, "Mentions")).map((m) => m.id),
    [root.id],
  );

  const [item] = await call(ana, "checklist", {
    action: "add",
    channel: channel_id,
    title: "Check tracking",
    assignee: bob.hello.user_id,
  });
  await call(bob, "checklist", {
    action: "check",
    channel: channel_id,
    id: item.id,
    done: true,
  });
  const [task] = await call(ana, "checklist", {
    action: "list",
    channel: channel_id,
  });
  assert.equal(task.done, 1);
  assert.equal(task.assignee, bob.hello.user_id);

  const data = { order: "YS-1042", status: "in transit" };
  const file = await call(
    bob,
    "files?channel_id=" + channel_id + "&name=tracking.json",
    data,
  );
  const reply = await exchange(
    bob,
    ana,
    "message",
    send("Carrier scan confirmed", {
      parent_id: root.id,
      file_ids: [file.id],
    }),
  );
  assert.equal(reply.files[0].id, file.id);
  assert.deepEqual(await (await fetchAs(ana, "files/" + file.id)).json(), data);
  const target = { channel_id, message_id: reply.id };
  const edited = await exchange(bob, ana, "edited", {
    ...target,
    type: "edit",
    body: "Thursday confirmed",
  });
  assert.ok(edited.edited_at_ms);
  assert.equal(edited.parent_id, root.id);
  const pin = await exchange(ana, bob, "pinned", {
    ...target,
    type: "pin",
    pinned: true,
  });
  assert.equal(pin.pinned_by, ana.hello.user_id);
  for (const [from, to] of [
    [ana, bob],
    [bob, ana],
  ]) {
    await exchange(from, to, "reactions", {
      ...target,
      type: "react",
      emoji: "✅",
      on: true,
    });
  }
  await bob.ask("saved", { type: "save", ...target, saved: true });
  assert.deepEqual(
    (await ana.ask("saved_messages", { type: "load_saved" })).messages,
    [],
  );
  const again = await login("Bob");
  assert.ok(again.hello.saved.includes(reply.id));
  const load = { type: "load_thread", channel_id, parent_id: root.id };
  const thread = await again.ask("thread", load);
  assert.equal(thread.replies.length, 1);
  const [restored] = thread.replies;
  assert.equal(restored.body, edited.body);
  assert.equal(restored.pinned_by, ana.hello.user_id);
  assert.equal(restored.files[0].id, file.id);
  assert.deepEqual(
    restored.reactions[0].user_ids.sort(),
    [ana.hello.user_id, bob.hello.user_id].sort(),
  );
  const results = await call(ana, "library", {
    kind: "Files",
    term: "tracking.json",
  });
  assert.deepEqual(
    results.map((m) => m.id),
    [reply.id],
  );

  const dm = await call(ana, "dms", { user_id: bob.hello.user_id });
  const direct = await exchange(
    ana,
    again,
    "message",
    send("Ready for review", { channel_id: dm.id }),
  );
  await exchange(
    again,
    ana,
    "message",
    send("Approved", { channel_id: dm.id }),
  );
  await exchange(ana, again, "deleted", {
    type: "delete",
    channel_id: dm.id,
    message_id: direct.id,
  });
  const history = await bob.ask("history", {
    type: "load_history",
    channel_id: dm.id,
  });
  assert.deepEqual(
    history.messages.map((m) => m.body),
    ["Approved"],
  );

  const secret = await call(ana, "channels", {
    name: "financeonly",
    private: true,
  });
  const invoice = await call(
    ana,
    "files?channel_id=" + secret.id + "&name=private.json",
    { total: 499 },
  );
  await ana.ask(
    "message",
    send("Private payment @Bob", {
      channel_id: secret.id,
      file_ids: [invoice.id],
    }),
  );
  for (const client of [bob, again]) {
    assert.equal((await fetchAs(client, "files/" + invoice.id)).status, 404);
    assert.deepEqual(
      await call(client, "library", { term: "private.json" }),
      [],
    );
    assert.ok(
      (await inbox(client, "Mentions")).every(
        (m) => m.channel_id !== secret.id,
      ),
    );
  }
  assert.equal(
    (await fetchAs(ana, "members/" + bob.hello.user_id, "DELETE")).status,
    204,
  );
  for (const client of [bob, again])
    assert.equal((await fetchAs(client, "files/" + file.id)).status, 404);
  assert.equal((await fetchAs(ana, "files/" + file.id)).status, 200);
  console.log(
    "Paired client delivery, reconnect, permissions and revocation passed",
  );
} finally {
  await dispose();
}
