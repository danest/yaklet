import { useEffect, useState } from "react";
import { Button, Problem } from "../ui";
import { team } from "#/lib/team";
import { humanSize } from "#/lib/uploads";
type Stats = {
  messages: number;
  channels: number;
  attachments: number;
  bytes: number;
  history: number;
  hosted: boolean;
  email: boolean;
  push: boolean;
  app: boolean;
  ai_disabled: boolean;
  setup: boolean;
};
export default function Usage({
  workspace,
  back,
}: {
  workspace: string;
  back: () => void;
}) {
  const [stats, set] = useState<Stats>(),
    [error, fail] = useState(""),
    [revision, refresh] = useState(0);
  useEffect(() => {
    let active = true;
    fail("");
    team<Stats>(workspace, "usage", {})
      .then((r) => {
        if (active) set(r);
      })
      .catch((e) => {
        if (active) fail(e.message);
      });
    return () => {
      active = false;
    };
  }, [workspace, revision]);
  return (
    <section className="min-h-0 flex-1 overflow-auto p-4 text-[13px]">
      <div className="max-w-2xl space-y-4">
        <header className="flex items-center gap-2">
          <button className="md:hidden" onClick={back}>
            ‹ Back
          </button>
          <h2 className="mr-auto text-base font-semibold">Usage &amp; setup</h2>
          <Button variant="quiet" onClick={() => refresh((n) => n + 1)}>
            Refresh
          </Button>
        </header>
        {error ? (
          <Problem>{error}</Problem>
        ) : !stats ? (
          "Loading…"
        ) : (
          <>
            <dl className="grid grid-cols-2 gap-y-3 sm:grid-cols-4">
              {Object.entries({
                Messages: stats.messages.toLocaleString(),
                "Active channels": stats.channels.toLocaleString(),
                Attachments: stats.attachments.toLocaleString(),
                "Attached data": humanSize(stats.bytes),
              }).map(([name, v]) => (
                <div key={name}>
                  <dt className="text-xs text-ink-soft">{name}</dt>
                  <dd className="text-xl font-semibold tabular-nums">{v}</dd>
                </div>
              ))}
            </dl>
            <p className="text-ink-soft">
              Includes private conversations and{" "}
              {stats.history.toLocaleString()} imported Slack messages. Check
              provider dashboards for total storage, requests, model usage and
              charges.
            </p>
            <h3 className="border-t border-line pt-3 font-semibold">
              Server configuration
            </h3>
            <dl className="space-y-2">
              {Object.entries({
                "Sign-up": stats.hosted ? "Public service" : "Single team",
                "Web address": stats.app ? "Configured" : "APP_URL missing",
                "Sign-in email": stats.email
                  ? "Sender configured"
                  : "No sender configured",
                "Background alerts": stats.push
                  ? "Keys configured"
                  : "Setup required",
                "AI features": stats.ai_disabled
                  ? "Disabled on server"
                  : "Workspace controlled",
                ...(!stats.hosted
                  ? {
                      "Owner setup link": stats.setup
                        ? "Configured"
                        : "No setup token",
                    }
                  : {}),
              }).map(([k, v]) => (
                <div key={k} className="flex justify-between gap-3">
                  <dt>{k}</dt>
                  <dd className="text-right text-ink-soft">{v}</dd>
                </div>
              ))}
            </dl>
            <details className="border-t border-line pt-3">
              <summary className="cursor-pointer font-semibold">
                Start with a small team
              </summary>
              <ol className="mt-3 list-decimal space-y-2 pl-4 text-ink-soft">
                <li>
                  For self-hosting, set HOSTED to false and keep SETUP_TOKEN
                  private. Set APP_URL to the deployed web address.
                </li>
                <li>
                  Invite one teammate in People. Test a private channel before
                  importing public history.
                </li>
                <li>
                  Use Import Slack to preview channels. Confirm the history and
                  timestamps with your teammate.
                </li>
                <li>
                  Enable AI in Settings only if you need it. Test alerts on a
                  locked phone before relying on them.
                </li>
              </ol>
            </details>
          </>
        )}
      </div>
    </section>
  );
}
