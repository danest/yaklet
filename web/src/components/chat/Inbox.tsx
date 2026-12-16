import { useEffect, useState } from "react";
import type { ChatState } from "#/lib/chat";
import { channelTitle } from "#/lib/chat";
import { desktop } from "#/lib/desktop";
import Alerts from "./Alerts";
import { Queue } from "./Schedule";
import { team } from "#/lib/team";
import { Button, Problem } from "../ui";
type Item = {
  channel_id: string;
  id: number;
  parent_id?: number;
  author: string;
  body: string;
  sent_at_ms: number;
  direct: number;
  mention: number;
  unread: number;
};
export default function Inbox({
  workspace,
  state,
  back,
  open,
}: {
  workspace: string;
  state: ChatState;
  back: () => void;
  open: (m: Pick<Item, "id" | "channel_id" | "parent_id">) => void;
}) {
  const [filter, pick] = useState("All"),
    [items, set] = useState<Item[]>(),
    [error, fail] = useState(""),
    [rev, bump] = useState(0),
    [before, page] = useState<number>();
  useEffect(() => {
    let live = true;
    set(undefined);
    fail("");
    team<Item[]>(workspace, "inbox", { action: "list", filter, before })
      .then((rows) => {
        if (live) set(rows);
      })
      .catch((e) => {
        if (live) fail(e.message);
      });
    return () => {
      live = false;
    };
  }, [filter, workspace, before, rev]);
  function reset() {
    page(undefined);
    bump((n) => n + 1);
  }
  return (
    <section className="min-h-0 flex-1 overflow-auto p-4 text-[13px]">
      <header className="flex items-center gap-3">
        <button className="cursor-pointer md:hidden" onClick={back}>
          ‹ Back
        </button>
        <h2 className="mr-auto text-base font-semibold">Inbox</h2>
        <Button variant="quiet" onClick={reset}>
          Refresh
        </Button>
      </header>
      {!desktop() && <Alerts workspace={workspace}/>}
      <Queue workspace={workspace} refresh={rev} open={open} />
      <div className="my-3 flex flex-wrap gap-1">
        {["All", "Unread", "Mentions", "Replies", "DMs"].map((t) => (
          <button
            key={t}
            className="min-h-8 cursor-pointer rounded-md px-2 text-ink-soft hover:bg-ground aria-pressed:bg-line aria-pressed:text-ink"
            aria-pressed={filter === t}
            onClick={() => {
              pick(t);
              reset();
            }}
          >
            {t}
          </button>
        ))}
      </div>
      {error ? (
        <Problem>{error}</Problem>
      ) : !items ? (
        "Loading…"
      ) : !items.length ? (
        <p className="py-6 text-ink-soft">
          Nothing here yet. Mentions, direct messages and replies appear here.
        </p>
      ) : null}
      {items?.map((m) => {
        const c = state.channels.find((c) => c.id === m.channel_id);
        if (!c) return null;
        return (
          <div
            key={m.id}
            className="flex items-center gap-2 border-b border-line py-2"
          >
            <button
              className="min-w-0 flex-1 cursor-pointer rounded-md p-2 text-left hover:bg-ground"
              onClick={async () => {
                try {
                  await team(workspace, "inbox", {
                    channel: c.id,
                    id: m.id,
                    action: "read",
                  });
                  open(m);
                } catch (e) {
                  fail(String(e));
                }
              }}
            >
              <span className="flex flex-wrap items-center gap-x-2 text-xs text-ink-soft">
                {!!m.unread && (
                  <span
                    aria-label="Unread"
                    className="size-2 rounded-full bg-blue"
                  />
                )}
                <strong className="text-ink wrap-anywhere">{m.author}</strong>
                <span className="truncate">
                  {m.direct
                    ? "DM"
                    : m.mention
                      ? "Mention"
                      : m.parent_id
                        ? "Reply"
                        : "Message"}{" "}
                  · {c.kind === "direct" ? "" : "#"}
                  {channelTitle(state, c)}
                </span>
                <time>{new Date(m.sent_at_ms).toLocaleString()}</time>
              </span>
              <span dir="auto" className="mt-1 line-clamp-2 wrap-anywhere">
                {m.body || "Attachment"}
              </span>
            </button>
            <Button
              variant="quiet"
              onClick={async () => {
                try {
                  await team(workspace, "inbox", {
                    channel: c.id,
                    id: m.id,
                    action: m.unread ? "read" : "unread",
                  });
                  bump((n) => n + 1);
                } catch (e) {
                  fail(String(e));
                }
              }}
            >
              {m.unread ? "Mark read" : "Mark unread"}
            </Button>
          </div>
        );
      })}
      {items?.length === 50 && (
        <Button variant="quiet" onClick={() => page(items.at(-1)?.id)}>
          Older messages
        </Button>
      )}
    </section>
  );
}
