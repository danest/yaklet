import { createFileRoute } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { Problem } from "#/components/ui";
import { flow, type Catalog } from "#/lib/workflows";
import { Builder } from "#/components/workflows/Builder";
import { Inbox } from "#/components/workflows/Inbox";
import { Activity } from "#/components/workflows/Activity";
import { Run } from "#/components/workflows/Run";
export const Route = createFileRoute("/w/$workspaceId/workflows")({
  ssr: false,
  component: Workflows,
  head: () => ({ meta: [{ title: "Workflows · yaklet" }] }),
});
function Workflows() {
  const { workspace, me } = Route.useRouteContext();
  return <Desk key={workspace.id + me.user.id} workspace={workspace.id} />;
}
function Desk({ workspace }: { workspace: string }) {
  const [suggestion, suggest] = useState<{ id: string; record: string }>();
  const [tab, select] = useState("Run");
  const [catalog, set] = useState<Catalog>();
  const [error, problem] = useState("");
  useEffect(() => {
    flow<Catalog>(workspace, "list")
      .then(set)
      .catch((e) => problem(e.message));
  }, [workspace]);
  return (
    <div
      data-workflows
      data-desk
      className="mx-auto max-w-3xl space-y-3 px-4 pt-4 pb-10 text-ink wrap-anywhere md:px-7 md:pt-5"
    >
      <header className="flex flex-wrap items-center gap-3">
        <h1 className="text-lg font-semibold">Workflows</h1>
        {catalog && (
          <span className="text-xs font-medium text-ink-soft">
            {
              {
                demo: "Simulated data",
                connected: "Connected",
                off: "Setup needed",
              }[catalog.mode]
            }
          </span>
        )}
      </header>
      {error && <Problem>{error}</Problem>}
      {catalog && (
        <>
          <nav className="flex flex-wrap justify-between gap-x-1 border-b border-line sm:justify-start sm:gap-5">
            {[
              "Run",
              "Inbox",
              ...(catalog.items.some((i) => i.permission === "manage")
                ? ["Activity", "Manage"]
                : []),
            ].map((t) => (
              <button
                key={t}
                aria-pressed={tab === t}
                className={
                  "min-h-9 cursor-pointer border-b-2 font-medium hover:text-ink " +
                  (tab === t
                    ? "border-ink text-ink"
                    : "border-transparent text-ink-soft")
                }
                onClick={() => {
                  suggest(undefined);
                  select(t);
                }}
              >
                {t}
              </button>
            ))}
          </nav>
          {tab === "Inbox" && (
            <Inbox
              workspace={workspace}
              inspect={(e) => {
                suggest({ id: e.connector, record: e.record });
                select("Run");
              }}
            />
          )}
          {tab === "Activity" && <Activity workspace={workspace} />}
          {tab === "Run" && (
            <Run
              workspace={workspace}
              catalog={catalog}
              suggestion={suggestion}
            />
          )}
          {tab === "Manage" && (
            <Builder workspace={workspace} catalog={catalog} saved={set} />
          )}
        </>
      )}
      {catalog?.manager && tab === "Manage" && (
        <details className="text-ink-soft">
          <summary className="cursor-pointer font-semibold">
            Connection settings
          </summary>
          <p className="mt-2">
            Your API Worker provides {catalog.items.length} actions available to
            you. Set WORKFLOW_WORKSPACE, WORKFLOW_URL, WORKFLOW_CATALOG and the
            WORKFLOW_TOKEN secret to connect a service. Manage who can use each
            action in Knowledge.
          </p>
        </details>
      )}
    </div>
  );
}
