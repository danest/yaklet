import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { B as searchMatches, D as channelTitle, F as isGeneral, I as managesPeople, L as mayManage, N as formatBody, O as isolated, P as channelName, S as titleIfCut, U as tidyTopic, a as LinkButton, c as PersonPicture, d as SectionTitle, f as StatusMark, i as Icon, k as statusOf, m as composing, o as LockMark, r as directWith, s as PaneFrame, u as PrimaryButton, w as whenSaid, z as searchIsEmpty } from "./w._workspaceId.index-CC7RwVBZ.js";
import { tt as CopyBox } from "./router-D89dcdth.js";
// src/components/chat/Panes.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
function Browse({ chat, state, show, back }) {
	const [problem, setProblem] = (0, import_react.useState)("");
	const publics = state.channels.filter((c) => c.kind === "public").sort((a, b) => Number(!!a.archived) - Number(!!b.archived) || a.name.localeCompare(b.name));
	const closed = state.channels.filter((c) => c.kind !== "public" && !c.archived && state.closed.has(c.id)).sort((a, b) => channelTitle(state, a).localeCompare(channelTitle(state, b)));
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(PaneFrame, {
		title: "Browse channels",
		back,
		children: [
			problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "mb-2 text-[14px] text-coral",
				children: problem
			}),
			closed.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
					className: "mb-1 text-[13px] font-semibold text-ink-soft",
					children: "Closed"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
					className: "mb-4 divide-y divide-line",
					children: closed.map((c) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
						type: "button",
						className: "flex w-full cursor-pointer items-center gap-3 py-2 text-left",
						onClick: () => show({
							kind: "channel",
							id: c.id
						}),
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "flex w-4 shrink-0 justify-center text-ink-soft",
								children: c.kind === "private" ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LockMark, {}) : null
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "min-w-0 flex-1 truncate font-semibold",
								children: channelTitle(state, c)
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "text-[13px] text-ink-soft",
								children: "Open"
							})
						]
					}) }, c.id))
				}),
				publics.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
					className: "mb-1 text-[13px] font-semibold text-ink-soft",
					children: "Public channels"
				})
			] }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
				className: "divide-y divide-line",
				children: publics.map((c) => {
					const joined = !state.left.has(c.id);
					return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
						className: "flex items-center gap-3 py-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
							type: "button",
							className: "min-w-0 flex-1 cursor-pointer text-left",
							onClick: () => show({
								kind: "channel",
								id: c.id
							}),
							children: [
								/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
									className: "font-semibold",
									children: ["#", c.name]
								}),
								c.archived && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									className: "ml-2 text-[12px] text-ink-soft",
									children: "archived"
								}),
								!c.archived && joined && state.closed.has(c.id) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									className: "ml-2 text-[12px] text-ink-soft",
									children: "closed"
								}),
								c.topic && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									dir: "auto",
									className: "block truncate text-[13px] text-ink-soft",
									onMouseEnter: titleIfCut,
									children: c.topic
								})
							]
						}), !c.archived && !joined && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
							type: "button",
							className: "cursor-pointer text-[14px] font-semibold text-blue",
							onClick: () => void chat.join(c.id).then(() => show({
								kind: "channel",
								id: c.id
							})).catch((e) => setProblem(e.message)),
							children: "Join"
						})]
					}, c.id);
				})
			})
		]
	});
}
function NewChannel({ chat, state, show, back, workspaceName }) {
	const role = state.me ? state.people[state.me]?.role : void 0;
	const [name, setName] = (0, import_react.useState)("");
	const [isPrivate, setPrivate] = (0, import_react.useState)(false);
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	const tidied = name.trim() ? channelName(name) : void 0;
	async function make(event) {
		event.preventDefault();
		if (!tidied || typeof tidied !== "string") return;
		setBusy(true);
		setProblem("");
		try {
			show({
				kind: "channel",
				id: (await chat.createChannel(name, isPrivate)).id
			});
		} catch (error) {
			setProblem(error.message);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(PaneFrame, {
		title: "Make a channel",
		back,
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
			onSubmit: make,
			className: "space-y-3",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
					className: "block",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "mb-1 block text-[13px] font-semibold",
						children: "Name"
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						autoFocus: true,
						value: name,
						onChange: (event) => setName(event.target.value),
						placeholder: "e.g. plans",
						className: "min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base"
					})]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-[13px] text-ink-soft",
					children: typeof tidied === "string" ? `It will be called #${tidied}.` : tidied ? tidied.problem : "Lowercase, with dashes for spaces."
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
					className: "flex cursor-pointer items-center gap-2 text-[14px]",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						type: "checkbox",
						checked: isPrivate,
						onChange: (event) => setPrivate(event.target.checked)
					}), "Private: only the people added can see it"]
				}),
				problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-[14px] text-coral",
					children: problem
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PrimaryButton, {
					type: "submit",
					disabled: busy || typeof tidied !== "string",
					children: busy ? "One sec…" : "Make it"
				})
			]
		}), managesPeople(role) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(JoinShared, {
			chat,
			show,
			workspaceName
		})]
	});
}
/** Joins a channel another organization shared, with the link it sent:
* for owners and admins. */
function JoinShared({ chat, show, workspaceName }) {
	const [link, setLink] = (0, import_react.useState)("");
	const [org, setOrg] = (0, import_react.useState)(workspaceName);
	const { busy, problem, run } = useWork();
	const looksRight = link.trim().startsWith("yaklet-connect:");
	function join(event) {
		event.preventDefault();
		if (!looksRight || !org.trim()) return;
		run(async () => {
			show({
				kind: "channel",
				id: (await chat.joinShared(link.trim(), org.trim())).id
			});
		});
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
		onSubmit: join,
		className: "mt-6 space-y-3 border-t border-line pt-5",
		"data-join-shared": true,
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(SectionTitle, { children: "Join another organization's channel" }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-[13px] text-ink-soft",
				children: "Another company shared a channel with you? Paste the link they sent, which starts with yaklet-connect:. It makes a private channel here, with you in it, to add whoever else should be."
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "block",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "mb-1 block text-[13px] font-semibold",
					children: "Link"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					value: link,
					onChange: (event) => setLink(event.target.value),
					placeholder: "yaklet-connect:https://…",
					className: "min-h-10 w-full rounded-lg border border-field bg-paper px-3 font-mono text-[13px]"
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "block",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "mb-1 block text-[13px] font-semibold",
					children: "Your organization, as they'll see it"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					value: org,
					onChange: (event) => setOrg(event.target.value),
					className: "min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base"
				})]
			}),
			link.trim() && !looksRight && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-[13px] text-coral",
				children: "That isn't a link to a shared channel: one starts with yaklet-connect:"
			}),
			problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-[14px] text-coral",
				children: problem
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PrimaryButton, {
				type: "submit",
				disabled: busy || !looksRight || !org.trim(),
				children: busy ? "Joining…" : "Join it"
			})
		]
	});
}
/** A channel's sharing with other organizations, for owners and admins:
* sharing it and its link, more links, and stopping. */
function Sharing({ chat, channel, workspaceName }) {
	const [share, setShare] = (0, import_react.useState)(void 0);
	const [asking, setAsking] = (0, import_react.useState)(false);
	const [stopping, setStopping] = (0, import_react.useState)(false);
	const [org, setOrg] = (0, import_react.useState)(workspaceName);
	const [link, setLink] = (0, import_react.useState)("");
	const { busy, problem, setProblem, run } = useWork();
	const sharedKey = (channel.shared_with ?? []).join("\n");
	(0, import_react.useEffect)(() => {
		let live = true;
		chat.shares().then((all) => {
			if (!live) return;
			const found = all.find((s) => s.channel_id === channel.id) ?? null;
			setShare(found);
			if (!found) setStopping(false);
		}).catch((error) => live && setProblem(`Couldn't tell whether it's shared: ${error.message}`));
		return () => {
			live = false;
		};
	}, [
		chat,
		channel.id,
		sharedKey,
		link
	]);
	const gotLink = (made) => {
		setLink(made.link);
		setAsking(false);
	};
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "space-y-2",
		"data-sharing": true,
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(SectionTitle, { children: "Other organizations" }),
			share ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "text-[14px]",
				children: [share.orgs.length ? `Shared with ${share.orgs.join(", ")}. ` : "Shared, waiting for someone to join with the link. ", "Their people see what's said here, and say things too. Files stay here."]
			}), !!share.unsent && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "text-[13px] text-ink-soft",
				children: [share.unsent === 1 ? "1 thing waits" : `${share.unsent} things wait`, " to be sent: the hub can't be reached just now."]
			})] }) : share === null && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "text-[14px] text-ink-soft",
				children: [
					"Share #",
					channel.name,
					" with another company's workspace, wherever it runs, as Slack Connect does."
				]
			}),
			link && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(CopyBox, {
				heading: "Send this to their owner or admin. It works once, for a week, so treat it like a password.",
				text: link,
				"data-share-link": true
			}),
			share === null && !asking && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
				onClick: () => {
					setAsking(true);
					setProblem("");
				},
				children: "Share with another organization…"
			}),
			share === null && asking && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
				className: "space-y-2",
				onSubmit: (event) => {
					event.preventDefault();
					if (!org.trim()) return;
					run(async () => {
						const made = await chat.shareChannel(channel.id, org.trim());
						setShare({
							share_id: made.share_id,
							channel_id: channel.id,
							hub: "",
							orgs: [],
							made_here: true
						});
						gotLink(made);
					});
				},
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
					className: "block",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "mb-1 block text-[13px] font-semibold",
						children: "Your organization, as they'll see it"
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						value: org,
						autoFocus: true,
						onChange: (event) => setOrg(event.target.value),
						className: "min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base"
					})]
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex items-center gap-4",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PrimaryButton, {
						type: "submit",
						disabled: busy || !org.trim(),
						children: busy ? "One sec…" : "Make a link"
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
						onClick: () => setAsking(false),
						children: "Cancel"
					})]
				})]
			}),
			share && !stopping && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-wrap items-center gap-4",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
					disabled: busy,
					onClick: () => void run(async () => gotLink(await chat.newShareInvite(share.share_id))),
					children: share.orgs.length ? "A link for one more organization" : "A new link"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
					danger: true,
					onClick: () => {
						setStopping(true);
						setProblem("");
					},
					children: "Stop sharing"
				})]
			}),
			share && stopping && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "space-y-2 rounded-lg bg-coral-wash px-3 py-2.5 text-[14px]",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", { children: [
					"Stop sharing #",
					channel.name,
					"? Everything said stays here, and theirs stays with them. With only one organization left, it stops for them too."
				] }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex items-center gap-4",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PrimaryButton, {
						danger: true,
						disabled: busy,
						onClick: () => void run(() => chat.stopSharing(share.share_id), () => {
							setStopping(false);
							setLink("");
							setShare(null);
						}),
						children: busy ? "One sec…" : "Stop sharing"
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
						onClick: () => setStopping(false),
						children: "Cancel"
					})]
				})]
			}),
			problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-[14px] text-coral",
				children: problem
			})
		]
	});
}
function NewDirect({ chat, state, show, back }) {
	const [chosen, setChosen] = (0, import_react.useState)([]);
	const [search, setSearch] = (0, import_react.useState)("");
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	const people = Object.values(state.people).filter((p) => p.user_id !== state.me && !p.removed && !p.external).filter((p) => !p.agent || state.agentsOn && p.agent.owner_id === state.me).filter((p) => !search.trim() || p.name.toLowerCase().includes(search.trim().toLowerCase())).sort((a, b) => a.name.localeCompare(b.name));
	const agentChosen = chosen.some((id) => state.people[id]?.agent);
	/** Whether `person` can join those chosen: up to MAX_DIRECT_PEOPLE with
	* you, and an agent only alone. */
	const allowed = (person) => chosen.length === 0 || !agentChosen && !person.agent && chosen.length < 8;
	async function open() {
		if (!chosen.length) return;
		setBusy(true);
		setProblem("");
		try {
			show({
				kind: "channel",
				id: (await chat.openDirect(chosen)).id
			});
		} catch (error) {
			setProblem(error.message);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(PaneFrame, {
		title: "Message someone",
		back,
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "space-y-3",
			children: [
				chosen.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
					className: "flex flex-wrap gap-1.5",
					children: chosen.map((id) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
						className: "flex items-center gap-1 rounded-md bg-blue-wash py-0.5 pr-1 pl-2 text-[14px] font-semibold text-blue-deep",
						children: [state.people[id]?.name, /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
							type: "button",
							"aria-label": "Take off",
							className: "cursor-pointer px-1",
							onClick: () => setChosen(chosen.filter((c) => c !== id)),
							children: "×"
						})]
					}, id))
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					autoFocus: true,
					value: search,
					onChange: (event) => setSearch(event.target.value),
					placeholder: "Find someone",
					className: "min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
					className: "max-h-80 overflow-y-auto rounded-lg border border-line",
					children: people.map((p) => {
						const on = chosen.includes(p.user_id);
						return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
							type: "button",
							disabled: !on && !allowed(p),
							onClick: () => setChosen(on ? chosen.filter((c) => c !== p.user_id) : [...chosen, p.user_id]),
							className: `flex w-full cursor-pointer items-center gap-2.5 px-3 py-1.5 text-left hover:bg-blue-tint disabled:opacity-40 ${on ? "bg-blue-wash" : ""}`,
							children: [
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PersonPicture, {
									person: p,
									workspaceId: chat.workspaceId,
									size: 24,
									online: state.online.has(p.user_id)
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									className: "flex-1 font-semibold",
									children: p.name
								}),
								(p.agent || p.app) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									className: "text-[12px] text-ink-soft",
									children: p.agent ? "Agent" : "App"
								}),
								on && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									className: "font-bold text-blue-deep",
									children: "✓"
								})
							]
						}) }, p.user_id);
					})
				}),
				problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-[14px] text-coral",
					children: problem
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PrimaryButton, {
					onClick: open,
					disabled: busy || !chosen.length,
					children: busy ? "One sec…" : chosen.length > 1 ? "Start the group" : "Message"
				})
			]
		})
	});
}
/** Runs `work`, saying it's busy meanwhile and what went wrong, if
* anything. */
function useWork() {
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function run(work, after) {
		setBusy(true);
		setProblem("");
		try {
			await work();
			after?.();
		} catch (error) {
			setProblem(error.message);
		} finally {
			setBusy(false);
		}
	}
	return {
		busy,
		problem,
		setProblem,
		run
	};
}
/** A channel's topic and name, who's in it, and leaving or archiving it. */
function ChannelDetails({ chat, state, channel, show, back, guest, workspaceName }) {
	const me = state.me ?? "";
	const role = state.people[me]?.role;
	const manage = mayManage(channel, me, role);
	const [topic, setTopic] = (0, import_react.useState)(channel.topic ?? "");
	const [name, setName] = (0, import_react.useState)(channel.name);
	const [from] = (0, import_react.useState)(() => ({
		topic: channel.topic ?? "",
		name: channel.name
	}));
	const [archiving, setArchiving] = (0, import_react.useState)(false);
	const { busy, problem, setProblem, run } = useWork();
	const typedName = channelName(name);
	const renamed = !name.trim() ? void 0 : typeof typedName === "string" ? typedName === from.name ? void 0 : `It will be called #${typedName}.` : typedName.problem;
	const tidied = tidyTopic(topic);
	const topicCount = tidied === void 0 ? 251 : [...tidied].length;
	function save(event) {
		event.preventDefault();
		const topicChanged = tidied === void 0 || tidied !== from.topic;
		const nameChanged = typeof typedName !== "string" || typedName !== from.name;
		const change = {
			topic: topicChanged ? topic : void 0,
			name: manage && nameChanged ? name : void 0
		};
		if (change.topic === void 0 && change.name === void 0) return back();
		run(() => chat.updateChannel(channel.id, change), back);
	}
	const publicGuests = channel.kind === "public" && channel.member_ids.length > 0;
	const listed = channel.kind === "private" || publicGuests;
	const members = [...channel.member_ids].sort((a, b) => (state.people[a]?.name ?? "").toLowerCase().localeCompare((state.people[b]?.name ?? "").toLowerCase()));
	const leavable = !isGeneral(channel) && !state.left.has(channel.id);
	const canAdd = !channel.archived && !guest && (!publicGuests || managesPeople(role));
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(PaneFrame, {
		title: `#${channel.name}`,
		back,
		children: [
			channel.archived ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "text-ink-soft",
				children: [
					"#",
					channel.name,
					" is archived: nothing in it can change until it's unarchived."
				]
			}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
				onSubmit: save,
				className: "space-y-1.5",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
						className: "block",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "mb-1 block text-[13px] font-semibold",
							children: "Topic"
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("textarea", {
							value: topic,
							autoFocus: true,
							rows: 2,
							dir: "auto",
							onChange: (event) => setTopic(event.target.value),
							onKeyDown: (event) => {
								if (event.key !== "Enter" || event.shiftKey || composing(event)) return;
								event.preventDefault();
								event.currentTarget.form?.requestSubmit();
							},
							className: "block max-h-40 min-h-10 w-full resize-none rounded-lg border border-field bg-paper px-3 py-2 text-base [field-sizing:content]"
						})]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
						className: `text-[12px] ${topicCount > 250 ? "text-coral" : "text-ink-soft"}`,
						children: [
							"Shown beside its name, to everyone. ",
							topicCount,
							" of ",
							250,
							" characters."
						]
					}),
					manage && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
						className: "block pt-2",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "mb-1 block text-[13px] font-semibold",
								children: "Name"
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
								value: name,
								onChange: (event) => setName(event.target.value),
								className: "min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base"
							}),
							renamed && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "mt-1 block text-[12px] text-ink-soft",
								children: renamed
							})
						]
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex items-center gap-4 pt-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PrimaryButton, {
							type: "submit",
							disabled: busy,
							children: busy ? "One sec…" : "Save"
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
							onClick: back,
							children: "Cancel"
						})]
					})
				]
			}),
			problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "mt-2 text-[14px] text-coral",
				children: problem
			}),
			listed && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(SectionTitle, { children: [
					publicGuests ? `Guests in #${channel.name}` : `In #${channel.name}`,
					" · ",
					members.length
				] }),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
					className: "space-y-1.5",
					children: members.map((id) => {
						const you = id === me;
						const myAgent = state.people[id]?.agent?.owner_id === me;
						return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
							className: "flex items-center gap-2.5",
							children: [
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PersonPicture, {
									person: state.people[id],
									workspaceId: chat.workspaceId,
									size: 24,
									online: state.online.has(id)
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
									className: "min-w-0 flex-1 truncate font-semibold",
									children: [
										state.people[id]?.name ?? "Someone",
										you && " (you)",
										state.people[id]?.external && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
											className: "ml-1.5 text-[12px] font-normal text-ink-soft",
											children: state.people[id]?.external
										})
									]
								}),
								!you && (manage && !channel.archived || myAgent) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
									danger: true,
									onClick: () => void run(() => chat.takeOut(channel.id, id)),
									children: "Take out"
								})
							]
						}, id);
					})
				}),
				canAdd && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
					className: "mt-3",
					children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
						onClick: () => show({
							kind: "channel",
							id: channel.id,
							view: "add-people"
						}),
						children: publicGuests ? "Add guests" : "Add people"
					})
				})
			] }),
			managesPeople(role) && !guest && channel.kind !== "direct" && !isGeneral(channel) && !channel.archived && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Sharing, {
				chat,
				channel,
				workspaceName
			}),
			(leavable || manage) && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(SectionTitle, { children: "Leaving and archiving" }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-col gap-3",
				children: [leavable && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(LinkButton, {
					onClick: () => void run(() => chat.leave(channel), () => {
						const general = state.channels.find(isGeneral);
						show(general ? {
							kind: "channel",
							id: general.id
						} : { kind: "none" });
					}),
					children: ["Leave #", channel.name]
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-[12px] text-ink-soft",
					children: channel.kind === "private" ? "Someone in it would have to add you back." : "It leaves your sidebar. Browse channels to join it again."
				})] }), manage && (channel.archived ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(LinkButton, {
					onClick: () => void run(() => chat.updateChannel(channel.id, { archived: false }), back),
					children: ["Unarchive #", channel.name]
				}) : archiving ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "space-y-2 rounded-lg bg-coral-wash px-3 py-2.5 text-[14px]",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", { children: [
						"Archive #",
						channel.name,
						"? It leaves everyone's sidebar, and nobody can say anything in it. Everything in it stays, to read and search, and it can be unarchived."
					] }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex items-center gap-4",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PrimaryButton, {
							danger: true,
							disabled: busy,
							onClick: () => void run(() => chat.updateChannel(channel.id, { archived: true }), back),
							children: busy ? "One sec…" : `Archive #${channel.name}`
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
							onClick: () => setArchiving(false),
							children: "Cancel"
						})]
					})]
				}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(LinkButton, {
					danger: true,
					onClick: () => {
						setArchiving(true);
						setProblem("");
					},
					children: ["Archive #", channel.name]
				}))]
			})] })
		]
	});
}
/** People to add to a private channel, or guests to a public one. */
function AddPeople({ chat, state, channel, back }) {
	const me = state.me ?? "";
	const role = state.people[me]?.role;
	const { problem, run } = useWork();
	const members = channel.member_ids;
	const names = members.map((id) => state.people[id]?.name ?? "Someone").sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
	const isPublic = channel.kind === "public";
	const addable = Object.values(state.people).filter((p) => p.user_id !== me && !p.removed && !p.external && !members.includes(p.user_id)).filter((p) => !p.agent || state.agentsOn && p.agent.owner_id === me).filter((p) => !isPublic || !!p.guest).filter((p) => managesPeople(role) || !p.guest).sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
	const title = isPublic ? `Add guests to #${channel.name}` : `Add people to #${channel.name}`;
	const intro = isPublic ? names.length ? `Every member is in this channel, and these guests: ${names.map(isolated).join(", ")}.` : "Every member is in this channel. No guests yet." : `In this channel: ${names.map(isolated).join(", ")}.`;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(PaneFrame, {
		title,
		back,
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "text-ink-soft",
				children: intro
			}),
			addable.length === 0 ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "mt-3",
				children: isPublic ? "Every guest is already here." : "Everyone in the workspace is already here."
			}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
				className: "mt-3 max-w-md",
				children: addable.map((p) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
					type: "button",
					onClick: () => void run(() => chat.addToChannel(channel.id, p.user_id)),
					className: "flex min-h-9 w-full cursor-pointer items-center gap-2.5 rounded-lg px-2 text-left hover:bg-blue-tint active:bg-blue-wash",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PersonPicture, {
							person: p,
							workspaceId: chat.workspaceId,
							size: 28,
							online: state.online.has(p.user_id)
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "font-semibold",
							children: p.name
						}),
						(p.agent || p.app) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "text-[12px] text-ink-soft",
							children: p.agent ? "Agent" : "App"
						}),
						p.guest && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "text-[12px] text-ink-soft",
							children: "Guest"
						})
					]
				}) }, p.user_id))
			}),
			problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "mt-2 text-[14px] text-coral",
				children: problem
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "mt-3",
				children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
					onClick: back,
					children: "Done"
				})
			})
		]
	});
}
/** Where a message was said, in a few words. */
function placeOf(state, message) {
	const channel = state.channels.find((c) => c.id === message.channel_id);
	const place = !channel ? "a channel you've left" : channel.kind === "direct" ? `Direct message with ${channelTitle(state, channel)}` : `#${channel.name}`;
	return message.parent_id ? `Reply in ${place}` : place;
}
/** One message in a list of them, as pins and saved messages are: who
* said it, where and when, and what. */
function SummaryRow({ state, message, open, action, workspaceId }) {
	const people = Object.values(state.people).map((p) => ({
		id: p.user_id,
		name: p.name
	}));
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
		className: "flex gap-2.5 rounded-lg border border-line p-3",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PersonPicture, {
			person: state.people[message.author_id],
			workspaceId,
			size: 32
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "min-w-0 flex-1",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
					type: "button",
					onClick: open,
					className: "block w-full cursor-pointer truncate text-left text-[13px]",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "font-semibold",
						children: state.people[message.author_id]?.name ?? message.author
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
						className: "text-ink-soft",
						children: [
							" ",
							"· ",
							placeOf(state, message),
							" · ",
							whenSaid(message.sent_at_ms)
						]
					})]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
					className: "line-clamp-3 cursor-pointer text-[14px] break-words",
					onClick: (event) => {
						if (!event.target.closest("a, button")) open();
					},
					children: message.body ? formatBody(message.body, {
						people,
						me: state.me
					}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "text-ink-soft",
						children: attachments(message)
					})
				}),
				action && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
					className: "mt-1",
					children: action
				})
			]
		})]
	});
}
function attachments(message) {
	const images = message.images?.length ?? 0;
	const files = message.files?.length ?? 0;
	return [images && (images === 1 ? "1 image" : `${images} images`), files && (files === 1 ? "1 file" : `${files} files`)].filter(Boolean).join(", ");
}
/** The open channel's pinned messages, the most recently pinned first,
* each opening where it was said. */
function Pins({ chat, state, channel, back, open }) {
	(0, import_react.useEffect)(() => {
		chat.loadPins(channel.id);
		return () => chat.closePins();
	}, [chat, channel.id]);
	const place = channel.kind === "direct" ? "this conversation" : `#${channel.name}`;
	const pins = state.pins?.channel_id === channel.id ? state.pins.messages : void 0;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(PaneFrame, {
		title: `Pinned in ${place}`,
		back,
		children: !pins ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "text-ink-soft",
			children: "Loading…"
		}) : pins.length === 0 ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "text-ink-soft",
			children: "Nothing's pinned here yet. Point at a message and choose the pin to keep it here for everyone."
		}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
			className: "space-y-2",
			children: pins.map((m) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)(SummaryRow, {
				state,
				message: m,
				workspaceId: chat.workspaceId,
				open: () => open(m),
				action: !channel.archived && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
					onClick: () => chat.pin(m.channel_id, m.id, false),
					children: "Unpin"
				})
			}, m.id))
		})
	});
}
/** The messages you've saved, newest saved first. */
function Saved({ chat, state, back, open }) {
	(0, import_react.useEffect)(() => {
		chat.loadSaved();
		return () => chat.closeSaved();
	}, [chat]);
	const saved = state.savedMessages;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(PaneFrame, {
		title: "Saved for later",
		back,
		children: !saved ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "text-ink-soft",
			children: "Loading…"
		}) : saved.length === 0 ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "text-ink-soft",
			children: "Nothing saved yet. Point at a message and choose the bookmark to find it here later."
		}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
			className: "space-y-2",
			children: saved.map((m) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)(SummaryRow, {
				state,
				message: m,
				workspaceId: chat.workspaceId,
				open: () => open(m),
				action: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
					onClick: () => chat.save(m.channel_id, m.id, false),
					children: "Remove"
				})
			}, m.id))
		})
	});
}
/** The most of a message a search result shows (RESULT_CHARS). */
var RESULT_CHARS = 280;
/** Some of a long message, from a little before the first thing found,
* with where things were found moved to match (snippet). */
function snippet(body, found) {
	if ([...body].length <= RESULT_CHARS) return {
		text: body,
		found
	};
	const first = found[0]?.[0] ?? 0;
	const beforeChars = [...body.slice(0, first)];
	let start = 0;
	if (beforeChars.length > 60) {
		const lead = beforeChars.slice(0, beforeChars.length - 60).join("").length;
		const space = body.slice(lead, first).search(/\s/u);
		start = space < 0 ? lead : lead + space + 1;
	}
	const rest = [...body.slice(start)];
	const end = start + rest.slice(0, RESULT_CHARS).join("").length;
	const shown = body.slice(start, end).trimEnd();
	const before = start > 0 ? "…" : "";
	const after = start + shown.length < body.length ? "…" : "";
	const moved = found.filter(([s, e]) => s >= start && e <= start + shown.length).map(([s, e]) => [s - start + before.length, e - start + before.length]);
	return {
		text: before + shown + after,
		found: moved
	};
}
/** Text with parts lit up. */
function Lit({ text, found }) {
	const parts = [];
	let at = 0;
	for (const [start, end] of found) {
		if (start > at) parts.push(text.slice(at, start));
		parts.push(/* @__PURE__ */ (0, import_jsx_runtime.jsx)("mark", {
			className: "rounded-sm bg-amber-100 text-ink",
			children: text.slice(start, end)
		}, start));
		at = end;
	}
	parts.push(text.slice(at));
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(import_jsx_runtime.Fragment, { children: parts });
}
function ShortcutRow({ chat, state, shortcut, chosen, choose, open }) {
	const look = `flex min-h-10 w-full cursor-pointer items-center gap-2.5 rounded-lg px-3 text-left ${chosen ? "bg-blue-wash" : "hover:bg-blue-tint"}`;
	const hint = (text) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
		className: `shrink-0 text-[12px] ${chosen ? "text-blue-deep" : "text-ink-soft"}`,
		children: text
	});
	if (shortcut.kind === "person") {
		const person = state.people[shortcut.id];
		return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
			type: "button",
			onClick: open,
			onPointerEnter: choose,
			className: look,
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PersonPicture, {
					person,
					workspaceId: chat.workspaceId,
					size: 24,
					online: state.online.has(shortcut.id)
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
					className: "flex min-w-0 flex-1 items-center gap-1.5",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "truncate font-semibold",
							children: person?.name ?? "Someone"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(StatusMark, { status: statusOf(state, shortcut.id) }),
						(person?.agent || person?.app) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "rounded bg-line px-1 text-[11px] font-semibold text-ink-soft",
							children: person.agent ? "Agent" : "App"
						})
					]
				}),
				hint(directWith(state, shortcut.id) ? "Direct message" : "Message")
			]
		});
	}
	const channel = state.channels.find((c) => c.id === shortcut.id);
	if (!channel) return null;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
		type: "button",
		onClick: open,
		onPointerEnter: choose,
		className: look,
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
				className: "flex w-6 justify-center text-ink-soft",
				children: channel.kind === "private" ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Icon, {
					name: "lock",
					size: 14
				}) : "#"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
				className: "flex min-w-0 flex-1 items-baseline gap-2",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "min-w-0 truncate font-semibold",
					children: channel.name
				}), channel.topic && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					dir: "auto",
					className: "min-w-0 flex-1 truncate text-[12px] text-ink-soft",
					onMouseEnter: titleIfCut,
					children: channel.topic
				})]
			}),
			hint(state.left.has(channel.id) ? "Not in it · Join" : "Channel")
		]
	});
}
function SearchResults({ chat, state, chosen, setChosen, open, back, box, shortcuts, chosenShortcut, setChosenShortcut, openShortcut }) {
	const search = state.search;
	const parsed = search?.parsed;
	const people = shortcuts.filter((s) => s.kind === "person");
	const channels = shortcuts.filter((s) => s.kind === "channel");
	const section = (title, list, offset) => list.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("section", {
		className: "mb-3",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
			className: "mb-1 px-1 text-[12px] font-semibold text-ink-soft",
			children: title
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", { children: list.map((shortcut, index) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(ShortcutRow, {
			chat,
			state,
			shortcut,
			chosen: chosenShortcut === offset + index,
			choose: () => setChosenShortcut(offset + index),
			open: () => openShortcut(shortcut)
		}) }, `${shortcut.kind}-${shortcut.id}`)) })]
	});
	let body;
	if (!search || !parsed || searchIsEmpty(parsed)) body = /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
		className: "text-ink-soft",
		children: "Type a word to look for, or in:#channel or from:name."
	});
	else if (!search.results.length && state.connection !== "open") body = /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
		className: "text-ink-soft",
		children: "You're offline. It searches once you're back."
	});
	else if (!search.results.length && search.loading) body = /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
		className: "text-ink-soft",
		children: "Searching…"
	});
	else if (!search.results.length) body = /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
		className: "text-ink-soft",
		children: [
			"Nothing found for “",
			search.query,
			"”. Check the spelling, or try fewer words."
		]
	});
	else body = /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
		className: "space-y-1.5",
		children: search.results.map((found, index) => {
			const lit = snippet(found.body, searchMatches(found.body, parsed));
			return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
				type: "button",
				onClick: () => open(found),
				onPointerEnter: () => {
					setChosenShortcut(void 0);
					setChosen(index);
				},
				className: `flex w-full cursor-pointer gap-2.5 rounded-lg border p-3 text-left ${index === chosen && chosenShortcut === void 0 ? "border-blue bg-blue-tint" : "border-line"}`,
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PersonPicture, {
					person: state.people[found.author_id],
					workspaceId: chat.workspaceId,
					size: 32
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
					className: "min-w-0 flex-1",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "block truncate text-[13px]",
							children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "font-semibold",
								children: state.people[found.author_id]?.name ?? found.author
							}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
								className: "text-ink-soft",
								children: [
									" ",
									"· ",
									placeOf(state, found),
									" · ",
									whenSaid(found.sent_at_ms)
								]
							})]
						}),
						found.body && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "block text-[14px] break-words whitespace-pre-wrap",
							children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Lit, {
								text: lit.text,
								found: lit.found
							})
						}),
						found.files?.map((file) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "flex items-center gap-1 text-[13px]",
							children: ["📎 ", /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Lit, {
								text: file.name,
								found: searchMatches(file.name, parsed)
							})]
						}, file.id)),
						!!found.images?.length && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: "block text-[13px] text-ink-soft",
							children: ["🖼 ", found.images.length === 1 ? "1 image" : `${found.images.length} images`]
						})
					]
				})]
			}) }, found.id);
		})
	}), search.more && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
		className: "mt-3",
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
			disabled: search.loading,
			onClick: () => chat.search(search.query, search.results.at(-1)?.id),
			children: search.loading ? "Loading…" : "Show older results"
		})
	})] });
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(PaneFrame, {
		title: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
			className: "flex items-center gap-2",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Icon, { name: "search" }), " Search"]
		}),
		back,
		wide: true,
		children: [
			box && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "-mx-4 -mt-4 mb-1 md:hidden",
				children: box
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
				className: "mb-3 text-[13px] text-ink-soft",
				children: "Narrow it with in:#channel, from:name, or \"exact words\""
			}),
			section("People", people, 0),
			section("Channels", channels, people.length),
			shortcuts.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
				className: "mb-1 px-1 text-[12px] font-semibold text-ink-soft",
				children: "Messages"
			}),
			body
		]
	});
}
export { AddPeople, Browse, ChannelDetails, NewChannel, NewDirect, Pins, Saved, SearchResults };

//# sourceMappingURL=Panes-Cp7mTveK.js.map