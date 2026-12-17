import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { $ as Button, et as Card, it as Problem } from "./router-D89dcdth.js";
import { n as input, t as flow } from "./workflows-Ad3af5Bu.js";
// src/components/workflows/Run.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
function Run({ workspace, catalog, suggestion }) {
	const [id, choose] = (0, import_react.useState)(suggestion?.id ?? "");
	const item = catalog.items.find((i) => i.connector.id === id) ?? (suggestion ? void 0 : catalog.items[0]);
	if (!catalog.items.length) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Card, { children: "No connections available. Ask a workspace manager for access." });
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
		className: "space-y-3",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
			className: "block font-semibold",
			children: ["Action", /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
				className: input + " mt-1 block w-full font-normal",
				value: item?.connector.id ?? "",
				onChange: (e) => choose(e.target.value),
				children: [suggestion && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
					value: "",
					disabled: true,
					children: "Choose an action"
				}), catalog.items.map(({ connector: c }) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("option", {
					value: c.id,
					children: [
						c.name,
						" · ",
						c.button
					]
				}, c.id))]
			})]
		}), item && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(RecordAction, {
			initial: suggestion?.record ?? item.connector.example,
			workspace,
			item,
			demo: catalog.mode === "demo"
		}, item.connector.id)]
	});
}
function RecordAction({ initial, workspace, item, demo }) {
	const { connector: c } = item;
	const [record, set] = (0, import_react.useState)(initial);
	const [result, show] = (0, import_react.useState)();
	const [busy, wait] = (0, import_react.useState)(false);
	const [error, problem] = (0, import_react.useState)("");
	const [confirm, ask] = (0, import_react.useState)(false);
	const [state, finish] = (0, import_react.useState)("");
	async function simulate() {
		wait(true);
		problem("");
		finish("");
		ask(false);
		try {
			const { state } = await flow(workspace, "simulate_event", {
				connector: c.id,
				record: record.trim()
			});
			finish(state === "queued" ? "Added to Inbox" : state === "filtered" ? "Status did not match" : "Event monitoring is off");
		} catch (e) {
			problem(e.message);
		} finally {
			wait(false);
		}
	}
	async function check(run = false, target = record) {
		wait(true);
		problem("");
		ask(false);
		finish("");
		try {
			const params = {
				connector: c.id,
				record: target.trim()
			};
			if (run) finish((await flow(workspace, "run", {
				...params,
				confirmed: true,
				preview: result?.preview
			})).state);
			else show(await flow(workspace, "lookup", params));
		} catch (e) {
			problem(e.message);
			show(void 0);
		} finally {
			wait(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
			onSubmit: (e) => {
				e.preventDefault();
				check();
			},
			className: "flex flex-wrap items-end gap-2",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "min-w-36 flex-1 font-semibold",
				children: ["Record ID", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					className: input + " mt-1 block w-full font-normal",
					value: record,
					disabled: busy,
					onChange: (e) => {
						set(e.target.value);
						show(void 0);
						ask(false);
						problem("");
						finish("");
					},
					required: true
				})]
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				variant: result ? "plain" : "primary",
				disabled: busy || !record.trim(),
				children: busy ? "Checking…" : result ? "Refresh" : "Check record"
			})]
		}),
		demo && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "flex flex-wrap items-center gap-2 text-xs text-ink-soft",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				variant: "quiet",
				disabled: busy,
				onClick: () => {
					const [prefix, suffix] = record.split("-");
					const next = prefix === c.example.split("-")[0] && Number(suffix) >= 1e3 && Number(suffix) < 1999 ? Number(suffix) + 1 : 1e3;
					const target = c.example.split("-")[0] + "-" + next;
					set(target);
					show(void 0);
					check(false, target);
				},
				children: "Next sample →"
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [c.name, " · 1,000 sample records"] })]
		}),
		demo && item.rule.monitor && item.permission === "manage" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
			variant: "quiet",
			disabled: busy || !record.trim(),
			onClick: simulate,
			children: "Simulate incoming event"
		}),
		state && !result && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			role: "status",
			children: state
		}),
		error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
		result && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "space-y-2 rounded-md bg-ground p-3 wrap-anywhere",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex flex-wrap justify-between gap-1 text-xs text-ink-soft",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [
						c.name,
						" · ",
						result.record.id
					] }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: ["Checked ", new Date(result.checked).toLocaleTimeString()] })]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "font-semibold text-[15px]",
					children: result.record.title
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: result.record.status }),
				result.rule.note && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "font-semibold",
					children: result.rule.note
				}),
				!result.eligible ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: result.rule.paused ? "This action is paused." : "Requires status “" + result.rule.status + "”." }) : state ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("strong", {
					role: "status",
					className: "block text-emerald-800",
					children: [
						c.button,
						" · ",
						state
					]
				}) : item.permission === "read" ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "View only" }) : confirm ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "space-y-2",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", { children: [
						result.rule.approval ? "Ask a manager to approve" : demo ? "Simulate" : "Confirm",
						" ",
						"“",
						c.button,
						"” for ",
						result.record.id,
						"?"
					] }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex flex-wrap gap-3",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							disabled: busy,
							onClick: () => check(true),
							children: result.rule.approval ? "Request approval" : demo ? "Simulate action" : "Confirm action"
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							variant: "quiet",
							onClick: () => ask(false),
							children: "Cancel"
						})]
					})]
				}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					disabled: busy,
					onClick: () => ask(true),
					children: c.button
				})
			]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
			className: "text-xs text-ink-soft",
			children: [
				item.group,
				" ·",
				" ",
				demo ? "Sample records only. Nothing leaves Yaklet." : "Your connector checks the record again before submission."
			]
		})
	] });
}
export { Run as t };

//# sourceMappingURL=Run-DvRtubeY.js.map