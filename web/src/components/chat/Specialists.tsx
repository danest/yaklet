import { messagePath } from "#/lib/links";
import { draftSuggestion } from "#/lib/support";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Button, Problem } from "#/components/ui";
import { lookup, unchanged, type Snapshot } from "#/lib/reviewSupport";
import { ReviewSupport } from "./ReviewSupport";
import { ReviewMemory } from "./ReviewMemory";
import { ReviewLibrary } from "./ReviewLibrary";
import {
  modes,
  type ReviewMode,
  candidates,
  evidence,
  reviewerSelection,
  saveMemory,
  compareDecisions,
  memoryScope,
  assignment,
  citations,
  type Reference,
  verifyReferences,
  fields,
  expand,
  fits,
  reviewable,
} from "#/lib/review";
import { runtimeName, type Message } from "#/lib/protocol";
import { typingKey, type Chat, type ChatState } from "#/lib/chat";
import {
  eligibleAgents,
  answer,
  promptFor,
  askPrivately,
  type Review,
} from "#/lib/specialists";

const ChatDraft = lazy(() =>
  import("../support/ChatDraft").then(({ ChatDraft }) => ({
    default: ChatDraft,
  })),
);
export function Specialists({
  chat,
  state,
  source,
}: {
  chat: Chat;
  state: ChatState;
  source: Message;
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
          source={source}
          seed={source.body}
          close={() => show(false)}
        />
      )}
    </>
  );
}
export function ReviewDialog({
  source: initial,
  initialMode = "Ask",
  chat,
  state,
  seed,
  close,
}: {
  chat: Chat;
  state: ChatState;
  source: Message;
  seed: string;
  initialMode?: "Ask" | "Draft";
  close: () => void;
}) {
  const [source] = useState(initial);
  const dialog = useRef<HTMLDialogElement>(null);

  const [question, edit] = useState(seed);
  const [template, pick] = useState<Reference>();
  const [values, fill] = useState<Record<string, string>>({});
  const instruction = template ? expand(template.doc.body, values) : "";
  const incomplete =
    template &&
    (template.doc.warnings.length > 0 ||
      fields(template.doc.body).some(
        (k) => !Object.hasOwn(values, k) || !values[k].trim(),
      ));
  const [reviews, set] = useState<Review[]>([]);
  const [error, problem] = useState("");
  const [busy, wait] = useState(false);
  const [copied, copy] = useState("");
  const [draft, setDraft] = useState<string>();
  const [owner] = useState(state.me);
  const alive = useRef(false);
  const current = () =>
    alive.current && owner === chat.get().me && reviewable(chat.get(), source);
  const agents = eligibleAgents(state);
  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    alive.current = true;
    return () => {
      alive.current = false;
      el.close();
    };
  }, []);
  const [batch] = useState(() => crypto.randomUUID().slice(0, 8));
  const [available] = useState(() => candidates(state, source));
  const [mode, switchMode] = useState<ReviewMode>(initialMode);
  const selectionFor = (workflow: ReviewMode) =>
    reviewerSelection(
      chat.workspaceId,
      owner!,
      source.channel_id,
      workflow,
      agents.map((a) => a.user_id),
    );
  const [selection, setSelection] = useState(() => selectionFor(initialMode));
  const { key: preferenceKey, chosen, saved, unavailable } = selection;
  const drafting = mode === "Draft";
  const single = drafting || mode === "Summarize";
  const comparing = mode === "Compare";
  const summary = mode === "Summarize";
  const [included, include] = useState<number[]>([]);
  const [doc, attach] = useState<Reference>();
  const selected = available.filter((m) => included.includes(m.id));
  const context = evidence(selected, state.people, doc);
  const valid = () =>
    current() && selected.every((m) => reviewable(chat.get(), m));
  const [looking, checking] = useState(false);
  const matches =
    saved.length > 0 && JSON.stringify(saved) === JSON.stringify(chosen);
  const purpose = {
    Ask: "questions",
    Draft: "customer drafts",
    Summarize: "summaries",
    Compare: "comparisons",
  }[mode];
  function changeDefault(clear: boolean) {
    try {
      saveMemory(
        preferenceKey,
        clear ? "" : comparing ? JSON.stringify(chosen) : chosen[0],
      );
      setSelection((prev) => ({
        ...prev,
        saved: clear ? [] : chosen,
        unavailable: false,
      }));
      problem("");
    } catch {
      problem("Could not save this selection on your device.");
    }
  }
  const recipients = chosen.every((id) => agents.some((a) => a.user_id === id));
  const replies = reviews.map((r) =>
    answer(state.messages[r.channel] ?? [], state.me!, r.agent, r.prompt),
  );
  const comparison =
    comparing &&
    !busy &&
    reviews.length === chosen.length &&
    compareDecisions(
      replies.map((r) => (r?.work?.state === "done" ? r.body : "")),
    );
  const [record, link] = useState<Snapshot>();
  const [note, remember] = useState("");
  const scope =
    (mode === "Ask" || drafting) &&
    chosen.length === 1 &&
    state.me === owner &&
    owner
      ? memoryScope(chat.workspaceId, owner, source.channel_id, chosen[0])
      : "";
  function clearExtras() {
    checking(false);
    link(undefined);
    remember("");
  }
  function select(ids: string[]) {
    clearExtras();
    setSelection((prev) => ({ ...prev, chosen: ids }));
  }
  const [customerReply, prepared] = useState<string>();
  const result = drafting ? replies[0] : undefined;
  useEffect(() => {
    if (result?.work?.state === "done" && result.body.trim())
      prepared(result.body);
  }, [result]);
  const prompts = chosen.map((id, i) => ({
    id,
    text: promptFor(
      assignment(mode, i, instruction),
      [
        summary ? "" : question.trim(),
        context,
        scope && record
          ? record.text + "\nChecked " + new Date(record.checked).toISOString()
          : "",
        scope && note ? "My preference: " + note : "",
      ]
        .filter(Boolean)
        .join("\n\n"),
      batch,
      summary,
    ),
  }));
  const tooLong = prompts.some((p) => !fits(p.text));
  async function send() {
    wait(true);
    let sent = 0;
    problem("");
    try {
      for (const { id, text: prompt } of prompts) {
        if (!valid()) throw Error("Source changed. Reopen this review.");
        const review = await askPrivately(
          chat,
          id,
          prompt,
          valid,
          async (agent) => {
            await verifyReferences(
              chat.workspaceId,
              [template, doc].filter((d): d is Reference => !!d),
              agent,
            );
            if (scope && record) {
              const latest = await lookup(
                chat.workspaceId,
                agent,
                record.query,
              );
              if (!unchanged(record, latest))
                throw Error(
                  "Support data changed. Refresh and review before sending.",
                );
            }
          },
        );
        sent++;
        set((list) => [...list, review]);
      }
    } catch (e) {
      link(undefined);
      problem(
        (e as Error).message +
          (record
            ? " Support status unknown. Last checked " +
              new Date(record.checked).toLocaleTimeString() +
              "."
            : "") +
          (sent
            ? " Check the agent DMs for requests already sent."
            : " Nothing was sent."),
      );
    } finally {
      wait(false);
    }
  }
  if (customerReply !== undefined)
    return (
      <Suspense fallback={null}>
        <ChatDraft
          workspace={chat.workspaceId}
          body={customerReply}
          ticketHint={record?.query.ticket ?? draftSuggestion(question).ticket}
          close={close}
        />
      </Suspense>
    );
  return createPortal(
    <dialog
      data-desk
      ref={dialog}
      aria-label="Private agent review"
      onCancel={close}
      onClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => e.stopPropagation()}
      style={
        comparing && reviews.length ? { width: "min(1060px,94vw)" } : undefined
      }
      className="m-auto max-h-[90dvh] w-[min(610px,94vw)] space-y-3 overflow-y-auto rounded-xl bg-paper p-4 text-sm text-ink shadow-xl backdrop:bg-slate-950/40"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-base font-semibold">Private agent review</h2>
        <Button variant="quiet" onClick={close}>
          Close
        </Button>
      </div>
      <p className="text-xs text-ink-soft">
        Replies stay in your agent DMs until shared. Older hosts may reuse DM
        history. Agents can have their own tools.
      </p>
      {reviews.length === 0 ? (
        <fieldset disabled={busy} className="min-w-0 space-y-2.5">
          <div
            className="flex flex-wrap gap-1"
            role="group"
            aria-label="Review mode"
          >
            {modes.map((m) => (
              <button
                type="button"
                key={m}
                aria-pressed={m === mode}
                className="cursor-pointer rounded-md px-3 py-1 font-semibold aria-pressed:bg-blue-wash aria-pressed:text-blue"
                onClick={() => {
                  if (mode === m) return;
                  switchMode(m);
                  include(m === "Summarize" ? available.map((a) => a.id) : []);
                  clearExtras();
                  setSelection(selectionFor(m));
                  pick(undefined);
                  attach(undefined);
                  problem("");
                }}
              >
                {m}
              </button>
            ))}
          </div>
          {drafting && (
            <p>
              Choose one agent. You can edit and copy the draft or link a ticket
              before sending. Nothing posts to the thread.
            </p>
          )}
          {comparing && (
            <p>
              Choose two or three agents. End your question with one proposed
              action to compare their recommendations.
            </p>
          )}
          {summary ? (
            <p>
              Summarize {selected.length} selected messages with decisions,
              questions, owners and source links.
            </p>
          ) : (
            <>
              <ReviewLibrary
                key={mode}
                workspace={chat.workspaceId}
                item={template}
                choose={(v) => {
                  pick(v);
                  fill({});
                }}
                values={values}
                update={fill}
              />
              <label className="block font-semibold">
                {drafting ? "Customer request and background" : "Question"}
                <textarea
                  className="mt-1 block min-h-20 w-full rounded-md border border-field p-2 font-normal"
                  value={question}
                  maxLength={2500}
                  onChange={(e) => edit(e.target.value)}
                />
              </label>
              {question.length > 2500 && (
                <Problem>Shorten the question to 2,500 characters.</Problem>
              )}
            </>
          )}
          <details className="space-y-2">
            <summary className="cursor-pointer font-semibold text-blue">
              Context · {selected.length} messages{doc ? " + 1 document" : ""}
            </summary>
            <p className="text-xs text-ink-soft">
              Selected text is added to the question. Files are excluded.
            </p>
            {available.map((m) => (
              <label
                className="flex items-start gap-2 wrap-anywhere"
                key={m.id}
              >
                <input
                  type="checkbox"
                  className="mt-1 accent-blue"
                  checked={included.includes(m.id)}
                  onChange={(e) =>
                    include(
                      e.target.checked
                        ? [...included, m.id]
                        : included.filter((i) => i !== m.id),
                    )
                  }
                />
                <span>
                  <strong>{state.people[m.author_id]?.name}</strong> {m.body}
                </span>
              </label>
            ))}
            {!summary && (
              <ReviewLibrary
                key={mode + "-doc"}
                document
                workspace={chat.workspaceId}
                item={doc}
                choose={attach}
              />
            )}
          </details>
          {!recipients && (
            <Problem>
              An agent is unavailable.{" "}
              <button className="underline" onClick={() => select([])}>
                Clear selection
              </button>
            </Problem>
          )}
          <div className="space-y-1">
            {agents.map((a) => {
              const id = a.user_id,
                index = chosen.indexOf(id);
              return (
                <label
                  key={id}
                  className="flex items-center gap-3 rounded-md bg-ground px-2 py-2"
                >
                  <input
                    type={single ? "radio" : "checkbox"}
                    name="review-agent"
                    className="size-4 shrink-0 accent-blue"
                    checked={index >= 0}
                    disabled={!single && index < 0 && chosen.length >= 3}
                    onChange={() =>
                      single
                        ? select([id])
                        : select(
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
                    {comparing
                      ? [runtimeName(a.agent!.runtime), a.agent!.model]
                          .filter(Boolean)
                          .join(" · ")
                      : single
                        ? index < 0
                          ? "Available"
                          : drafting
                            ? "Customer draft"
                            : "Summarize"
                        : ([
                            "Check evidence",
                            "Challenge assumptions",
                            "Draft a reply",
                          ][index] ?? "Available")}
                  </span>
                </label>
              );
            })}
          </div>
          {unavailable && (
            <div className="flex flex-wrap items-center gap-2 text-xs text-ink-soft">
              Saved choice unavailable. Choose manually or
              <button
                type="button"
                className="cursor-pointer underline"
                onClick={() => changeDefault(true)}
              >
                clear default
              </button>
            </div>
          )}
          {recipients &&
            (comparing ? chosen.length >= 2 : chosen.length === 1) && (
              <label className="flex cursor-pointer items-center gap-2 text-xs text-ink-soft">
                <input
                  type="checkbox"
                  className="accent-blue"
                  checked={matches}
                  onChange={(e) => changeDefault(!e.target.checked)}
                />
                {comparing ? (
                  "Use this team by default in this channel"
                ) : (
                  <>Default for {purpose} in this workspace</>
                )}
                <span className="ml-auto">This device</span>
              </label>
            )}
          {scope && (
            <ReviewSupport
              key={scope + "-lookup"}
              chat={chat}
              id={chosen[0]}
              seed={source.body}
              record={record}
              checking={checking}
              change={(v) => {
                link(v);
                problem("");
              }}
            />
          )}
          {scope && (
            <ReviewMemory
              key={scope}
              scope={scope}
              agent={state.people[chosen[0]]?.name ?? "agent"}
              channel={
                state.channels.find((c) => c.id === source.channel_id)?.name ??
                ""
              }
              value={note}
              include={remember}
            />
          )}
          {prompts.length > 0 && (
            <details className="space-y-2">
              <summary className="cursor-pointer text-blue">
                Preview outgoing DMs
              </summary>
              {prompts.map((p) => (
                <div key={p.id}>
                  <strong>{state.people[p.id]?.name}</strong>
                  <p className="whitespace-pre-wrap wrap-anywhere">{p.text}</p>
                </div>
              ))}
            </details>
          )}
          <p className="text-xs text-ink-soft">
            Review what you share with each agent’s model provider.
          </p>
          {tooLong && (
            <Problem>
              Shorten the question or context. DMs allow 4,000 characters.
            </Problem>
          )}
          <Button
            busy={busy}
            disabled={
              !recipients ||
              looking ||
              tooLong ||
              !!doc?.doc.warnings.length ||
              incomplete ||
              !reviewable(state, source) ||
              (summary
                ? !selected.length
                : question.length > 2500 || !question.trim()) ||
              (comparing ? chosen.length < 2 : !chosen.length)
            }
            onClick={send}
          >
            {drafting
              ? "Draft customer reply"
              : summary
                ? "Summarize privately"
                : comparing
                  ? "Compare answers"
                  : "Ask privately"}
          </Button>
        </fieldset>
      ) : (
        <>
          {comparison && (
            <p role="status" className="font-semibold">
              {comparison}
            </p>
          )}
          <p className="rounded-lg bg-blue-wash p-3 whitespace-pre-wrap wrap-anywhere">
            {summary
              ? "Thread summary · " + selected.length + " messages"
              : question}
          </p>
          <div
            className={
              comparing
                ? "grid gap-4 grid-cols-[repeat(auto-fit,minmax(min(100%,275px),1fr))]"
                : "space-y-4"
            }
          >
            {reviews.map((r, i) => {
              const reply = replies[i];
              const done = reply?.work?.state === "done";
              const refs = citations(reply?.body ?? "", selected);
              return (
                <div
                  key={r.channel}
                  className="min-w-0 space-y-2 border-t border-line pt-3"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <strong className="wrap-anywhere" dir="auto">
                      {r.name}
                    </strong>
                    <span className="text-xs text-ink-soft">
                      {comparing
                        ? [runtimeName(r.runtime), r.model]
                            .filter(Boolean)
                            .join(" · ")
                        : drafting
                          ? "Customer draft"
                          : summary
                            ? "Summary"
                            : ["Evidence", "Second opinion", "Customer draft"][
                                i
                              ]}
                    </span>
                    {!drafting && done && draft === undefined && (
                      <Button
                        variant="quiet"
                        onClick={() =>
                          setDraft(
                            summary
                              ? [
                                  reply.body,
                                  ...refs.numbers.map(
                                    (n) =>
                                      "[" +
                                      n +
                                      "] " +
                                      location.origin +
                                      messagePath(
                                        chat.workspaceId,
                                        selected[n - 1],
                                      ),
                                  ),
                                ].join("\n")
                              : reply.body,
                          )
                        }
                      >
                        Edit for thread
                      </Button>
                    )}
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
                  <p
                    className="whitespace-pre-wrap wrap-anywhere"
                    role="status"
                  >
                    {reply?.body ||
                      reply?.work?.state ||
                      "Waiting for the agent… Check its DM for updates."}
                  </p>
                  {(summary || (comparing && selected.length > 0)) && done && (
                    <div className="space-y-1 text-xs">
                      {refs.invalid && (
                        <Problem>
                          Missing or invalid citations. Verify the answer before
                          sharing.
                        </Problem>
                      )}
                      {refs.numbers.map((n) => {
                        const m = selected[n - 1];
                        return (
                          <a
                            className="block truncate text-blue hover:underline"
                            key={n}
                            href={messagePath(chat.workspaceId, m)}
                            target="_blank"
                            rel="noreferrer"
                          >
                            [{n}] {state.people[m.author_id]?.name} · {m.body}
                          </a>
                        );
                      })}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
          {draft !== undefined && (
            <div className="space-y-2">
              <label className="block font-semibold">
                Public thread reply
                <textarea
                  autoFocus
                  className="mt-1 w-full min-h-28 rounded-md border border-field p-2 font-normal"
                  value={draft}
                  onChange={(e) => setDraft(e.target.value)}
                />
              </label>
              <p className="text-xs text-ink-soft">
                Check for private details and mentions. This will post as you in
                #{state.channels.find((c) => c.id === source.channel_id)?.name}.
              </p>
              {!fits(draft) && (
                <Problem>Shorten your reply to 4,000 characters.</Problem>
              )}
              <Button
                disabled={!draft.trim() || !fits(draft)}
                onClick={() => {
                  const parent = source.parent_id ?? source.id;
                  if (
                    !fits(draft) ||
                    !valid() ||
                    chat.get().attachments[typingKey(source.channel_id, parent)]
                      ?.length ||
                    !chat.send(source.channel_id, draft, parent)
                  )
                    return problem(
                      "Check the original message and clear pending attachments before sharing.",
                    );
                  close();
                }}
              >
                Post to thread
              </Button>
              <Button variant="quiet" onClick={() => setDraft(undefined)}>
                Discard
              </Button>
            </div>
          )}
        </>
      )}
      {error && <Problem>{error}</Problem>}
    </dialog>,
    document.body,
  );
}
