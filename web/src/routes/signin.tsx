import { safeReturn } from "#/lib/links";
import { createFileRoute, redirect, useRouter } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import { Button, Card, Field, Page, Problem } from "#/components/ui";
import { forgetChats, forgetDrafts } from "#/lib/chat-session";
import { SOMETHING_WRONG } from "#/lib/messages";
import {
  getServerInfo,
  peekSignInLink,
  requestCode,
  setUpServer,
  signOut,
  signInWithLink,
  verifyCode,
} from "#/server/yaklet";

/** A sign-in link's or setup link's token: plain, so a made-up link can't
 * put other words on the page or in a request. */
function looksLikeToken(value: unknown): value is string {
  return typeof value === "string" && /^[A-Za-z0-9_.~-]{1,200}$/.test(value);
}

function looksLikeEmail(value: unknown): value is string {
  return (
    typeof value === "string" &&
    value.length <= 254 &&
    /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value)
  );
}

export const Route = createFileRoute("/signin")({
  // An invitation email links here with the invited address filled in.
  // Anything that isn't shaped like an email address is ignored, so a
  // made-up link can't put other words on the page.
  validateSearch: (
    search: Record<string, unknown>,
  ): { email?: string; link?: string; setup?: string; returnTo?:string } => ({
    returnTo: safeReturn(search.returnTo) === "/" ? undefined : safeReturn(search.returnTo),
    email: looksLikeEmail(search.email) ? search.email : undefined,
    // A sign-in link someone made, and the server's setup link.
    link: looksLikeToken(search.link) ? search.link : undefined,
    setup: looksLikeToken(search.setup) ? search.setup : undefined,
  }),
  beforeLoad: ({ context, search }) => {
    if (!context.me) return;
    // A link opened while signed in: the page offers to sign out first.
    if (search.link || search.setup) return;
    // Someone already signed in has nothing to do here, unless they followed
    // an invitation for a different address. Then the page offers to sign out.
    const invited = search.email?.toLowerCase();
    if (!invited || invited === context.me.user.email.toLowerCase()) {
      throw redirect({ to: "/" });
    }
  },
  loader: () => getServerInfo(),
  component: SignIn,
});

function SignIn() {
  const { me } = Route.useRouteContext();
  const { email: invited, link, setup: inAddress } = Route.useSearch();
  // Kept once read, as the page takes it out of the address.
  const [setup] = useState(inAddress);
  if (me && (link || setup)) {
    return <SignOutFirst current={me.user.email} />;
  }
  if (me && invited) {
    return <SignOutFirst invited={invited} current={me.user.email} />;
  }
  if (link) return <OpenLink token={link} />;
  if (setup) return <SetUp token={setup} />;
  return <SignInForm invited={invited} />;
}

/** A sign-in link opened: says whose account it is, and signs in only
 * when asked, so a link sent to trick someone into another's account, or
 * opened by a mail scanner, does nothing. */
function OpenLink({ token }: { token: string }) {
  const router = useRouter();
  const [email, setEmail] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    void (async () => {
      try {
        const result = await peekSignInLink({ data: { link: token } });
        if (!result.ok) return setProblem(result.error);
        setEmail(result.value.email);
      } catch {
        setProblem(SOMETHING_WRONG);
      }
    })();
  }, [token]);
  async function signIn() {
    setBusy(true);
    setProblem("");
    try {
      const result = await signInWithLink({ data: { link: token } });
      if (!result.ok) return setProblem(result.error);
      const destination = safeReturn(new URL(location.href).searchParams.get("returnTo"));
      if (destination !== "/") location.replace(destination);
      else await router.navigate({ to: "/" });
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Page centered>
      <Card className="mx-auto max-w-sm">
        <h1 className="text-[22px] font-bold">
          {problem ? "That link didn’t work" : "Sign in with a link"}
        </h1>
        {email && !problem && (
          <>
            <p className="mt-1 text-sm text-ink-soft" data-link-for>
              This link signs you in as <strong className="text-ink">{email}</strong>. Use it only if that’s you.
            </p>
            <Button busy={busy} className="mt-4 w-full" onClick={() => void signIn()}>
              Sign in as {email}
            </Button>
          </>
        )}
        <Problem>{problem}</Problem>
        {problem && <PasteLink />}
      </Card>
    </Page>
  );
}

/** The server's setup link: its first owner signs in, as an address of
 * theirs, to make its workspace. */
function SetUp({ token: fromLink }: { token?: string }) {
  const [token, setToken] = useState(fromLink ?? "");
  const router = useRouter();
  const [email, setEmail] = useState("");
  // Out of the address bar and history once read: it signs in owners.
  useEffect(() => {
    if (fromLink) void router.navigate({ to: "/signin", search: {}, replace: true });
  }, [router, fromLink]);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  async function start(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    try {
      const result = await setUpServer({ data: { token, email } });
      if (!result.ok) return setProblem(result.error);
      const destination = safeReturn(new URL(location.href).searchParams.get("returnTo"));
      if (destination !== "/") location.replace(destination);
      else await router.navigate({ to: "/" });
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Page centered>
      <Card className="mx-auto max-w-sm">
        <h1 className="text-[22px] font-bold">Set up Yaklet</h1>
        <p className="mt-1 text-sm text-ink-soft" data-setup-note>
          Create your owner account. Your email is used for sign-in. No email will be sent.
        </p>
        <form onSubmit={start} className="mt-4 space-y-3">
          <Field
            label="Your email address"
            type="email"
            name="email"
            autoComplete="email"
            placeholder="you@company.com"
            required
            autoFocus
            value={email}
            onChange={(event) => setEmail(event.target.value)}
          />
          {!fromLink && (
            <Field
              label="Setup token from Cloudflare"
              type="password"
              name="setup-token"
              autoComplete="off"
              placeholder="SETUP_TOKEN"
              required
              minLength={16}
              value={token}
              onChange={(event) => setToken(event.target.value)}
            />
          )}
          <Button type="submit" busy={busy} className="w-full">
            Continue
          </Button>
        </form>
        <Problem>{problem}</Problem>
      </Card>
    </Page>
  );
}

/** Signs in with a sign-in link pasted here. */
function PasteLink({ autoFocus = false }: { autoFocus?: boolean }) {
  const router = useRouter();
  const [link, setLink] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  async function use(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    try {
      const result = await signInWithLink({ data: { link } });
      if (!result.ok) return setProblem(result.error);
      const destination = safeReturn(new URL(location.href).searchParams.get("returnTo"));
      if (destination !== "/") location.replace(destination);
      else await router.navigate({ to: "/" });
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }
  return (
    <form onSubmit={use} className="mt-4 space-y-3" data-paste-link>
      <Field
        label="Sign-in link"
        name="link"
        autoComplete="off"
        placeholder="https://…/signin?link=…"
        required
        autoFocus={autoFocus}
        value={link}
        onChange={(event) => setLink(event.target.value)}
      />
      <Button type="submit" busy={busy} className="w-full">
        Sign in with the link
      </Button>
      <Problem>{problem}</Problem>
    </form>
  );
}

function SignOutFirst({
  invited,
  current,
}: {
  invited?: string;
  current: string;
}) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");

  async function leave() {
    setBusy(true);
    setProblem("");
    try {
      await signOut();
      // Nothing of theirs stays in this tab for whoever signs in next.
      forgetDrafts();
      forgetChats();
      // Nobody is signed in now, so this page shows the sign-in form with
      // the invited address filled in.
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Page centered>
      <Card className="mx-auto max-w-sm">
        <p className="text-[15px]">
          {invited ? (
            <>
              This invitation is for <strong>{invited}</strong>, but you’re
              signed in as <strong>{current}</strong>. Sign out to continue.
            </>
          ) : (
            <>
              You’re signed in as <strong>{current}</strong>. To sign in with
              this link, sign out first.
            </>
          )}
        </p>
        <Button busy={busy} onClick={leave} className="mt-4 w-full">
          Sign out
        </Button>
        <Problem>{problem}</Problem>
      </Card>
    </Page>
  );
}

function SignInForm({ invited }: { invited?: string }) {
  const info = Route.useLoaderData();
  const router = useRouter();
  const [email, setEmail] = useState(invited ?? "");
  const [code, setCode] = useState("");
  const [codeSent, setCodeSent] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");

  async function sendCode(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    try {
      const result = await requestCode({ data: { email } });
      if (result.ok) setCodeSent(true);
      else setProblem(result.error);
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  async function checkCode(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    try {
      const result = await verifyCode({ data: { email, code } });
      if (!result.ok) return setProblem(result.error);
      // Going home asks the server again who is signed in. It goes straight
      // there rather than reloading this page first, which would briefly
      // show "sign out first" if they signed in as someone not invited.
      const destination = safeReturn(new URL(location.href).searchParams.get("returnTo"));
      if (destination !== "/") location.replace(destination);
      else await router.navigate({ to: "/" });
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  // No email: people sign in with links an owner or admin sends, and the
  // server's set up with its setup link.
  if (!info.sends_email) {
    if (info.setup) return <SetUp />;
    const unset = info.can_create_workspace && !info.hosted;
    return (
      <Page centered>
        <Card className="mx-auto max-w-sm">
          <h1 className="text-[22px] font-bold">Welcome to yaklet</h1>
          {unset ? (
            <p className="mt-1 text-sm text-ink-soft" data-setup-note>
              This server doesn’t send email, so it’s set up with a setup link.
              Whoever runs it sets a SETUP_TOKEN secret, then opens this page’s
              address with <code className="text-ink">?setup=</code> and the
              token after it.
            </p>
          ) : (
            <p className="mt-1 text-sm text-ink-soft">
              This server doesn’t send email. Ask an owner or admin of your
              workspace for a sign-in link, and open it, or paste it here.
            </p>
          )}
          {!unset && <PasteLink autoFocus />}
        </Card>
      </Page>
    );
  }

  if (!codeSent) {
    return (
      <Page centered>
        <Card className="mx-auto max-w-sm">
          <h1 className="text-[22px] font-bold">Welcome to yaklet</h1>
          <p className="mt-1 text-sm text-ink-soft">
            We’ll send you a 6-digit code to sign in. New here? The same code
            creates your account.
          </p>
          <form onSubmit={sendCode} className="mt-4 space-y-3">
            <Field
              label="Email address"
              type="email"
              name="email"
              autoComplete="email"
              placeholder="you@company.com"
              required
              autoFocus
              value={email}
              onChange={(event) => setEmail(event.target.value)}
            />
            <Button type="submit" busy={busy} className="w-full">
              Send me a code
            </Button>
          </form>
          <Problem>{problem}</Problem>
          {/* Anyone signed in elsewhere can make one for here. */}
          <details className="mt-4 text-sm" data-have-link>
            <summary className="cursor-pointer text-blue">
              Have a sign-in link?
            </summary>
            <PasteLink />
          </details>
        </Card>
      </Page>
    );
  }

  return (
    <Page centered>
      <Card className="mx-auto max-w-sm">
        <h1 className="text-[22px] font-bold">Check your inbox</h1>
        <p className="mt-1 text-sm text-ink-soft">
          If <strong className="text-ink">{email}</strong> can sign in here, a
          6-digit code is on its way. It works for 10 minutes.
        </p>
        {info.dev_inbox && (
          <p className="mt-3 rounded-lg bg-blue-wash px-3 py-2 text-sm">
            This is a development server, so the email went to{" "}
            <a
              href={info.dev_inbox}
              target="_blank"
              rel="noreferrer"
              className="font-semibold text-blue underline"
            >
              its inbox
            </a>{" "}
            instead.
          </p>
        )}
        <form onSubmit={checkCode} className="mt-4 space-y-3">
          <Field
            label="6-digit code"
            name="code"
            inputMode="numeric"
            autoComplete="one-time-code"
            pattern="[0-9]{6}"
            maxLength={6}
            placeholder="••••••"
            required
            autoFocus
            className="text-center text-2xl tracking-[0.4em]"
            value={code}
            onChange={(event) => setCode(event.target.value.replace(/\D/g, ""))}
          />
          <Button type="submit" busy={busy} className="w-full">
            Sign in
          </Button>
        </form>
        <Problem>{problem}</Problem>
        <Button
          variant="quiet"
          className="mt-3"
          onClick={() => {
            setCodeSent(false);
            setCode("");
            setProblem("");
          }}
        >
          Use a different email
        </Button>
      </Card>
    </Page>
  );
}
