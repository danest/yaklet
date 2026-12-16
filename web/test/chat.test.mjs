// Use the app's own TS/JSX compiler, without running either Worker.
import assert from "node:assert/strict";
import { after, test } from "node:test";
import { createServer } from "vite";
import { renderToStaticMarkup } from "react-dom/server";

const vite = await createServer({
  configFile: false,
  resolve: { tsconfigPaths: true },
  server: { middlewareMode: true, watch: null, hmr: false, ws: false },
});
after(() => vite.close());
const { mobile } = await vite.ssrLoadModule("/src/server/mobile.ts");
const { formatBody, formattedText, findLinks } = await vite.ssrLoadModule("/src/lib/format.tsx");
const { parseSearch, searchMatches } = await vite.ssrLoadModule("/src/lib/protocol.ts");
const { agentShortcuts, mergeMessages, changeLabels, Chat } = await vite.ssrLoadModule("/src/lib/chat.ts");
const { chatsForUser, forgetChats } = await vite.ssrLoadModule("/src/lib/chat-session.ts");
const { suggestRecord } = await vite.ssrLoadModule("/src/lib/workflows.ts");
const { eligibleAgents, answer } = await vite.ssrLoadModule("/src/lib/specialists.ts");
const { matchClaim, guidance, nextClaim }=await vite.ssrLoadModule("/src/lib/reviewer.ts");
const { draftSuggestion } = await vite.ssrLoadModule("/src/lib/support.ts");
const { sessionToken, COOKIE } = await vite.ssrLoadModule("/src/server/session.ts");

const { resolveTheme } = await vite.ssrLoadModule("/src/components/Appearance.tsx");
const { messagePath, readTarget, safeReturn } = await vite.ssrLoadModule("/src/lib/links.ts");
const { previewSlack } = await vite.ssrLoadModule("/src/lib/slack.ts");
const { clipFile, clipType } = await vite.ssrLoadModule("/src/lib/clips.ts");
const { prepare } = await vite.ssrLoadModule("/src/lib/uploads.ts");
const { desktopTarget, mobileAppearance }=await vite.ssrLoadModule("/src/lib/desktop.ts");
const { desktopEntry }=await vite.ssrLoadModule("/src/server/desktop.ts");
const cases = Number(process.env.FUZZ_CASES ?? 512);
const seed = Number(process.env.FUZZ_SEED ?? 42137);
assert.ok(Number.isSafeInteger(cases) && cases > 0 && Number.isSafeInteger(seed));

// Each property can be replayed independently, even with --test-name-pattern.
function property(name, check) {
  test(name, () => {
    let state = seed;
    const random = (n) => {
      state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
      return Math.floor((state / 2 ** 32) * n);
    };
    for (let i = 0; i < cases; i++) {
      try {
        check(random);
      } catch (error) {
        throw new Error(`FUZZ_SEED=${seed} FUZZ_CASES=${i + 1} (${name})`, { cause: error });
      }
    }
  });
}

const pieces = [
  " ",
  "\n",
  "\r\n",
  "😀",
  "中",
  "é",
  "א",
  "\u0000",
  "\u202e",
  "@Ana",
  "x",
  "*",
  "_",
  "~",
  "`",
  "```",
  ">",
  "-",
  '"',
  "in:",
  "www.",
  "https://",
  "HTTP://",
  "(",
  ")",
  "]]",
  "!",
  "#",
  "&",
  "%",
  "a/b",
  "from:",
];
function text(random) {
  return Array.from({ length: random(50) }, () => pieces[random(pieces.length)]).join("");
}

test("agent shortcuts never duplicate listed DMs or discard access to a closed DM", () => {
  const a = { user_id: "a", name: "Policy", agent: { owner_id: "me" } };
  const dm = { id: "dm", kind: "direct", member_ids: ["me", "a"] };
  const state = {
    me: "me", people: { a, b: { ...a, user_id: "b", removed: true }, human: { name: "Jo" } },
    labels: [{ channel_ids: ["dm"] }], channels: [dm], left: new Set(), closed: new Set(), muted: new Set(), unread: {},
  };
  assert.deepEqual(agentShortcuts(state), []);
  state.closed.add("dm");
  assert.deepEqual(agentShortcuts(state), [a]);
  assert.deepEqual(agentShortcuts(state, "dm"), []);
  state.unread.dm = { messages: 1, mentions: 0 };
  assert.deepEqual(agentShortcuts(state), []);
  assert.deepEqual(agentShortcuts({ ...state, channels: [{ ...dm, group: true }] }), [a]);
  assert.deepEqual(agentShortcuts({ ...state, me: undefined }), []);
});

test("only owned online agents qualify and old DM answers never fill a new review",()=>{
 const agent={user_id:"a",agent:{owner_id:"me"}};
 const people={a:agent,b:{...agent,user_id:"b",agent:{owner_id:"other"}},c:{...agent,user_id:"c"},d:{...agent,user_id:"d",removed:true}};
 assert.deepEqual(eligibleAgents({me:"me",people,online:new Set(["a","b","d"])}),[agent]);
 const q={author_id:"me",body:"unique review"},response={author_id:"a",body:"ok",work:{state:"done"}};
 assert.equal(answer([response,q],"me","a",q.body),undefined);
 assert.equal(answer([q,q,response],"me","a",q.body),undefined);
 assert.equal(answer([q,response],"me","a",q.body),response);
});
test("workflow suggestions respect available actions and require a unique record",()=>{
 const catalog={items:[{connector:{id:"inventory",example:"SKU-321"}}]};
 assert.deepEqual(suggestRecord("Check SKU-1000. SKU-1000?",catalog),{id:"inventory",record:"SKU-1000"});
 assert.equal(suggestRecord("SKU-1000 and SKU-1001",catalog).record,"");
 assert.equal(suggestRecord("SKU-1000-x",catalog).record,"");
 assert.equal(suggestRecord("INV-123",catalog).id,"");
});
test("single-use agent watches skip historical messages, own responses, edits and attachments",()=>{
 const m={id:9,body:"charged twice",author_id:"bob"};
 const messages=[m,{...m,id:10,author_id:"reviewer"},{...m,id:11,files:[{}]},{...m,id:12,edited_at_ms:200},{...m,id:13},{...m,id:14}];
 assert.equal(nextClaim(messages,9,m.body,"reviewer").id,13);
 assert.equal(nextClaim(messages,14,m.body,"reviewer"),undefined);
});
test("thread guidance follows completed messages and withholds stale documents",()=>{
  const first={body:"Charged them twice!",id:1};
  const agent={body:"CHARGED them twice",id:2,work:{state:"working"}};
  assert.equal(matchClaim([first,agent],"charged them twice").id,1);
  agent.work.state="done";
  assert.equal(matchClaim([first,agent],"charged them twice").id,2);
  assert.equal(matchClaim([first],"charge"),undefined);
  assert.equal(guidance({body:"# Policy\n\nCheck both events",warnings:[]}),"Check both events");
  assert.equal(guidance({body:"outdated",warnings:["stale"]}),undefined);
  assert.equal(guidance({body:"archived",warnings:[],archived:true}),undefined);
});

test("draft suggestions separate quoted text from private agent notes", () => {
  assert.deepEqual(draftSuggestion("T-412 · private notes\r\n\r\n> Hi Mira,\r\n> We can help.\r\n\r\nInternal only."), {
    ticket: "T-412", text: "Hi Mira,\nWe can help.",
  });
  assert.deepEqual(draftSuggestion("Thanks for checking in."), { ticket: "", text: "Thanks for checking in." });
  assert.equal(draftSuggestion("T-412 or T-411").ticket, "");
  assert.equal(draftSuggestion("T-412 and T-412").ticket, "T-412");
  assert.equal(draftSuggestion("T-" + "a".repeat(95)).ticket, "");
  const ambiguous = "> First reply\n\n> Another answer";
  assert.equal(draftSuggestion(ambiguous).text, ambiguous);
});

property("draft extraction preserves arbitrary quoted customer text and never selects between two ticket IDs", (random) => {
  const reply = "Hi " + text(random).replace(/[\r\n]+/g, " ") + "!";
  const draft = draftSuggestion("T-100 and T-200\nInternal note\n> " + reply + "\nEnd note");
  assert.equal(draft.ticket, "");
  assert.equal(draft.text, reply);
});

property("Unicode links and search hits stay ordered and on character boundaries", (random) => {
  const body = text(random);
  const links = findLinks(body);
  const hits = searchMatches(body, parseSearch(text(random)));
  for (const ranges of [links, hits]) {
    let last = 0;
    for (const [start, end] of ranges) {
      assert.ok(last <= start && start < end && end <= body.length);
      assert.ok(!/[\ud800-\udfff]/u.test(body.slice(start, end)));
      last = end;
    }
  }
  for (const [start, end] of links)
    assert.match(body.slice(start, end), /^(https?:\/\/|www\.)[\p{Alphabetic}\p{N}]/iu);
  assert.equal(typeof formattedText(body), "string");
});

test("formatting keeps links, code, nested styles and balanced punctuation", () => {
  const markup = renderToStaticMarkup(formatBody("*Hi _Ana_* `~x~` https://a.test/(b)).", { people: [] }));
  assert.match(markup, /<strong>Hi <\/strong><strong><em>Ana<\/em><\/strong>/);
  assert.match(markup, /<code [^>]*>~x~<\/code>/);
  assert.match(markup, /href="https:\/\/a.test\/\(b\)"/);
  assert.deepEqual(findLinks("www.x" + ")".repeat(19000)), [[0, 5]]);
  assert.equal(formattedText("*x ".repeat(6000)), "*x ".repeat(6000));
});

property("merging pages and replays keeps the latest copy in ID order", (random) => {
  const list = (body) =>
    [...new Set(Array.from({ length: random(60) }, () => random(150)))]
      .sort((a, b) => a - b)
      .map((id) => ({ id, body }));
  const known = Object.freeze(list("before"));
  const incoming = Object.freeze(list("after"));
  const expected = new Map([...known, ...incoming].map((m) => [m.id, m]));
  const merged = mergeMessages(known, incoming);
  assert.deepEqual(
    merged,
    [...expected.values()].sort((a, b) => a.id - b.id),
  );
  assert.deepEqual(mergeMessages(merged, incoming), merged);
  const newest = mergeMessages(known.toReversed(), incoming.toReversed(), "newest");
  assert.deepEqual(newest, merged.toReversed());
  assert.deepEqual(mergeMessages(newest, incoming.toReversed(), "newest"), newest);
});

property("label changes can be replayed without duplicating a channel", (random) => {
  let labels = [];
  for (let i = 0; i < 20; i++) {
    const op = ["create", "rename", "move", "delete", "fold"][random(5)];
    const change = {
      op,
      label_id: "l" + random(5),
      name: "Group",
      channel_id: "c" + random(6),
      collapsed: !!random(2),
    };
    labels = changeLabels(labels, change);
    assert.deepEqual(changeLabels(labels, change), labels);
    const ids = labels.flatMap((l) => l.channel_ids ?? []);
    assert.equal(new Set(ids).size, ids.length);
  }
});

test("account changes close old chats and clear the registry", () => {
  let closed = 0;
  const chat = new Chat("team", "ana");
  chat.close = () => {
    closed++;
  };
  chat.set({ messages: { room: [{ id: 7 }] }, attachments: { room: [{ key: 1 }] } });
  chatsForUser("ana").set("team", chat);
  assert.equal(chatsForUser("ana").size, 1);
  assert.equal(chatsForUser("bob").size, 0);
  assert.equal(closed, 1);
  assert.deepEqual(chat.get().messages, {});
  assert.equal(chat.findAttachment(1), undefined);
  assert.equal(chat.get().connection, "signed-out");
  forgetChats();
});

test("an old reconnect check cannot sign out a replacement connection", async (t) => {
  const chat = new Chat("team", "ana");
  const pending = Promise.withResolvers();
  t.mock.method(globalThis, "fetch", () => pending.promise);
  const retry = chat.retry();
  chat.socket = {};
  pending.resolve(new Response(null, { status: 401 }));
  await retry;
  assert.equal(chat.get().connection, "connecting");
});

test("only the latest reconnect check can end the session after two drops", async (t) => {
  const chat = new Chat("team", "ana");
  chat.close = () => { chat.closed = true; };
  const first = Promise.withResolvers();
  const second = Promise.withResolvers();
  const checks = [first, second];
  t.mock.method(globalThis, "fetch", () => checks.shift().promise);
  const oldCheck = chat.retry();
  const currentCheck = chat.retry();
  first.resolve(new Response(null, { status: 401 }));
  await oldCheck;
  assert.equal(chat.closed, false);
  second.resolve(new Response(null, { status: 404 }));
  await currentCheck;
  assert.equal(chat.get().connection, "removed");
});

test("ambiguous or malformed sign-in cookies are ignored", () => {
  const token = "0a".repeat(32);
  const cookie = COOKIE + "=" + token;
  assert.equal(sessionToken(`other=abc; ${cookie}; theme=dark`), token);
  for (const bad of [null, "", cookie + "abc", cookie.slice(1), cookie + ";" + cookie, COOKIE + "=%XX"]) {
    assert.equal(sessionToken(bad), undefined);
  }
});

property("cookie parsing only returns a complete session token", (random) => {
  const token = sessionToken(COOKIE + "=" + text(random));
  if (token !== undefined) assert.match(token, /^[a-f0-9]{64}$/);
});

test("appearance follows the system only for automatic or unknown themes",()=>{
  for (const dark of [false,true]){
    for(const theme of ["system",null,"constructor"]) assert.equal(resolveTheme(theme,dark),dark?"dark":"light");
    for(const theme of ["light","dark","tokyo"]) assert.equal(resolveTheme(theme,dark),theme);
  }
});
test("message links round-trip without allowing external redirects",()=>{
 const m={id:12,parent_id:4,channel_id:"room-1"};
 const path=messagePath("dev-team",m);
 assert.deepEqual(readTarget(path.split("=")[1]),m);
 assert.equal(safeReturn(path),path);
 for(const bad of ["//host/","/w/a?at=x.0","/w/a?at=x.2.3",path+"&token=xyz","/w/a?at=x.9999999999999999"])assert.equal(safeReturn(bad),"/");
});

test("Slack folder preview ignores private data and orphaned replies",async()=>{
const file=(path,value)=>({webkitRelativePath:"export/"+path,size:1,text:async()=>JSON.stringify(value)});
const m={type:"message",ts:"1729000000.111111",user:"U1",text:"Hello <@U1>"};
const p=await previewSlack([file("users.json",[{id:"U1",name:"Ana"}]),file("channels.json",[{id:"C1",name:"public"},{id:"C2",name:"secret",is_private:true}]),file("secret/2026-01-01.json",[m]),file("public/2026-01-01.json",[m,{...m,ts:"1729000001.000000",thread_ts:"0"},m])]);
assert.equal(p.rooms.length,1);assert.equal(p.skipped,2);assert.equal(p.rooms[0].rows[0].body,"Hello @Ana");assert.equal(p.rooms[0].rows[0].author,"Ana");
});

test("team emoji only render known codes outside code spans",()=>{
 const html=renderToStaticMarkup(formatBody(":yak: :unknown: `:yak:`",{people:[],images:new Map([[":yak:","/img"]])}));
 assert.equal(html.split("<img").length,2);assert.match(html,/:unknown:/);
});

test("camera and screen clips use supported file types and reject empty captures",async()=>{
 assert.equal(clipType(t=>t==="video/mp4"),"video/mp4");
 assert.equal(clipType(()=>false),undefined);
 assert.throws(()=>clipFile([],"video/webm"));
 assert.throws(()=>clipFile([new Blob(["body"])],"text/html"));
 for(const mime of ["video/webm","video/mp4"]){
 const f=clipFile([new Blob(["first"]),new Blob(["last"])],mime);
 assert.equal(await f.text(),"firstlast");
 assert.equal((await prepare(f)).contentType,mime);
 }
});

test("native mobile mode only selects a supported appearance", () => {
  for (const v of ["system","light","dark","tokyo"])
    assert.equal(mobileAppearance("AppleWebKit YakletMobile/1 " + v), v);
  for (const v of ["Chrome", "FakeYakletMobile/1 dark", "YakletMobile/1 owner"])
    assert.equal(mobileAppearance(v), undefined);
});

test("desktop links select a pane only in the signed workspace surface",()=>{
 for(const tool of ["inbox","library","usage","migration"]){
  assert.equal(desktopTarget("?desktop="+tool,true).tool,tool);
  assert.equal(desktopTarget("?desktop="+tool,false),undefined);
 }
 for(const tool of ["call","checklist","chat"]){
  assert.equal(desktopTarget("?desktop="+tool+"&room=team",true).room,"team");
  assert.equal(desktopTarget("?desktop="+tool+"&room=../secret",true),undefined);
 }
 assert.equal(desktopTarget("?desktop=chat&room=team&thread=12",true).thread,12);
 for(const id of ["", "0", "1.2", "-1", "2.1", "9999999999999999"])
  assert.equal(desktopTarget("?desktop=chat&room=team&thread="+id,true),undefined);
 assert.equal(desktopTarget("?desktop=call&room=team&thread=12",true),undefined);
 assert.equal(desktopTarget("?desktop=actions&at=team.10.2",true).message.parent_id,2);
 assert.equal(desktopTarget("?desktop=actions&at=team.2.10",true),undefined);
});

test("native entry verifies fresh top-level requests and issues a private session cookie",async()=>{
 const token="a".repeat(64);
 const path="/desktop/w/team?desktop=inbox",auth={authorization:"Bearer "+token};
 const entry=(p,headers,valid=true)=>desktopEntry(new Request("https://web.test"+p,{headers}),async a=>valid&&a===auth.authorization);
 for (const pane of ["knowledge","workflows","support","integrations","settings"]) {
   const link = "/w/team/" + pane;
   assert.equal((await entry("/desktop"+link,auth)).headers.get("Location"),link);
 }
 assert.equal((await entry("/desktop/w/team/unknown",auth)).status,401);
 const res=await entry(path,auth);
 assert.equal(res.status,303);assert.equal(res.headers.get("Location"),"/w/team?desktop=inbox");
 assert.equal(res.headers.get("Set-Cookie"),"yaklet_session="+token+"; Path=/; HttpOnly; SameSite=Lax; Secure");
 assert.equal(await res.text(),"");
 for(const r of [await entry(path,auth,false),await entry(path,{}),await entry(path,{...auth,Origin:"https://web.test"}),await entry(path,{...auth,Cookie:"x=1"}),await entry("/desktop//bad.test",auth)]){
 assert.equal(r.status,401);assert.equal(r.headers.get("set-cookie"),null)
 }
});

test("mobile discovery and bearer-only gateway keep the same origin", async()=>{
 const call=(path,init,handler=()=>assert.fail("Unexpected upstream"))=>mobile(new Request("https://chat.example"+path,init),handler);
 assert.deepEqual(await (await call("/.well-known/yaklet.json")).json(),{yaklet:1});
 const headers={cookie:"session=not-an-auth-method",authorization:"Bearer native-only"};
 assert.equal((await call("/mobile/v1/me",{headers:{cookie:headers.cookie}})).status,401);
 for(const path of ["/dev/sign-in","/internal/directory","/me?help=1","/workspaces/team/vault","/workspaces/team/ws/other"]) {
   assert.equal((await call("/mobile/v1"+path,{headers})).status,404);
 }
 const res=await call("/mobile/v1/me",{headers},(path,init)=>{
   assert.equal(path,"/me");
   assert.equal(init.headers.get("cookie"),null);
   assert.equal(init.headers.get("authorization"),headers.authorization);
   assert.equal(init.redirect,"manual");
   return new Response("{}",{headers:{"Set-Cookie":"private"}});
 });
 assert.equal(res.headers.get("set-cookie"),null);
 assert.match(res.headers.get("cache-control"),/no-store/);
 assert.equal((await call("/mobile/v1/me",{headers},()=>Response.redirect("https://other.example"))).status,502);
});
