import { useEffect, useState } from "react";
import { channelTitle, type ChatState } from "#/lib/chat";
import { team } from "#/lib/team";
import { Button, Problem } from "../ui";
type Row = {
  id: number;
  channel_id: string;
  parent_id?: number;
  author: string;
  sent_at_ms: number;
  files: string | null;
  body: string;
};
const field = "min-w-0 max-w-full rounded-md bg-ground px-2 py-2 text-ink";
function day(value: FormDataEntryValue | null, next = false) {
  if (!value) return;
  const d = new Date(value + "T00:00:00");
  if (next) d.setDate(d.getDate() + 1);
  return d.getTime();
}
export default function Library({
  workspace,
  state,
  open,
  back,
}: {
  workspace: string;
  state: ChatState;
  open: (m: Row) => void;
  back: () => void;
}) {
  const [query, search] = useState<object>({}),
    [rows, set] = useState<Row[]>(),
    [error, fail] = useState("");
  useEffect(() => {
    let live = true;
    set(undefined);
    fail("");
    team<Row[]>(workspace, "library", query)
      .then((v) => {
        if (live) set(v);
      })
      .catch((e) => {
        if (live) fail(e.message);
      });
    return () => {
      live = false;
    };
  }, [workspace, query]);
  return (
    <section className="min-h-0 flex-1 overflow-auto p-4 text-[13px]">
      <header className="flex items-center gap-3">
        <button onClick={back} className="md:hidden">
          ‹ Back
        </button>
        <h2 className="text-base font-semibold">Files &amp; search</h2>
      </header>
      <form
        className="my-4 flex flex-wrap items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          const d = new FormData(e.currentTarget);
          const start = day(d.get("start")),
            end = day(d.get("end"), true);
          if (start && end && start >= end) {
            fail("Choose an end date on or after the start.");
            return;
          }
          search({ ...Object.fromEntries(d), start, end });
        }}
        onReset={() => search({})}
      >
        <input
          name="term"
          aria-label="Message or filename"
          className={field + " w-full"}
          placeholder="Message or filename"
          maxLength={125}
        />
        <select name="kind" aria-label="Type" className={field}>
          {["Messages", "Files", "Images", "Video", "Audio"].map((v) => (
            <option key={v}>{v}</option>
          ))}
        </select>
        <select
          name="channel"
          className={field + " max-w-48"}
          aria-label="Conversation"
        >
          <option value="">All conversations</option>
          {state.channels.map((c) => (
            <option key={c.id} value={c.id}>
              {channelTitle(state, c)}
            </option>
          ))}
        </select>
        <input
          name="author"
          aria-label="Sender"
          className={field + " w-28"}
          placeholder="Sender"
        />
        <select name="scope" className={field} aria-label="Collection">
          <option>All</option>
          <option>Saved</option>
          <option>Pinned</option>
        </select>
        <label>
          From <input name="start" type="date" className={field} />
        </label>
        <label>
          To <input name="end" type="date" className={field} />
        </label>
        <Button type="submit">Search</Button>
        <button type="reset" className="cursor-pointer px-2 text-ink-soft">
          Clear
        </button>
      </form>
      {error ? (
        <Problem>{error}</Problem>
      ) : !rows ? (
        "Searching…"
      ) : !rows.length ? (
        "No matches. Try a different filter."
      ) : (
        rows.map((m) => {
          const c = state.channels.find((c) => c.id === m.channel_id);
          return (
            c && (
              <button
                key={m.id}
                onClick={() => open(m)}
                className="block w-full cursor-pointer rounded-md p-2 text-left hover:bg-ground"
              >
                <span className="text-xs text-ink-soft">
                  <strong className="mr-2 text-ink">{m.author}</strong>
                  {channelTitle(state, c)} ·{" "}
                  {new Date(m.sent_at_ms).toLocaleString()}
                </span>
                {m.files && (
                  <span className="block wrap-anywhere text-blue">
                    {m.files}
                  </span>
                )}
                <span dir="auto" className="block line-clamp-2 wrap-anywhere">
                  {m.body}
                </span>
              </button>
            )
          );
        })
      )}
      {rows?.length === 50 && (
        <Button
          variant="quiet"
          onClick={() => search({ ...query, before: rows.at(-1)?.id })}
        >
          Older results
        </Button>
      )}
    </section>
  );
}
