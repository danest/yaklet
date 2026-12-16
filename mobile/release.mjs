// Produces signed store artifacts locally. Publishing is a separate decision.
import { execFileSync } from "node:child_process";
import {
  statSync,
  realpathSync,
  readFileSync,
  mkdirSync,
  writeFileSync,
  copyFileSync,
} from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import { join, isAbsolute } from "node:path";
import { createHash } from "node:crypto";

const root = fileURLToPath(new URL(".", import.meta.url));
export function check(platform, env) {
  const failures = [];
  const requireValue = (key, test) => {
    if (!env[key]?.trim() || (test && !test(env[key]))) failures.push(key);
  };
  if (!["android", "ios"].includes(platform))
    return ["platform must be ios or android"];
  requireValue("YAKLET_VERSION", (s) => /^\d+\.\d+\.\d+$/.test(s));
  requireValue("YAKLET_BUILD", (s) => /^[1-9]\d*$/.test(s) && +s <= 2100000000);
  const https = (s) => {
    try {
      const u = new URL(s);
      return (
        s.startsWith("https://") &&
        !/[\s\\?#]/.test(s) &&
        u.protocol === "https:" &&
        !u.username &&
        !u.password &&
        !u.search &&
        !u.hash &&
        u.hostname.includes(".") &&
        !/(^|\.)(example\.(com|org|net)|invalid|test|localhost|local)$|^127\./i.test(
          u.hostname.replace(/\.$/, ""),
        )
      );
    } catch {
      return false;
    }
  };
  if (env.YAKLET_RELAY_ORIGIN) {
    requireValue(
      "YAKLET_RELAY_ORIGIN",
      (s) => https(s) && new URL(s).origin === s,
    );
  }
  requireValue("YAKLET_PRIVACY_URL", https);
  requireValue(
    "YAKLET_DELETE_URL",
    (s) =>
      https(s) &&
      (!https(env.YAKLET_PRIVACY_URL) ||
        new URL(s).href !== new URL(env.YAKLET_PRIVACY_URL).href),
  );
  const file = (s) =>
    isAbsolute(s) && statSync(s, { throwIfNoEntry: false })?.isFile();
  if (platform === "android") {
    requireValue(
      "YAKLET_KEYSTORE",
      (s) => file(s) && !s.endsWith("debug.keystore"),
    );
    requireValue("YAKLET_STORE_PASSWORD");
    requireValue("YAKLET_KEY_PASSWORD");
    requireValue(
      "YAKLET_KEY_ALIAS",
      (s) => s.toLowerCase() !== "androiddebugkey",
    );
    requireValue("YAKLET_FIREBASE_CLIENT", (s) => {
      if (!file(s)) return false;
      try {
        const cfg = JSON.parse(readFileSync(s, "utf8"));
        return (
          !cfg.private_key &&
          cfg.project_info?.project_id &&
          cfg.project_info?.project_number &&
          cfg.client?.some(
            (c) =>
              c.client_info?.android_client_info?.package_name ===
                "chat.yaklet.mobile" &&
              c.client_info?.mobilesdk_app_id &&
              c.api_key?.[0]?.current_key,
          )
        );
      } catch {
        return false;
      }
    });
  } else requireValue("YAKLET_TEAM_ID", (s) => /^[A-Z0-9]{10}$/.test(s));
  return failures;
}
function release(platform, build) {
  const env = process.env;
  const failures = check(platform, env);
  if (failures.length)
    throw Error("Missing or invalid release inputs — " + failures.join(", "));
  if (!build) {
    console.log("Release inputs present. No build or upload performed.");
    return;
  }
  const out = join(
    root,
    "build",
    platform + "-" + env.YAKLET_VERSION + "-" + env.YAKLET_BUILD,
  );
  if (statSync(out, { throwIfNoEntry: false }))
    throw Error(
      "Output directory already exists. Use a new build number or move the previous output.",
    );
  mkdirSync(out, { recursive: true, mode: 0o700 });
  const run = (cmd, args, cwd = root) =>
    execFileSync(cmd, args, { cwd, stdio: "inherit" });
  let artifact;
  if (platform === "android") {
    const android = join(root, "android");
    run(
      "./gradlew",
      ["--no-daemon", ":app:lintRelease", ":app:bundleRelease"],
      android,
    );
    const aab = join(
      android,
      "app/build/outputs/bundle/release/app-release.aab",
    );
    const verify = execFileSync(
      "jarsigner",
      ["-J-Duser.language=en", "-verify", aab],
      { encoding: "utf8" },
    );
    if (
      !verify.includes("jar verified.") ||
      verify.includes("unsigned entries")
    )
      throw Error("AAB signature verification failed");
    const cert = execFileSync("keytool", [
      "-exportcert",
      "-keystore",
      env.YAKLET_KEYSTORE,
      "-storepass:env",
      "YAKLET_STORE_PASSWORD",
      "-alias",
      env.YAKLET_KEY_ALIAS,
    ]);
    const fingerprint = createHash("sha256")
      .update(cert)
      .digest("hex")
      .toUpperCase()
      .match(/../g)
      .join(":");
    const actual = execFileSync("keytool", ["-printcert", "-jarfile", aab], {
      encoding: "utf8",
    });
    if (!actual.includes(fingerprint))
      throw Error("Unexpected Android signing certificate");
    artifact = join(out, "Yaklet.aab");
    copyFileSync(aab, artifact);
  } else {
    const archive = join(out, "Yaklet.xcarchive");
    run("xcodebuild", [
      "-project",
      "ios/Yaklet.xcodeproj",
      "-scheme",
      "Yaklet",
      "-configuration",
      "Release",
      "-destination",
      "generic/platform=iOS",
      "-archivePath",
      archive,
      "DEVELOPMENT_TEAM=" + env.YAKLET_TEAM_ID,
      "MARKETING_VERSION=" + env.YAKLET_VERSION,
      "CURRENT_PROJECT_VERSION=" + env.YAKLET_BUILD,
      ...(env.YAKLET_RELAY_ORIGIN
        ? ["YAKLET_RELAY_ORIGIN=" + env.YAKLET_RELAY_ORIGIN]
        : []),
      ...["YAKLET_DELETE_URL", "YAKLET_PRIVACY_URL"].map(
        (key) => key + "=" + env[key],
      ),
      "archive",
    ]);
    const app = join(archive, "Products/Applications/Yaklet.app");
    run("codesign", ["--verify", "--strict", app]);
    run("plutil", ["-lint", join(app, "PrivacyInfo.xcprivacy")]);
    const plist = join(out, "ExportOptions.plist");
    writeFileSync(
      plist,
      '<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>method</key><string>app-store-connect</string><key>destination</key><string>export</string><key>teamID</key><string>' +
        env.YAKLET_TEAM_ID +
        "</string><key>manageAppVersionAndBuildNumber</key><false/></dict></plist>",
    );
    run("xcodebuild", [
      "-exportArchive",
      "-archivePath",
      archive,
      "-exportOptionsPlist",
      plist,
      "-exportPath",
      out,
    ]);
    artifact = join(out, "Yaklet.ipa");
  }
  const hash = createHash("sha256")
    .update(readFileSync(artifact))
    .digest("hex");
  writeFileSync(
    artifact + ".sha256",
    hash + "  " + artifact.split("/").pop() + "\n",
  );
  console.log("Signed local artifact", artifact);
}
if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href
) {
  try {
    if (
      process.argv.length > 4 ||
      (process.argv[3] && process.argv[3] !== "--build")
    )
      throw Error("Usage: node mobile/release.mjs ios|android [--build]");
    release(process.argv[2], process.argv[3] === "--build");
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
