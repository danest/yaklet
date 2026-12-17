import { useEffect, useRef, useState } from "react";
import { Button, Problem } from "../ui";
import { type Chat } from "#/lib/chat";
import { draftSuggestion } from "#/lib/support";
import { lookup, type Snapshot } from "#/lib/reviewSupport";

export function ReviewSupport({
  chat,
  id,
  seed,
  record,
  change,
  checking,
}: {
  chat: Chat;
  id: string;
  seed: string;
  record?: Snapshot;
  checking: (busy: boolean) => void;
  change: (v?: Snapshot) => void;
}) {
  const [query, set] = useState(() => ({
    ticket: draftSuggestion(seed).ticket,
    payments: false,
    name: false,
  }));
  const [busy, wait] = useState(false);
  const [error, problem] = useState("");
  const alive = useRef(false);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  async function check() {
    checking(true);
    wait(true);
    problem("");
    change();
    try {
      const { id: channel_id } = await chat.openDirect([id]);
      const fresh = await lookup(
        chat.workspaceId,
        { channel_id, agent_id: id },
        { ...query, ticket: query.ticket.trim() },
      );
      if (alive.current) change(fresh);
    } catch (e) {
      problem(
        (e as Error).message +
          " Status unknown." +
          (record
            ? " Last checked " +
              new Date(record.checked).toLocaleTimeString() +
              "."
            : ""),
      );
    } finally {
      if (alive.current) checking(false);
      wait(false);
    }
  }
  return (
    <details className="space-y-2">
      <summary className="cursor-pointer font-semibold text-blue">
        Live support data
        {record ? " · " + record.query.ticket + " included" : ""}
      </summary>
      <p className="text-xs text-ink-soft">
        Use the selected agent’s access to check the order. The lookup opens a
        DM. You decide when to send.
      </p>
      <fieldset
        className="space-y-2"
        disabled={busy}
        onChange={() => {
          change();
          problem("");
        }}
      >
        <input
          aria-label="Ticket ID"
          placeholder="Ticket ID"
          className="w-full rounded-md bg-ground p-2"
          value={query.ticket}
          onChange={(e) => set({ ...query, ticket: e.target.value })}
        />
        {(["name", "payments"] as const).map((k) => (
          <label className="flex items-center gap-2" key={k}>
            <input
              type="checkbox"
              className="accent-blue"
              checked={query[k]}
              onChange={(e) => set({ ...query, [k]: e.target.checked })}
            />
            {k === "name" ? "Customer name" : "Payment events for this order"}
          </label>
        ))}
        <Button
          variant="plain"
          busy={busy}
          disabled={!query.ticket.trim()}
          onClick={check}
        >
          {record ? "Refresh" : "Check and include"}
        </Button>
        {record && (
          <Button variant="quiet" onClick={() => change()}>
            Remove
          </Button>
        )}
      </fieldset>
      {record && (
        <>
          <p className="whitespace-pre-wrap wrap-anywhere">{record.text}</p>
          <p className="text-xs text-ink-soft">
            Checked {new Date(record.checked).toLocaleString()}. Rechecked
            before sending.
          </p>
        </>
      )}
      {error && <Problem>{error}</Problem>}
    </details>
  );
}
