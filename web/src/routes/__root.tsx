import {
  HeadContent,
  Link,
  Scripts,
  createRootRoute,
  useLocation,
  useRouter,
} from "@tanstack/react-router";
import { useState } from "react";
import type { ReactNode } from "react";
import { PhoneSetup } from "#/components/PhoneSetup";
import { Appearance } from "#/components/Appearance";
import { Logo } from "#/components/Logo";
import { Page } from "#/components/ui";
import { SOMETHING_WRONG } from "#/lib/messages";
import { forgetChats, forgetDrafts } from "#/lib/chat-session";
import { getMe, signOut } from "#/server/yaklet";
import appCss from "../styles.css?url";

// Orange marks local builds. Workspaces use a compact DEV badge,
// while the public pages keep the full brand bar.
const BAR = import.meta.env.DEV ? "#c2560c" : "#1f5fbf";

export const Route = createRootRoute({
  // Every page knows who is signed in. Runs again after router.invalidate().
  beforeLoad: async () => ({ me: await getMe() }),
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      // Edge to edge on a phone (each part pads itself clear of the notch
      // and the home bar), and the keyboard shrinks the page rather than
      // covering the box being typed in.
      {
        name: "viewport",
        content: "width=device-width, initial-scale=1, viewport-fit=cover, interactive-widget=resizes-content",
      },
      // The phone's status bar and the browser's own the colour of the bar
      // under them. The workspace can override the public theme.
      { name: "theme-color", content: BAR },
      { name: "color-scheme", content: "light" },
      { title: "yaklet · chat for your team" },
      {
        name: "description",
        content:
          "Simple team chat for small businesses. Open source and free to host yourself, or hosted for a flat monthly price.",
      },
    ],
    links: [
      { rel: "stylesheet", href: appCss },
      { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" },
      // iPhones and iPads use this when someone adds yaklet to their home screen.
      { rel: "manifest", href: "/app.webmanifest" },
      { rel: "apple-touch-icon", href: "/apple-touch-icon.png" },
    ],
  }),
  shellComponent: Shell,
  notFoundComponent: NotFound,
});

function Shell({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <head>
        <HeadContent />
      </head>
      <body>
        <TopBar />
        <main>{children}</main>
        <Scripts />
      </body>
    </html>
  );
}

function TopBar() {
  const { me } = Route.useRouteContext();
  const router = useRouter();
  const { pathname } = useLocation();
  // The signed-out homepage is wider than the app pages, and a workspace's
  // chat fills the window.
  const home = !me && pathname === "/";
  const workspaceId = /^\/w\/([^/]+)/.exec(pathname)?.[1];
  const workspace = me?.workspaces.find((w) => w.id === workspaceId);
  const chat = /^\/w\/[^/]+\/?$/.test(pathname);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");

  async function leave() {
    setBusy(true);
    setProblem("");
    try {
      await signOut();
      if (typeof caches !== "undefined") await caches.delete("yaklet-alerts").catch(()=>{});
      // Unsent drafts, and the chats, stay with whoever wrote them, not
      // this browser.
      forgetDrafts();
      forgetChats();
      await router.invalidate();
      await router.navigate({ to: "/signin" });
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  if (workspace && me) {
    return (
      <header data-web-bar className="bg-ground pt-[env(safe-area-inset-top)] pr-[env(safe-area-inset-right)] pl-[env(safe-area-inset-left)] text-[13px] text-ink-soft shadow-[inset_0_-1px_var(--color-line)]">
        <div className="flex h-9 items-center gap-2 px-4">
          <Link to="/" className="inline-flex h-full shrink-0 items-center gap-1.5 font-bold text-ink">
            <Logo height={16} color="currentColor" dots="var(--color-paper)" />
            yaklet
          </Link>
          {import.meta.env.DEV && (
            <span className="rounded bg-orange-100 px-1 text-[10px] font-bold tracking-wide text-orange-800">DEV</span>
          )}
          {!chat && (
            <>
              <span aria-hidden className="text-field">/</span>
              <Link to="/w/$workspaceId" params={{ workspaceId: workspace.id }}
                className="min-w-0 truncate font-medium hover:text-ink" title={workspace.name + " chat"}>
                {workspace.name} chat
              </Link>
            </>
          )}
          <div className="ml-auto flex min-w-0 items-center gap-2 text-xs max-sm:shrink-0">
            <span className="hidden truncate sm:block" title={me.user.email}>{me.user.email}</span>
            <PhoneSetup />
            <Appearance />
            <button type="button" onClick={leave} disabled={busy}
              className="h-9 shrink-0 cursor-pointer font-medium hover:text-ink disabled:opacity-60">
              {busy ? "One sec…" : "Sign out"}
            </button>
          </div>
        </div>
        {problem && <p role="alert" className="bg-coral-wash px-4 py-2 text-center text-sm text-coral">{problem}</p>}
      </header>
    );
  }

  const bar = BAR;

  return (
    <header
      className="pt-[env(safe-area-inset-top)] pr-[env(safe-area-inset-right)] pl-[env(safe-area-inset-left)] text-white"
      style={{ backgroundColor: bar }}
    >
      <div
        className={`mx-auto flex h-11 w-full items-center justify-between px-4 ${home ? "max-w-4xl" : "max-w-xl"}`}
      >
        <Link
          to="/"
          className="flex items-center gap-1.5 text-white no-underline"
        >
          <Logo height={20} color="#ffffff" dots={bar} />
          <span className="text-[17px] font-bold">yaklet</span>
        </Link>
        {home && (
          <nav className="flex items-center gap-5 text-[13px] font-medium">
            <a
              href="#pricing"
              className="hidden text-white no-underline hover:underline sm:inline"
            >
              Pricing
            </a>
            <a
              href="#questions"
              className="hidden text-white no-underline hover:underline sm:inline"
            >
              Questions
            </a>
            <Link
              to="/signin"
              className="flex min-h-11 items-center text-white no-underline hover:underline"
            >
              Sign in
            </Link>
          </nav>
        )}
        {me && (
          <div className="flex items-center gap-4 text-[13px]">
            <span className="hidden text-white/80 sm:inline">
              {me.user.email}
            </span>
            <button
              type="button"
              onClick={leave}
              disabled={busy}
              className="min-h-11 cursor-pointer font-medium text-white underline-offset-4 hover:underline disabled:cursor-not-allowed disabled:opacity-60"
            >
              {busy ? "One sec…" : "Sign out"}
            </button>
          </div>
        )}
      </div>
      {problem && (
        <p
          role="alert"
          className="bg-coral-wash px-4 py-2 text-center text-sm font-medium text-coral"
        >
          {problem}
        </p>
      )}
    </header>
  );
}

function NotFound() {
  return (
    <Page>
      <div className="pt-10 text-center">
        <h1 className="text-3xl font-bold">This page wandered off</h1>
        <p className="mt-2 text-ink-soft">
          It may have moved, or you may not have access to it.
        </p>
        <Link to="/" className="mt-6 inline-block font-semibold text-blue">
          Back to your workspaces
        </Link>
      </div>
    </Page>
  );
}
