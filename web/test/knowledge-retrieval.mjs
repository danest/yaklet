// After building the Worker, run node test/knowledge-retrieval.mjs from web.
// Uses real local documents and IANA zone.tab. No production data or LLM.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { api, path, worker, login, post, dispose } from "./worker-fixture.mjs";

const route = path + "/knowledge";
const corpus = new Map();
const local = (file) =>
  readFileSync(new URL("../../" + file, import.meta.url), "utf8");
let seed = 0xaca2026;
function randomIndex(length) {
  seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
  return seed % length;
}
function pick(items) {
  return items[randomIndex(items.length)];
}

try {
  for (const body of local("README.md").split(/(?=^#{1,3} )/m)) {
    const slug = body
      .split("\n")[0]
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "");
    const file = "manual/" + slug + ".md";
    assert(!corpus.has(file), file);
    corpus.set(file, body.trim());
  }
  for (const file of ["docs/connect.md", "docs/knowledge.md", "docs/pages.md"])
    corpus.set(file, local(file).trim());
  const zones = readFileSync(
    process.env.ZONE_TAB || "/usr/share/zoneinfo/zone.tab",
    "utf8",
  )
    .split(/\r?\n/)
    .filter((row) => /^[A-Z]{2}\t/.test(row));
  for (const row of zones) {
    const file = "zones/" + row[0].toLowerCase() + ".md";
    corpus.set(file, (corpus.get(file) ?? "# Time zones") + "\n" + row);
  }
  console.log(
    corpus.size,
    "documents including",
    zones.length,
    "time zone records",
  );
  const owner = await login("Ana"),
    member = await login("Bob");
  const k = (action, fields = {}) =>
    post(route, { action, ...fields }, owner.token);
  const { user_id: agent_id } = await post(
    path + "/agents",
    { name: "Lookup", runtime: "codex" },
    owner.token,
  );
  const agent = {
    agent_id,
    channel_id: owner.hello.channels.find((c) => c.name === "general").id,
  };
  await k("access", { agent_id, access: "read" });
  const save = (file, body, collection = "company") =>
    k("save", {
      collection,
      draft: {
        path: file,
        body,
        note: "Import source for retrieval test",
        review_days: 90,
      },
    });
  for (const [file, body] of corpus) await save(file, body);
  const collection = await k("set_collection", {
    name: "Finance",
    base: 0,
    grants: { [owner.hello.user_id]: "manage" },
  });
  const marker = "INVOICE-QZ88391";
  await save("ap/batch.md", marker, collection);
  assert.equal(
    (await k("search", { collection, query: marker })).hits.length,
    1,
  );
  async function search(query, literal = false) {
    let offset = 0;
    const hits = [];
    for (;;) {
      const page = await k("search", { query, literal, agent, offset });
      assert(page.hits.length <= 10);
      hits.push(...page.hits);
      if (page.next == null) break;
      assert(page.next > offset && page.next <= corpus.size);
      offset = page.next;
    }
    for (const h of hits) assert(corpus.has(h.document.path), h.document.path);
    return hits;
  }
  const cases = [
    // Expected evidence is independent of query construction and result order.
    [
      "HEIC images",
      "HEIC imag",
      "HECI images",
      "image size limit",
      "How large can an image be?",
      "manual/images-and-files.md",
      "Up to 10 images a message, 25 MB each.",
    ],
    [
      "spreadsheet files",
      "spreadsh fil",
      "spreadhseet files",
      "file upload limit",
      "What is the upload limit for files?",
      "manual/images-and-files.md",
      "up to 10 a message, 100 MB each",
    ],
    [
      "whisper microphone",
      "whis micro",
      "whsiper microphone",
      "dictation time limit",
      "How long can I dictate?",
      "manual/talking-instead-of-typing.md",
      "Talking stops at 5 minutes.",
    ],
    [
      "redirects previews",
      "redire prev",
      "redirecs previews",
      "link preview redirects",
      "How many redirects will a link preview follow?",
      "manual/links-emoji-and-reactions.md",
      "follows up to 5 redirects",
    ],
    [
      "browser reconnects",
      "BROWS recon",
      "browser reconects",
      "browser reconnect",
      "When will the browser reconnect?",
      "manual/chat-in-the-browser.md",
      "reconnects after 45 seconds of silence",
    ],
    [
      "sandboxed versions",
      "sandbo vers",
      "sandobxed versions",
      "page versions",
      "How many page versions do you keep?",
      "manual/pages.md",
      "20 versions are kept.",
    ],
    [
      "restricted grants",
      "restrict gran",
      "restrcited grants",
      "restricted collection access",
      "Can an admin automatically access a restricted collection?",
      "docs/knowledge.md",
      "no automatic access to restricted",
    ],
    [
      "Kathmandu",
      "KATHM",
      "Kathmadnu",
      "Kathmandu time zone",
      "What time zone is Kathmandu in?",
      "zones/n.md",
      "Asia/Kathmandu",
    ],
    [
      "New York",
      "new yor",
      "new yrok",
      "New York timezone",
      "What is the timezone for New York?",
      "zones/u.md",
      "America/New_York",
    ],
    [
      "Newfoundland",
      "newfound",
      "newfoudnland",
      "Newfoundland timezone",
      "What timezone covers Newfoundland?",
      "zones/c.md",
      "America/St_Johns",
    ],
    [
      "Nairobi",
      "Nair",
      "Niarobi",
      "Nairobi time zone",
      "Which time zone is Nairobi in?",
      "zones/k.md",
      "Africa/Nairobi",
    ],
    [
      "Sao Paulo",
      "São Pau",
      "sao paluo",
      "São Paulo time zone",
      "What is the time zone for São Paulo?",
      "zones/b.md",
      "America/Sao_Paulo",
    ],
    [
      "Eucla",
      "eucl",
      "euclaa",
      "Eucla time zone",
      "Which zone covers Eucla?",
      "zones/a.md",
      "Australia/Eucla",
    ],
  ];
  const modes = ["keywords", "prefix", "typo", "short phrase", "question"];
  const found = modes.map(() => 0),
    first = modes.map(() => 0);
  for (const row of cases) {
    const [file, fact] = row.slice(-2);
    assert(corpus.get(file)?.includes(fact), file + " missing " + fact);
    const ranks = [];
    assert.equal(row.length, modes.length + 2);
    for (const [i, query] of row.slice(0, -2).entries()) {
      const results = await search(query);
      const rank = results.findIndex((h) => h.document.path === file) + 1;
      ranks.push(rank);
      if (!rank) continue;
      const { id, version } = results[rank - 1].document;
      const doc = await k("read", { id, version, agent });
      assert.equal(doc.body, corpus.get(file));
      assert(doc.body.includes(fact));
      found[i]++;
      if (rank === 1) first[i]++;
    }
    console.log(
      JSON.stringify({ queries: row.slice(0, -2), file, fact, ranks }),
    );
  }
  console.log(JSON.stringify({ modes, found, first, total: cases.length }));
  const lines = [...corpus].map(([file, body]) => [file, body.split(/\r?\n/)]);
  const textLines = lines
    .flatMap(([, body]) => body)
    .filter((line) => line.length > 12);
  const samples = [
    marker,
    "New_York",
    "Asia/Kathmandu",
    "100 MB",
    "100 mb",
    "/",
    ".md",
    " ",
    "Whisper",
    "whisper",
    "##",
    "→",
    "💸",
    "$",
    "[",
    "'",
    '"',
    "⏎",
    "*",
    "zones/u.md",
  ];
  while (samples.length < 500) {
    const line = Array.from(pick(textLines));
    const start = randomIndex(line.length);
    const part = line.slice(start, start + 1 + (seed % 19)).join("");
    samples.push(samples.length % 5 === 0 ? part + "🜊" : part);
  }
  let matches = 0;
  for (const query of samples) {
    const expected = [];
    for (const [file, body] of lines) {
      const index = body.findIndex((line) => line.includes(query));
      if (index >= 0 || file.includes(query))
        expected.push([file, index + 1 || null]);
    }
    const hits = await search(query, true);
    assert.deepEqual(
      hits.map((h) => [h.document.path, h.line]),
      expected.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
      JSON.stringify(query),
    );
    for (const h of hits) if (h.line) assert(h.excerpt.includes(query));
    matches += hits.length;
  }
  console.log(
    samples.length,
    "literal queries verified,",
    matches,
    "document and line matches",
  );
  async function check(user, fields, status) {
    const res = await worker.dispatchFetch(api + route, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: "Bearer " + user.token,
      },
      body: JSON.stringify({ action: "search", ...fields }),
    });
    const data = await res.text();
    assert.equal(
      res.status,
      status,
      JSON.stringify(fields.query) + " " + data.slice(0, 100),
    );
    assert(!data.includes(marker));
  }
  const weird = [
    marker,
    '"',
    "'",
    "AND",
    "NOT OR",
    "()",
    "***",
    "NEAR(foo)",
    "a:b",
    '""',
    "中文",
    "🚀",
    "हिन्दी",
    "x".repeat(240),
    "é".repeat(120),
    "a\nb",
    "x\0",
    "a".repeat(241),
    "🍏".repeat(61),
  ];
  const alphabet = Array.from("a'e:5()^*-_!$/%#é🧭中Ω \t\"\u0301");
  while (weird.length < 500) {
    const len = 1 + (seed % 75);
    weird.push(Array.from({ length: len }, () => pick(alphabet)).join(""));
  }
  let rejected = 0;
  for (const query of weird) {
    const invalid = Buffer.byteLength(query) > 240 || /[\0\n]/.test(query);
    if (invalid) rejected++;
    await check(owner, { query, agent }, invalid ? 400 : 200);
  }
  console.log(
    weird.length,
    "unusual searches,",
    rejected,
    "expected validation rejections",
  );
  for (const query of [marker, ...weird.slice(1, 50)]) {
    await check(member, { collection, query }, 404);
    await check(owner, { collection, query, agent }, 404);
  }
  console.log("100 restricted searches denied");
  assert.equal(found[0], cases.length);
  assert.equal(found[1], cases.length);
} finally {
  await dispose();
}
