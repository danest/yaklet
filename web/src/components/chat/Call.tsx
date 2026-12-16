import { useEffect, useRef, useState } from "react";
import { Button, Problem } from "../ui";
import { team } from "#/lib/team";
async function gather(pc: RTCPeerConnection) {
  if (pc.iceGatheringState !== "complete")
    await new Promise<void>((resolve) => {
      const finish = () => {
        clearTimeout(timer);
        pc.removeEventListener("icegatheringstatechange", check);
        resolve();
      };
      const timer = setTimeout(finish, 6000);
      const check = () => {
        if (pc.iceGatheringState === "complete") finish();
      };
      pc.addEventListener("icegatheringstatechange", check);
    });
  return pc.localDescription?.sdp;
}
function stop(stream?: MediaStream) {
  stream?.getTracks().forEach((t) => t.stop());
}
export default function Call({
  workspace,
  channel,
  close,
}: {
  workspace: string;
  channel: string;
  close: () => void;
}) {
  const [status, say] = useState(""),
    [error, fail] = useState(""),
    [source, setSource] = useState<"camera" | "screen">(),
    [switching, setSwitching] = useState(false),
    [mediaError, setMediaError] = useState(""),
    [watching, watch] = useState(false),
    [muted, mute] = useState(false);
  const audio = useRef<HTMLAudioElement>(null),
    video = useRef<HTMLVideoElement>(null);
  const [id] = useState(() => crypto.randomUUID());
  const session = useRef<{
    mic?: MediaStream;
    outgoing?: MediaStream;
    sender?: RTCRtpSender;
    pc?: RTCPeerConnection;
    ended?: boolean;
    timer?: ReturnType<typeof setTimeout>;
    deadline?: ReturnType<typeof setTimeout>;
  }>({}).current;
  const signal = <T,>(action: string, sdp?: string) =>
    team<T>(workspace, "calls", { channel, id, action, sdp });
  function end() {
    session.ended = true;
    clearTimeout(session.timer);
    clearTimeout(session.deadline);
    stop(session.outgoing);
    stop(session.mic);
    session.pc?.close();
    if (session.mic) void signal("leave").catch(() => {});
  }
  useEffect(
    () => () => {
      if (session.mic) end();
      else session.ended = true;
    },
    [],
  );
  function failed(e: unknown) {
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
      const { offerer, ice } = await signal<{
        offerer: boolean;
        ice: RTCIceServer[];
      }>("join");
      if (session.ended) {
        void signal("leave").catch(() => {});
        return;
      }
      const pc = (session.pc = new RTCPeerConnection({ iceServers: ice }));
      pc.ontrack = ({ track }) => {
        const el = track.kind === "audio" ? audio.current : video.current;
        if (!el) return;
        el.srcObject = new MediaStream([track]);
        if (track.kind === "video") {
          // WebKit can unmute the negotiated track before a screen exists.
          // Only reveal the player once the peer sends a frame.
          track.onunmute = () => {
            if (video.current?.videoWidth) watch(true);
          };
          track.onmute = () => watch(false);
        }
      };
      pc.onconnectionstatechange = () => {
        if (session.ended) return;
        if (pc.connectionState === "failed")
          failed("Connection failed. Check the network or TURN configuration.");
        else if (pc.connectionState === "connected") {
          clearTimeout(session.deadline);
          say("Connected");
        } else if (pc.connectionState === "disconnected") say("Reconnecting…");
      };
      pc.addTrack(mic.getAudioTracks()[0], mic);
      let local: string | undefined;
      if (offerer) {
        session.sender = pc.addTransceiver("video", {
          direction: "sendrecv",
        }).sender;
        await pc.setLocalDescription(await pc.createOffer());
        local = await gather(pc);
      }
      say("Waiting for the other person to join this DM.");
      const sync = async () => {
        if (session.ended) return;
        try {
          const { sdp } = await signal<{ sdp?: string }>("sync", local);
          local = undefined;
          if (session.ended) return;
          if (sdp && !pc.remoteDescription) {
            say("Connecting…");
            // Start the deadline only once both participants are present.
            session.deadline = setTimeout(() => {
              if (pc.connectionState !== "connected")
                failed(
                  "Couldn’t connect. Ask your workspace admin to check the TURN relay.",
                );
            }, 30000);
            await pc.setRemoteDescription({
              type: offerer ? "answer" : "offer",
              sdp,
            });
            if (!offerer) {
              const video = pc
                .getTransceivers()
                .find((t) => t.receiver.track.kind === "video")!;
              video.direction = "sendrecv";
              session.sender = video.sender;
              await pc.setLocalDescription(await pc.createAnswer());
              local = await gather(pc);
            }
          }
          if (!session.ended)
            session.timer = setTimeout(
              sync,
              local ? 0 : pc.connectionState === "connected" ? 8000 : 1500,
            );
        } catch (e) {
          failed(e);
        }
      };
      void sync();
    } catch (e) {
      failed(e);
    }
  }
  async function toggle(kind: "camera" | "screen") {
    const sender = session.sender;
    if (!sender || switching || session.ended) return;
    setSwitching(true);
    setMediaError("");
    let stream: MediaStream | undefined;
    try {
      if (session.outgoing) {
        stop(session.outgoing);
        session.outgoing = undefined;
        setSource(undefined);
        await sender.replaceTrack(null);
        return;
      }
      stream =
        kind === "camera"
          ? await navigator.mediaDevices.getUserMedia({
              video: { facingMode: "user" },
              audio: false,
            })
          : await navigator.mediaDevices.getDisplayMedia({
              video: true,
              audio: false,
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
        session.outgoing = undefined;
        setSource(undefined);
        void sender.replaceTrack(null).catch(() => {});
      };
      setSource(kind);
    } catch {
      stop(stream);
      if (!session.ended)
        setMediaError(
          kind === "camera"
            ? "Camera unavailable. Check camera permissions. Audio is still connected."
            : "Screen sharing did not start. Audio is still connected.",
        );
    } finally {
      setSwitching(false);
    }
  }
  return (
    <section className="space-y-2 bg-ground px-4 py-3 text-[13px]">
      <div className="flex flex-wrap items-center gap-2">
        <strong>{source === "camera" ? "Video call" : "Voice call"}</strong>
        <span className="mr-auto text-ink-soft">
          {status ||
            "Both people join from this DM. Your microphone stays off until you join."}
        </span>
        {!status ? (
          <Button onClick={start}>Join call</Button>
        ) : (
          status === "Connected" && (
            <>
              <Button
                variant="plain"
                onClick={() => {
                  session.mic!.getAudioTracks()[0].enabled = muted;
                  mute(!muted);
                }}
              >
                {muted ? "Unmute" : "Mute"}
              </Button>
              {source !== "screen" && (
                <Button
                  variant="plain"
                  disabled={switching}
                  onClick={() => void toggle("camera")}
                >
                  {source === "camera" ? "Turn camera off" : "Turn camera on"}
                </Button>
              )}
              {source !== "camera" &&
                typeof navigator.mediaDevices?.getDisplayMedia ===
                  "function" && (
                  <Button
                    variant="plain"
                    disabled={switching}
                    onClick={() => void toggle("screen")}
                  >
                    {source === "screen" ? "Stop sharing" : "Share screen"}
                  </Button>
                )}
            </>
          )
        )}
        <Button
          variant="quiet"
          onClick={() => {
            end();
            close();
          }}
        >
          {!status || error ? "Close" : "Leave"}
        </Button>
      </div>
      {!status && (
        <p className="text-xs text-ink-soft">
          {typeof navigator.mediaDevices?.getDisplayMedia === "function"
            ? "Share your screen once connected."
            : "You can view shared screens here. Use a supported browser to share yours."}{" "}
          Leaving the conversation ends the call.
        </p>
      )}
      {error && <Problem>{error}</Problem>}
      {mediaError && !error && <Problem>{mediaError}</Problem>}
      <audio
        autoPlay
        controls={status === "Connected"}
        ref={audio}
        className="h-8 max-w-full"
      />
      <video
        ref={video}
        onPlaying={() => watch(true)}
        hidden={!watching || status !== "Connected"}
        className="max-h-[45dvh] w-full bg-black"
        playsInline
        autoPlay
        muted
        controls
      />
    </section>
  );
}
