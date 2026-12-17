import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { t as require_react_dom } from "./react-dom-BNm-7-n8.js";
import { $ as Button, it as Problem, q as messagePath } from "./router-DQ6Pf5U2.js";
import { A as channelTitle, D as reviewable, E as eligibleAgents, N as useChat, O as Later, T as ReviewDialog, Y as team } from "./w._workspaceId.index-_froopRk.js";
// src/components/chat/MessageTools.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_react_dom = require_react_dom();
var import_jsx_runtime = require_jsx_runtime();
function MessageTools({ chat, message, quote, close }) {
	const dialog = (0, import_react.useRef)(null), state = useChat(chat);
	const [to, set] = (0, import_react.useState)(""), [error, fail] = (0, import_react.useState)("");
	const [asking, ask] = (0, import_react.useState)();
	const [later, schedule] = (0, import_react.useState)(false);
	const [mode, change] = (0, import_react.useState)("");
	async function update(action) {
		try {
			const r = await team(chat.workspaceId, "inbox", {
				action,
				id: message.id,
				channel: message.channel_id
			});
			change(r.mode);
			if (action === "unread") done("Marked unread in Inbox.");
		} catch (e) {
			fail(String(e));
		}
	}
	(0, import_react.useEffect)(() => {
		update("status");
	}, []);
	const url = location.origin + messagePath(chat.workspaceId, message);
	const targets = state.channels.filter((c) => !c.archived && !state.left.has(c.id) && !c.shared_with?.length);
	(0, import_react.useEffect)(() => {
		const d = dialog.current;
		d.showModal();
		return () => d.close();
	}, []);
	function done(text) {
		chat.showNotice(text);
		close();
	}
	if (asking) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(ReviewDialog, {
		chat,
		state,
		source: message,
		initialMode: asking,
		seed: quote || message.body,
		close
	});
	if (later) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Later, {
		chat,
		channel: message.channel_id,
		target: message.id,
		onDoneCancel: close,
		onDone: close
	});
	return (0, import_react_dom.createPortal)(/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("dialog", {
		ref: dialog,
		"data-desk": true,
		"aria-label": "Message actions",
		onCancel: close,
		onClick: (e) => e.stopPropagation(),
		onKeyDown: (e) => e.stopPropagation(),
		className: "m-auto w-[min(94vw,410px)] max-h-[88dvh] space-y-3 overflow-auto rounded-xl bg-paper p-4 text-ink shadow-xl backdrop:bg-black/35",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
				className: "flex items-center justify-between",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", {
					className: "text-sm",
					children: "Message actions"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "quiet",
					onClick: close,
					children: "Close"
				})]
			}),
			reviewable(state, message) && eligibleAgents(state).length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-wrap gap-2",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "plain",
					onClick: () => ask("Ask"),
					children: quote ? "Ask privately about selection" : "Ask privately"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "plain",
					onClick: () => ask("Draft"),
					children: "Draft customer reply"
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex items-center gap-2",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					"aria-label": "Message link",
					className: "min-w-0 flex-1 rounded-md bg-ground p-2",
					readOnly: true,
					value: url,
					onFocus: (e) => e.target.select()
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "plain",
					onClick: async () => {
						try {
							await navigator.clipboard.writeText(url);
							done("Link copied.");
						} catch {
							fail("Select the link to copy it manually.");
						}
					},
					children: "Copy link"
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-xs text-ink-soft",
				children: "Only people with access can open this link. Forwarding sends the link alone."
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex items-center gap-2",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
					"aria-label": "Forward to",
					className: "min-h-9 min-w-0 flex-1 rounded-md border border-line bg-paper px-2",
					value: to,
					onChange: (e) => set(e.target.value),
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
						value: "",
						children: "Forward to…"
					}), targets.map((c) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("option", {
						value: c.id,
						children: [c.kind === "direct" ? "" : "#", channelTitle(state, c)]
					}, c.id))]
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					disabled: !targets.some((c) => c.id === to) || state.connection !== "open",
					onClick: () => {
						if (chat.get().attachments[to]?.length) return fail("Clear pending uploads in that conversation first.");
						if (chat.send(to, url)) done("Link sent.");
						else fail("Could not send this link.");
					},
					children: "Forward"
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-wrap items-center justify-between gap-2 border-t border-line pt-2",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "quiet",
					onClick: () => update("unread"),
					children: "Mark unread in Inbox"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
					className: "min-h-8 bg-paper",
					"aria-label": "Thread in Inbox",
					value: mode,
					disabled: !mode,
					onChange: (e) => update(e.target.value),
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
							value: "auto",
							children: "Thread · Automatic"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
							value: "follow",
							children: "Follow thread"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
							value: "mute",
							children: "Mute replies"
						})
					]
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				variant: "quiet",
				onClick: () => schedule(true),
				children: "Remind me"
			}),
			error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error })
		]
	}), document.body);
}
export { MessageTools as default };

//# sourceMappingURL=MessageTools-rbMJ38Kz.js.map