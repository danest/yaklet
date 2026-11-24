// A channel's pages, as tabs beside its messages (docs/pages.md): each a
// small web page the workspace keeps, shown in a sandboxed frame, so its
// code runs on no site's origin and can't reach anyone's session.
import { useEffect, useState } from "react";
import type { Chat, ChatState } from "#/lib/chat";
import { managesPeople } from "#/lib/protocol";
import type { Channel, PageOpen, PageTab, PageVersion } from "#/lib/protocol";
import { LinkButton, fileSize, whenSaid } from "./shared";

/** What a page's frame may do: run its code, show forms, open windows that
 * aren't sandboxed (links out), dialogs and downloads; never be its site. */
export const PAGE_SANDBOX = "allow-scripts allow-forms allow-popups allow-popups-to-escape-sandbox allow-modals allow-downloads";

/** The tabs under a channel's header: its messages, then each page. */
export function PageTabs({ channel, open, choose }: { channel: Channel; open?: string; choose: (pageId?: string) => void }) {
  const pages = channel.pages ?? [];
  if (pages.length === 0) return null;
  const tab = (key: string, label: string, chosen: boolean, onClick: () => void) => (
    <button
      key={key}
      type="button"
      role="tab"
      aria-selected={chosen}
      onClick={onClick}
      className={`shrink-0 cursor-pointer border-b-2 px-3 py-2 text-[14px] ${chosen ? "border-blue font-semibold text-ink" : "border-transparent text-ink-soft hover:text-ink"}`}
    >
      {label}
    </button>
  );
  return (
    <div role="tablist" aria-label="Messages and pages" data-page-tabs className="flex shrink-0 overflow-x-auto border-b border-line px-2 md:px-3">
      {tab("messages", "Messages", !open, () => choose(undefined))}
      {pages.map((page) => tab(page.id, page.title, open === page.id, () => choose(page.id)))}
    </div>
  );
}

/** A page, as it is now, in a sandboxed frame: drawn again when it
 * changes, with its address renewed before it runs out. */
export function PageView({ chat, state, channel, page, close }: { chat: Chat; state: ChatState; channel: Channel; page: PageTab; close: () => void }) {
  const [opened, setOpened] = useState<PageOpen | undefined>();
  // The address the frame loaded the version it shows by: kept when the
  // address is renewed, so the page isn't loaded again, losing its state.
  const [frameUrl, setFrameUrl] = useState<string | undefined>();
  const [problem, setProblem] = useState("");
  const [versions, setVersions] = useState<PageVersion[] | undefined>();
  const [busy, setBusy] = useState(false);
  const pageId = page.id;
  const version = page.version;

  // An address for the version it's at now, and a new one before it runs
  // out, for opening it in a new tab; the frame keeps the first.
  useEffect(() => {
    let gone = false;
    let first = true;
    let renew: ReturnType<typeof setTimeout> | undefined;
    const open = () => {
      chat
        .openPage(pageId)
        .then((answer) => {
          if (gone) return;
          setOpened(answer);
          if (first) setFrameUrl(answer.url);
          first = false;
          setProblem("");
          renew = setTimeout(open, Math.max(60_000, answer.expires_at_ms - Date.now() - 5 * 60_000));
        })
        .catch((error: Error) => !gone && setProblem(error.message));
    };
    open();
    return () => {
      gone = true;
      if (renew) clearTimeout(renew);
    };
  }, [chat, pageId, version]);

  const me = state.me ? state.people[state.me] : undefined;
  const madeByMe = page.created_by === state.me || state.people[page.created_by]?.agent?.owner_id === state.me;
  const mayRemove = !me?.guest && (madeByMe || managesPeople(me?.role));
  const writable = !channel.archived && !me?.guest;
  const who = state.people[page.updated_by]?.name ?? "Someone";

  const showVersions = () => {
    if (versions) return setVersions(undefined);
    chat
      .pageVersions(pageId)
      .then(setVersions)
      .catch((error: Error) => setProblem(error.message));
  };
  const act = (work: () => Promise<unknown>, after?: () => void) => {
    setBusy(true);
    work()
      .then(() => after?.())
      .catch((error: Error) => setProblem(error.message))
      .finally(() => setBusy(false));
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col" data-page-view={pageId}>
      <div className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-3 py-1.5 text-[13px] text-ink-soft">
        <span className="min-w-0 flex-1 truncate">
          Version {page.version}, by {who}, {whenSaid(page.updated_at_ms)}
        </span>
        {opened && (
          <a href={opened.url} target="_blank" rel="noreferrer" className="font-semibold text-blue hover:underline">
            Open in a new tab
          </a>
        )}
        <LinkButton onClick={showVersions}>{versions ? "Hide versions" : "Versions"}</LinkButton>
        {mayRemove && (
          <LinkButton
            danger
            disabled={busy}
            onClick={() => {
              if (window.confirm(`Remove “${page.title}” for everyone in this channel?`)) act(() => chat.removePage(pageId), close);
            }}
          >
            Remove
          </LinkButton>
        )}
      </div>
      {versions && (
        <ul className="max-h-56 shrink-0 overflow-y-auto border-b border-line px-3 py-1 text-[13px]" data-page-versions>
          {versions.map((kept) => (
            <li key={kept.version} className="flex items-center gap-3 py-1">
              <span className="w-20 shrink-0 font-semibold">Version {kept.version}</span>
              <span className="min-w-0 flex-1 truncate text-ink-soft">
                {state.people[kept.made_by]?.name ?? "Someone"}, {whenSaid(kept.made_at_ms)}
                {kept.note ? ` · ${kept.note}` : ""} · {kept.files === 1 ? "1 file" : `${kept.files} files`}, {fileSize(kept.bytes)}
              </span>
              {kept.version === page.version ? (
                <span className="text-ink-soft">Now</span>
              ) : (
                writable && (
                  <LinkButton disabled={busy} onClick={() => act(() => chat.restorePage(pageId, kept.version), () => setVersions(undefined))}>
                    Go back to this
                  </LinkButton>
                )
              )}
            </li>
          ))}
        </ul>
      )}
      {problem && <p className="shrink-0 bg-coral-wash px-3 py-2 text-[14px] text-coral">{problem}</p>}
      {frameUrl ? (
        <PageFrame key={frameUrl} title={page.title} url={frameUrl} />
      ) : (
        !problem && <p className="p-4 text-[14px] text-ink-soft">Opening {page.title}…</p>
      )}
    </div>
  );
}

/** The page's frame, sandboxed as its address is served. */
function PageFrame({ title, url }: { title: string; url: string }) {
  return (
    <iframe
      title={title}
      src={url}
      sandbox={PAGE_SANDBOX}
      referrerPolicy="no-referrer"
      allow=""
      data-page-frame
      className="min-h-0 w-full flex-1 border-0 bg-white"
    />
  );
}
