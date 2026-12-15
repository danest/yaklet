import { useEffect, useState } from "react";
import { Button, Card, Problem } from "#/components/ui";
import { request } from "#/lib/support";

type Counts = Record<string, number>;
type Report = {
  tickets: Counts;
  sources: Counts;
  payment_events: Counts | null;
  checked_ms: number;
  since_ms: number;
};
const categories = {
  tickets: [
    ["open", "Open", "#2860cf"],
    ["waiting", "Waiting", "#c57b19"],
    ["resolved", "Resolved", "#0b8c76"],
  ],
  sources: [
    ["webhook", "Webhook", "#2860cf"],
    ["manual", "Manual", "#7560bd"],
    ["simulation", "Simulation", "#0b8c76"],
  ],
  payment_events: [
    ["succeeded", "Succeeded", "#0b8c76"],
    ["processing", "Processing", "#2860cf"],
    ["payment_failed", "Failed", "#c75351"],
    ["canceled", "Canceled", "#8792a8"],
  ],
};
function Distribution({
  data,
  kind,
  ring,
}: {
  data: Counts;
  kind: keyof typeof categories;
  ring: boolean;
}) {
  const buckets = categories[kind];
  const total = Object.values(data).reduce((a, b) => a + b, 0);
  let offset = 0;
  const stops = buckets.map(([key, , color]) => {
    const start = offset;
    offset += (100 * (data[key] ?? 0)) / (total || 1);
    return color + " " + start + "% " + offset + "%";
  });
  return (
    <div className="mt-5 flex flex-wrap items-center gap-7">
      {ring && (
        <div
          className="mx-auto grid size-36 place-items-center rounded-full"
          aria-hidden
          style={{
            background: total
              ? "conic-gradient(" + stops.join(",") + ")"
              : "#dde5f0",
          }}
        >
          <div className="grid size-28 place-content-center rounded-full bg-paper text-center">
            <strong className="text-3xl tabular-nums">{total}</strong>
            <span className="text-xs text-ink-soft">
              {kind === "payment_events" ? "events" : "tickets"}
            </span>
          </div>
        </div>
      )}
      <div className="min-w-44 flex-1 space-y-4">
        {buckets.map(([key, label, color]) => {
          const count = data[key] ?? 0;
          const percent = (count * 100) / (total || 1);
          return (
            <div key={key} className="space-y-1">
              <div className="flex items-center gap-2 text-sm tabular-nums">
                <span
                  aria-hidden
                  className="size-2.5 rounded-full"
                  style={{ backgroundColor: color }}
                />
                <span className="mr-auto">{label}</span>
                <strong>{count}</strong>
                <span className="w-11 text-right text-xs text-ink-soft">
                  {Math.round(percent)}%
                </span>
              </div>
              {!ring && (
                <div
                  aria-hidden
                  className="h-2.5 overflow-hidden rounded-full bg-blue-wash"
                >
                  <div
                    className="h-full rounded-full"
                    style={{ backgroundColor: color, width: percent + "%" }}
                  />
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
export function Reports({ workspace }: { workspace: string }) {
  const [period, setPeriod] = useState("7");
  const [round, setRound] = useState(0);
  const [kind, setKind] = useState<"tickets" | "sources">("tickets");
  const [ring, setRing] = useState(true);
  const [report, setReport] = useState<Report>();
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    setReport(undefined);
    setError("");
    request<Report>(workspace, { action: "report", query: period })
      .then((data) => {
        if (active) setReport(data);
      })
      .catch((e) => {
        if (active) setError(e.message);
      });
    return () => {
      active = false;
    };
  }, [period, round, workspace]);
  const control =
    "rounded-lg border border-blue-tint bg-paper px-3 py-2 text-sm font-medium";
  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center gap-3">
        <div className="mr-auto">
          <h2 className="text-xl font-bold">Support activity</h2>
          {report && (
            <p className="text-xs text-ink-soft">
              Checked {new Date(report.checked_ms).toLocaleString()}
            </p>
          )}
        </div>
        <select
          aria-label="Period"
          className={control}
          value={period}
          onChange={(e) => setPeriod(e.target.value)}
        >
          <option value="1">Last 24 hours</option>
          <option value="7">Last 7 days</option>
          <option value="30">Last 30 days</option>
          <option value="all">All time</option>
        </select>
        <select
          aria-label="Chart type"
          className={control}
          value={ring ? "ring" : "bars"}
          onChange={(e) => setRing(e.target.value === "ring")}
        >
          <option value="ring">Donut charts</option>
          <option value="bars">Bar charts</option>
        </select>
        <Button variant="plain" onClick={() => setRound((n) => n + 1)}>
          Refresh
        </Button>
      </div>
      {error ? (
        <Problem>{error}</Problem>
      ) : !report ? (
        <p>Loading counts…</p>
      ) : (
        <>
          <div className="grid gap-5 lg:grid-cols-2">
            <Card className="md:p-6">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="text-lg font-bold">Tickets</h3>
                <select
                  aria-label="Group tickets"
                  className={control}
                  value={kind}
                  onChange={(e) =>
                    setKind(
                      e.target.value === "sources" ? "sources" : "tickets",
                    )
                  }
                >
                  <option value="tickets">By status</option>
                  <option value="sources">By source</option>
                </select>
              </div>
              <p className="mt-2 text-sm text-ink-soft">
                Tickets received in the selected period
              </p>
              <Distribution kind={kind} data={report[kind]} ring={ring} />
            </Card>
            {report.payment_events ? (
              <Card className="md:p-6">
                <h3 className="flex min-h-10 items-center text-lg font-bold">
                  Stripe payment events
                </h3>
                <p className="mt-2 text-sm text-ink-soft">
                  Each Stripe event ID counts once, including retries.
                </p>
                <Distribution
                  kind="payment_events"
                  data={report.payment_events}
                  ring={ring}
                />
              </Card>
            ) : (
              <Card className="md:p-6">
                Payment reports require separate access.
              </Card>
            )}
          </div>
          <p className="text-sm text-ink-soft">
            Ticket status reflects the current queue. A single payment may
            generate several events. These counts do not measure revenue.
          </p>
        </>
      )}
    </div>
  );
}
