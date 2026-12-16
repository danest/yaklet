import { useState, useEffect } from "react";
import { flow, input, type Result } from "#/lib/workflows";
import { Card, Button, Problem } from "#/components/ui";
type Request = {
  id: string;
  connector: string;
  record: string;
  button: string;
  name: string;
  preview: string;
  mine: boolean;
  created: number;
};
type Incoming = {
  id: string;
  connector: string;
  record: string;
  button: string;
  received: number;
};
type Queue = {
  events: Incoming[];
  requests: Request[];
  tasks: { id: string; text: string; due: number }[];
};

export function Inbox({
  workspace,
  inspect,
}: {
  workspace: string;
  inspect: (item: Incoming) => void;
}) {
  const [queue, set] = useState<Queue>();
  const [review, open] = useState<{ id: string; check: Result }>();
  const [task, write] = useState("");
  const [days, due] = useState(1);
  const [error, problem] = useState(""),
    [busy, wait] = useState(false),
    [notice, notify] = useState("");
  async function dismiss(e: Incoming) {
    wait(true);
    problem("");
    try {
      set(
        await flow<Queue>(workspace, "dismiss", {
          connector: e.connector,
          request: e.id,
        }),
      );
    } catch (err) {
      problem((err as Error).message);
    } finally {
      wait(false);
    }
  }
  async function run(action: string, r?: Request, id?: string) {
    wait(true);
    problem("");
    notify("");
    open(undefined);
    try {
      if (action === "review" && r) {
        const check = await flow<Result>(workspace, "lookup", {
          record: r.record,
          connector: r.connector,
        });
        if (check.preview !== r.preview)
          throw Error(
            "The record changed. Decline this request and ask for a fresh one.",
          );
        open({ id: r.id, check });
        return;
      }
      if (action === "approve" && r && review?.id === r.id) {
        const response = await flow<{ state: string }>(workspace, "approve", {
          request: r.id,
          connector: r.connector,
          record: r.record,
          confirmed: true,
          preview: r.preview,
        });
        notify(r.button + " · " + response.state);
        action = "inbox";
      }
      set(
        await flow<Queue>(
          workspace,
          action,
          action === "task" ? { task, days } : { request: r?.id ?? id },
        ),
      );
      if (action === "task") write("");
    } catch (e) {
      problem((e as Error).message);
    } finally {
      wait(false);
    }
  }
  useEffect(() => {
    void run("inbox");
  }, [workspace]);
  return (
    <fieldset disabled={busy} className="min-w-0 space-y-3">
      <div className="flex justify-between items-center">
        <h2 className="text-[15px] font-semibold">Needs your attention</h2>
        <Button variant="quiet" onClick={() => run("inbox")}>
          Refresh
        </Button>
      </div>
      {error && <Problem>{error}</Problem>}
      {notice && (
        <p
          role="status"
          className="rounded-lg bg-emerald-50 p-3 text-emerald-900"
        >
          {notice}
        </p>
      )}
      {queue?.events.map((e) => (
        <Card key={e.id} className="space-y-3 wrap-anywhere">
          <p className="text-xs font-semibold text-ink-soft">
            Incoming event · {new Date(e.received).toLocaleString()}
          </p>
          <h3 className="font-semibold text-[14px]">
            {e.button} · {e.record}
          </h3>
          <div className="flex flex-wrap gap-3">
            <Button onClick={() => inspect(e)}>Open workflow</Button>
            <Button variant="quiet" onClick={() => dismiss(e)}>
              Dismiss for team
            </Button>
          </div>
        </Card>
      ))}
      {queue?.requests.map((r) => (
        <Card key={r.id} className="space-y-3 wrap-anywhere">
          <p className="text-xs font-semibold text-ink-soft">
            {r.mine
              ? "Waiting for another manager"
              : r.name + " asked for approval"}{" "}
            · {new Date(r.created).toLocaleString()}
          </p>
          <h3 className="font-semibold text-[14px]">
            {r.button} · {r.record}
          </h3>
          {review?.id === r.id && (
            <div className="space-y-2 rounded-md bg-ground p-2">
              <strong>{review.check.record.title}</strong>
              <p>
                {review.check.record.status} · Checked{" "}
                {new Date(review.check.checked).toLocaleTimeString()}
              </p>
              <p>{review.check.rule.note}</p>
            </div>
          )}
          <div className="flex flex-wrap gap-3">
            {!r.mine &&
              (review?.id === r.id ? (
                <Button onClick={() => run("approve", r)}>
                  Approve action
                </Button>
              ) : (
                <Button onClick={() => run("review", r)}>Review request</Button>
              ))}
            <Button variant="quiet" onClick={() => run("decline", r)}>
              {r.mine ? "Withdraw" : "Decline"}
            </Button>
          </div>
        </Card>
      ))}
      {queue && !queue.requests.length && (
        <p className="text-ink-soft">No pending approvals.</p>
      )}
      <Card className="space-y-3">
        <h2 className="font-semibold text-[14px]">My tasks</h2>
        <form
          className="flex flex-wrap gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            void run("task");
          }}
        >
          <input
            value={task}
            onChange={(e) => write(e.target.value)}
            required
            maxLength={240}
            aria-label="New task"
            placeholder="What needs following up?"
            className={input + " min-w-40 flex-1"}
          />
          <select
            aria-label="Due"
            value={days}
            onChange={(e) => due(Number(e.target.value))}
            className={input}
          >
            <option value={1}>Tomorrow</option>
            <option value={3}>In 3 days</option>
            <option value={7}>In a week</option>
          </select>
          <Button disabled={!task.trim()}>Add task</Button>
        </form>
        {queue?.tasks.map((t) => (
          <div
            key={t.id}
            className="flex flex-wrap items-center gap-3 border-t border-blue-tint pt-3"
          >
            <span className="mr-auto wrap-anywhere">{t.text}</span>
            <span
              className={
                t.due < Date.now() ? "text-amber-800" : "text-ink-soft"
              }
            >
              Due {new Date(t.due).toLocaleDateString()}
            </span>
            <Button
              variant="quiet"
              onClick={() => run("complete", undefined, t.id)}
            >
              Done
            </Button>
          </div>
        ))}
      </Card>
    </fieldset>
  );
}
