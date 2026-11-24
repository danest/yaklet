// A channel's pages, as tabs beside its messages (docs/pages.md): each a
// small web page the workspace keeps, shown in a sandboxed frame, so its
// code runs on no site's origin and can't reach anyone's session.
import { forwardRef, useEffect, useRef, useState } from "react";
import type { RefObject } from "react";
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
  const frameRef = useRef<HTMLIFrameElement>(null);
  usePageBridge(chat, state, pageId, channel.id, frameRef);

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
        <PageFrame key={frameUrl} ref={frameRef} title={page.title} url={frameUrl} />
      ) : (
        !problem && <p className="p-4 text-[14px] text-ink-soft">Opening {page.title}…</p>
      )}
    </div>
  );
}

/** How many of a page's questions the app answers at once, and in a
 * second: a page asking in a loop is told to slow down. */
const PAGE_ASKS_AT_ONCE = 4;
const PAGE_ASKS_A_SECOND = 20;

/**
 * Answers a page's questions from its frame (its `.yaklet/page.js`), as
 * whoever's looking, which yaklet checks: its values, setting one, and its
 * channel's newest messages. Only from that frame's window, and only about
 * that page. Tells it as its values change, and of each new message in its
 * channel once yaklet says it may read them.
 */
function usePageBridge(chat: Chat, state: ChatState, pageId: string, channelId: string, frameRef: RefObject<HTMLIFrameElement | null>) {
  const listening = useRef(false);
  const relayedUpTo = useRef<number | undefined>(undefined);
  const tell = (said: object) => frameRef.current?.contentWindow?.postMessage({ yaklet: 1, ...said }, "*");

  useEffect(() => {
    listening.current = false;
    let atOnce = 0;
    let second = { began: 0, count: 0 };
    const onMessage = (event: MessageEvent) => {
      const frame = frameRef.current;
      if (!frame || event.source !== frame.contentWindow) return;
      const asked = event.data as { yaklet?: unknown; id?: unknown; op?: unknown; args?: unknown } | null;
      if (!asked || asked.yaklet !== 1 || typeof asked.id !== "number" || typeof asked.op !== "string") return;
      const id = asked.id;
      const args = (asked.args && typeof asked.args === "object" ? asked.args : {}) as Record<string, unknown>;
      const answer = (result: unknown, error?: string) => tell(error === undefined ? { id, result } : { id, error });
      const now = Date.now();
      if (now - second.began >= 1000) second = { began: now, count: 0 };
      second.count += 1;
      if (atOnce >= PAGE_ASKS_AT_ONCE || second.count > PAGE_ASKS_A_SECOND) return answer(undefined, "This page is asking too often. Slow down.");
      let work: Promise<unknown>;
      switch (asked.op) {
        case "data.get":
          work = chat.pageData(pageId);
          break;
        case "data.set":
          work = chat.setPageDatum(pageId, String(args.key ?? ""), args.value ?? null);
          break;
        case "channel.messages":
          work = chat.pageChannel(pageId, typeof args.limit === "number" ? args.limit : undefined);
          break;
        case "channel.listen":
          work = chat.pageChannel(pageId, 1).then((read) => {
            listening.current = read.readable;
            if (!read.readable) throw new Error(read.why_not ?? "This page can't read its channel.");
            return null;
          });
          break;
        default:
          return answer(undefined, "yaklet doesn't know that.");
      }
      atOnce += 1;
      work
        .then((result) => answer(result), (error: Error) => answer(undefined, error.message))
        .finally(() => {
          atOnce -= 1;
        });
    };
    window.addEventListener("message", onMessage);
    const stop = chat.onPageData((change) => {
      if (change.page_id !== pageId) return;
      const { key, value, updated_by, updated_at_ms } = change;
      tell({ event: "data", change: { key, value, updated_by, updated_at_ms } });
    });
    return () => {
      window.removeEventListener("message", onMessage);
      stop();
    };
  }, [chat, pageId]);

  // New messages in its channel, once it may read them: only those after
  // the newest there was when the page opened.
  const messages = state.messages[channelId];
  useEffect(() => {
    // Not loaded yet: what loads later isn't new.
    if (!messages) return;
    if (relayedUpTo.current === undefined) {
      relayedUpTo.current = messages[messages.length - 1]?.id ?? 0;
      return;
    }
    for (const message of messages) {
      if (message.id <= relayedUpTo.current) continue;
      relayedUpTo.current = message.id;
      if (!listening.current) continue;
      const { id, author_id, author, body, sent_at_ms } = message;
      tell({ event: "message", change: { id, author_id, author, text: body, sent_at_ms } });
    }
  }, [messages]);
}

/** The page's frame, sandboxed as its address is served. */
const PageFrame = forwardRef<HTMLIFrameElement, { title: string; url: string }>(function PageFrame({ title, url }, ref) {
  return (
    <iframe
      ref={ref}
      title={title}
      src={url}
      sandbox={PAGE_SANDBOX}
      referrerPolicy="no-referrer"
      allow=""
      data-page-frame
      className="min-h-0 w-full flex-1 border-0 bg-white"
    />
  );
});
