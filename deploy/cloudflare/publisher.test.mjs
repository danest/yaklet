import test from "node:test";
import assert from "node:assert/strict";
import { parseEnv } from "node:util";
import { readFileSync } from "node:fs";
import { publisher } from "./publisher.mjs";

const template = parseEnv(
  readFileSync(new URL("publisher.env.example", import.meta.url), "utf8"),
);
const settings = { YAKLET_RELAY_ORIGIN: "https://push.fixture.org" };

test("preview ignores ambient settings and omits the button", () => {
  for (const env of [{}, template, settings]) {
    assert.deepEqual(publisher(env, true), {
      relay: "https://relay.fixture.test",
      button: null,
    });
  }
});
test("release rejects placeholder or unsafe relay URLs", () => {
  for (const relay of [
    "",
    template.YAKLET_RELAY_ORIGIN,
    "https://relay.fixture.test",
    "https://example.org",
    "http://push.fixture.org",
    "https://push.fixture.org/path",
    "https://push.fixture.org?token=x",
    "https://user@push.fixture.org",
  ]) {
    assert.throws(
      () => publisher({ YAKLET_RELAY_ORIGIN: relay }),
      /YAKLET_RELAY_ORIGIN/,
    );
  }
});
test("the README and the installer use the same isolated subdirectory with or without push", () => {
  const { relay, button } = publisher({});
  assert.equal(relay, null);
  assert(
    button.endsWith(
      "?url=https://github.com/danest/yaklet/tree/main/deploy/cloudflare/installer)",
    ),
  );
  assert(
    readFileSync(new URL("../../README.md", import.meta.url), "utf8").includes(
      button,
    ),
  );
  assert.deepEqual(publisher(settings), {
    button,
    relay: settings.YAKLET_RELAY_ORIGIN,
  });
});
