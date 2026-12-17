import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { t as require_react_dom } from "./react-dom-BNm-7-n8.js";
import { $ as Button, it as Problem } from "./router-DQ6Pf5U2.js";
import { r as request, t as draftSuggestion } from "./support-QvuVJRQ0.js";
import { i as ReplyEditor, t as Conversation } from "./Tickets-C8mjiYKa.js";
// src/components/support/ChatDraft.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_react_dom = require_react_dom();
var import_jsx_runtime = require_jsx_runtime();
function ChatDraft({ workspace, body, ticketHint, close }) {
	const dialog = (0, import_react.useRef)(null);
	const [suggestion] = (0, import_react.useState)(() => draftSuggestion(body, ticketHint));
	const [reply, setReply] = (0, import_react.useState)(suggestion.text);
	const [query, setQuery] = (0, import_react.useState)(suggestion.ticket);
	const [entry, link] = (0, import_react.useState)();
	const [error, problem] = (0, import_react.useState)("");
	const [busy, wait] = (0, import_react.useState)(false);
	(0, import_react.useEffect)(() => {
		const el = dialog.current;
		el.showModal();
		return () => el.close();
	}, []);
	async function lookup() {
		wait(true);
		problem("");
		try {
			const ticket = await request(workspace, {
				action: "ticket",
				query: query.trim()
			});
			if (ticket.ticket?.id !== query.trim()) throw Error("Ticket unavailable.");
			link(ticket);
		} catch (e) {
			problem(e.message);
		} finally {
			wait(false);
		}
	}
	return (0, import_react_dom.createPortal)(/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("dialog", {
		"data-desk": true,
		ref: dialog,
		"aria-label": "Private reply draft",
		onCancel: close,
		onKeyDown: (e) => e.stopPropagation(),
		onClick: (e) => e.stopPropagation(),
		className: "m-auto max-h-[92dvh] w-[min(680px,94vw)] overflow-y-auto rounded-xl bg-paper text-sm text-ink shadow-xl backdrop:bg-slate-950/40",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
			className: "sticky top-0 z-10 flex items-center gap-3 bg-paper px-4 pt-4 pb-1",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "mr-auto",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
					className: "text-base font-semibold",
					children: "Private reply draft"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-xs text-ink-soft",
					children: "Only you can see these edits. Nothing is posted to chat."
				})]
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				variant: "quiet",
				onClick: close,
				children: "Close"
			})]
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "space-y-3 p-4",
			children: entry ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-wrap items-center justify-between gap-2",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("strong", { children: ["Linked to ", entry.ticket.id] }), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "quiet",
					onClick: () => link(void 0),
					children: "Change ticket"
				})]
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Conversation, {
				workspace,
				entry,
				chatDraft: {
					reply,
					setReply
				}
			}, entry.ticket.id)] }) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "space-y-2",
				children: [suggestion.text === body.trim().replace(/\r\n?/g, "\n") && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-xs text-ink-soft",
					children: "This is the full agent answer. Remove any internal notes before sharing."
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(ReplyEditor, {
					text: reply,
					setText: setReply
				})]
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
				className: "space-y-2",
				onSubmit: (e) => {
					e.preventDefault();
					lookup();
				},
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("label", {
						htmlFor: "support-ticket-id",
						className: "font-semibold",
						children: "Link a support ticket"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
						className: "text-ink-soft",
						children: "Check the recipient and order before using any connected actions."
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex flex-wrap gap-3",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
							id: "support-ticket-id",
							disabled: busy,
							className: "min-h-10 min-w-36 flex-1 rounded-lg border border-line bg-paper px-3",
							placeholder: "Ticket ID, e.g. T-412",
							value: query,
							maxLength: 96,
							onChange: (e) => {
								problem("");
								setQuery(e.target.value);
							}
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							busy,
							disabled: !query.trim(),
							children: "Load ticket"
						})]
					}),
					error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error })
				]
			})] })
		})]
	}), document.body);
}
export { ChatDraft };

//# sourceMappingURL=ChatDraft-DqOzYyJ7.js.map