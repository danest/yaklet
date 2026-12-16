import { useState } from "react";
import type { ChatState } from "#/lib/chat";
import { previewSlack } from "#/lib/slack";
import { team } from "#/lib/team";
import { Button, Problem } from "../ui";
export default function Migration({
  workspace,
  back,
}: {
  workspace: string;
  back: () => void;
  state: ChatState;
}) {
  const [data, set] = useState<Awaited<ReturnType<typeof previewSlack>>>(),
    [error, fail] = useState(""),
    [status, say] = useState(""),
    [busy, lock] = useState(false),
    [selected, pick] = useState<string[]>([]);
  async function run() {
    if (!data) return;
    lock(true);
    fail("");
    let count = 0;
    try {
      for (const { source, name, rows } of data.rooms) {
        if (!selected.includes(source)) continue;
        for (let i = 0; i < rows.length;) {
          let end = Math.min(i + 40, rows.length);
          while (
            end > i + 1 &&
            new TextEncoder().encode(JSON.stringify(rows.slice(i, end)))
              .length > 60000
          )
            end--;
          say("Importing #" + name + " · " + i + " of " + rows.length);
          const r = await team<{ added: number }>(workspace, "migration", {
            source,
            name,
            rows: rows.slice(i, end),
          });
          count += r.added;
          i = end;
        }
      }
      say(count + " messages added. Reload the workspace to see the history.");
      set(undefined);
    } catch (e) {
      fail(String(e));
      say(
        "Reselect the same channels to resume. Existing timestamps are skipped.",
      );
    } finally {
      lock(false);
    }
  }
  return (
    <section className="min-h-0 flex-1 overflow-auto p-5 text-[13px]">
      <div className="max-w-xl space-y-4">
        <button onClick={back} className="md:hidden">
          ‹ Back
        </button>
        <h2 className="text-base font-semibold">Import from Slack</h2>
        <p>
          Unzip a public channel export, then choose the folder containing
          channels.json. Preview up to 100 MB on this device.
        </p>
        <p className="text-ink-soft">
          Selected history becomes visible to everyone in this workspace in new
          public channels prefixed with #slack-. Names are labeled (Slack). No
          new accounts or invitations.
        </p>
        <input
          disabled={busy}
          type="file"
          {...{ webkitdirectory: "" }}
          multiple
          className="w-full file:mr-3 file:cursor-pointer file:rounded-md file:bg-ground file:px-3 file:py-2"
          onChange={async (e) => {
            const files = Array.from(e.target.files ?? []);
            e.target.value = "";
            set(undefined);
            pick([]);
            say("");
            fail("");
            lock(true);
            try {
              set(await previewSlack(files));
            } catch (e) {
              fail(String(e));
            } finally {
              lock(false);
            }
          }}
        />
        {data && (
          <>
            <p>
              {data.rooms.length} public channels · {data.skipped} unsupported
              or duplicate messages · {data.attachments} files excluded
            </p>
            {data.rooms.map((c) => (
              <label key={c.source} className="flex items-center gap-2">
                <input
                  disabled={busy}
                  type="checkbox"
                  checked={selected.includes(c.source)}
                  onChange={(e) =>
                    pick(
                      e.target.checked
                        ? [...selected, c.source]
                        : selected.filter((id) => id !== c.source),
                    )
                  }
                />
                <strong>#{c.name}</strong>
                {c.rows.length} messages ·{" "}
                {Array.from(new Set(c.rows.map((r) => r.author)))
                  .slice(0, 3)
                  .join(", ")}
              </label>
            ))}
            <Button disabled={busy || !selected.length} onClick={run}>
              Import selected channels
            </Button>
          </>
        )}
        {error && <Problem>{error}</Problem>}
        <p role="status">{status}</p>
        <p className="text-xs text-ink-soft">
          Private channels, DMs, file contents, edits, reactions, and messages
          over 4,000 characters are excluded. Use exports from one Slack
          workspace. Repeating an import skips previously imported messages.
        </p>
      </div>
    </section>
  );
}
