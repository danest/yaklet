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
import { Logo } from "#/components/Logo";
import { Page } from "#/components/ui";
import { SOMETHING_WRONG } from "#/lib/messages";
import { forgetChats, forgetDrafts } from "#/lib/chat";
import { getMe, signOut } from "#/server/yaklet";
import appCss from "../styles.css?url";

// The bar along the top: deep orange while developing, the same as the
// desktop app's development builds, so a local page is never mistaken for
// the real site.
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
      // under them; the app is light only.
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
  const chat = /^\/w\/[^/]+\/?$/.test(pathname);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");

  async function leave() {
    setBusy(true);
    setProblem("");
    try {
      await signOut();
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

  const bar = BAR;

  return (
    <header
      className="pt-[env(safe-area-inset-top)] text-white"
      style={{ backgroundColor: bar }}
    >
      <div
        className={`mx-auto flex h-11 w-full items-center justify-between pr-[max(1rem,env(safe-area-inset-right))] pl-[max(1rem,env(safe-area-inset-left))] ${chat ? "" : home ? "max-w-4xl" : "max-w-xl"}`}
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
