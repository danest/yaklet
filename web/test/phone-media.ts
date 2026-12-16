// Loaded only by the opt-in Vite test client. No production input or call control.
const mobile =
  typeof window !== "undefined" &&
  navigator.userAgent.includes("YakletMobile/1") &&
  location.hostname === "localhost";
const button = (label: string) =>
  Array.from(document.querySelectorAll("button")).find(
    (b) => b.textContent?.trim() === label,
  );
if (mobile) {
  const start = setInterval(() => {
    const join = button("Join test call");
    if (join) {
      clearInterval(start);
      join.click();
    }
  }, 400);
  setTimeout(() => clearInterval(start), 45000);
}
export function exercise(pc: RTCPeerConnection) {
  if (!mobile) return pc;
  const os = navigator.userAgent.includes("Android") ? "android" : "ios";
  let ticks = 0,
    muted = false,
    camera = false;
  const timer = setInterval(async () => {
    if (pc.connectionState === "closed") {
      clearInterval(timer);
      return;
    }
    if (pc.connectionState === "connected") {
      ticks++;
      if (ticks === 1) button("Mute")?.click();
      if (ticks === 2) {
        muted =
          !!button("Unmute") &&
          pc
            .getSenders()
            .some((s) => s.track?.kind === "audio" && !s.track.enabled);
        button("Unmute")?.click();
      }
      if (ticks === 3) button("Turn camera on")?.click();
      if (ticks >= 4) camera = !!button("Turn camera off");
    }
    let audio = 0,
      frames = 0;
    (await pc.getStats()).forEach((r) => {
      if (r.type === "inbound-rtp") {
        if ((r.kind ?? r.mediaType) === "audio")
          audio += r.packetsReceived || 0;
        if ((r.kind ?? r.mediaType) === "video") frames += r.framesDecoded || 0;
      }
    });
    const p = new URLSearchParams({
      os,
      state: pc.connectionState,
      audio: String(audio),
      frames: String(frames),
      muted: String(muted),
      camera: String(camera),
    });
    void fetch("/__test_stats?" + p, { credentials: "omit" }).catch(() => {});
  }, 1200);
  return pc;
}
