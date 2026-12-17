import { a as __toESM, n as require_react, t as require_jsx_runtime } from "./jsx-runtime-mVmSCmus.js";
import { $ as Button, it as Problem } from "./router-DfLuT44I.js";
import { Y as team } from "./w._workspaceId.index-Bznj-2bB.js";
// src/components/chat/Call.tsx
var import_react = /* @__PURE__ */ __toESM(require_react(), 1);
var import_jsx_runtime = require_jsx_runtime();
async function gather(pc) {
	if (pc.iceGatheringState !== "complete") await new Promise((resolve) => {
		const finish = () => {
			clearTimeout(timer);
			pc.removeEventListener("icegatheringstatechange", check);
			resolve();
		};
		const timer = setTimeout(finish, 6e3);
		const check = () => {
			if (pc.iceGatheringState === "complete") finish();
		};
		pc.addEventListener("icegatheringstatechange", check);
	});
	return pc.localDescription?.sdp;
}
function stop(stream) {
	stream?.getTracks().forEach((t) => t.stop());
}
function Call({ workspace, channel, close }) {
	const [status, say] = (0, import_react.useState)(""), [error, fail] = (0, import_react.useState)(""), [source, setSource] = (0, import_react.useState)(), [switching, setSwitching] = (0, import_react.useState)(false), [mediaError, setMediaError] = (0, import_react.useState)(""), [watching, watch] = (0, import_react.useState)(false), [muted, mute] = (0, import_react.useState)(false);
	const audio = (0, import_react.useRef)(null), video = (0, import_react.useRef)(null);
	const [id] = (0, import_react.useState)(() => crypto.randomUUID());
	const session = (0, import_react.useRef)({}).current;
	const signal = (action, sdp) => team(workspace, "calls", {
		channel,
		id,
		action,
		sdp
	});
	function end() {
		session.ended = true;
		clearTimeout(session.timer);
		clearTimeout(session.deadline);
		stop(session.outgoing);
		stop(session.mic);
		session.pc?.close();
		if (session.mic) signal("leave").catch(() => {});
	}
	(0, import_react.useEffect)(() => () => {
		if (session.mic) end();
		else session.ended = true;
	}, []);
	function failed(e) {
		if (!session.ended) {
			end();
			watch(false);
			fail(e instanceof Error ? e.message : String(e));
			say("Ended");
		}
	}
	async function start() {
		say("Connecting…");
		session.ended = false;
		try {
			const mic = await navigator.mediaDevices.getUserMedia({ audio: true });
			if (session.ended) {
				stop(mic);
				return;
			}
			session.mic = mic;
			const { offerer, ice } = await signal("join");
			if (session.ended) {
				signal("leave").catch(() => {});
				return;
			}
			const pc = session.pc = new RTCPeerConnection({ iceServers: ice });
			pc.ontrack = ({ track }) => {
				const el = track.kind === "audio" ? audio.current : video.current;
				if (!el) return;
				el.srcObject = new MediaStream([track]);
				if (track.kind === "video") {
					track.onunmute = () => {
						if (video.current?.videoWidth) watch(true);
					};
					track.onmute = () => watch(false);
				}
			};
			pc.onconnectionstatechange = () => {
				if (session.ended) return;
				if (pc.connectionState === "failed") failed("Connection failed. Check the network or TURN configuration.");
				else if (pc.connectionState === "connected") {
					clearTimeout(session.deadline);
					say("Connected");
				} else if (pc.connectionState === "disconnected") say("Reconnecting…");
			};
			pc.addTrack(mic.getAudioTracks()[0], mic);
			let local;
			if (offerer) {
				session.sender = pc.addTransceiver("video", { direction: "sendrecv" }).sender;
				await pc.setLocalDescription(await pc.createOffer());
				local = await gather(pc);
			}
			say("Waiting for the other person to join this DM.");
			const sync = async () => {
				if (session.ended) return;
				try {
					const { sdp } = await signal("sync", local);
					local = void 0;
					if (session.ended) return;
					if (sdp && !pc.remoteDescription) {
						say("Connecting…");
						session.deadline = setTimeout(() => {
							if (pc.connectionState !== "connected") failed("Couldn’t connect. Ask your workspace admin to check the TURN relay.");
						}, 3e4);
						await pc.setRemoteDescription({
							type: offerer ? "answer" : "offer",
							sdp
						});
						if (!offerer) {
							const video = pc.getTransceivers().find((t) => t.receiver.track.kind === "video");
							video.direction = "sendrecv";
							session.sender = video.sender;
							await pc.setLocalDescription(await pc.createAnswer());
							local = await gather(pc);
						}
					}
					if (!session.ended) session.timer = setTimeout(sync, local ? 0 : pc.connectionState === "connected" ? 8e3 : 1500);
				} catch (e) {
					failed(e);
				}
			};
			sync();
		} catch (e) {
			failed(e);
		}
	}
	async function toggle(kind) {
		const sender = session.sender;
		if (!sender || switching || session.ended) return;
		setSwitching(true);
		setMediaError("");
		let stream;
		try {
			if (session.outgoing) {
				stop(session.outgoing);
				session.outgoing = void 0;
				setSource(void 0);
				await sender.replaceTrack(null);
				return;
			}
			stream = kind === "camera" ? await navigator.mediaDevices.getUserMedia({
				video: { facingMode: "user" },
				audio: false
			}) : await navigator.mediaDevices.getDisplayMedia({
				video: true,
				audio: false
			});
			if (session.ended) {
				stop(stream);
				return;
			}
			const track = stream.getVideoTracks()[0];
			if (!track) throw Error("No video source");
			await sender.replaceTrack(track);
			if (session.ended || track.readyState === "ended") {
				stop(stream);
				return;
			}
			session.outgoing = stream;
			track.onended = () => {
				if (session.outgoing !== stream || session.ended) return;
				session.outgoing = void 0;
				setSource(void 0);
				sender.replaceTrack(null).catch(() => {});
			};
			setSource(kind);
		} catch {
			stop(stream);
			if (!session.ended) setMediaError(kind === "camera" ? "Camera unavailable. Check camera permissions. Audio is still connected." : "Screen sharing did not start. Audio is still connected.");
		} finally {
			setSwitching(false);
		}
	}
	return /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("section", {
		className: "space-y-2 bg-ground px-4 py-3 text-[13px]",
		children: [
			/* @__PURE__ */ (0, import_jsx_runtime.jsxs)("div", {
				className: "flex flex-wrap items-center gap-2",
				children: [
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("strong", { children: source === "camera" ? "Video call" : "Voice call" }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)("span", {
						className: "mr-auto text-ink-soft",
						children: status || "Both people join from this DM. Your microphone stays off until you join."
					}),
					!status ? /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						onClick: start,
						children: "Join call"
					}) : status === "Connected" && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)(import_jsx_runtime.Fragment, { children: [
						/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							variant: "plain",
							onClick: () => {
								session.mic.getAudioTracks()[0].enabled = muted;
								mute(!muted);
							},
							children: muted ? "Unmute" : "Mute"
						}),
						source !== "screen" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							variant: "plain",
							disabled: switching,
							onClick: () => void toggle("camera"),
							children: source === "camera" ? "Turn camera off" : "Turn camera on"
						}),
						source !== "camera" && typeof navigator.mediaDevices?.getDisplayMedia === "function" && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
							variant: "plain",
							disabled: switching,
							onClick: () => void toggle("screen"),
							children: source === "screen" ? "Stop sharing" : "Share screen"
						})
					] }),
					/* @__PURE__ */ (0, import_jsx_runtime.jsx)(Button, {
						variant: "quiet",
						onClick: () => {
							end();
							close();
						},
						children: !status || error ? "Close" : "Leave"
					})
				]
			}),
			!status && /* @__PURE__ */ (0, import_jsx_runtime.jsxs)("p", {
				className: "text-xs text-ink-soft",
				children: [
					typeof navigator.mediaDevices?.getDisplayMedia === "function" ? "Share your screen once connected." : "You can view shared screens here. Use a supported browser to share yours.",
					" ",
					"Leaving the conversation ends the call."
				]
			}),
			error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: error }),
			mediaError && !error && /* @__PURE__ */ (0, import_jsx_runtime.jsx)(Problem, { children: mediaError }),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("audio", {
				autoPlay: true,
				controls: status === "Connected",
				ref: audio,
				className: "h-8 max-w-full"
			}),
			/* @__PURE__ */ (0, import_jsx_runtime.jsx)("video", {
				ref: video,
				onPlaying: () => watch(true),
				hidden: !watching || status !== "Connected",
				className: "max-h-[45dvh] w-full bg-black",
				playsInline: true,
				autoPlay: true,
				muted: true,
				controls: true
			})
		]
	});
}
export { Call as default };

//# sourceMappingURL=Call-_GvsWCjx.js.map