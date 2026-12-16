import {
  useState,
  useEffect,
  useContext,
  createContext,
  type ReactNode,
} from "react";
import { team } from "#/lib/team";
import { Button, Problem } from "../ui";
type Row = { code: string; png: string };
type Context = {
  images: Map<string, string>;
  manage: boolean;
  update: (data: object) => Promise<void>;
};
const Emoji = createContext<Context | undefined>(undefined);
export function useImages() {
  return useContext(Emoji)?.images;
}
export function TeamEmoji({
  workspace,
  manage,
  children,
}: {
  workspace: string;
  manage: boolean;
  children: ReactNode;
}) {
  const [images, set] = useState(new Map<string, string>());
  async function update(data: object) {
    const rows = await team<Row[]>(workspace, "emoji", data);
    set(new Map(rows.map((r) => [r.code, "data:image/png;base64," + r.png])));
  }
  useEffect(() => {
    const load = () => void update({ action: "list" }).catch(() => {});
    load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [workspace]);
  return (
    <Emoji.Provider value={{ images, manage, update }}>
      {children}
    </Emoji.Provider>
  );
}
export function TeamGrid({
  query,
  onPick,
}: {
  query: string;
  onPick: (v: string) => void;
}) {
  const context = useContext(Emoji);
  const [editing, edit] = useState(false),
    [error, fail] = useState(""),
    [busy, lock] = useState(false);
  if (!context || (!context.images.size && !context.manage)) return null;
  const { images, manage, update } = context;
  return (
    <div className="pb-1 text-xs">
      <div className="flex items-center justify-between py-1 text-ink-soft">
        Team emoji
        {manage && (
          <button
            type="button"
            onClick={() => edit(!editing)}
            className="cursor-pointer text-blue"
          >
            {editing ? "Done" : "+ Manage"}
          </button>
        )}
      </div>
      {editing && (
        <form
          className="space-y-2 py-2"
          onSubmit={async (e) => {
            e.preventDefault();
            lock(true);
            fail("");
            const form = e.currentTarget,
              d = new FormData(form);
            try {
              const f = d.get("image") as File;
              if (
                f.size > 2000000 ||
                !["image/png", "image/jpeg", "image/webp"].includes(f.type)
              )
                throw Error("Choose a PNG, JPEG or WebP under 2 MB.");
              const bitmap = await createImageBitmap(f);
              const canvas = document.createElement("canvas");
              canvas.width = canvas.height = 48;
              const scale = 48 / Math.max(bitmap.width, bitmap.height),
                w = bitmap.width * scale,
                h = bitmap.height * scale;
              canvas
                .getContext("2d")!
                .drawImage(bitmap, (48 - w) / 2, (48 - h) / 2, w, h);
              bitmap.close();
              await update({
                action: "add",
                name: d.get("name"),
                png: canvas.toDataURL("image/png").split(",")[1],
              });
              form.reset();
              edit(false);
            } catch (e) {
              fail(String(e));
            } finally {
              lock(false);
            }
          }}
        >
          <input
            name="image"
            aria-label="Team image"
            className="w-full file:cursor-pointer file:rounded file:bg-ground file:p-1"
            type="file"
            required
            accept="image/png,image/jpeg,image/webp"
          />
          <div className="flex gap-2">
            <input
              name="name"
              aria-label="Emoji name"
              className="min-w-0 flex-1 rounded bg-ground px-2"
              required
              pattern="[a-z0-9_]{2,24}"
              placeholder="short_name"
            />
            <Button disabled={busy} type="submit">
              Add
            </Button>
          </div>
          <p className="text-ink-soft">
            Visible across the workspace, including guests. Select an existing
            image below to remove it.
          </p>
        </form>
      )}
      {error && <Problem>{error}</Problem>}
      <div className="flex flex-wrap">
        {[...images]
          .filter(([code]) => code.includes(query.trim().toLowerCase()))
          .map(([code, url]) => (
            <button
              key={code}
              type="button"
              title={code}
              className="grid size-9 cursor-pointer place-items-center rounded hover:bg-ground"
              onClick={() => {
                if (!editing) onPick(code);
                else if (confirm("Remove " + code + " for everyone?"))
                  void update({
                    action: "remove",
                    name: code.slice(1, -1),
                  }).catch((e) => fail(String(e)));
              }}
            >
              <img alt={code} src={url} className="size-6" />
            </button>
          ))}
      </div>
    </div>
  );
}
