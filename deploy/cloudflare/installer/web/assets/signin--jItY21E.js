import { $ as Button, I as setUpServer, O as requestCode, Q as forgetDrafts, R as signInWithLink, S as peekSignInLink, W as verifyCode, Y as safeReturn, Z as forgetChats, c as Route, et as Card, it as Problem, nt as Field, rt as Page, z as signOut } from "./router-D89dcdth.js";
import { n as useRouter } from "./useSelector-mKQTJP4N.js";
import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { t as SOMETHING_WRONG } from "./messages-BH9_xdOK.js";
// src/routes/signin.tsx?tsr-split=component
/** A sign-in link's or setup link's token: plain, so a made-up link can't
* put other words on the page or in a request. */
var import_react = /* @__PURE__ */ __toESM(require_react());
var import_jsx_runtime = require_jsx_runtime();
function SignIn() {
	const { me } = Route.useRouteContext();
	const { email: invited, link, setup: inAddress } = Route.useSearch();
	const [setup] = (0, import_react.useState)(inAddress);
	if (me && (link || setup)) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(SignOutFirst, { current: me.user.email });
	if (me && invited) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(SignOutFirst, {
		invited,
		current: me.user.email
	});
	if (link) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(OpenLink, { token: link });
	if (setup) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(SetUp, { token: setup });
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(SignInForm, { invited });
}
/** A sign-in link opened: says whose account it is, and signs in only
* when asked, so a link sent to trick someone into another's account, or
* opened by a mail scanner, does nothing. */
function OpenLink({ token }) {
	const router = useRouter();
	const [email, setEmail] = (0, import_react.useState)("");
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	const asked = (0, import_react.useRef)(false);
	(0, import_react.useEffect)(() => {
		if (asked.current) return;
		asked.current = true;
		(async () => {
			try {
				const result = await peekSignInLink({ data: { link: token } });
				if (!result.ok) return setProblem(result.error);
				setEmail(result.value.email);
			} catch {
				setProblem(SOMETHING_WRONG);
			}
		})();
	}, [token]);
	async function signIn() {
		setBusy(true);
		setProblem("");
		try {
			const result = await signInWithLink({ data: { link: token } });
			if (!result.ok) return setProblem(result.error);
			const destination = safeReturn(new URL(location.href).searchParams.get("returnTo"));
			if (destination !== "/") location.replace(destination);
			else await router.navigate({ to: "/" });
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, {
		centered: true,
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
			className: "mx-auto max-w-sm",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
					className: "text-[22px] font-bold",
					children: problem ? "That link didn’t work" : "Sign in with a link"
				}),
				email && !problem && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
					className: "mt-1 text-sm text-ink-soft",
					"data-link-for": true,
					children: [
						"This link signs you in as ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", {
							className: "text-ink",
							children: email
						}),
						". Use it only if that’s you."
					]
				}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Button, {
					busy,
					className: "mt-4 w-full",
					onClick: () => void signIn(),
					children: ["Sign in as ", email]
				})] }),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem }),
				problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(PasteLink, {})
			]
		})
	});
}
/** The server's setup link: its first owner signs in, as an address of
* theirs, to make its workspace. */
function SetUp({ token: fromLink }) {
	const [token, setToken] = (0, import_react.useState)(fromLink ?? "");
	const router = useRouter();
	const [email, setEmail] = (0, import_react.useState)("");
	(0, import_react.useEffect)(() => {
		if (fromLink) router.navigate({
			to: "/signin",
			search: {},
			replace: true
		});
	}, [router, fromLink]);
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function start(event) {
		event.preventDefault();
		setBusy(true);
		setProblem("");
		try {
			const result = await setUpServer({ data: {
				token,
				email
			} });
			if (!result.ok) return setProblem(result.error);
			const destination = safeReturn(new URL(location.href).searchParams.get("returnTo"));
			if (destination !== "/") location.replace(destination);
			else await router.navigate({ to: "/" });
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, {
		centered: true,
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
			className: "mx-auto max-w-sm",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
					className: "text-[22px] font-bold",
					children: "Set up Yaklet"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "mt-1 text-sm text-ink-soft",
					"data-setup-note": true,
					children: "Create your owner account. Your email is used for sign-in. No email will be sent."
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
					onSubmit: start,
					className: "mt-4 space-y-3",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
							label: "Your email address",
							type: "email",
							name: "email",
							autoComplete: "email",
							placeholder: "you@company.com",
							required: true,
							autoFocus: true,
							value: email,
							onChange: (event) => setEmail(event.target.value)
						}),
						!fromLink && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
							label: "Setup token from Cloudflare",
							type: "password",
							name: "setup-token",
							autoComplete: "off",
							placeholder: "SETUP_TOKEN",
							required: true,
							minLength: 16,
							value: token,
							onChange: (event) => setToken(event.target.value)
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							type: "submit",
							busy,
							className: "w-full",
							children: "Continue"
						})
					]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
			]
		})
	});
}
/** Signs in with a sign-in link pasted here. */
function PasteLink({ autoFocus = false }) {
	const router = useRouter();
	const [link, setLink] = (0, import_react.useState)("");
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function use(event) {
		event.preventDefault();
		setBusy(true);
		setProblem("");
		try {
			const result = await signInWithLink({ data: { link } });
			if (!result.ok) return setProblem(result.error);
			const destination = safeReturn(new URL(location.href).searchParams.get("returnTo"));
			if (destination !== "/") location.replace(destination);
			else await router.navigate({ to: "/" });
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
		onSubmit: use,
		className: "mt-4 space-y-3",
		"data-paste-link": true,
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
				label: "Sign-in link",
				name: "link",
				autoComplete: "off",
				placeholder: "https://…/signin?link=…",
				required: true,
				autoFocus,
				value: link,
				onChange: (event) => setLink(event.target.value)
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
				type: "submit",
				busy,
				className: "w-full",
				children: "Sign in with the link"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
		]
	});
}
function SignOutFirst({ invited, current }) {
	const router = useRouter();
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function leave() {
		setBusy(true);
		setProblem("");
		try {
			await signOut();
			forgetDrafts();
			forgetChats();
			await router.invalidate();
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, {
		centered: true,
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
			className: "mx-auto max-w-sm",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-[15px]",
					children: invited ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
						"This invitation is for ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: invited }),
						", but you’re signed in as ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: current }),
						". Sign out to continue."
					] }) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
						"You’re signed in as ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: current }),
						". To sign in with this link, sign out first."
					] })
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					busy,
					onClick: leave,
					className: "mt-4 w-full",
					children: "Sign out"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem })
			]
		})
	});
}
function SignInForm({ invited }) {
	const info = Route.useLoaderData();
	const router = useRouter();
	const [email, setEmail] = (0, import_react.useState)(invited ?? "");
	const [code, setCode] = (0, import_react.useState)("");
	const [codeSent, setCodeSent] = (0, import_react.useState)(false);
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	async function sendCode(event) {
		event.preventDefault();
		setBusy(true);
		setProblem("");
		try {
			const result = await requestCode({ data: { email } });
			if (result.ok) setCodeSent(true);
			else setProblem(result.error);
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	async function checkCode(event) {
		event.preventDefault();
		setBusy(true);
		setProblem("");
		try {
			const result = await verifyCode({ data: {
				email,
				code
			} });
			if (!result.ok) return setProblem(result.error);
			const destination = safeReturn(new URL(location.href).searchParams.get("returnTo"));
			if (destination !== "/") location.replace(destination);
			else await router.navigate({ to: "/" });
		} catch {
			setProblem(SOMETHING_WRONG);
		} finally {
			setBusy(false);
		}
	}
	if (!info.sends_email) {
		if (info.setup) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(SetUp, {});
		const unset = info.can_create_workspace && !info.hosted;
		return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, {
			centered: true,
			children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
				className: "mx-auto max-w-sm",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
						className: "text-[22px] font-bold",
						children: "Welcome to yaklet"
					}),
					unset ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
						className: "mt-1 text-sm text-ink-soft",
						"data-setup-note": true,
						children: [
							"This server doesn’t send email, so it’s set up with a setup link. Whoever runs it sets a SETUP_TOKEN secret, then opens this page’s address with ",
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("code", {
								className: "text-ink",
								children: "?setup="
							}),
							" and the token after it."
						]
					}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
						className: "mt-1 text-sm text-ink-soft",
						children: "This server doesn’t send email. Ask an owner or admin of your workspace for a sign-in link, and open it, or paste it here."
					}),
					!unset && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(PasteLink, { autoFocus: true })
				]
			})
		});
	}
	if (!codeSent) return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, {
		centered: true,
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
			className: "mx-auto max-w-sm",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
					className: "text-[22px] font-bold",
					children: "Welcome to yaklet"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "mt-1 text-sm text-ink-soft",
					children: "We’ll send you a 6-digit code to sign in. New here? The same code creates your account."
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
					onSubmit: sendCode,
					className: "mt-4 space-y-3",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
						label: "Email address",
						type: "email",
						name: "email",
						autoComplete: "email",
						placeholder: "you@company.com",
						required: true,
						autoFocus: true,
						value: email,
						onChange: (event) => setEmail(event.target.value)
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						type: "submit",
						busy,
						className: "w-full",
						children: "Send me a code"
					})]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem }),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("details", {
					className: "mt-4 text-sm",
					"data-have-link": true,
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("summary", {
						className: "cursor-pointer text-blue",
						children: "Have a sign-in link?"
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(PasteLink, {})]
				})
			]
		})
	});
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Page, {
		centered: true,
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Card, {
			className: "mx-auto max-w-sm",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h1", {
					className: "text-[22px] font-bold",
					children: "Check your inbox"
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
					className: "mt-1 text-sm text-ink-soft",
					children: [
						"If ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", {
							className: "text-ink",
							children: email
						}),
						" can sign in here, a 6-digit code is on its way. It works for 10 minutes."
					]
				}),
				info.dev_inbox && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
					className: "mt-3 rounded-lg bg-blue-wash px-3 py-2 text-sm",
					children: [
						"This is a development server, so the email went to",
						" ",
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("a", {
							href: info.dev_inbox,
							target: "_blank",
							rel: "noreferrer",
							className: "font-semibold text-blue underline",
							children: "its inbox"
						}),
						" ",
						"instead."
					]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
					onSubmit: checkCode,
					className: "mt-4 space-y-3",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Field, {
						label: "6-digit code",
						name: "code",
						inputMode: "numeric",
						autoComplete: "one-time-code",
						pattern: "[0-9]{6}",
						maxLength: 6,
						placeholder: "••••••",
						required: true,
						autoFocus: true,
						className: "text-center text-2xl tracking-[0.4em]",
						value: code,
						onChange: (event) => setCode(event.target.value.replace(/\D/g, ""))
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						type: "submit",
						busy,
						className: "w-full",
						children: "Sign in"
					})]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: problem }),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
					variant: "quiet",
					className: "mt-3",
					onClick: () => {
						setCodeSent(false);
						setCode("");
						setProblem("");
					},
					children: "Use a different email"
				})
			]
		})
	});
}
export { SignIn as component };

//# sourceMappingURL=signin--jItY21E.js.map