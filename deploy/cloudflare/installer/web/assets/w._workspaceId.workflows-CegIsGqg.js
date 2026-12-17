import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { $ as Button, et as Card, it as Problem, n as Route } from "./router-DfLuT44I.js";
import { n as input, t as flow } from "./workflows-Ad3af5Bu.js";
import { t as Run } from "./Run-vh_q0Cp4.js";
// src/components/workflows/Builder.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
function Builder({ workspace, catalog, saved }) {
	const [id, choose] = (0, import_react.useState)("");
	const managed = catalog.items.filter((i) => i.permission === "manage");
	const item = managed.find((i) => i.connector.id === id) ?? managed[0];
	if (!item) return null;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
		className: "space-y-3",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-[15px] font-semibold",
				children: "Set up a workflow"
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-ink-soft",
				children: "Choose when your team can take an action."
			})] }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "block font-semibold",
				children: ["1 · Choose the action", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("select", {
					className: input + " mt-1 block w-full font-normal",
					value: item.connector.id,
					onChange: (e) => choose(e.target.value),
					children: managed.map(({ connector: c }) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("option", {
						value: c.id,
						children: [
							c.name,
							" · ",
							c.button
						]
					}, c.id))
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Steps, {
				workspace,
				item,
				saved: (rule) => saved({
					...catalog,
					items: catalog.items.map((i) => i === item ? {
						...i,
						rule
					} : i)
				})
			}, item.connector.id)
		]
	});
}
function Steps({ workspace, item, saved }) {
	const [r, set] = (0, import_react.useState)(item.rule), [error, problem] = (0, import_react.useState)(""), [busy, wait] = (0, import_react.useState)(false), [done, finish] = (0, import_react.useState)(false);
	const update = (v) => {
		set({
			...r,
			...v
		});
		finish(false);
	};
	async function save() {
		wait(true);
		problem("");
		try {
			const next = await flow(workspace, "configure", {
				connector: item.connector.id,
				rule: {
					...r,
					status: r.status.trim()
				}
			});
			set(next);
			saved(next);
			finish(true);
		} catch (e) {
			problem(e.message);
		} finally {
			wait(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("fieldset", {
		className: "space-y-3",
		disabled: busy,
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "block font-semibold",
				children: ["2 · Only when status matches", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					value: r.status,
					placeholder: "Any status",
					maxLength: 128,
					className: input + " mt-1 block w-full font-normal",
					onChange: (e) => update({ status: e.target.value })
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "flex gap-3 items-start",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					type: "checkbox",
					className: "mt-1 size-4 accent-blue",
					checked: r.monitor,
					onChange: (e) => update({ monitor: e.target.checked })
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: "Watch incoming events" }), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "block text-ink-soft",
					children: "Send matches to the managers’ inbox for review."
				})] })]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "flex gap-3 items-start",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					type: "checkbox",
					className: "mt-1 size-4 accent-blue",
					checked: r.approval,
					onChange: (e) => update({ approval: e.target.checked })
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: "Require a second person" }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
					className: "block text-ink-soft",
					children: [
						"A different ",
						item.group,
						" manager must approve the request."
					]
				})] })]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "block font-semibold",
				children: ["3 · What should the team check?", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					value: r.note,
					placeholder: "Optional instructions",
					maxLength: 120,
					className: input + " mt-1 block w-full font-normal",
					onChange: (e) => update({ note: e.target.value })
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "flex flex-wrap items-center gap-2 rounded-md bg-ground p-2 font-semibold",
				children: r.paused ? "Paused" : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", { children: r.status || "Any status" }),
					" →",
					" ",
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", { children: r.approval ? "Manager approval" : "Your confirmation" }),
					" ",
					"→ ",
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", { children: item.connector.button })
				] })
			}),
			error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-wrap items-center gap-4",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						busy,
						onClick: save,
						children: "Save workflow"
					}),
					done && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						role: "status",
						children: "Saved"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
						className: "ml-auto flex items-center gap-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
							type: "checkbox",
							checked: r.paused,
							onChange: (e) => update({ paused: e.target.checked })
						}), "Pause workflow"]
					})
				]
			}),
			r.version > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-xs text-ink-soft",
				children: "Changing this workflow expires its pending requests."
			})
		]
	});
}
// src/components/workflows/Inbox.tsx
function Inbox({ workspace, inspect }) {
	const [queue, set] = (0, import_react.useState)();
	const [review, open] = (0, import_react.useState)();
	const [task, write] = (0, import_react.useState)("");
	const [days, due] = (0, import_react.useState)(1);
	const [error, problem] = (0, import_react.useState)(""), [busy, wait] = (0, import_react.useState)(false), [notice, notify] = (0, import_react.useState)("");
	async function dismiss(e) {
		wait(true);
		problem("");
		try {
			set(await flow(workspace, "dismiss", {
				connector: e.connector,
				request: e.id
			}));
		} catch (err) {
			problem(err.message);
		} finally {
			wait(false);
		}
	}
	async function run(action, r, id) {
		wait(true);
		problem("");
		notify("");
		open(void 0);
		try {
			if (action === "review" && r) {
				const check = await flow(workspace, "lookup", {
					record: r.record,
					connector: r.connector
				});
				if (check.preview !== r.preview) throw Error("The record changed. Decline this request and ask for a fresh one.");
				open({
					id: r.id,
					check
				});
				return;
			}
			if (action === "approve" && r && review?.id === r.id) {
				const response = await flow(workspace, "approve", {
					request: r.id,
					connector: r.connector,
					record: r.record,
					confirmed: true,
					preview: r.preview
				});
				notify(r.button + " · " + response.state);
				action = "inbox";
			}
			set(await flow(workspace, action, action === "task" ? {
				task,
				days
			} : { request: r?.id ?? id }));
			if (action === "task") write("");
		} catch (e) {
			problem(e.message);
		} finally {
			wait(false);
		}
	}
	(0, import_react.useEffect)(() => {
		run("inbox");
	}, [workspace]);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("fieldset", {
		disabled: busy,
		className: "min-w-0 space-y-3",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex justify-between items-center",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
					className: "text-[15px] font-semibold",
					children: "Needs your attention"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "quiet",
					onClick: () => run("inbox"),
					children: "Refresh"
				})]
			}),
			error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
			notice && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				role: "status",
				className: "rounded-lg bg-emerald-50 p-3 text-emerald-900",
				children: notice
			}),
			queue?.events.map((e) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
				className: "space-y-3 wrap-anywhere",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
						className: "text-xs font-semibold text-ink-soft",
						children: ["Incoming event · ", new Date(e.received).toLocaleString()]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("h3", {
						className: "font-semibold text-[14px]",
						children: [
							e.button,
							" · ",
							e.record
						]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex flex-wrap gap-3",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							onClick: () => inspect(e),
							children: "Open workflow"
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							variant: "quiet",
							onClick: () => dismiss(e),
							children: "Dismiss for team"
						})]
					})
				]
			}, e.id)),
			queue?.requests.map((r) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
				className: "space-y-3 wrap-anywhere",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
						className: "text-xs font-semibold text-ink-soft",
						children: [
							r.mine ? "Waiting for another manager" : r.name + " asked for approval",
							" ",
							"· ",
							new Date(r.created).toLocaleString()
						]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("h3", {
						className: "font-semibold text-[14px]",
						children: [
							r.button,
							" · ",
							r.record
						]
					}),
					review?.id === r.id && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "space-y-2 rounded-md bg-ground p-2",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: review.check.record.title }),
							/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", { children: [
								review.check.record.status,
								" · Checked",
								" ",
								new Date(review.check.checked).toLocaleTimeString()
							] }),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: review.check.rule.note })
						]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex flex-wrap gap-3",
						children: [!r.mine && (review?.id === r.id ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							onClick: () => run("approve", r),
							children: "Approve action"
						}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							onClick: () => run("review", r),
							children: "Review request"
						})), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							variant: "quiet",
							onClick: () => run("decline", r),
							children: r.mine ? "Withdraw" : "Decline"
						})]
					})
				]
			}, r.id)),
			queue && !queue.requests.length && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-ink-soft",
				children: "No pending approvals."
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
				className: "space-y-3",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
						className: "font-semibold text-[14px]",
						children: "My tasks"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
						className: "flex flex-wrap gap-2",
						onSubmit: (e) => {
							e.preventDefault();
							run("task");
						},
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
								value: task,
								onChange: (e) => write(e.target.value),
								required: true,
								maxLength: 240,
								"aria-label": "New task",
								placeholder: "What needs following up?",
								className: input + " min-w-40 flex-1"
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
								"aria-label": "Due",
								value: days,
								onChange: (e) => due(Number(e.target.value)),
								className: input,
								children: [
									/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
										value: 1,
										children: "Tomorrow"
									}),
									/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
										value: 3,
										children: "In 3 days"
									}),
									/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
										value: 7,
										children: "In a week"
									})
								]
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
								disabled: !task.trim(),
								children: "Add task"
							})
						]
					}),
					queue?.tasks.map((t) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex flex-wrap items-center gap-3 border-t border-blue-tint pt-3",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "mr-auto wrap-anywhere",
								children: t.text
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
								className: t.due < Date.now() ? "text-amber-800" : "text-ink-soft",
								children: ["Due ", new Date(t.due).toLocaleDateString()]
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
								variant: "quiet",
								onClick: () => run("complete", void 0, t.id),
								children: "Done"
							})
						]
					}, t.id))
				]
			})
		]
	});
}
// src/components/workflows/Activity.tsx
function Activity({ workspace }) {
	const [period, choose] = (0, import_react.useState)("7"), [revision, bump] = (0, import_react.useState)(0);
	const [data, set] = (0, import_react.useState)();
	const [error, problem] = (0, import_react.useState)("");
	(0, import_react.useEffect)(() => {
		let live = true;
		set(void 0);
		problem("");
		flow(workspace, "activity", { period }).then((v) => {
			if (live) set(v);
		}).catch((e) => {
			if (live) problem(e.message);
		});
		return () => {
			live = false;
		};
	}, [
		workspace,
		period,
		revision
	]);
	const rows = data?.rows ?? [];
	const sum = (k) => rows.reduce((total, r) => total + r[k], 0);
	const max = Math.max(1, ...rows.map((r) => r.runs));
	const label = data?.mode === "demo" ? "Simulated" : "Accepted";
	const complete = sum("success") + sum("unknown");
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
		className: "space-y-3",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-wrap items-center gap-3",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
						className: "mr-auto text-[15px] font-semibold",
						children: "Workflow activity"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
						"aria-label": "Activity period",
						className: input,
						value: period,
						onChange: (e) => choose(e.target.value),
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
								value: "1",
								children: "Last 24 hours"
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
								value: "7",
								children: "Last 7 days"
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
								value: "30",
								children: "Last 30 days"
							})
						]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						variant: "quiet",
						onClick: () => bump(revision + 1),
						children: "Refresh"
					})
				]
			}),
			error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
			data && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
					className: "grid grid-cols-2 gap-2 sm:grid-cols-4",
					children: [
						[label, sum("success")],
						["Unconfirmed", sum("unknown")],
						["Awaiting review", sum("waiting")],
						["Declined", sum("declined")]
					].map(([title, value]) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "rounded-md bg-ground p-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
							className: "text-xs text-ink-soft",
							children: title
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", {
							className: "block text-lg tabular-nums",
							children: value
						})]
					}, title))
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
					className: "font-semibold",
					children: "Attempts by action"
				}),
				!rows.length && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "No activity in the workflows you manage." }),
				rows.map((r) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "space-y-2",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
							className: "flex justify-between gap-2",
							children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [
								r.name,
								" · ",
								r.button
							] }), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: r.runs })]
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
							className: "flex h-2 overflow-hidden rounded-full bg-blue-wash",
							children: [
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
									className: "bg-blue",
									style: { width: 100 * r.success / max + "%" }
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
									className: "bg-amber-500",
									style: { width: 100 * r.unknown / max + "%" }
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
									className: "bg-slate-400",
									style: { width: 100 * (r.runs - r.unknown - r.success) / max + "%" }
								})
							]
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
							className: "text-xs text-ink-soft",
							children: [
								[r.success, label.toLowerCase()],
								[r.unknown, "unconfirmed"],
								[r.runs - r.success - r.unknown, "pending"],
								[r.waiting, "awaiting review"],
								[r.declined, "declined"]
							].filter(([n]) => n).map(([n, name]) => n + " " + name).join(" · ")
						})
					]
				}, r.id)),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
					className: "border-t border-line pt-3 text-xs text-ink-soft",
					children: [
						sum("runs"),
						" attempts ·",
						" ",
						complete && data.mode !== "demo" ? Math.round(sum("elapsed") / complete) + " ms average dispatch time · " : "",
						"Checked ",
						new Date(data.checked).toLocaleTimeString(),
						". Only workflows you manage are included."
					]
				})
			] })
		]
	});
}
// src/routes/w.$workspaceId.workflows.tsx?tsr-split=component
function Workflows() {
	const { workspace, me } = Route.useRouteContext();
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Desk, { workspace: workspace.id }, workspace.id + me.user.id);
}
function Desk({ workspace }) {
	const [suggestion, suggest] = (0, import_react.useState)();
	const [tab, select] = (0, import_react.useState)("Run");
	const [catalog, set] = (0, import_react.useState)();
	const [error, problem] = (0, import_react.useState)("");
	(0, import_react.useEffect)(() => {
		flow(workspace, "list").then(set).catch((e) => problem(e.message));
	}, [workspace]);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		"data-workflows": true,
		"data-desk": true,
		className: "mx-auto max-w-3xl space-y-3 px-4 pt-4 pb-10 text-ink wrap-anywhere md:px-7 md:pt-5",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
				className: "flex flex-wrap items-center gap-3",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
					className: "text-lg font-semibold",
					children: "Workflows"
				}), catalog && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "text-xs font-medium text-ink-soft",
					children: {
						demo: "Simulated data",
						connected: "Connected",
						off: "Setup needed"
					}[catalog.mode]
				})]
			}),
			error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
			catalog && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("nav", {
					className: "flex flex-wrap justify-between gap-x-1 border-b border-line sm:justify-start sm:gap-5",
					children: [
						"Run",
						"Inbox",
						...catalog.items.some((i) => i.permission === "manage") ? ["Activity", "Manage"] : []
					].map((t) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
						"aria-pressed": tab === t,
						className: "min-h-9 cursor-pointer border-b-2 font-medium hover:text-ink " + (tab === t ? "border-ink text-ink" : "border-transparent text-ink-soft"),
						onClick: () => {
							suggest(void 0);
							select(t);
						},
						children: t
					}, t))
				}),
				tab === "Inbox" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Inbox, {
					workspace,
					inspect: (e) => {
						suggest({
							id: e.connector,
							record: e.record
						});
						select("Run");
					}
				}),
				tab === "Activity" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Activity, { workspace }),
				tab === "Run" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Run, {
					workspace,
					catalog,
					suggestion
				}),
				tab === "Manage" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Builder, {
					workspace,
					catalog,
					saved: set
				})
			] }),
			catalog?.manager && tab === "Manage" && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("details", {
				className: "text-ink-soft",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("summary", {
					className: "cursor-pointer font-semibold",
					children: "Connection settings"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
					className: "mt-2",
					children: [
						"Your API Worker provides ",
						catalog.items.length,
						" actions available to you. Set WORKFLOW_WORKSPACE, WORKFLOW_URL, WORKFLOW_CATALOG and the WORKFLOW_TOKEN secret to connect a service. Manage who can use each action in Knowledge."
					]
				})]
			})
		]
	});
}
export { Workflows as component };

//# sourceMappingURL=w._workspaceId.workflows-CegIsGqg.js.map