import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { t as client } from "./knowledge-B70F5viN.js";
import { t as Editor } from "./Documents-DJyoOOrl.js";
import { $ as Button, it as Problem } from "./router-DQ6Pf5U2.js";
// src/components/knowledge/ThreadCapture.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
function ThreadCapture({ workspace, channel, messages, close, saved }) {
	const dialog = (0, import_react.useRef)(null);
	const [library, setLibrary] = (0, import_react.useState)();
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [error, setError] = (0, import_react.useState)("");
	const [seed] = (0, import_react.useState)(() => ({
		body: messages.filter((m) => m.body).map((m) => `**${m.author}**\n\n${m.body}`).join("\n\n"),
		note: `From #${channel} · thread ${messages[0].id}`
	}));
	(0, import_react.useEffect)(() => {
		const el = dialog.current;
		el.showModal();
		let live = true;
		client(workspace, "company")("list").then((d) => {
			if (live) setLibrary(d);
		}).catch((e) => {
			if (live) setError(e.message);
		});
		return () => {
			live = false;
			el.close();
		};
	}, [workspace]);
	async function save(draft) {
		setBusy(true);
		try {
			await client(workspace, "company")("save", { draft });
			saved();
		} catch (e) {
			setError(e.message);
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("dialog", {
		"data-desk": true,
		ref: dialog,
		"aria-label": "Save thread to Knowledge",
		className: "m-auto max-h-[90dvh] w-[min(680px,95vw)] overflow-y-auto rounded-xl bg-paper p-5 text-ink backdrop:bg-black/30",
		onKeyDown: (e) => {
			if (e.key === "Escape") e.stopPropagation();
		},
		onCancel: (e) => {
			e.preventDefault();
			if (!busy) close();
		},
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("fieldset", {
			disabled: busy,
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }), library ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Editor, {
				scope: library.collections[0],
				seed,
				docs: library.documents,
				cancel: close,
				save
			}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				variant: "quiet",
				onClick: close,
				children: "Cancel"
			})]
		})
	});
}
export { ThreadCapture as default };

//# sourceMappingURL=ThreadCapture-bb3eRnDe.js.map