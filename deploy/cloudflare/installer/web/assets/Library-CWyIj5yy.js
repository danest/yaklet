import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { A as channelTitle, Y as team } from "./w._workspaceId.index-_froopRk.js";
import { $ as Button, it as Problem } from "./router-DQ6Pf5U2.js";
// src/components/chat/Library.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
var field = "min-w-0 max-w-full rounded-md bg-ground px-2 py-2 text-ink";
function day(value, next = false) {
	if (!value) return;
	const d = /* @__PURE__ */ new Date(value + "T00:00:00");
	if (next) d.setDate(d.getDate() + 1);
	return d.getTime();
}
function Library({ workspace, state, open, back }) {
	const [query, search] = (0, import_react.useState)({}), [rows, set] = (0, import_react.useState)(), [error, fail] = (0, import_react.useState)("");
	(0, import_react.useEffect)(() => {
		let live = true;
		set(void 0);
		fail("");
		team(workspace, "library", query).then((v) => {
			if (live) set(v);
		}).catch((e) => {
			if (live) fail(e.message);
		});
		return () => {
			live = false;
		};
	}, [workspace, query]);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("section", {
		className: "min-h-0 flex-1 overflow-auto p-4 text-[13px]",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
				className: "flex items-center gap-3",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
					onClick: back,
					className: "md:hidden",
					children: "‹ Back"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
					className: "text-base font-semibold",
					children: "Files & search"
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
				className: "my-4 flex flex-wrap items-center gap-2",
				onSubmit: (e) => {
					e.preventDefault();
					const d = new FormData(e.currentTarget);
					const start = day(d.get("start")), end = day(d.get("end"), true);
					if (start && end && start >= end) {
						fail("Choose an end date on or after the start.");
						return;
					}
					search({
						...Object.fromEntries(d),
						start,
						end
					});
				},
				onReset: () => search({}),
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						name: "term",
						"aria-label": "Message or filename",
						className: field + " w-full",
						placeholder: "Message or filename",
						maxLength: 125
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("select", {
						name: "kind",
						"aria-label": "Type",
						className: field,
						children: [
							"Messages",
							"Files",
							"Images",
							"Video",
							"Audio"
						].map((v) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", { children: v }, v))
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
						name: "channel",
						className: field + " max-w-48",
						"aria-label": "Conversation",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
							value: "",
							children: "All conversations"
						}), state.channels.map((c) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
							value: c.id,
							children: channelTitle(state, c)
						}, c.id))]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						name: "author",
						"aria-label": "Sender",
						className: field + " w-28",
						placeholder: "Sender"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
						name: "scope",
						className: field,
						"aria-label": "Collection",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", { children: "All" }),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", { children: "Saved" }),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", { children: "Pinned" })
						]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", { children: ["From ", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						name: "start",
						type: "date",
						className: field
					})] }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", { children: ["To ", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						name: "end",
						type: "date",
						className: field
					})] }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						type: "submit",
						children: "Search"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
						type: "reset",
						className: "cursor-pointer px-2 text-ink-soft",
						children: "Clear"
					})
				]
			}),
			error ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }) : !rows ? "Searching…" : !rows.length ? "No matches. Try a different filter." : rows.map((m) => {
				const c = state.channels.find((c) => c.id === m.channel_id);
				return c && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
					onClick: () => open(m),
					className: "block w-full cursor-pointer rounded-md p-2 text-left hover:bg-ground",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "text-xs text-ink-soft",
							children: [
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", {
									className: "mr-2 text-ink",
									children: m.author
								}),
								channelTitle(state, c),
								" ·",
								" ",
								new Date(m.sent_at_ms).toLocaleString()
							]
						}),
						m.files && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "block wrap-anywhere text-blue",
							children: m.files
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							dir: "auto",
							className: "block line-clamp-2 wrap-anywhere",
							children: m.body
						})
					]
				}, m.id);
			}),
			rows?.length === 50 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				variant: "quiet",
				onClick: () => search({
					...query,
					before: rows.at(-1)?.id
				}),
				children: "Older results"
			})
		]
	});
}
export { Library as default };

//# sourceMappingURL=Library-CWyIj5yy.js.map