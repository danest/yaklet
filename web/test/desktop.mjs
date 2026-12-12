// Opt-in. Opens a real window, so keep Yaklet in front for the read receipts.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

assert.equal(process.platform, "darwin", "The desktop check requires a macOS desktop session");
const release = process.argv.includes("--release");
const root = new URL("../../", import.meta.url);
const build = ["build", "--locked", "-p", "yaklet", "--message-format=json-render-diagnostics"];
if (release) build.push("--release");
const output = execFileSync("cargo", build, {
  cwd: root,
  encoding: "utf8",
  stdio: ["ignore", "pipe", "inherit"],
  maxBuffer: 16 * 1024 * 1024,
});
const app = output.trim().split("\n")
  .map((line) => JSON.parse(line))
  .find((item) => item.target?.name === "yaklet" && item.executable)?.executable;
assert.ok(app, "Cargo did not produce the desktop executable");
execFileSync("worker-build", ["--release"], { cwd: new URL("crates/server/", root), stdio: "inherit" });

const { worker, login, dispose } = await import("./worker-fixture.mjs");
const home = mkdtempSync(join(tmpdir(), "yaklet-desktop-"));
let child;
try {
  const server = (await worker.ready).origin;
  assert.equal(new URL(server).hostname, "127.0.0.1");
  const ana = await login("Ana");
  const bob = await login("Bob");
  const channel_id = bob.hello.channels.find((c) => c.name === "general").id;
  const send = (body) =>
    bob.ask("message", { type: "send", channel_id, body, client_id: crypto.randomUUID() });
  const folder = join(home, "Library", "Application Support", "yaklet");
  mkdirSync(folder, { recursive: true });
  const file = release ? "session.json" : "dev-sessions.json";
  writeFileSync(join(folder, file), JSON.stringify({ server, tokens: [ana.token] }), { mode: 0o600 });

  // Ana's observer never marks anything read. Only the native window does.
  const waiting = await send("Before startup");
  const restored = ana.ask("read", undefined, 20000);
  const started = performance.now();
  child = spawn(app, [], {
    env: { ...process.env, HOME: home, YAKLET_SERVER: server },
    stdio: "inherit",
    timeout: 45000,
  });
  let quitting = false;
  const exit = once(child, "exit").then(([code, signal]) => {
    assert.ok(quitting, "Yaklet closed early with " + (signal ?? code));
    assert.equal(code, 0, "Yaklet failed to quit cleanly with " + (signal ?? code));
  });
  assert.equal((await Promise.race([restored, exit])).message_id, waiting.id);
  console.log("Launch to first read receipt in ms", Math.round(performance.now() - started));
  const [read, live] = await Promise.race([
    Promise.all([ana.ask("read"), send("While running")]),
    exit,
  ]);
  assert.equal(read.channel_id, channel_id);
  assert.equal(read.message_id, live.id);

  // Request normal app shutdown, targeting only the process we started.
  quitting = true;
  execFileSync("swift", ["-e", `
    import AppKit
    guard let app = NSRunningApplication(processIdentifier: pid_t(CommandLine.arguments[1])!),
          app.executableURL?.standardizedFileURL == URL(fileURLWithPath: CommandLine.arguments[2]).standardizedFileURL,
          app.terminate() else { exit(1) }
  `, String(child.pid), app], { timeout: 15000 });
  await exit;
  console.log("Yaklet restored a session, read both messages and quit cleanly.");
} finally {
  if (child?.pid && child.exitCode === null && child.signalCode === null) {
    child.kill();
    await once(child, "exit");
  }
  rmSync(home, { recursive: true, force: true });
  await dispose();
}
