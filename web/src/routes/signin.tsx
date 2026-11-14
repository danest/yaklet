import { createFileRoute, redirect, useRouter } from "@tanstack/react-router";
import { useState } from "react";
import type { FormEvent } from "react";
import { Button, Card, Field, Page, Problem } from "#/components/ui";
import { getServerInfo, requestCode, verifyCode } from "#/server/yaklet";

export const Route = createFileRoute("/signin")({
  // An invitation email links here with the invited address filled in.
  validateSearch: (search: Record<string, unknown>): { email?: string } => ({
    email: typeof search.email === "string" ? search.email : undefined,
  }),
  beforeLoad: ({ context }) => {
    if (context.me) throw redirect({ to: "/" });
  },
  loader: () => getServerInfo(),
  component: SignIn,
});

function SignIn() {
  const info = Route.useLoaderData();
  const invited = Route.useSearch().email;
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
    const result = await requestCode({ data: { email } });
    setBusy(false);
    if (result.ok) setCodeSent(true);
    else setProblem(result.error);
  }

  async function checkCode(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    const result = await verifyCode({ data: { email, code } });
    if (!result.ok) {
      setBusy(false);
      setProblem(result.error);
      return;
    }
    await router.invalidate();
    await router.navigate({ to: "/" });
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
        {info.dev_inbox ? (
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
        ) : (
          !info.sends_email && (
            <p className="mt-3 rounded-lg bg-blue-wash px-3 py-2 text-sm">
              This server has no email set up yet, so the code is in the server
              log instead.
            </p>
          )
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
