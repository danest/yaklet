// Run a separate local test client. No transform is installed in dev or build.
import { createServer } from "vite";

// Explicit opt-in for disposable mobile clients on the local test server.
// Only synthetic sources can be started by the test controller.
const automated = process.env.YAKLET_PHONE_TEST === "1";
const key = process.env.YAKLET_TEST_RELAY;
const results = new Map();
const server = await createServer({
  server: { host: "localhost", port: 3001, strictPort: true },
  plugins: [
    {
      name: "yaklet-synthetic-media",
      enforce: "pre",
      configureServer(server) {
        if (automated)
          server.middlewares.use("/__test_stats", (req, res) => {
            const stats = new URL(req.url, "http://localhost").searchParams;
            if (!stats.has("os")) {
              if (req.method === "POST") {
                results.clear();
                return res.writeHead(204).end();
              }
              return res
                .writeHead(200, { "content-type": "application/json" })
                .end(JSON.stringify(Object.fromEntries(results)));
            }
            const os = stats.get("os");
            if (["ios", "android"].includes(os)) {
              const audio = Number(stats.get("audio")),
                frames = Number(stats.get("frames"));
              const last = results.get(os);
              const passed =
                stats.get("state") === "connected" &&
                stats.get("muted") === "true" &&
                stats.get("camera") === "true" &&
                audio > 10 &&
                frames > 5 &&
                last &&
                audio > last.audio &&
                frames > last.frames;
              results.set(os, { audio, frames, passed: !!passed });
            }
            console.log(
              "phone",
              ...["os", "state", "audio", "frames", "muted", "camera"].map(
                (k) =>
                  stats
                    .get(k)
                    ?.replace(/[^a-z0-9-]/gi, "")
                    .slice(0, 20),
              ),
            );
            res.writeHead(204).end();
          });
      },
      transform(source, id) {
        if (!/\/components\/chat\/(Call|Clip)\.tsx$/.test(id)) return;
        if (!source.includes("navigator.mediaDevices"))
          throw new Error("Media inputs changed, check the test adapter");
        if (automated && id.endsWith("Call.tsx")) {
          const conf = key
            ? JSON.stringify({
                iceTransportPolicy: "relay",
                iceServers: [
                  {
                    urls: "turn:127.0.0.1:34789?transport=tcp",
                    username: "local",
                    credential: key,
                  },
                ],
              })
            : "{iceServers:ice}";
          source =
            'import { exercise } from "../../../test/phone-media";\n' +
            source.replace(
              "new RTCPeerConnection({ iceServers: ice })",
              "exercise(new RTCPeerConnection(" + conf + "))",
            );
        }
        return (
          'import { testDevices } from "../../../test/media-inputs";\n' +
          source
            .replaceAll("navigator.mediaDevices", "testDevices")
            .replace("Join call", "Join test call")
            .replace("Camera &amp; mic", "Test camera")
        );
      },
    },
  ],
});
await server.listen();
server.printUrls();
