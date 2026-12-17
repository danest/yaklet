import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Button, Problem } from "../ui";
import type { Chat } from "#/lib/chat";
import { channelTitle, useChat } from "#/lib/chat";
import type { Message } from "#/lib/protocol";
import { ReviewDialog } from "./Specialists";
import { reviewable } from "#/lib/review";
import { eligibleAgents } from "#/lib/specialists";
import { Later } from "./Schedule";
import { team } from "#/lib/team";
import { messagePath } from "#/lib/links";
export default function MessageTools({
  chat,
  message,
  quote,
  close,
}: {
  chat: Chat;
  message: Message;
  quote: string;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null),
    state = useChat(chat);
  const [to, set] = useState(""),
    [error, fail] = useState("");
  const [asking, ask] = useState<"Ask" | "Draft">();
  const [later, schedule] = useState(false);
  const [mode, change] = useState("");
  async function update(action: string) {
    try {
      const r = await team<{ mode: string }>(chat.workspaceId, "inbox", {
        action,
        id: message.id,
        channel: message.channel_id,
      });
      change(r.mode);
      if (action === "unread") done("Marked unread in Inbox.");
    } catch (e) {
      fail(String(e));
    }
  }
  useEffect(() => {
    void update("status");
  }, []);
  const url = location.origin + messagePath(chat.workspaceId, message);
  const targets = state.channels.filter(
    (c) => !c.archived && !state.left.has(c.id) && !c.shared_with?.length,
  );
  useEffect(() => {
    const d = dialog.current!;
    d.showModal();
    return () => d.close();
  }, []);
  function done(text: string) {
    chat.showNotice(text);
    close();
  }
  if (asking)
    return (
      <ReviewDialog
        chat={chat}
        state={state}
        source={message}
        initialMode={asking}
        seed={quote || message.body}
        close={close}
      />
    );
  if (later)
    return (
      <Later
        chat={chat}
        channel={message.channel_id}
        target={message.id}
        onDoneCancel={close}
        onDone={close}
      />
    );
  return createPortal(
    <dialog
      ref={dialog}
      data-desk
      aria-label="Message actions"
      onCancel={close}
      onClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => e.stopPropagation()}
      className="m-auto w-[min(94vw,410px)] max-h-[88dvh] space-y-3 overflow-auto rounded-xl bg-paper p-4 text-ink shadow-xl backdrop:bg-black/35"
    >
      <header className="flex items-center justify-between">
        <strong className="text-sm">Message actions</strong>
        <Button variant="quiet" onClick={close}>
          Close
        </Button>
      </header>
      {reviewable(state, message) && eligibleAgents(state).length > 0 && (
        <div className="flex flex-wrap gap-2">
          <Button variant="plain" onClick={() => ask("Ask")}>
            {quote ? "Ask privately about selection" : "Ask privately"}
          </Button>
          <Button variant="plain" onClick={() => ask("Draft")}>
            Draft customer reply
          </Button>
        </div>
      )}
      <div className="flex items-center gap-2">
        <input
          aria-label="Message link"
          className="min-w-0 flex-1 rounded-md bg-ground p-2"
          readOnly
          value={url}
          onFocus={(e) => e.target.select()}
        />
        <Button
          variant="plain"
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(url);
              done("Link copied.");
            } catch {
              fail("Select the link to copy it manually.");
            }
          }}
        >
          Copy link
        </Button>
      </div>
      <p className="text-xs text-ink-soft">
        Only people with access can open this link. Forwarding sends the link
        alone.
      </p>
      <div className="flex items-center gap-2">
        <select
          aria-label="Forward to"
          className="min-h-9 min-w-0 flex-1 rounded-md border border-line bg-paper px-2"
          value={to}
          onChange={(e) => set(e.target.value)}
        >
          <option value="">Forward to…</option>
          {targets.map((c) => (
            <option key={c.id} value={c.id}>
              {c.kind === "direct" ? "" : "#"}
              {channelTitle(state, c)}
            </option>
          ))}
        </select>
        <Button
          disabled={
            !targets.some((c) => c.id === to) || state.connection !== "open"
          }
          onClick={() => {
            if (chat.get().attachments[to]?.length)
              return fail("Clear pending uploads in that conversation first.");
            if (chat.send(to, url)) done("Link sent.");
            else fail("Could not send this link.");
          }}
        >
          Forward
        </Button>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-line pt-2">
        <Button variant="quiet" onClick={() => update("unread")}>
          Mark unread in Inbox
        </Button>
        <select
          className="min-h-8 bg-paper"
          aria-label="Thread in Inbox"
          value={mode}
          disabled={!mode}
          onChange={(e) => update(e.target.value)}
        >
          <option value="auto">Thread · Automatic</option>
          <option value="follow">Follow thread</option>
          <option value="mute">Mute replies</option>
        </select>
      </div>
      <Button variant="quiet" onClick={() => schedule(true)}>
        Remind me
      </Button>
      {error && <Problem>{error}</Problem>}
    </dialog>,
    document.body,
  );
}
