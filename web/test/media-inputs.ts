// Synthetic tracks for manual two-client tests. Only import in a test build.
// Neither camera, microphone nor the user's screen is opened.
function video() {
  const canvas = document.createElement("canvas");
  canvas.width = 640;
  canvas.height = 360;
  const ctx = canvas.getContext("2d")!;
  const stream = canvas.captureStream(12);
  const [track] = stream.getVideoTracks();
  let count = 0;
  const timer = setInterval(() => {
    if (track.readyState === "ended") return clearInterval(timer);
    ctx.fillStyle = "#1a1b26";
    ctx.fillRect(0, 0, 640, 360);
    ctx.fillStyle = "#7aa2f7";
    ctx.font = "bold 32px sans-serif";
    ctx.fillText("Yaklet  /  Test pattern", 48, 145);
    ctx.fillStyle = "#a9b1d6";
    ctx.font = "24px monospace";
    ctx.fillText("Frame " + count++, 48, 202);
    ctx.fillStyle = "#9ece6a";
    ctx.fillRect(48, 249, (544 * (count % 100)) / 100, 6);
  }, 80);
  return stream;
}
export const testDevices = {
  async getDisplayMedia(_options: DisplayMediaStreamOptions) {
    return video();
  },
  async getUserMedia(options: MediaStreamConstraints) {
    if (options.video && !options.audio) return video();
    const ctx = new AudioContext();
    const sink = ctx.createMediaStreamDestination();
    const tone = ctx.createOscillator();
    const gain = ctx.createGain();
    gain.gain.value = 0.00001;
    tone.connect(gain).connect(sink);
    tone.start();
    const stream = sink.stream;
    const [track] = stream.getAudioTracks();
    const timer = setInterval(() => {
      if (track.readyState === "ended") {
        clearInterval(timer);
        tone.stop();
        void ctx.close();
      }
    }, 250);
    if (options.video) stream.addTrack(video().getVideoTracks()[0]);
    return stream;
  },
};
