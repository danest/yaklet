// src/lib/support.ts
function draftSuggestion(body, ticketHint) {
	if (ticketHint !== void 0) return {
		ticket: ticketHint,
		text: body.trim()
	};
	const normalized = body.replace(/\r\n?/g, "\n").trim();
	const ids = new Set(normalized.match(/\bT-[a-zA-Z0-9_]+(?:-[a-zA-Z0-9_]+)*(?![\w-])/g));
	const blocks = normalized.match(/^(?:> ?[^\n]*(?:\n|$))+/gm);
	const quote = blocks?.length === 1 ? blocks[0].replace(/^> ?/gm, "").trim() : "";
	const ticket = ids.size === 1 ? [...ids][0] : "";
	return {
		text: quote || normalized,
		ticket: ticket.length <= 96 ? ticket : ""
	};
}
function money(p) {
	if (![
		"usd",
		"gbp",
		"eur",
		"aud",
		"cad"
	].includes(p.currency)) return p.amount + " " + p.currency.toUpperCase() + " minor units";
	return new Intl.NumberFormat("en-US", {
		style: "currency",
		currency: p.currency,
		currencyDisplay: "code"
	}).format(p.amount / 100);
}
async function request(workspace, body) {
	const response = await fetch("/api/workspaces/" + encodeURIComponent(workspace) + "/support", {
		method: "POST",
		headers: { "Content-Type": "application/json" },
		body: JSON.stringify(body)
	});
	const data = await response.json().catch(() => null);
	if (!response.ok || !data) throw Error(data?.error ?? "Support is unavailable.");
	return data;
}
export { money as n, request as r, draftSuggestion as t };

//# sourceMappingURL=support-QvuVJRQ0.js.map