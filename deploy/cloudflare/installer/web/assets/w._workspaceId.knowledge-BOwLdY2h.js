import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { $ as Button, a as Route, et as Card, it as Problem, nt as Field } from "./router-DfLuT44I.js";
import { n as ProposalReview, r as Reader, t as Editor } from "./Documents-Dg14KFN0.js";
import { n as date, r as due, t as client } from "./knowledge-B70F5viN.js";
// src/components/knowledge/Permissions.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
function Permissions({ data, self, scope, save, cancel }) {
	const creating = scope.id === "company";
	const [name, setName] = (0, import_react.useState)(creating ? "" : scope.name);
	const [grants, setGrants] = (0, import_react.useState)(() => {
		const live = new Set(data.candidates.map((p) => p.id));
		return {
			...Object.fromEntries(Object.entries(data.grants).filter(([id]) => live.has(id))),
			[self]: "manage"
		};
	});
	const [filter, setFilter] = (0, import_react.useState)("");
	function change(id, role) {
		const next = { ...grants };
		if (role) next[id] = role;
		else {
			delete next[id];
			for (const p of data.candidates) if (p.agent_owner === id) delete next[p.id];
		}
		setGrants(next);
	}
	const people = data.candidates.filter((p) => !p.agent_owner);
	const agents = data.candidates.filter((p) => p.agent_owner && grants[p.agent_owner]);
	const count = people.filter((p) => grants[p.id]).length;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
		className: "space-y-4",
		onSubmit: (e) => {
			e.preventDefault();
			save(name, grants);
		},
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-xl font-bold",
				children: creating ? "New restricted collection" : "Collection access"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-sm text-ink-soft",
				children: "Only the people you select can see this collection, including its name and previous revisions. Managers can change access. Choose a second manager for continuity."
			}),
			scope.id === "support_desk" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "font-semibold",
				children: "This grant also gives access to customer records in Support."
			}),
			scope.id === "support_billing" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "font-semibold",
				children: "People and agents with both Support grants can also see payment amounts and events."
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
				label: "Collection name",
				required: true,
				maxLength: 64,
				placeholder: "Finance",
				value: name,
				onChange: (e) => setName(e.target.value)
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("h3", {
					className: "mb-2 font-semibold",
					children: [
						"Members · ",
						count,
						" selected"
					]
				}),
				people.length > 6 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
					label: "Find a member",
					quietLabel: true,
					placeholder: "Find a member",
					value: filter,
					onChange: (e) => setFilter(e.target.value)
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
					className: "max-h-72 overflow-y-auto",
					children: people.filter((p) => p.name.toLowerCase().includes(filter.toLowerCase())).map((p) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
						className: "flex items-center justify-between gap-3 border-b border-line py-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "min-w-0 wrap-anywhere",
							children: [p.name, p.id === self ? " (you)" : ""]
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
							className: "rounded border border-line bg-paper p-2",
							disabled: p.id === self,
							value: grants[p.id] ?? "",
							onChange: (e) => change(p.id, e.target.value),
							children: [
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: "",
									children: "No access"
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: "read",
									children: "Read"
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: "edit",
									children: "Edit"
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: "manage",
									children: "Manage"
								})
							]
						})]
					}, p.id))
				})
			] }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "rounded-lg bg-blue-tint p-3",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("h3", {
						className: "font-semibold",
						children: [
							"Agent access · ",
							agents.filter((p) => grants[p.id]).length,
							" selected"
						]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
						className: "mt-1 text-sm text-ink-soft",
						children: "Leave agents unchecked to keep this collection human-only. An approved agent can read it in a direct chat with its owner if the owner also enables Knowledge. The text can reach the agent’s model provider."
					}),
					agents.map((p) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
						className: "mt-3 flex items-center gap-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
							type: "checkbox",
							checked: grants[p.id] === "agent",
							onChange: (e) => change(p.id, e.target.checked ? "agent" : "")
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [
							p.name,
							" · ",
							people.find((o) => o.id === p.agent_owner)?.name
						] })]
					}, p.id))
				]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-wrap gap-4",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					type: "submit",
					children: creating ? "Create restricted collection" : "Save access"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					type: "button",
					variant: "quiet",
					onClick: cancel,
					children: "Cancel"
				})]
			})
		]
	});
}
// src/routes/w.$workspaceId.knowledge.tsx?tsr-split=component
function Knowledge() {
	const { workspace, me } = Route.useRouteContext();
	const { collection = "company", doc, version } = Route.useSearch();
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		"data-desk": true,
		className: "mx-auto max-w-6xl px-4 pt-4 pb-10 text-ink md:px-7 md:pt-5",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
			className: "mb-4 text-lg font-semibold",
			children: "Knowledge"
		}), workspace.guest ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: "Knowledge is available to full members only." }) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LibraryPage, {
			workspace: workspace.id,
			self: me.user.id,
			scope: collection,
			id: doc,
			version
		}, [
			workspace.id,
			me.user.id,
			collection,
			doc,
			version
		].join("/"))]
	});
}
function LibraryPage({ workspace, self, scope, id, version }) {
	const navigate = Route.useNavigate();
	const [collectionsOpen, showCollections] = (0, import_react.useState)(false);
	const request = (0, import_react.useMemo)(() => client(workspace, scope), [workspace, scope]);
	const [data, setData] = (0, import_react.useState)();
	const [document, setDocument] = (0, import_react.useState)();
	const [view, setView] = (0, import_react.useState)("Documents");
	const [error, setError] = (0, import_react.useState)("");
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [round, setRound] = (0, import_react.useState)(0);
	const [notice, setNotice] = (0, import_react.useState)("");
	const [conflict, setConflict] = (0, import_react.useState)();
	const go = (collection, doc, v) => void navigate({ search: {
		collection,
		doc,
		version: v
	} });
	const open = (doc, v) => go(scope, doc, v);
	function back() {
		setView("Documents");
		setError("");
		setConflict(void 0);
		setNotice("");
		if (id) go(scope);
	}
	(0, import_react.useEffect)(() => {
		let live = true;
		const hide = (e) => {
			if (live) {
				setData(void 0);
				setDocument(void 0);
				setConflict(void 0);
				setError(e.message);
			}
		};
		async function load() {
			try {
				const library = await request("list");
				const selected = id ? await request("read", {
					id,
					version
				}) : void 0;
				if (!live) return;
				setData(library);
				setDocument(selected);
				setError("");
			} catch (e) {
				hide(e);
			}
		}
		load();
		async function check() {
			if (window.document.hidden) return;
			try {
				if (!(await request("collections")).some((c) => c.id === scope)) hide(/* @__PURE__ */ new Error("Access to this collection has changed."));
			} catch (e) {
				hide(e);
			}
		}
		window.addEventListener("focus", check);
		const timer = window.setInterval(check, 3e4);
		return () => {
			live = false;
			window.removeEventListener("focus", check);
			clearInterval(timer);
		};
	}, [
		id,
		scope,
		request,
		round,
		version
	]);
	async function change(action, fields) {
		if (busy) return;
		setBusy(true);
		setError("");
		setNotice("");
		try {
			const result = await request(action, fields);
			if (action === "set_collection" && typeof result === "string") {
				if (scope !== result) {
					await navigate({ search: { collection: result } });
					return;
				}
				setView("Documents");
				setNotice("Access saved.");
			} else if (typeof result === "object" && action !== "decide") {
				await navigate({ search: {
					collection: scope,
					doc: result.id,
					version: result.version
				} });
				return;
			} else setNotice(action === "access" ? "Agent access updated." : fields.accept ? "Proposal published." : "Proposal rejected.");
			setRound((n) => n + 1);
		} catch (e) {
			setError(e.message);
			if (action === "save" && id) try {
				const latest = await request("read", { id });
				if (latest.version !== document?.version) setConflict(latest);
			} catch {
				setConflict(void 0);
			}
		} finally {
			setBusy(false);
		}
	}
	if (!data) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Card, { children: error ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
		className: "mt-4",
		variant: "plain",
		onClick: () => {
			setRound((n) => n + 1);
			go("company");
		},
		children: "Open company library"
	})] }) : "Opening library…" });
	const current = data.collections.find((c) => c.id === scope);
	const edit = current.permission !== "read";
	const active = data.documents.filter((d) => !d.archived);
	const review = active.filter((d) => d.warnings.length > 0);
	const archived = data.documents.filter((d) => d.archived);
	const tabs = [
		["Documents", active.length],
		["Needs review", review.length],
		["Archived", archived.length],
		["Proposals", data.proposals.length]
	];
	const latest = data.documents.find((d) => d.id === id);
	const enter = (v) => {
		if (view === "Editor" && !confirm("Leave without saving this draft?")) return;
		showCollections(false);
		setView(v);
		setError("");
		setNotice("");
		setConflict(void 0);
	};
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("fieldset", {
		disabled: busy,
		className: "grid min-w-0 grid-cols-1 items-start gap-3 md:gap-6 md:grid-cols-[210px_minmax(0,1fr)]",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("nav", {
			"aria-label": "Knowledge collections",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
				type: "button",
				"aria-expanded": collectionsOpen,
				onClick: () => showCollections(!collectionsOpen),
				className: "flex min-h-10 w-full cursor-pointer items-center justify-between gap-2 rounded-md bg-ground px-3 text-sm font-semibold text-ink-soft md:hidden",
				children: ["Collections & access", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					"aria-hidden": true,
					children: collectionsOpen ? "−" : "+"
				})]
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: collectionsOpen ? "space-y-3 pt-3 md:pt-0" : "hidden space-y-3 md:block",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
						className: "hidden px-2 text-xs font-medium text-ink-soft md:block",
						children: "Collections"
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
						className: "max-h-72 overflow-y-auto",
						children: data.collections.map((c) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
							className: "flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left wrap-anywhere hover:bg-blue-wash " + (scope === c.id ? "bg-line font-semibold text-ink" : "text-ink-soft"),
							"aria-current": scope === c.id ? "page" : void 0,
							onClick: () => {
								if (view === "Editor" && !confirm("Leave without saving this draft?")) return;
								showCollections(false);
								if (c.id === scope) back();
								else go(c.id);
							},
							children: [c.id === "company" ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								"aria-hidden": true,
								children: "▤"
							}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("svg", {
								width: "14",
								height: "16",
								className: "shrink-0",
								viewBox: "0 0 16 18",
								fill: "none",
								stroke: "currentColor",
								strokeWidth: "1.5",
								"aria-label": "Restricted",
								children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("rect", {
									x: "2",
									y: "7",
									width: "12",
									height: "9",
									rx: "2"
								}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("path", { d: "M5 7V5a3 3 0 016 0v2" })]
							}), c.name]
						}, c.id))
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex flex-col items-start gap-1 px-2 pt-1 text-sm",
						children: [data.manager && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							variant: "quiet",
							onClick: () => enter("Permissions"),
							children: scope === "company" ? "+ Restricted collection" : "Manage access"
						}), !!data.agents.length && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							variant: "quiet",
							onClick: () => enter("Agents"),
							children: "Your agents"
						})]
					})
				]
			})]
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("section", {
			className: "min-w-0 space-y-3 md:border-l md:border-line md:pl-6",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("header", {
					className: "flex flex-wrap items-start justify-between gap-3",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "min-w-0",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
							className: "text-[16px] font-semibold wrap-anywhere",
							children: current.name
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
							className: "text-xs text-ink-soft",
							children: [
								scope === "company" ? "All full workspace members" : "Restricted collection",
								" ",
								"·",
								" ",
								current.permission === "read" ? "Read only" : data.manager ? "Manager" : "Editor"
							]
						})]
					}), view === "Editor" || view === "Permissions" ? null : id || view === "Agents" ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						variant: "quiet",
						onClick: back,
						children: "All documents"
					}) : edit && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						onClick: () => enter("Editor"),
						children: "+ New document"
					})]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
				notice && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "rounded-lg bg-mint-wash p-2 text-sm text-mint",
					role: "status",
					children: notice
				}),
				conflict && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("details", { children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("summary", { children: [
						"Read the latest version (v",
						conflict.version,
						") before merging your draft"
					] }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("pre", {
						className: "my-3 whitespace-pre-wrap wrap-anywhere",
						children: conflict.body
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Button, {
						variant: "plain",
						onClick: () => {
							setDocument(conflict);
							setConflict(void 0);
							setError("");
						},
						children: [
							"Use v",
							conflict.version,
							" as the new base and keep my draft"
						]
					})
				] }),
				view === "Permissions" ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Permissions, {
					data,
					self,
					scope: current,
					cancel: back,
					save: (name, grants) => void change("set_collection", {
						name,
						base: current.version,
						grants
					})
				}) : view === "Agents" ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "space-y-3",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
							className: "font-semibold",
							children: "Your agents"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
							className: "text-sm text-ink-soft",
							children: "These settings apply across the workspace. Proposals require human approval. Restricted documents also require a collection manager’s grant and are only available in your direct chat with the agent. Retrieved text can reach its model provider."
						}),
						data.agents.map((a) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
							className: "flex flex-wrap items-center justify-between gap-2 border-t border-line pt-3",
							children: [a.name, /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
								value: a.access,
								className: "rounded border border-line p-2",
								onChange: (e) => void change("access", {
									agent_id: a.id,
									access: e.target.value
								}),
								children: [
									/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
										value: "off",
										children: "Off"
									}),
									/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
										value: "read",
										children: "Read"
									}),
									/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
										value: "propose",
										children: "Read and propose"
									})
								]
							})]
						}, a.id))
					]
				}) : view === "Editor" ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Editor, {
					scope: current,
					doc: document,
					docs: data.documents,
					cancel: () => {
						setView("Documents");
						setError("");
						setConflict(void 0);
					},
					save: (draft) => void change("save", { draft: {
						...draft,
						base: document?.version ?? 0
					} })
				}) : document && latest ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Reader, {
					doc: document,
					latest,
					request,
					open,
					change,
					edit: edit ? () => enter("Editor") : void 0
				}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("select", {
						className: "min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-sm font-semibold sm:hidden",
						"aria-label": "Document view",
						value: view,
						onChange: (event) => enter(event.target.value),
						children: tabs.map(([v, n]) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("option", {
							value: v,
							children: [
								v,
								" · ",
								n
							]
						}, v))
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
						className: "hidden flex-wrap gap-x-5 border-b border-line text-sm sm:flex",
						children: tabs.map(([v, n]) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
							"aria-pressed": v === view,
							className: "cursor-pointer border-b-2 py-1.5 font-medium " + (v === view ? "border-ink text-ink" : "border-transparent text-ink-soft hover:text-blue"),
							onClick: () => enter(v),
							children: [
								v,
								" · ",
								n
							]
						}, v))
					}),
					view === "Proposals" ? data.proposals.length ? data.proposals.map((p) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)(ProposalReview, {
						proposal: p,
						request,
						manager: data.manager,
						decide: (accept) => void change("decide", {
							proposal: p.id,
							accept
						})
					}, p.id)) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "No changes waiting for review." }) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Documents, {
						request,
						view,
						docs: view === "Archived" ? archived : view === "Needs review" ? review : active,
						open
					}, view),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						variant: "quiet",
						className: "text-sm",
						onClick: () => setRound((n) => n + 1),
						children: "Refresh"
					})
				] })
			]
		})]
	});
}
function Documents({ request, docs, view, open }) {
	const [query, setQuery] = (0, import_react.useState)("");
	const [literal, setLiteral] = (0, import_react.useState)(false);
	const [results, setResults] = (0, import_react.useState)();
	const [problem, setProblem] = (0, import_react.useState)("");
	const [loading, setLoading] = (0, import_react.useState)(false);
	(0, import_react.useEffect)(() => {
		let live = true;
		setResults(void 0);
		setProblem("");
		if (!query.trim()) {
			setLoading(false);
			return;
		}
		setLoading(true);
		const timer = setTimeout(() => {
			request("search", {
				query,
				literal
			}).then((r) => {
				if (live) setResults(r);
			}).catch((e) => {
				if (live) setProblem(e.message);
			}).finally(() => {
				if (live) setLoading(false);
			});
		}, 220);
		return () => {
			clearTimeout(timer);
			live = false;
		};
	}, [
		request,
		query,
		literal,
		docs
	]);
	const rows = results?.hits ?? (query.trim() ? [] : docs.map((document) => ({
		document,
		excerpt: "",
		line: void 0
	})));
	const folder = (path) => path.slice(0, path.lastIndexOf("/") + 1);
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
		view === "Needs review" && docs.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "rounded-xl bg-blue-wash p-4 text-sm",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: "Check the source before updating a policy" }), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "Open the affected documents and compare their versions. Matching facts clear the conflict automatically." })]
		}),
		view === "Documents" && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "flex flex-wrap items-center gap-3 sm:flex-nowrap",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
				quietLabel: true,
				type: "search",
				label: "Search documents",
				className: "text-sm",
				placeholder: "Search documents",
				value: query,
				onChange: (e) => setQuery(e.target.value)
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "flex shrink-0 items-center gap-2 text-sm",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					type: "checkbox",
					checked: literal,
					onChange: (e) => setLiteral(e.target.checked)
				}), "Exact text"]
			})]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem }),
		loading ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", { children: "Searching…" }) : rows.length === 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "py-6 text-ink-soft",
			children: query ? "No matches in this batch." : view === "Needs review" ? "All current documents passed the review checks." : view === "Archived" ? "No archived documents." : "Start with a policy, a runbook or a guide. Use a path like support/refunds.md to organize documents into folders."
		}),
		rows.map(({ document: d, excerpt, line }, i) => {
			const dir = folder(d.path);
			return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "mt-0",
				children: [dir && (!i || dir !== folder(rows[i - 1].document.path)) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
					className: "mt-4 mb-0.5 text-xs font-semibold text-ink-soft",
					children: dir
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
					className: "-mx-2 w-[calc(100%+1rem)] cursor-pointer rounded-md px-2 py-2 text-left wrap-anywhere hover:bg-ground",
					onClick: () => open(d.id),
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "flex flex-wrap items-center justify-between gap-x-3",
							children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "text-[14px] font-medium",
								children: d.path.slice(dir.length)
							}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
								className: "text-xs text-ink-soft",
								children: [
									"v",
									d.version,
									" · ",
									d.owner
								]
							})]
						}),
						excerpt && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "mt-1 block font-mono text-sm",
							children: [
								line,
								" · ",
								excerpt
							]
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "mt-0.5 block text-xs text-ink-soft",
							children: [
								d.note,
								" · Review by ",
								date(due(d))
							]
						}),
						!d.archived && d.warnings.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "mt-0.5 block text-xs text-amber-800",
							children: ["Needs review · ", d.warnings.join(" · ")]
						})
					]
				})]
			}, d.id);
		}),
		results?.next != null && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
			variant: "plain",
			onClick: () => void request("search", {
				query,
				literal,
				offset: results.next
			}).then((r) => setResults({
				...r,
				hits: [...results.hits, ...r.hits]
			})).catch((e) => setProblem(e.message)),
			children: "Search next batch"
		})
	] });
}
export { Knowledge as component };

//# sourceMappingURL=w._workspaceId.knowledge-BOwLdY2h.js.map