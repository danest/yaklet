import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { S as titleIfCut, _ as fileSize, a as LinkButton, i as Icon, l as Pill, m as composing, w as whenSaid, y as isTouch, z as managesPeople } from "./w._workspaceId.index-_froopRk.js";
// src/components/chat/Pages.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
/** What a page's frame may do: run its code, show forms, open windows that
* aren't sandboxed (links out), dialogs and downloads; never be its site. */
var PAGE_SANDBOX = "allow-scripts allow-forms allow-popups allow-popups-to-escape-sandbox allow-modals allow-downloads";
/** With more sites than this in a channel, their list has a box to find
* one by name. */
var SITES_SEARCHED_PAST = 8;
/** The tabs under a channel's header: its messages, its sites, and the site
* last opened there, to go back to in one click. However many sites a
* channel has, that's three tabs at most: the rest are in the list "Sites"
* opens. */
function PageTabs({ channel, showing, recent, choose }) {
	const pages = channel.pages ?? [];
	if (pages.length === 0) return null;
	const tab = (key, chosen, onClick, children, grows = false) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
		type: "button",
		"aria-current": chosen ? "page" : void 0,
		onClick,
		className: `flex cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-[14px] whitespace-nowrap ${grows ? "min-w-0 max-w-60" : "shrink-0"} ${chosen ? "border-blue font-semibold text-ink" : "border-transparent text-ink-soft hover:text-ink"}`,
		children
	}, key);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("nav", {
		"aria-label": "Messages and sites",
		"data-page-tabs": true,
		className: "flex shrink-0 border-b border-line px-2 md:px-3",
		children: [
			tab("messages", showing.kind === "messages", () => choose({ kind: "messages" }), "Messages"),
			tab("sites", showing.kind === "sites", () => choose({
				kind: "sites",
				chosen: true
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: ["Sites ", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
				className: "text-[12px] font-normal text-ink-soft",
				children: pages.length
			})] })),
			recent && tab("recent", showing.kind === "site" && showing.id === recent.id, () => choose({
				kind: "site",
				id: recent.id
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
				className: "shrink-0 text-ink-soft",
				children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Icon, {
					name: "globe",
					size: 14
				})
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("bdi", {
				className: "min-w-0 truncate",
				onMouseEnter: titleIfCut,
				children: recent.title
			})] }), true)
		]
	});
}
/** A channel's sites the list shows: those whose name has every word of
* `query` in it, the newest (the one changed last) first. */
function sitesInOrder(pages, query) {
	const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
	return pages.filter((site) => words.every((word) => site.title.toLowerCase().includes(word))).sort((a, b) => b.updated_at_ms - a.updated_at_ms);
}
/** A channel's sites, the newest first, in place of its messages while
* "Sites" is chosen: each with who changed it last and when, and whether
* it's published. With many, a box finds one by name. Escape goes back to
* the messages. `takeKeys` when it was asked for, rather than shown because
* the site that was shown went: the keys come to it (its box, or the list,
* so Escape works at once), but on a touch screen, where the keyboard
* would cover half of it. */
function SiteList({ state, channel, takeKeys, open, back }) {
	const pages = channel.pages ?? [];
	const searched = pages.length > SITES_SEARCHED_PAST;
	const [query, setQuery] = (0, import_react.useState)("");
	const list = (0, import_react.useRef)(null);
	const box = (0, import_react.useRef)(null);
	(0, import_react.useEffect)(() => {
		if (!takeKeys) return;
		if (searched && !isTouch()) box.current?.focus({ preventScroll: true });
		else list.current?.focus({ preventScroll: true });
	}, []);
	const sites = sitesInOrder(pages, searched ? query : "");
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		ref: list,
		tabIndex: -1,
		"data-site-list": true,
		onKeyDown: (event) => {
			if (event.key !== "Escape" || composing(event)) return;
			event.preventDefault();
			back();
		},
		className: "flex min-h-0 flex-1 flex-col outline-none",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "flex shrink-0 flex-col gap-2.5 px-3 pt-3 pb-1.5 md:px-4",
			children: [searched && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
				ref: box,
				type: "search",
				value: query,
				onChange: (event) => setQuery(event.target.value),
				onKeyDown: (event) => {
					if (event.key === "Enter" && !composing(event) && sites[0]) open(sites[0].id);
				},
				placeholder: "Find a site",
				"aria-label": "Find a site",
				enterKeyHint: "go",
				className: "min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base"
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-[13px] text-ink-soft",
				children: pages.length === 1 ? "1 site" : `${pages.length} sites, the newest first`
			})]
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("ul", {
			className: "min-h-0 flex-1 overflow-y-auto overscroll-contain px-1.5 pb-3 md:px-2.5",
			children: [sites.map((site) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
				type: "button",
				onClick: () => open(site.id),
				className: "flex w-full cursor-pointer items-center gap-3 rounded-lg px-3 py-2.5 text-left hover:bg-blue-tint active:bg-blue-wash",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "flex size-8 shrink-0 items-center justify-center rounded-lg bg-blue-wash text-blue",
						children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Icon, { name: "globe" })
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
						className: "flex min-w-0 flex-1 flex-col",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("bdi", {
							className: "font-semibold break-words text-ink",
							children: site.title
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "truncate text-[13px] text-ink-soft",
							children: [
								"Version ",
								site.version,
								", by ",
								state.people[site.updated_by]?.name ?? "Someone",
								", ",
								whenSaid(site.updated_at_ms)
							]
						})]
					}),
					site.published && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Pill, {
						tone: "blue",
						children: "Published"
					})
				]
			}) }, site.id)), sites.length === 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", {
				className: "px-3 py-2 text-ink-soft",
				children: "No site’s name has that in it."
			})]
		})]
	});
}
/** A page, as it is now, in a sandboxed frame: drawn again when it
* changes, with its address renewed before it runs out. */
function PageView({ chat, state, channel, page, close }) {
	const [opened, setOpened] = (0, import_react.useState)();
	const [frameUrl, setFrameUrl] = (0, import_react.useState)();
	const [problem, setProblem] = (0, import_react.useState)("");
	const [versions, setVersions] = (0, import_react.useState)();
	const [busy, setBusy] = (0, import_react.useState)(false);
	const pageId = page.id;
	const version = page.version;
	const frameRef = (0, import_react.useRef)(null);
	const [publicUrl, setPublicUrl] = (0, import_react.useState)();
	usePageBridge(chat, state, pageId, channel, frameUrl, frameRef);
	(0, import_react.useEffect)(() => {
		let gone = false;
		let first = true;
		let renew;
		const open = () => {
			chat.openPage(pageId).then((answer) => {
				if (gone) return;
				setOpened(answer);
				if (first) setFrameUrl(answer.url);
				first = false;
				setProblem("");
				renew = setTimeout(open, Math.max(6e4, answer.expires_at_ms - Date.now() - 3e5));
			}).catch((error) => !gone && setProblem(error.message));
		};
		open();
		return () => {
			gone = true;
			if (renew) clearTimeout(renew);
		};
	}, [
		chat,
		pageId,
		version
	]);
	const [asks, setAsks] = (0, import_react.useState)();
	(0, import_react.useEffect)(() => {
		let gone = false;
		setAsks(void 0);
		chat.pageAsks(pageId).then((answer) => !gone && setAsks(answer)).catch(() => {});
		return () => {
			gone = true;
		};
	}, [
		chat,
		pageId,
		version
	]);
	const published = page.published;
	const publishedId = published?.id;
	(0, import_react.useEffect)(() => {
		setPublicUrl(void 0);
		if (!publishedId) return;
		let gone = false;
		chat.openPage(pageId).then((answer) => !gone && setPublicUrl(answer.published_url)).catch(() => {});
		return () => {
			gone = true;
		};
	}, [
		chat,
		pageId,
		publishedId
	]);
	const me = state.me ? state.people[state.me] : void 0;
	const madeByMe = page.created_by === state.me || state.people[page.created_by]?.agent?.owner_id === state.me;
	const mayRemove = !me?.guest && (madeByMe || managesPeople(me?.role));
	const writable = !channel.archived && !me?.guest;
	const manages = !me?.guest && managesPeople(me?.role);
	const mayPublish = writable && manages;
	const mayUnpublish = manages || writable;
	const who = state.people[page.updated_by]?.name ?? "Someone";
	const showVersions = () => {
		if (versions) return setVersions(void 0);
		chat.pageVersions(pageId).then(setVersions).catch((error) => setProblem(error.message));
	};
	const act = (work, after) => {
		setBusy(true);
		work().then(() => after?.()).catch((error) => setProblem(error.message)).finally(() => setBusy(false));
	};
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "flex min-h-0 flex-1 flex-col",
		"data-page-view": pageId,
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-3 py-1.5 text-[13px] text-ink-soft",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
						className: "min-w-48 flex-1 truncate",
						children: [
							"Version ",
							page.version,
							", by ",
							who,
							", ",
							whenSaid(page.updated_at_ms)
						]
					}),
					opened && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("a", {
						href: opened.url,
						target: "_blank",
						rel: "noreferrer",
						className: "font-semibold text-blue hover:underline",
						children: "Open in a new tab"
					}),
					publicUrl && published && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("a", {
						href: publicUrl,
						target: "_blank",
						rel: "noreferrer",
						className: "font-semibold text-mint hover:underline",
						"data-page-public": true,
						children: published.version === page.version ? "Public" : `Public: version ${published.version}`
					}),
					mayPublish && (!published || published.version !== page.version) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
						disabled: busy,
						onClick: () => {
							const said = published ? `Publish version ${page.version} of “${page.title}” at its public address, in place of version ${published.version}?` : `Publish version ${page.version} of “${page.title}” at a public address? Anyone with it sees this version, without signing in, until it's unpublished or another's published.`;
							if (window.confirm(said)) act(() => chat.publishPage(pageId).then((answer) => setPublicUrl(answer.url)));
						},
						children: published ? `Publish version ${page.version}` : "Publish"
					}),
					mayUnpublish && published && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
						disabled: busy,
						onClick: () => act(() => chat.unpublishPage(pageId).then(() => setPublicUrl(void 0))),
						children: "Unpublish"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
						onClick: showVersions,
						children: versions ? "Hide versions" : "Versions"
					}),
					mayRemove && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
						danger: true,
						disabled: busy,
						onClick: () => {
							if (window.confirm(`Remove “${page.title}” for everyone in this channel?`)) act(() => chat.removePage(pageId), close);
						},
						children: "Remove"
					})
				]
			}),
			asks && asks.asks.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b border-line bg-blue-tint px-3 py-1.5 text-[13px]",
				"data-page-asks": true,
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
						className: "min-w-0 flex-1",
						children: [
							asks.allowed ? "Uses " : "Asks to use ",
							asks.asks.map((ask, n) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [
								n > 0 && "; ",
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("b", { children: ask.secret }),
								" to ",
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("b", { children: hostOf(ask.url) }),
								" ",
								ask.url,
								" (",
								ask.methods.join(", "),
								"), ",
								ask.header ? `in its ${ask.header} header` : `as its ${ask.query} parameter`
							] }, n)),
							asks.allowed ? `, allowed by ${state.people[asks.allowed_by ?? ""]?.name ?? "someone"}.` : asks.allowed_version ? `: allowed for version ${asks.allowed_version}, and changed since.` : ": not allowed yet.",
							(asks.problems ?? []).map((problem) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "block text-coral",
								children: problem
							}, problem))
						]
					}),
					mayPublish && !asks.allowed && !(asks.problems ?? []).length && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
						disabled: busy,
						onClick: () => act(() => chat.allowPageAsks(pageId, asks.version).then(setAsks)),
						children: "Allow"
					}),
					manages && asks.allowed_by && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
						danger: true,
						disabled: busy,
						onClick: () => act(() => chat.forbidPageAsks(pageId).then(() => chat.pageAsks(pageId).then(setAsks))),
						children: "Take back"
					})
				]
			}),
			versions && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
				className: "max-h-56 shrink-0 overflow-y-auto border-b border-line px-3 py-1 text-[13px]",
				"data-page-versions": true,
				children: versions.map((kept) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
					className: "flex items-center gap-3 py-1",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "w-20 shrink-0 font-semibold",
							children: ["Version ", kept.version]
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "min-w-0 flex-1 truncate text-ink-soft",
							children: [
								state.people[kept.made_by]?.name ?? "Someone",
								", ",
								whenSaid(kept.made_at_ms),
								kept.note ? ` · ${kept.note}` : "",
								" · ",
								kept.files === 1 ? "1 file" : `${kept.files} files`,
								", ",
								fileSize(kept.bytes)
							]
						}),
						kept.version === page.version ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "text-ink-soft",
							children: "Now"
						}) : writable && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
							disabled: busy,
							onClick: () => act(() => chat.restorePage(pageId, kept.version), () => setVersions(void 0)),
							children: "Go back to this"
						})
					]
				}, kept.version))
			}),
			problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "shrink-0 bg-coral-wash px-3 py-2 text-[14px] text-coral",
				children: problem
			}),
			frameUrl ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(PageFrame, {
				ref: frameRef,
				title: page.title,
				url: frameUrl
			}, frameUrl) : !problem && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "p-4 text-[14px] text-ink-soft",
				children: [
					"Opening ",
					page.title,
					"…"
				]
			})
		]
	});
}
/** How many of a page's questions the app answers at once, and in a
* second, and the most one can be: a page asking in a loop, or sending a
* lot, is told to slow down. */
var PAGE_ASKS_AT_ONCE = 4;
var PAGE_ASKS_A_SECOND = 20;
var PAGE_ASK_MOST = 524288;
/** How often whether a page may still read its channel is asked again,
* besides whenever the channel changes. */
var PAGE_LISTEN_CHECK_MS = 12e4;
/**
* Answers a page's questions (its `.yaklet/page.js`), as whoever's looking,
* which yaklet checks: its values, setting one, and its channel's newest
* messages. Tells it as its values change, and of its channel's messages,
* once yaklet says it may read them, as they're said, edited and deleted.
*
* Only the page loaded by `frameUrl` is answered: it says hello with its own
* address, which has the token no other site knows (the frame says nothing
* of where it is), and gets a port of its own. Everything goes through that
* port, which goes when the frame goes anywhere else: so a site the frame's
* taken to by a link never hears anything, nor asks.
*/
function usePageBridge(chat, state, pageId, channel, frameUrl, frameRef) {
	const port = (0, import_react.useRef)(null);
	const listening = (0, import_react.useRef)(false);
	const tell = (said) => port.current?.postMessage({
		yaklet: 1,
		...said
	});
	(0, import_react.useEffect)(() => {
		if (!frameUrl) return;
		const root = new URL(frameUrl, window.location.href).href;
		let live = true;
		let mine = null;
		let answered = "";
		let atOnce = 0;
		let second = {
			began: 0,
			count: 0
		};
		const ask = (asked, from) => {
			if (!asked || asked.yaklet !== 1 || typeof asked.id !== "number" || typeof asked.op !== "string") return;
			const id = asked.id;
			const answer = (result, error) => {
				if (live && from === mine) from.postMessage(error === void 0 ? {
					yaklet: 1,
					id,
					result
				} : {
					yaklet: 1,
					id,
					error
				});
			};
			const now = Date.now();
			if (now - second.began >= 1e3) second = {
				began: now,
				count: 0
			};
			second.count += 1;
			if (atOnce >= PAGE_ASKS_AT_ONCE || second.count > PAGE_ASKS_A_SECOND) return answer(void 0, "This page is asking too often. Slow down.");
			if (JSON.stringify(asked).length > PAGE_ASK_MOST) return answer(void 0, "That's more than a page asks at once.");
			const args = asked.args && typeof asked.args === "object" ? asked.args : {};
			let work;
			switch (asked.op) {
				case "data.get":
					work = chat.pageData(pageId);
					break;
				case "data.set":
					work = chat.setPageDatum(pageId, String(args.key ?? ""), args.value ?? null);
					break;
				case "channel.messages":
					work = chat.pageChannel(pageId, typeof args.limit === "number" ? args.limit : void 0);
					break;
				case "fetch": {
					const headers = {};
					if (args.headers && typeof args.headers === "object") for (const [name, value] of Object.entries(args.headers)) headers[name] = String(value);
					work = chat.pageFetch(pageId, {
						url: String(args.url ?? ""),
						method: typeof args.method === "string" ? args.method : void 0,
						headers,
						body: typeof args.body === "string" ? args.body : void 0,
						secret: typeof args.secret === "string" ? args.secret : void 0
					});
					break;
				}
				case "channel.listen":
					work = chat.pageChannel(pageId, 1).then((read) => {
						if (live && from === mine) listening.current = read.readable;
						if (!read.readable) throw new Error(read.why_not ?? "This page can't read its channel.");
						return null;
					});
					break;
				default: return answer(void 0, "yaklet doesn't know that.");
			}
			atOnce += 1;
			work.then((result) => answer(result), (error) => answer(void 0, error.message)).finally(() => {
				atOnce -= 1;
			});
		};
		const onHello = (event) => {
			const frame = frameRef.current;
			if (!frame || event.source !== frame.contentWindow) return;
			const said = event.data;
			if (!said || said.yaklet !== 1 || said.hello !== true || typeof said.from !== "string" || typeof said.nonce !== "string") return;
			if (!said.from.startsWith(root)) return;
			if (said.nonce === answered) return;
			answered = said.nonce;
			mine?.close();
			const pair = new MessageChannel();
			const ours = pair.port1;
			mine = ours;
			port.current = ours;
			listening.current = false;
			ours.onmessage = (asked) => live && ask(asked.data, ours);
			event.source.postMessage({
				yaklet: 1,
				port: true
			}, "*", [pair.port2]);
		};
		window.addEventListener("message", onHello);
		const stop = chat.onPageData((change) => {
			if (change.page_id !== pageId) return;
			const { key, value, updated_by, updated_at_ms } = change;
			tell({
				event: "data",
				change: {
					key,
					value,
					updated_by,
					updated_at_ms
				}
			});
		});
		return () => {
			live = false;
			mine?.close();
			port.current = null;
			listening.current = false;
			window.removeEventListener("message", onHello);
			stop();
		};
	}, [
		chat,
		pageId,
		frameUrl
	]);
	(0, import_react.useEffect)(() => {
		let gone = false;
		const check = () => {
			if (!listening.current) return;
			chat.pageChannel(pageId, 1).then((read) => {
				if (!gone) listening.current = listening.current && read.readable;
			}).catch(() => {});
		};
		check();
		const every = setInterval(check, PAGE_LISTEN_CHECK_MS);
		return () => {
			gone = true;
			clearInterval(every);
		};
	}, [
		chat,
		pageId,
		channel
	]);
	const connection = state.connection;
	const wasOpen = (0, import_react.useRef)(connection === "open");
	(0, import_react.useEffect)(() => {
		if (connection === "open" && !wasOpen.current) tell({
			event: "data",
			change: { resync: true }
		});
		wasOpen.current = connection === "open";
	}, [connection]);
	const messages = state.messages[channel.id];
	const said = (0, import_react.useRef)(void 0);
	(0, import_react.useEffect)(() => {
		if (!messages) return;
		const before = said.current;
		const now = new Map(messages.map((message) => [message.id, message.body]));
		said.current = now;
		if (!before) return;
		const newest = Math.max(0, ...before.keys());
		for (const message of messages) {
			const was = before.get(message.id);
			if (was === message.body || was === void 0 && message.id < newest) continue;
			if (!listening.current) continue;
			const { id, author_id, author, body, sent_at_ms } = message;
			tell({
				event: "message",
				change: {
					id,
					author_id,
					author,
					text: body,
					sent_at_ms,
					edited: was !== void 0
				}
			});
		}
		const oldest = messages[0]?.id ?? 0;
		for (const id of before.keys()) if (id >= oldest && !now.has(id) && listening.current) tell({
			event: "message",
			change: {
				id,
				deleted: true
			}
		});
	}, [messages]);
}
/** An address's host, or the address itself if it isn't one. */
function hostOf(url) {
	return URL.canParse(url) ? new URL(url).host : url;
}
/**
* Keeps whatever goes wrong showing a page to the page: a page (or its
* yaklet.json) is anyone's, and nothing in it should take the chat around
* it down. Its tabs, and the way back to the messages, stay.
*/
var PageBoundary = class extends import_react.Component {
	state = { failed: false };
	static getDerivedStateFromError() {
		return { failed: true };
	}
	render() {
		if (!this.state.failed) return this.props.children;
		return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "flex min-h-0 flex-1 flex-col items-start gap-2 p-4 text-[14px] text-ink-soft",
			"data-page-failed": true,
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "This page couldn't be shown here." }), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
				type: "button",
				className: "cursor-pointer font-semibold text-blue hover:underline",
				onClick: this.props.close,
				children: "Back to the messages"
			})]
		});
	}
};
/** The page's frame, sandboxed as its address is served. */
var PageFrame = (0, import_react.forwardRef)(function PageFrame({ title, url }, ref) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("iframe", {
		ref,
		title,
		src: url,
		sandbox: PAGE_SANDBOX,
		referrerPolicy: "no-referrer",
		allow: "",
		"data-page-frame": true,
		className: "min-h-0 w-full flex-1 border-0 bg-white"
	});
});
export { PageBoundary, PageTabs, PageView, SiteList };

//# sourceMappingURL=Pages-DyTK9lLG.js.map