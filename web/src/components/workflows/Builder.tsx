import { useState } from "react";
import { Button, Card, Problem } from "#/components/ui";
import {
  type Item,
  type Catalog,
  type Rule,
  flow,
  input,
} from "#/lib/workflows";

export function Builder({
  workspace,
  catalog,
  saved,
}: {
  workspace: string;
  catalog: Catalog;
  saved: (next: Catalog) => void;
}) {
  const [id, choose] = useState("");
  const managed = catalog.items.filter((i) => i.permission === "manage");
  const item = managed.find((i) => i.connector.id === id) ?? managed[0];
  if (!item) return null;
  return (
    <Card className="space-y-5 sm:p-6">
      <div>
        <h2 className="text-lg font-bold">Set up a workflow</h2>
        <p className="text-ink-soft">
          Choose when your team can take an action.
        </p>
      </div>
      <label className="block font-semibold">
        1 · Choose the action
        <select
          className={input + " mt-2 block w-full font-normal"}
          value={item.connector.id}
          onChange={(e) => choose(e.target.value)}
        >
          {managed.map(({ connector: c }) => (
            <option key={c.id} value={c.id}>
              {c.name} · {c.button}
            </option>
          ))}
        </select>
      </label>
      <Steps
        key={item.connector.id}
        workspace={workspace}
        item={item}
        saved={(rule) =>
          saved({
            ...catalog,
            items: catalog.items.map((i) => (i === item ? { ...i, rule } : i)),
          })
        }
      />
    </Card>
  );
}
function Steps({
  workspace,
  item,
  saved,
}: {
  workspace: string;
  item: Item;
  saved: (r: Rule) => void;
}) {
  const [r, set] = useState(item.rule),
    [error, problem] = useState(""),
    [busy, wait] = useState(false),
    [done, finish] = useState(false);
  const update = (v: Partial<Rule>) => {
    set({ ...r, ...v });
    finish(false);
  };
  async function save() {
    wait(true);
    problem("");
    try {
      const next = await flow<Rule>(workspace, "configure", {
        connector: item.connector.id,
        rule: { ...r, status: r.status.trim() },
      });
      set(next);
      saved(next);
      finish(true);
    } catch (e) {
      problem((e as Error).message);
    } finally {
      wait(false);
    }
  }
  return (
    <fieldset className="space-y-5" disabled={busy}>
      <label className="block font-semibold">
        2 · Only when status matches
        <input
          value={r.status}
          placeholder="Any status"
          maxLength={128}
          className={input + " mt-2 block w-full font-normal"}
          onChange={(e) => update({ status: e.target.value })}
        />
      </label>
      <label className="flex gap-3 items-start">
        <input
          type="checkbox"
          className="mt-1 size-4 accent-blue"
          checked={r.monitor}
          onChange={(e) => update({ monitor: e.target.checked })}
        />
        <span>
          <strong>Watch incoming events</strong>
          <span className="block text-ink-soft">
            Send matches to the managers’ inbox for review.
          </span>
        </span>
      </label>
      <label className="flex gap-3 items-start">
        <input
          type="checkbox"
          className="mt-1 size-4 accent-blue"
          checked={r.approval}
          onChange={(e) => update({ approval: e.target.checked })}
        />
        <span>
          <strong>Require a second person</strong>
          <span className="block text-ink-soft">
            A different {item.group} manager must approve the request.
          </span>
        </span>
      </label>
      <label className="block font-semibold">
        3 · What should the team check?
        <input
          value={r.note}
          placeholder="Optional instructions"
          maxLength={120}
          className={input + " mt-2 block w-full font-normal"}
          onChange={(e) => update({ note: e.target.value })}
        />
      </label>
      <div className="flex flex-wrap items-center gap-2 rounded-xl bg-blue-wash p-4 font-semibold">
        {r.paused ? (
          "Paused"
        ) : (
          <>
            <span>{r.status || "Any status"}</span> →{" "}
            <span>{r.approval ? "Manager approval" : "Your confirmation"}</span>{" "}
            → <span>{item.connector.button}</span>
          </>
        )}
      </div>
      {error && <Problem>{error}</Problem>}
      <div className="flex flex-wrap items-center gap-4">
        <Button busy={busy} onClick={save}>
          Save workflow
        </Button>
        {done && <span role="status">Saved</span>}
        <label className="ml-auto flex items-center gap-2">
          <input
            type="checkbox"
            checked={r.paused}
            onChange={(e) => update({ paused: e.target.checked })}
          />
          Pause workflow
        </label>
      </div>
      {r.version > 0 && (
        <p className="text-xs text-ink-soft">
          Changing this workflow expires its pending requests.
        </p>
      )}
    </fieldset>
  );
}
