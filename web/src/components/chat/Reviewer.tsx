import { useEffect, useState } from "react";
import { Link } from "@tanstack/react-router";
import { client, type Library, type Full } from "#/lib/knowledge";
import { guidance, matchClaim, type Watch } from "#/lib/reviewer";
import { Icon } from "./shared";
import { WatchAgent } from "./WatchAgent";
import type { Thread, ChatState, Chat } from "#/lib/chat";
import { Button, Problem } from "#/components/ui";
import { input } from "#/lib/workflows";

function read(key: string): Watch | undefined {
  try {
    const v = JSON.parse(localStorage.getItem(key) ?? "null");
    if (typeof v?.phrase === "string" && typeof v.doc === "string") return v;
  } catch {}
}

export function Reviewer({
  toolsOpen,
  closeTools,
  chat,
  state,
  workspace,
  user,
  thread,
}: {
  toolsOpen: boolean;
  closeTools: () => void;
  chat: Chat;
  state: ChatState;
  workspace: string;
  user: string;
  thread: Thread;
}) {
  const key = ["review", workspace, user, thread.channel_id].join("/");
  const [watch, set] = useState(() => read(key));
  const [expanded, expand] = useState(false);
  const [editing, show] = useState(false);
  const edit = editing && toolsOpen;
  useEffect(() => {
    if (!toolsOpen) show(false);
  }, [toolsOpen]);
  const [docs, list] = useState<Library["documents"]>([]);
  const [phrase, write] = useState(watch?.phrase ?? "");
  const [id, select] = useState(watch?.doc ?? "");
  const [source, load] = useState<Full>();
  const [error, problem] = useState("");
  const [copied, copy] = useState(false);
  const match =
    watch &&
    thread.parent &&
    matchClaim([thread.parent, ...thread.replies], watch.phrase);
  const selected = id || docs[0]?.id;
  const citation = source && guidance(source);
  useEffect(() => {
    if (!edit) return;
    let active = true;
    client(
      workspace,
      "company",
    )<Library>("list")
      .then((v) => {
        if (active)
          list(v.documents.filter((d) => !d.archived && !d.warnings.length));
      })
      .catch((e) => {
        if (active) problem(e.message);
      });
    return () => {
      active = false;
    };
  }, [workspace, edit]);
  useEffect(() => {
    load(undefined);
    copy(false);
    problem("");
    if (!watch || !match) return;
    let active = true;
    const refresh = () =>
      client(workspace, "company")<Full>("read", { id: watch.doc })
        .then((v) => {
          if (active) {
            load(v);
            problem("");
          }
        })
        .catch(() => {
          if (active) {
            load(undefined);
            problem("Source unavailable.");
          }
        });
    void refresh();
    const timer = setInterval(refresh, 60000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [workspace, watch, match?.id, match?.body]);
  function save(next?: Watch) {
    try {
      if (next) localStorage.setItem(key, JSON.stringify(next));
      else localStorage.removeItem(key);
      set(next);
      expand(!!next);
      closeTools();
      show(false);
    } catch {
      problem("Browser storage unavailable.");
    }
  }
  if (!watch && !toolsOpen) return null;
  const visible = expanded && !toolsOpen;
  return (
    <div
      data-reviewer
      className="border-b border-line px-4 text-[13px] wrap-anywhere"
    >
      <div className="flex min-h-10 items-center justify-between gap-2">
        <button
          className="flex min-h-10 min-w-0 flex-1 cursor-pointer items-center gap-1 text-left font-semibold text-blue hover:underline"
          aria-expanded={watch && !toolsOpen ? expanded : edit}
          onClick={() => {
            if (!watch || toolsOpen) show(!edit);
            else {
              expand(!expanded);
              show(false);
            }
          }}
        >
          <Icon
            name={
              (watch && !toolsOpen ? expanded : edit)
                ? "chevron-down"
                : "chevron-right"
            }
          />
          <span className="truncate" title={watch?.phrase}>
            {!watch
              ? "Watch a phrase"
              : toolsOpen
                ? edit
                  ? "Close settings"
                  : "Edit phrase watch"
                : match
                  ? "Policy check · " + match.author
                  : "Watching · " + watch.phrase}
          </span>
        </button>
        <span className="shrink-0 text-xs text-ink-soft">Only you</span>
      </div>
      {edit ? (
        <div className="space-y-2 py-2">
          <p>
            Show guidance when a member or agent uses this phrase in an open
            thread in this channel.
          </p>
          <input
            className={input + " w-full"}
            aria-label="Watch phrase"
            value={phrase}
            maxLength={70}
            placeholder="e.g. charged them twice"
            onChange={(e) => write(e.target.value)}
          />
          <select
            aria-label="Company guidance"
            className={input + " w-full"}
            value={selected ?? ""}
            onChange={(e) => select(e.target.value)}
          >
            {docs.map((d) => (
              <option key={d.id} value={d.id}>
                {d.path}
              </option>
            ))}
          </select>
          {!docs.length && (
            <p>Add a current Company document to get started.</p>
          )}
          <div className="flex flex-wrap gap-3">
            <Button
              disabled={
                !docs.some((d) => d.id === selected) || phrase.trim().length < 4
              }
              onClick={() => save({ doc: selected, phrase: phrase.trim() })}
            >
              Watch this channel
            </Button>
            {watch && (
              <Button variant="quiet" onClick={() => save()}>
                Turn off
              </Button>
            )}
          </div>
        </div>
      ) : (
        visible &&
        match &&
        source && (
          <section className="my-2 space-y-2 rounded-xl bg-blue-wash p-3 wrap-anywhere">
            <strong>Policy check · {match.author}’s message</strong>
            <p>
              {citation ||
                "Open the source to review it before relying on this guidance."}
            </p>
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <Link
                to="/w/$workspaceId/knowledge"
                params={{ workspaceId: workspace }}
                search={{
                  collection: "company",
                  doc: source.id,
                  version: source.version,
                }}
                className="text-blue underline"
              >
                {source.path} · v{source.version}
              </Link>
              {citation && (
                <Button
                  variant="quiet"
                  onClick={async () => {
                    try {
                      await navigator.clipboard.writeText(
                        citation +
                          " (" +
                          source.path +
                          " v" +
                          source.version +
                          ")",
                      );
                      copy(true);
                    } catch {
                      problem("Select the guidance and copy manually.");
                    }
                  }}
                >
                  {copied ? "Copied" : "Copy guidance"}
                </Button>
              )}
            </div>
          </section>
        )
      )}
      {watch && !edit && (
        <WatchAgent
          expanded={visible}
          key={thread.parent_id}
          watch={watch}
          thread={thread}
          chat={chat}
          state={state}
        />
      )}
      {error && <Problem>{error}</Problem>}
    </div>
  );
}
