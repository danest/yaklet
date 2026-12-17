import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { Y as team } from "./w._workspaceId.index-_froopRk.js";
import { $ as Button, it as Problem } from "./router-DQ6Pf5U2.js";
// src/lib/slack.ts
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
async function previewSlack(files) {
	if (files.reduce((s, f) => s + f.size, 0) > 0x6400000) throw Error("Select an export folder under 100 MB.");
	const path = (f) => f.webkitRelativePath.split("/").slice(1).join("/");
	const read = async (f) => {
		const rows = JSON.parse(await f.text());
		if (!Array.isArray(rows)) throw Error("Expected a Slack export.");
		return rows;
	};
	const manifest = files.find((f) => path(f) === "channels.json");
	if (!manifest) throw Error("Select the extracted folder containing channels.json.");
	const people = files.find((f) => path(f) === "users.json");
	const names = /* @__PURE__ */ new Map();
	if (people) for (const u of await read(people)) names.set(u.id, String(u.profile?.display_name || u.real_name || u.name || u.id));
	const rooms = [];
	let skipped = 0, attachments = 0;
	for (const c of await read(manifest)) {
		if (!/^C[A-Z0-9]+$/.test(c.id) || c.is_private || c.is_im || c.is_mpim || !c.name || c.name.includes("/")) continue;
		const records = /* @__PURE__ */ new Map();
		for (const f of files) {
			const [folder, date, ...rest] = path(f).split("/");
			if (rest.length || folder !== c.name || !/^\d{4}-\d{2}-\d{2}\.json$/.test(date)) continue;
			for (const v of await read(f)) {
				attachments += v.files?.length || 0;
				if (v.type !== "message" || v.subtype && ![
					"bot_message",
					"file_share",
					"thread_broadcast"
				].includes(v.subtype) || !/^\d{10}\.\d{6}$/.test(v.ts) || !v.text?.trim() || records.has(v.ts)) {
					skipped++;
					continue;
				}
				const body = String(v.text).replace(/<@(\w+)>/g, (_, id) => "@" + (names.get(id) || id));
				if ([...body].length > 4e3) {
					skipped++;
					continue;
				}
				records.set(v.ts, {
					ts: v.ts,
					parent: v.thread_ts === v.ts ? void 0 : v.thread_ts,
					body,
					author: [...String(names.get(v.user) || v.username || v.user || "Unknown")].slice(0, 60).join("")
				});
			}
		}
		const rows = Array.from(records.values()).sort((a, b) => a.ts.localeCompare(b.ts)).filter((r) => {
			if (!r.parent || r.parent < r.ts && records.has(r.parent) && !records.get(r.parent)?.parent) return true;
			skipped++;
			return false;
		});
		if (rows.length) rooms.push({
			source: c.id,
			name: c.name,
			rows
		});
	}
	return {
		rooms,
		skipped,
		attachments
	};
}
// src/components/chat/Migration.tsx
var import_jsx_runtime = require_jsx_runtime();
function Migration({ workspace, back }) {
	const [data, set] = (0, import_react.useState)(), [error, fail] = (0, import_react.useState)(""), [status, say] = (0, import_react.useState)(""), [busy, lock] = (0, import_react.useState)(false), [selected, pick] = (0, import_react.useState)([]);
	async function run() {
		if (!data) return;
		lock(true);
		fail("");
		let count = 0;
		try {
			for (const { source, name, rows } of data.rooms) {
				if (!selected.includes(source)) continue;
				for (let i = 0; i < rows.length;) {
					let end = Math.min(i + 40, rows.length);
					while (end > i + 1 && new TextEncoder().encode(JSON.stringify(rows.slice(i, end))).length > 6e4) end--;
					say("Importing #" + name + " · " + i + " of " + rows.length);
					const r = await team(workspace, "migration", {
						source,
						name,
						rows: rows.slice(i, end)
					});
					count += r.added;
					i = end;
				}
			}
			say(count + " messages added. Reload the workspace to see the history.");
			set(void 0);
		} catch (e) {
			fail(String(e));
			say("Reselect the same channels to resume. Existing timestamps are skipped.");
		} finally {
			lock(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("section", {
		className: "min-h-0 flex-1 overflow-auto p-5 text-[13px]",
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "max-w-xl space-y-4",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
					onClick: back,
					className: "md:hidden",
					children: "‹ Back"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
					className: "text-base font-semibold",
					children: "Import from Slack"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "Unzip a public channel export, then choose the folder containing channels.json. Preview up to 100 MB on this device." }),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-ink-soft",
					children: "Selected history becomes visible to everyone in this workspace in new public channels prefixed with #slack-. Names are labeled (Slack). No new accounts or invitations."
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					disabled: busy,
					type: "file",
					webkitdirectory: "",
					multiple: true,
					className: "w-full file:mr-3 file:cursor-pointer file:rounded-md file:bg-ground file:px-3 file:py-2",
					onChange: async (e) => {
						const files = Array.from(e.target.files ?? []);
						e.target.value = "";
						set(void 0);
						pick([]);
						say("");
						fail("");
						lock(true);
						try {
							set(await previewSlack(files));
						} catch (e) {
							fail(String(e));
						} finally {
							lock(false);
						}
					}
				}),
				data && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", { children: [
						data.rooms.length,
						" public channels · ",
						data.skipped,
						" unsupported or duplicate messages · ",
						data.attachments,
						" files excluded"
					] }),
					data.rooms.map((c) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
						className: "flex items-center gap-2",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
								disabled: busy,
								type: "checkbox",
								checked: selected.includes(c.source),
								onChange: (e) => pick(e.target.checked ? [...selected, c.source] : selected.filter((id) => id !== c.source))
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("strong", { children: ["#", c.name] }),
							c.rows.length,
							" messages ·",
							" ",
							Array.from(new Set(c.rows.map((r) => r.author))).slice(0, 3).join(", ")
						]
					}, c.source)),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						disabled: busy || !selected.length,
						onClick: run,
						children: "Import selected channels"
					})
				] }),
				error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					role: "status",
					children: status
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-xs text-ink-soft",
					children: "Private channels, DMs, file contents, edits, reactions, and messages over 4,000 characters are excluded. Use exports from one Slack workspace. Repeating an import skips previously imported messages."
				})
			]
		})
	});
}
export { Migration as default };

//# sourceMappingURL=Migration-CvYfguvl.js.map