import { useState, useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { team } from "#/lib/team";
import type { Chat } from "#/lib/chat";
import { Button, Problem } from "../ui";

export function Later({
  chat,
  channel,
  target,
  body,
  onDone,
  onDoneCancel,
}: {
  onDoneCancel: () => void;
  chat: Chat;
  channel: string;
  target?: number;
  body?: string;
  onDone: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null),
    [error, fail] = useState(""),
    [busy, lock] = useState(false),
    [token] = useState(() => crypto.randomUUID());
  const label = body ? "Schedule message" : "Remind me";
  const d = new Date(Date.now() + 3600000);
  const value = new Date(d.getTime() - d.getTimezoneOffset() * 60000)
    .toISOString()
    .slice(0, 16);
  useEffect(() => {
    const el = ref.current!;
    el.showModal();
    return () => el.close();
  }, []);
  return createPortal(
    <dialog
      ref={ref}
      aria-label={label}
      data-desk
      className="m-auto w-[min(94vw,380px)] rounded-xl bg-paper p-4 text-sm text-ink shadow-xl backdrop:bg-black/35"
      onCancel={(e) => {
        if (busy) e.preventDefault();
        else onDoneCancel();
      }}
      onKeyDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
    >
      <form
        className="space-y-3"
        onSubmit={async (e) => {
          e.preventDefault();
          lock(true);
          const due = new Date(
            String(new FormData(e.currentTarget).get("due")),
          ).getTime();
          try {
            await team(chat.workspaceId, "schedule", {
              action: body ? "send" : "remind",
              channel,
              target,
              body,
              due,
              token,
            });
            chat.showNotice("Scheduled. Manage in Inbox.");
            onDone();
          } catch (err) {
            fail(String(err));
            lock(false);
          }
        }}
      >
        <h2 className="font-semibold">{label}</h2>
        <p className="line-clamp-4 whitespace-pre-wrap wrap-anywhere text-ink-soft">
          {body || "This message will appear as unread in your Inbox."}
        </p>
        <input
          className="w-full rounded-md bg-ground p-2"
          aria-label="Date and time"
          required
          name="due"
          type="datetime-local"
          defaultValue={value}
        />
        <p className="text-xs text-ink-soft">
          {Intl.DateTimeFormat().resolvedOptions().timeZone} · Cancel anytime in
          Inbox before it’s due.
        </p>
        {error && <Problem>{error}</Problem>}
        <div className="flex justify-end gap-2">
          <Button
            variant="quiet"
            disabled={busy}
            type="button"
            onClick={onDoneCancel}
          >
            Cancel
          </Button>
          <Button disabled={busy} type="submit">
            {label}
          </Button>
        </div>
      </form>
    </dialog>,
    document.body,
  );
}
type Job = {
  token: string;
  channel: string;
  target?: number;
  parent_id?: number;
  due: number;
  state: string;
  summary: string;
};
export function Queue({
  workspace,
  refresh,
  open,
}: {
  workspace: string;
  refresh: number;
  open: (m: { id: number; channel_id: string; parent_id?: number }) => void;
}) {
  const [jobs, set] = useState<Job[]>([]),
    [error, fail] = useState("");
  useEffect(() => {
    let live = true;
    const load = () =>
      team<Job[]>(workspace, "schedule", { action: "list" })
        .then((j) => {
          if (live) {
            set(j);
            fail("");
          }
        })
        .catch((e) => {
          if (live) fail(e.message);
        });
    void load();
    const timer = setInterval(load, 60000);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [refresh, workspace]);
  return (
    <>
      {error && <Problem>{error}</Problem>}
      {jobs.map((j) => (
        <div
          key={j.token}
          className="my-1 flex items-center gap-2 rounded-md bg-ground px-2 py-1"
        >
          <div className="min-w-0 flex-1">
            <strong>
              {j.state === "failed"
                ? "Failed"
                : j.state === "reminder"
                  ? "Reminder"
                  : j.target && !j.parent_id && j.state === "waiting"
                    ? "Scheduled item"
                    : "Scheduled"}
            </strong>{" "}
            · {new Date(j.due).toLocaleString()}
            <p className="truncate">{j.summary}</p>
          </div>
          {j.target && (
            <Button
              variant="quiet"
              onClick={() =>
                open({
                  id: j.target!,
                  channel_id: j.channel,
                  parent_id: j.parent_id,
                })
              }
            >
              Open
            </Button>
          )}
          <Button
            variant="quiet"
            onClick={async () => {
              try {
                await team(workspace, "schedule", {
                  action: "cancel",
                  token: j.token,
                });
                set((v) => v.filter((x) => x.token !== j.token));
              } catch (e) {
                fail(String(e));
              }
            }}
          >
            {j.state === "waiting" ? "Cancel" : "Dismiss"}
          </Button>
        </div>
      ))}
    </>
  );
}
