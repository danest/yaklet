// Run a separate local test client. No transform is installed in dev or build.
import { createServer } from "vite";

const server = await createServer({
  server: { host: "localhost", port: 3001, strictPort: true },
  plugins: [
    {
      name: "yaklet-synthetic-media",
      enforce: "pre",
      transform(source, id) {
        if (!/\/components\/chat\/(Call|Clip)\.tsx$/.test(id)) return;
        if (!source.includes("navigator.mediaDevices"))
          throw new Error("Media inputs changed, check the test adapter");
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
