import { useEffect, useRef, useState } from "react";
import { team } from "#/lib/team";
import type { ChatState } from "#/lib/chat";
import { type Channel, managesPeople, visibleTo } from "#/lib/protocol";
import { Button, Problem } from "../ui";
type Item = {
  id: number;
  creator: string;
  title: string;
  assignee: string;
  done: number;
};
export default function Checklist({
  workspace,
  channel,
  state,
  close,
}: {
  workspace: string;
  channel: Channel;
  state: ChatState;
  close: () => void;
}) {
  const [rows, set] = useState<Item[]>([]),
    [error, fail] = useState(""),
    [busy, lock] = useState(false);
  const revision = useRef(0);
  const members = Object.values(state.people).filter(
    (p) =>
      !p.guest &&
      !p.app &&
      !p.removed &&
      !p.external &&
      !p.agent &&
      visibleTo(channel, p.user_id),
  );
  const manager = managesPeople(state.people[state.me ?? ""]?.role);
  async function request(action = "list", extra = {}) {
    const rev = ++revision.current;
    if (action !== "list") lock(true);
    try {
      const items = await team<Item[]>(workspace, "checklist", {
        channel: channel.id,
        action,
        ...extra,
      });
      if (rev === revision.current) {
        set(items);
        fail("");
      }
      return true;
    } catch (e) {
      if (rev === revision.current) fail(String(e));
      return false;
    } finally {
      if (action !== "list") lock(false);
    }
  }
  useEffect(() => {
    void request();
    const timer = setInterval(() => {
      if (!document.hidden) void request();
    }, 15000);
    return () => clearInterval(timer);
  }, []);
  return (
    <section className="max-h-[48dvh] overflow-auto border-b border-line px-4 py-2 text-[13px]">
      <header className="flex items-center gap-2">
        <strong>Channel checklist</strong>
        <span className="mr-auto text-ink-soft">
          {rows.filter((r) => r.done).length} of {rows.length} done
        </span>
        <Button variant="quiet" onClick={close}>
          Close
        </Button>
      </header>
      {rows.map((r) => (
        <div className="flex items-center gap-2 py-1" key={r.id}>
          <label className="flex min-w-0 flex-1 items-center gap-2">
            <input
              type="checkbox"
              checked={!!r.done}
              disabled={busy || channel.archived}
              onChange={(e) =>
                void request("check", { id: r.id, done: e.target.checked })
              }
            />
            <span
              className={
                "wrap-anywhere " + (r.done ? "text-ink-soft line-through" : "")
              }
            >
              {r.title}
            </span>
          </label>
          <span className="text-xs text-ink-soft">
            {state.people[r.assignee]?.name ?? "Unassigned"}
          </span>
          {!channel.archived && (r.creator === state.me || manager) && (
            <button
              disabled={busy}
              aria-label={"Remove " + r.title}
              className="cursor-pointer px-2 text-ink-soft hover:text-coral"
              onClick={() => void request("remove", { id: r.id })}
            >
              ×
            </button>
          )}
        </div>
      ))}
      {error && <Problem>{error}</Problem>}
      {!channel.archived && (
        <form
          className="mt-2 flex flex-wrap gap-2"
          onSubmit={async (e) => {
            e.preventDefault();
            const form = e.currentTarget;
            if (await request("add", Object.fromEntries(new FormData(form))))
              form.reset();
          }}
        >
          <input
            name="title"
            aria-label="New task"
            required
            maxLength={240}
            disabled={busy}
            placeholder="Add a task for this channel…"
            className="min-w-36 flex-1 rounded-md bg-ground p-2"
          />
          <select
            name="assignee"
            aria-label="Assign to"
            className="max-w-40 rounded-md bg-ground px-2"
          >
            <option value="">Unassigned</option>
            {members.map((m) => (
              <option value={m.user_id} key={m.user_id}>
                {m.name}
              </option>
            ))}
          </select>
          <Button type="submit" disabled={busy}>
            Add
          </Button>
        </form>
      )}
    </section>
  );
}
