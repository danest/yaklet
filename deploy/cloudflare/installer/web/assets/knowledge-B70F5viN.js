// src/lib/knowledge.ts
function client(workspace, collection) {
	return async (action, fields) => {
		const response = await fetch(`/api/workspaces/${encodeURIComponent(workspace)}/knowledge`, {
			method: "POST",
			headers: { "Content-Type": "application/json" },
			body: JSON.stringify({
				...fields,
				action,
				collection
			})
		});
		const data = await response.json().catch(() => null);
		if (!response.ok || data === null) throw new Error(data?.error ?? "Couldn’t reach the library. Please try again.");
		return data;
	};
}
var due = (d) => d.updated_ms + d.review_days * 864e5;
var date = (ms) => new Date(ms).toLocaleDateString(void 0, {
	year: "numeric",
	month: "short",
	day: "numeric"
});
export { date as n, due as r, client as t };

//# sourceMappingURL=knowledge-B70F5viN.js.map