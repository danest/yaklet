import { readFileSync } from "node:fs";
import { Miniflare, Response } from "miniflare";
import assert from "node:assert/strict";
import * as providers from "./native-providers.mjs";

const root = new URL("../../crates/server/build/", import.meta.url);
export const origin = "https://push.fixture.test";
export const credentials = {
  PUSH_RELAY: { type: "text", value: origin },
  VAULT_KEY: { type: "text", value: crypto.randomUUID() },
};
export const relay = new Miniflare({
  cf: false,
  enableDevRegistry: false,
  workers: [
    {
      dev: { outboundService: { type: "fetcher", handler: providers.deliver } },
      config: {
        name: "publisher",
        compatibilityDate: "2026-09-01",
        manifest: {
          mainModule: "index.js",
          modules: {
            "index.js": {
              type: "esm",
              contents: readFileSync(new URL("index.js", root), "utf8"),
            },
            "index_bg.wasm": {
              type: "wasm",
              contents: readFileSync(new URL("index_bg.wasm", root)),
            },
          },
        },
        env: {
          ...providers.credentials,
          RELAY_KEY: { type: "text", value: crypto.randomUUID() },
          RELAY_LIMIT: {
            type: "rate-limit",
            namespace: "41520",
            simple: { limit: 120, period: 60 },
          },
          PUSH_DEVICE: {
            type: "durable-object",
            worker: "publisher",
            exportName: "PushDevice",
          },
        },
        exports: { PushDevice: { type: "durable-object", storage: "sqlite" } },
      },
    },
  ],
});
export const calls = [];
export async function request(path, body) {
  return relay.dispatchFetch(origin + path, {
    method: "POST",
    body: JSON.stringify(body),
    headers: { "content-type": "application/json" },
  });
}
export async function deliver(req) {
  assert.equal(req.url, origin + "/v1/send");
  assert(!req.headers.has("authorization"));
  const payload = await req.json();
  assert.deepEqual(Object.keys(payload).sort(), ["endpoint", "event", "proof"]);
  assert.match(payload.endpoint, /^relay:[\w-]+$/);
  assert.match(payload.event, /^[0-9a-f]{64}$/);
  assert.match(payload.proof, /^[0-9a-f]{64}$/);
  calls.push(payload);
  const reply = await request("/v1/send", payload);
  return new Response(null, { status: reply.status });
}
