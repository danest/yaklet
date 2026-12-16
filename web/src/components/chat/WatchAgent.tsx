import { useEffect, useRef, useState } from "react";
import type { Chat, ChatState, Thread } from "#/lib/chat";
import { nextClaim, type Watch, guidance } from "#/lib/reviewer";
import { client, type Full } from "#/lib/knowledge";
import {
  eligibleAgents,
  answer,
  promptFor,
  askPrivately,
  type Review,
} from "#/lib/specialists";
import { Button, Problem } from "#/components/ui";
import { input } from "#/lib/workflows";

export function WatchAgent({
  expanded,
  state,
  chat,
  thread,
  watch,
}: {
  expanded: boolean;
  state: ChatState;
  chat: Chat;
  thread: Thread;
  watch: Watch;
}) {
  const [armed, set] = useState<{ id: string; after: number }>();
  const [agent, choose] = useState("");
  const [error, problem] = useState("");
  const [review, show] = useState<
    Review & { parent: number; version: number }
  >();
  const [working, busy] = useState(false);
  const alive = useRef(false);
  const sent = useRef(false);
  const agents = eligibleAgents(state);
  const hit =
    armed && nextClaim(thread.replies, armed.after, watch.phrase, armed.id);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  useEffect(() => {
    if (!armed || !hit || sent.current) return;
    sent.current = true;
    set(undefined);
    busy(true);
    const stillCurrent = () => {
      const current = chat.get().thread;
      return (
        alive.current &&
        current?.channel_id === thread.channel_id &&
        current.parent_id === thread.parent_id &&
        current.replies.some((m) => m.id === hit.id && m.body === hit.body)
      );
    };
    async function check() {
      const doc = await client(chat.workspaceId, "company")<Full>("read", {
        id: watch.doc,
      });
      const text = guidance(doc);
      if (!text) throw Error("Review skipped. Check the policy source first.");
      if (!stillCurrent()) return;
      const prompt = promptFor(
        "Check whether the statement contradicts the policy. Explain the evidence briefly.",
        JSON.stringify({
          policy: text,
          version: doc.version,
          statement: hit!.body,
        }),
        crypto.randomUUID().slice(0, 8),
      );
      const result = await askPrivately(chat, armed!.id, prompt, stillCurrent);
      if (alive.current)
        show({ ...result, parent: hit!.id, version: doc.version });
    }
    void check()
      .catch((e) => problem(e.message))
      .finally(() => busy(false));
  }, [hit, armed, chat, thread, watch]);
  if (working) return <p role="status">Checking the latest policy…</p>;
  if (review) {
    const response = answer(
      state.messages[review.channel] ?? [],
      state.me!,
      review.agent,
      review.prompt,
    );
    return (
      <div className="mt-2 space-y-2 rounded-xl border border-blue-tint p-3">
        <div className="flex flex-wrap justify-between gap-2">
          <strong>{review.name} · Private review</strong>
          <Button variant="quiet" onClick={() => show(undefined)}>
            Dismiss
          </Button>
        </div>
        <div className="text-xs text-ink-soft">
          Reply #{review.parent} · Policy v{review.version}
        </div>
        <p role="status" className="wrap-anywhere">
          {response?.body ||
            response?.work?.state ||
            "Check the agent’s DM for updates."}
        </p>
      </div>
    );
  }
  if (armed)
    return (
      <div className="flex flex-wrap items-center justify-between gap-2 pb-2">
        <span>
          {state.people[armed.id]?.name} will check the next match once.
        </span>
        <Button variant="quiet" onClick={() => set(undefined)}>
          Stop
        </Button>
      </div>
    );
  if ((!expanded || !agents.length) && !error) return null;
  return (
    <details className="pb-2" open={error ? true : undefined}>
      <summary className="min-h-7 cursor-pointer text-blue">
        Ask an agent on the next match
      </summary>
      <p className="my-2 text-ink-soft">
        While this thread is open, send one new matching text reply and the
        current Company guidance to your agent’s DM and model provider. Use only
        with trusted participants. The watch then stops.
      </p>
      <div className="flex flex-wrap gap-2">
        <select
          aria-label="Review agent"
          className={input + " max-w-full flex-1"}
          value={agent}
          onChange={(e) => choose(e.target.value)}
        >
          <option value="">Choose an agent</option>
          {agents.map((a) => (
            <option key={a.user_id} value={a.user_id}>
              {a.name}
            </option>
          ))}
        </select>
        <Button
          disabled={
            !agents.some((a) => a.user_id === agent) ||
            state.connection !== "open"
          }
          onClick={() => {
            sent.current = false;
            problem("");
            set({
              id: agent,
              after: Math.max(
                thread.parent_id,
                ...thread.replies.map((m) => m.id),
              ),
            });
          }}
        >
          Watch once
        </Button>
      </div>
      {error && <Problem>{error}</Problem>}
    </details>
  );
}
