import { bindings, defineConfig } from "cf/config";

// Keep the same environment selector as the API deployment scripts.
// An unknown deployment environment must never fall back to production.
export default defineConfig(({ mode }) => {
  const target = process.env.CLOUDFLARE_ENV || mode;
  if (target && !["production", "development", "active-test"].includes(target)) {
    throw new Error(`Unknown Cloudflare environment ${target}`);
  }
  const testing = target === "active-test";
  return {
    worker: {
      name: testing ? "yaklet-active-test-web" : "yaklet-web",
      compatibilityDate: "2026-09-01",
      compatibilityFlags: ["nodejs_compat"],
      entrypoint: "./src/worker.ts",
      observability: { enabled: true },
      ...(testing && { workersDev: true, domains: ["active-test.yaklet.app"] }),
      env: {
        API: bindings.worker({ worker: testing ? "yaklet-active-test" : "yaklet" }),
      },
    },
  };
});
