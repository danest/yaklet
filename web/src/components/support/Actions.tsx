import { useEffect, useState } from "react";
import { Button, Card, Problem } from "#/components/ui";
import {
  type Case,
  type Customer,
  type Payment,
  request,
  money,
} from "#/lib/support";

const labels = {
  check: "Check customer & order",
  reply: "Send reply",
  task: "Create task",
  refund: "Refund order",
};
type Kind = Exclude<keyof typeof labels, "check">;
type Settings = {
  mode: "demo" | "test";
  ready: boolean;
  manage_refund: boolean;
  edit: boolean;
  finance: boolean;
  buttons: { version: number } & Record<keyof typeof labels, boolean>;
};
export type Review = Settings & {
  entry: Case;
  profile: Customer | null;
  refund: Payment | null;
  preview: string;
  receipts: { kind: Kind; stamp: number; state: string; actor: string }[];
};

export function ActionSettings({ workspace }: { workspace: string }) {
  const [settings, set] = useState<Settings>();
  const [busy, setBusy] = useState(false);
  const [problem, error] = useState("");
  const [saved, save] = useState(false);
  useEffect(() => {
    request<Settings>(workspace, { action: "actions" })
      .then(set)
      .catch((e) => error(e.message));
  }, [workspace]);
  async function submit() {
    setBusy(true);
    error("");
    try {
      set(
        await request<Settings>(workspace, {
          action: "configure_actions",
          buttons: settings?.buttons,
        }),
      );
      save(true);
    } catch (e) {
      error((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Card className="max-w-2xl space-y-4 text-sm md:p-7">
      <h2 className="text-xl font-bold">Action buttons</h2>
      {settings && (
        <>
          <div className="space-y-1 rounded-xl bg-blue-wash p-4">
            <strong>
              {settings.mode === "demo"
                ? "Simulator connected"
                : settings.ready
                  ? "Test connector configured"
                  : "No action connector"}
            </strong>
            <p>
              {settings.mode === "demo"
                ? "No external messages, tasks or refunds. Try each action with sample data."
                : "Connect your help desk or task service through the API Worker. Copy stays available without a connection."}
            </p>
            <details className="pt-1">
              <summary className="cursor-pointer font-semibold text-blue">
                Connection setup
              </summary>
              <p className="mt-2">
                On the API Worker, set SUPPORT_WORKSPACE to{" "}
                <code>{workspace}</code>, SUPPORT_ACTIONS_URL to your sandbox
                HTTPS handler and SUPPORT_ACTIONS_TOKEN as a secret. Use
                ORDERS_BASE_URL and ORDERS_TOKEN for order lookups. Reload after
                deploying. See docs/support.md for the request format.
              </p>
            </details>
          </div>
          <p>
            Choose which buttons appear on tickets. Editors must confirm each
            outbound action.
          </p>
          <div className="divide-y divide-blue-tint">
            {(Object.keys(labels) as (keyof typeof labels)[]).map((k) => (
              <label key={k} className="flex items-center gap-3 py-3">
                <input
                  type="checkbox"
                  className="size-4 accent-blue"
                  disabled={busy || (k === "refund" && !settings.manage_refund)}
                  checked={settings.buttons[k]}
                  onChange={(e) => {
                    save(false);
                    set({
                      ...settings,
                      buttons: { ...settings.buttons, [k]: e.target.checked },
                    });
                  }}
                />
                <span>
                  <strong>{labels[k]}</strong>
                  <span className="block text-ink-soft">
                    {
                      {
                        check:
                          "Look up the latest fulfillment status and matching records.",
                        reply:
                          "Send the reviewed text to the customer on this ticket.",
                        task: "Send a follow-up to the connected task system.",
                        refund:
                          "Request a full refund. Requires edit access to both customers and payments.",
                      }[k]
                    }
                  </span>
                  {k === "refund" && !settings.manage_refund && (
                    <span>
                      Only a payments manager can change this setting.
                    </span>
                  )}
                </span>
              </label>
            ))}
          </div>
          <div className="flex items-center gap-4">
            <Button busy={busy} onClick={submit}>
              Save buttons
            </Button>
            {saved && <span role="status">Buttons saved</span>}
          </div>
        </>
      )}
      {problem && <Problem>{problem}</Problem>}
    </Card>
  );
}

export function ReplyEditor({
  text,
  setText,
  locked = false,
}: {
  text: string;
  setText: (value: string) => void;
  locked?: boolean;
}) {
  const [copied, setCopied] = useState<string>();
  const [blocked, setBlocked] = useState(false);
  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(text);
      setBlocked(false);
    } catch {
      setBlocked(true);
    }
  }
  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between">
        <label htmlFor="support-draft" className="font-semibold">
          Reply draft
        </label>
        <Button variant="quiet" disabled={!text.trim()} onClick={copy}>
          {copied === text ? "Copied" : "Copy reply"}
        </Button>
      </div>
      <textarea
        id="support-draft"
        className="block min-h-20 max-h-72 w-full field-sizing-content rounded-md border border-line bg-paper p-2.5 font-normal"
        placeholder="Write or paste a reply here…"
        value={text}
        readOnly={locked}
        onChange={(e) => setText(e.target.value)}
      />
      {blocked && (
        <Problem>
          Clipboard blocked. Select the draft and copy manually.
        </Problem>
      )}
    </div>
  );
}

export function Actions({
  workspace,
  review,
  reply,
  setReply,
  reload,
}: {
  workspace: string;
  review: Review;
  reply: string;
  setReply: (s: string) => void;
  reload: () => void;
}) {
  const [kind, select] = useState<Kind>();
  const [task, setTask] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, problem] = useState("");
  const {
    buttons,
    entry: { ticket: t },
    profile,
    refund,
    mode,
    receipts,
  } = review;
  const demo = mode === "demo";
  const enabled = review.edit && profile && review.ready;
  const text =
    kind === "task" ? task.trim() : kind === "reply" ? reply.trim() : "";
  async function execute() {
    setBusy(true);
    problem("");
    try {
      await request(workspace, {
        action: "execute_action",
        query: t.id,
        approval: { kind, text, confirmed: true, preview: review.preview },
      });
      if (kind === "task") setTask("");
      select(undefined);
    } catch (e) {
      problem((e as Error).message);
      select(undefined);
    } finally {
      setBusy(false);
      reload();
    }
  }
  return (
    <div className="space-y-2 border-t border-line pt-3 text-sm">
      <ReplyEditor text={reply} setText={setReply} locked={busy} />
      <div className="text-xs text-ink-soft">
        {!review.edit
          ? "Read only · Copy the draft to use it elsewhere."
          : !profile
            ? "Customer unavailable · Copy only"
            : demo
              ? "Simulation · Nothing leaves Yaklet"
              : !review.ready
                ? "No connector · Copy only"
                : "Test connector · Review before sending"}
      </div>
      {enabled && !kind && (
        <div className="flex flex-wrap items-center gap-3">
          {buttons.reply && (
            <Button disabled={!reply.trim()} onClick={() => select("reply")}>
              Review reply
            </Button>
          )}
          {buttons.task && (
            <Button variant="plain" onClick={() => select("task")}>
              Create task
            </Button>
          )}
          {buttons.refund && review.finance && refund && (
            <Button
              variant="quiet"
              className="text-red-700"
              onClick={() => select("refund")}
            >
              Refund order
            </Button>
          )}
        </div>
      )}
      {enabled && kind && (
        <div
          className={
            "space-y-3 rounded-xl border p-4 " +
            (kind === "refund"
              ? "border-amber-300 bg-amber-50"
              : "border-blue-tint bg-blue-wash")
          }
        >
          <div className="font-semibold">
            {
              {
                reply: "Review customer reply",
                task: "Review task",
                refund: "Review full refund",
              }[kind]
            }{" "}
            · {t.id}
          </div>
          <div>
            {profile.name ? profile.name + " · " : ""}
            {profile.id} · {t.order}
          </div>
          {kind === "task" ? (
            <label className="block">
              Task for your team
              <textarea
                value={task}
                disabled={busy}
                onChange={(e) => setTask(e.target.value)}
                placeholder="Describe the next step…"
                className="mt-2 block w-full rounded-lg border border-blue-tint bg-paper p-3"
              />
            </label>
          ) : kind === "refund" && refund ? (
            <p>
              Full amount <strong>{money(refund)}</strong> · {refund.id}
              <br />
              Check the current balance and refund eligibility with your
              provider first.
            </p>
          ) : (
            <p className="whitespace-pre-wrap">{text}</p>
          )}
          <div className="flex flex-wrap items-center gap-4">
            <Button
              busy={busy}
              disabled={kind === "refund" ? !refund : !text}
              onClick={execute}
            >
              {demo ? "Simulate " : "Confirm "}
              {kind === "reply" ? "send" : kind === "task" ? "task" : "refund"}
            </Button>
            <Button
              variant="quiet"
              disabled={busy}
              onClick={() => select(undefined)}
            >
              Cancel
            </Button>
          </div>
        </div>
      )}
      {error && <Problem>{error}</Problem>}
      {receipts.length > 0 && (
        <div role="status" className="space-y-1 text-xs text-ink-soft">
          <div>
            {labels[receipts[0].kind]} · {receipts[0].state} ·{" "}
            {new Date(receipts[0].stamp).toLocaleString()}
          </div>
          <details>
            <summary className="cursor-pointer py-1 font-medium hover:text-ink">
              Recent activity ({receipts.length})
            </summary>
            {receipts.map((r, i) => (
              <div key={i}>
                {labels[r.kind]} · {r.state} ·{" "}
                {new Date(r.stamp).toLocaleString()} · {r.actor}
              </div>
            ))}
          </details>
        </div>
      )}
    </div>
  );
}
