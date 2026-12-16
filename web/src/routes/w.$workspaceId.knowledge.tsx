import { createFileRoute } from "@tanstack/react-router";
import { useEffect, useMemo, useState } from "react";
import { Button, Card, Field, Problem } from "#/components/ui";
import { Permissions } from "#/components/knowledge/Permissions";
import {
  Editor,
  ProposalReview,
  Reader,
} from "#/components/knowledge/Documents";
import { client, date, due } from "#/lib/knowledge";
import type { Doc, Full, Library, Request, Results } from "#/lib/knowledge";

type Location = { collection?: string; doc?: string; version?: number };
export const Route = createFileRoute("/w/$workspaceId/knowledge")({
  ssr: false,
  validateSearch: (raw: Record<string, unknown>): Location => ({
    collection: typeof raw.collection === "string" ? raw.collection : undefined,
    doc: typeof raw.doc === "string" ? raw.doc : undefined,
    version: typeof raw.version === "number" ? raw.version : undefined,
  }),
  head: () => ({ meta: [{ title: "Knowledge · yaklet" }] }),
  component: Knowledge,
});

function Knowledge() {
  const { workspace, me } = Route.useRouteContext();
  const { collection = "company", doc, version } = Route.useSearch();
  return (
    <div
      data-desk
      className="mx-auto max-w-6xl px-4 pt-4 pb-10 text-ink md:px-7 md:pt-5"
    >
      <h1 className="mb-4 text-lg font-semibold">Knowledge</h1>
      {workspace.guest ? (
        <Problem>Knowledge is available to full members only.</Problem>
      ) : (
        <LibraryPage
          key={[workspace.id, me.user.id, collection, doc, version].join("/")}
          workspace={workspace.id}
          self={me.user.id}
          scope={collection}
          id={doc}
          version={version}
        />
      )}
    </div>
  );
}

type View =
  | "Documents"
  | "Needs review"
  | "Archived"
  | "Proposals"
  | "Editor"
  | "Permissions"
  | "Agents";
function LibraryPage({
  workspace,
  self,
  scope,
  id,
  version,
}: {
  workspace: string;
  self: string;
  scope: string;
  id?: string;
  version?: number;
}) {
  const navigate = Route.useNavigate();
  const [collectionsOpen, showCollections] = useState(false);
  const request = useMemo(() => client(workspace, scope), [workspace, scope]);
  const [data, setData] = useState<Library>();
  const [document, setDocument] = useState<Full>();
  const [view, setView] = useState<View>("Documents");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [round, setRound] = useState(0);
  const [notice, setNotice] = useState("");
  const [conflict, setConflict] = useState<Full>();
  const go = (collection: string, doc?: string, v?: number) =>
    void navigate({ search: { collection, doc, version: v } });
  const open = (doc: string, v?: number) => go(scope, doc, v);
  function back() {
    setView("Documents");
    setError("");
    setConflict(undefined);
    setNotice("");
    if (id) go(scope);
  }
  useEffect(() => {
    let live = true;
    const hide = (e: Error) => {
      if (live) {
        setData(undefined);
        setDocument(undefined);
        setConflict(undefined);
        setError(e.message);
      }
    };
    async function load() {
      try {
        const library = await request<Library>("list");
        const selected = id
          ? await request<Full>("read", { id, version })
          : undefined;
        if (!live) return;
        setData(library);
        setDocument(selected);
        setError("");
      } catch (e) {
        hide(e as Error);
      }
    }
    void load();
    // Revalidate restricted access on return to the tab and during long reads.
    // Never overwrite an editor's base revision during a background refresh.
    async function check() {
      if (window.document.hidden) return;
      try {
        const groups = await request<Library["collections"]>("collections");
        if (!groups.some((c) => c.id === scope))
          hide(new Error("Access to this collection has changed."));
      } catch (e) {
        hide(e as Error);
      }
    }
    window.addEventListener("focus", check);
    const timer = window.setInterval(check, 30000);
    return () => {
      live = false;
      window.removeEventListener("focus", check);
      clearInterval(timer);
    };
  }, [id, scope, request, round, version]);

  async function change(action: string, fields: Record<string, unknown>) {
    if (busy) return;
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const result = await request<Doc | string | boolean>(action, fields);
      if (action === "set_collection" && typeof result === "string") {
        if (scope !== result) {
          await navigate({ search: { collection: result } });
          return;
        }
        setView("Documents");
        setNotice("Access saved.");
      } else if (typeof result === "object" && action !== "decide") {
        // The route key mounts the newly saved revision. Do not briefly
        // render or refetch the previous revision while navigating.
        await navigate({
          search: {
            collection: scope,
            doc: result.id,
            version: result.version,
          },
        });
        return;
      } else {
        setNotice(
          action === "access"
            ? "Agent access updated."
            : fields.accept
              ? "Proposal published."
              : "Proposal rejected.",
        );
      }
      setRound((n) => n + 1);
    } catch (e) {
      setError((e as Error).message);
      if (action === "save" && id) {
        try {
          const latest = await request<Full>("read", { id });
          if (latest.version !== document?.version) setConflict(latest);
        } catch {
          setConflict(undefined);
        }
      }
    } finally {
      setBusy(false);
    }
  }

  if (!data)
    return (
      <Card>
        {error ? (
          <>
            <Problem>{error}</Problem>
            <Button
              className="mt-4"
              variant="plain"
              onClick={() => {
                setRound((n) => n + 1);
                go("company");
              }}
            >
              Open company library
            </Button>
          </>
        ) : (
          "Opening library…"
        )}
      </Card>
    );
  const current = data.collections.find((c) => c.id === scope)!;
  const edit = current.permission !== "read";
  const active = data.documents.filter((d) => !d.archived);
  const review = active.filter((d) => d.warnings.length > 0);
  const archived = data.documents.filter((d) => d.archived);
  const tabs: [View, number][] = [
    ["Documents", active.length],
    ["Needs review", review.length],
    ["Archived", archived.length],
    ["Proposals", data.proposals.length],
  ];
  const latest = data.documents.find((d) => d.id === id);
  const enter = (v: View) => {
    if (view === "Editor" && !confirm("Leave without saving this draft?"))
      return;
    showCollections(false);
    setView(v);
    setError("");
    setNotice("");
    setConflict(undefined);
  };
  return (
    <fieldset
      disabled={busy}
      className="grid min-w-0 grid-cols-1 items-start gap-3 md:gap-6 md:grid-cols-[210px_minmax(0,1fr)]"
    >
      <nav aria-label="Knowledge collections">
        <button
          type="button"
          aria-expanded={collectionsOpen}
          onClick={() => showCollections(!collectionsOpen)}
          className="flex min-h-10 w-full cursor-pointer items-center justify-between gap-2 rounded-md bg-ground px-3 text-sm font-semibold text-ink-soft md:hidden"
        >
          Collections &amp; access
          <span aria-hidden>{collectionsOpen ? "−" : "+"}</span>
        </button>
        <div
          className={
            collectionsOpen
              ? "space-y-3 pt-3 md:pt-0"
              : "hidden space-y-3 md:block"
          }
        >
          <div className="hidden px-2 text-xs font-medium text-ink-soft md:block">
            Collections
          </div>
          <div className="max-h-72 overflow-y-auto">
            {data.collections.map((c) => (
              <button
                key={c.id}
                className={
                  "flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left wrap-anywhere hover:bg-blue-wash " +
                  (scope === c.id
                    ? "bg-[#eeeef1] font-semibold text-ink"
                    : "text-ink-soft")
                }
                aria-current={scope === c.id ? "page" : undefined}
                onClick={() => {
                  if (
                    view === "Editor" &&
                    !confirm("Leave without saving this draft?")
                  )
                    return;
                  showCollections(false);
                  if (c.id === scope) back();
                  else go(c.id);
                }}
              >
                {c.id === "company" ? (
                  <span aria-hidden>▤</span>
                ) : (
                  <svg
                    width="14"
                    height="16"
                    className="shrink-0"
                    viewBox="0 0 16 18"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.5"
                    aria-label="Restricted"
                  >
                    <rect x="2" y="7" width="12" height="9" rx="2" />
                    <path d="M5 7V5a3 3 0 016 0v2" />
                  </svg>
                )}
                {c.name}
              </button>
            ))}
          </div>
          <div className="flex flex-col items-start gap-1 px-2 pt-1 text-sm">
            {data.manager && (
              <Button variant="quiet" onClick={() => enter("Permissions")}>
                {scope === "company"
                  ? "+ Restricted collection"
                  : "Manage access"}
              </Button>
            )}
            {!!data.agents.length && (
              <Button variant="quiet" onClick={() => enter("Agents")}>
                Your agents
              </Button>
            )}
          </div>
        </div>
      </nav>
      <section className="min-w-0 space-y-3 md:border-l md:border-line md:pl-6">
        <header className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <h2 className="text-[16px] font-semibold wrap-anywhere">
              {current.name}
            </h2>
            <div className="text-xs text-ink-soft">
              {scope === "company"
                ? "All full workspace members"
                : "Restricted collection"}{" "}
              ·{" "}
              {current.permission === "read"
                ? "Read only"
                : data.manager
                  ? "Manager"
                  : "Editor"}
            </div>
          </div>
          {view === "Editor" || view === "Permissions" ? null : id ||
            view === "Agents" ? (
            <Button variant="quiet" onClick={back}>
              All documents
            </Button>
          ) : (
            edit && (
              <Button onClick={() => enter("Editor")}>+ New document</Button>
            )
          )}
        </header>
        <Problem>{error}</Problem>
        {notice && (
          <p
            className="rounded-lg bg-mint-wash p-2 text-sm text-mint"
            role="status"
          >
            {notice}
          </p>
        )}
        {conflict && (
          <details>
            <summary>
              Read the latest version (v{conflict.version}) before merging your
              draft
            </summary>
            <pre className="my-3 whitespace-pre-wrap wrap-anywhere">
              {conflict.body}
            </pre>
            <Button
              variant="plain"
              onClick={() => {
                setDocument(conflict);
                setConflict(undefined);
                setError("");
              }}
            >
              Use v{conflict.version} as the new base and keep my draft
            </Button>
          </details>
        )}
        {view === "Permissions" ? (
          <Permissions
            data={data}
            self={self}
            scope={current}
            cancel={back}
            save={(name, grants) =>
              void change("set_collection", {
                name,
                base: current.version,
                grants,
              })
            }
          />
        ) : view === "Agents" ? (
          <div className="space-y-3">
            <h3 className="font-semibold">Your agents</h3>
            <p className="text-sm text-ink-soft">
              These settings apply across the workspace. Proposals require human
              approval. Restricted documents also require a collection manager’s
              grant and are only available in your direct chat with the agent.
              Retrieved text can reach its model provider.
            </p>
            {data.agents.map((a) => (
              <label
                className="flex flex-wrap items-center justify-between gap-2 border-t border-line pt-3"
                key={a.id}
              >
                {a.name}
                <select
                  value={a.access}
                  className="rounded border border-line p-2"
                  onChange={(e) =>
                    void change("access", {
                      agent_id: a.id,
                      access: e.target.value,
                    })
                  }
                >
                  <option value="off">Off</option>
                  <option value="read">Read</option>
                  <option value="propose">Read and propose</option>
                </select>
              </label>
            ))}
          </div>
        ) : view === "Editor" ? (
          <Editor
            scope={current}
            doc={document}
            docs={data.documents}
            cancel={() => {
              setView("Documents");
              setError("");
              setConflict(undefined);
            }}
            save={(draft) =>
              void change("save", {
                draft: { ...draft, base: document?.version ?? 0 },
              })
            }
          />
        ) : document && latest ? (
          <Reader
            doc={document}
            latest={latest}
            request={request}
            open={open}
            change={change}
            edit={edit ? () => enter("Editor") : undefined}
          />
        ) : (
          <>
            <select
              className="min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-sm font-semibold sm:hidden"
              aria-label="Document view"
              value={view}
              onChange={(event) => enter(event.target.value as View)}
            >
              {tabs.map(([v, n]) => (
                <option key={v} value={v}>
                  {v} · {n}
                </option>
              ))}
            </select>
            <div className="hidden flex-wrap gap-x-5 border-b border-line text-sm sm:flex">
              {tabs.map(([v, n]) => (
                <button
                  key={v}
                  aria-pressed={v === view}
                  className={
                    "cursor-pointer border-b-2 py-1.5 font-medium " +
                    (v === view
                      ? "border-ink text-ink"
                      : "border-transparent text-ink-soft hover:text-blue")
                  }
                  onClick={() => enter(v)}
                >
                  {v} · {n}
                </button>
              ))}
            </div>
            {view === "Proposals" ? (
              data.proposals.length ? (
                data.proposals.map((p) => (
                  <ProposalReview
                    key={p.id}
                    proposal={p}
                    request={request}
                    manager={data.manager}
                    decide={(accept) =>
                      void change("decide", { proposal: p.id, accept })
                    }
                  />
                ))
              ) : (
                <p>No changes waiting for review.</p>
              )
            ) : (
              <Documents
                key={view}
                request={request}
                view={view}
                docs={
                  view === "Archived"
                    ? archived
                    : view === "Needs review"
                      ? review
                      : active
                }
                open={open}
              />
            )}
            <Button
              variant="quiet"
              className="text-sm"
              onClick={() => setRound((n) => n + 1)}
            >
              Refresh
            </Button>
          </>
        )}
      </section>
    </fieldset>
  );
}

function Documents({
  request,
  docs,
  view,
  open,
}: {
  request: Request;
  docs: Doc[];
  view: View;
  open: (id: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [literal, setLiteral] = useState(false);
  const [results, setResults] = useState<Results>();
  const [problem, setProblem] = useState("");
  const [loading, setLoading] = useState(false);
  useEffect(() => {
    let live = true;
    setResults(undefined);
    setProblem("");
    if (!query.trim()) {
      setLoading(false);
      return;
    }
    setLoading(true);
    const timer = setTimeout(() => {
      request<Results>("search", { query, literal })
        .then((r) => {
          if (live) setResults(r);
        })
        .catch((e) => {
          if (live) setProblem(e.message);
        })
        .finally(() => {
          if (live) setLoading(false);
        });
    }, 220);
    return () => {
      clearTimeout(timer);
      live = false;
    };
  }, [request, query, literal, docs]);
  const rows =
    results?.hits ??
    (query.trim()
      ? []
      : docs.map((document) => ({ document, excerpt: "", line: undefined })));
  const folder = (path: string) => path.slice(0, path.lastIndexOf("/") + 1);
  return (
    <>
      {view === "Needs review" && docs.length > 0 && (
        <div className="rounded-xl bg-blue-wash p-4 text-sm">
          <strong>Check the source before updating a policy</strong>
          <p>
            Open the affected documents and compare their versions. Matching
            facts clear the conflict automatically.
          </p>
        </div>
      )}
      {view === "Documents" && (
        <div className="flex flex-wrap items-center gap-3 sm:flex-nowrap">
          <Field
            quietLabel
            type="search"
            label="Search documents"
            className="text-sm"
            placeholder="Search documents"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <label className="flex shrink-0 items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={literal}
              onChange={(e) => setLiteral(e.target.checked)}
            />
            Exact text
          </label>
        </div>
      )}
      <Problem>{problem}</Problem>
      {loading ? (
        <p>Searching…</p>
      ) : (
        rows.length === 0 && (
          <p className="py-6 text-ink-soft">
            {query
              ? "No matches in this batch."
              : view === "Needs review"
                ? "All current documents passed the review checks."
                : view === "Archived"
                  ? "No archived documents."
                  : "Start with a policy, a runbook or a guide. Use a path like support/refunds.md to organize documents into folders."}
          </p>
        )
      )}
      {rows.map(({ document: d, excerpt, line }, i) => {
        const dir = folder(d.path);
        return (
          <div key={d.id} className="mt-0">
            {dir && (!i || dir !== folder(rows[i - 1].document.path)) && (
              <h3 className="mt-4 mb-0.5 text-xs font-semibold text-ink-soft">
                {dir}
              </h3>
            )}
            <button
              className="-mx-2 w-[calc(100%+1rem)] cursor-pointer rounded-md px-2 py-2 text-left wrap-anywhere hover:bg-ground"
              onClick={() => open(d.id)}
            >
              <span className="flex flex-wrap items-center justify-between gap-x-3">
                <span className="text-[14px] font-medium">
                  {d.path.slice(dir.length)}
                </span>
                <span className="text-xs text-ink-soft">
                  v{d.version} · {d.owner}
                </span>
              </span>
              {excerpt && (
                <span className="mt-1 block font-mono text-sm">
                  {line} · {excerpt}
                </span>
              )}
              <span className="mt-0.5 block text-xs text-ink-soft">
                {d.note} · Review by {date(due(d))}
              </span>
              {!d.archived && d.warnings.length > 0 && (
                <span className="mt-0.5 block text-xs text-amber-800">
                  Needs review · {d.warnings.join(" · ")}
                </span>
              )}
            </button>
          </div>
        );
      })}
      {results?.next != null && (
        <Button
          variant="plain"
          onClick={() =>
            void request<Results>("search", {
              query,
              literal,
              offset: results.next,
            })
              .then((r) =>
                setResults({ ...r, hits: [...results.hits, ...r.hits] }),
              )
              .catch((e) => setProblem(e.message))
          }
        >
          Search next batch
        </Button>
      )}
    </>
  );
}
