// A channel's pages, its "Sites" beside its messages (docs/pages.md): each a
// small web page the workspace keeps, shown in a sandboxed frame, so its
// code runs on no site's origin and can't reach anyone's session.
import { Component, forwardRef, useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import type { RefObject } from "react";
import type { Chat, ChatState } from "#/lib/chat";
import { managesPeople } from "#/lib/protocol";
import type { Channel, PageAsks, PageOpen, PageTab, PageVersion } from "#/lib/protocol";
import { Icon, LinkButton, Pill, composing, fileSize, isTouch, titleIfCut, whenSaid } from "./shared";

/** What a page's frame may do: run its code, show forms, open windows that
 * aren't sandboxed (links out), dialogs and downloads; never be its site. */
export const PAGE_SANDBOX = "allow-scripts allow-forms allow-popups allow-popups-to-escape-sandbox allow-modals allow-downloads";

/** What's shown under a channel's header, by its tab: its messages, the
 * list of its sites, or one of them. */
export type SiteTab = { kind: "messages" } | { kind: "sites"; chosen?: boolean } | { kind: "site"; id: string };

/** With more sites than this in a channel, their list has a box to find
 * one by name. */
const SITES_SEARCHED_PAST = 8;

/** The tabs under a channel's header: its messages, its sites, and the site
 * last opened there, to go back to in one click. However many sites a
 * channel has, that's three tabs at most: the rest are in the list "Sites"
 * opens. */
export function PageTabs({ channel, showing, recent, choose }: { channel: Channel; showing: SiteTab; recent?: PageTab; choose: (tab: SiteTab) => void }) {
  const pages = channel.pages ?? [];
  if (pages.length === 0) return null;
  // Buttons that say which is shown, rather than tabs: what each shows
  // replaces the messages, with no panel of its own to point to.
  const tab = (key: string, chosen: boolean, onClick: () => void, children: ReactNode, grows = false) => (
    <button
      key={key}
      type="button"
      aria-current={chosen ? "page" : undefined}
      onClick={onClick}
      className={`flex cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-[14px] whitespace-nowrap ${grows ? "min-w-0 max-w-60" : "shrink-0"} ${chosen ? "border-blue font-semibold text-ink" : "border-transparent text-ink-soft hover:text-ink"}`}
    >
      {children}
    </button>
  );
  return (
    <nav aria-label="Messages and sites" data-page-tabs className="flex shrink-0 border-b border-line px-2 md:px-3">
      {tab("messages", showing.kind === "messages", () => choose({ kind: "messages" }), "Messages")}
      {tab(
        "sites",
        showing.kind === "sites",
        () => choose({ kind: "sites", chosen: true }),
        <>
          Sites <span className="text-[12px] font-normal text-ink-soft">{pages.length}</span>
        </>,
      )}
      {recent &&
        tab(
          "recent",
          showing.kind === "site" && showing.id === recent.id,
          () => choose({ kind: "site", id: recent.id }),
          <>
            <span className="shrink-0 text-ink-soft">
              <Icon name="globe" size={14} />
            </span>
            {/* A long name gives way: it's in full in the list. */}
            <bdi className="min-w-0 truncate" onMouseEnter={titleIfCut}>
              {recent.title}
            </bdi>
          </>,
          true,
        )}
    </nav>
  );
}

/** A channel's sites the list shows: those whose name has every word of
 * `query` in it, the newest (the one changed last) first. */
export function sitesInOrder(pages: PageTab[], query: string): PageTab[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return pages.filter((site) => words.every((word) => site.title.toLowerCase().includes(word))).sort((a, b) => b.updated_at_ms - a.updated_at_ms);
}

/** A channel's sites, the newest first, in place of its messages while
 * "Sites" is chosen: each with who changed it last and when, and whether
 * it's published. With many, a box finds one by name. Escape goes back to
 * the messages. `takeKeys` when it was asked for, rather than shown because
 * the site that was shown went: the keys come to it (its box, or the list,
 * so Escape works at once), but on a touch screen, where the keyboard
 * would cover half of it. */
export function SiteList({ state, channel, takeKeys, open, back }: { state: ChatState; channel: Channel; takeKeys: boolean; open: (pageId: string) => void; back: () => void }) {
  const pages = channel.pages ?? [];
  const searched = pages.length > SITES_SEARCHED_PAST;
  const [query, setQuery] = useState("");
  const list = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!takeKeys) return;
    if (searched && !isTouch()) box.current?.focus({ preventScroll: true });
    else list.current?.focus({ preventScroll: true });
    // Once, as it opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const sites = sitesInOrder(pages, searched ? query : "");
  return (
    <div
      ref={list}
      tabIndex={-1}
      data-site-list
      onKeyDown={(event) => {
        if (event.key !== "Escape" || composing(event)) return;
        event.preventDefault();
        back();
      }}
      className="flex min-h-0 flex-1 flex-col outline-none"
    >
      <div className="flex shrink-0 flex-col gap-2.5 px-3 pt-3 pb-1.5 md:px-4">
        {searched && (
          <input
            ref={box}
            type="search"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !composing(event) && sites[0]) open(sites[0].id);
            }}
            placeholder="Find a site"
            aria-label="Find a site"
            enterKeyHint="go"
            className="min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base"
          />
        )}
        <p className="text-[13px] text-ink-soft">{pages.length === 1 ? "1 site" : `${pages.length} sites, the newest first`}</p>
      </div>
      <ul className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-1.5 pb-3 md:px-2.5">
        {sites.map((site) => (
          <li key={site.id}>
            <button type="button" onClick={() => open(site.id)} className="flex w-full cursor-pointer items-center gap-3 rounded-lg px-3 py-2.5 text-left hover:bg-blue-tint active:bg-blue-wash">
              <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-blue-wash text-blue">
                <Icon name="globe" />
              </span>
              <span className="flex min-w-0 flex-1 flex-col">
                {/* The name in full: it's how one's told from another. */}
                <bdi className="font-semibold break-words text-ink">{site.title}</bdi>
                <span className="truncate text-[13px] text-ink-soft">
                  Version {site.version}, by {state.people[site.updated_by]?.name ?? "Someone"}, {whenSaid(site.updated_at_ms)}
                </span>
              </span>
              {site.published && <Pill tone="blue">Published</Pill>}
            </button>
          </li>
        ))}
        {sites.length === 0 && <li className="px-3 py-2 text-ink-soft">No site’s name has that in it.</li>}
      </ul>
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
  // Its public address, if it's published.
  const [publicUrl, setPublicUrl] = useState<string | undefined>();
  usePageBridge(chat, state, pageId, channel, frameUrl, frameRef);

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

  // What it asks of the vault, for the version it's at.
  const [asks, setAsks] = useState<PageAsks | undefined>();
  useEffect(() => {
    let gone = false;
    setAsks(undefined);
    chat
      .pageAsks(pageId)
      .then((answer) => !gone && setAsks(answer))
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, [chat, pageId, version]);

  // Published (here or by someone else, at whichever address): its public
  // address, from yaklet; unpublished, none.
  const published = page.published;
  const publishedId = published?.id;
  useEffect(() => {
    setPublicUrl(undefined);
    if (!publishedId) return;
    let gone = false;
    chat
      .openPage(pageId)
      .then((answer) => !gone && setPublicUrl(answer.published_url))
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, [chat, pageId, publishedId]);

  const me = state.me ? state.people[state.me] : undefined;
  const madeByMe = page.created_by === state.me || state.people[page.created_by]?.agent?.owner_id === state.me;
  const mayRemove = !me?.guest && (madeByMe || managesPeople(me?.role));
  const writable = !channel.archived && !me?.guest;
  const manages = !me?.guest && managesPeople(me?.role);
  const mayPublish = writable && manages;
  // Taking it away only shows it to fewer: whoever can change it, too, and
  // owners and admins even in an archived channel.
  const mayUnpublish = manages || writable;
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
        {/* On a phone the links go under it, rather than squeezing it. */}
        <span className="min-w-48 flex-1 truncate">
          Version {page.version}, by {who}, {whenSaid(page.updated_at_ms)}
        </span>
        {opened && (
          <a href={opened.url} target="_blank" rel="noreferrer" className="font-semibold text-blue hover:underline">
            Open in a new tab
          </a>
        )}
        {publicUrl && published && (
          <a href={publicUrl} target="_blank" rel="noreferrer" className="font-semibold text-mint hover:underline" data-page-public>
            {published.version === page.version ? "Public" : `Public: version ${published.version}`}
          </a>
        )}
        {mayPublish && (!published || published.version !== page.version) && (
          <LinkButton
            disabled={busy}
            onClick={() => {
              const said = published
                ? `Publish version ${page.version} of “${page.title}” at its public address, in place of version ${published.version}?`
                : `Publish version ${page.version} of “${page.title}” at a public address? Anyone with it sees this version, without signing in, until it's unpublished or another's published.`;
              if (window.confirm(said)) act(() => chat.publishPage(pageId).then((answer) => setPublicUrl(answer.url)));
            }}
          >
            {published ? `Publish version ${page.version}` : "Publish"}
          </LinkButton>
        )}
        {mayUnpublish && published && (
          <LinkButton disabled={busy} onClick={() => act(() => chat.unpublishPage(pageId).then(() => setPublicUrl(undefined)))}>
            Unpublish
          </LinkButton>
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
      {asks && asks.asks.length > 0 && (
        <div className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b border-line bg-blue-tint px-3 py-1.5 text-[13px]" data-page-asks>
          <span className="min-w-0 flex-1">
            {asks.allowed ? "Uses " : "Asks to use "}
            {asks.asks.map((ask, n) => (
              <span key={n}>
                {n > 0 && "; "}
                <b>{ask.secret}</b> to <b>{hostOf(ask.url)}</b> {ask.url} ({ask.methods.join(", ")}), {ask.header ? `in its ${ask.header} header` : `as its ${ask.query} parameter`}
              </span>
            ))}
            {asks.allowed
              ? `, allowed by ${state.people[asks.allowed_by ?? ""]?.name ?? "someone"}.`
              : asks.allowed_version
                ? `: allowed for version ${asks.allowed_version}, and changed since.`
                : ": not allowed yet."}
            {(asks.problems ?? []).map((problem) => (
              <span key={problem} className="block text-coral">
                {problem}
              </span>
            ))}
          </span>
          {mayPublish && !asks.allowed && !(asks.problems ?? []).length && (
            <LinkButton disabled={busy} onClick={() => act(() => chat.allowPageAsks(pageId, asks.version).then(setAsks))}>
              Allow
            </LinkButton>
          )}
          {manages && asks.allowed_by && (
            <LinkButton danger disabled={busy} onClick={() => act(() => chat.forbidPageAsks(pageId).then(() => chat.pageAsks(pageId).then(setAsks)))}>
              Take back
            </LinkButton>
          )}
        </div>
      )}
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
 * second, and the most one can be: a page asking in a loop, or sending a
 * lot, is told to slow down. */
const PAGE_ASKS_AT_ONCE = 4;
const PAGE_ASKS_A_SECOND = 20;
const PAGE_ASK_MOST = 512 * 1024;

/** How often whether a page may still read its channel is asked again,
 * besides whenever the channel changes. */
const PAGE_LISTEN_CHECK_MS = 2 * 60_000;

/**
 * Answers a page's questions (its `.yaklet/page.js`), as whoever's looking,
 * which yaklet checks: its values, setting one, and its channel's newest
 * messages. Tells it as its values change, and of its channel's messages,
 * once yaklet says it may read them, as they're said, edited and deleted.
 *
 * Only the page loaded by `frameUrl` is answered: it says hello with its own
 * address, which has the token no other site knows (the frame says nothing
 * of where it is), and gets a port of its own. Everything goes through that
 * port, which goes when the frame goes anywhere else: so a site the frame's
 * taken to by a link never hears anything, nor asks.
 */
function usePageBridge(chat: Chat, state: ChatState, pageId: string, channel: Channel, frameUrl: string | undefined, frameRef: RefObject<HTMLIFrameElement | null>) {
  const port = useRef<MessagePort | null>(null);
  const listening = useRef(false);
  const tell = (said: object) => port.current?.postMessage({ yaklet: 1, ...said });

  useEffect(() => {
    if (!frameUrl) return;
    const root = new URL(frameUrl, window.location.href).href;
    let live = true;
    let mine: MessagePort | null = null;
    let answered = "";
    let atOnce = 0;
    let second = { began: 0, count: 0 };
    const ask = (asked: { yaklet?: unknown; id?: unknown; op?: unknown; args?: unknown } | null, from: MessagePort) => {
      if (!asked || asked.yaklet !== 1 || typeof asked.id !== "number" || typeof asked.op !== "string") return;
      const id = asked.id;
      const answer = (result: unknown, error?: string) => {
        if (live && from === mine) from.postMessage(error === undefined ? { yaklet: 1, id, result } : { yaklet: 1, id, error });
      };
      const now = Date.now();
      if (now - second.began >= 1000) second = { began: now, count: 0 };
      second.count += 1;
      if (atOnce >= PAGE_ASKS_AT_ONCE || second.count > PAGE_ASKS_A_SECOND) return answer(undefined, "This page is asking too often. Slow down.");
      if (JSON.stringify(asked).length > PAGE_ASK_MOST) return answer(undefined, "That's more than a page asks at once.");
      const args = (asked.args && typeof asked.args === "object" ? asked.args : {}) as Record<string, unknown>;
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
        case "fetch": {
          const headers: Record<string, string> = {};
          if (args.headers && typeof args.headers === "object") {
            for (const [name, value] of Object.entries(args.headers as Record<string, unknown>)) headers[name] = String(value);
          }
          work = chat.pageFetch(pageId, {
            url: String(args.url ?? ""),
            method: typeof args.method === "string" ? args.method : undefined,
            headers,
            body: typeof args.body === "string" ? args.body : undefined,
            secret: typeof args.secret === "string" ? args.secret : undefined,
          });
          break;
        }
        case "channel.listen":
          work = chat.pageChannel(pageId, 1).then((read) => {
            if (live && from === mine) listening.current = read.readable;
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
    const onHello = (event: MessageEvent) => {
      const frame = frameRef.current;
      if (!frame || event.source !== frame.contentWindow) return;
      const said = event.data as { yaklet?: unknown; hello?: unknown; from?: unknown; nonce?: unknown } | null;
      if (!said || said.yaklet !== 1 || said.hello !== true || typeof said.from !== "string" || typeof said.nonce !== "string") return;
      if (!said.from.startsWith(root)) return;
      // Its hello again (it says it until it's heard): it has its port.
      if (said.nonce === answered) return;
      answered = said.nonce;
      // A page loaded again (or another of its files) starts again.
      mine?.close();
      const pair = new MessageChannel();
      const ours = pair.port1;
      mine = ours;
      port.current = ours;
      listening.current = false;
      ours.onmessage = (asked) => live && ask(asked.data, ours);
      (event.source as Window).postMessage({ yaklet: 1, port: true }, "*", [pair.port2]);
    };
    window.addEventListener("message", onHello);
    const stop = chat.onPageData((change) => {
      if (change.page_id !== pageId) return;
      const { key, value, updated_by, updated_at_ms } = change;
      tell({ event: "data", change: { key, value, updated_by, updated_at_ms } });
    });
    return () => {
      live = false;
      mine?.close();
      port.current = null;
      listening.current = false;
      window.removeEventListener("message", onHello);
      stop();
    };
  }, [chat, pageId, frameUrl]);

  // Whether it may still read its channel, asked again as the channel
  // changes (someone leaving it, say) and every so often: once whoever
  // wrote it can't see the channel, it hears nothing more.
  useEffect(() => {
    let gone = false;
    const check = () => {
      if (!listening.current) return;
      chat
        .pageChannel(pageId, 1)
        .then((read) => {
          if (!gone) listening.current = listening.current && read.readable;
        })
        .catch(() => {});
    };
    check();
    const every = setInterval(check, PAGE_LISTEN_CHECK_MS);
    return () => {
      gone = true;
      clearInterval(every);
    };
  }, [chat, pageId, channel]);

  // Back after the connection dropped: what changed meanwhile wasn't heard,
  // so the page reads its values (and messages) again.
  const connection = state.connection;
  const wasOpen = useRef(connection === "open");
  useEffect(() => {
    if (connection === "open" && !wasOpen.current) tell({ event: "data", change: { resync: true } });
    wasOpen.current = connection === "open";
  }, [connection]);

  // Its channel's messages, once it may read them: new ones (after the
  // newest there was when it opened), and those edited (an agent's answer
  // as it's written, say) or deleted.
  const messages = state.messages[channel.id];
  const said = useRef<Map<number, string> | undefined>(undefined);
  useEffect(() => {
    // Not loaded yet: what loads later isn't new.
    if (!messages) return;
    const before = said.current;
    const now = new Map(messages.map((message) => [message.id, message.body]));
    said.current = now;
    if (!before) return;
    const newest = Math.max(0, ...before.keys());
    for (const message of messages) {
      const was = before.get(message.id);
      if (was === message.body || (was === undefined && message.id < newest)) continue;
      if (!listening.current) continue;
      const { id, author_id, author, body, sent_at_ms } = message;
      tell({ event: "message", change: { id, author_id, author, text: body, sent_at_ms, edited: was !== undefined } });
    }
    const oldest = messages[0]?.id ?? 0;
    for (const id of before.keys()) {
      if (id >= oldest && !now.has(id) && listening.current) tell({ event: "message", change: { id, deleted: true } });
    }
  }, [messages]);
}

/** An address's host, or the address itself if it isn't one. */
function hostOf(url: string): string {
  return URL.canParse(url) ? new URL(url).host : url;
}

/**
 * Keeps whatever goes wrong showing a page to the page: a page (or its
 * yaklet.json) is anyone's, and nothing in it should take the chat around
 * it down. Its tabs, and the way back to the messages, stay.
 */
export class PageBoundary extends Component<{ children: ReactNode; close: () => void }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return (
      <div className="flex min-h-0 flex-1 flex-col items-start gap-2 p-4 text-[14px] text-ink-soft" data-page-failed>
        <p>This page couldn't be shown here.</p>
        <button type="button" className="cursor-pointer font-semibold text-blue hover:underline" onClick={this.props.close}>
          Back to the messages
        </button>
      </div>
    );
  }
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
