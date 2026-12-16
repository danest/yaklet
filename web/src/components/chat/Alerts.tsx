import { useEffect, useState } from "react";
import { team } from "#/lib/team";
import { Button, Problem } from "../ui";
type Config = { key: string | null; active: boolean };
const minutes = (s: string) => Number(s.slice(0, 2)) * 60 + Number(s.slice(3));
export default function Alerts({ workspace }: { workspace: string }) {
  const [config, set] = useState<Config>(),
    [error, fail] = useState(""),
    [busy, lock] = useState(false);
  const url = "/api/workspaces/" + workspace + "/inbox";
  useEffect(() => {
    (async () => {
      const registration = await navigator.serviceWorker?.getRegistration();
      const sub = await registration?.pushManager?.getSubscription();
      set(
        await team<Config>(workspace, "push", {
          action: "status",
          endpoint: sub?.endpoint ?? "",
        }),
      );
    })().catch((e) => fail(e.message));
  }, [workspace]);
  useEffect(()=>{
    if(config && !config.active && typeof caches!=="undefined") void caches.open("yaklet-alerts").then(store=>store.delete(url)).catch(()=>{});
  },[config,url]);
  async function enable(form: FormData, remove = false) {
    if (!config?.key) return;
    lock(true);
    fail("");
    try {
      if (!("PushManager" in window) || !("Notification" in window))
        throw Error(
          "Use a supported browser. On iPhone, open Yaklet from your Home Screen.",
        );
      if (!remove && (await Notification.requestPermission()) !== "granted")
        throw Error("Allow notifications in this browser first.");
      await navigator.serviceWorker.register("/push.js");
      const reg = await navigator.serviceWorker.ready,
        store = await caches.open("yaklet-alerts");
      let sub = await reg.pushManager.getSubscription();
      if (remove) {
        if (sub)
          await team(workspace, "push", {
            action: "remove",
            endpoint: sub.endpoint,
          });
        await store.delete(url);
        if (sub && !(await store.keys()).length) await sub.unsubscribe();
      } else {
        sub ??= await reg.pushManager.subscribe({
          userVisibleOnly: true,
          applicationServerKey: config.key,
        });
        await team(workspace, "push", {
          action: "add",
          endpoint: sub.endpoint,
          offset: new Date().getTimezoneOffset(),
          quiet_start: minutes(String(form.get("start"))),
          quiet_end: minutes(String(form.get("end"))),
        });
        await store.put(url, new Response("enabled"));
      }
      set({ ...config, active: !remove });
    } catch (e) {
      fail(String(e));
    } finally {
      lock(false);
    }
  }
  return (
    <details className="my-2 text-xs text-ink-soft">
      <summary className="w-fit cursor-pointer">
        Background alerts{config?.active ? " · On" : ""}
      </summary>
      <div className="my-2 max-w-lg space-y-2">
        <p>
          Get private alerts for direct messages and mentions when the app is
          closed. Message text stays off the lock screen. On iPhone, add Yaklet
          to the Home Screen first.
        </p>
        {error && <Problem>{error}</Problem>}
        {config && !config.key ? (
          <p>
            Server setup required. Ask the workspace operator to configure Web
            Push.
          </p>
        ) : config?.active ? (
          <Button
            disabled={busy}
            variant="plain"
            onClick={() => enable(new FormData(), true)}
          >
            Turn off for this workspace
          </Button>
        ) : (
          config && (
            <form
              className="flex flex-wrap items-center gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                void enable(new FormData(e.currentTarget));
              }}
            >
              Quiet hours
              <input
                required
                type="time"
                aria-label="Start"
                name="start"
                defaultValue="22:00"
              />{" "}
              to{" "}
              <input
                required
                type="time"
                aria-label="End"
                name="end"
                defaultValue="08:00"
              />
              <Button type="submit" disabled={busy}>
                Enable on this device
              </Button>
              <p>
                Use equal times for no quiet hours. Times use the current UTC
                offset.
              </p>
            </form>
          )
        )}
      </div>
    </details>
  );
}
