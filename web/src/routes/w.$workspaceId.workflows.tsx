import { createFileRoute, Link } from "@tanstack/react-router";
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
      className="mx-auto max-w-3xl space-y-5 px-4 py-7 text-sm text-ink sm:px-8"
    >
      <Link
        className="font-semibold text-blue"
        to="/w/$workspaceId"
        params={{ workspaceId: workspace }}
      >
        ← Back to chat
      </Link>
      <div className="flex flex-wrap items-center gap-3">
        <h1 className="text-3xl font-bold">Workflows</h1>
        {catalog && (
          <span className="rounded-full bg-blue-tint px-3 py-1 text-xs font-semibold text-blue-deep">
            {
              {
                demo: "Simulation",
                connected: "Connected",
                off: "Setup needed",
              }[catalog.mode]
            }
          </span>
        )}
      </div>
      {error && <Problem>{error}</Problem>}
      {catalog && (
        <>
          <nav className="flex gap-5 border-b border-blue-tint">
            {[
              "Run",
              "Inbox",
              ...(catalog.items.some((i) => i.permission === "manage")
                ? ["Activity", "Manage"]
                : []),
            ].map((t) => (
              <button
                key={t}
                className={
                  "cursor-pointer border-b-2 pb-2 font-semibold " +
                  (tab === t
                    ? "border-blue text-blue"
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
