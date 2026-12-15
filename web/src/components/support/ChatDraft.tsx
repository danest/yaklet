import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Button, Problem } from "#/components/ui";
import { type Case, draftSuggestion, request } from "#/lib/support";
import { ReplyEditor } from "./Actions";
import { Conversation } from "./Tickets";

// This state belongs to the reviewer. It never enters the chat composer,
// thread, persisted drafts, message events or the agent context.
export function ChatDraft({
  workspace,
  body,
  close,
}: {
  workspace: string;
  body: string;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [suggestion] = useState(() => draftSuggestion(body));
  const [reply, setReply] = useState(suggestion.text);
  const [query, setQuery] = useState(suggestion.ticket);
  const [entry, link] = useState<Case>();
  const [error, problem] = useState("");
  const [busy, wait] = useState(false);
  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    return () => el.close();
  }, []);
  async function lookup() {
    wait(true);
    problem("");
    try {
      const ticket = await request<Case>(workspace, {
        action: "ticket",
        query: query.trim(),
      });
      if (ticket.ticket?.id !== query.trim())
        throw Error("Ticket unavailable.");
      link(ticket);
    } catch (e) {
      problem((e as Error).message);
    } finally {
      wait(false);
    }
  }
  return createPortal(
    <dialog
      ref={dialog}
      aria-label="Private reply draft"
      onCancel={close}
      onKeyDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
      className="m-auto max-h-[92dvh] w-[min(680px,94vw)] overflow-y-auto rounded-2xl bg-canvas text-sm text-ink shadow-xl backdrop:bg-slate-950/40"
    >
      <header className="sticky top-0 z-10 flex items-center gap-3 border-b border-blue-tint bg-paper px-5 py-4">
        <div className="mr-auto">
          <h2 className="text-lg font-bold">Private reply draft</h2>
          <p className="text-xs text-ink-soft">
            Only you can see these edits. Nothing is posted to chat.
          </p>
        </div>
        <Button variant="plain" onClick={close}>
          Close
        </Button>
      </header>
      <div className="space-y-4 bg-blue-wash p-4 sm:p-5">
        {entry ? (
          <>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <strong>Linked to {entry.ticket.id}</strong>
              <Button variant="quiet" onClick={() => link(undefined)}>
                Change ticket
              </Button>
            </div>
            <Conversation
              key={entry.ticket.id}
              workspace={workspace}
              entry={entry}
              chatDraft={{ reply, setReply }}
            />
          </>
        ) : (
          <>
            <div className="space-y-2 rounded-xl bg-paper p-4">
              {suggestion.text === body.trim().replace(/\r\n?/g, "\n") && (
                <p className="text-xs text-ink-soft">
                  This is the full agent answer. Remove any internal notes
                  before sharing.
                </p>
              )}
              <ReplyEditor text={reply} setText={setReply} />
            </div>
            <form
              className="space-y-2"
              onSubmit={(e) => {
                e.preventDefault();
                void lookup();
              }}
            >
              <label htmlFor="support-ticket-id" className="font-semibold">
                Link a support ticket
              </label>
              <p className="text-ink-soft">
                Check the recipient and order before using any connected
                actions.
              </p>
              <div className="flex flex-wrap gap-3">
                <input
                  id="support-ticket-id"
                  disabled={busy}
                  className="min-h-10 min-w-0 flex-1 rounded-lg border border-blue-tint bg-paper px-3"
                  placeholder="Ticket ID, e.g. T-412"
                  value={query}
                  maxLength={96}
                  onChange={(e) => {
                    problem("");
                    setQuery(e.target.value);
                  }}
                />
                <Button busy={busy} disabled={!query.trim()}>
                  Load ticket
                </Button>
              </div>
              {error && <Problem>{error}</Problem>}
            </form>
          </>
        )}
      </div>
    </dialog>,
    document.body,
  );
}
