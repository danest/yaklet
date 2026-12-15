import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Button, Problem } from "#/components/ui";
import { type Chat, type ChatState } from "#/lib/chat";
import { eligibleAgents, answer, promptFor } from "#/lib/specialists";

type Review = { agent: string; name: string; prompt: string; channel: string };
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
        className="cursor-pointer font-semibold text-blue hover:underline"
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
        const { id: channel } = await chat.openDirect([id]);
        const fresh = chat.get();
        const agent = eligibleAgents(fresh).find((p) => p.user_id === id);
        if (
          !agent ||
          fresh.connection !== "open" ||
          fresh.attachments[channel]?.length ||
          fresh.pending.some((p) => p.channel_id === channel) ||
          fresh.newer[channel]
        )
          throw Error(
            "Check the agent is online and clear pending files or messages in its DM.",
          );
        const prompt = promptFor(
          [
            "Check the evidence and propose a next step.",
            "Independently challenge the claim and flag any unsupported conclusion.",
            "Draft a customer-facing answer without internal details.",
          ][i],
          question,
          batch,
        );
        chat.loadHistory(channel);
        if (!chat.send(channel, prompt))
          throw Error("Could not send the question.");
        set((list) => [
          ...list,
          { channel, agent: id, name: agent.name, prompt },
        ]);
      }
    } catch (e) {
      problem((e as Error).message);
    } finally {
      wait(false);
    }
  }
  return createPortal(
    <dialog
      ref={dialog}
      aria-label="Private agent review"
      onCancel={close}
      onKeyDown={(e) => e.stopPropagation()}
      className="m-auto max-h-[90dvh] w-[min(610px,94vw)] space-y-4 overflow-y-auto rounded-2xl bg-paper p-6 text-sm text-ink shadow-xl backdrop:bg-slate-950/40"
    >
      <div className="flex items-center justify-between">
        <h2 className="text-xl font-bold">Private agent review</h2>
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
                  className="flex items-center gap-3 rounded-lg border border-line p-3"
                >
                  <input
                    type="checkbox"
                    className="size-4 accent-blue"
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
                  <strong>{a.name}</strong>
                  <span className="ml-auto text-ink-soft">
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
                  <strong>{r.name}</strong>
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
