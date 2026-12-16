import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  Miniflare,
  Log,
  LogLevel,
  Response as WorkerResponse,
} from "miniflare";

// Exercise the actual Wasm and SQLite queries with fresh, disposable state.
// No connection to a development workspace, deployed Worker or remote storage.
const root = new URL("../../crates/server/build/", import.meta.url);
const classes = ["Directory", "Workspace", "Hub"];
export const actions = { status: 204, calls: [] };
export const gateway = { version: "1", status: 204, calls: [] };
export const orders = { status: "processing", calls: 0 };
export const pushes=[];
const pushKeys=process.env.YAKLET_TEST_PUSH==="1"?await crypto.subtle.generateKey({name:"ECDSA",namedCurve:"P-256"},true,["sign","verify"]):null;
const mobilePush = process.env.YAKLET_TEST_NATIVE_PUSH === "1"
  ? await import("./native-providers.mjs")
  : process.env.YAKLET_TEST_RELAY === "1" ? await import("./relay-fixture.mjs") : null;
const testConnectors = process.env.YAKLET_TEST_CONNECTORS === "1";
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
      dev: testConnectors || pushKeys || mobilePush
        ? {
            outboundService: {
              type: "fetcher",
              async handler(req) {
                if (mobilePush) return mobilePush.deliver(req);
                if(pushKeys){
                  assert.equal(new URL(req.url).origin,"https://fcm.googleapis.com");
                  const jwt=req.headers.get("authorization").split("t=")[1].split(",")[0].split(".");
                  assert.equal(await crypto.subtle.verify({name:"ECDSA",hash:"SHA-256"},pushKeys.publicKey,Buffer.from(jwt[2],"base64url"),Buffer.from(jwt.slice(0,2).join("."))),true);
                  assert.equal(JSON.parse(Buffer.from(jwt[1],"base64url")).aud,"https://fcm.googleapis.com");
                  assert.equal(await req.text(),"");
                  pushes.push(req.url);
                  return new WorkerResponse(null,{status:req.url.endsWith("expired")?410:201});
                }
                if (req.url === "https://flows.example.test/v1") {
                  assert.equal(
                    req.headers.get("Authorization"),
                    "Bearer workflow_fixture_token",
                  );
                  const data = await req.json();
                  if (data.operation === "lookup")
                    return WorkerResponse.json({
                      id: data.record,
                      title: "Acme",
                      status: "Active",
                      version: gateway.version,
                      secret: "internal",
                    });
                  gateway.calls.push({
                    data,
                    key: req.headers.get("Idempotency-Key"),
                  });
                  return new WorkerResponse(null, {
                    status: gateway.status,
                    headers: { Location: "https://elsewhere.example.test/" },
                  });
                }
                if (req.url === "https://actions.example.test/v1") {
                  if (
                    req.method !== "POST" ||
                    req.headers.get("Authorization") !==
                      "Bearer action_test_fixture_only"
                  )
                    return new WorkerResponse(null, { status: 401 });
                  actions.calls.push({
                    key: req.headers.get("Idempotency-Key"),
                    body: await req.json(),
                  });
                  return new WorkerResponse(
                    actions.status === 204 ? null : "private failure",
                    {
                      status: actions.status,
                      headers: { Location: "https://other.example.test/" },
                    },
                  );
                }
                orders.calls++;
                if (
                  req.method !== "GET" ||
                  req.headers.get("Authorization") !==
                    "Bearer order_test_fixture_only" ||
                  req.url !== "https://orders.example.test/v1/orders/YS-1042"
                )
                  return new WorkerResponse(null, { status: 401 });
                if (orders.status === "redirect")
                  return new WorkerResponse(null, {
                    status: 302,
                    headers: { Location: "https://other.example.test/" },
                  });
                if (orders.status === "huge")
                  return new WorkerResponse("x".repeat(32769));
                if (orders.status === "offline")
                  return new WorkerResponse("private upstream error", {
                    status: 503,
                  });
                return WorkerResponse.json({
                  id: "YS-1042",
                  customer_id: "cus_M",
                  status: orders.status,
                  carrier: "Example Courier",
                  notes: "private upstream note",
                  amount: 8900,
                });
              },
            },
          }
        : undefined,
      config: {
        name: "yaklet",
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
          ...mobilePush?.credentials,
          ...(testConnectors
            ? {
                WORKFLOW_WEBHOOK_SECRET: {
                  type: "text",
                  value: "flow_local_fixture_only",
                },
                WORKFLOW_WORKSPACE: { type: "text", value: "dev-team" },
                WORKFLOW_URL: {
                  type: "text",
                  value: "https://flows.example.test/v1",
                },
                WORKFLOW_TOKEN: {
                  type: "text",
                  value: "workflow_fixture_token",
                },
                WORKFLOW_CATALOG: {
                  type: "text",
                  value: JSON.stringify([
                    {
                      id: "sales",
                      name: "Sales",
                      button: "Follow up",
                      scope: "company",
                      example: "",
                    },
                    {
                      id: "billing",
                      name: "Finance",
                      button: "Draft reminder",
                      scope: "support_billing",
                      example: "",
                    },
                  ]),
                },
                SUPPORT_ACTIONS_URL: {
                  type: "text",
                  value: "https://actions.example.test/v1",
                },
                SUPPORT_ACTIONS_TOKEN: {
                  type: "text",
                  value: "action_test_fixture_only",
                },
                ORDERS_BASE_URL: {
                  type: "text",
                  value: "https://orders.example.test/v1/orders",
                },
                ORDERS_TOKEN: {
                  type: "text",
                  value: "order_test_fixture_only",
                },
                SUPPORT_WORKSPACE: { type: "text", value: "dev-team" },
                TICKETS_WEBHOOK_SECRET: {
                  type: "text",
                  value: "local_ticket_secret",
                },
                STRIPE_WEBHOOK_SECRET: {
                  type: "text",
                  value: "whsec_local_fixture_only",
                },
              }
            : {}),
          ...(pushKeys?{PUSH_JWK:{type:"text",value:JSON.stringify(await crypto.subtle.exportKey("jwk",pushKeys.privateKey))},PUSH_CONTACT:{type:"text",value:"mailto:test@example.test"}}:{}),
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
        exports: Object.fromEntries(
          classes.map((name) => [
            name,
            { type: "durable-object", storage: "sqlite" },
          ]),
        ),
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
    headers: {
      "Content-Type": "application/json",
      ...(token ? { Authorization: "Bearer " + token } : {}),
    },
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
