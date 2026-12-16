import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Button, Problem } from "#/components/ui";
import { type Chat, type ChatState } from "#/lib/chat";
import {
  eligibleAgents,
  answer,
  promptFor,
  askPrivately,
  type Review,
} from "#/lib/specialists";

export function Specialists({
  chat,
  state,
  seed,
}: {
  chat: Chat;
  state: ChatState;
  seed: string;
}) {
  const [open, show] = useState(false);
  if (!open && !eligibleAgents(state).length) return null;
  return (
    <>
      <button
        className="min-h-9 cursor-pointer rounded-md px-1 font-semibold text-blue hover:bg-blue-tint"
        onClick={() => show(true)}
      >
        Ask agents
      </button>
      {open && (
        <ReviewDialog
          state={state}
          chat={chat}
          seed={seed}
          close={() => show(false)}
        />
      )}
    </>
  );
}
function ReviewDialog({
  chat,
  state,
  seed,
  close,
}: {
  chat: Chat;
  state: ChatState;
  seed: string;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [chosen, select] = useState<string[]>([]);
  const [question, edit] = useState(seed.slice(0, 2500));
  const [reviews, set] = useState<Review[]>([]);
  const [error, problem] = useState("");
  const [busy, wait] = useState(false);
  const [copied, copy] = useState("");
  const agents = eligibleAgents(state);
  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    return () => el.close();
  }, []);
  async function send() {
    wait(true);
    problem("");
    const batch = crypto.randomUUID().slice(0, 8);
    try {
      for (const [i, id] of chosen.entries()) {
        const prompt = promptFor(
          [
            "Check the evidence and propose a next step.",
            "Independently challenge the claim and flag any unsupported conclusion.",
            "Draft a customer-facing answer without internal details.",
          ][i],
          question,
          batch,
        );
        const review = await askPrivately(chat, id, prompt);
        set((list) => [...list, review]);
      }
    } catch (e) {
      problem((e as Error).message);
    } finally {
      wait(false);
    }
  }
  return createPortal(
    <dialog
      data-desk
      ref={dialog}
      aria-label="Private agent review"
      onCancel={close}
      onKeyDown={(e) => e.stopPropagation()}
      className="m-auto max-h-[90dvh] w-[min(610px,94vw)] space-y-4 overflow-y-auto rounded-xl bg-paper p-4 text-sm text-ink shadow-xl backdrop:bg-slate-950/40"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-base font-semibold">Private agent review</h2>
        <Button variant="quiet" onClick={close}>
          Close
        </Button>
      </div>
      <p className="text-ink-soft">
        Each agent gets the question in a separate DM. Only you see the answers
        here.
      </p>
      {reviews.length === 0 ? (
        <fieldset disabled={busy} className="space-y-4">
          <label className="block font-semibold">
            Question
            <textarea
              className="mt-2 block min-h-28 w-full rounded-lg border border-field p-3 font-normal"
              value={question}
              maxLength={2500}
              onChange={(e) => edit(e.target.value)}
            />
          </label>
          <div className="space-y-2">
            {agents.map((a) => {
              const id = a.user_id,
                index = chosen.indexOf(id);
              return (
                <label
                  key={id}
                  className="flex items-center gap-3 rounded-md bg-ground px-2 py-2"
                >
                  <input
                    type="checkbox"
                    className="size-4 shrink-0 accent-blue"
                    checked={index >= 0}
                    disabled={index < 0 && chosen.length >= 3}
                    onChange={() =>
                      select(
                        index >= 0
                          ? chosen.filter((k) => k !== id)
                          : [...chosen, id],
                      )
                    }
                  />
                  <strong className="min-w-0 wrap-anywhere" dir="auto">
                    {a.name}
                  </strong>
                  <span className="ml-auto max-w-[52%] text-right text-ink-soft wrap-anywhere">
                    {[
                      "Check evidence",
                      "Challenge assumptions",
                      "Draft a reply",
                    ][index] ?? "Available"}
                  </span>
                </label>
              );
            })}
          </div>
          <p className="text-xs text-ink-soft">
            Review the text before sharing with the agents’ model providers.
            Each receives the question and its own role. No other messages are
            forwarded.
          </p>
          <Button
            busy={busy}
            disabled={!question.trim() || !chosen.length}
            onClick={send}
          >
            Ask privately
          </Button>
        </fieldset>
      ) : (
        <>
          <p className="rounded-xl bg-blue-wash p-4 whitespace-pre-wrap wrap-anywhere">
            {question}
          </p>
          {reviews.map((r, i) => {
            const reply = answer(
              state.messages[r.channel] ?? [],
              state.me!,
              r.agent,
              r.prompt,
            );
            const done = reply?.work?.state === "done";
            return (
              <div
                key={r.channel}
                className="space-y-2 border-t border-line pt-4"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <strong className="wrap-anywhere" dir="auto">
                    {r.name}
                  </strong>
                  <span className="text-xs text-ink-soft">
                    {["Evidence", "Second opinion", "Customer draft"][i]}
                  </span>
                  {done && (
                    <Button
                      variant="quiet"
                      className="ml-auto"
                      onClick={async () => {
                        try {
                          await navigator.clipboard.writeText(reply.body);
                          copy(r.agent);
                        } catch {
                          problem("Select the response to copy it.");
                        }
                      }}
                    >
                      {copied === r.agent ? "Copied" : "Copy"}
                    </Button>
                  )}
                </div>
                <p className="whitespace-pre-wrap wrap-anywhere" role="status">
                  {reply?.body ||
                    reply?.work?.state ||
                    "Waiting for the agent… Check its DM for updates."}
                </p>
              </div>
            );
          })}
        </>
      )}
      {error && <Problem>{error}</Problem>}
    </dialog>,
    document.body,
  );
}
