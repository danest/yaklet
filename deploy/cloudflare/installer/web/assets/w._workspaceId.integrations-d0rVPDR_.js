import { $ as Button, C as removeApp, D as removeWebhook, E as removeSecret, F as setSecret, L as setWebTools, M as setCloudflare, P as setModels, at as Link, b as newAppToken, d as addWebhook, et as Card, f as createApp, h as getBalances, it as Problem, j as setAppScopes, nt as Field, o as Route, rt as Page, w as removeCloudflare, x as newWebhookAddress } from "./router-DQ6Pf5U2.js";
import { n as useRouter } from "./useSelector-mKQTJP4N.js";
import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { t as AiCard } from "./AiCard-D-1SC5nC.js";
import { t as SOMETHING_WRONG } from "./messages-BH9_xdOK.js";
// src/lib/types.ts
var import_react = /* @__PURE__ */ __toESM(require_react());
var GATEWAY_NAMES = {
	open_router: "OpenRouter",
	vercel: "Vercel AI Gateway",
	cloudflare: "Cloudflare AI Gateway"
};
/** What an app's token may do, with what it means (APP_SCOPES). */
var APP_SCOPES = [
	["chat:write", "Post, change and delete its own messages"],
	["reactions:write", "Add and remove its reactions"],
	["channels:read", "See the channels it can see, and who's in them"],
	["channels:history", "Read messages in the channels it can see"],
	["users:read", "See the workspace's people"]
];
// src/routes/w.$workspaceId.integrations.tsx?tsr-split=component
var import_jsx_runtime = require_jsx_runtime();
/** Which gateway each model integration is. */
var GATEWAYS = {
	openrouter: "open_router",
	vercel: "vercel",
	"cloudflare-ai": "cloudflare"
};
var gatewayId = (gateway) => gateway === "open_router" ? "openrouter" : gateway === "vercel" ? "vercel" : "cloudflare-ai";
var KINDS = {
	apps: "API",
	tinyfish: "Web search",
	openrouter: "Models",
	vercel: "Models",
	"cloudflare-ai": "Models",
	"provided-models": "Models",
	cloudflare: "Sites",
	"other-keys": "Vault"
};
var ABOUT = {
	apps: "Your own tools and scripts post into channels: incoming webhooks that take Slack’s messages, and a bot token for an API shaped like Slack’s.",
	tinyfish: "Every agent here can search the web and read pages, whatever its owner has installed. Free within TinyFish’s daily allowance.",
	openrouter: "Agents here can use models from many companies with one OpenRouter key, paid from its credits.",
	vercel: "Agents here can use models from many companies with one key, paid from your Vercel team’s AI Gateway Credits.",
	"cloudflare-ai": "Agents here can use Workers AI models through your Cloudflare account’s AI Gateway.",
	"provided-models": "Agents here can use models without a key of your own, up to a monthly limit.",
	cloudflare: "Everyone sees what’s deployed in your company’s Cloudflare account, and agents can deploy Workers and Pages sites to it.",
	"other-keys": "Any other key or token agents use, given to them by a name their tools look for."
};
/** Each badge's letters and color. */
var BADGES = {
	apps: ["{ }", "#334155"],
	tinyfish: ["TF", "#0e7c86"],
	openrouter: ["OR", "#6d4ed8"],
	vercel: ["▲", "#111111"],
	"cloudflare-ai": ["AI", "#d9661e"],
	"provided-models": ["y", "#1f5fbf"],
	cloudflare: ["CF", "#f38020"],
	"other-keys": ["🔑", "#51607a"]
};
/** The vault's names for the Cloudflare integration's token and account. */
var CLOUDFLARE_TOKEN = "CLOUDFLARE_API_TOKEN";
var CLOUDFLARE_ACCOUNT = "CLOUDFLARE_ACCOUNT_ID";
var managesPeople = (role) => role === "owner" || role === "admin";
/** When something happened, as "Nov 22, 9:27 PM". */
var when = (ms) => new Date(ms).toLocaleString(void 0, {
	month: "short",
	day: "numeric",
	hour: "numeric",
	minute: "2-digit"
});
/** Tokens as people read them: 1.2M, 340k, 900. */
function tokens(n) {
	if (n >= 1e6) return `${(n / 1e6).toFixed(n >= 1e7 ? 0 : 1)}M`;
	if (n >= 1e3) return `${Math.round(n / 1e3)}k`;
	return String(n);
}
/** Dollars as people read them, with "under $0.01" for less. */
function dollars(n) {
	return n < .01 ? "under $0.01" : `$${n.toFixed(2)}`;
}
/** A key as it can be: printable ASCII, not the page that makes them. */
var looksLikeKey = (key) => /^[\x21-\x7e]{1,512}$/.test(key) && !key.includes("://");
/** Whether the workspace's agents are on: off, what they use is out of
* sight. */
var agentsOn = (data) => data.ai?.features.agents !== false;
/** Whether an integration is for agents: all but Cloudflare's sites and
* apps. */
var forAgents = (id) => id !== "cloudflare" && id !== "apps";
/** What's set up, from what the server said, in the order it's listed. */
function addedOf(data) {
	const added = [];
	if (data.apps && data.apps.length > 0) added.push("apps");
	if (data.web && data.web.source !== "off") added.push("tinyfish");
	if (data.models?.source === "own" && data.models.gateway) added.push(gatewayId(data.models.gateway));
	if (data.models?.source === "provided") added.push("provided-models");
	if (data.vault?.some((secret) => secret.name === CLOUDFLARE_TOKEN)) added.push("cloudflare");
	if (otherKeys(data.vault).length > 0) added.push("other-keys");
	return agentsOn(data) ? added : added.filter((id) => !forAgents(id));
}
/** What could be set up here, set up or not. */
function availableOf(data) {
	const all = [];
	if (data.apps) all.push("apps");
	if (data.web) all.push("tinyfish");
	if (data.models) {
		if (data.models.provided) all.push("provided-models");
		all.push("openrouter", "vercel", "cloudflare-ai");
	}
	if (data.vault) all.push("cloudflare", "other-keys");
	return agentsOn(data) ? all : all.filter((id) => !forAgents(id));
}
/** The vault's secrets that aren't an integration's. */
var otherKeys = (vault) => (vault ?? []).filter((secret) => secret.name !== CLOUDFLARE_TOKEN && secret.name !== CLOUDFLARE_ACCOUNT);
function nameOf(id, hosted) {
	switch (id) {
		case "apps": return "Apps and webhooks";
		case "tinyfish": return "TinyFish";
		case "provided-models": return hosted ? "yaklet’s models" : "This server’s models";
		case "cloudflare": return "Cloudflare";
		case "other-keys": return "Other keys";
		default: return GATEWAY_NAMES[GATEWAYS[id]];
	}
}
/** This month's use of the workspace's models, and its limit. */
function modelsUsed(models) {
	const limits = [models.monthly_tokens, models.source === "provided" ? models.server_monthly_tokens : void 0].filter((one) => one !== void 0);
	const limit = limits.length ? Math.min(...limits) : void 0;
	return `${tokens(models.used_tokens)} tokens this month${limit !== void 0 ? ` of ${tokens(limit)}` : ""}${models.used_cost > 0 ? `, about ${dollars(models.used_cost)}` : ""}.`;
}
/** How an integration is doing, in a line. */
function statusOf(id, data) {
	const whose = data.hosted ? "yaklet’s" : "this server’s";
	const { web, models } = data;
	switch (id) {
		case "apps": {
			const apps = data.apps ?? [];
			if (apps.length === 0) return "Not set up.";
			const hooks = apps.reduce((n, app) => n + app.webhooks.length, 0);
			return `${apps.length} ${apps.length === 1 ? "app" : "apps"}: ${apps.map((app) => app.name).join(", ")}${hooks ? `, with ${hooks} ${hooks === 1 ? "webhook" : "webhooks"}` : ""}.`;
		}
		case "tinyfish": {
			if (!web || web.source === "off") return "Not set up.";
			const what = web.search && web.pages ? "searching the web and reading pages" : web.search ? "searching the web" : "reading pages";
			if (web.source === "provided" && !web.on) return `Off: ${whose} TinyFish key isn’t provided any more. Use your own instead.`;
			if (web.source === "provided") return `On: ${what}, with ${whose} key. Today, ${web.searches_today} of ${web.provided_daily_searches ?? 0} searches and ${web.pages_today} of ${web.provided_daily_pages ?? 0} pages.`;
			return `On: ${what}, with the workspace’s key. Today, ${web.searches_today} ${web.searches_today === 1 ? "search" : "searches"} and ${web.pages_today} ${web.pages_today === 1 ? "page" : "pages"}.`;
		}
		case "provided-models":
			if (models?.source === "own" && models.gateway) return `Not set up. Agents use ${GATEWAY_NAMES[models.gateway]} now: this would take its place, and its key would be removed from the server.`;
			if (!models || models.source !== "provided") return "Not set up.";
			if (!models.provided) return `Off: ${whose} models aren’t provided any more. Use a gateway of your own instead.`;
			return `On, through ${models.provided ? GATEWAY_NAMES[models.provided] : "its gateway"}. ${modelsUsed(models)}`;
		case "cloudflare": {
			const sites = data.sites;
			if (!data.vault?.some((secret) => secret.name === CLOUDFLARE_TOKEN)) return "Not set up.";
			if (!sites) return "Cloudflare couldn’t be asked just now.";
			if (sites.problem) return sites.problem;
			const count = sites.sites.length === 0 ? "nothing" : sites.sites.length === 1 ? "1 site" : `${sites.sites.length} sites`;
			return `${sites.account ? `${sites.account}: ` : ""}${count} deployed.`;
		}
		case "other-keys": {
			const keys = otherKeys(data.vault);
			if (keys.length === 0) return "Nothing in the vault yet.";
			return `${keys.length} ${keys.length === 1 ? "key" : "keys"}: ${keys.map((secret) => secret.name).join(", ")}`;
		}
		default: {
			const gateway = GATEWAYS[id];
			if (!models) return "Not set up.";
			if (models.source !== "own" || models.gateway !== gateway) {
				if (models.source === "own" && models.gateway) return `Not set up. Agents use ${GATEWAY_NAMES[models.gateway]} now: this would take its place, and its key would be removed from the server.`;
				if (models.source === "provided") return `Not set up. Agents use ${whose} models now: this would take their place.`;
				return "Not set up.";
			}
			return `On, with the workspace’s key. ${modelsUsed(models)}`;
		}
	}
}
/** Which balance is an integration's. */
var balanceOf = (id, balances) => balances?.find((balance) => balance.integration === (id === "tinyfish" ? "tinyfish" : GATEWAYS[id] ? "models" : ""));
function IntegrationsPage() {
	const { workspace } = Route.useRouteContext();
	const data = Route.useLoaderData();
	const { open } = Route.useSearch();
	const manager = managesPeople(workspace.role);
	const [balances, setBalances] = (0, import_react.useState)(null);
	const [asking, setAsking] = (0, import_react.useState)(false);
	const router = useRouter();
	const [round, setRound] = (0, import_react.useState)(0);
	const hasData = !!data;
	(0, import_react.useEffect)(() => {
		if (!manager || !hasData) return;
		let current = true;
		setAsking(true);
		getBalances({ data: { workspaceId: workspace.id } }).then((result) => {
			if (current) setBalances(result.ok ? result.value : null);
		}).catch(() => {
			if (current) setBalances(null);
		}).finally(() => {
			if (current) setAsking(false);
		});
		return () => {
			current = false;
		};
	}, [
		manager,
		workspace.id,
		round,
		hasData
	]);
	/** After a change: the page's data again, and what's left. */
	const refresh = async () => {
		await router.invalidate();
		setRound((n) => n + 1);
	};
	if (!data) return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Page, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(BackToChat, { workspaceId: workspace.id }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
		className: "text-[22px] font-bold",
		children: "Integrations"
	}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
		className: "mt-1 text-sm text-ink-soft",
		children: "Guests don’t have agents, so there’s nothing here for you."
	})] })] });
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "space-y-3",
		children: [open ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
			to: "/w/$workspaceId/integrations",
			params: { workspaceId: workspace.id },
			search: {},
			className: "text-sm font-medium text-blue no-underline hover:underline",
			children: "← Integrations"
		}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(BackToChat, { workspaceId: workspace.id }), open && !agentsOn(data) && forAgents(open) ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
			className: "text-[22px] font-bold",
			children: nameOf(open, data.hosted)
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "mt-1 text-sm text-ink-soft",
			children: "Agents are off in this workspace, so what they use is out of sight. An owner or admin can turn them back on under AI, on Integrations or in Settings."
		})] }) : open ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Detail, {
			id: open,
			data,
			manager,
			balance: balanceOf(open, balances),
			asking,
			workspaceId: workspace.id,
			refresh
		}, open) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(List, {
			data,
			manager,
			balances,
			workspaceId: workspace.id
		})]
	}) });
}
function BackToChat({ workspaceId }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
		to: "/w/$workspaceId",
		params: { workspaceId },
		className: "text-sm font-medium text-blue no-underline hover:underline",
		children: "← Back to the chat"
	});
}
function Badge({ id, size = 32 }) {
	const [letters, color] = BADGES[id];
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
		"aria-hidden": "true",
		className: "flex shrink-0 items-center justify-center font-bold text-white",
		style: {
			width: size,
			height: size,
			borderRadius: size / 4,
			background: color,
			fontSize: size * .38
		},
		children: letters
	});
}
/** What's set up, and for owners and admins, the rest to add. */
function List({ data, manager, balances, workspaceId }) {
	const added = addedOf(data);
	const available = availableOf(data).filter((id) => !added.includes(id));
	const [picking, setPicking] = (0, import_react.useState)(added.length === 0);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
			className: "text-[22px] font-bold",
			children: "Integrations"
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "mt-0.5 text-sm text-ink-soft",
			children: "The services your workspace’s agents use, set up once for everyone here: nobody needs them on their own computer. Keys stay on the server, or in the vault for tools agents run themselves."
		})] }),
		data.ai && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(AiCard, {
			workspaceId,
			ai: data.ai,
			manager
		}),
		added.length > 0 ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: "Set up"
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
			className: "mt-2 space-y-2",
			children: added.map((id) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Row, {
				id,
				data,
				workspaceId,
				detail: statusOf(id, data),
				balance: balanceOf(id, balances),
				action: "Manage"
			}, id))
		})] }) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "text-sm text-ink-soft",
			children: "Nothing’s set up yet."
		}),
		!manager && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "text-sm text-ink-soft",
			children: "Owners and admins set up integrations."
		}),
		manager && available.length > 0 && !picking && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
			type: "button",
			onClick: () => setPicking(true),
			children: "Add an integration"
		}),
		manager && available.length > 0 && picking && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: "Add an integration"
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
			className: "mt-2 space-y-2",
			children: available.map((id) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Row, {
				id,
				data,
				workspaceId,
				detail: ABOUT[id],
				action: "Set up"
			}, id))
		})] })
	] });
}
function Row({ id, data, workspaceId, detail, balance, action }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Link, {
		to: "/w/$workspaceId/integrations",
		params: { workspaceId },
		search: { open: id },
		"data-integration": id,
		className: "flex items-center gap-3 rounded-lg border border-line px-3 py-2.5 text-ink no-underline hover:bg-blue-tint",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Badge, { id }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
				className: "min-w-0 flex-1",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
						className: "flex items-baseline gap-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "font-semibold",
							children: nameOf(id, data.hosted)
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "text-[12px] text-ink-soft",
							children: KINDS[id]
						})]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "block text-[13px] text-ink-soft",
						children: detail
					}),
					balance && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: `block text-[13px] ${balance.low ? "text-coral" : ""}`,
						"data-balance": true,
						children: balance.said
					})
				]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
				className: "shrink-0 text-[13px] font-medium text-blue",
				children: action
			})
		]
	}) });
}
/** One integration: what it's for, how it's doing, how to set it up, and
* what agents may do with it. */
function Detail({ id, data, manager, balance, asking, workspaceId, refresh }) {
	const added = addedOf(data).includes(id);
	const props = {
		data,
		manager,
		added,
		workspaceId,
		refresh
	};
	const status = statusOf(id, data);
	const replacing = status.startsWith("Not set up. ") ? status.slice(12) : "";
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "flex items-center gap-3",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Badge, {
				id,
				size: 44
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
				className: "text-[22px] leading-tight font-bold",
				children: nameOf(id, data.hosted)
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-sm text-ink-soft",
				children: KINDS[id]
			})] })]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "text-sm",
			children: ABOUT[id]
		}),
		!added && replacing && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "rounded-lg bg-blue-tint px-3 py-2 text-sm",
			"data-replacing": true,
			children: replacing
		}),
		added && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-[15px] font-semibold",
				children: "Now"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "mt-1 text-sm",
				"data-now": true,
				children: statusOf(id, data)
			}),
			balance ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: `mt-1 text-sm ${balance.low ? "font-medium text-coral" : ""}`,
				"data-balance": true,
				children: balance.said
			}) : asking && manager && (id === "tinyfish" || GATEWAYS[id]) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "mt-1 text-sm text-ink-soft",
				children: "Asking what’s left to spend…"
			})
		] }),
		id === "tinyfish" && data.web && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(TinyFish, {
			web: data.web,
			...props
		}),
		GATEWAYS[id] && data.models && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Gateway, {
			gateway: GATEWAYS[id],
			models: data.models,
			...props
		}),
		id === "provided-models" && data.models && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(ProvidedModels, {
			models: data.models,
			...props
		}),
		id === "cloudflare" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Cloudflare, { ...props }),
		id === "apps" && data.apps && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Apps, {
			apps: data.apps,
			...props
		}),
		id === "other-keys" && data.vault && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Vault, {
			workspaceId,
			secrets: otherKeys(data.vault),
			manager,
			names: data.names,
			refresh
		}),
		manager && added && id !== "other-keys" && id !== "apps" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Remove, {
			id,
			data,
			workspaceId,
			refresh
		})
	] });
}
/** Numbered steps, each with a link to where it's done. */
function Steps({ steps }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ol", {
		className: "mt-2 space-y-2.5 text-sm",
		children: steps.map((step, n) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
			className: "flex gap-2.5",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
				className: "flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-blue-wash text-[12px] font-semibold text-blue-deep",
				children: n + 1
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
				className: "min-w-0",
				children: [step.text, step.link && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [" ", /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("a", {
					href: step.link[1],
					target: "_blank",
					rel: "noreferrer",
					className: "font-medium text-blue whitespace-nowrap",
					children: [step.link[0], " ↗"]
				})] })]
			})]
		}, n))
	});
}
/** Runs a change, saying what went wrong, then shows what's true now. */
function useSave(refresh) {
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function save(change) {
		setBusy(true);
		setProblem("");
		try {
			const result = await change();
			if (!result.ok) {
				setProblem(result.error);
				return false;
			}
			await refresh();
			return true;
		} catch {
			setProblem(SOMETHING_WRONG);
			return false;
		} finally {
			setBusy(false);
		}
	}
	return {
		busy,
		problem,
		setProblem,
		save
	};
}
function KeySet({ at, by, names }) {
	if (!at) return null;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
		className: "mt-1 text-[13px] text-ink-soft",
		suppressHydrationWarning: true,
		children: [
			"The key was saved ",
			when(at),
			by && names[by] ? ` by ${names[by]}` : "",
			". It’s never shown again."
		]
	});
}
function TinyFish({ web, data, manager, added, workspaceId, refresh }) {
	const { busy, problem, setProblem, save } = useSave(refresh);
	const switches = useSave(refresh);
	const [key, setKey] = (0, import_react.useState)("");
	const [draft, setDraft] = (0, import_react.useState)({
		search: web.search,
		pages: web.pages
	});
	const chosen = added ? {
		search: web.search,
		pages: web.pages
	} : draft;
	const whose = data.hosted ? "yaklet’s" : "this server’s";
	const own = web.source === "own";
	async function toggle(which) {
		const next = {
			...chosen,
			[which]: !chosen[which]
		};
		if (!next.search && !next.pages) return switches.setProblem("Agents need to be able to do one of them: remove TinyFish instead.");
		if (!added) {
			switches.setProblem("");
			return setDraft(next);
		}
		await switches.save(() => setWebTools({ data: {
			workspaceId,
			source: web.source,
			[which]: next[which]
		} }));
	}
	async function addKey(event) {
		event.preventDefault();
		const trimmed = key.trim();
		if (!looksLikeKey(trimmed)) return setProblem("Paste the TinyFish key: it has no spaces.");
		if (await save(() => setWebTools({ data: {
			workspaceId,
			source: "own",
			key: trimmed,
			...added ? {} : draft
		} }))) setKey("");
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-[15px] font-semibold",
				children: "What agents can do"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("fieldset", {
				className: "mt-2 space-y-1.5 text-sm",
				disabled: !manager || switches.busy,
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("legend", {
						className: "sr-only",
						children: "What agents can do"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Check, {
						checked: chosen.search,
						onChange: () => void toggle("search"),
						title: "Search the web",
						text: "The best results for what they ask, with a snippet of each."
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Check, {
						checked: chosen.pages,
						onChange: () => void toggle("pages"),
						title: "Read web pages",
						text: "Pages from the conversation, or that a search found, as text."
					})
				]
			}),
			manager && web.used_today && web.used_today.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
				className: "mt-4 text-[13px] font-semibold text-ink-soft",
				children: "Today, each person’s agents"
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
				className: "mt-1 divide-y divide-line text-sm",
				children: web.used_today.map((one) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
					className: "flex items-center gap-3 py-1",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "min-w-0 flex-1 truncate",
							children: data.names[one.user_id] ?? "Someone who left"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "text-ink-soft",
							children: [
								one.searches,
								" ",
								one.searches === 1 ? "search" : "searches"
							]
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "w-20 text-right",
							children: [
								one.pages,
								" ",
								one.pages === 1 ? "page" : "pages"
							]
						})
					]
				}, one.user_id))
			})] }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: switches.problem })
		] }),
		manager && web.provided && web.source === "off" && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-[15px] font-semibold",
				children: "No TinyFish account?"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "mt-1 text-sm",
				children: [
					"Use ",
					whose,
					" key: this workspace may make",
					" ",
					web.provided_daily_searches,
					" searches and read",
					" ",
					web.provided_daily_pages,
					" pages a day with it."
				]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Button, {
				type: "button",
				className: "mt-3",
				busy,
				onClick: () => void save(() => setWebTools({ data: {
					workspaceId,
					source: "provided",
					...added ? {} : draft
				} })),
				children: [
					"Use ",
					whose,
					" key"
				]
			})
		] }),
		manager && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-[15px] font-semibold",
				children: own ? "Replace the key" : web.provided ? "Or use your own TinyFish account" : "Get your key"
			}),
			own && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(KeySet, {
				at: web.key_set_at_ms,
				by: web.key_set_by,
				names: data.names
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Steps, { steps: [
				{
					text: "Sign up or sign in at TinyFish. It’s free: searches and pages cost nothing within its daily allowance, which everyone using one key shares.",
					link: ["Open TinyFish", "https://agent.tinyfish.ai"]
				},
				{
					text: "Open API Keys, and create a key.",
					link: ["Open API Keys", "https://agent.tinyfish.ai/api-keys"]
				},
				{ text: "Paste it here. It stays on the server: agents never see it." }
			] }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
				onSubmit: addKey,
				className: "mt-3 space-y-3 text-sm",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
					label: "TinyFish API key",
					type: "password",
					autoComplete: "off",
					placeholder: "Paste the key",
					value: key,
					onChange: (event) => setKey(event.target.value)
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					type: "submit",
					busy,
					children: own ? "Replace the key" : "Add TinyFish"
				})]
			})
		] }),
		manager && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] });
}
function Check({ checked, onChange, title, text }) {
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
var GATEWAY_STEPS = {
	open_router: [
		{
			text: "Sign in at OpenRouter, and buy credits: they pay for agents’ models.",
			link: ["Open Credits", "https://openrouter.ai/settings/credits"]
		},
		{
			text: "Open Keys, and create a key. Give it a credit limit to cap what agents here can spend.",
			link: ["Open Keys", "https://openrouter.ai/settings/keys"]
		},
		{ text: "Paste it here. It stays on the server: agents get a token that only works for model calls." }
	],
	vercel: [
		{
			text: "In your Vercel team’s dashboard, open the AI Gateway tab, and add credits: they pay for agents’ models.",
			link: ["Open Vercel", "https://vercel.com/dashboard"]
		},
		{
			text: "In AI Gateway, open API Keys, and create a key.",
			link: ["Open API Keys", "https://vercel.com/d?to=%2F%5Bteam%5D%2F%7E%2Fai%2Fapi-keys"]
		},
		{ text: "Paste it here. It stays on the server: agents get a token that only works for model calls." }
	],
	cloudflare: [
		{
			text: "In Cloudflare’s dashboard, open AI → AI Gateway, and create a gateway. Its name is its gateway ID.",
			link: ["Open Cloudflare", "https://dash.cloudflare.com"]
		},
		{ text: "Fill in the gateway ID below, and the account ID, from the account’s home page (⋯ → Copy account ID)." },
		{
			text: "Create an API token with Workers AI: Read, for that account.",
			link: ["Open API Tokens", "https://dash.cloudflare.com/profile/api-tokens"]
		},
		{ text: "Paste it here. It stays on the server." }
	]
};
/** The monthly limit, as typed: a number, nothing, or what's wrong. */
function monthlyOf(limit) {
	if (limit.trim() === "") return void 0;
	const n = Number(limit.replace(/[,_\s]/g, ""));
	return Number.isFinite(n) && n >= 0 ? n : "The monthly limit is a number of tokens, or empty for none.";
}
function Gateway({ gateway, models, data, manager, added, workspaceId, refresh }) {
	const { busy, problem, setProblem, save } = useSave(refresh);
	const [key, setKey] = (0, import_react.useState)("");
	const [account, setAccount] = (0, import_react.useState)(added ? models.account ?? "" : "");
	const [gatewayIdTyped, setGatewayId] = (0, import_react.useState)(added ? models.gateway_id ?? "" : "");
	const [limit, setLimit] = (0, import_react.useState)(models.monthly_tokens !== void 0 ? String(models.monthly_tokens) : "");
	if (!manager) return null;
	const name = GATEWAY_NAMES[gateway];
	async function submit(event) {
		event.preventDefault();
		const monthly = monthlyOf(limit);
		if (typeof monthly === "string") return setProblem(monthly);
		const trimmed = key.trim();
		if (trimmed && !looksLikeKey(trimmed)) return setProblem(`Paste the ${name} key: it has no spaces.`);
		if (!added && !trimmed) return setProblem(`Paste the ${name} key first.`);
		if (gateway === "cloudflare" && (!account.trim() || !gatewayIdTyped.trim())) return setProblem("Fill in the account ID and the gateway ID.");
		if (await save(() => setModels({ data: {
			workspaceId,
			source: "own",
			gateway,
			key: trimmed || void 0,
			account: gateway === "cloudflare" ? account.trim() : void 0,
			gatewayId: gateway === "cloudflare" ? gatewayIdTyped.trim() : void 0,
			monthlyTokens: monthly
		} }))) setKey("");
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: added ? "Change it" : "Get your key"
		}),
		added && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(KeySet, {
			at: models.key_set_at_ms,
			by: models.key_set_by,
			names: data.names
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Steps, { steps: GATEWAY_STEPS[gateway] }),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
			onSubmit: submit,
			className: "mt-3 space-y-3 text-sm",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
					label: gateway === "cloudflare" ? "API token" : `${name} key`,
					type: "password",
					autoComplete: "off",
					placeholder: added ? "Paste a new one to replace it" : "Paste the key",
					value: key,
					onChange: (event) => setKey(event.target.value)
				}),
				gateway === "cloudflare" && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex flex-wrap gap-2",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
						className: "min-w-40 flex-1",
						children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
							label: "Account ID",
							value: account,
							onChange: (event) => setAccount(event.target.value)
						})
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
						className: "min-w-40 flex-1",
						children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
							label: "Gateway ID",
							value: gatewayIdTyped,
							onChange: (event) => setGatewayId(event.target.value)
						})
					})]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
					label: "Most tokens a month, for the whole workspace",
					inputMode: "numeric",
					placeholder: "No limit",
					value: limit,
					onChange: (event) => setLimit(event.target.value)
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					type: "submit",
					busy,
					children: added ? "Save" : `Add ${name}`
				})
			]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] });
}
function ProvidedModels({ models, data, manager, added, workspaceId, refresh }) {
	const { busy, problem, setProblem, save } = useSave(refresh);
	const [limit, setLimit] = (0, import_react.useState)(models.monthly_tokens !== void 0 ? String(models.monthly_tokens) : "");
	if (!manager) return null;
	const whose = data.hosted ? "yaklet’s" : "this server’s";
	const through = models.provided ? GATEWAY_NAMES[models.provided] : "gateway";
	async function submit(event) {
		event.preventDefault();
		const monthly = monthlyOf(limit);
		if (typeof monthly === "string") return setProblem(monthly);
		await save(() => setModels({ data: {
			workspaceId,
			source: "provided",
			monthlyTokens: monthly
		} }));
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: added ? "Limit" : "Use them"
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
			className: "mt-1 text-sm",
			children: [
				"No key needed: agents use ",
				whose,
				" ",
				through,
				models.server_monthly_tokens !== void 0 ? `, up to ${tokens(models.server_monthly_tokens)} tokens a month for this workspace` : "",
				"."
			]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
			onSubmit: submit,
			className: "mt-3 space-y-3 text-sm",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
				label: "Most tokens a month, for the whole workspace",
				inputMode: "numeric",
				placeholder: "No limit of its own",
				value: limit,
				onChange: (event) => setLimit(event.target.value)
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				type: "submit",
				busy,
				children: added ? "Save" : `Use ${whose} models`
			})]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] });
}
function Cloudflare({ data, manager, added, workspaceId, refresh }) {
	const { busy, problem, setProblem, save } = useSave(refresh);
	const [token, setToken] = (0, import_react.useState)("");
	const [account, setAccount] = (0, import_react.useState)("");
	async function submit(event) {
		event.preventDefault();
		const trimmed = token.trim();
		if (!looksLikeKey(trimmed) || trimmed.length < 8) return setProblem("Paste the Cloudflare API token: it has no spaces.");
		if (account.trim() && !/^[0-9a-f]{32}$/i.test(account.trim())) return setProblem("An account ID is 32 letters and digits, from the account’s home page.");
		if (/^[0-9a-f]{32}$/i.test(trimmed) || trimmed === account.trim()) return setProblem("That’s the account ID, not the API token: paste the token.");
		let accountProblem = "";
		if (!await save(async () => {
			const result = await setCloudflare({ data: {
				workspaceId,
				token: trimmed,
				account: account.trim() || void 0
			} });
			if (result.ok && result.value.accountProblem) accountProblem = result.value.accountProblem;
			return result;
		})) return;
		setToken("");
		if (accountProblem) setProblem(`The token’s saved, but not the account ID: ${accountProblem}`);
		else setAccount("");
	}
	const hasAccount = !!data.vault?.some((secret) => secret.name === CLOUDFLARE_ACCOUNT);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [added && data.sites && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(SitesList, { sites: data.sites }), manager && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: added ? "Replace the token" : "Get your token"
		}),
		hasAccount && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
			className: "mt-1 text-sm",
			children: [
				"An account ID is saved, as ",
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", { children: CLOUDFLARE_ACCOUNT }),
				", for a token that reaches more than one account.",
				" ",
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					type: "button",
					variant: "quiet",
					disabled: busy,
					onClick: () => void save(() => removeSecret({ data: {
						workspaceId,
						name: CLOUDFLARE_ACCOUNT
					} })),
					children: "Remove the account ID"
				})
			]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Steps, { steps: [
			{
				text: "In Cloudflare’s dashboard, open API Tokens and create a token from the “Edit Cloudflare Workers” template, for your company’s account.",
				link: ["Open API Tokens", "https://dash.cloudflare.com/profile/api-tokens"]
			},
			{ text: "If the token can reach more than one account, fill in the account ID, from the account’s home page (⋯ → Copy account ID)." },
			{ text: "Paste the token here." }
		] }),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
			onSubmit: submit,
			className: "mt-3 space-y-3 text-sm",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
					label: "API token",
					type: "password",
					autoComplete: "off",
					placeholder: added ? "Paste a new one to replace it" : "Paste the token",
					value: token,
					onChange: (event) => setToken(event.target.value)
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
					label: "Account ID (if more than one)",
					placeholder: "Not needed for one account",
					value: account,
					onChange: (event) => setAccount(event.target.value)
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					type: "submit",
					busy,
					children: added ? "Replace the token" : "Add Cloudflare"
				})
			]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
			className: "mt-3 text-[13px] text-ink-soft",
			children: [
				"It’s kept in the vault as ",
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", { children: CLOUDFLARE_TOKEN }),
				", with the account as ",
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", { children: CLOUDFLARE_ACCOUNT }),
				": the names wrangler looks for. Owners’ and admins’ agents get them; the desktop app’s Vault can choose others."
			]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] })] });
}
/** What's deployed in the company's Cloudflare account, with its addresses. */
function SitesList({ sites }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: "Sites"
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
			className: "mt-0.5 text-sm text-ink-soft",
			children: [
				"What’s deployed in your company’s Cloudflare account",
				sites.account ? `, ${sites.account}` : "",
				", by people and agents."
			]
		}),
		sites.sites.length === 0 && !sites.problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "mt-2 text-sm text-ink-soft",
			children: "Nothing’s deployed yet."
		}),
		sites.sites.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
			className: "mt-3 divide-y divide-line",
			children: sites.sites.map((site) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
				className: "py-2 text-sm",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "font-semibold",
						children: site.name
					}),
					" ",
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "rounded bg-line px-1.5 text-[11px] text-ink-soft",
						children: site.kind === "pages" ? "Pages" : "Worker"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "mt-0.5 flex flex-wrap gap-x-3",
						children: (site.urls ?? []).map((url) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("a", {
							href: url,
							target: "_blank",
							rel: "noreferrer",
							className: "text-blue",
							children: url.replace(/^https:\/\//, "")
						}, url))
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
						className: "block text-[12px] text-ink-soft",
						suppressHydrationWarning: true,
						children: [
							site.updated_at_ms ? `Deployed ${when(site.updated_at_ms)}` : "",
							site.from ? " · from an agent’s answer in yaklet" : "",
							(site.urls ?? []).length === 0 ? " · no address of its own" : ""
						]
					})
				]
			}, `${site.kind}-${site.name}`))
		})
	] });
}
/** This site's address, once the page is in a browser: where apps call. */
function useOrigin() {
	const [origin, setOrigin] = (0, import_react.useState)("");
	(0, import_react.useEffect)(() => setOrigin(window.location.origin), []);
	return origin;
}
/** Something shown this once, such as a token, to copy now. */
function ShownOnce({ label, value }) {
	const [copied, setCopied] = (0, import_react.useState)(false);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "mt-2 rounded-lg bg-mint-wash p-3 text-sm",
		"data-shown-once": true,
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
			className: "font-semibold",
			children: [label, ": copy it now, it won’t be shown again."]
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "mt-1.5 flex flex-wrap items-center gap-2",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", {
				className: "min-w-0 flex-1 break-all rounded bg-paper px-2 py-1 font-mono text-[12px]",
				children: value
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				type: "button",
				variant: "plain",
				onClick: () => void navigator.clipboard.writeText(value).then(() => setCopied(true)).catch(() => setCopied(false)),
				children: copied ? "Copied" : "Copy"
			})]
		})]
	});
}
/**
* Apps and webhooks: each app a bot member with a token for the API, and
* webhooks that post to a channel. Owners and admins add and change them;
* everyone else sees what's here.
*/
function Apps({ apps, data, manager, workspaceId, refresh }) {
	const origin = useOrigin();
	const { busy, problem, setProblem, save } = useSave(refresh);
	const [name, setName] = (0, import_react.useState)("");
	const [about, setAbout] = (0, import_react.useState)("");
	const [scopes, setScopes] = (0, import_react.useState)(["chat:write"]);
	const [shown, setShown] = (0, import_react.useState)(null);
	async function add(event) {
		event.preventDefault();
		if (!name.trim()) return setProblem("Give the app a name.");
		let made;
		if (await save(async () => {
			const result = await createApp({ data: {
				workspaceId,
				name: name.trim(),
				about,
				scopes
			} });
			if (result.ok) made = result.value;
			return result;
		}) && made) {
			setShown({
				appId: made.app.user_id,
				label: `${made.app.name}’s token`,
				value: made.token
			});
			setName("");
			setAbout("");
			setScopes(["chat:write"]);
		}
	}
	const channelName = (id) => data.channels.find((channel) => channel.id === id)?.name ?? "a channel";
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-[15px] font-semibold",
				children: "How apps post"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("ul", {
				className: "mt-2 list-disc space-y-1.5 pl-5 text-sm",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", { children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "font-semibold",
							children: "Incoming webhooks:"
						}),
						" paste a webhook’s address into any tool with a “Slack webhook URL” box, such as Grafana, Sentry or your CI. It posts to its channel; add",
						" ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", { children: "?wait=true" }),
						" to get the message’s ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", { children: "ts" }),
						" back."
					] }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", { children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "font-semibold",
							children: "The API:"
						}),
						" calls shaped as Slack’s, with the app’s token:",
						" ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("code", {
							className: "break-all",
							children: [origin || "", "/api/chat.postMessage"]
						}),
						". Slack’s libraries work with their base address set to",
						" ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("code", {
							className: "break-all",
							children: [origin || "", "/api/"]
						}),
						"."
					] }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: "Each app is a member with an App badge. It sees the public channels, and private ones it’s added to, and can never mention everyone." })
				]
			}),
			origin && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("pre", {
				className: "mt-3 overflow-x-auto rounded-lg bg-[#f1f3f7] p-3 font-mono text-[12px]",
				children: `curl ${origin}/api/chat.postMessage \\\n  -H "Authorization: Bearer $TOKEN" \\\n  -d channel=general -d text="Deployed!"`
			})
		] }),
		apps.map((app) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)(AppCard, {
			app,
			data,
			manager,
			workspaceId,
			refresh,
			origin,
			channelName,
			shown: shown?.appId === app.user_id ? shown : null,
			show: setShown
		}, app.user_id)),
		manager && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-[15px] font-semibold",
				children: "Add an app"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
				onSubmit: add,
				className: "mt-2 space-y-3 text-sm",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
						label: "Name",
						placeholder: "Deploy Bot",
						value: name,
						onChange: (event) => setName(event.target.value)
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
						label: "What it’s for (optional)",
						placeholder: "Says when we deploy",
						value: about,
						onChange: (event) => setAbout(event.target.value)
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("fieldset", {
						className: "space-y-1",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("legend", {
								className: "mb-1 text-[13px] font-semibold",
								children: "What its token may do"
							}),
							APP_SCOPES.map(([scope, meaning]) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
								className: "flex cursor-pointer items-start gap-2.5 rounded-lg px-1 py-0.5 hover:bg-blue-tint",
								children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
									type: "checkbox",
									className: "mt-1",
									checked: scopes.includes(scope),
									onChange: () => setScopes(scopes.includes(scope) ? scopes.filter((one) => one !== scope) : [...scopes, scope])
								}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [
									meaning,
									" ",
									/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", {
										className: "text-[12px] text-ink-soft",
										children: scope
									})
								] })]
							}, scope)),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
								className: "text-[13px] text-ink-soft",
								children: "A webhook needs none of these: it posts to its own channel."
							})
						]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						type: "submit",
						busy,
						children: "Add the app"
					})
				]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
		] })
	] });
}
function AppCard({ app, data, manager, workspaceId, refresh, origin, channelName, shown, show }) {
	const { busy, problem, save } = useSave(refresh);
	const [channel, setChannel] = (0, import_react.useState)("");
	const [removing, setRemoving] = (0, import_react.useState)(false);
	async function token() {
		let made = "";
		if (await save(async () => {
			const result = await newAppToken({ data: {
				workspaceId,
				appId: app.user_id
			} });
			if (result.ok) made = result.value.token;
			return result;
		})) show({
			appId: app.user_id,
			label: `${app.name}’s new token`,
			value: made
		});
	}
	async function hook(event) {
		event.preventDefault();
		if (!channel) return;
		let path = "";
		if (await save(async () => {
			const result = await addWebhook({ data: {
				workspaceId,
				appId: app.user_id,
				channelId: channel
			} });
			if (result.ok) path = result.value.path ?? "";
			return result;
		})) {
			show({
				appId: app.user_id,
				label: `The webhook for #${channelName(channel)}`,
				value: `${origin}${path}`
			});
			setChannel("");
		}
	}
	async function newAddress(hookId, channelId) {
		let path = "";
		if (await save(async () => {
			const result = await newWebhookAddress({ data: {
				workspaceId,
				appId: app.user_id,
				hookId
			} });
			if (result.ok) path = result.value.path ?? "";
			return result;
		})) show({
			appId: app.user_id,
			label: `The webhook for #${channelName(channelId)}’s new address`,
			value: `${origin}${path}`
		});
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "flex items-start justify-between gap-3",
			"data-app": app.user_id,
			children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "min-w-0",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("h2", {
						className: "text-[15px] font-semibold",
						children: [
							app.name,
							" ",
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "rounded bg-[#e8ecf2] px-1 text-[11px] font-semibold text-ink-soft",
								children: "App"
							})
						]
					}),
					app.about && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
						className: "text-sm",
						children: app.about
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
						className: "text-[13px] text-ink-soft",
						suppressHydrationWarning: true,
						children: [
							"Added by ",
							data.names[app.added_by] ?? "someone",
							",",
							" ",
							when(app.added_at_ms),
							app.used_at_ms ? ` · last used ${when(app.used_at_ms)}` : " · not used yet"
						]
					})
				]
			})
		}),
		shown && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(ShownOnce, {
			label: shown.label,
			value: shown.value
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("fieldset", {
			className: "mt-3 space-y-1 text-sm",
			disabled: !manager || busy,
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("legend", {
				className: "mb-1 text-[13px] font-semibold",
				children: "What its token may do"
			}), APP_SCOPES.map(([scope, meaning]) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "flex cursor-pointer items-start gap-2.5 rounded-lg px-1 py-0.5 hover:bg-blue-tint",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					type: "checkbox",
					className: "mt-1",
					checked: app.scopes.includes(scope),
					onChange: () => void save(() => setAppScopes({ data: {
						workspaceId,
						appId: app.user_id,
						scopes: app.scopes.includes(scope) ? app.scopes.filter((one) => one !== scope) : [...app.scopes, scope]
					} }))
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", { children: meaning })]
			}, scope))]
		}),
		manager && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
				className: "mt-4 text-[13px] font-semibold",
				children: "Incoming webhooks"
			}),
			app.webhooks.length === 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-sm text-ink-soft",
				children: "None yet."
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
				className: "mt-1 divide-y divide-line text-sm",
				children: app.webhooks.map((webhook) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
					className: "flex flex-wrap items-center gap-x-3 gap-y-1 py-1.5",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "min-w-0 flex-1",
							children: [
								"#",
								channelName(webhook.channel_id),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									className: "block text-[12px] text-ink-soft",
									suppressHydrationWarning: true,
									children: webhook.used_at_ms ? `Last used ${when(webhook.used_at_ms)}` : "Not used yet"
								})
							]
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							type: "button",
							variant: "quiet",
							disabled: busy,
							onClick: () => void newAddress(webhook.id, webhook.channel_id),
							children: "New address"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							type: "button",
							variant: "quiet",
							className: "text-coral",
							disabled: busy,
							onClick: () => void save(() => removeWebhook({ data: {
								workspaceId,
								appId: app.user_id,
								hookId: webhook.id
							} })),
							children: "Remove"
						})
					]
				}, webhook.id))
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
				onSubmit: hook,
				className: "mt-2 flex flex-wrap items-end gap-2 text-sm",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
					className: "min-w-40 flex-1",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "mb-1 block text-[13px] font-semibold",
						children: "Add a webhook for"
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
						className: "min-h-10 w-full cursor-pointer rounded-lg border border-field bg-paper px-2",
						value: channel,
						onChange: (event) => setChannel(event.target.value),
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
							value: "",
							children: "A channel…"
						}), data.channels.map((one) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("option", {
							value: one.id,
							children: [one.kind === "private" ? "🔒 " : "#", one.name]
						}, one.id))]
					})]
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					type: "submit",
					busy,
					disabled: !channel,
					children: "Add webhook"
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "mt-4 flex flex-wrap items-center gap-3",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					type: "button",
					variant: "plain",
					busy,
					onClick: () => void token(),
					children: "New token"
				}), !removing ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Button, {
					type: "button",
					variant: "quiet",
					className: "text-coral",
					onClick: () => setRemoving(true),
					children: ["Remove ", app.name]
				}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
					className: "flex flex-wrap items-center gap-2 rounded-lg bg-coral-wash px-3 py-1.5 text-sm",
					children: [
						"Remove ",
						app.name,
						"? Its token and webhooks stop working.",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							type: "button",
							autoFocus: true,
							busy,
							onClick: () => void save(() => removeApp({ data: {
								workspaceId,
								appId: app.user_id
							} })),
							children: "Remove"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							type: "button",
							variant: "quiet",
							onClick: () => setRemoving(false),
							children: "Cancel"
						})
					]
				})]
			})
		] }),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] });
}
/** Removing a set-up integration, asked first. */
function Remove({ id, data, workspaceId, refresh }) {
	const { busy, problem, save } = useSave(refresh);
	const [asking, setAsking] = (0, import_react.useState)(false);
	const what = id === "tinyfish" ? "Agents lose web search, and the workspace’s key is removed from the server." : id === "cloudflare" ? "The token and account are removed from the vault: agents started after this can’t deploy." : id === "provided-models" ? "Agents can’t use the workspace’s models." : "Agents can’t use the workspace’s models, and its key is removed from the server.";
	async function remove() {
		if (await save(() => id === "tinyfish" ? setWebTools({ data: {
			workspaceId,
			source: "off"
		} }) : id === "cloudflare" ? removeCloudflare({ data: { workspaceId } }) : setModels({ data: {
			workspaceId,
			source: "off"
		} }))) setAsking(false);
	}
	const opener = (0, import_react.useRef)(null);
	const wasAsking = (0, import_react.useRef)(false);
	(0, import_react.useEffect)(() => {
		if (wasAsking.current && !asking) opener.current?.focus();
		wasAsking.current = asking;
	}, [asking]);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [!asking ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Button, {
		ref: opener,
		type: "button",
		variant: "quiet",
		className: "text-coral",
		onClick: () => setAsking(true),
		children: ["Remove ", nameOf(id, data.hosted)]
	}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		role: "group",
		"aria-label": `Remove ${nameOf(id, data.hosted)}`,
		className: "flex flex-wrap items-center gap-3 rounded-lg bg-coral-wash px-3 py-2 text-sm",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
				className: "min-w-0 flex-1",
				children: [
					"Remove ",
					nameOf(id, data.hosted),
					"? ",
					what
				]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				type: "button",
				autoFocus: true,
				busy,
				onClick: () => void remove(),
				children: "Remove"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				type: "button",
				variant: "quiet",
				onClick: () => setAsking(false),
				children: "Cancel"
			})
		]
	}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })] });
}
/**
* Other keys: secrets the workspace's agents use, by the names their tools
* look for. Everyone sees what's here, never a value; owners and admins
* add, replace and remove them.
*/
function Vault({ workspaceId, secrets, manager, names, refresh }) {
	const [name, setName] = (0, import_react.useState)("");
	const [value, setValue] = (0, import_react.useState)("");
	const [note, setNote] = (0, import_react.useState)("");
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	const [replacing, setReplacing] = (0, import_react.useState)("");
	const [removing, setRemoving] = (0, import_react.useState)("");
	const [newValue, setNewValue] = (0, import_react.useState)("");
	const [changing, setChanging] = (0, import_react.useState)("");
	async function add(event) {
		event.preventDefault();
		setBusy(true);
		setProblem("");
		try {
			const result = await setSecret({ data: {
				workspaceId,
				name: name.trim(),
				value,
				add: { note }
			} });
			if (!result.ok) return setProblem(result.error);
			setName("");
			setValue("");
			setNote("");
			await refresh();
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	async function replace(secret) {
		setProblem("");
		setChanging(secret.name);
		try {
			const result = await setSecret({ data: {
				workspaceId,
				name: secret.name,
				value: newValue
			} });
			if (!result.ok) return setProblem(result.error);
			setReplacing("");
			setNewValue("");
			await refresh();
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setChanging("");
		}
	}
	async function remove(secretName) {
		setProblem("");
		setChanging(secretName);
		try {
			const result = await removeSecret({ data: {
				workspaceId,
				name: secretName
			} });
			if (!result.ok) return setProblem(result.error);
			setRemoving("");
			await refresh();
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setChanging("");
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: "The vault"
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
			className: "mt-0.5 text-sm text-ink-soft",
			children: [
				"As an agent starts, its owner’s app gets the keys it may use, as environment variables by these names: a tool’s docs say which name it looks for, such as ",
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", { children: "GITHUB_TOKEN" }),
				" for GitHub’s",
				" ",
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", { children: "gh" }),
				". Nobody sees a value once it’s saved, and they’re hidden in whatever agents write. An agent that runs commands can use them as it likes, so give each token only what it needs."
			]
		}),
		secrets.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
			className: "mt-3 divide-y divide-line",
			children: secrets.map((secret) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
				className: "py-2 text-sm",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex flex-wrap items-center justify-between gap-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
							className: "min-w-0",
							children: [
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", {
									className: "font-mono font-semibold break-all",
									children: secret.name
								}),
								secret.note && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									className: "block text-ink-soft",
									children: secret.note
								}),
								secret.damaged && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									className: "block text-coral",
									children: "It can’t be opened, as the server’s key changed, so no agent gets it. Replace it to use it again."
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
									className: "block text-[12px] text-ink-soft",
									suppressHydrationWarning: true,
									children: [
										secret.agents ? `${secret.agents.length} chosen agent${secret.agents.length === 1 ? "" : "s"}` : "Owners’ and admins’ agents",
										" · ",
										"set by ",
										names[secret.updated_by] ?? "someone",
										",",
										" ",
										when(secret.updated_at_ms),
										secret.used_at_ms ? ` · last used ${when(secret.used_at_ms)}` : " · not used yet"
									]
								})
							]
						}), manager && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
							className: "flex shrink-0 gap-1",
							children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
								type: "button",
								variant: "quiet",
								"aria-label": `Replace ${secret.name}`,
								"aria-expanded": replacing === secret.name,
								onClick: () => {
									setReplacing(replacing === secret.name ? "" : secret.name);
									setNewValue("");
									setRemoving("");
								},
								children: "Replace"
							}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
								type: "button",
								variant: "quiet",
								"aria-label": `Remove ${secret.name}`,
								"aria-expanded": removing === secret.name,
								onClick: () => {
									setRemoving(removing === secret.name ? "" : secret.name);
									setReplacing("");
								},
								children: "Remove"
							})]
						})]
					}),
					replacing === secret.name && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
						className: "mt-2 flex flex-wrap items-end gap-2",
						onSubmit: (event) => {
							event.preventDefault();
							replace(secret);
						},
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
								className: "min-w-48 flex-1",
								children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
									label: `New value for ${secret.name}`,
									type: "password",
									name: `replace-${secret.name}`,
									autoComplete: "new-password",
									required: true,
									minLength: 8,
									value: newValue,
									onChange: (event) => setNewValue(event.target.value)
								})
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
								type: "submit",
								busy: changing === secret.name,
								children: "Save"
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
								type: "button",
								variant: "quiet",
								onClick: () => setReplacing(""),
								children: "Cancel"
							})
						]
					}),
					removing === secret.name && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "mt-2 flex flex-wrap items-center gap-3 rounded-lg bg-coral-wash px-3 py-2",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [
								"Remove ",
								secret.name,
								"? Agents started after this won’t have it."
							] }),
							/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Button, {
								type: "button",
								busy: changing === secret.name,
								onClick: () => remove(secret.name),
								children: ["Remove ", secret.name]
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
								type: "button",
								variant: "quiet",
								onClick: () => setRemoving(""),
								children: "Cancel"
							})
						]
					})
				]
			}, secret.name))
		}),
		secrets.length === 0 && !manager && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "mt-2 text-sm text-ink-soft",
			children: "Nothing in it yet."
		}),
		manager && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
			onSubmit: add,
			className: "mt-3 grid gap-2 sm:grid-cols-2",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
					label: "Name",
					name: "secret-name",
					placeholder: "GITHUB_TOKEN",
					autoComplete: "off",
					required: true,
					value: name,
					onChange: (event) => setName(event.target.value.toUpperCase().replace(/[^A-Z0-9_]/g, "_"))
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
					label: "Value",
					type: "password",
					name: "secret-value",
					autoComplete: "new-password",
					required: true,
					minLength: 8,
					value,
					onChange: (event) => setValue(event.target.value)
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
					className: "sm:col-span-2",
					children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
						label: "What it’s for (optional)",
						name: "secret-note",
						placeholder: "Opens pull requests on our GitHub",
						value: note,
						onChange: (event) => setNote(event.target.value)
					})
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex flex-wrap items-center gap-3 sm:col-span-2",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						type: "submit",
						busy,
						children: "Add the key"
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "text-[12px] text-ink-soft",
						children: "For owners’ and admins’ agents. Choose others in the desktop app."
					})]
				})
			]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] });
}
export { IntegrationsPage as component };

//# sourceMappingURL=w._workspaceId.integrations-d0rVPDR_.js.map