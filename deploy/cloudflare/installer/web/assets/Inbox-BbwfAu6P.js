import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { A as channelTitle, Y as team, k as Queue } from "./w._workspaceId.index-_froopRk.js";
import { $ as Button, G as desktop, it as Problem } from "./router-DQ6Pf5U2.js";
// src/components/chat/Alerts.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
var minutes = (s) => Number(s.slice(0, 2)) * 60 + Number(s.slice(3));
function Alerts({ workspace }) {
	const [config, set] = (0, import_react.useState)(), [error, fail] = (0, import_react.useState)(""), [busy, lock] = (0, import_react.useState)(false);
	const url = "/api/workspaces/" + workspace + "/inbox";
	(0, import_react.useEffect)(() => {
		(async () => {
			const sub = await (await navigator.serviceWorker?.getRegistration())?.pushManager?.getSubscription();
			set(await team(workspace, "push", {
				action: "status",
				endpoint: sub?.endpoint ?? ""
			}));
		})().catch((e) => fail(e.message));
	}, [workspace]);
	(0, import_react.useEffect)(() => {
		if (config && !config.active && typeof caches !== "undefined") caches.open("yaklet-alerts").then((store) => store.delete(url)).catch(() => {});
	}, [config, url]);
	async function enable(form, remove = false) {
		if (!config?.key) return;
		lock(true);
		fail("");
		try {
			if (!("PushManager" in window) || !("Notification" in window)) throw Error("Use a supported browser. On iPhone, open Yaklet from your Home Screen.");
			if (!remove && await Notification.requestPermission() !== "granted") throw Error("Allow notifications in this browser first.");
			await navigator.serviceWorker.register("/push.js");
			const reg = await navigator.serviceWorker.ready, store = await caches.open("yaklet-alerts");
			let sub = await reg.pushManager.getSubscription();
			if (remove) {
				if (sub) await team(workspace, "push", {
					action: "remove",
					endpoint: sub.endpoint
				});
				await store.delete(url);
				if (sub && !(await store.keys()).length) await sub.unsubscribe();
			} else {
				sub ??= await reg.pushManager.subscribe({
					userVisibleOnly: true,
					applicationServerKey: config.key
				});
				await team(workspace, "push", {
					action: "add",
					endpoint: sub.endpoint,
					offset: (/* @__PURE__ */ new Date()).getTimezoneOffset(),
					quiet_start: minutes(String(form.get("start"))),
					quiet_end: minutes(String(form.get("end")))
				});
				await store.put(url, new Response("enabled"));
			}
			set({
				...config,
				active: !remove
			});
		} catch (e) {
			fail(String(e));
		} finally {
			lock(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("details", {
		className: "my-2 text-xs text-ink-soft",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("summary", {
			className: "w-fit cursor-pointer",
			children: ["Background alerts", config?.active ? " · On" : ""]
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "my-2 max-w-lg space-y-2",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "Get private alerts for direct messages and mentions when the app is closed. Message text stays off the lock screen. On iPhone, add Yaklet to the Home Screen first." }),
				error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
				config && !config.key ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "Server setup required. Ask the workspace operator to configure Web Push." }) : config?.active ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					disabled: busy,
					variant: "plain",
					onClick: () => enable(new FormData(), true),
					children: "Turn off for this workspace"
				}) : config && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
					className: "flex flex-wrap items-center gap-2",
					onSubmit: (e) => {
						e.preventDefault();
						enable(new FormData(e.currentTarget));
					},
					children: [
						"Quiet hours",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
							required: true,
							type: "time",
							"aria-label": "Start",
							name: "start",
							defaultValue: "22:00"
						}),
						" ",
						"to",
						" ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
							required: true,
							type: "time",
							"aria-label": "End",
							name: "end",
							defaultValue: "08:00"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							type: "submit",
							disabled: busy,
							children: "Enable on this device"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "Use equal times for no quiet hours. Times use the current UTC offset." })
					]
				})
			]
		})]
	});
}
// src/components/chat/Inbox.tsx
function Inbox({ workspace, state, back, open }) {
	const [filter, pick] = (0, import_react.useState)("All"), [items, set] = (0, import_react.useState)(), [error, fail] = (0, import_react.useState)(""), [rev, bump] = (0, import_react.useState)(0), [before, page] = (0, import_react.useState)();
	(0, import_react.useEffect)(() => {
		let live = true;
		set(void 0);
		fail("");
		team(workspace, "inbox", {
			action: "list",
			filter,
			before
		}).then((rows) => {
			if (live) set(rows);
		}).catch((e) => {
			if (live) fail(e.message);
		});
		return () => {
			live = false;
		};
	}, [
		filter,
		workspace,
		before,
		rev
	]);
	function reset() {
		page(void 0);
		bump((n) => n + 1);
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("section", {
		className: "min-h-0 flex-1 overflow-auto p-4 text-[13px]",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
				className: "flex items-center gap-3",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
						className: "cursor-pointer md:hidden",
						onClick: back,
						children: "‹ Back"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
						className: "mr-auto text-base font-semibold",
						children: "Inbox"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						variant: "quiet",
						onClick: reset,
						children: "Refresh"
					})
				]
			}),
			!desktop() && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Alerts, { workspace }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Queue, {
				workspace,
				refresh: rev,
				open
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "my-3 flex flex-wrap gap-1",
				children: [
					"All",
					"Unread",
					"Mentions",
					"Replies",
					"DMs"
				].map((t) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
					className: "min-h-8 cursor-pointer rounded-md px-2 text-ink-soft hover:bg-ground aria-pressed:bg-line aria-pressed:text-ink",
					"aria-pressed": filter === t,
					onClick: () => {
						pick(t);
						reset();
					},
					children: t
				}, t))
			}),
			error ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }) : !items ? "Loading…" : !items.length ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "py-6 text-ink-soft",
				children: "Nothing here yet. Mentions, direct messages and replies appear here."
			}) : null,
			items?.map((m) => {
				const c = state.channels.find((c) => c.id === m.channel_id);
				if (!c) return null;
				return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex items-center gap-2 border-b border-line py-2",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
						className: "min-w-0 flex-1 cursor-pointer rounded-md p-2 text-left hover:bg-ground",
						onClick: async () => {
							try {
								await team(workspace, "inbox", {
									channel: c.id,
									id: m.id,
									action: "read"
								});
								open(m);
							} catch (e) {
								fail(String(e));
							}
						},
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "flex flex-wrap items-center gap-x-2 text-xs text-ink-soft",
							children: [
								!!m.unread && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									"aria-label": "Unread",
									className: "size-2 rounded-full bg-blue"
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", {
									className: "text-ink wrap-anywhere",
									children: m.author
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
									className: "truncate",
									children: [
										m.direct ? "DM" : m.mention ? "Mention" : m.parent_id ? "Reply" : "Message",
										" ",
										"· ",
										c.kind === "direct" ? "" : "#",
										channelTitle(state, c)
									]
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("time", { children: new Date(m.sent_at_ms).toLocaleString() })
							]
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							dir: "auto",
							className: "mt-1 line-clamp-2 wrap-anywhere",
							children: m.body || "Attachment"
						})]
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						variant: "quiet",
						onClick: async () => {
							try {
								await team(workspace, "inbox", {
									channel: c.id,
									id: m.id,
									action: m.unread ? "read" : "unread"
								});
								bump((n) => n + 1);
							} catch (e) {
								fail(String(e));
							}
						},
						children: m.unread ? "Mark read" : "Mark unread"
					})]
				}, m.id);
			}),
			items?.length === 50 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				variant: "quiet",
				onClick: () => page(items.at(-1)?.id),
				children: "Older messages"
			})
		]
	});
}
export { Inbox as default };

//# sourceMappingURL=Inbox-BbwfAu6P.js.map