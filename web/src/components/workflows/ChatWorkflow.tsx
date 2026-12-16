import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Button, Problem } from "#/components/ui";
import { flow, type Catalog, suggestRecord } from "#/lib/workflows";
import { Run } from "./Run";

export default function ChatWorkflow({
  body,
  workspace,
  close,
}: {
  body: string;
  workspace: string;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [catalog, set] = useState<Catalog>();
  const [problem, error] = useState("");
  const [task, edit] = useState(body.trim().replace(/\s+/g, " ").slice(0, 200));
  const [busy, wait] = useState(false);
  const [done, finish] = useState(false);
  const [personal, toggle] = useState(false);
  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    let active = true;
    flow<Catalog>(workspace, "list")
      .then((v) => {
        if (active) set(v);
      })
      .catch((e) => {
        if (active) error(e.message);
      });
    return () => {
      active = false;
      el.close();
    };
  }, [workspace]);
  async function save() {
    wait(true);
    error("");
    try {
      await flow(workspace, "task", { task, days: 1 });
      finish(true);
    } catch (e) {
      error((e as Error).message);
    } finally {
      wait(false);
    }
  }
  return createPortal(
    <dialog
      data-desk
      data-chat-flow
      aria-label="Start a workflow"
      ref={dialog}
      onKeyDown={(e) => e.stopPropagation()}
      onCancel={close}
      onClick={(e) => e.stopPropagation()}
      className="m-auto max-h-[90dvh] w-[min(640px,94vw)] space-y-4 overflow-y-auto rounded-xl bg-paper p-4 text-sm text-ink shadow-xl backdrop:bg-slate-950/40"
    >
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="mr-auto text-base font-semibold">From this message</h2>
        <Button variant="quiet" onClick={close}>
          Close
        </Button>
      </div>
      <div className="flex flex-wrap gap-4 border-b border-blue-tint">
        {["Run a workflow", "Save a task"].map((tab, i) => (
          <button
            key={tab}
            className={
              "cursor-pointer border-b-2 pb-2 font-semibold " +
              (personal === !!i
                ? "border-blue text-blue"
                : "border-transparent text-ink-soft")
            }
            aria-pressed={personal === !!i}
            onClick={() => toggle(!!i)}
          >
            {tab}
          </button>
        ))}
      </div>
      {problem && <Problem>{problem}</Problem>}
      {personal ? (
        <div className="space-y-3">
          {done ? (
            <p role="status">Added to your private inbox. Due tomorrow.</p>
          ) : (
            <>
              <label className="block font-semibold">
                Private follow-up
                <textarea
                  className="mt-2 block min-h-24 w-full rounded-lg border border-field p-3 font-normal"
                  value={task}
                  onChange={(e) => edit(e.target.value)}
                  maxLength={240}
                />
              </label>
              <p className="text-xs text-ink-soft">
                Save a copy in your own inbox. Leave out sensitive details.
              </p>
              <Button disabled={!task.trim()} busy={busy} onClick={save}>
                Add for tomorrow
              </Button>
            </>
          )}
        </div>
      ) : (
        catalog && (
          <Run
            workspace={workspace}
            catalog={catalog}
            suggestion={suggestRecord(body, catalog)}
          />
        )
      )}
      <p className="text-xs text-ink-soft">
        Nothing is posted back to this conversation.
      </p>
    </dialog>,
    document.body,
  );
}
