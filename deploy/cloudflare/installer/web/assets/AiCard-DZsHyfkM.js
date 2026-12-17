import { n as useRouter } from "./useSelector-mKQTJP4N.js";
import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { A as setAi, et as Card, it as Problem } from "./router-D89dcdth.js";
import { t as SOMETHING_WRONG } from "./messages-BH9_xdOK.js";
// src/components/AiCard.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
/**
* AI in a workspace: owners and admins turn it all off at once, or each
* part; everyone else sees what's on. Whoever runs the server can turn it
* off for every workspace, and then nothing here turns it on.
*/
function AiCard({ workspaceId, ai, manager }) {
	const router = useRouter();
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	const agents = ai.features.agents !== false;
	const voice = ai.features.voice !== false;
	async function change(set) {
		setBusy(true);
		setProblem("");
		try {
			const result = await setAi({ data: {
				workspaceId,
				...set
			} });
			if (!result.ok) return setProblem(result.error);
			await router.invalidate();
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	const state = agents && voice ? "On: agents, and talking instead of typing." : agents ? "Agents are on; talking instead of typing is off." : voice ? "Agents are off; talking instead of typing is on." : "Off: no agents, and no talking instead of typing.";
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: "AI"
		}),
		ai.server_off ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "mt-0.5 text-sm text-ink-soft",
			children: "Whoever runs this server has turned AI off for every workspace on it: no agents, and no talking instead of typing."
		}) : !manager ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "mt-0.5 text-sm text-ink-soft",
			"data-ai-state": true,
			children: state
		}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("fieldset", {
			className: "mt-2 space-y-1 text-sm",
			disabled: busy,
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("legend", {
					className: "sr-only",
					children: "AI features"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Switch, {
					checked: agents || voice,
					onChange: () => void change({
						agents: !(agents || voice),
						voice: !(agents || voice)
					}),
					title: "AI features",
					text: "Everything below. Off, nobody here sees or uses AI."
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "space-y-1 pl-6",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Switch, {
						checked: agents,
						onChange: () => void change({ agents: !agents }),
						title: "Agents",
						text: "Agents people add, and what they use: models, web search, their tools and the vault."
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Switch, {
						checked: voice,
						onChange: () => void change({ voice: !voice }),
						title: "Talking instead of typing",
						text: "In the desktop app, where Whisper writes down what’s said on each computer, with its voice messages."
					})]
				}),
				!agents && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "pt-1 text-[13px] text-ink-soft",
					children: "With agents off, what they use is out of sight: TinyFish, models and other keys stay as they were set up, for when they’re back."
				})
			]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] });
}
function Switch({ checked, onChange, title, text }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
		className: "flex cursor-pointer items-start gap-2.5 rounded-lg px-1 py-1 hover:bg-blue-tint",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
			type: "checkbox",
			className: "mt-1",
			checked,
			onChange
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
			className: "block font-semibold",
			children: title
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
			className: "block text-ink-soft",
			children: text
		})] })]
	});
}
export { AiCard as t };

//# sourceMappingURL=AiCard-DZsHyfkM.js.map