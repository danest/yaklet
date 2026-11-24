// People: the card for someone, opened from their picture or name, and
// your own profile, with your picture, name, bio and status.
import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import type { Chat, ChatState } from "#/lib/chat";
import { statusOf } from "#/lib/chat";
import { MAX_BIO_CHARS, MAX_NAME_CHARS, MAX_STATUS_CHARS, runtimeName, tidyBio, tidyStatusText, visible } from "#/lib/protocol";
import type { Agent, Status } from "#/lib/protocol";
import { loadImage } from "#/lib/uploads";
import { getMe, getServerInfo, setEmailMissed, updateName } from "#/server/yaklet";
import { EmojiPicker } from "./EmojiPicker";
import {
  Icon,
  LinkButton,
  PaneFrame,
  PersonPicture,
  Pill,
  PrimaryButton,
  SectionTitle,
  capitalized,
  endOfDay,
  endOfWeek,
  guestLabel,
  roleName,
  statusLine,
  untilNote,
} from "./shared";

/** What an agent is: its kind, and the model it uses. */
function agentKind(agent: Agent): string {
  return agent.model ? `${runtimeName(agent.runtime)} · ${agent.model}` : runtimeName(agent.runtime);
}

export function ProfileCard({
  chat,
  state,
  userId,
  workspaceName,
  close,
  message,
  editProfile,
}: {
  chat: Chat;
  state: ChatState;
  userId: string;
  workspaceName: string;
  close: () => void;
  message: (userId: string) => void;
  editProfile: () => void;
}) {
  const person = state.people[userId];
  const you = userId === state.me;
  const online = state.online.has(userId);
  const name = person?.name ?? "Someone";
  const agent = person?.agent;
  const mine = !!agent && agent.owner_id === state.me;
  const status = statusOf(state, userId);
  const card = useRef<HTMLDivElement>(null);
  const closing = useRef(close);
  closing.current = close;

  // Esc closes the card alone, not a thread behind it; the card takes the
  // keyboard once, as it opens.
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      closing.current();
    };
    document.addEventListener("keydown", key, true);
    card.current?.focus();
    return () => document.removeEventListener("keydown", key, true);
  }, []);

  const presence = agent
    ? online
      ? `${agentKind(agent)} · running on ${state.people[agent.owner_id]?.name ?? "someone"}'s computer`
      : `${agentKind(agent)} · not running`
    : online
      ? you
        ? "Online · you"
        : "Online now"
      : you
        ? "Offline · you"
        : "Offline";

  return (
    // A long bio on a short screen scrolls the card, rather than cutting it
    // off with its button out of reach.
    <div
      className="fade-in fixed inset-0 z-40 flex items-start justify-center overflow-y-auto overscroll-contain bg-[#0b1a33]/30 p-4 pt-[10vh]"
      onPointerDown={(event) => {
        // Not a press on its scrollbar, which is part of it.
        const backdrop = event.currentTarget;
        if (event.clientX - backdrop.getBoundingClientRect().left < backdrop.clientWidth) close();
      }}
    >
      <div
        ref={card}
        tabIndex={-1}
        role="dialog"
        aria-label={name}
        onPointerDown={(event) => event.stopPropagation()}
        className="floating appear flex w-full max-w-sm flex-col items-center gap-3 rounded-2xl bg-paper p-6 text-center"
        style={{ outline: "none" }}
      >
        <PersonPicture person={person} workspaceId={chat.workspaceId} size={120} />
        <div className="flex flex-col items-center gap-1">
          <h2 dir="auto" className="text-[20px] font-bold break-words">
            {name}
          </h2>
          <div className="flex flex-wrap justify-center gap-1">
            {person?.role && person.role !== "member" && <Pill tone="blue">{roleName(person.role)}</Pill>}
            {person?.guest && <Pill tone="amber">{guestLabel(person.guest)}</Pill>}
            {person?.external && <Pill tone="blue">From {person.external}</Pill>}
          </div>
          {person?.external ? (
            <p className="text-[14px] text-ink-soft" data-external>
              In {person.external}'s own workspace, met in a channel shared with {workspaceName}.
            </p>
          ) : (
            <p className="flex items-center gap-1.5 text-[14px] text-ink-soft">
              <span className={`inline-block size-2 rounded-full ${online ? "bg-[#2e8540]" : "border border-field"}`} />
              {presence}
            </p>
          )}
          {status && (
            <p dir="auto" className="pt-1 text-[14px] break-words">
              {statusLine(status)}
            </p>
          )}
        </div>
        {agent ? (
          <p className="text-[14px] text-ink-soft">
            {mine
              ? "An AI assistant of yours. It works while yaklet is open on the computer that runs it."
              : `An AI assistant of ${state.people[agent.owner_id]?.name ?? "someone"}'s. It works while yaklet is open on their computer.`}
          </p>
        ) : person?.bio ? (
          <p dir="auto" className="w-full text-[14px] break-words whitespace-pre-wrap">
            {person.bio}
          </p>
        ) : (
          <p className="text-[14px] text-ink-soft">{you ? "You haven't written anything about yourself yet." : "Nothing written here yet."}</p>
        )}
        <div className="pt-1">
          {person?.removed ? (
            <p className="text-ink-soft">No longer in {workspaceName}.</p>
          ) : person?.external ? (
            <p className="text-ink-soft">There's no direct message with {name}: they're in another organization.</p>
          ) : agent && !mine ? (
            <p className="text-ink-soft">
              Only {state.people[agent.owner_id]?.name ?? "its owner"} can message {name} for now.
            </p>
          ) : you ? (
            <PrimaryButton onClick={editProfile}>Edit profile</PrimaryButton>
          ) : (
            <PrimaryButton onClick={() => message(userId)}>Message {name}</PrimaryButton>
          )}
        </div>
      </div>
    </div>
  );
}

type ClearAfter = { kind: "as-set"; until: number } | { kind: "never" | "hour" | "four-hours" | "today" | "week" };

const STATUS_PRESETS: [string, string, ClearAfter["kind"]][] = [
  ["📅", "In a meeting", "hour"],
  ["🚌", "Commuting", "hour"],
  ["🤒", "Out sick", "today"],
  ["🌴", "On vacation", "never"],
  ["🏠", "Working remotely", "today"],
];

const CLEAR_LABELS: Record<Exclude<ClearAfter["kind"], "as-set">, string> = {
  never: "Don't clear",
  hour: "1 hour",
  "four-hours": "4 hours",
  today: "Today",
  week: "This week",
};

function clearUntil(clear: ClearAfter): number | undefined {
  const now = Date.now();
  switch (clear.kind) {
    case "as-set":
      return clear.until;
    case "never":
      return undefined;
    case "hour":
      return now + 60 * 60 * 1000;
    case "four-hours":
      return now + 4 * 60 * 60 * 1000;
    case "today":
      return endOfDay();
    case "week":
      return endOfWeek();
  }
}

/** The middle square of an image, at most 512 pixels a side: a PNG if any
 * of it is see-through, else a JPEG, as the app makes pictures. */
async function squarePicture(file: File): Promise<{ blob: Blob; side: number }> {
  // The right way up, as a phone's photo is shown.
  const image = await loadImage(file);
  if (!image) throw new Error(`${file.name} isn't an image this browser can read.`);
  const bitmap = { width: image.naturalWidth, height: image.naturalHeight };
  const side = Math.min(bitmap.width, bitmap.height);
  const out = Math.min(side, 512);
  const canvas = document.createElement("canvas");
  canvas.width = out;
  canvas.height = out;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Pictures can't be made in this browser.");
  context.imageSmoothingQuality = "high";
  context.drawImage(image, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, out, out);
  const pixels = context.getImageData(0, 0, out, out).data;
  let seeThrough = false;
  for (let i = 3; i < pixels.length; i += 4) {
    if (pixels[i] < 255) {
      seeThrough = true;
      break;
    }
  }
  const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, seeThrough ? "image/png" : "image/jpeg", 0.88));
  if (!blob) throw new Error("That picture couldn't be made.");
  return { blob, side: out };
}

/** Your profile: your picture, name, what you've written about yourself,
 * your status, and whether you're emailed about what you miss. */
export function ProfilePane({ chat, state, workspaceName, back }: { chat: Chat; state: ChatState; workspaceName: string; back: () => void }) {
  const me = state.me ?? "";
  const person = state.people[me];
  const current = statusOf(state, me);
  const [name, setName] = useState(person?.name ?? "");
  const [bio, setBio] = useState(person?.bio ?? "");
  const [emoji, setEmoji] = useState(current?.emoji ?? "");
  const [text, setText] = useState(current?.text ?? "");
  const [clear, setClear] = useState<ClearAfter>(current?.until_ms !== undefined ? { kind: "as-set", until: current.until_ms } : { kind: "never" });
  const [emailMissed, setEmail] = useState<boolean | undefined>();
  const [picking, setPicking] = useState(false);
  const [pictureBusy, setPictureBusy] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const emojiButton = useRef<HTMLButtonElement>(null);
  const file = useRef<HTMLInputElement>(null);
  const statusBox = useRef<HTMLInputElement>(null);
  const setUntil = clear.kind === "as-set" ? clear.until : current?.until_ms;

  useEffect(() => {
    let live = true;
    // Only where the server sends email.
    void Promise.all([getMe(), getServerInfo()])
      .then(([me, info]) => live && me && info.sends_email && setEmail(me.email_missed ?? true))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);

  async function choosePicture(chosen: File) {
    setPictureBusy(true);
    setProblem("");
    try {
      const { blob, side } = await squarePicture(chosen);
      // It shows when the server tells everyone, as with any change.
      await chat.setPicture(blob, side, side);
    } catch (error) {
      setProblem((error as Error).message);
    } finally {
      setPictureBusy(false);
    }
  }

  async function removePicture() {
    setPictureBusy(true);
    setProblem("");
    try {
      await chat.removePicture();
    } catch (error) {
      setProblem((error as Error).message);
    } finally {
      setPictureBusy(false);
    }
  }

  async function changeEmail(on: boolean) {
    setProblem("");
    const result = await setEmailMissed({ data: { on } }).catch(() => undefined);
    if (result?.ok) setEmail(on);
    else setProblem(result && !result.ok ? result.error : "That didn't save. Try again.");
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    // Tidied as the server will, so an unchanged name stays unchanged.
    const tidiedName = visible(name).trim();
    const tidiedBio = tidyBio(bio);
    const words = tidyStatusText(text);
    const problem = !tidiedName
      ? "Enter your name."
      : [...tidiedName].length > MAX_NAME_CHARS
        ? `A name can be up to ${MAX_NAME_CHARS} characters.`
        : tidiedBio === undefined
          ? `A bio can be up to ${MAX_BIO_CHARS} characters.`
          : [...words].length > MAX_STATUS_CHARS
            ? `A status can be up to ${MAX_STATUS_CHARS} characters.`
            : "";
    if (problem) return setProblem(problem);
    let status: Status | null = null;
    if (emoji.trim() || words) {
      const until = clearUntil(clear);
      // Over while the form was open: there's no status to save.
      status = until !== undefined && until <= Date.now() ? null : { emoji: emoji.trim() || "💬", text: words, until_ms: until };
    }
    const sameStatus =
      (status === null && !current) ||
      (!!status && !!current && status.emoji === current.emoji && status.text === (current.text ?? "") && status.until_ms === current.until_ms);
    const rename = tidiedName !== person?.name ? tidiedName : undefined;
    const newBio = tidiedBio !== (person?.bio ?? "") ? tidiedBio : undefined;
    if (sameStatus && rename === undefined && newBio === undefined) return back();
    setBusy(true);
    setProblem("");
    try {
      // The status first: if it's refused, as when the time it ends has
      // passed by the server's clock, nothing else has changed yet. What
      // changed comes back as the server tells everyone.
      if (!sameStatus) await chat.setStatus(status);
      if (rename !== undefined) {
        const renamed = await updateName({ data: { name: rename } });
        if (!renamed.ok) throw new Error(renamed.error);
      }
      if (newBio !== undefined) await chat.setBio(newBio);
      back();
    } catch (error) {
      setProblem((error as Error).message);
    } finally {
      setBusy(false);
    }
  }

  const choices: ClearAfter[] = [
    ...(setUntil !== undefined && clear.kind === "as-set" ? [clear] : []),
    { kind: "never" },
    { kind: "hour" },
    { kind: "four-hours" },
    { kind: "today" },
    { kind: "week" },
  ];
  const bioCount = [...(tidyBio(bio) ?? bio)].length;

  return (
    <PaneFrame title="Your profile" back={back}>
      <form onSubmit={save} className="space-y-1.5">
        <div className="flex items-center gap-4 pb-3">
          <PersonPicture person={person} workspaceId={chat.workspaceId} size={72} />
          <div className="flex flex-col gap-1">
            {pictureBusy ? (
              <span className="text-[14px] text-ink-soft">Sending your picture…</span>
            ) : (
              <div className="flex gap-4">
                <LinkButton onClick={() => file.current?.click()}>Choose a picture…</LinkButton>
                {person?.picture && (
                  <LinkButton danger onClick={() => void removePicture()}>
                    Remove picture
                  </LinkButton>
                )}
              </div>
            )}
            <span className="text-[12px] text-ink-soft">A photo or a logo: its middle square is used.</span>
            <input
              ref={file}
              type="file"
              accept="image/*"
              hidden
              onChange={(event) => {
                const chosen = event.target.files?.[0];
                event.target.value = "";
                if (chosen) void choosePicture(chosen);
              }}
            />
          </div>
        </div>
        <label className="block">
          <span className="mb-1 block text-[13px] font-semibold">Name</span>
          <input value={name} onChange={(event) => setName(event.target.value)} className="min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base" />
          <span className="mt-1 block text-[12px] text-ink-soft">Your name in every workspace you're in.</span>
        </label>
        <label className="block pt-2">
          <span className="mb-1 block text-[13px] font-semibold">About you</span>
          <textarea
            value={bio}
            onChange={(event) => setBio(event.target.value)}
            rows={4}
            className="w-full resize-y rounded-lg border border-field bg-paper px-3 py-2 text-base"
          />
          <span className={`mt-1 block text-[12px] ${bioCount > MAX_BIO_CHARS ? "text-coral" : "text-ink-soft"}`}>
            Shown to everyone in {workspaceName}. {bioCount} of {MAX_BIO_CHARS} characters.
          </span>
        </label>

        <div className="pt-2">
          <span className="mb-1 block text-[13px] font-semibold">Status</span>
          <div className="flex items-center gap-2">
            <button
              ref={emojiButton}
              type="button"
              title="Choose an emoji"
              aria-label="Choose an emoji"
              onClick={() => setPicking(!picking)}
              className="flex size-10 shrink-0 cursor-pointer items-center justify-center rounded-lg border border-field text-[20px] text-ink-soft hover:bg-blue-tint"
            >
              {emoji || <Icon name="smile" size={18} />}
            </button>
            <input
              ref={statusBox}
              value={text}
              onChange={(event) => setText(event.target.value)}
              placeholder="What are you up to?"
              className="min-h-10 min-w-0 flex-1 rounded-lg border border-field bg-paper px-3 text-base"
            />
          </div>
          <div className="mt-2 flex flex-wrap gap-1.5">
            {STATUS_PRESETS.map(([presetEmoji, presetText, presetClear]) => (
              <button
                key={presetText}
                type="button"
                onClick={() => {
                  setEmoji(presetEmoji);
                  setText(presetText);
                  setClear({ kind: presetClear } as ClearAfter);
                  statusBox.current?.focus();
                }}
                className="cursor-pointer rounded-full border border-line px-2.5 py-1 text-[13px] hover:bg-blue-tint"
              >
                {presetEmoji} {presetText}
              </button>
            ))}
          </div>
          <label className="mt-3 flex items-center gap-2 text-[14px]">
            <span className="text-[13px] font-semibold">Clear after</span>
            <select
              value={clear.kind}
              onChange={(event) => {
                const kind = event.target.value as ClearAfter["kind"];
                setClear(kind === "as-set" && setUntil !== undefined ? { kind, until: setUntil } : ({ kind } as ClearAfter));
              }}
              className="min-h-9 rounded-lg border border-field bg-paper px-2 text-[14px]"
            >
              {choices.map((choice) => (
                <option key={choice.kind} value={choice.kind}>
                  {choice.kind === "as-set" ? capitalized(untilNote(choice.until) ?? "As set") : CLEAR_LABELS[choice.kind]}
                </option>
              ))}
            </select>
          </label>
          <div className="mt-1 flex flex-wrap items-center gap-x-4 text-[12px] text-ink-soft">
            Shown beside your name in {workspaceName}.
            {(emoji || text) && (
              <button
                type="button"
                className="cursor-pointer font-semibold text-blue hover:underline"
                onClick={() => {
                  setEmoji("");
                  setText("");
                  setClear({ kind: "never" });
                }}
              >
                Clear status
              </button>
            )}
          </div>
        </div>

        {emailMissed !== undefined && (
          <>
            <SectionTitle>Email</SectionTitle>
            <label className="flex cursor-pointer items-start gap-2 text-[14px]">
              <input type="checkbox" className="mt-1" checked={emailMissed} onChange={(event) => void changeEmail(event.target.checked)} />
              <span>
                Email me about what I miss
                <span className="block text-[12px] text-ink-soft">
                  Direct messages and mentions by name still unread 10 minutes later, while yaklet isn't open here. At most one email an hour.
                </span>
              </span>
            </label>
          </>
        )}

        {problem && <p className="pt-2 text-[14px] text-coral">{problem}</p>}
        <div className="flex items-center gap-4 pt-4">
          <PrimaryButton type="submit" disabled={busy}>
            {busy ? "One sec…" : "Save"}
          </PrimaryButton>
          <LinkButton onClick={back}>Cancel</LinkButton>
        </div>
      </form>
      {picking && (
        <EmojiPicker
          anchor={emojiButton.current}
          onPick={(glyph) => {
            setEmoji(glyph);
            setPicking(false);
            statusBox.current?.focus();
          }}
          onClose={() => setPicking(false)}
        />
      )}
    </PaneFrame>
  );
}
