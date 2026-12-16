import { useEffect, useState } from "react";
import { flow, input } from "#/lib/workflows";
import { Button, Card, Problem } from "#/components/ui";
type Row = {
  id: string;
  name: string;
  button: string;
  runs: number;
  success: number;
  unknown: number;
  waiting: number;
  declined: number;
  elapsed: number;
};
type ActivityData = { checked: number; rows: Row[]; mode: string };
export function Activity({ workspace }: { workspace: string }) {
  const [period, choose] = useState("7"),
    [revision, bump] = useState(0);
  const [data, set] = useState<ActivityData>();
  const [error, problem] = useState("");
  useEffect(() => {
    let live = true;
    set(undefined);
    problem("");
    flow<ActivityData>(workspace, "activity", { period })
      .then((v) => {
        if (live) set(v);
      })
      .catch((e) => {
        if (live) problem(e.message);
      });
    return () => {
      live = false;
    };
  }, [workspace, period, revision]);
  const rows = data?.rows ?? [];
  const sum = (
    k: keyof Pick<
      Row,
      "runs" | "success" | "waiting" | "unknown" | "declined" | "elapsed"
    >,
  ) => rows.reduce((total, r) => total + r[k], 0);
  const max = Math.max(1, ...rows.map((r) => r.runs));
  const label = data?.mode === "demo" ? "Simulated" : "Accepted";
  const complete = sum("success") + sum("unknown");
  return (
    <Card className="space-y-3">
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="mr-auto text-[15px] font-semibold">Workflow activity</h2>
        <select
          aria-label="Activity period"
          className={input}
          value={period}
          onChange={(e) => choose(e.target.value)}
        >
          <option value="1">Last 24 hours</option>
          <option value="7">Last 7 days</option>
          <option value="30">Last 30 days</option>
        </select>
        <Button variant="quiet" onClick={() => bump(revision + 1)}>
          Refresh
        </Button>
      </div>
      {error && <Problem>{error}</Problem>}
      {data && (
        <>
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
            {[
              [label, sum("success")],
              ["Unconfirmed", sum("unknown")],
              ["Awaiting review", sum("waiting")],
              ["Declined", sum("declined")],
            ].map(([title, value]) => (
              <div key={title} className="rounded-md bg-ground p-2">
                <div className="text-xs text-ink-soft">{title}</div>
                <strong className="block text-lg tabular-nums">{value}</strong>
              </div>
            ))}
          </div>
          <h3 className="font-semibold">Attempts by action</h3>
          {!rows.length && <p>No activity in the workflows you manage.</p>}
          {rows.map((r) => (
            <div key={r.id} className="space-y-2">
              <div className="flex justify-between gap-2">
                <span>
                  {r.name} · {r.button}
                </span>
                <strong>{r.runs}</strong>
              </div>
              <div className="flex h-2 overflow-hidden rounded-full bg-blue-wash">
                <div
                  className="bg-blue"
                  style={{ width: (100 * r.success) / max + "%" }}
                />
                <div
                  className="bg-amber-500"
                  style={{ width: (100 * r.unknown) / max + "%" }}
                />
                <div
                  className="bg-slate-400"
                  style={{
                    width: (100 * (r.runs - r.unknown - r.success)) / max + "%",
                  }}
                />
              </div>
              <div className="text-xs text-ink-soft">
                {[
                  [r.success, label.toLowerCase()],
                  [r.unknown, "unconfirmed"],
                  [r.runs - r.success - r.unknown, "pending"],
                  [r.waiting, "awaiting review"],
                  [r.declined, "declined"],
                ]
                  .filter(([n]) => n)
                  .map(([n, name]) => n + " " + name)
                  .join(" · ")}
              </div>
            </div>
          ))}
          <p className="border-t border-line pt-3 text-xs text-ink-soft">
            {sum("runs")} attempts ·{" "}
            {complete && data.mode !== "demo"
              ? Math.round(sum("elapsed") / complete) +
                " ms average dispatch time · "
              : ""}
            Checked {new Date(data.checked).toLocaleTimeString()}. Only
            workflows you manage are included.
          </p>
        </>
      )}
    </Card>
  );
}
