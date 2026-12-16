import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { check } from "./release.mjs";

const common = {
  YAKLET_VERSION: "1.0.0",
  YAKLET_BUILD: "5",
  YAKLET_PRIVACY_URL: "https://publisher.org/privacy",
  YAKLET_DELETE_URL: "https://publisher.org/delete",
};
test("iOS preflight requires a team, version and valid build number", () => {
  const ios = { ...common, YAKLET_TEAM_ID: "ABCDE12345" };
  assert.deepEqual(check("ios", ios), []);
  assert.deepEqual(
    check("ios", { ...common, YAKLET_VERSION: "0.1", YAKLET_BUILD: "0" }),
    ["YAKLET_VERSION", "YAKLET_BUILD", "YAKLET_TEAM_ID"],
  );
  assert.ok(
    check("ios", { ...ios, YAKLET_BUILD: "2100000001" }).includes(
      "YAKLET_BUILD",
    ),
  );
  assert.ok(check("unknown", {}).length);
});
test("publisher links must be separate HTTPS destinations without credentials or placeholders", () => {
  for (const url of [
    "http://publisher.org",
    "https://user:pass@publisher.org",
    "https://publisher.org/?token=x",
    "https://localhost",
    "https://127.1",
    "https://docs.example.com",
    "https://publisher.org/./privacy",
  ]) {
    assert.ok(
      check("ios", { ...common, YAKLET_DELETE_URL: url }).includes(
        "YAKLET_DELETE_URL",
      ),
      url,
    );
  }
});
test("Android requires an upload key and the matching public Firebase client", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "yaklet-release-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, "client.json");
  const env = {
    ...common,
    YAKLET_KEYSTORE: join(dir, "fixture.jks"),
    YAKLET_STORE_PASSWORD: "fixture",
    YAKLET_KEY_PASSWORD: "fixture",
    YAKLET_KEY_ALIAS: "upload",
    YAKLET_FIREBASE_CLIENT: file,
  };
  writeFileSync(env.YAKLET_KEYSTORE, "placeholder");
  const client = {
    project_info: { project_id: "fixture", project_number: "1" },
    client: [
      {
        client_info: {
          android_client_info: { package_name: "chat.yaklet.mobile" },
          mobilesdk_app_id: "fixture",
        },
        api_key: [{ current_key: "fixture" }],
      },
    ],
  };
  writeFileSync(file, JSON.stringify(client));
  assert.deepEqual(check("android", env), []);
  assert.deepEqual(
    check("android", {
      ...env,
      YAKLET_KEY_ALIAS: "androiddebugkey",
      YAKLET_KEYSTORE: dir,
    }),
    ["YAKLET_KEYSTORE", "YAKLET_KEY_ALIAS"],
  );
  for (const bad of [
    "{",
    JSON.stringify({ ...client, private_key: "fixture" }),
    JSON.stringify(client).replace(
      "chat.yaklet.mobile",
      "chat.yaklet.mobile.debug",
    ),
  ]) {
    writeFileSync(file, bad);
    assert.deepEqual(check("android", env), ["YAKLET_FIREBASE_CLIENT"]);
  }
});

test("the shared app pins one canonical HTTPS relay origin", () => {
  const ios = { ...common, YAKLET_TEAM_ID: "ABCDE12345" };
  for (const value of [
    "http://push.publisher.org",
    "https://push.publisher.org/path",
    "https://push.publisher.org/",
  ]) {
    assert.deepEqual(check("ios", { ...ios, YAKLET_RELAY_ORIGIN: value }), [
      "YAKLET_RELAY_ORIGIN",
    ]);
  }
  assert.deepEqual(
    check("ios", { ...ios, YAKLET_RELAY_ORIGIN: "https://push.publisher.org" }),
    [],
  );
});
