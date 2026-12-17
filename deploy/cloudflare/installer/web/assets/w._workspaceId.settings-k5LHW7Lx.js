import { $ as Button, B as transferOwnership, T as removeMember, U as updateWorkspace, V as updateMember, at as Link, et as Card, i as Route, it as Problem, k as revokeInvite, nt as Field, p as createInvite, rt as Page, tt as CopyBox, v as makeMemberLink, y as makeOwnLink } from "./router-DQ6Pf5U2.js";
import { n as useRouter } from "./useSelector-mKQTJP4N.js";
import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { t as AiCard } from "./AiCard-D-1SC5nC.js";
import { t as Avatar } from "./Avatar-B6In8MZH.js";
import { t as SOMETHING_WRONG } from "./messages-BH9_xdOK.js";
// src/routes/w.$workspaceId.settings.tsx?tsr-split=component
var import_react = /* @__PURE__ */ __toESM(require_react());
var import_jsx_runtime = require_jsx_runtime();
var ROLE_NAMES = {
	owner: "Owner",
	admin: "Admin",
	member: "Member"
};
var managesPeople = (role) => role === "owner" || role === "admin";
/** "guest" or "single-channel guest", with when their access ends. */
function guestKind(access) {
	const kind = access.single_channel ? "single-channel guest" : "guest";
	if (access.until_ms === void 0) return kind;
	return `${kind} until ${new Date(access.until_ms).toLocaleDateString(void 0, {
		month: "short",
		day: "numeric"
	})}`;
}
/** A channel's mark before its name: # for public, a lock for private. */
function ChannelMark({ kind }) {
	if (kind !== "private") return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
		"aria-hidden": "true",
		children: "#"
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("svg", {
		"aria-hidden": "true",
		viewBox: "0 0 16 16",
		width: "12",
		height: "12",
		fill: "none",
		stroke: "currentColor",
		strokeWidth: "1.8",
		strokeLinecap: "round",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("rect", {
			x: "3",
			y: "7",
			width: "10",
			height: "7",
			rx: "1.5"
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("path", { d: "M5.5 7V5a2.5 2.5 0 0 1 5 0v2" })]
	});
}
/** How long a guest's access lasts, in days, if it ends. */
var GUEST_LENGTHS = [
	[null, "No end"],
	[7, "1 week"],
	[30, "30 days"],
	[90, "90 days"]
];
/**
* Whether `mine` may remove someone with `theirs`: owners anyone else but
* owners, whom only the primary owner removes; admins only members.
*/
function mayRemove(mine, theirs, primary) {
	if (theirs === "owner") return primary;
	return mine === "owner" || mine === "admin" && theirs === "member";
}
function WorkspacePage() {
	const { me, workspace } = Route.useRouteContext();
	const { members, invites, channels, ai, links, sendsEmail } = Route.useLoaderData();
	const manager = managesPeople(workspace.role);
	const canInvite = manager || workspace.members_can_invite === true;
	if (workspace.guest) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "space-y-3",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
			to: "/w/$workspaceId",
			params: { workspaceId: workspace.id },
			className: "text-sm font-medium text-blue no-underline hover:underline",
			children: "← Back to the chat"
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
			className: "text-[22px] font-bold break-words",
			children: workspace.name
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
			className: "mt-1 text-sm text-ink-soft",
			children: [
				"You’re a ",
				guestKind(workspace.guest),
				" here: you see only the channels you’re in, and the people there."
			]
		})] })]
	}) });
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "space-y-3",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
				to: "/w/$workspaceId",
				params: { workspaceId: workspace.id },
				className: "text-sm font-medium text-blue no-underline hover:underline",
				children: "← Back to the chat"
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
				className: "mt-0.5 text-[22px] font-bold break-words",
				children: workspace.name
			})] }),
			canInvite && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(InvitePeople, {
				workspaceId: workspace.id,
				invites,
				canCancel: manager,
				channels: manager ? channels : [],
				links: links && !sendsEmail,
				sendsEmail
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(OtherDevice, {}),
			manager && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(WhoCanInvite, {
				workspaceId: workspace.id,
				everyone: workspace.members_can_invite === true
			}),
			ai && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(AiCard, {
				workspaceId: workspace.id,
				ai,
				manager
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
					className: "text-[15px] font-semibold",
					children: "Integrations"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "mt-0.5 text-sm text-ink-soft",
					children: "Web search, models, Cloudflare and other keys for your agents, set up once for everyone, with what’s left to spend."
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
					to: "/w/$workspaceId/integrations",
					params: { workspaceId: workspace.id },
					className: "mt-2 inline-block text-sm font-medium text-blue no-underline hover:underline",
					children: "Open Integrations →"
				})
			] }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-[15px] font-semibold",
				children: members.length === 1 ? "Just you so far" : `${members.length} people`
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
				className: "mt-2.5 space-y-2.5",
				children: members.map((member) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)(MemberRow, {
					workspaceId: workspace.id,
					workspaceName: workspace.name,
					member,
					you: member.user_id === me.user.id,
					mine: workspace.role,
					primary: members.some((one) => one.primary && one.user_id === me.user.id),
					links
				}, member.user_id))
			})] })
		]
	}) });
}
/** Someone in the workspace: their role, and what you may change about them. */
function MemberRow({ workspaceId, workspaceName, member, you, mine, primary, links }) {
	const router = useRouter();
	const [confirming, setConfirming] = (0, import_react.useState)(false);
	const [link, setLink] = (0, import_react.useState)(null);
	const linkable = links && !you && managesPeople(mine) && rank(member.role, member.primary === true) < rank(mine, primary);
	async function makeLink() {
		setProblem("");
		try {
			const result = await makeMemberLink({ data: {
				workspaceId,
				userId: member.user_id
			} });
			if (!result.ok) return setProblem(result.error);
			setLink(result.value);
		} catch {
			setProblem(SOMETHING_WRONG);
		}
	}
	const [handingOver, setHandingOver] = (0, import_react.useState)(false);
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	const removable = !you && !member.primary && mayRemove(mine, member.role, primary);
	const changeable = mine === "owner" && !member.primary && !member.guest && (member.role !== "owner" || primary);
	async function handOver() {
		setBusy(true);
		setProblem("");
		try {
			const result = await transferOwnership({ data: {
				workspaceId,
				userId: member.user_id
			} });
			if (!result.ok) return setProblem(result.error);
			setHandingOver(false);
			await router.invalidate();
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	async function change(role) {
		setProblem("");
		try {
			const result = await updateMember({ data: {
				workspaceId,
				userId: member.user_id,
				role
			} });
			if (!result.ok) setProblem(result.error);
			await router.invalidate();
		} catch {
			setProblem(SOMETHING_WRONG);
		}
	}
	async function remove() {
		setBusy(true);
		setProblem("");
		try {
			const result = await removeMember({ data: {
				workspaceId,
				userId: member.user_id
			} });
			if (!result.ok) return setProblem(result.error);
			setConfirming(false);
			await router.invalidate();
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "flex flex-wrap items-center gap-x-2.5 gap-y-1",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Avatar, { id: member.user_id }),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "min-w-0 flex-1",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "font-semibold break-words",
						children: [member.name, you && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "font-normal text-ink-soft",
							children: " (you)"
						})]
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
						className: "text-[13px] text-ink-soft [overflow-wrap:anywhere]",
						children: member.email
					})]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex shrink-0 items-center gap-2.5 empty:hidden max-sm:basis-full max-sm:pl-11",
					children: [
						member.guest ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "shrink-0 rounded-full bg-sidebar px-2 py-0.5 text-xs font-semibold text-ink-soft first-letter:uppercase",
							children: guestKind(member.guest)
						}), managesPeople(mine) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
							type: "button",
							className: "min-h-6 shrink-0 cursor-pointer text-sm text-blue underline-offset-4 hover:underline",
							onClick: () => change("member"),
							children: "Make member"
						})] }) : member.primary ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "shrink-0 rounded-full bg-blue-wash px-2 py-0.5 text-xs font-semibold text-blue-deep",
							children: "Primary owner"
						}) : changeable ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
							"aria-label": `${member.name}’s role`,
							className: "min-h-8 shrink-0 cursor-pointer rounded-lg border border-field bg-paper px-2 text-sm",
							value: member.role,
							onChange: (event) => change(event.target.value),
							children: [
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: "member",
									children: "Member"
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: "admin",
									children: "Admin"
								}),
								primary && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: "owner",
									children: "Owner"
								})
							]
						}) : member.role !== "member" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "shrink-0 rounded-full bg-blue-wash px-2 py-0.5 text-xs font-semibold text-blue-deep",
							children: ROLE_NAMES[member.role]
						}),
						linkable && !link && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
							type: "button",
							className: "min-h-6 shrink-0 cursor-pointer text-sm text-blue underline-offset-4 hover:underline",
							onClick: makeLink,
							children: "Sign-in link"
						}),
						removable && !confirming && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
							type: "button",
							className: "min-h-6 shrink-0 cursor-pointer text-sm font-semibold text-coral underline-offset-4 hover:underline",
							onClick: () => {
								setConfirming(true);
								setHandingOver(false);
							},
							children: "Remove"
						})
					]
				})
			]
		}),
		primary && !you && !member.guest && !handingOver && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
			type: "button",
			className: "mt-0.5 ml-11 min-h-6 cursor-pointer text-[13px] text-blue underline-offset-4 hover:underline",
			onClick: () => {
				setHandingOver(true);
				setConfirming(false);
			},
			children: "Make primary owner…"
		}),
		handingOver && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "mt-2 ml-11 rounded-lg bg-blue-wash px-3 py-2.5 text-sm",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", { children: [
				"Make ",
				member.name,
				" the primary owner of ",
				workspaceName,
				"? They become an owner if they aren’t, and only they can then make or unmake owners or hand it on. You stay an owner."
			] }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "mt-2 flex items-center gap-4",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Button, {
					busy,
					onClick: handOver,
					children: [
						"Make ",
						member.name,
						" primary owner"
					]
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "quiet",
					onClick: () => setHandingOver(false),
					children: "Cancel"
				})]
			})]
		}),
		link && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "mt-2 ml-11",
			children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkToSend, {
				link,
				what: `Send ${member.name} this link, and only them: whoever has it signs in as them, once`
			})
		}),
		confirming && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "mt-2 ml-11 rounded-lg bg-coral-wash px-3 py-2.5 text-sm",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", { children: [
				"Remove ",
				member.name,
				" from ",
				workspaceName,
				"? They’re signed out of it right away and can’t come back unless they’re invited again. What they’ve said stays."
			] }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "mt-2 flex items-center gap-4",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
					type: "button",
					disabled: busy,
					className: "pressable min-h-9 cursor-pointer rounded-lg bg-coral px-3 font-semibold text-white disabled:opacity-60",
					onClick: remove,
					children: busy ? "One sec…" : `Remove ${member.name}`
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "quiet",
					onClick: () => setConfirming(false),
					children: "Cancel"
				})]
			})]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] });
}
/** Whether only owners and admins can invite people, or everyone. */
function WhoCanInvite({ workspaceId, everyone }) {
	const router = useRouter();
	const [problem, setProblem] = (0, import_react.useState)("");
	async function choose(membersCanInvite) {
		if (membersCanInvite === everyone) return;
		setProblem("");
		try {
			const result = await updateWorkspace({ data: {
				workspaceId,
				membersCanInvite
			} });
			if (!result.ok) setProblem(result.error);
			await router.invalidate();
		} catch {
			setProblem(SOMETHING_WRONG);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: "Who can invite people"
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "mt-2 space-y-1",
			children: [{
				value: false,
				title: "Owners and admins",
				text: "Only they can invite people."
			}, {
				value: true,
				title: "Everyone",
				text: "Anyone in the workspace can invite people."
			}].map((option) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
				className: "flex cursor-pointer gap-2.5 rounded-lg px-2.5 py-2 hover:bg-blue-tint",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
					type: "radio",
					name: "who-can-invite",
					className: "mt-1",
					checked: everyone === option.value,
					onChange: () => choose(option.value)
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "block font-semibold",
					children: option.title
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "block text-sm text-ink-soft",
					children: option.text
				})] })]
			}, option.title))
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] });
}
function InvitePeople({ workspaceId, invites, canCancel, channels, links, sendsEmail }) {
	const router = useRouter();
	const [email, setEmail] = (0, import_react.useState)("");
	const [inviteAs, setInviteAs] = (0, import_react.useState)("member");
	const asGuest = inviteAs !== "member";
	const single = inviteAs === "single";
	const [guestChannels, setGuestChannels] = (0, import_react.useState)([]);
	const [search, setSearch] = (0, import_react.useState)("");
	const [days, setDays] = (0, import_react.useState)(null);
	const guestable = channels.filter((channel) => channel.kind !== "direct" && !channel.archived && !(channel.kind === "public" && channel.name === "general")).sort((a, b) => a.name.localeCompare(b.name));
	const typed = search.trim().toLowerCase().replace(/^#/, "");
	const found = guestable.filter((channel) => !typed || channel.name.includes(typed));
	const picked = guestChannels.map((id) => guestable.find((channel) => channel.id === id)).filter((channel) => channel !== void 0);
	function pick(id) {
		setGuestChannels((chosen) => single ? [id] : chosen.includes(id) ? chosen.filter((one) => one !== id) : [...chosen, id]);
	}
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	const [sentTo, setSentTo] = (0, import_react.useState)("");
	const [notEmailed, setNotEmailed] = (0, import_react.useState)(false);
	const [link, setLink] = (0, import_react.useState)(null);
	async function invite(event) {
		event.preventDefault();
		setBusy(true);
		setProblem("");
		setSentTo("");
		setNotEmailed(false);
		setLink(null);
		if (asGuest && guestChannels.length === 0) {
			setBusy(false);
			return setProblem(single ? "Pick the channel they’ll be in." : "Pick the channels they’ll be in.");
		}
		const guest = asGuest ? {
			channel_ids: single ? guestChannels.slice(0, 1) : guestChannels,
			single_channel: single,
			until_ms: days === null ? void 0 : Date.now() + days * 24 * 60 * 60 * 1e3
		} : void 0;
		try {
			const result = await createInvite({ data: {
				workspaceId,
				email,
				guest
			} });
			if (!result.ok) return setProblem(result.error);
			setSentTo(result.value.email);
			setNotEmailed(result.value.emailed === false);
			setLink(result.value.link ?? null);
			setEmail("");
			await router.invalidate();
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	async function revoke(inviteId) {
		try {
			const result = await revokeInvite({ data: {
				workspaceId,
				inviteId
			} });
			if (!result.ok) setProblem(result.error);
			await router.invalidate();
		} catch {
			setProblem(SOMETHING_WRONG);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: "Invite people"
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "mt-0.5 text-sm text-ink-soft",
			children: links ? "You’ll get a link to send them, which signs them in, and the invitation is waiting for them." : "They sign in with the email you enter here and the invitation is waiting for them."
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
			onSubmit: invite,
			className: "mt-3 flex flex-wrap items-end gap-2",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
					className: "min-w-48 flex-1",
					children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
						label: "Their email address",
						type: "email",
						name: "invite-email",
						placeholder: "name@company.com",
						required: true,
						value: email,
						onChange: (event) => setEmail(event.target.value)
					})
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					type: "submit",
					busy,
					children: "Send invite"
				}),
				guestable.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("fieldset", {
					className: "mt-1 w-full space-y-2 text-sm",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
						className: "flex items-center gap-2",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "font-semibold",
							children: "Invite as"
						}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("select", {
							className: "min-h-8 cursor-pointer rounded-lg border border-field bg-paper px-2",
							value: inviteAs,
							onChange: (event) => {
								const kind = event.target.value;
								setInviteAs(kind);
								if (kind === "single") setGuestChannels((chosen) => chosen.slice(0, 1));
							},
							children: [
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: "member",
									children: "Member"
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: "multi",
									children: "Multi-channel guest"
								}),
								/* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: "single",
									children: "Single-channel guest"
								})
							]
						})]
					}), asGuest && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "space-y-2",
						children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
								className: "text-ink-soft",
								children: [
									single ? "A single-channel guest is in one channel only, and sees only the people there." : "A guest sees only the channels they’re in, and the people there.",
									" ",
									"They can’t have agents or invite anyone."
								]
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
								className: "font-semibold",
								children: single ? "Add to a channel" : "Add to channels"
							}),
							picked.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
								className: "flex flex-wrap gap-1.5",
								children: picked.map((channel) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
									className: "flex items-center gap-1 rounded-md bg-blue-wash py-0.5 pr-1 pl-2 font-semibold text-blue-deep",
									children: [
										/* @__PURE__ */ (0, import_jsx_runtime.jsx)(ChannelMark, { kind: channel.kind }),
										channel.name,
										/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
											type: "button",
											"aria-label": `Take #${channel.name} off`,
											className: "ml-0.5 cursor-pointer rounded px-1 hover:bg-blue-tint",
											onClick: () => setGuestChannels((chosen) => chosen.filter((id) => id !== channel.id)),
											children: "×"
										})
									]
								}, channel.id))
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
								type: "search",
								"aria-label": "Search for a channel",
								placeholder: "Search for a channel",
								className: "min-h-9 w-full rounded-lg border border-field bg-paper px-3",
								value: search,
								onChange: (event) => setSearch(event.target.value)
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("ul", {
								role: "listbox",
								"aria-multiselectable": !single,
								"aria-label": "Channels",
								className: "max-h-52 overflow-y-auto rounded-lg border border-line bg-paper py-1",
								children: [found.map((channel) => {
									const chosen = guestChannels.includes(channel.id);
									return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
										role: "option",
										"aria-selected": chosen,
										tabIndex: 0,
										className: `flex cursor-pointer items-center gap-2 px-3 py-1.5 hover:bg-blue-tint ${chosen ? "bg-blue-wash" : ""}`,
										onClick: () => pick(channel.id),
										onKeyDown: (event) => {
											if (event.key === "Enter" || event.key === " ") {
												event.preventDefault();
												pick(channel.id);
											}
										},
										children: [
											/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
												className: "flex w-4 justify-center text-ink-soft",
												children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(ChannelMark, { kind: channel.kind })
											}),
											/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
												className: "font-semibold",
												children: channel.name
											}),
											chosen && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
												className: "ml-auto font-semibold text-blue-deep",
												children: "✓"
											})
										]
									}, channel.id);
								}), found.length === 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", {
									className: "px-3 py-1.5 text-ink-soft",
									children: "No channel by that name."
								})]
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
								className: "flex items-center gap-2",
								children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
									className: "font-semibold",
									children: "Their access ends"
								}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("select", {
									className: "min-h-8 cursor-pointer rounded-lg border border-field bg-paper px-2",
									value: days ?? "",
									onChange: (event) => setDays(event.target.value ? Number(event.target.value) : null),
									children: GUEST_LENGTHS.map(([length, name]) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
										value: length ?? "",
										children: name
									}, name))
								})]
							})
						]
					})]
				})
			]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem }),
		sentTo && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
			role: "status",
			className: "mt-2 rounded-lg bg-mint-wash px-3 py-2 text-sm font-medium text-mint",
			children: [
				"Invited ",
				sentTo,
				".",
				notEmailed && !link && (sendsEmail ? " They weren’t emailed this time; they’ll see the invitation when they sign in with that address." : " They’re in a workspace here already, so there’s no link: they’ll see the invitation when they sign in as before.")
			]
		}),
		sentTo && link && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "mt-2",
			children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkToSend, {
				link,
				what: `Send ${sentTo} this link, however you like: it signs them in, once, to join`
			})
		}),
		canCancel && invites.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
			className: "mt-4 text-[13px] font-semibold text-ink-soft",
			children: "Waiting to join"
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
			className: "mt-1 divide-y divide-line",
			children: invites.map((pending) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("li", {
				className: "flex items-center justify-between gap-3 py-1 text-sm",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "min-w-0 truncate",
					children: pending.email
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "quiet",
					className: "shrink-0",
					"aria-label": `Cancel the invitation for ${pending.email}`,
					onClick: () => revoke(pending.id),
					children: "Cancel invite"
				})]
			}, pending.id))
		})] })
	] });
}
/** How high a role is here, for who may make sign-in links for whom: the
* primary owner, owners, admins, then members and guests. */
function rank(role, primary) {
	if (primary) return 3;
	return role === "owner" ? 2 : role === "admin" ? 1 : 0;
}
/** A sign-in link to send, with when it runs out, to copy. */
function LinkToSend({ link, what }) {
	const until = new Date(link.expires_at_ms).toLocaleString(void 0, {
		weekday: "short",
		hour: "numeric",
		minute: "2-digit"
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(CopyBox, {
		heading: `${what}, until ${until}. Treat it like a password.`,
		text: link.link,
		"data-sign-in-link": true
	});
}
/** A sign-in link for yourself, to sign in on another device, or in the
* desktop app, without a code. */
function OtherDevice() {
	const [link, setLink] = (0, import_react.useState)(null);
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function make() {
		setBusy(true);
		setProblem("");
		try {
			const result = await makeOwnLink();
			if (!result.ok) return setProblem(result.error);
			setLink(result.value);
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: "Sign in on another device"
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "mt-0.5 text-sm text-ink-soft",
			children: "A link that signs you in once, without a code: open it there, or paste it into the yaklet app."
		}),
		link ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "mt-2",
			children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkToSend, {
				link,
				what: "Your sign-in link works once"
			})
		}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
			variant: "plain",
			busy,
			className: "mt-2",
			onClick: () => void make(),
			children: "Make a sign-in link"
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] });
}
export { WorkspacePage as component };

//# sourceMappingURL=w._workspaceId.settings-k5LHW7Lx.js.map