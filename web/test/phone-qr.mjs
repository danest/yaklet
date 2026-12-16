// Feed the same QR image through both phone decoders on disposable local devices.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { QRCodeSVG } from "qrcode.react";
import sharp from "sharp";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, rmSync, renameSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import assert from "node:assert/strict";

const [ios, android] = process.argv.slice(2);
assert.match(ios, /^[a-f\d-]{36}$/i);
assert.match(android, /^emulator-\d+$/);
const svg = renderToStaticMarkup(
  createElement(QRCodeSVG, {
    value: "http://localhost:3000",
    size: 400,
    marginSize: 4,
    level: "M",
  }),
);
const image = await sharp(Buffer.from(svg)).png().toBuffer();
const args = ["get_app_container", ios, "chat.yaklet.Yaklet.debug", "data"];
const root =
  (process.env.SIMCTL
    ? execFileSync(process.env.SIMCTL, args)
    : execFileSync("xcrun", ["simctl", ...args])
  )
    .toString()
    .trim() + "/Documents/";
writeFileSync(root + "qr.png", image);
rmSync(root + "result.json", { force: true });
writeFileSync(root + "command.tmp", JSON.stringify({ op: "qr" }));
renameSync(root + "command.tmp", root + "request.json");
let result;
for (let i = 0; i < 100; i++) {
  await sleep(200);
  try {
    result = JSON.parse(readFileSync(root + "result.json", "utf8"));
    break;
  } catch {}
}
assert(
  result?.ok,
  "Start the iOS simulator test build with the local web service running",
);
console.log("iOS QR decoding, rejection checks and discovery passed");
const pkg = "chat.yaklet.mobile.debug";
const adb = (args, input) =>
  execFileSync("adb", ["-s", android, "shell", ...args], {
    input,
    timeout: 90000,
    encoding: "utf8",
  });
adb(
  ["run-as", pkg, "sh", "-c", "'mkdir -p files && cat > files/qr.png'"],
  image,
);
const report = adb([
  "am",
  "instrument",
  "-w",
  "-r",
  "-e",
  "class",
  "chat.yaklet.mobile.ConversationTest#connectServer",
  "-e",
  "qr",
  "true",
  pkg + ".test/androidx.test.runner.AndroidJUnitRunner",
]);
assert.match(report, /OK \(1 test\)/, report);
assert(
  !report.includes("INSTRUMENTATION_STATUS_CODE: -4"),
  "QR scenario was skipped",
);
console.log(
  "Android QR decoding, address confirmation, validation and sign-in passed",
);
