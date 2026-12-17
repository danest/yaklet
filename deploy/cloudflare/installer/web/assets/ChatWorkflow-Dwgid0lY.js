import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { t as require_react_dom } from "./react-dom-BNm-7-n8.js";
import { $ as Button, it as Problem } from "./router-D89dcdth.js";
import { i as suggestRecord, t as flow } from "./workflows-Ad3af5Bu.js";
import { t as Run } from "./Run-DvRtubeY.js";
// src/components/workflows/ChatWorkflow.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_react_dom = require_react_dom();
var import_jsx_runtime = require_jsx_runtime();
function ChatWorkflow({ body, workspace, close }) {
	const dialog = (0, import_react.useRef)(null);
	const [catalog, set] = (0, import_react.useState)();
	const [problem, error] = (0, import_react.useState)("");
	const [task, edit] = (0, import_react.useState)(body.trim().replace(/\s+/g, " ").slice(0, 200));
	const [busy, wait] = (0, import_react.useState)(false);
	const [done, finish] = (0, import_react.useState)(false);
	const [personal, toggle] = (0, import_react.useState)(false);
	(0, import_react.useEffect)(() => {
		const el = dialog.current;
		el.showModal();
		let active = true;
		flow(workspace, "list").then((v) => {
			if (active) set(v);
		}).catch((e) => {
			if (active) error(e.message);
		});
		return () => {
			active = false;
			el.close();
		};
	}, [workspace]);
	async function save() {
		wait(true);
		error("");
		try {
			await flow(workspace, "task", {
				task,
				days: 1
			});
			finish(true);
		} catch (e) {
			error(e.message);
		} finally {
			wait(false);
		}
	}
	return (0, import_react_dom.createPortal)(/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("dialog", {
		"data-desk": true,
		"data-chat-flow": true,
		"aria-label": "Start a workflow",
		ref: dialog,
		onKeyDown: (e) => e.stopPropagation(),
		onCancel: close,
		onClick: (e) => e.stopPropagation(),
		className: "m-auto max-h-[90dvh] w-[min(640px,94vw)] space-y-4 overflow-y-auto rounded-xl bg-paper p-4 text-sm text-ink shadow-xl backdrop:bg-slate-950/40",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-wrap items-center gap-3",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
					className: "mr-auto text-base font-semibold",
					children: "From this message"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "quiet",
					onClick: close,
					children: "Close"
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "flex flex-wrap gap-4 border-b border-blue-tint",
				children: ["Run a workflow", "Save a task"].map((tab, i) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
					className: "cursor-pointer border-b-2 pb-2 font-semibold " + (personal === !!i ? "border-blue text-blue" : "border-transparent text-ink-soft"),
					"aria-pressed": personal === !!i,
					onClick: () => toggle(!!i),
					children: tab
				}, tab))
			}),
			problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem }),
			personal ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "space-y-3",
				children: done ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					role: "status",
					children: "Added to your private inbox. Due tomorrow."
				}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
						className: "block font-semibold",
						children: ["Private follow-up", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("textarea", {
							className: "mt-2 block min-h-24 w-full rounded-lg border border-field p-3 font-normal",
							value: task,
							onChange: (e) => edit(e.target.value),
							maxLength: 240
						})]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
						className: "text-xs text-ink-soft",
						children: "Save a copy in your own inbox. Leave out sensitive details."
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						disabled: !task.trim(),
						busy,
						onClick: save,
						children: "Add for tomorrow"
					})
				] })
			}) : catalog && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Run, {
				workspace,
				catalog,
				suggestion: suggestRecord(body, catalog)
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-xs text-ink-soft",
				children: "Nothing is posted back to this conversation."
			})
		]
	}), document.body);
}
export { ChatWorkflow as default };

//# sourceMappingURL=ChatWorkflow-Dwgid0lY.js.map