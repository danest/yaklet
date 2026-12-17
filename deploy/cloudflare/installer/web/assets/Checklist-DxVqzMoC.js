import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { J as visibleTo, Y as team, z as managesPeople } from "./w._workspaceId.index-_froopRk.js";
import { $ as Button, it as Problem } from "./router-DQ6Pf5U2.js";
// src/components/chat/Checklist.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
function Checklist({ workspace, channel, state, close }) {
	const [rows, set] = (0, import_react.useState)([]), [error, fail] = (0, import_react.useState)(""), [busy, lock] = (0, import_react.useState)(false);
	const revision = (0, import_react.useRef)(0);
	const members = Object.values(state.people).filter((p) => !p.guest && !p.app && !p.removed && !p.external && !p.agent && visibleTo(channel, p.user_id));
	const manager = managesPeople(state.people[state.me ?? ""]?.role);
	async function request(action = "list", extra = {}) {
		const rev = ++revision.current;
		if (action !== "list") lock(true);
		try {
			const items = await team(workspace, "checklist", {
				channel: channel.id,
				action,
				...extra
			});
			if (rev === revision.current) {
				set(items);
				fail("");
			}
			return true;
		} catch (e) {
			if (rev === revision.current) fail(String(e));
			return false;
		} finally {
			if (action !== "list") lock(false);
		}
	}
	(0, import_react.useEffect)(() => {
		request();
		const timer = setInterval(() => {
			if (!document.hidden) request();
		}, 15e3);
		return () => clearInterval(timer);
	}, []);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("section", {
		className: "max-h-[48dvh] overflow-auto border-b border-line px-4 py-2 text-[13px]",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
				className: "flex items-center gap-2",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: "Channel checklist" }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
						className: "mr-auto text-ink-soft",
						children: [
							rows.filter((r) => r.done).length,
							" of ",
							rows.length,
							" done"
						]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						variant: "quiet",
						onClick: close,
						children: "Close"
					})
				]
			}),
			rows.map((r) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex items-center gap-2 py-1",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
						className: "flex min-w-0 flex-1 items-center gap-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
							type: "checkbox",
							checked: !!r.done,
							disabled: busy || channel.archived,
							onChange: (e) => void request("check", {
								id: r.id,
								done: e.target.checked
							})
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "wrap-anywhere " + (r.done ? "text-ink-soft line-through" : ""),
							children: r.title
						})]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "text-xs text-ink-soft",
						children: state.people[r.assignee]?.name ?? "Unassigned"
					}),
					!channel.archived && (r.creator === state.me || manager) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
						disabled: busy,
						"aria-label": "Remove " + r.title,
						className: "cursor-pointer px-2 text-ink-soft hover:text-coral",
						onClick: () => void request("remove", { id: r.id }),
						children: "×"
					})
				]
			}, r.id)),
			error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
			!channel.archived && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
				className: "mt-2 flex flex-wrap gap-2",
				onSubmit: async (e) => {
					e.preventDefault();
					const form = e.currentTarget;
					if (await request("add", Object.fromEntries(new FormData(form)))) form.reset();
				},
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						name: "title",
						"aria-label": "New task",
						required: true,
						maxLength: 240,
						disabled: busy,
						placeholder: "Add a task for this channel…",
						className: "min-w-36 flex-1 rounded-md bg-ground p-2"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
						name: "assignee",
						"aria-label": "Assign to",
						className: "max-w-40 rounded-md bg-ground px-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
							value: "",
							children: "Unassigned"
						}), members.map((m) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
							value: m.user_id,
							children: m.name
						}, m.user_id))]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						type: "submit",
						disabled: busy,
						children: "Add"
					})
				]
			})
		]
	});
}
export { Checklist as default };

//# sourceMappingURL=Checklist-DxVqzMoC.js.map