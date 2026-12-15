import { useState } from "react";
import { Button, Card, Problem } from "#/components/ui";
import {
  type Item,
  type Catalog,
  type Result,
  flow,
  input,
} from "#/lib/workflows";
export function Run({
  workspace,
  catalog,
  suggestion,
}: {
  suggestion?: { id: string; record: string };
  workspace: string;
  catalog: Catalog;
}) {
  const [id, choose] = useState(suggestion?.id ?? "");
  const item =
    catalog.items.find((i) => i.connector.id === id) ??
    (suggestion ? undefined : catalog.items[0]);
  if (!catalog.items.length)
    return (
      <Card>No connections available. Ask a workspace manager for access.</Card>
    );
  return (
    <Card className="space-y-5 sm:p-6">
      <div>
        <h2 className="text-lg font-bold">What do you need to do?</h2>
        <p className="text-ink-soft">
          Choose an action and check the record before you continue.
        </p>
      </div>
      <label className="block font-semibold">
        Action
        <select
          className={input + " mt-2 block w-full font-normal"}
          value={item?.connector.id ?? ""}
          onChange={(e) => choose(e.target.value)}
        >
          {suggestion && (
            <option value="" disabled>
              Choose an action
            </option>
          )}
          {catalog.items.map(({ connector: c }) => (
            <option key={c.id} value={c.id}>
              {c.name} · {c.button}
            </option>
          ))}
        </select>
      </label>
      {item && (
        <RecordAction
          initial={suggestion?.record ?? item.connector.example}
          key={item.connector.id}
          workspace={workspace}
          item={item}
          demo={catalog.mode === "demo"}
        />
      )}
    </Card>
  );
}
function RecordAction({
  initial,
  workspace,
  item,
  demo,
}: {
  workspace: string;
  item: Item;
  initial: string;
  demo: boolean;
}) {
  const { connector: c } = item;
  const [record, set] = useState(initial);
  const [result, show] = useState<Result>();
  const [busy, wait] = useState(false);
  const [error, problem] = useState("");
  const [confirm, ask] = useState(false);
  const [state, finish] = useState("");
  async function simulate() {
    wait(true);
    problem("");
    finish("");
    ask(false);
    try {
      const { state } = await flow<{ state: string }>(
        workspace,
        "simulate_event",
        { connector: c.id, record: record.trim() },
      );
      finish(
        state === "queued"
          ? "Added to Inbox"
          : state === "filtered"
            ? "Status did not match"
            : "Event monitoring is off",
      );
    } catch (e) {
      problem((e as Error).message);
    } finally {
      wait(false);
    }
  }
  async function check(run = false, target = record) {
    wait(true);
    problem("");
    ask(false);
    finish("");
    try {
      const params = { connector: c.id, record: target.trim() };
      if (run)
        finish(
          (
            await flow<{ state: string }>(workspace, "run", {
              ...params,
              confirmed: true,
              preview: result?.preview,
            })
          ).state,
        );
      else show(await flow<Result>(workspace, "lookup", params));
    } catch (e) {
      problem((e as Error).message);
      show(undefined);
    } finally {
      wait(false);
    }
  }
  return (
    <>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void check();
        }}
        className="flex flex-wrap items-end gap-2"
      >
        <label className="min-w-36 flex-1 font-semibold">
          Record ID
          <input
            className={input + " mt-2 block w-full font-normal"}
            value={record}
            disabled={busy}
            onChange={(e) => {
              set(e.target.value);
              show(undefined);
              ask(false);
              problem("");
              finish("");
            }}
            required
          />
        </label>
        <Button
          variant={result ? "plain" : "primary"}
          disabled={busy || !record.trim()}
        >
          {busy ? "Checking…" : result ? "Refresh" : "Check record"}
        </Button>
      </form>
      {demo && (
        <div className="flex flex-wrap items-center gap-2 text-xs text-ink-soft">
          <Button
            variant="quiet"
            disabled={busy}
            onClick={() => {
              const [prefix, suffix] = record.split("-");
              const next =
                prefix === c.example.split("-")[0] &&
                Number(suffix) >= 1000 &&
                Number(suffix) < 1999
                  ? Number(suffix) + 1
                  : 1000;
              const target = c.example.split("-")[0] + "-" + next;
              set(target);
              show(undefined);
              void check(false, target);
            }}
          >
            Next sample →
          </Button>
          <span>Explore 1,000 fictional records in {c.name}.</span>
        </div>
      )}
      {demo && item.rule.monitor && item.permission === "manage" && (
        <Button
          variant="quiet"
          disabled={busy || !record.trim()}
          onClick={simulate}
        >
          Simulate incoming event
        </Button>
      )}
      {state && !result && <p role="status">{state}</p>}
      {error && <Problem>{error}</Problem>}
      {result && (
        <div className="space-y-3 rounded-xl bg-blue-wash p-4 wrap-anywhere">
          <div className="flex flex-wrap justify-between gap-1 text-xs text-ink-soft">
            <span>
              {c.name} · {result.record.id}
            </span>
            <span>Checked {new Date(result.checked).toLocaleTimeString()}</span>
          </div>
          <p className="font-bold text-base">{result.record.title}</p>
          <p>{result.record.status}</p>
          {result.rule.note && (
            <p className="font-semibold">{result.rule.note}</p>
          )}
          {!result.eligible ? (
            <p>
              {result.rule.paused
                ? "This action is paused."
                : "Requires status “" + result.rule.status + "”."}
            </p>
          ) : state ? (
            <strong role="status" className="block text-emerald-800">
              {c.button} · {state}
            </strong>
          ) : item.permission === "read" ? (
            <p>View only</p>
          ) : confirm ? (
            <div className="space-y-2">
              <p>
                {result.rule.approval
                  ? "Ask a manager to approve"
                  : demo
                    ? "Simulate"
                    : "Confirm"}{" "}
                “{c.button}” for {result.record.id}?
              </p>
              <div className="flex gap-4">
                <Button disabled={busy} onClick={() => check(true)}>
                  {result.rule.approval
                    ? "Request approval"
                    : demo
                      ? "Simulate action"
                      : "Confirm action"}
                </Button>
                <Button variant="quiet" onClick={() => ask(false)}>
                  Cancel
                </Button>
              </div>
            </div>
          ) : (
            <Button disabled={busy} onClick={() => ask(true)}>
              {c.button}
            </Button>
          )}
        </div>
      )}
      <p className="text-xs text-ink-soft">
        {item.group} ·{" "}
        {demo
          ? "Sample records only. Nothing leaves Yaklet."
          : "Your connector checks the record again before submission."}
      </p>
    </>
  );
}
