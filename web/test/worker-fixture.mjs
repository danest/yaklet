import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { Miniflare, Log, LogLevel } from "miniflare";

// Exercise the actual Wasm and SQLite queries with fresh, disposable state.
// No connection to a development workspace, deployed Worker or remote storage.
const root = new URL("../../crates/server/build/", import.meta.url);
const classes = ["Directory", "Workspace", "Hub"];
const worker = new Miniflare({
  cf: false,
  log: new Log(LogLevel.WARN),
  logRequests: false,
  // Development mode traces every socket frame. Keep diagnostics only.
  handleStructuredLogs({ level, message }) {
    if (!message.startsWith("socket ")) console.error(level, message);
  },
  enableDevRegistry: false,
  workers: [
    {
      config: {
        name: "yaklet",
        compatibilityDate: "2026-09-01",
        manifest: {
          mainModule: "index.js",
          modules: {
            "index.js": { type: "esm", contents: readFileSync(new URL("index.js", root), "utf8") },
            "index_bg.wasm": { type: "wasm", contents: readFileSync(new URL("index_bg.wasm", root)) },
          },
        },
        env: {
          ...(process.env.YAKLET_TEST_CONNECTORS === "1" ? {
            SUPPORT_WORKSPACE: { type: "text", value: "dev-team" },
            STRIPE_WEBHOOK_SECRET: { type: "text", value: "whsec_local_fixture_only" },
          } : {}),
          DEV_TOOLS: { type: "text", value: "true" },
          HOSTED: { type: "text", value: "true" },
          FILES: { type: "r2", name: "files" },
          ...Object.fromEntries(
            classes.map((exportName) => [
              exportName.toUpperCase(),
              { type: "durable-object", worker: "yaklet", exportName },
            ]),
          ),
        },
        exports: Object.fromEntries(classes.map((name) => [name, { type: "durable-object", storage: "sqlite" }])),
      },
    },
  ],
});
const api = "http://localhost";
const path = "/workspaces/dev-team";
const sockets = [];
async function post(route, body, token) {
  const res = await worker.dispatchFetch(api + route, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...(token ? { Authorization: "Bearer " + token } : {}) },
    body: JSON.stringify(body),
  });
  assert.ok(res.ok, route + " " + res.status);
  assert.match(res.headers.get("cache-control"), /no-store/);
  return res.json();
}
async function login(person) {
  const { token } = await post("/dev/sign-in", { name: person });
  const response = await worker.dispatchFetch(api + path + "/ws", {
    headers: { Upgrade: "websocket", Authorization: "Bearer " + token },
  });
  assert.equal(response.status, 101);
  const socket = response.webSocket;
  sockets.push(socket);
  function ask(type, data, timeout = 5000) {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        socket.removeEventListener("message", receive);
        reject(Error("Timeout waiting for " + type));
      }, timeout).unref();
      const receive = (e) => {
        const msg = JSON.parse(e.data);
        if (msg.type === type || msg.type === "error") {
          socket.removeEventListener("message", receive);
          clearTimeout(timer);
          if (msg.type === "error") reject(Error(msg.message));
          else resolve(msg);
        }
      };
      socket.addEventListener("message", receive);
      if (data) socket.send(JSON.stringify(data));
      else if (type === "hello") socket.accept();
    });
  }
  const hello = await ask("hello");
  return { hello, token, ask, socket };
}

async function dispose() {
  for (const socket of sockets) socket.close();
  await worker.dispose();
}

export { api, path, worker, login, post, dispose };
