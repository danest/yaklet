import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { C as untilNote, F as loadImage, G as tidyStatusText, M as statusOf, V as runtimeName, W as tidyBio, a as LinkButton, b as roleName, c as PersonPicture, d as SectionTitle, g as endOfWeek, h as endOfDay, i as Icon, l as Pill, n as EmojiPicker, p as capitalized, q as visible, s as PaneFrame, u as PrimaryButton, v as guestLabel, x as statusLine } from "./w._workspaceId.index-Bznj-2bB.js";
import { H as updateName, N as setEmailMissed, _ as getServerInfo, g as getMe } from "./router-DfLuT44I.js";
// src/components/chat/Profile.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
/** What an agent is: its kind, and the model it uses. */
function agentKind(agent) {
	return agent.model ? `${runtimeName(agent.runtime)} · ${agent.model}` : runtimeName(agent.runtime);
}
function ProfileCard({ chat, state, userId, workspaceName, close, message, editProfile }) {
	const person = state.people[userId];
	const you = userId === state.me;
	const online = state.online.has(userId);
	const name = person?.name ?? "Someone";
	const agent = person?.agent;
	const mine = !!agent && agent.owner_id === state.me;
	const status = statusOf(state, userId);
	const card = (0, import_react.useRef)(null);
	const closing = (0, import_react.useRef)(close);
	closing.current = close;
	(0, import_react.useEffect)(() => {
		const key = (event) => {
			if (event.key !== "Escape") return;
			event.preventDefault();
			event.stopPropagation();
			closing.current();
		};
		document.addEventListener("keydown", key, true);
		card.current?.focus();
		return () => document.removeEventListener("keydown", key, true);
	}, []);
	const presence = agent ? online ? `${agentKind(agent)} · running on ${state.people[agent.owner_id]?.name ?? "someone"}'s computer` : `${agentKind(agent)} · not running` : online ? you ? "Online · you" : "Online now" : you ? "Offline · you" : "Offline";
	return /* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
		className: "fade-in fixed inset-0 z-40 flex items-start justify-center overflow-y-auto overscroll-contain bg-[#0b1a33]/30 p-4 pt-[10vh]",
		onPointerDown: (event) => {
			const backdrop = event.currentTarget;
			if (event.clientX - backdrop.getBoundingClientRect().left < backdrop.clientWidth) close();
		},
		children: /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
			ref: card,
			tabIndex: -1,
			role: "dialog",
			"aria-label": name,
			onPointerDown: (event) => event.stopPropagation(),
			className: "floating appear flex w-full max-w-sm flex-col items-center gap-3 rounded-2xl bg-paper p-6 text-center",
			style: { outline: "none" },
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PersonPicture, {
					person,
					workspaceId: chat.workspaceId,
					size: 120
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex flex-col items-center gap-1",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("h2", {
							dir: "auto",
							className: "text-[20px] font-bold break-words",
							children: name
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
							className: "flex flex-wrap justify-center gap-1",
							children: [
								person?.role && person.role !== "member" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Pill, {
									tone: "blue",
									children: roleName(person.role)
								}),
								person?.guest && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Pill, {
									tone: "amber",
									children: guestLabel(person.guest)
								}),
								person?.external && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(Pill, {
									tone: "blue",
									children: ["From ", person.external]
								})
							]
						}),
						person?.external ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
							className: "text-[14px] text-ink-soft",
							"data-external": true,
							children: [
								"In ",
								person.external,
								"'s own workspace, met in a channel shared with ",
								workspaceName,
								"."
							]
						}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
							className: "flex items-center gap-1.5 text-[14px] text-ink-soft",
							children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", { className: `inline-block size-2 rounded-full ${online ? "bg-[#2e8540]" : "border border-field"}` }), presence]
						}),
						status && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
							dir: "auto",
							className: "pt-1 text-[14px] break-words",
							children: statusLine(status)
						})
					]
				}),
				agent ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-[14px] text-ink-soft",
					children: mine ? "An AI assistant of yours. It works while yaklet is open on the computer that runs it." : `An AI assistant of ${state.people[agent.owner_id]?.name ?? "someone"}'s. It works while yaklet is open on their computer.`
				}) : person?.bio ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					dir: "auto",
					className: "w-full text-[14px] break-words whitespace-pre-wrap",
					children: person.bio
				}) : /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "text-[14px] text-ink-soft",
					children: you ? "You haven't written anything about yourself yet." : "Nothing written here yet."
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
					className: "pt-1",
					children: person?.removed ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
						className: "text-ink-soft",
						children: [
							"No longer in ",
							workspaceName,
							"."
						]
					}) : person?.external ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
						className: "text-ink-soft",
						children: [
							"There's no direct message with ",
							name,
							": they're in another organization."
						]
					}) : agent && !mine ? /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
						className: "text-ink-soft",
						children: [
							"Only ",
							state.people[agent.owner_id]?.name ?? "its owner",
							" can message ",
							name,
							" for now."
						]
					}) : you ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(PrimaryButton, {
						onClick: editProfile,
						children: "Edit profile"
					}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(PrimaryButton, {
						onClick: () => message(userId),
						children: ["Message ", name]
					})
				})
			]
		})
	});
}
var STATUS_PRESETS = [
	[
		"📅",
		"In a meeting",
		"hour"
	],
	[
		"🚌",
		"Commuting",
		"hour"
	],
	[
		"🤒",
		"Out sick",
		"today"
	],
	[
		"🌴",
		"On vacation",
		"never"
	],
	[
		"🏠",
		"Working remotely",
		"today"
	]
];
var CLEAR_LABELS = {
	never: "Don't clear",
	hour: "1 hour",
	"four-hours": "4 hours",
	today: "Today",
	week: "This week"
};
function clearUntil(clear) {
	const now = Date.now();
	switch (clear.kind) {
		case "as-set": return clear.until;
		case "never": return;
		case "hour": return now + 36e5;
		case "four-hours": return now + 144e5;
		case "today": return endOfDay();
		case "week": return endOfWeek();
	}
}
/** The middle square of an image, at most 512 pixels a side: a PNG if any
* of it is see-through, else a JPEG, as the app makes pictures. */
async function squarePicture(file) {
	const image = await loadImage(file);
	if (!image) throw new Error(`${file.name} isn't an image this browser can read.`);
	const bitmap = {
		width: image.naturalWidth,
		height: image.naturalHeight
	};
	const side = Math.min(bitmap.width, bitmap.height);
	const out = Math.min(side, 512);
	const canvas = document.createElement("canvas");
	canvas.width = out;
	canvas.height = out;
	const context = canvas.getContext("2d");
	if (!context) throw new Error("Pictures can't be made in this browser.");
	context.imageSmoothingQuality = "high";
	context.drawImage(image, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, out, out);
	const pixels = context.getImageData(0, 0, out, out).data;
	let seeThrough = false;
	for (let i = 3; i < pixels.length; i += 4) if (pixels[i] < 255) {
		seeThrough = true;
		break;
	}
	const blob = await new Promise((done) => canvas.toBlob(done, seeThrough ? "image/png" : "image/jpeg", .88));
	if (!blob) throw new Error("That picture couldn't be made.");
	return {
		blob,
		side: out
	};
}
/** Your profile: your picture, name, what you've written about yourself,
* your status, and whether you're emailed about what you miss. */
function ProfilePane({ chat, state, workspaceName, back }) {
	const me = state.me ?? "";
	const person = state.people[me];
	const current = statusOf(state, me);
	const [name, setName] = (0, import_react.useState)(person?.name ?? "");
	const [bio, setBio] = (0, import_react.useState)(person?.bio ?? "");
	const [emoji, setEmoji] = (0, import_react.useState)(current?.emoji ?? "");
	const [text, setText] = (0, import_react.useState)(current?.text ?? "");
	const [clear, setClear] = (0, import_react.useState)(current?.until_ms !== void 0 ? {
		kind: "as-set",
		until: current.until_ms
	} : { kind: "never" });
	const [emailMissed, setEmail] = (0, import_react.useState)();
	const [picking, setPicking] = (0, import_react.useState)(false);
	const [pictureBusy, setPictureBusy] = (0, import_react.useState)(false);
	const [busy, setBusy] = (0, import_react.useState)(false);
	const [problem, setProblem] = (0, import_react.useState)("");
	const emojiButton = (0, import_react.useRef)(null);
	const file = (0, import_react.useRef)(null);
	const statusBox = (0, import_react.useRef)(null);
	const setUntil = clear.kind === "as-set" ? clear.until : current?.until_ms;
	(0, import_react.useEffect)(() => {
		let live = true;
		Promise.all([getMe(), getServerInfo()]).then(([me, info]) => live && me && info.sends_email && setEmail(me.email_missed ?? true)).catch(() => {});
		return () => {
			live = false;
		};
	}, []);
	async function choosePicture(chosen) {
		setPictureBusy(true);
		setProblem("");
		try {
			const { blob, side } = await squarePicture(chosen);
			await chat.setPicture(blob, side, side);
		} catch (error) {
			setProblem(error.message);
		} finally {
			setPictureBusy(false);
		}
	}
	async function removePicture() {
		setPictureBusy(true);
		setProblem("");
		try {
			await chat.removePicture();
		} catch (error) {
			setProblem(error.message);
		} finally {
			setPictureBusy(false);
		}
	}
	async function changeEmail(on) {
		setProblem("");
		const result = await setEmailMissed({ data: { on } }).catch(() => void 0);
		if (result?.ok) setEmail(on);
		else setProblem(result && !result.ok ? result.error : "That didn't save. Try again.");
	}
	async function save(event) {
		event.preventDefault();
		const tidiedName = visible(name).trim();
		const tidiedBio = tidyBio(bio);
		const words = tidyStatusText(text);
		const problem = !tidiedName ? "Enter your name." : [...tidiedName].length > 32 ? `A name can be up to 32 characters.` : tidiedBio === void 0 ? `A bio can be up to 500 characters.` : [...words].length > 100 ? `A status can be up to 100 characters.` : "";
		if (problem) return setProblem(problem);
		let status = null;
		if (emoji.trim() || words) {
			const until = clearUntil(clear);
			status = until !== void 0 && until <= Date.now() ? null : {
				emoji: emoji.trim() || "💬",
				text: words,
				until_ms: until
			};
		}
		const sameStatus = status === null && !current || !!status && !!current && status.emoji === current.emoji && status.text === (current.text ?? "") && status.until_ms === current.until_ms;
		const rename = tidiedName !== person?.name ? tidiedName : void 0;
		const newBio = tidiedBio !== (person?.bio ?? "") ? tidiedBio : void 0;
		if (sameStatus && rename === void 0 && newBio === void 0) return back();
		setBusy(true);
		setProblem("");
		try {
			if (!sameStatus) await chat.setStatus(status);
			if (rename !== void 0) {
				const renamed = await updateName({ data: { name: rename } });
				if (!renamed.ok) throw new Error(renamed.error);
			}
			if (newBio !== void 0) await chat.setBio(newBio);
			back();
		} catch (error) {
			setProblem(error.message);
		} finally {
			setBusy(false);
		}
	}
	const choices = [
		...setUntil !== void 0 && clear.kind === "as-set" ? [clear] : [],
		{ kind: "never" },
		{ kind: "hour" },
		{ kind: "four-hours" },
		{ kind: "today" },
		{ kind: "week" }
	];
	const bioCount = [...tidyBio(bio) ?? bio].length;
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(PaneFrame, {
		title: "Your profile",
		back,
		children: [/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("form", {
			onSubmit: save,
			className: "space-y-1.5",
			children: [
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex items-center gap-4 pb-3",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(PersonPicture, {
						person,
						workspaceId: chat.workspaceId,
						size: 72
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
						className: "flex flex-col gap-1",
						children: [
							pictureBusy ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "text-[14px] text-ink-soft",
								children: "Sending your picture…"
							}) : /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
								className: "flex gap-4",
								children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
									onClick: () => file.current?.click(),
									children: "Choose a picture…"
								}), person?.picture && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(LinkButton, {
									danger: true,
									onClick: () => void removePicture(),
									children: "Remove picture"
								})]
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "text-[12px] text-ink-soft",
								children: "A photo or a logo: its middle square is used."
							}),
							/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
								ref: file,
								type: "file",
								accept: "image/*",
								hidden: true,
								onChange: (event) => {
									const chosen = event.target.files?.[0];
									event.target.value = "";
									if (chosen) choosePicture(chosen);
								}
							})
						]
					})]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
					className: "block",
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
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "mt-1 block text-[12px] text-ink-soft",
							children: "Your name in every workspace you're in."
						})
					]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
					className: "block pt-2",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "mb-1 block text-[13px] font-semibold",
							children: "About you"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("textarea", {
							value: bio,
							onChange: (event) => setBio(event.target.value),
							rows: 4,
							className: "w-full resize-y rounded-lg border border-field bg-paper px-3 py-2 text-base"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", {
							className: `mt-1 block text-[12px] ${bioCount > 500 ? "text-coral" : "text-ink-soft"}`,
							children: [
								"Shown to everyone in ",
								workspaceName,
								". ",
								bioCount,
								" of ",
								500,
								" characters."
							]
						})
					]
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "pt-2",
					children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
							className: "mb-1 block text-[13px] font-semibold",
							children: "Status"
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
							className: "flex items-center gap-2",
							children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
								ref: emojiButton,
								type: "button",
								title: "Choose an emoji",
								"aria-label": "Choose an emoji",
								onClick: () => setPicking(!picking),
								className: "flex size-10 shrink-0 cursor-pointer items-center justify-center rounded-lg border border-field text-[20px] text-ink-soft hover:bg-blue-tint",
								children: emoji || /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Icon, {
									name: "smile",
									size: 18
								})
							}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
								ref: statusBox,
								value: text,
								onChange: (event) => setText(event.target.value),
								placeholder: "What are you up to?",
								className: "min-h-10 min-w-0 flex-1 rounded-lg border border-field bg-paper px-3 text-base"
							})]
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)("div", {
							className: "mt-2 flex flex-wrap gap-1.5",
							children: STATUS_PRESETS.map(([presetEmoji, presetText, presetClear]) => /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("button", {
								type: "button",
								onClick: () => {
									setEmoji(presetEmoji);
									setText(presetText);
									setClear({ kind: presetClear });
									statusBox.current?.focus();
								},
								className: "cursor-pointer rounded-full border border-line px-2.5 py-1 text-[13px] hover:bg-blue-tint",
								children: [
									presetEmoji,
									" ",
									presetText
								]
							}, presetText))
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
							className: "mt-3 flex items-center gap-2 text-[14px]",
							children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
								className: "text-[13px] font-semibold",
								children: "Clear after"
							}), /* @__PURE__ */ (0, import_jsx_runtime.jsx)("select", {
								value: clear.kind,
								onChange: (event) => {
									const kind = event.target.value;
									setClear(kind === "as-set" && setUntil !== void 0 ? {
										kind,
										until: setUntil
									} : { kind });
								},
								className: "min-h-9 rounded-lg border border-field bg-paper px-2 text-[14px]",
								children: choices.map((choice) => /* @__PURE__ */ (0, import_jsx_runtime.jsx)("option", {
									value: choice.kind,
									children: choice.kind === "as-set" ? capitalized(untilNote(choice.until) ?? "As set") : CLEAR_LABELS[choice.kind]
								}, choice.kind))
							})]
						}),
						/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
							className: "mt-1 flex flex-wrap items-center gap-x-4 text-[12px] text-ink-soft",
							children: [
								"Shown beside your name in ",
								workspaceName,
								".",
								(emoji || text) && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("button", {
									type: "button",
									className: "cursor-pointer font-semibold text-blue hover:underline",
									onClick: () => {
										setEmoji("");
										setText("");
										setClear({ kind: "never" });
									},
									children: "Clear status"
								})
							]
						})
					]
				}),
				emailMissed !== void 0 && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)(SectionTitle, { children: "Email" }), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("label", {
					className: "flex cursor-pointer items-start gap-2 text-[14px]",
					children: [/* @__PURE__ */ (0, import_jsx_runtime.jsx)("input", {
						type: "checkbox",
						className: "mt-1",
						checked: emailMissed,
						onChange: (event) => void changeEmail(event.target.checked)
					}), /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("span", { children: ["Email me about what I miss", /* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "block text-[12px] text-ink-soft",
						children: "Direct messages and mentions by name still unread 10 minutes later, while yaklet isn't open here. At most one email an hour."
					})] })]
				})] }),
				problem && /* @__PURE__ */ (0, import_jsx_runtime.jsx)("p", {
					className: "pt-2 text-[14px] text-coral",
					children: problem
				}),
				/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
					className: "flex items-center gap-4 pt-4",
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
		}), picking && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(EmojiPicker, {
			anchor: emojiButton.current,
			onPick: (glyph) => {
				setEmoji(glyph);
				setPicking(false);
				statusBox.current?.focus();
			},
			onClose: () => setPicking(false)
		})]
	});
}
export { ProfileCard, ProfilePane };

//# sourceMappingURL=Profile-xi3LTcGv.js.map