type RecordRow = { ts: string; author: string; parent?: string; body: string };
type Room = { source: string; name: string; rows: RecordRow[] };
type Input = {
  name: string;
  text(): Promise<string>;
  webkitRelativePath: string;
  size: number;
};
export async function previewSlack(files: Input[]) {
  if (files.reduce((s, f) => s + f.size, 0) > 100 * 1024 * 1024)
    throw Error("Select an export folder under 100 MB.");
  const path = (f: Input) => f.webkitRelativePath.split("/").slice(1).join("/");
  const read = async (f: Input) => {
    const rows = JSON.parse(await f.text());
    if (!Array.isArray(rows)) throw Error("Expected a Slack export.");
    return rows;
  };
  const manifest = files.find((f) => path(f) === "channels.json");
  if (!manifest)
    throw Error("Select the extracted folder containing channels.json.");
  const people = files.find((f) => path(f) === "users.json");
  const names = new Map<string, string>();
  if (people)
    for (const u of await read(people))
      names.set(
        u.id,
        String(u.profile?.display_name || u.real_name || u.name || u.id),
      );
  const rooms: Room[] = [];
  let skipped = 0,
    attachments = 0;
  for (const c of await read(manifest)) {
    if (
      !/^C[A-Z0-9]+$/.test(c.id) ||
      c.is_private ||
      c.is_im ||
      c.is_mpim ||
      !c.name ||
      c.name.includes("/")
    )
      continue;
    const records = new Map<string, RecordRow>();
    for (const f of files) {
      const [folder, date, ...rest] = path(f).split("/");
      if (
        rest.length ||
        folder !== c.name ||
        !/^\d{4}-\d{2}-\d{2}\.json$/.test(date)
      )
        continue;
      for (const v of await read(f)) {
        attachments += v.files?.length || 0;
        if (
          v.type !== "message" ||
          (v.subtype &&
            !["bot_message", "file_share", "thread_broadcast"].includes(
              v.subtype,
            )) ||
          !/^\d{10}\.\d{6}$/.test(v.ts) ||
          !v.text?.trim() ||
          records.has(v.ts)
        ) {
          skipped++;
          continue;
        }
        const body = String(v.text).replace(
          /<@(\w+)>/g,
          (_, id) => "@" + (names.get(id) || id),
        );
        if ([...body].length > 4000) {
          skipped++;
          continue;
        }
        records.set(v.ts, {
          ts: v.ts,
          parent: v.thread_ts === v.ts ? undefined : v.thread_ts,
          body,
          author: [
            ...String(names.get(v.user) || v.username || v.user || "Unknown"),
          ]
            .slice(0, 60)
            .join(""),
        });
      }
    }
    const rows = Array.from(records.values())
      .sort((a, b) => a.ts.localeCompare(b.ts))
      .filter((r) => {
        if (
          !r.parent ||
          (r.parent < r.ts &&
            records.has(r.parent) &&
            !records.get(r.parent)?.parent)
        )
          return true;
        skipped++;
        return false;
      });
    if (rows.length) rooms.push({ source: c.id, name: c.name, rows });
  }
  return { rooms, skipped, attachments };
}
