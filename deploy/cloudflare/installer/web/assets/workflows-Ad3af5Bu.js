// src/lib/workflows.ts
async function flow(workspace, action, fields = {}) {
	const res = await fetch("/api/workspaces/" + encodeURIComponent(workspace) + "/workflows", {
		method: "POST",
		headers: { "Content-Type": "application/json" },
		body: JSON.stringify({
			...fields,
			action
		})
	});
	const data = await res.json().catch(() => null);
	if (!res.ok || !data) throw Error(data?.error ?? "Unable to open workflows.");
	return data;
}
var input = "min-h-10 min-w-0 rounded-lg border border-field bg-paper px-3 text-sm";
function recordIn(body) {
	const found = new Set(body.match(/(?<![\w-])[A-Z][A-Z0-9_]{1,19}-[0-9]{1,32}(?![\w-])/g));
	return found.size === 1 ? [...found][0] : "";
}
function suggestRecord(body, catalog) {
	const record = recordIn(body);
	if (!record) return {
		id: "",
		record: ""
	};
	const prefix = record.split("-")[0].toLowerCase();
	const matches = catalog.items.filter(({ connector: c }) => c.id.toLowerCase() === prefix || c.example.toLowerCase().startsWith(prefix + "-"));
	return {
		id: matches.length === 1 ? matches[0].connector.id : "",
		record
	};
}
export { suggestRecord as i, input as n, recordIn as r, flow as t };

//# sourceMappingURL=workflows-Ad3af5Bu.js.map