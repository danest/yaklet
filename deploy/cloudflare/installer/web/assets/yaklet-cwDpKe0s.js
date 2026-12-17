import { f as TSS_SERVER_FUNCTION, t as createServerFn } from "./createServerFn-DSfcgIZP.js";
import { a as deleteCookie, h as setCookie, l as getRequestHeader, n as sessionToken, t as COOKIE } from "./session-Dj4IjYzE.js";
import { env } from "cloudflare:workers";
import { n as UNREACHABLE } from "./messages-BH9_xdOK.js";
// node_modules/@tanstack/start-server-core/dist/esm/createServerRpc.js
var createServerRpc = (serverFnMeta, splitImportFn) => {
	const url = "/_serverFn/" + serverFnMeta.id;
	return Object.assign(splitImportFn, {
		url,
		serverFnMeta,
		[TSS_SERVER_FUNCTION]: true
	});
};
// src/server/yaklet.ts?tss-serverfn-split
var NINETY_DAYS = 7776e3;
/**
* Deployed, the web app reaches the API Worker over its service binding,
* which never leaves Cloudflare. In local development the two dev servers
* are separate processes, so it calls the API's local address instead.
*/
function callApi(path, init) {
	return env.API.fetch(`https://api${path}`, init);
}
/** Sends one request to the API on behalf of the visitor. */
async function send(method, path, body) {
	const headers = new Headers();
	const token = sessionToken(getRequestHeader("Cookie"));
	if (token) headers.set("Authorization", `Bearer ${token}`);
	if (body !== void 0) headers.set("Content-Type", "application/json");
	const ip = getRequestHeader("CF-Connecting-IP");
	if (ip) headers.set("CF-Connecting-IP", ip);
	return callApi(path, {
		method,
		redirect: "manual",
		headers,
		body: body === void 0 ? void 0 : JSON.stringify(body)
	});
}
/** Runs an action and turns any failure into a message to show. */
async function api(method, path, body) {
	let response;
	try {
		response = await send(method, path, body);
	} catch {
		return {
			ok: false,
			error: "The yaklet server is not answering. Try again in a moment."
		};
	}
	if (response.status === 204) return {
		ok: true,
		value: void 0
	};
	const data = await response.json().catch(() => null);
	if (!response.ok) return {
		ok: false,
		error: data?.error ?? "Something went wrong. Try again."
	};
	return {
		ok: true,
		value: data
	};
}
/**
* Reads something a page needs before it can show anything. A success or a
* refusal (4xx) comes back. Anything else, such as no answer at all or a 5xx
* during a deploy, is thrown, and the page says the server can't be reached.
*/
async function read(path) {
	const response = await send("GET", path).catch(() => null);
	if (!response || response.status >= 500) throw new Error(UNREACHABLE);
	if (!response.ok) return {
		ok: false,
		status: response.status
	};
	const value = await response.json().catch(() => void 0);
	if (value === void 0) throw new Error(UNREACHABLE);
	return {
		ok: true,
		value
	};
}
var text = (value) => typeof value === "string" ? value : "";
var getServerInfo_createServerFn_handler = createServerRpc({
	id: "7dab2b37bd2afcd7075c5bca23ec6cb1601e09e78d4b9ffbe893a67d387a43e2",
	name: "getServerInfo",
	filename: "src/server/yaklet.ts"
}, (opts) => getServerInfo.__executeServer(opts));
var getServerInfo = createServerFn({ method: "GET" }).handler(getServerInfo_createServerFn_handler, async () => {
	const info = await read("/info");
	if (!info.ok) throw new Error(UNREACHABLE);
	return info.value;
});
var getMe_createServerFn_handler = createServerRpc({
	id: "0b9daaf4f2a4838e9b05b8c6fcd351fc2b0574fd3ca171d17a813f0607d56818",
	name: "getMe",
	filename: "src/server/yaklet.ts"
}, (opts) => getMe.__executeServer(opts));
var getMe = createServerFn({ method: "GET" }).handler(getMe_createServerFn_handler, async () => {
	if (!sessionToken(getRequestHeader("Cookie"))) return null;
	const me = await read("/me");
	if (me.ok) return me.value;
	if (me.status === 401) return null;
	throw new Error(UNREACHABLE);
});
var requestCode_createServerFn_handler = createServerRpc({
	id: "035f055ca6e77062ccbf34cfb79c8db3f2001acb1d5ccd9762f2e20685b1846c",
	name: "requestCode",
	filename: "src/server/yaklet.ts"
}, (opts) => requestCode.__executeServer(opts));
var requestCode = createServerFn({ method: "POST" }).validator((data) => ({ email: text(data?.email) })).handler(requestCode_createServerFn_handler, ({ data }) => api("POST", "/auth/code", data));
var verifyCode_createServerFn_handler = createServerRpc({
	id: "8cc5aeec62c114961486184b8840f576cfefae7d5efc2b6c0c5dfa023134b6d2",
	name: "verifyCode",
	filename: "src/server/yaklet.ts"
}, (opts) => verifyCode.__executeServer(opts));
var verifyCode = createServerFn({ method: "POST" }).validator((data) => ({
	email: text(data?.email),
	code: text(data?.code)
})).handler(verifyCode_createServerFn_handler, async ({ data }) => {
	const session = await api("POST", "/auth/verify", data);
	if (!session.ok) return session;
	return {
		ok: true,
		value: keepSession(session.value)
	};
});
/** Signs in with a session the API gave, keeping it in the cookie. */
function keepSession(session) {
	setCookie(COOKIE, session.token, {
		httpOnly: true,
		sameSite: "lax",
		secure: true,
		path: "/",
		maxAge: NINETY_DAYS
	});
	return session.user;
}
/** Signs in with a sign-in link someone made, or the token in one. */
var signInWithLink_createServerFn_handler = createServerRpc({
	id: "cefeae9198b96065dde5199c0a24a755b17470e4bddeb57d8a40412944d8f7a9",
	name: "signInWithLink",
	filename: "src/server/yaklet.ts"
}, (opts) => signInWithLink.__executeServer(opts));
var signInWithLink = createServerFn({ method: "POST" }).validator((data) => ({ link: text(data?.link) })).handler(signInWithLink_createServerFn_handler, async ({ data }) => {
	const session = await api("POST", "/auth/link", data);
	if (!session.ok) return session;
	return {
		ok: true,
		value: keepSession(session.value)
	};
});
var peekSignInLink_createServerFn_handler = createServerRpc({
	id: "fb22c6fd597c5aeee5a1419f3ba532cd914299db670d084c5441212f0cca1636",
	name: "peekSignInLink",
	filename: "src/server/yaklet.ts"
}, (opts) => peekSignInLink.__executeServer(opts));
var peekSignInLink = createServerFn({ method: "POST" }).validator((data) => ({ link: text(data?.link) })).handler(peekSignInLink_createServerFn_handler, ({ data }) => api("POST", "/auth/link/peek", data));
var setUpServer_createServerFn_handler = createServerRpc({
	id: "2626c3d6be8992c80a2aed8a497fe7331c5b89e94c90cfc2bead8c72a19e6086",
	name: "setUpServer",
	filename: "src/server/yaklet.ts"
}, (opts) => setUpServer.__executeServer(opts));
var setUpServer = createServerFn({ method: "POST" }).validator((data) => ({
	token: text(data?.token),
	email: text(data?.email)
})).handler(setUpServer_createServerFn_handler, async ({ data }) => {
	const session = await api("POST", "/auth/setup", data);
	if (!session.ok) return session;
	return {
		ok: true,
		value: keepSession(session.value)
	};
});
var makeOwnLink_createServerFn_handler = createServerRpc({
	id: "2e0360c746aa454e5b6e959716ea81c454894e22078cd41071054480f5934045",
	name: "makeOwnLink",
	filename: "src/server/yaklet.ts"
}, (opts) => makeOwnLink.__executeServer(opts));
var makeOwnLink = createServerFn({ method: "POST" }).handler(makeOwnLink_createServerFn_handler, () => api("POST", "/me/sign-in-link"));
var makeMemberLink_createServerFn_handler = createServerRpc({
	id: "da42ee7d0c2135763d0a9db2d27deafcb87a582b45c0f9798e61ab96e2d8de56",
	name: "makeMemberLink",
	filename: "src/server/yaklet.ts"
}, (opts) => makeMemberLink.__executeServer(opts));
var makeMemberLink = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	userId: text(data?.userId)
})).handler(makeMemberLink_createServerFn_handler, ({ data }) => api("POST", `/workspaces/${encodeURIComponent(data.workspaceId)}/members/${encodeURIComponent(data.userId)}/sign-in-link`));
var signOut_createServerFn_handler = createServerRpc({
	id: "bce137231c0f1dee391ce12b983e2d4f795178b9f03bcb016595978e60ae932e",
	name: "signOut",
	filename: "src/server/yaklet.ts"
}, (opts) => signOut.__executeServer(opts));
var signOut = createServerFn({ method: "POST" }).handler(signOut_createServerFn_handler, async () => {
	await api("POST", "/auth/logout");
	deleteCookie(COOKIE, { path: "/" });
});
var updateName_createServerFn_handler = createServerRpc({
	id: "0803358a4cbf1f8548ca38250c873225ba88cd2ed42163d5c3be95849696fd41",
	name: "updateName",
	filename: "src/server/yaklet.ts"
}, (opts) => updateName.__executeServer(opts));
var updateName = createServerFn({ method: "POST" }).validator((data) => ({ name: text(data?.name) })).handler(updateName_createServerFn_handler, ({ data }) => api("PATCH", "/me", data));
var setEmailMissed_createServerFn_handler = createServerRpc({
	id: "868feba9f436f15a2e815a8c8d4f3f4537181a56f8a98dcc78195359703b7437",
	name: "setEmailMissed",
	filename: "src/server/yaklet.ts"
}, (opts) => setEmailMissed.__executeServer(opts));
var setEmailMissed = createServerFn({ method: "POST" }).validator((data) => ({ email_missed: data?.on === true })).handler(setEmailMissed_createServerFn_handler, ({ data }) => api("PATCH", "/me", data));
var createWorkspace_createServerFn_handler = createServerRpc({
	id: "7d0b31bed93cf534979cc006739286e0337b82cb4f57092f96d70ee7c44e5d3f",
	name: "createWorkspace",
	filename: "src/server/yaklet.ts"
}, (opts) => createWorkspace.__executeServer(opts));
var createWorkspace = createServerFn({ method: "POST" }).validator((data) => ({ name: text(data?.name) })).handler(createWorkspace_createServerFn_handler, ({ data }) => api("POST", "/workspaces", data));
var acceptInvite_createServerFn_handler = createServerRpc({
	id: "ce567cb16987b82ad8f8b21a4828ea478d8bdfc0f306b3d51abded1bb125bd87",
	name: "acceptInvite",
	filename: "src/server/yaklet.ts"
}, (opts) => acceptInvite.__executeServer(opts));
var acceptInvite = createServerFn({ method: "POST" }).validator((data) => ({ inviteId: text(data?.inviteId) })).handler(acceptInvite_createServerFn_handler, ({ data }) => api("POST", `/invites/${encodeURIComponent(data.inviteId)}/accept`));
var getWorkspace_createServerFn_handler = createServerRpc({
	id: "91eae81cace1870a5105c436d91fe64f272fa64fed95b60fe4b63f4d83e5db1f",
	name: "getWorkspace",
	filename: "src/server/yaklet.ts"
}, (opts) => getWorkspace.__executeServer(opts));
var getWorkspace = createServerFn({ method: "GET" }).validator((data) => ({ workspaceId: text(data?.workspaceId) })).handler(getWorkspace_createServerFn_handler, async ({ data }) => {
	const id = encodeURIComponent(data.workspaceId);
	const [members, invites, channels, ai] = await Promise.all([
		read(`/workspaces/${id}/members`),
		read(`/workspaces/${id}/invites`),
		read(`/workspaces/${id}/channels`).catch(() => null),
		read(`/workspaces/${id}/ai`).catch(() => null)
	]);
	if (!members.ok) return null;
	return {
		members: members.value,
		invites: invites.ok ? invites.value : [],
		ai: ai?.ok ? ai.value : null,
		channels: channels?.ok ? channels.value.filter((channel) => channel.kind !== "direct" && !channel.archived).map(({ id, kind, name }) => ({
			id,
			kind,
			name
		})) : []
	};
});
var getIntegrations_createServerFn_handler = createServerRpc({
	id: "0e6ad624e69f424b8061e79bd78c41f321f4be7b7ea2765fd01c6bbd335cb273",
	name: "getIntegrations",
	filename: "src/server/yaklet.ts"
}, (opts) => getIntegrations.__executeServer(opts));
var getIntegrations = createServerFn({ method: "GET" }).validator((data) => ({ workspaceId: text(data?.workspaceId) })).handler(getIntegrations_createServerFn_handler, async ({ data }) => {
	const id = encodeURIComponent(data.workspaceId);
	const [members, vault, sites, models, web, info, ai, apps, channels] = await Promise.all([
		read(`/workspaces/${id}/members`),
		read(`/workspaces/${id}/vault`).catch(() => null),
		read(`/workspaces/${id}/sites`).catch(() => null),
		read(`/workspaces/${id}/models`).catch(() => null),
		read(`/workspaces/${id}/web`).catch(() => null),
		read("/info").catch(() => null),
		read(`/workspaces/${id}/ai`).catch(() => null),
		read(`/workspaces/${id}/apps`).catch(() => null),
		read(`/workspaces/${id}/channels`).catch(() => null)
	]);
	if (!members.ok) return null;
	return {
		ai: ai?.ok ? ai.value : null,
		apps: apps?.ok ? apps.value : null,
		channels: channels?.ok ? channels.value.filter((channel) => channel.kind !== "direct" && !channel.archived).map(({ id, name, kind }) => ({
			id,
			name,
			kind
		})) : [],
		names: Object.fromEntries(members.value.map((member) => [member.user_id, member.name])),
		vault: vault?.ok ? vault.value : null,
		sites: vault?.ok && sites?.ok ? sites.value : null,
		models: models?.ok ? models.value : null,
		web: web?.ok ? web.value : null,
		hosted: info?.ok ? info.value.hosted : false
	};
});
var appPath = (workspaceId, rest = "") => `/workspaces/${encodeURIComponent(workspaceId)}/apps${rest}`;
var plainId = (value) => typeof value === "string" && /^[A-Za-z0-9_-]+$/.test(value) ? value : "";
/** Adds an app; its token comes back this once. Owners and admins only. */
var createApp_createServerFn_handler = createServerRpc({
	id: "ff431cd1a2ee7e7ecb68ab0bd5e4cca73eb36f80f9d9f18a283e30aebb91520d",
	name: "createApp",
	filename: "src/server/yaklet.ts"
}, (opts) => createApp.__executeServer(opts));
var createApp = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	name: text(data?.name),
	about: text(data?.about),
	scopes: Array.isArray(data?.scopes) ? data.scopes.map(text) : []
})).handler(createApp_createServerFn_handler, ({ data }) => api("POST", appPath(data.workspaceId), {
	name: data.name,
	about: data.about,
	scopes: data.scopes
}));
var setAppScopes_createServerFn_handler = createServerRpc({
	id: "b5901d8960d85f0eee7de0866bdbe91c34e76c640960e4d62d497326171c401a",
	name: "setAppScopes",
	filename: "src/server/yaklet.ts"
}, (opts) => setAppScopes.__executeServer(opts));
var setAppScopes = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId),
	scopes: Array.isArray(data?.scopes) ? data.scopes.map(text) : []
})).handler(setAppScopes_createServerFn_handler, ({ data }) => api("PATCH", appPath(data.workspaceId, `/${data.appId}`), { scopes: data.scopes }));
var removeApp_createServerFn_handler = createServerRpc({
	id: "1a3b7de89c794e803970251a01155a032edd1266824b747f4c57e9c3cf7fffea",
	name: "removeApp",
	filename: "src/server/yaklet.ts"
}, (opts) => removeApp.__executeServer(opts));
var removeApp = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId)
})).handler(removeApp_createServerFn_handler, ({ data }) => api("DELETE", appPath(data.workspaceId, `/${data.appId}`)));
var newAppToken_createServerFn_handler = createServerRpc({
	id: "ee526fe525c07334d7db1fbf513d6dbda5ade598001b517a4fe666f4673ba8ee",
	name: "newAppToken",
	filename: "src/server/yaklet.ts"
}, (opts) => newAppToken.__executeServer(opts));
var newAppToken = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId)
})).handler(newAppToken_createServerFn_handler, ({ data }) => api("POST", appPath(data.workspaceId, `/${data.appId}/token`)));
var addWebhook_createServerFn_handler = createServerRpc({
	id: "5a737352278d6a0ce0fa014a0058deb9125254ae0bc69fa9c0f8b9160c7ddb49",
	name: "addWebhook",
	filename: "src/server/yaklet.ts"
}, (opts) => addWebhook.__executeServer(opts));
var addWebhook = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId),
	channelId: text(data?.channelId)
})).handler(addWebhook_createServerFn_handler, ({ data }) => api("POST", appPath(data.workspaceId, `/${data.appId}/webhooks`), { channel_id: data.channelId }));
var newWebhookAddress_createServerFn_handler = createServerRpc({
	id: "1de7181671b85c406abdd14b87cee4d68bbc88263ea144c0025b6a22398df7d1",
	name: "newWebhookAddress",
	filename: "src/server/yaklet.ts"
}, (opts) => newWebhookAddress.__executeServer(opts));
var newWebhookAddress = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId),
	hookId: plainId(data?.hookId)
})).handler(newWebhookAddress_createServerFn_handler, ({ data }) => api("POST", appPath(data.workspaceId, `/${data.appId}/webhooks/${data.hookId}/secret`)));
var removeWebhook_createServerFn_handler = createServerRpc({
	id: "d2c59a0e63e9ed133b58cb79b6da1c9b5399840c4388d0510f47cd402bda7c9b",
	name: "removeWebhook",
	filename: "src/server/yaklet.ts"
}, (opts) => removeWebhook.__executeServer(opts));
var removeWebhook = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	appId: plainId(data?.appId),
	hookId: plainId(data?.hookId)
})).handler(removeWebhook_createServerFn_handler, ({ data }) => api("DELETE", appPath(data.workspaceId, `/${data.appId}/webhooks/${data.hookId}`)));
var setAi_createServerFn_handler = createServerRpc({
	id: "04fbf207d855f9521e54fa7ad35b749cb48dc7bb7c9e06e13cbd027698aee61f",
	name: "setAi",
	filename: "src/server/yaklet.ts"
}, (opts) => setAi.__executeServer(opts));
var setAi = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	agents: typeof data?.agents === "boolean" ? data.agents : void 0,
	voice: typeof data?.voice === "boolean" ? data.voice : void 0
})).handler(setAi_createServerFn_handler, ({ data }) => api("PUT", `/workspaces/${encodeURIComponent(data.workspaceId)}/ai`, {
	agents: data.agents,
	voice: data.voice
}));
var getBalances_createServerFn_handler = createServerRpc({
	id: "f60f2ffbcc9b4d18694b7e3e4c8b547cab8641f08cff2b68468498108c6431be",
	name: "getBalances",
	filename: "src/server/yaklet.ts"
}, (opts) => getBalances.__executeServer(opts));
var getBalances = createServerFn({ method: "GET" }).validator((data) => ({ workspaceId: text(data?.workspaceId) })).handler(getBalances_createServerFn_handler, ({ data }) => api("GET", `/workspaces/${encodeURIComponent(data.workspaceId)}/balances`));
var setModels_createServerFn_handler = createServerRpc({
	id: "d9401aeb7c962bab5000e0c0cfb90d506b4fa7fa31c0e19726bfdee7556ffbac",
	name: "setModels",
	filename: "src/server/yaklet.ts"
}, (opts) => setModels.__executeServer(opts));
var setModels = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	source: [
		"off",
		"provided",
		"own"
	].includes(data?.source) ? data.source : "off",
	gateway: [
		"open_router",
		"vercel",
		"cloudflare"
	].includes(data?.gateway) ? data.gateway : void 0,
	key: data?.key ? text(data.key) : void 0,
	account: data?.account ? text(data.account) : void 0,
	gatewayId: data?.gatewayId ? text(data.gatewayId) : void 0,
	monthlyTokens: typeof data?.monthlyTokens === "number" && Number.isFinite(data.monthlyTokens) && data.monthlyTokens >= 0 ? Math.floor(data.monthlyTokens) : void 0
})).handler(setModels_createServerFn_handler, ({ data }) => api("PUT", `/workspaces/${encodeURIComponent(data.workspaceId)}/models`, {
	source: data.source,
	gateway: data.gateway,
	key: data.key,
	account: data.account,
	gateway_id: data.gatewayId,
	monthly_tokens: data.monthlyTokens
}));
var setWebTools_createServerFn_handler = createServerRpc({
	id: "d9e7d80e0384b9f1155347ac0ac1fcdd4c0b95fe7ba54c9eb98625889d79aafb",
	name: "setWebTools",
	filename: "src/server/yaklet.ts"
}, (opts) => setWebTools.__executeServer(opts));
var setWebTools = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	source: [
		"off",
		"provided",
		"own"
	].includes(data?.source) ? data.source : "off",
	key: data?.key ? text(data.key) : void 0,
	search: typeof data?.search === "boolean" ? data.search : void 0,
	pages: typeof data?.pages === "boolean" ? data.pages : void 0
})).handler(setWebTools_createServerFn_handler, ({ data }) => api("PUT", `/workspaces/${encodeURIComponent(data.workspaceId)}/web`, {
	source: data.source,
	key: data.key,
	search: data.search,
	pages: data.pages
}));
/** The vault's names for the Cloudflare integration's token and account,
* as wrangler and Sites look for them. */
var CLOUDFLARE_TOKEN = "CLOUDFLARE_API_TOKEN";
var CLOUDFLARE_ACCOUNT = "CLOUDFLARE_ACCOUNT_ID";
var CLOUDFLARE_NOTE = "From the Cloudflare integration: deploys to the company’s account.";
/** Sets up Cloudflare: its token, and the account if the token reaches
* more than one, kept in the vault by the names its tools look for. A new
* one is for owners' and admins' agents; one there keeps who may use it.
* The token is saved first: if the account then isn't, it says why.
* Owners and admins only. */
var setCloudflare_createServerFn_handler = createServerRpc({
	id: "23d80060f6aa2c2685ced5b606d3b6b3e4ad5221eb59a4dd75cefc0a64725fd2",
	name: "setCloudflare",
	filename: "src/server/yaklet.ts"
}, (opts) => setCloudflare.__executeServer(opts));
var setCloudflare = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	token: text(data?.token).trim(),
	account: data?.account ? text(data.account).trim() : void 0
})).handler(setCloudflare_createServerFn_handler, async ({ data }) => {
	const id = encodeURIComponent(data.workspaceId);
	const vault = await api("GET", `/workspaces/${id}/vault`);
	if (!vault.ok) return vault;
	const there = new Set(vault.value.map((secret) => secret.name));
	const put = (name, value) => api("PUT", `/workspaces/${id}/vault/${name}`, there.has(name) ? { value } : {
		value,
		note: CLOUDFLARE_NOTE,
		agents: "admins"
	});
	const token = await put(CLOUDFLARE_TOKEN, data.token);
	if (!token.ok) return token;
	if (data.account) {
		const account = await put(CLOUDFLARE_ACCOUNT, data.account);
		if (!account.ok) return {
			ok: true,
			value: { accountProblem: account.error }
		};
	}
	return {
		ok: true,
		value: {}
	};
});
var removeCloudflare_createServerFn_handler = createServerRpc({
	id: "063542a77c9cc37e8575754be5e253145765e47038584e1bc7794931bba43d59",
	name: "removeCloudflare",
	filename: "src/server/yaklet.ts"
}, (opts) => removeCloudflare.__executeServer(opts));
var removeCloudflare = createServerFn({ method: "POST" }).validator((data) => ({ workspaceId: text(data?.workspaceId) })).handler(removeCloudflare_createServerFn_handler, async ({ data }) => {
	const id = encodeURIComponent(data.workspaceId);
	const vault = await api("GET", `/workspaces/${id}/vault`);
	if (!vault.ok) return vault;
	for (const name of [CLOUDFLARE_TOKEN, CLOUDFLARE_ACCOUNT]) {
		if (!vault.value.some((secret) => secret.name === name)) continue;
		const removed = await api("DELETE", `/workspaces/${id}/vault/${name}`);
		if (!removed.ok) return removed;
	}
	return {
		ok: true,
		value: void 0
	};
});
var setSecret_createServerFn_handler = createServerRpc({
	id: "8685ac15717d077eaa1f09f8813e3ccc44f7bcdea31d1fb15a5cb3692e31bade",
	name: "setSecret",
	filename: "src/server/yaklet.ts"
}, (opts) => setSecret.__executeServer(opts));
var setSecret = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	name: text(data?.name),
	value: text(data?.value),
	add: data?.add ? { note: text(data.add.note) } : void 0
})).handler(setSecret_createServerFn_handler, ({ data }) => api("PUT", `/workspaces/${encodeURIComponent(data.workspaceId)}/vault/${encodeURIComponent(data.name)}`, data.add ? {
	value: data.value,
	note: data.add.note,
	agents: "admins",
	only_new: true
} : { value: data.value }));
var removeSecret_createServerFn_handler = createServerRpc({
	id: "421039d1b18f3b0038fc97743bec141e7e44dfcf83d7452c9a352a15c80c98e9",
	name: "removeSecret",
	filename: "src/server/yaklet.ts"
}, (opts) => removeSecret.__executeServer(opts));
var removeSecret = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	name: text(data?.name)
})).handler(removeSecret_createServerFn_handler, ({ data }) => api("DELETE", `/workspaces/${encodeURIComponent(data.workspaceId)}/vault/${encodeURIComponent(data.name)}`));
var createInvite_createServerFn_handler = createServerRpc({
	id: "7c00da733f9562ce074a04051a1ff02ce9bff04212d8e601c260a042580765b4",
	name: "createInvite",
	filename: "src/server/yaklet.ts"
}, (opts) => createInvite.__executeServer(opts));
var createInvite = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	email: text(data?.email),
	guest: data?.guest ? {
		channel_ids: Array.isArray(data.guest.channel_ids) ? data.guest.channel_ids.map(text) : [],
		single_channel: data.guest.single_channel === true,
		until_ms: typeof data.guest.until_ms === "number" ? data.guest.until_ms : void 0
	} : void 0
})).handler(createInvite_createServerFn_handler, ({ data }) => api("POST", `/workspaces/${encodeURIComponent(data.workspaceId)}/invites`, {
	email: data.email,
	guest: data.guest
}));
var revokeInvite_createServerFn_handler = createServerRpc({
	id: "05e3fb6d796226a0ad4cfa25d46d145fff9f8f6c498281a4c2ddceb7f3fed812",
	name: "revokeInvite",
	filename: "src/server/yaklet.ts"
}, (opts) => revokeInvite.__executeServer(opts));
var revokeInvite = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	inviteId: text(data?.inviteId)
})).handler(revokeInvite_createServerFn_handler, ({ data }) => api("DELETE", `/workspaces/${encodeURIComponent(data.workspaceId)}/invites/${encodeURIComponent(data.inviteId)}`));
var updateMember_createServerFn_handler = createServerRpc({
	id: "5fcb87851d588cf17f5b28e0ea6a109838532a7ff1f97ce4734894ba8a514cad",
	name: "updateMember",
	filename: "src/server/yaklet.ts"
}, (opts) => updateMember.__executeServer(opts));
var updateMember = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	userId: text(data?.userId),
	role: text(data?.role)
})).handler(updateMember_createServerFn_handler, ({ data }) => api("PATCH", `/workspaces/${encodeURIComponent(data.workspaceId)}/members/${encodeURIComponent(data.userId)}`, { role: data.role }));
var transferOwnership_createServerFn_handler = createServerRpc({
	id: "acc29ee1456959a872a3af6b0b821649049bba25a652c29b0fb7e103a07f1696",
	name: "transferOwnership",
	filename: "src/server/yaklet.ts"
}, (opts) => transferOwnership.__executeServer(opts));
var transferOwnership = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	userId: text(data?.userId)
})).handler(transferOwnership_createServerFn_handler, ({ data }) => api("POST", `/workspaces/${encodeURIComponent(data.workspaceId)}/primary-owner`, { user_id: data.userId }));
var removeMember_createServerFn_handler = createServerRpc({
	id: "a59a5f5f3417d9e9522a4078d14d02bd079fd489956af85161e6a4ef2765cb22",
	name: "removeMember",
	filename: "src/server/yaklet.ts"
}, (opts) => removeMember.__executeServer(opts));
var removeMember = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	userId: text(data?.userId)
})).handler(removeMember_createServerFn_handler, ({ data }) => api("DELETE", `/workspaces/${encodeURIComponent(data.workspaceId)}/members/${encodeURIComponent(data.userId)}`));
var updateWorkspace_createServerFn_handler = createServerRpc({
	id: "7d61c1984b3db550ea6c95cd1dfa74969fba769bad827a83d908ad8f093b5f21",
	name: "updateWorkspace",
	filename: "src/server/yaklet.ts"
}, (opts) => updateWorkspace.__executeServer(opts));
var updateWorkspace = createServerFn({ method: "POST" }).validator((data) => ({
	workspaceId: text(data?.workspaceId),
	membersCanInvite: data?.membersCanInvite === true
})).handler(updateWorkspace_createServerFn_handler, ({ data }) => api("PATCH", `/workspaces/${encodeURIComponent(data.workspaceId)}`, { members_can_invite: data.membersCanInvite }));
export { acceptInvite_createServerFn_handler, addWebhook_createServerFn_handler, createApp_createServerFn_handler, createInvite_createServerFn_handler, createWorkspace_createServerFn_handler, getBalances_createServerFn_handler, getIntegrations_createServerFn_handler, getMe_createServerFn_handler, getServerInfo_createServerFn_handler, getWorkspace_createServerFn_handler, makeMemberLink_createServerFn_handler, makeOwnLink_createServerFn_handler, newAppToken_createServerFn_handler, newWebhookAddress_createServerFn_handler, peekSignInLink_createServerFn_handler, removeApp_createServerFn_handler, removeCloudflare_createServerFn_handler, removeMember_createServerFn_handler, removeSecret_createServerFn_handler, removeWebhook_createServerFn_handler, requestCode_createServerFn_handler, revokeInvite_createServerFn_handler, setAi_createServerFn_handler, setAppScopes_createServerFn_handler, setCloudflare_createServerFn_handler, setEmailMissed_createServerFn_handler, setModels_createServerFn_handler, setSecret_createServerFn_handler, setUpServer_createServerFn_handler, setWebTools_createServerFn_handler, signInWithLink_createServerFn_handler, signOut_createServerFn_handler, transferOwnership_createServerFn_handler, updateMember_createServerFn_handler, updateName_createServerFn_handler, updateWorkspace_createServerFn_handler, verifyCode_createServerFn_handler };

//# sourceMappingURL=yaklet-cwDpKe0s.js.map