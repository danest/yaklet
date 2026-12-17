// Exercise the exact Wrangler dry-run modules with a fresh local account.
import { Miniflare } from "miniflare";
import { readFileSync, readdirSync } from "node:fs";
import { toJSON } from "seroval";
import assert from "node:assert/strict";
const root = new URL("../../target/", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");
const installer = process.argv.includes("--installer");
const folder = installer
  ? "../deploy/cloudflare/installer"
  : "cloudflare-template";
const cfg = JSON.parse(read(folder + "/wrangler.jsonc"));
if (installer) {
  const { button } = await import("../../deploy/cloudflare/publisher.mjs");
  assert(read(folder + "/README.md").includes(button));
  assert(!cfg.vars.PUSH_RELAY?.endsWith(".test"));
  assert(!cfg.vars.DEV_TOOLS);
  for (const key of ["VAULT_KEY", "SETUP_TOKEN"]) {
    assert(!Object.hasOwn(cfg.vars, key));
    assert.match(
      read(folder + "/.dev.vars.example"),
      new RegExp("^" + key + "= *#", "m"),
    );
  }
}
const entry = read("template-dry/entry.js");
const wasm = readdirSync(new URL("template-dry/", root)).find(
  (x) => x.endsWith(".wasm") && entry.includes(x),
);
assert(wasm, "No matching Worker Wasm module in dry-run output");
const secret = crypto.randomUUID();
const exports = { YakletApi: { type: "worker" } };
const env = { FILES: { type: "r2", name: "files" } };
for (const [key, value] of Object.entries({
  ...cfg.vars,
  VAULT_KEY: crypto.randomUUID(),
  SETUP_TOKEN: secret,
})) {
  env[key] = { type: "text", value };
}
for (const { name, class_name } of cfg.durable_objects.bindings) {
  exports[class_name] = { type: "durable-object", storage: "sqlite" };
  env[name] = {
    type: "durable-object",
    worker: cfg.name,
    exportName: class_name,
  };
}
const worker = new Miniflare({
  cf: false,
  enableDevRegistry: false,
  workers: [
    {
      config: {
        name: cfg.name,
        compatibilityDate: cfg.compatibility_date,
        compatibilityFlags: cfg.compatibility_flags,
        manifest: {
          mainModule: "entry.js",
          modules: {
            "entry.js": { type: "esm", contents: entry },
            [wasm]: {
              type: "wasm",
              contents: readFileSync(new URL("template-dry/" + wasm, root)),
            },
          },
        },
        env,
        exports,
      },
    },
  ],
});
const host = "https://chat.fixture.test";
const send = (route, options = {}) =>
  worker.dispatchFetch(host + route, { redirect: "manual", ...options });
async function call(name, data, cookie = "") {
  const id = entry.match(
    new RegExp('id: "([a-f0-9]+)",\\s+name: "' + name + '"'),
  )[1];
  return send("/_serverFn/" + id, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "x-tsr-serverfn": "true",
      origin: host,
      cookie,
    },
    body: JSON.stringify(toJSON({ data })),
  });
}
try {
  assert.deepEqual(await (await send("/.well-known/yaklet.json")).json(), {
    yaklet: 1,
  });
  const first = await send("/signin", { headers: { accept: "text/html" } });
  const html = await first.text();
  assert.equal(first.status, 200);
  assert(html.includes("Setup token from Cloudflare"));
  assert(!html.includes(secret));
  const email = "owner@business.test";
  const wrong = await call("setUpServer", {
    email,
    token: "wrong-token-for-testing",
  });
  assert(!wrong.headers.has("set-cookie"));
  const signup = await call("setUpServer", { email, token: secret });
  assert.equal(signup.status, 200);
  const cookie = signup.headers.get("set-cookie")?.split(";")[0];
  assert(cookie?.startsWith("yaklet_session="));
  const create = await call("createWorkspace", { name: "New company" }, cookie);
  assert.equal(create.status, 200);
  const own = await call("makeOwnLink", {}, cookie);
  const link = (await own.text()).match(/yaklet-sign-in:[a-f0-9]{48}/)?.[0];
  assert(link, "Expected a one-time link for the second device");
  const redeem = () =>
    send("/mobile/v1/auth/link", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ link }),
    });
  const signed = await redeem();
  assert.equal(signed.status, 200);
  const { token } = await signed.json();
  assert(token && token !== cookie.split("=")[1]);
  assert(!(await redeem()).ok);
  const headers = { Authorization: "Bearer " + token };
  const me = await send("/mobile/v1/me", { headers });
  assert.equal(me.status, 200);
  const user = await me.json();
  assert.equal(user.workspaces[0].name, "New company");
  const id = user.workspaces[0].id;
  assert.equal((await send("/info")).status, 200);
  assert.equal((await send("/me", { headers })).status, 200);
  assert.equal((await send("/me", { headers: { cookie } })).status, 401);
  const desktop = await send("/workspaces/" + id + "/ws", {
    headers: { ...headers, Upgrade: "websocket" },
  });
  assert.equal(desktop.status, 101);
  desktop.webSocket.accept();
  desktop.webSocket.close(1000, "verified");
  const socket = await send("/mobile/v1/workspaces/" + id + "/ws", {
    headers: { ...headers, Upgrade: "websocket" },
  });
  assert.equal(socket.status, 101);
  socket.webSocket.accept();
  socket.webSocket.close(1000, "verified");
  const relay = await send("/mobile/v1/workspaces/" + id + "/push", {
    method: "POST",
    headers: { ...headers, "content-type": "application/json" },
    body: JSON.stringify({ action: "relay" }),
  });
  if (cfg.vars.PUSH_RELAY) {
    assert.equal(relay.status, 200);
    assert.equal((await relay.json()).origin, cfg.vars.PUSH_RELAY);
  } else {
    assert.equal(relay.status, 503);
    assert.match((await relay.json()).error, /not configured/);
  }
  assert.equal((await send("/mobile/v1/me")).status, 401);
  assert.equal(
    (await send("/mobile/v1/dev/sign-in", { method: "POST" })).status,
    404,
  );
  const after = await send("/signin", { headers: { accept: "text/html" } });
  assert(!(await after.text()).includes("Setup token from Cloudflare"));
  console.log(
    "One-Worker install passed discovery, SSR, setup token, creation, mobile sign-in, relay configuration and access checks",
  );
} finally {
  await worker.dispose();
}
