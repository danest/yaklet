import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { $ as Button, it as Problem } from "./router-D89dcdth.js";
import { K as team, j as humanSize } from "./w._workspaceId.index-CC7RwVBZ.js";
// src/components/chat/Usage.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
function Usage({ workspace, back }) {
	const [stats, set] = (0, import_react.useState)(), [error, fail] = (0, import_react.useState)(""), [revision, refresh] = (0, import_react.useState)(0);
	(0, import_react.useEffect)(() => {
		let active = true;
		fail("");
		team(workspace, "usage", {}).then((r) => {
			if (active) set(r);
		}).catch((e) => {
			if (active) fail(e.message);
		});
		return () => {
			active = false;
		};
	}, [workspace, revision]);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("section", {
		className: "min-h-0 flex-1 overflow-auto p-4 text-[13px]",
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "max-w-2xl space-y-4",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
				className: "flex items-center gap-2",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
						className: "md:hidden",
						onClick: back,
						children: "‹ Back"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
						className: "mr-auto text-base font-semibold",
						children: "Usage & setup"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						variant: "quiet",
						onClick: () => refresh((n) => n + 1),
						children: "Refresh"
					})
				]
			}), error ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }) : !stats ? "Loading…" : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("dl", {
					className: "grid grid-cols-2 gap-y-3 sm:grid-cols-4",
					children: Object.entries({
						Messages: stats.messages.toLocaleString(),
						"Active channels": stats.channels.toLocaleString(),
						Attachments: stats.attachments.toLocaleString(),
						"Attached data": humanSize(stats.bytes)
					}).map(([name, v]) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("dt", {
						className: "text-xs text-ink-soft",
						children: name
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("dd", {
						className: "text-xl font-semibold tabular-nums",
						children: v
					})] }, name))
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
					className: "text-ink-soft",
					children: [
						"Includes private conversations and",
						" ",
						stats.history.toLocaleString(),
						" imported Slack messages. Check provider dashboards for total storage, requests, model usage and charges."
					]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
					className: "border-t border-line pt-3 font-semibold",
					children: "Server configuration"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("dl", {
					className: "space-y-2",
					children: Object.entries({
						"Sign-up": stats.hosted ? "Public service" : "Single team",
						"Web address": stats.app ? "Configured" : "APP_URL missing",
						"Sign-in email": stats.email ? "Sender configured" : "No sender configured",
						"Background alerts": stats.push ? "Keys configured" : "Setup required",
						"AI features": stats.ai_disabled ? "Disabled on server" : "Workspace controlled",
						...!stats.hosted ? { "Owner setup link": stats.setup ? "Configured" : "No setup token" } : {}
					}).map(([k, v]) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex justify-between gap-3",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("dt", { children: k }), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("dd", {
							className: "text-right text-ink-soft",
							children: v
						})]
					}, k))
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("details", {
					className: "border-t border-line pt-3",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("summary", {
						className: "cursor-pointer font-semibold",
						children: "Start with a small team"
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("ol", {
						className: "mt-3 list-decimal space-y-2 pl-4 text-ink-soft",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: "For self-hosting, set HOSTED to false and keep SETUP_TOKEN private. Set APP_URL to the deployed web address." }),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: "Invite one teammate in People. Test a private channel before importing public history." }),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: "Use Import Slack to preview channels. Confirm the history and timestamps with your teammate." }),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: "Enable AI in Settings only if you need it. Test alerts on a locked phone before relying on them." })
						]
					})]
				})
			] })]
		})
	});
}
export { Usage as default };

//# sourceMappingURL=Usage-BETHyU-i.js.map