import { useEffect, useState } from "react";
import Markdown from "react-markdown";
import { diffLines } from "diff";
import { Button, Field, Problem } from "#/components/ui";
import { date, due } from "#/lib/knowledge";
import type {
  Collection,
  Doc,
  Draft,
  Full,
  Proposal,
  Request,
} from "#/lib/knowledge";

export function Warnings({ doc }: { doc: Doc }) {
  if (!doc.warnings.length) return null;
  return (
    <div className="rounded-lg bg-amber-50 px-3 py-2 text-sm text-amber-950">
      <strong>{doc.archived ? "Archived" : "Check before using"}</strong>
      {doc.warnings.map((w) => (
        <p key={w}>{w}</p>
      ))}
    </div>
  );
}

function Preview({ body }: { body: string }) {
  return (
    <div className="space-y-3 wrap-anywhere leading-relaxed [&_a]:text-blue [&_a]:underline [&_code]:rounded [&_code]:bg-ground [&_code]:px-1 [&_h1]:text-2xl [&_h1]:font-bold [&_h2]:text-xl [&_h2]:font-bold [&_h3]:font-semibold [&_ol]:list-decimal [&_ol]:pl-5 [&_pre]:overflow-auto [&_pre]:rounded-lg [&_pre]:bg-ground [&_pre]:p-4 [&_ul]:list-disc [&_ul]:pl-5">
      <Markdown
        skipHtml
        components={{
          img: ({ alt }) => <span>{alt || "Image"}</span>,
          a: ({ href, children }) =>
            href && /^https?:\/\//i.test(href) ? (
              <a href={href} target="_blank" rel="noreferrer">
                {children}
              </a>
            ) : (
              <span>{children}</span>
            ),
        }}
      >
        {body}
      </Markdown>
    </div>
  );
}

export function Compare({ before, after }: { before: string; after: string }) {
  const changes = diffLines(before, after, {
    timeout: 150,
    maxEditLength: 1500,
  });
  if (!changes)
    return (
      <div className="grid gap-3 md:grid-cols-2">
        {[before, after].map((v, i) => (
          <pre key={i} className="whitespace-pre-wrap wrap-anywhere">
            {v}
          </pre>
        ))}
      </div>
    );
  return (
    <div className="overflow-x-auto rounded-lg border border-line font-mono text-sm">
      {changes.map((change, i) => (
        <pre
          key={i}
          className={
            "px-3 py-1 whitespace-pre-wrap wrap-anywhere " +
            (change.added
              ? "bg-mint-wash text-mint"
              : change.removed
                ? "bg-coral-wash text-coral"
                : "text-ink-soft")
          }
        >
          {change.value
            .replace(/\n$/, "")
            .split("\n")
            .map(
              (line) =>
                (change.added ? "+ " : change.removed ? "− " : "  ") + line,
            )
            .join("\n")}
        </pre>
      ))}
    </div>
  );
}

type EditorProps = {
  seed?: Pick<Draft, "body" | "note">;
  scope: Collection;
  doc?: Full;
  docs: Doc[];
  cancel: () => void;
  save: (draft: Draft) => void;
};
export function Editor({ scope, doc, docs, cancel, save, seed }: EditorProps) {
  const [draft, setDraft] = useState<Draft>({
    path: doc?.path ?? "",
    body: doc?.body ?? seed?.body ?? "",
    note: seed?.note ?? "",
    review_days: doc?.review_days ?? 90,
    id: doc?.id,
    base: doc?.version ?? 0,
    sources: doc?.sources.map((s) => s.id) ?? [],
  });
  const [preview, setPreview] = useState(false);
  const [error, setError] = useState("");
  const sources = docs.filter(
    (d) => d.id !== doc?.id && (!d.archived || draft.sources.includes(d.id)),
  );
  const change = (fields: Partial<Draft>) =>
    setDraft((old) => ({ ...old, ...fields }));
  async function upload(file: File) {
    if (file.size > 32768 || !/\.(md|txt)$/i.test(file.name)) {
      setError("Choose a Markdown or text file up to 32 KiB.");
      return;
    }
    try {
      change({
        body: await file.text(),
        path: draft.path || file.name.replace(/\.txt$/i, ".md"),
      });
      setError("");
    } catch {
      setError("Couldn’t read this file.");
    }
  }
  return (
    <form
      className="space-y-4"
      onSubmit={(e) => {
        e.preventDefault();
        save(draft);
      }}
    >
      <h2 className="text-xl font-bold">
        {doc ? "Edit document" : "New document"}
      </h2>
      <p className="rounded-lg bg-blue-tint px-3 py-2 text-sm">
        {scope.id === "company"
          ? "Everyone in this workspace except guests can read this document and its history. Use a restricted collection for sensitive material."
          : `Only people and agents with access to ${scope.name} can read this document and its history.`}
      </p>
      <Field
        label="Document path"
        placeholder="support/refunds.md"
        value={draft.path}
        required
        onChange={(e) => change({ path: e.target.value })}
      />
      {!draft.body && (
        <label className="block text-sm text-ink-soft">
          Import Markdown or plain text{" "}
          <input
            type="file"
            className="block w-full file:mr-2 file:cursor-pointer file:rounded file:bg-blue-wash file:p-1.5"
            accept=".md,.txt"
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) void upload(f);
            }}
          />
        </label>
      )}
      <Problem>{error}</Problem>
      <div className="flex items-center justify-between gap-2">
        <label className="text-sm font-semibold" htmlFor="body">
          Markdown · up to 32 KiB
        </label>
        <Button
          type="button"
          variant="quiet"
          onClick={() => setPreview(!preview)}
        >
          {preview ? "Write" : "Preview"}
        </Button>
      </div>
      {preview ? (
        <Preview body={draft.body} />
      ) : (
        <textarea
          id="body"
          required
          rows={12}
          className="w-full rounded-lg border border-field p-3 font-mono text-sm"
          placeholder="# Title"
          value={draft.body}
          onChange={(e) => change({ body: e.target.value })}
        />
      )}
      <details className="text-sm text-ink-soft">
        <summary className="cursor-pointer font-semibold text-blue">
          Check a policy across documents
        </summary>
        <p className="mt-2">
          Add a line near the top, like{" "}
          <code>Fact: return window = 30 days</code>. Use{" "}
          <code>Needs: return window</code> in guides that depend on it. Yaklet
          flags missing or conflicting values in this collection.
        </p>
      </details>
      <div className="grid gap-3 sm:grid-cols-[1fr_10rem]">
        <Field
          label="Change summary"
          required
          maxLength={240}
          placeholder="Describe the change"
          value={draft.note}
          onChange={(e) => change({ note: e.target.value })}
        />
        <Field
          label="Review every (days)"
          type="number"
          min={1}
          max={730}
          required
          value={draft.review_days || ""}
          onChange={(e) => change({ review_days: Number(e.target.value) })}
        />
      </div>
      {sources.length > 0 && (
        <details className="rounded-lg border border-line p-3">
          <summary className="cursor-pointer font-medium">
            Track source documents ({draft.sources.length}/8)
          </summary>
          <p className="py-2 text-sm text-ink-soft">
            A change to a selected source flags this document for review.
          </p>
          <div className="max-h-48 overflow-y-auto">
            {sources.map((s) => (
              <label
                key={s.id}
                className="flex items-center gap-2 py-1 wrap-anywhere"
              >
                <input
                  type="checkbox"
                  checked={draft.sources.includes(s.id)}
                  disabled={
                    !draft.sources.includes(s.id) && draft.sources.length === 8
                  }
                  onChange={(e) =>
                    change({
                      sources: e.target.checked
                        ? [...draft.sources, s.id]
                        : draft.sources.filter((id) => id !== s.id),
                    })
                  }
                />
                {s.path} · {s.archived ? "Archived" : `v${s.version}`}
              </label>
            ))}
          </div>
        </details>
      )}
      <div className="flex flex-wrap gap-4">
        <Button type="submit" disabled={!draft.body.trim()}>
          Save to {scope.name}
        </Button>
        <Button type="button" variant="quiet" onClick={cancel}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

export function ProposalReview({
  proposal: p,
  request,
  manager,
  decide,
}: {
  proposal: Proposal;
  request: Request;
  manager: boolean;
  decide: (accept: boolean) => void;
}) {
  const [before, setBefore] = useState<string>();
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let live = true;
    if (!p.draft.id) {
      setBefore("");
      return;
    }
    request<Full>("read", { id: p.draft.id, version: p.draft.base })
      .then((d) => {
        if (live) setBefore(d.body);
      })
      .catch((e) => {
        if (live) setProblem(e.message);
      });
    return () => {
      live = false;
    };
  }, [p, request]);
  return (
    <div className="space-y-3 border-b border-line py-4">
      <h3 className="font-semibold">{p.draft.path}</h3>
      <p className="text-sm text-ink-soft">
        {p.agent} · {date(p.created_ms)} ·{" "}
        {p.draft.base ? `Editing v${p.draft.base}` : "New document"} · Review
        every {p.draft.review_days} days
      </p>
      <p>{p.draft.note}</p>
      {p.sources.map((s) => (
        <p key={s.id}>
          Source · {s.path} v{s.version}
        </p>
      ))}
      <Problem>{problem}</Problem>
      {before !== undefined && <Compare before={before} after={p.draft.body} />}
      {manager && (
        <div className="flex gap-4">
          <Button disabled={before === undefined} onClick={() => decide(true)}>
            Publish to Company
          </Button>
          <Button variant="quiet" onClick={() => decide(false)}>
            Reject
          </Button>
        </div>
      )}
    </div>
  );
}

export function Reader({
  doc,
  latest,
  edit,
  open,
  change,
  request,
}: {
  doc: Full;
  latest: Doc;
  edit?: () => void;
  open: (id: string, v?: number) => void;
  change: (action: string, fields: Record<string, unknown>) => void;
  request: Request;
}) {
  const [history, setHistory] = useState<Doc[]>([]);
  const [more, setMore] = useState(false);
  const [previous, setPrevious] = useState<Full>();
  const [problem, setProblem] = useState("");
  const [copied, setCopied] = useState(false);
  const old = doc.version !== latest.version;
  const args = { id: doc.id, base: latest.version };
  async function versions() {
    try {
      const next = await request<Doc[]>("history", {
        id: doc.id,
        before: history.at(-1)?.version,
      });
      setHistory([...history, ...next]);
      setMore(next.length === 50);
    } catch (e) {
      setProblem(String(e));
    }
  }
  function download() {
    const url = URL.createObjectURL(
      new Blob([doc.body], { type: "text/markdown" }),
    );
    const a = document.createElement("a");
    a.href = url;
    a.download = doc.path.split("/").pop()!;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  return (
    <article className="space-y-4">
      <h2 className="text-xl font-bold wrap-anywhere">{doc.path}</h2>
      <div className="text-sm text-ink-soft">
        v{doc.version} · {doc.agent ? `${doc.agent}, approved by ` : ""}
        {doc.author} · {date(doc.updated_ms)} · Owner {doc.owner}
        <p>{doc.note}</p>
      </div>
      <Warnings doc={doc} />
      <div className="flex flex-wrap items-center gap-4 text-sm">
        {old && (
          <Button variant="quiet" onClick={() => open(doc.id)}>
            Latest version
          </Button>
        )}
        {edit && !old && !doc.archived && <Button onClick={edit}>Edit</Button>}
        {edit && (old || doc.archived) && (
          <Button
            onClick={() => change("restore", { ...args, version: doc.version })}
          >
            Restore as new version
          </Button>
        )}
        <Button
          variant="quiet"
          onClick={() => {
            if (history.length) {
              setHistory([]);
              setPrevious(undefined);
            } else void versions();
          }}
        >
          {history.length ? "Hide history" : "History"}
        </Button>
        <Button variant="quiet" onClick={download}>
          Download .md
        </Button>
        <Button
          variant="quiet"
          onClick={() => {
            const url = new URL(location.href);
            url.searchParams.set("version", String(doc.version));
            void navigator.clipboard
              .writeText(url.href)
              .then(() => setCopied(true))
              .catch(() => setProblem("Unable to copy the link."));
          }}
        >
          {copied ? "Link copied" : "Copy revision link"}
        </Button>
      </div>
      <Problem>{problem}</Problem>
      {history.length > 0 && (
        <div className="rounded-lg bg-blue-tint p-3 text-sm">
          {history.map((h) => (
            <div key={h.version} className="flex flex-wrap gap-x-3 py-1">
              <Button variant="quiet" onClick={() => open(doc.id, h.version)}>
                v{h.version}
              </Button>
              <span className="min-w-0 flex-1 wrap-anywhere">
                {h.note} · {h.author} · {date(h.updated_ms)}
              </span>
              {h.version !== doc.version && (
                <Button
                  variant="quiet"
                  onClick={() =>
                    void request<Full>("read", {
                      id: doc.id,
                      version: h.version,
                    })
                      .then(setPrevious)
                      .catch((e) => setProblem(e.message))
                  }
                >
                  Compare
                </Button>
              )}
            </div>
          ))}
          {more && (
            <Button variant="quiet" onClick={() => void versions()}>
              Older changes
            </Button>
          )}
          {previous && (
            <>
              <p className="py-2 font-semibold">
                v{previous.version} → v{doc.version}
              </p>
              <Compare before={previous.body} after={doc.body} />
            </>
          )}
        </div>
      )}
      <hr className="border-line" />
      <Preview body={doc.body} />
      <div className="space-y-2 rounded-lg bg-ground p-4 text-sm">
        <p className="font-semibold">
          Review by {date(due(doc))} · every {doc.review_days} days
        </p>
        {doc.sources.map((s) => (
          <div key={s.id}>
            Source ·{" "}
            <Button variant="quiet" onClick={() => open(s.id)}>
              {s.path}
            </Button>{" "}
            · based on v{s.version}
          </div>
        ))}
        {edit && !old && !doc.archived && (
          <div className="flex flex-wrap items-center gap-4">
            <Button variant="plain" onClick={() => change("review", args)}>
              Confirm still accurate
            </Button>
            <Button
              variant="quiet"
              onClick={() => {
                if (confirm("Archive this document and remove it from search?"))
                  change("archive", args);
              }}
            >
              Archive
            </Button>
          </div>
        )}
      </div>
    </article>
  );
}
