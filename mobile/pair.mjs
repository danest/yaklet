// Two disposable local emulators. See README.md for installation and accounts.
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { execFileSync, spawn } from "node:child_process";
import { readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";

const [first, second] = process.argv.slice(2);
assert(
  first && second && first !== second,
  "Pass two distinct simulator UDIDs or emulator-N serials",
);
const cleanup = [];
const run = (cmd, args, input) =>
  execFileSync(cmd, args, {
    input,
    encoding: "utf8",
    timeout: 30000,
    stdio: "pipe",
  }).trim();

function device(id, user) {
  let put,
    get,
    check = () => {};
  if (/^emulator-\d+$/.test(id)) {
    const pkg = "chat.yaklet.mobile.debug";
    const adb = (...args) => run("adb", ["-s", id, ...args]);
    const sandbox = ["-s", id, "shell", "run-as", pkg];
    adb("shell", "run-as", pkg, "mkdir", "-p", "files");
    adb(
      "shell",
      "run-as",
      pkg,
      "rm",
      "-f",
      "files/request.json",
      "files/result.json",
    );
    const runner = spawn("adb", [
      "-s",
      id,
      "shell",
      "am",
      "instrument",
      "-w",
      "-r",
      "-e",
      "class",
      "chat.yaklet.mobile.ConversationTest#pair",
      "-e",
      "pair",
      "true",
      "-e",
      "user",
      user,
      pkg + ".test/androidx.test.runner.AndroidJUnitRunner",
    ]);
    let log = "";
    for (const stream of [runner.stdout, runner.stderr])
      stream.on("data", (b) => (log += b));
    const done = new Promise((resolve) => runner.on("close", resolve));
    check = () => assert.equal(runner.exitCode, null, log);
    put = (body) =>
      run(
        "adb",
        [
          ...sandbox,
          "sh",
          "-c",
          "'rm -f files/result.json && cat > files/input.tmp && mv files/input.tmp files/request.json'",
        ],
        body,
      );
    get = () => adb("exec-out", "run-as", pkg, "cat", "files/result.json");
    cleanup.push(async () => {
      if (runner.exitCode === null) put('{"op":"finish"}');
      const timer = setTimeout(() => runner.kill(), 30000);
      const code = await done;
      clearTimeout(timer);
      assert.equal(code, 0, log);
      assert.match(log, /OK \(1 test\)/, log);
    });
  } else {
    assert.match(id, /^[a-f\d-]{36}$/i);
    const sim = (...args) =>
      process.env.SIMCTL
        ? run(process.env.SIMCTL, args)
        : run("xcrun", ["simctl", ...args]);
    const dir =
      sim("get_app_container", id, "chat.yaklet.Yaklet.debug", "data") +
      "/Documents/";
    put = (body) => {
      rmSync(dir + "result.json", { force: true });
      writeFileSync(dir + "input.tmp", body);
      renameSync(dir + "input.tmp", dir + "request.json");
    };
    get = () => readFileSync(dir + "result.json", "utf8");
  }
  return async (op, value = "", extra = {}) => {
    check();
    put(JSON.stringify({ op, value, extra }));
    const until = Date.now() + 60000;
    while (Date.now() < until) {
      await sleep(175);
      check();
      let result;
      try {
        result = JSON.parse(get());
      } catch {
        continue;
      }
      assert(
        result.ok && result.ready,
        id + " " + op + " " + JSON.stringify(result),
      );
      assert.equal(
        result.name,
        user,
        "Use a clean simulator or sign out first",
      );
      return result;
    }
    throw Error(
      id + " timed out during " + op + " — check fixture installation",
    );
  };
}

async function start(id, user) {
  const cmd = device(id, user);
  if (!id.startsWith("emulator-")) await cmd("login", user);
  assert.equal((await cmd("room", "general")).room, "general");
  return cmd;
}
async function exchange(from, to, body, author) {
  const sent = await from("send", body);
  assert(sent.id > 0 && sent.count === 1);
  const seen = await to("observe", body);
  assert.equal(seen.author, author);
  assert.equal(seen.id, sent.id);
  assert.equal(seen.count, 1);
  console.log(author, body, seen.id);
  return sent.id;
}
async function expectState(cmd, body, matches) {
  for (let i = 0; i < 20; i++) {
    const m = await cmd("status", body);
    if (matches(m)) return;
    await sleep(150);
  }
  assert.fail("Did not see expected change for " + body);
}

try {
  const ana = await start(first, "Ana");
  const bob = await start(second, "Bob");
  const ticket = "QA-" + randomUUID().slice(0, 8);
  const parent = ticket + " · Can you check the delivery date?";
  const reply = ticket + " · Checking now.";
  const edited = ticket + " · Confirmed for Thursday.";
  await exchange(ana, bob, parent, "Ana");
  for (const device of [ana, bob]) await device("thread", parent);
  const id = await exchange(bob, ana, reply, "Bob");
  await bob("edit", reply, { body: edited });
  assert.equal((await ana("observe", edited)).id, id);
  await ana("react", edited, { emoji: "✅", on: true });
  await ana("pin", edited, { pinned: true });
  await ana("save", edited, { saved: true });
  const shared = (m) =>
    m.id === id && m.count === 1 && m.pinned && m.reactions.includes("✅");
  await expectState(bob, edited, (m) => shared(m) && !m.saved);
  await ana("reconnect");
  await expectState(ana, edited, (m) => shared(m) && m.saved);
  await bob("reconnect");
  await expectState(bob, edited, (m) => shared(m) && !m.saved);
  console.log("Edit, reaction, pin, private save and reconnect passed");
  await ana("save", edited, { saved: false });
  await ana("pin", edited, { pinned: false });
  await expectState(bob, edited, (m) => m.id === id && !m.pinned);
  await bob("delete", edited);
  await expectState(ana, edited, (m) => m.count === 0);
  for (const device of [bob, ana]) await device("back");
  await ana("delete", parent);
  await expectState(bob, parent, (m) => m.count === 0);
  assert.equal((await ana("dm", "Bob")).room, "Bob");
  assert.equal((await bob("dm", "Ana")).room, "Ana");
  const dm = ticket + " · Can we close this?";
  const answer = ticket + " · Yes, thank you.";
  await exchange(ana, bob, dm, "Ana");
  await exchange(bob, ana, answer, "Bob");
  await ana("delete", dm);
  await bob("delete", answer);
  await expectState(bob, dm, (m) => m.count === 0);
  await expectState(ana, answer, (m) => m.count === 0);
  console.log("Two-way DMs and deletion passed");
  if (process.env.YAKLET_PHONE_TEST === "1") {
    const url = "http://localhost:3001/__test_stats/";
    const reset = await fetch(url, { method: "POST" });
    assert.equal(reset.status, 204, "Start the phone media test server first");
    try {
      for (const cmd of [ana, bob])
        await cmd("tool", "?desktop=call&room=ROOM");
      let stats = {};
      for (let i = 0; i < 90; i++) {
        await sleep(1000);
        stats = await (await fetch(url)).json();
        if (["ios", "android"].every((os) => stats[os]?.passed)) break;
      }
      console.log("Inbound WebRTC statistics", stats);
      for (const os of ["ios", "android"])
        assert(stats[os]?.passed, os + " did not receive both media tracks");
      await sleep(12000);
    } finally {
      for (const cmd of [ana, bob]) await cmd("close");
    }
  }
} finally {
  for (const result of await Promise.allSettled(cleanup.map((f) => f())))
    if (result.status === "rejected") {
      console.error(result.reason);
      process.exitCode = 1;
    }
}
