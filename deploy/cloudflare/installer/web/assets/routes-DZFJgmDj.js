import { $ as Button, H as updateName, at as Link, et as Card, it as Problem, l as Route, m as createWorkspace, nt as Field, rt as Page, u as acceptInvite } from "./router-DfLuT44I.js";
import { n as useRouter } from "./useSelector-mKQTJP4N.js";
import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { t as Avatar } from "./Avatar-B6In8MZH.js";
import { t as SOMETHING_WRONG } from "./messages-BH9_xdOK.js";
// src/components/Landing.tsx
var import_react = /* @__PURE__ */ __toESM(require_react());
var import_jsx_runtime = require_jsx_runtime();
/** Set this to the public source repository to show "View the source" links. */
var REPO_URL = "";
/** Price of the hosted plan, shown in several places. */
var HOSTED_PRICE = "$10";
var primaryLink = "pressable inline-flex min-h-10 items-center justify-center rounded-lg bg-blue px-4 font-semibold text-white no-underline hover:bg-blue-deep";
var quietLink = "inline-flex min-h-10 items-center font-semibold text-blue no-underline hover:underline";
function Landing() {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
		className: "bg-paper",
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "mx-auto w-full max-w-4xl pr-[max(1rem,env(safe-area-inset-right))] pl-[max(1rem,env(safe-area-inset-left))]",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Hero, {}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Setup, {}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Features, {}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Pricing, {}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Questions, {}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Footer, {})
			]
		})
	});
}
function Section({ id, title, children }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("section", {
		id,
		className: "scroll-mt-4 border-t border-line py-8",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-xl font-semibold tracking-tight",
			children: title
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "mt-4",
			children
		})]
	});
}
/** A short title over a line or two of supporting text. */
function Item({ title, children }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
		className: "font-semibold",
		children: title
	}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
		className: "mt-0.5 text-sm leading-snug text-ink-soft",
		children
	})] });
}
function Hero() {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("section", {
		className: "grid items-center gap-10 pt-12 pb-12 md:grid-cols-[1fr_1fr]",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
				className: "text-[44px] leading-[1.05] font-bold tracking-[-0.025em]",
				children: "Chat for your team."
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "mt-3 max-w-[38ch] text-[17px] leading-normal text-ink-soft",
				children: [
					"Simple group chat for small businesses. Open source and free to run yourself, or ",
					HOSTED_PRICE,
					" a month for your whole company if we host it."
				]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "mt-5 flex flex-wrap items-center gap-x-5 gap-y-1",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
					to: "/signin",
					className: primaryLink,
					children: "Start your team"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("a", {
					href: "#self-host",
					className: quietLink,
					children: "Host it yourself, free"
				})]
			})
		] }), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(ChatPreview, {})]
	});
}
/** An illustration of a yaklet channel; not a screenshot. */
function ChatPreview() {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		"aria-hidden": "true",
		className: "raised overflow-hidden rounded-xl bg-paper text-sm leading-snug",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex items-baseline gap-2.5 bg-blue px-3.5 py-2 text-white",
				children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "font-semibold",
					children: "Acme Bakery"
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
					className: "text-white/75",
					children: "# general"
				})]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "space-y-2.5 px-3.5 py-3",
				children: [
					{
						who: "Maya",
						time: "9:02 AM",
						lines: ["Morning! The Hendricks order shipped last night."]
					},
					{
						who: "Jon",
						time: "9:04 AM",
						lines: ["Nice. I’ll let them know.", "Invoice goes out today too."]
					},
					{
						who: "Priya",
						time: "9:10 AM",
						lines: ["Can someone cover the front desk at 2? Dentist."]
					},
					{
						who: "Maya",
						time: "9:11 AM",
						lines: ["Got you covered."]
					}
				].map((message, index) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex gap-2.5",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Avatar, {
						id: message.who.toLowerCase(),
						size: 28
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "min-w-0",
						children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "font-semibold",
								children: message.who
							}),
							" ",
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "text-[11px] tabular-nums text-ink-soft",
								children: message.time
							})
						] }), message.lines.map((line) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", { children: line }, line))]
					})]
				}, index))
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "px-3.5 pb-3",
				children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
					className: "rounded-lg border border-field px-3 py-1.5 text-ink-soft",
					children: "Message #general"
				})
			})
		]
	});
}
function Setup() {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Section, {
		title: "Up and chatting in about a minute",
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ol", {
			className: "grid gap-x-8 gap-y-3.5 sm:grid-cols-3",
			children: [
				["Enter your email", "We send a 6-digit code. No password to remember."],
				["Name your workspace", "One workspace for your company, ready right away."],
				["Invite your team", "Type their email addresses. They sign in and they’re in."]
			].map(([title, text], index) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Item, {
				title: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
						className: "tabular-nums text-blue",
						children: [index + 1, "."]
					}),
					" ",
					title
				] }),
				children: text
			}) }, title))
		})
	});
}
function Features() {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Section, {
		title: "What you get",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "grid gap-x-8 gap-y-3.5 sm:grid-cols-2 md:grid-cols-3",
			children: [
				["Real-time chat", "Messages show up for everyone the instant they’re sent."],
				["Channels", "Public ones for everyone, private ones for just the people you add."],
				["Direct messages", "One-on-one conversations, right next to your channels."],
				["History that stays", "Come back tomorrow and the conversation is still there."],
				["A real desktop app", "A fast native app written in Rust, not a browser in disguise."],
				["Open source", "Read the code, change it, run it on your own account."]
			].map(([title, text]) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Item, {
				title,
				children: text
			}, title))
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "mt-4 text-sm text-ink-soft",
			children: "yaklet is young and deliberately small. Next up: file sharing."
		})]
	});
}
function Pricing() {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Section, {
		id: "pricing",
		title: `Free if you host it. ${HOSTED_PRICE} a month if we do.`,
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			className: "grid gap-x-8 gap-y-8 sm:grid-cols-2",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Plan, {
				id: "self-host",
				name: "Self-hosted",
				price: "Free",
				note: "open source, forever",
				points: [
					"Runs in your own Cloudflare account",
					"Built for Cloudflare’s free plan",
					"Your messages stay on your account"
				],
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("pre", {
						className: "overflow-x-auto rounded-lg bg-ink px-3 py-2.5 text-[13px] leading-relaxed text-white",
						children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", { children: `cd crates/server && wrangler deploy
cd ../../web && npm install && npm run deploy` })
					}),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
						className: "mt-2 text-sm leading-snug text-ink-soft",
						children: "The first person to sign in creates the workspace. After that, only people you invite get in."
					}),
					REPO_URL
				]
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Plan, {
				name: "Hosted by us",
				price: HOSTED_PRICE,
				note: "a month, for the whole company",
				points: [
					"Nothing to install or look after",
					"One flat price, not per person",
					"Sign up with just your email"
				],
				children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
					to: "/signin",
					className: primaryLink,
					children: "Start your team"
				})
			})]
		})
	});
}
function Plan({ id, name, price, note, points, children }) {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		id,
		className: "scroll-mt-4",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h3", {
				className: "text-[13px] font-semibold text-ink-soft",
				children: name
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "mt-0.5",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "text-3xl font-bold tracking-tight",
						children: price
					}),
					" ",
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "text-sm text-ink-soft",
						children: note
					})
				]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
				className: "mt-2 mb-3 list-none space-y-0.5 p-0",
				children: points.map((point) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: point }, point))
			}),
			children
		]
	});
}
function Questions() {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Section, {
		id: "questions",
		title: "Questions",
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
			className: "grid gap-x-8 gap-y-3.5 sm:grid-cols-2",
			children: [
				["Is it really free?", "Yes. yaklet is open source, and you can run it on your own Cloudflare account at no charge from us."],
				["Who can read our messages?", "Only people who belong to your workspace. Nobody gets in without an invitation to their email address."],
				["What does the hosted version cost?", `${HOSTED_PRICE} a month for your whole company, however many people you have.`],
				["Do we need passwords?", "No. Each person signs in with a 6-digit code sent to their email."],
				["Can we run it on our own account?", "Yes, that’s the point. Self-hosting takes two commands, and your messages live in your own Cloudflare account."],
				["What’s missing?", "yaklet is new. It has channels and direct messages, but no file sharing yet, and chat happens in the desktop app rather than the browser."]
			].map(([question, answer]) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Item, {
				title: question,
				children: answer
			}, question))
		})
	});
}
function Footer() {
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("footer", {
		className: "flex flex-wrap items-center justify-between gap-3 border-t border-line py-5 text-[13px] text-ink-soft",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", { children: "yaklet · open source team chat" }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
			className: "flex gap-5",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("a", {
					href: "#pricing",
					className: "text-blue no-underline hover:underline",
					children: "Pricing"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("a", {
					href: "#questions",
					className: "text-blue no-underline hover:underline",
					children: "Questions"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Link, {
					to: "/signin",
					className: "text-blue no-underline hover:underline",
					children: "Sign in"
				})
			]
		})]
	});
}
// src/routes/index.tsx?tsr-split=component
function Index() {
	const { me } = Route.useRouteContext();
	return me ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Home, { me }) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Landing, {});
}
function Home({ me }) {
	const mayCreate = Route.useLoaderData().can_create_workspace;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "space-y-3",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Greeting, { name: me.user.name }),
			me.invites.map((invite) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)(InviteCard, { invite }, invite.id)),
			me.workspaces.length > 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-[15px] font-semibold",
				children: "Your workspaces"
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("ul", {
				className: "mt-2.5 space-y-1.5",
				children: me.workspaces.map((workspace) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("li", { children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Link, {
					to: "/w/$workspaceId",
					params: { workspaceId: workspace.id },
					className: "flex items-center justify-between rounded-lg bg-blue-tint px-3 py-2 text-ink no-underline hover:bg-blue-wash",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "min-w-0 truncate font-semibold",
						children: workspace.name
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "shrink-0 pl-3 text-[13px] text-ink-soft",
						children: workspace.role === "owner" ? "You own this" : "Member"
					})]
				}) }, workspace.id))
			})] }),
			mayCreate && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(CreateWorkspace, { first: me.workspaces.length === 0 }),
			!mayCreate && me.workspaces.length === 0 && me.invites.length === 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
				className: "text-[15px] font-semibold",
				children: "Nothing here yet"
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "mt-0.5 text-sm text-ink-soft",
				children: [
					"Ask your workspace owner to invite ",
					me.user.email,
					"."
				]
			})] })
		]
	}) });
}
function Greeting({ name }) {
	const router = useRouter();
	const [editing, setEditing] = (0, import_react.useState)(false);
	const [draft, setDraft] = (0, import_react.useState)(name);
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function save(event) {
		event.preventDefault();
		setBusy(true);
		setProblem("");
		try {
			const result = await updateName({ data: { name: draft } });
			if (!result.ok) return setProblem(result.error);
			await router.invalidate();
			setEditing(false);
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	if (!editing) return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
		className: "flex flex-wrap items-baseline gap-x-3",
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("h1", {
			className: "min-w-0 text-[22px] font-bold break-words",
			children: [
				"Hi, ",
				name,
				"!"
			]
		}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
			variant: "quiet",
			onClick: () => {
				setDraft(name);
				setEditing(true);
			},
			children: "Change name"
		})]
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
		onSubmit: save,
		className: "flex flex-wrap items-end gap-2",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "min-w-48 flex-1",
				children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
					label: "Your name",
					name: "name",
					autoComplete: "name",
					maxLength: 32,
					required: true,
					autoFocus: true,
					value: draft,
					onChange: (event) => setDraft(event.target.value)
				})
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				type: "submit",
				busy,
				children: "Save"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				type: "button",
				variant: "quiet",
				onClick: () => setEditing(false),
				children: "Cancel"
			})
		]
	}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })] });
}
function InviteCard({ invite }) {
	const router = useRouter();
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function join() {
		setBusy(true);
		setProblem("");
		try {
			const result = await acceptInvite({ data: { inviteId: invite.id } });
			if (!result.ok) return setProblem(result.error);
			await router.invalidate();
			await router.navigate({
				to: "/w/$workspaceId",
				params: { workspaceId: result.value.id }
			});
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
		className: "bg-blue-wash",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("h2", {
				className: "text-[15px] font-semibold",
				children: [
					invite.invited_by,
					" invited you to ",
					invite.workspace_name
				]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Button, {
				className: "mt-3",
				busy,
				onClick: join,
				children: ["Join ", invite.workspace_name]
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
		]
	});
}
function CreateWorkspace({ first }) {
	const router = useRouter();
	const [name, setName] = (0, import_react.useState)("");
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function create(event) {
		event.preventDefault();
		setBusy(true);
		setProblem("");
		try {
			const result = await createWorkspace({ data: { name } });
			if (!result.ok) return setProblem(result.error);
			await router.invalidate();
			await router.navigate({
				to: "/w/$workspaceId",
				params: { workspaceId: result.value.id }
			});
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, { children: [
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
			className: "text-[15px] font-semibold",
			children: first ? "Start a workspace" : "Start another workspace"
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
			className: "mt-0.5 text-sm text-ink-soft",
			children: "A workspace is your team’s home. You can invite people next."
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
			onSubmit: create,
			className: "mt-3 flex flex-wrap items-end gap-2",
			children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
				className: "min-w-48 flex-1",
				children: /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
					label: "Workspace name",
					name: "workspace",
					placeholder: "Acme Bakery",
					maxLength: 32,
					required: true,
					value: name,
					onChange: (event) => setName(event.target.value)
				})
			}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				type: "submit",
				busy,
				children: "Create workspace"
			})]
		}),
		/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
	] });
}
export { Index as component };

//# sourceMappingURL=routes-DZFJgmDj.js.map