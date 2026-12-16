// Produce a self-contained Deploy to Cloudflare repository with no build step.
import { execFileSync } from "node:child_process";
import {
  cpSync,
  existsSync,
  readdirSync,
  mkdirSync,
  rmSync,
  writeFileSync,
  readFileSync,
} from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { homedir } from "node:os";

const root = fileURLToPath(new URL("../../", import.meta.url));
const base = join(root, "deploy/cloudflare");
const out = join(root, "target/cloudflare-template");
const preview = process.argv.includes("--preview");
const repo = preview ? "" : process.env.YAKLET_TEMPLATE_REPO;
const relay = preview
  ? "https://relay.fixture.test"
  : process.env.YAKLET_RELAY_ORIGIN;
if (
  !preview &&
  (!repo || !/^https:\/\/github\.com\/[\w-]+\/[\w.-]+$/.test(repo))
)
  throw Error("Set YAKLET_TEMPLATE_REPO to the public GitHub template URL");
if (
  !relay ||
  !/^https:\/\/[a-z0-9.-]+\.[a-z]+$/.test(relay) ||
  new URL(relay).origin !== relay ||
  (!preview && /\.(test|invalid|example)$/.test(relay))
)
  throw Error(
    "Set YAKLET_RELAY_ORIGIN to the canonical public HTTPS origin in the store apps",
  );
if (!preview && process.argv.includes("--prebuilt")) {
  throw Error("Reusing build outputs is available only with --preview");
}
if (!process.argv.includes("--prebuilt")) {
  const run = (cwd, command, args) =>
    execFileSync(command, args, {
      cwd: join(root, cwd),
      stdio: "inherit",
      env: {
        ...process.env,
        RUSTFLAGS: [
          process.env.RUSTFLAGS,
          "--remap-path-prefix=" + homedir() + "=/build",
        ]
          .filter(Boolean)
          .join(" "),
      },
    });
  run("crates/server", "worker-build", ["--release"]);
  run("web", "npm", ["run", "build"]);
}
const build = join(root, "web/.cloudflare/output/v1/workers/default");
if (
  JSON.parse(readFileSync(join(build, "worker.config.json"))).name !==
  "yaklet-web"
)
  throw Error("Expected production web build");
// Never replace a checkout or a directory with local credentials.
if ([".git", ".env", ".dev.vars"].some((name) => existsSync(join(out, name))))
  throw Error("Move the existing template checkout before packaging");
rmSync(out, { recursive: true, force: true });
mkdirSync(join(out, "api"), { recursive: true });
for (const file of ["entry.mjs", ".dev.vars.example"])
  cpSync(join(base, file), join(out, file));
for (const file of ["index.js", "index_bg.wasm"])
  cpSync(join(root, "crates/server/build", file), join(out, "api", file));
cpSync(join(build, "bundle"), join(out, "web"), {
  recursive: true,
  filter: (file) => !file.endsWith(".map"),
});
cpSync(join(build, "assets"), join(out, "public"), {
  recursive: true,
  filter: (file) => !file.endsWith(".map"),
});
for (const name of readdirSync(join(out, "web/assets")).filter(
  (n) => n.startsWith("_tanstack-start-manifest") && n.endsWith(".js"),
)) {
  const path = join(out, "web/assets", name);
  writeFileSync(
    path,
    readFileSync(path, "utf8").replaceAll(join(root, "web") + "/", ""),
  );
}
const write = (path, data) =>
  writeFileSync(
    join(out, path),
    typeof data === "string" ? data : JSON.stringify(data, null, 2) + "\n",
  );
write(".gitignore", ".wrangler/\n.dev.vars\n.env\nnode_modules/\n");
write("package.json", {
  name: "yaklet-cloudflare",
  private: true,
  type: "module",
  devDependencies: { wrangler: "4.173.1" },
});
const classes = ["Directory", "Workspace", "Hub"];
write("wrangler.jsonc", {
  name: "yaklet",
  main: "entry.mjs",
  compatibility_date: "2026-09-01",
  compatibility_flags: ["nodejs_compat"],
  workers_dev: true,
  assets: { directory: "./public" },
  vars: { HOSTED: "false", PUSH_RELAY: relay },
  r2_buckets: [{ binding: "FILES", bucket_name: "yaklet-files" }],
  durable_objects: {
    bindings: classes.map((name) => ({
      name: name.toUpperCase(),
      class_name: name,
    })),
  },
  migrations: [{ tag: "v1", new_sqlite_classes: classes }],
});
const button = preview
  ? "Local test package. The relay origin is a test fixture. Do not publish."
  : "[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=" +
    repo +
    ")";
write(
  "README.md",
  "# Yaklet for your team\n\n" +
    button +
    "\n\n" +
    readFileSync(join(base, "install.md"), "utf8"),
);
console.log(out);
