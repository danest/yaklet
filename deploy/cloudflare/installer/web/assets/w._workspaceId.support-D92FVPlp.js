import { n as money, r as request } from "./support-QvuVJRQ0.js";
import { n as Tickets, r as ActionSettings } from "./Tickets-C8mjiYKa.js";
import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { $ as Button, at as Link, et as Card, it as Problem, r as Route } from "./router-DQ6Pf5U2.js";
// src/components/support/Reports.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
var categories = {
	tickets: [
		[
			"open",
			"Open",
			"#2860cf"
		],
		[
			"waiting",
			"Waiting",
			"#c57b19"
		],
		[
			"resolved",
			"Resolved",
			"#0b8c76"
		]
	],
	sources: [
		[
			"webhook",
			"Webhook",
			"#2860cf"
		],
		[
			"manual",
			"Manual",
			"#7560bd"
		],
		[
			"simulation",
			"Simulation",
			"#0b8c76"
		]
	],
	payment_events: [
		[
			"succeeded",
			"Succeeded",
			"#0b8c76"
		],
		[
			"processing",
			"Processing",
			"#2860cf"
		],
		[
			"payment_failed",
			"Failed",
			"#c75351"
		],
		[
			"canceled",
			"Canceled",
			"#8792a8"
		]
	]
};
function Distribution({ data, kind, ring }) {
	const buckets = categories[kind];
	const total = Object.values(data).reduce((a, b) => a + b, 0);
	let offset = 0;
	const stops = buckets.map(([key, , color]) => {
		const start = offset;
		offset += 100 * (data[key] ?? 0) / (total || 1);
		return color + " " + start + "% " + offset + "%";
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "mt-5 flex flex-wrap items-center gap-7",
		children: [ring && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "mx-auto grid size-36 place-items-center rounded-full",
			"aria-hidden": true,
			style: { background: total ? "conic-gradient(" + stops.join(",") + ")" : "#dde5f0" },
			children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "grid size-28 place-content-center rounded-full bg-paper text-center",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", {
					className: "text-3xl tabular-nums",
					children: total
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "text-xs text-ink-soft",
					children: kind === "payment_events" ? "events" : "tickets"
				})]
			})
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "min-w-44 flex-1 space-y-4",
			children: buckets.map(([key, label, color]) => {
				const count = data[key] ?? 0;
				const percent = count * 100 / (total || 1);
				return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "space-y-1",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex items-center gap-2 text-sm tabular-nums",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								"aria-hidden": true,
								className: "size-2.5 rounded-full",
								style: { backgroundColor: color }
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "mr-auto",
								children: label
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: count }),
							/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
								className: "w-11 text-right text-xs text-ink-soft",
								children: [Math.round(percent), "%"]
							})
						]
					}), !ring && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
						"aria-hidden": true,
						className: "h-2.5 overflow-hidden rounded-full bg-blue-wash",
						children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
							className: "h-full rounded-full",
							style: {
								backgroundColor: color,
								width: percent + "%"
							}
						})
					})]
				}, key);
			})
		})]
	});
}
function Reports({ workspace }) {
	const [period, setPeriod] = (0, import_react.useState)("7");
	const [round, setRound] = (0, import_react.useState)(0);
	const [kind, setKind] = (0, import_react.useState)("tickets");
	const [ring, setRing] = (0, import_react.useState)(true);
	const [report, setReport] = (0, import_react.useState)();
	const [error, setError] = (0, import_react.useState)("");
	(0, import_react.useEffect)(() => {
		let active = true;
		setReport(void 0);
		setError("");
		request(workspace, {
			action: "report",
			query: period
		}).then((data) => {
			if (active) setReport(data);
		}).catch((e) => {
			if (active) setError(e.message);
		});
		return () => {
			active = false;
		};
	}, [
		period,
		round,
		workspace
	]);
	const control = "rounded-lg border border-blue-tint bg-paper px-3 py-2 text-sm font-medium";
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "space-y-5",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "flex flex-wrap items-center gap-3",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "mr-auto",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
						className: "text-xl font-bold",
						children: "Support activity"
					}), report && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
						className: "text-xs text-ink-soft",
						children: ["Checked ", new Date(report.checked_ms).toLocaleString()]
					})]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
					"aria-label": "Period",
					className: control,
					value: period,
					onChange: (e) => setPeriod(e.target.value),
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
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
							value: "all",
							children: "All time"
						})
					]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
					"aria-label": "Chart type",
					className: control,
					value: ring ? "ring" : "bars",
					onChange: (e) => setRing(e.target.value === "ring"),
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
						value: "ring",
						children: "Donut charts"
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
						value: "bars",
						children: "Bar charts"
					})]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "plain",
					onClick: () => setRound((n) => n + 1),
					children: "Refresh"
				})
			]
		}), error ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }) : !report ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "Loading counts…" }) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "grid gap-5 lg:grid-cols-2",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
				className: "md:p-6",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex flex-wrap items-center justify-between gap-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
							className: "text-lg font-bold",
							children: "Tickets"
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
							"aria-label": "Group tickets",
							className: control,
							value: kind,
							onChange: (e) => setKind(e.target.value === "sources" ? "sources" : "tickets"),
							children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
								value: "tickets",
								children: "By status"
							}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
								value: "sources",
								children: "By source"
							})]
						})]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
						className: "mt-2 text-sm text-ink-soft",
						children: "Tickets received in the selected period"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Distribution, {
						kind,
						data: report[kind],
						ring
					})
				]
			}), report.payment_events ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
				className: "md:p-6",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
						className: "flex min-h-10 items-center text-lg font-bold",
						children: "Stripe payment events"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
						className: "mt-2 text-sm text-ink-soft",
						children: "Each Stripe event ID counts once, including retries."
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Distribution, {
						kind: "payment_events",
						data: report.payment_events,
						ring
					})
				]
			}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Card, {
				className: "md:p-6",
				children: "Payment reports require separate access."
			})]
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "text-sm text-ink-soft",
			children: "Ticket status reflects the current queue. A single payment may generate several events. These counts do not measure revenue."
		})] })]
	});
}
// src/routes/w.$workspaceId.support.tsx?tsr-split=component
function Support() {
	const { workspace, me } = Route.useRouteContext();
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(DeskView, { workspace: workspace.id }, workspace.id + me.user.id);
}
function OrderLookup({ workspace, customer, suggestion }) {
	const [order, setOrder] = (0, import_react.useState)();
	const [id, setId] = (0, import_react.useState)(suggestion);
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [error, setError] = (0, import_react.useState)("");
	async function lookup() {
		setBusy(true);
		setOrder(void 0);
		setError("");
		try {
			setOrder(await request(workspace, {
				action: "order",
				customer: customer.id,
				query: id.trim()
			}));
		} catch (e) {
			setError(e.message);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
		className: "space-y-4",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
				className: "flex flex-wrap items-center gap-3",
				onSubmit: (e) => {
					e.preventDefault();
					lookup();
				},
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "mr-auto",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
							className: "text-lg font-semibold",
							children: "Order lookup"
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
							className: "text-sm text-ink-soft",
							children: [
								"Check fulfillment for ",
								customer.name ?? customer.id,
								" · ",
								customer.id
							]
						})]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						className: "min-h-10 w-44 max-w-full rounded-lg border border-field px-3 text-sm",
						"aria-label": "Order ID",
						required: true,
						maxLength: 96,
						disabled: busy,
						placeholder: "Order ID",
						value: id,
						onChange: (e) => {
							setOrder(void 0);
							setError("");
							setId(e.target.value);
						}
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						busy,
						disabled: !id.trim(),
						children: order ? "Refresh order" : "Fetch order"
					})
				]
			}),
			error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
			order && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-wrap items-center gap-3 rounded-lg bg-blue-wash p-4 text-sm",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: order.id }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "rounded-full bg-blue-tint px-3 py-1 font-semibold text-blue-deep capitalize",
						children: order.status
					}),
					order.carrier && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", { children: order.carrier }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
						className: "ml-auto text-ink-soft",
						children: [
							order.source,
							" · Checked",
							" ",
							new Date(order.checked_ms).toLocaleTimeString()
						]
					})
				]
			})
		]
	});
}
function DeskView({ workspace }) {
	const [view, setView] = (0, import_react.useState)("Tickets");
	const [desk, setDesk] = (0, import_react.useState)();
	const [error, setError] = (0, import_react.useState)("");
	const [term, setTerm] = (0, import_react.useState)("");
	const [busy, setBusy] = (0, import_react.useState)(false);
	const generation = (0, import_react.useRef)(0);
	async function load(query = "", action = "list") {
		const n = ++generation.current;
		setBusy(true);
		setTerm(query);
		setError("");
		setDesk(void 0);
		try {
			const d = await request(workspace, {
				action,
				query
			});
			if (n === generation.current) setDesk(d);
		} catch (e) {
			if (n === generation.current) setError(e.message);
		} finally {
			if (n === generation.current) setBusy(false);
		}
	}
	(0, import_react.useEffect)(() => {
		load();
		return () => {
			generation.current++;
		};
	}, [workspace]);
	const access = (collection, title) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Link, {
		className: "inline-flex min-h-7 items-center text-xs text-ink-soft hover:text-ink",
		to: "/w/$workspaceId/knowledge",
		params: { workspaceId: workspace },
		search: { collection },
		children: [title, " ↗"]
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		"data-desk": true,
		className: "mx-auto max-w-6xl px-4 pt-4 pb-10 text-ink wrap-anywhere md:px-7 md:pt-5",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
				className: "mb-2 flex flex-wrap items-center gap-x-3 gap-y-1",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
						className: "text-lg font-semibold",
						children: "Support"
					}),
					desk && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "text-xs font-medium text-ink-soft",
						children: desk.mode === "demo" ? "Simulated data" : "Stripe test mode"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex flex-wrap items-center gap-4 sm:ml-auto",
						children: [desk?.manage && access("support_desk", "Customer access"), desk?.billing && access("support_billing", "Payment access")]
					})
				]
			}),
			!desk?.setup && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("nav", {
				className: "mb-3 flex flex-wrap justify-between gap-x-1 border-b border-line sm:justify-start sm:gap-5",
				children: [
					"Tickets",
					"Customers & payments",
					"Reports",
					...desk?.manage ? ["Actions"] : []
				].map((tab) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
					"aria-pressed": tab === view,
					className: "min-h-9 cursor-pointer border-b-2 text-[13px] font-medium hover:text-ink " + (tab === view ? "border-ink text-ink" : "border-transparent text-ink-soft"),
					onClick: () => {
						setView(tab);
						if (tab !== "Reports") load();
					},
					children: tab === "Customers & payments" ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: ["Customers", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "max-sm:sr-only",
						children: " & payments"
					})] }) : tab
				}, tab))
			}),
			error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
			desk?.setup ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
				className: "max-w-xl space-y-4 md:p-7",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
						className: "text-xl font-bold",
						children: "Open a private support desk"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "Only you have access at first. Grant customer and payment access separately in Knowledge." }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						onClick: () => load("", "setup"),
						children: desk.mode === "demo" ? "Start sample workspace" : "Enable test events"
					})
				]
			}) : view === "Actions" ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(ActionSettings, { workspace }) : view === "Reports" ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Reports, { workspace }) : view === "Tickets" ? desk ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Tickets, {
				desk,
				workspace,
				refresh: () => load()
			}) : busy ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "Opening queue…" }) : null : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
				className: "mb-5 flex flex-wrap items-center gap-2",
				onSubmit: (e) => {
					e.preventDefault();
					load(term);
				},
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						type: "search",
						"aria-label": "Find a customer",
						className: "min-h-10 min-w-48 flex-1 rounded-lg border border-field bg-paper px-3",
						placeholder: desk?.billing ? "Name, email, customer ID, payment ID or order ID" : "Name, email or customer ID",
						value: term,
						onChange: (e) => setTerm(e.target.value)
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						busy,
						children: "Search"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						type: "button",
						variant: "plain",
						onClick: () => load(),
						children: "Show all"
					})
				]
			}), desk && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "space-y-5",
				children: [desk.customers.length === 1 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(OrderLookup, {
					workspace,
					customer: desk.customers[0],
					suggestion: desk.payments.find((p) => p.customer === desk.customers[0].id && p.order)?.order ?? ""
				}, desk.customers[0].id), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "grid items-start gap-5 grid-cols-1 md:grid-cols-[minmax(225px,1fr)_minmax(0,2fr)]",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
						className: "space-y-3",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
								className: "text-lg font-semibold",
								children: "Customers"
							}),
							!desk.customers.length && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "No matching customers." }),
							desk.customers.map((c) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
								type: "button",
								onClick: () => load(c.id),
								className: "block w-full cursor-pointer rounded-md px-2 py-1.5 text-left wrap-anywhere hover:bg-ground",
								children: [
									/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", {
										className: "block text-sm",
										children: c.name || c.id
									}),
									/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
										className: "block text-sm text-ink-soft",
										children: c.email
									}),
									/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
										className: "font-mono text-xs text-blue",
										children: c.id
									})
								]
							}, c.id))
						]
					}), desk.billing ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
							className: "text-lg font-semibold",
							children: "Payment events"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
							className: "mt-1 mb-4 text-sm text-ink-soft",
							children: "Latest 100 Stripe events · One payment can have multiple events."
						}),
						!desk.payments.length && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "No matching events." }),
						desk.payments.map((p) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
							className: "flex flex-wrap items-center gap-3 border-t border-blue-tint py-4",
							children: [
								/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
									className: "min-w-28 flex-1",
									children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
										className: "font-semibold",
										children: p.order ?? "No order"
									}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
										className: "cursor-pointer text-sm text-blue",
										onClick: () => load(p.customer),
										children: p.customer
									})]
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
									className: "min-w-28 flex-1 text-sm",
									children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
										className: "font-mono text-xs",
										children: p.id
									}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("time", {
										className: "text-xs text-ink-soft",
										children: (/* @__PURE__ */ new Date(p.created * 1e3)).toLocaleString(void 0, {
											month: "short",
											day: "numeric",
											hour: "numeric",
											minute: "2-digit"
										})
									})]
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									className: "rounded-full px-2.5 py-1 text-xs font-semibold " + (p.status === "succeeded" ? "bg-emerald-50 text-emerald-800" : p.status === "processing" ? "bg-amber-50 text-amber-800" : "bg-rose-50 text-rose-800"),
									children: p.status.replace("_", " ")
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", {
									className: "min-w-24 text-right text-sm tabular-nums",
									children: money(p)
								})
							]
						}, p.event))
					] }) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Card, { children: "Payment events require separate access." })]
				})]
			})] })
		]
	});
}
export { Support as component };

//# sourceMappingURL=w._workspaceId.support-D92FVPlp.js.map