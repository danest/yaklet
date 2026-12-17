import { useState } from "react";
import { Button, Problem } from "../ui";
import {
  client,
  type Collection,
  type Library,
  type Full,
} from "#/lib/knowledge";
import { type Reference, expand, fields } from "#/lib/review";

export function ReviewLibrary({
  workspace,
  item,
  choose,
  values = {},
  update,
  document = false,
}: {
  workspace: string;
  item?: Reference;
  choose: (v?: Reference) => void;
  document?: boolean;
  values?: Record<string, string>;
  update?: (v: Record<string, string>) => void;
}) {
  const [list, set] = useState<Collection[]>([]);
  const [scope, select] = useState("");
  const [docs, show] = useState<Library["documents"]>([]);
  const [error, fail] = useState("");
  const [busy, wait] = useState(false);
  const [name, title] = useState("");
  const [body, write] = useState("");
  async function run(fn: () => Promise<void>) {
    wait(true);
    fail("");
    try {
      await fn();
    } catch (e) {
      fail((e as Error).message);
    } finally {
      wait(false);
    }
  }
  async function load(id: string) {
    select(id);
    title("");
    write("");
    choose();
    show([]);
    const result = await client(workspace, id)<Library>("list");
    show(
      result.documents.filter(
        (d) => !d.archived && (document || /^prompts\/.+\.md$/.test(d.path)),
      ),
    );
  }
  async function open(id: string) {
    choose();
    if (id)
      choose({
        collection: scope,
        doc: await client(workspace, scope)<Full>("read", { id }),
      });
  }
  const input = "min-w-0 w-full rounded-md bg-ground p-2 text-sm";
  const permission = list.find((c) => c.id === scope)?.permission;
  return (
    <details
      className="space-y-2"
      onToggle={(e) => {
        if (e.currentTarget.open && !scope && !busy)
          void run(async () => {
            const collections = await client(
              workspace,
              "company",
            )<Collection[]>("collections");
            set(collections);
            if (collections.length) await load(collections[0].id);
          });
      }}
    >
      <summary className="cursor-pointer font-semibold text-blue">
        {document ? "Knowledge document" : "Team prompt"}
        {item && " · " + item.doc.path + " v" + item.doc.version}
      </summary>
      <fieldset disabled={busy} className="space-y-2">
        <div className="flex gap-2">
          <select
            className={input}
            aria-label={document ? "Document collection" : "Prompt collection"}
            value={scope}
            onChange={(e) => void run(() => load(e.target.value))}
          >
            {list.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
          <select
            className={input}
            aria-label={document ? "Knowledge document" : "Team prompt"}
            value={item?.doc.id ?? ""}
            onChange={(e) => void run(() => open(e.target.value))}
          >
            <option value="">{document ? "No document" : "No prompt"}</option>
            {docs.map((d) => (
              <option key={d.id} value={d.id}>
                {document ? d.path : d.path.slice(8, -3)} · v{d.version}
              </option>
            ))}
          </select>
        </div>
        {item && (
          <>
            {update &&
              fields(item.doc.body).map((key) => (
                <label key={key} className="flex items-center gap-2">
                  {key}
                  <input
                    className={input}
                    value={Object.hasOwn(values, key) ? values[key] : ""}
                    onChange={(e) =>
                      update({ ...values, [key]: e.target.value })
                    }
                  />
                </label>
              ))}
            <p className="whitespace-pre-wrap wrap-anywhere">
              {expand(item.doc.body, values)}
            </p>
            {item.doc.warnings.map((w) => (
              <Problem key={w}>{w}</Problem>
            ))}
          </>
        )}
        <p className="text-xs text-ink-soft">
          {!document &&
            "Edit and restore versions in Knowledge under prompts/. "}
          Each agent needs read access.
        </p>
        {!document && (permission === "manage" || permission === "edit") && (
          <details className="space-y-2">
            <summary className="cursor-pointer">New shared prompt</summary>
            <input
              aria-label="Prompt name"
              className={input}
              placeholder="check-payment"
              value={name}
              onChange={(e) => title(e.target.value)}
            />
            <textarea
              aria-label="Prompt text"
              className={input}
              placeholder={"Review ticket {{ticket}} for order {{order}}."}
              value={body}
              onChange={(e) => write(e.target.value)}
            />
            <Button
              disabled={!/^[a-z0-9-]+$/.test(name) || !body.trim()}
              onClick={() =>
                void run(async () => {
                  const saved = await client(workspace, scope)<Full>("save", {
                    draft: {
                      path: "prompts/" + name + ".md",
                      base: 0,
                      body,
                      note: "Create team prompt",
                      review_days: 30,
                      sources: [],
                    },
                  });
                  title("");
                  write("");
                  await load(scope);
                  await open(saved.id);
                })
              }
            >
              Save to collection
            </Button>
          </details>
        )}
      </fieldset>
      {busy && <p role="status">Loading…</p>}
      {error && <Problem>{error}</Problem>}
    </details>
  );
}
