import test from "node:test";
import assert from "node:assert/strict";
import { parseEnv } from "node:util";
import { readFileSync } from "node:fs";
import { publisher } from "./publisher.mjs";

const template = parseEnv(
  readFileSync(new URL("publisher.env.example", import.meta.url), "utf8"),
);
const settings = {
  YAKLET_TEMPLATE_REPO: "https://github.com/fixture/chat",
  YAKLET_RELAY_ORIGIN: "https://push.fixture.org",
};

test("preview ignores ambient settings and omits the button", () => {
  for (const env of [{}, template, settings]) {
    assert.deepEqual(publisher(env, true), {
      relay: "https://relay.fixture.test",
      button: null,
    });
  }
});
test("release rejects either unfilled setting independently", () => {
  assert.throws(
    () =>
      publisher({
        ...settings,
        YAKLET_TEMPLATE_REPO: template.YAKLET_TEMPLATE_REPO,
      }),
    /YAKLET_TEMPLATE_REPO/,
  );
  for (const relay of [
    template.YAKLET_RELAY_ORIGIN,
    "https://relay.fixture.test",
    "https://example.org",
    "http://push.fixture.org",
    "https://push.fixture.org/path",
    "https://push.fixture.org?token=x",
    "https://user@push.fixture.org",
  ]) {
    assert.throws(
      () => publisher({ ...settings, YAKLET_RELAY_ORIGIN: relay }),
      /YAKLET_RELAY_ORIGIN/,
    );
  }
});
test("release points the button and relay at their separate destinations", () => {
  const { relay, button } = publisher(settings);
  assert.equal(relay, settings.YAKLET_RELAY_ORIGIN);
  assert(
    button.endsWith(
      "(https://deploy.workers.cloudflare.com/?url=" +
        settings.YAKLET_TEMPLATE_REPO +
        ")",
    ),
  );
});
