import assert from "node:assert/strict";
import { api, path, worker, login, post, dispose } from "./worker-fixture.mjs";

const name = "chatfixture";
try {
  const ana = await login("Ana");
  const { id: channel_id } = await post(path + "/channels", { name, private: false }, ana.token);
  const privateRoom = await post(path + "/channels", { name: name + "secret", private: true }, ana.token);
  const bob = await login("Bob");
  const send = (n, channel = channel_id, author = ana, more = {}) =>
    author.ask("message", {
      type: "send",
      channel_id: channel,
      body: name + " " + n,
      client_id: name + n,
      ...more,
    });
  const first = await send(0);
  assert.equal((await send(0)).id, first.id);
  for (let i = 1; i < 108; i++) {
    const m = await send(i);
    if (i % 3 === 0) await ana.ask("pinned", { type: "pin", channel_id, message_id: m.id, pinned: true });
  }
  // The newest parent has a file, a pin, a reaction and a reply. Each
  // view must return the same extras, even with unrelated messages between.
  const file = await post(
    path + "/files?channel_id=" + channel_id + "&name=fixture.json",
    { hello: "world" },
    bob.token,
  );
  const p = await send(108, channel_id, bob, { file_ids: [file.id] });
  const download = (id, user, etag, method = "GET") =>
    worker.dispatchFetch(api + path + "/files/" + id, {
      method,
      headers: { Authorization: "Bearer " + user.token, ...(etag && { "If-None-Match": etag }) },
    });
  const original = await download(file.id, ana);
  assert.equal(original.status, 200);
  assert.deepEqual(await original.json(), { hello: "world" });
  assert.match(original.headers.get("cache-control"), /private, no-cache/);
  const tag = original.headers.get("etag");
  assert.ok(tag);
  assert.equal((await download(file.id, ana, tag)).status, 304);
  assert.equal((await download(file.id, ana, `"old", W/${tag}`, "HEAD")).status, 304);
  const head = await download(file.id, ana, null, "HEAD");
  assert.equal(head.status, 200);
  assert.equal(head.headers.get("etag"), tag);
  assert.equal(head.headers.get("content-length"), String(Buffer.byteLength(JSON.stringify({ hello: "world" }))));
  assert.equal(await head.text(), "");
  await ana.ask("pinned", { type: "pin", channel_id, message_id: p.id, pinned: true });
  await ana.ask("reactions", { type: "react", channel_id, message_id: p.id, emoji: "🎉", on: true });
  const reply = await send(109, channel_id, ana, { parent_id: p.id, body: name + " @Bob" });
  const privateFile = await post(
    path + "/files?channel_id=" + privateRoom.id + "&name=private.json",
    { room: "private" },
    ana.token,
  );
  await send(110, privateRoom.id, ana, { file_ids: [privateFile.id] });
  const personal = await download(privateFile.id, ana);
  assert.equal(personal.status, 200);
  const privateTag = personal.headers.get("etag");
  assert.ok(privateTag);
  await personal.arrayBuffer();
  for (const method of ["GET", "HEAD"]) {
    const refusal = await download(privateFile.id, bob, privateTag, method);
    assert.equal(refusal.status, 404);
    assert.equal(refusal.headers.get("etag"), null);
    assert.match(refusal.headers.get("cache-control"), /no-store/);
  }
  const timings = {};
  for (let i = 0; i < 15; i++) {
    for (const [type, command] of Object.entries({
      pins: { type: "load_pins", channel_id },
      search_results: { type: "search", query: name },
      history: { type: "load_history", channel_id },
      thread: { type: "load_thread", channel_id, parent_id: p.id },
    })) {
      const start = performance.now();
      const result = await bob.ask(type, command);
      (timings[type] ??= []).push(performance.now() - start);
      const list = result.messages ?? [result.parent, ...result.replies];
      assert.ok(list.every((m) => m.channel_id === channel_id));
      assert.ok(list.every((m) => m.author_id === bob.hello.user_id || m.client_id === undefined));
      const parent = list.find((m) => m.id === p.id);
      assert.equal(parent.client_id, name + "108");
      assert.equal(parent.files[0].id, file.id);
      assert.equal(parent.replies.count, 1);
      assert.equal(parent.reactions[0].emoji, "🎉");
      assert.equal(parent.pinned_by, ana.hello.user_id);
      if (type === "pins") assert.equal(list.length, 36);
      if (type === "history") {
        assert.equal(list.length, 100);
        assert.ok(result.more);
        assert.ok(list.every((m, j) => !j || m.id > list[j - 1].id));
      }
      if (type === "search_results") {
        assert.equal(list.length, 30);
        assert.ok(result.more);
        assert.ok(list.every((m, j) => !j || m.id < list[j - 1].id));
      }
      if (type === "thread" || type === "search_results")
        assert.ok(list.find((m) => m.id === reply.id).mentions.includes(bob.hello.user_id));
    }
  }
  // The same search for an authorized member spans both rooms.
  const both = await ana.ask("search_results", { type: "search", query: name });
  assert.equal(both.messages[0].channel_id, privateRoom.id);
  assert.equal(both.messages.find((m) => m.id === p.id).files[0].id, file.id);
  const again = await login("Bob");
  assert.ok(again.hello.unread.some((r) => r.channel_id === channel_id && r.mentions === 1));
  assert.ok(!again.hello.channels.some((c) => c.id === privateRoom.id));
  assert.ok(!again.hello.unread.some((r) => r.channel_id === privateRoom.id));
  const read = await bob.ask("read", { type: "read", channel_id, message_id: reply.id });
  assert.equal(read.unread, undefined);
  const after = await login("Bob");
  assert.ok(!after.hello.unread?.some((r) => r.channel_id === channel_id));
  // A thread can contain more rows than SQLite permits as bindings.
  for (let i = 0; i < 105; i++) await send(111 + i, channel_id, ana, { parent_id: p.id });
  const thread = await bob.ask("thread", { type: "load_thread", channel_id, parent_id: p.id });
  assert.equal(thread.parent.replies.count, 106);
  assert.equal(thread.replies.length, 106);
  assert.ok(thread.replies.every((m) => m.parent_id === p.id));
  // A frame above the input budget is rejected before JSON parsing.
  const closed = new Promise((resolve, reject) => {
    const timeout = setTimeout(() => reject(Error("Oversized frame did not close the socket")), 5000);
    after.socket.addEventListener("close", (event) => {
      clearTimeout(timeout);
      resolve(event.code);
    });
  });
  after.socket.send(" ".repeat(512 * 1024 + 1));
  assert.equal(await closed, 1009);
  console.log(
    "Chat checks passed. Median milliseconds over 15 requests",
    Object.fromEntries(Object.entries(timings).map(([k, v]) => [k, v.sort((a, b) => a - b)[7].toFixed(2)])),
  );
} finally {
  await dispose();
}
