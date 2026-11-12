import { Link } from "@tanstack/react-router";
import type { ReactNode } from "react";

/** Set this to the public source repository to show "View the source" links. */
const REPO_URL = "";

/** Price of the hosted plan, shown in several places. */
const HOSTED_PRICE = "$10";

const primaryLink =
  "pressable inline-flex min-h-10 items-center justify-center rounded-lg bg-blue px-4 font-semibold text-white no-underline hover:bg-blue-deep";
const quietLink =
  "inline-flex min-h-10 items-center font-semibold text-blue no-underline hover:underline";

/*
 * Type scale, largest to smallest:
 *   hero 44 bold · section title 20 semibold · item title 15 semibold
 *   · body 15 · supporting text 14 · meta 13
 */

export function Landing() {
  return (
    <div className="bg-paper">
      <div className="mx-auto w-full max-w-4xl px-4">
        <Hero />
        <Setup />
        <Features />
        <Pricing />
        <Questions />
        <Footer />
      </div>
    </div>
  );
}

function Section({
  id,
  title,
  children,
}: {
  id?: string;
  title: string;
  children: ReactNode;
}) {
  return (
    <section id={id} className="scroll-mt-4 border-t border-line py-8">
      <h2 className="text-xl font-semibold tracking-tight">{title}</h2>
      <div className="mt-4">{children}</div>
    </section>
  );
}

/** A short title over a line or two of supporting text. */
function Item({ title, children }: { title: ReactNode; children: ReactNode }) {
  return (
    <div>
      <div className="font-semibold">{title}</div>
      <p className="mt-0.5 text-sm leading-snug text-ink-soft">{children}</p>
    </div>
  );
}

function Hero() {
  return (
    <section className="grid items-center gap-10 pt-12 pb-12 md:grid-cols-[1fr_1fr]">
      <div>
        <h1 className="text-[44px] leading-[1.05] font-bold tracking-[-0.025em]">
          Chat for your team.
        </h1>
        <p className="mt-3 max-w-[38ch] text-[17px] leading-normal text-ink-soft">
          Simple group chat for small businesses. Open source and free to run
          yourself, or {HOSTED_PRICE} a month for your whole company if we host
          it.
        </p>
        <div className="mt-5 flex flex-wrap items-center gap-x-5 gap-y-1">
          <Link to="/signin" className={primaryLink}>
            Start your team
          </Link>
          <a href="#self-host" className={quietLink}>
            Host it yourself, free
          </a>
        </div>
      </div>
      <ChatPreview />
    </section>
  );
}

/** An illustration of a yaklet channel; not a screenshot. */
function ChatPreview() {
  const messages = [
    {
      who: "Maya",
      tint: "bg-blue-wash text-blue-deep",
      time: "9:02 AM",
      lines: ["Morning! The Hendricks order shipped last night."],
    },
    {
      who: "Jon",
      tint: "bg-mint-wash text-mint",
      time: "9:04 AM",
      lines: ["Nice. I’ll let them know.", "Invoice goes out today too."],
    },
    {
      who: "Priya",
      tint: "bg-coral-wash text-coral",
      time: "9:10 AM",
      lines: ["Can someone cover the front desk at 2? Dentist."],
    },
    {
      who: "Maya",
      tint: "bg-blue-wash text-blue-deep",
      time: "9:11 AM",
      lines: ["Got you covered."],
    },
  ];
  return (
    <div
      aria-hidden="true"
      className="raised overflow-hidden rounded-xl bg-paper text-sm leading-snug"
    >
      <div className="flex items-baseline gap-2.5 bg-blue px-3.5 py-2 text-white">
        <span className="font-semibold">Acme Bakery</span>
        <span className="text-white/75"># general</span>
      </div>
      <div className="space-y-2.5 px-3.5 py-3">
        {messages.map((message, index) => (
          <div key={index} className="flex gap-2.5">
            <span
              className={`grid size-7 shrink-0 place-items-center rounded-full text-xs font-bold ${message.tint}`}
            >
              {message.who.charAt(0)}
            </span>
            <div className="min-w-0">
              <div>
                <span className="font-semibold">{message.who}</span>{" "}
                <span className="text-[11px] tabular-nums text-ink-soft">
                  {message.time}
                </span>
              </div>
              {message.lines.map((line) => (
                <div key={line}>{line}</div>
              ))}
            </div>
          </div>
        ))}
      </div>
      <div className="px-3.5 pb-3">
        <div className="rounded-lg border border-field px-3 py-1.5 text-ink-soft">
          Message #general
        </div>
      </div>
    </div>
  );
}

function Setup() {
  const steps = [
    ["Enter your email", "We send a 6-digit code. No password to remember."],
    [
      "Name your workspace",
      "One workspace for your company, ready right away.",
    ],
    [
      "Invite your team",
      "Type their email addresses. They sign in and they’re in.",
    ],
  ];
  return (
    <Section title="Up and chatting in about a minute">
      <ol className="grid gap-x-8 gap-y-3.5 sm:grid-cols-3">
        {steps.map(([title, text], index) => (
          <li key={title}>
            <Item
              title={
                <>
                  <span className="tabular-nums text-blue">{index + 1}.</span>{" "}
                  {title}
                </>
              }
            >
              {text}
            </Item>
          </li>
        ))}
      </ol>
    </Section>
  );
}

function Features() {
  const features = [
    [
      "Real-time chat",
      "Messages show up for everyone the instant they’re sent.",
    ],
    [
      "Channels",
      "Public ones for everyone, private ones for just the people you add.",
    ],
    [
      "Direct messages",
      "One-on-one conversations, right next to your channels.",
    ],
    [
      "History that stays",
      "Come back tomorrow and the conversation is still there.",
    ],
    [
      "A real desktop app",
      "A fast native app written in Rust, not a browser in disguise.",
    ],
    ["Open source", "Read the code, change it, run it on your own account."],
  ];
  return (
    <Section title="What you get">
      <div className="grid gap-x-8 gap-y-3.5 sm:grid-cols-2 md:grid-cols-3">
        {features.map(([title, text]) => (
          <Item key={title} title={title}>
            {text}
          </Item>
        ))}
      </div>
      <p className="mt-4 text-sm text-ink-soft">
        yaklet is young and deliberately small. Next up: file sharing.
      </p>
    </Section>
  );
}

function Pricing() {
  return (
    <Section
      id="pricing"
      title={`Free if you host it. ${HOSTED_PRICE} a month if we do.`}
    >
      <div className="grid gap-x-8 gap-y-8 sm:grid-cols-2">
        <Plan
          id="self-host"
          name="Self-hosted"
          price="Free"
          note="open source, forever"
          points={[
            "Runs in your own Cloudflare account",
            "Built for Cloudflare’s free plan",
            "Your messages stay on your account",
          ]}
        >
          <pre className="overflow-x-auto rounded-lg bg-ink px-3 py-2.5 text-[13px] leading-relaxed text-white">
            <code>{`cd crates/server && wrangler deploy
cd web && npm install && npm run deploy`}</code>
          </pre>
          <p className="mt-2 text-sm leading-snug text-ink-soft">
            The first person to sign in creates the workspace. After that, only
            people you invite get in.
          </p>
          {REPO_URL && (
            <a href={REPO_URL} className={quietLink}>
              View the source
            </a>
          )}
        </Plan>
        <Plan
          name="Hosted by us"
          price={HOSTED_PRICE}
          note="a month, for the whole company"
          points={[
            "Nothing to install or look after",
            "One flat price, not per person",
            "Sign up with just your email",
          ]}
        >
          <Link to="/signin" className={primaryLink}>
            Start your team
          </Link>
        </Plan>
      </div>
    </Section>
  );
}

function Plan({
  id,
  name,
  price,
  note,
  points,
  children,
}: {
  id?: string;
  name: string;
  price: string;
  note: string;
  points: string[];
  children: ReactNode;
}) {
  return (
    <div id={id} className="scroll-mt-4">
      <h3 className="text-[13px] font-semibold text-ink-soft">{name}</h3>
      <p className="mt-0.5">
        <span className="text-3xl font-bold tracking-tight">{price}</span>{" "}
        <span className="text-sm text-ink-soft">{note}</span>
      </p>
      <ul className="mt-2 mb-3 list-none space-y-0.5 p-0">
        {points.map((point) => (
          <li key={point}>{point}</li>
        ))}
      </ul>
      {children}
    </div>
  );
}

function Questions() {
  const questions: [string, string][] = [
    [
      "Is it really free?",
      "Yes. yaklet is open source, and you can run it on your own Cloudflare account at no charge from us.",
    ],
    [
      "Who can read our messages?",
      "Only people who belong to your workspace. Nobody gets in without an invitation to their email address.",
    ],
    [
      "What does the hosted version cost?",
      `${HOSTED_PRICE} a month for your whole company, however many people you have.`,
    ],
    [
      "Do we need passwords?",
      "No. Each person signs in with a 6-digit code sent to their email.",
    ],
    [
      "Can we run it on our own account?",
      "Yes, that’s the point. Self-hosting takes two commands, and your messages live in your own Cloudflare account.",
    ],
    [
      "What’s missing?",
      "yaklet is new. It has channels and direct messages, but no file sharing yet, and chat happens in the desktop app rather than the browser.",
    ],
  ];
  return (
    <Section id="questions" title="Questions">
      <div className="grid gap-x-8 gap-y-3.5 sm:grid-cols-2">
        {questions.map(([question, answer]) => (
          <Item key={question} title={question}>
            {answer}
          </Item>
        ))}
      </div>
    </Section>
  );
}

function Footer() {
  return (
    <footer className="flex flex-wrap items-center justify-between gap-3 border-t border-line py-5 text-[13px] text-ink-soft">
      <span>yaklet · open source team chat</span>
      <span className="flex gap-5">
        <a href="#pricing" className="text-blue no-underline hover:underline">
          Pricing
        </a>
        <a href="#questions" className="text-blue no-underline hover:underline">
          Questions
        </a>
        <Link to="/signin" className="text-blue no-underline hover:underline">
          Sign in
        </Link>
      </span>
    </footer>
  );
}
