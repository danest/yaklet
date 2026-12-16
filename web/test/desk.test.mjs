// Render the real ticket list at the server's page limit. To inspect layouts
// after npm run build, set YAKLET_DESK_PREVIEW to a local HTML output path.
import assert from "node:assert/strict";
import { after, test } from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { globSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "vite";

const vite = await createServer({
  configFile: false,
  resolve: { tsconfigPaths: true },
  server: { middlewareMode: true, watch: null, hmr: false, ws: false },
});
after(() => vite.close());
const { Tickets } = await vite.ssrLoadModule(
  "/src/components/support/Tickets.tsx",
);

function queue(count, long = false) {
  const customers = [
    "Aleksandra Wiśniewska-Kowalczyk",
    "王秀英",
    "J",
    "نور الهدى",
    null,
  ].map((name, i) => ({ name, id: "cus_" + i, email: null }));
  const tickets = Array.from({ length: count }, (_, i) => ({
    source: "simulation",
    created_ms: 1787800000000,
    version: 1,
    changes: [],
    status: ["open", "waiting", "resolved"][i % 3],
    ticket: {
      id: "T-" + (410 + i),
      subject:
        long && !i
          ? "Wrong delivery address for the replacement shipment to the European distribution center"
          : [
              "Missing parcel",
              "Change delivery address",
              "Was I charged twice?",
            ][i % 3],
      customer: customers[i % customers.length].id,
      order:
        long && !i ? "ORDER-9f8e7d6c-5b4a-4c3d-8e2f-1a0b9c8d7e6f" : "O-" + i,
      message: long
        ? "Can you check https://example.com/orders/9f8e7d6c5b4a4c3d8e2f1a0b9c8d7e6f/tracking?shipment=international and confirm the address?"
        : "Can you check my order?",
    },
  }));
  const desk = {
    tickets,
    customers,
    payments: [],
    mode: "demo",
    edit: true,
    manage: true,
  };
  return renderToStaticMarkup(
    createElement(Tickets, {
      desk,
      workspace: "test",
      refresh: async () => {},
    }),
  );
}

const variants = {
  "Demo data": queue(3),
  "Worst case": queue(100, true),
  Empty: queue(0),
  One: queue(1),
};

test("support shows the same tickets in both layouts and one active conversation", () => {
  for (const [name, n] of [
    ["Demo data", 3],
    ["Worst case", 100],
    ["One", 1],
  ]) {
    const html = variants[name];
    assert.equal(html.match(/<option /g)?.length, n);
    assert.equal(html.match(/aria-pressed="true"/g)?.length, 1);
    assert.equal(html.match(/id="support-draft"/g)?.length, 1);
    assert.match(html, /T-410/);
  }
  assert.match(variants.Empty, /No tickets yet/);
  assert.doesNotMatch(variants.Empty, /support-draft/);
});

if (process.env.YAKLET_DESK_PREVIEW) {
  const [sheet] = globSync(
    ".cloudflare/output/v1/workers/default/assets/assets/styles-*.css",
  );
  const css = readFileSync(sheet, "utf8").replace(/@import\s+"[^"]+";/g, "");
  const options = Object.keys(variants)
    .map((name) => "<option>" + name + "</option>")
    .join("");
  writeFileSync(
    process.env.YAKLET_DESK_PREVIEW,
    `<!doctype html><html lang="en"><meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1"><title>Ticket layout test</title>
    <style>${css}</style><div data-workspace><main inert data-desk class="mx-auto max-w-6xl px-4 pt-4 pb-10 text-ink wrap-anywhere md:px-7 md:pt-5"></main></div>
    <label style="position:fixed;bottom:10px;left:50%;transform:translateX(-50%);background:#eee;padding:5px 10px;border-radius:8px;white-space:nowrap">Preview · <select>${options}</select></label>
    <script>const views=${JSON.stringify(variants)}, picker=document.querySelector('label select');
    function draw(){document.querySelector('main').innerHTML=views[picker.value]}
    picker.onchange=draw;draw()</script></html>`,
  );
}
