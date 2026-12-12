// Pieces the chat's parts share: pictures, marks, times, and the frame
// panes are drawn in.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { KeyboardEvent, MouseEvent, ReactNode } from "react";
import { avatarColors } from "#/components/Avatar";
import { MAX_STATUS_MS } from "#/lib/protocol";
import type { GuestAccess, Role } from "#/lib/types";
import type { Person, Status } from "#/lib/protocol";

/** A touch screen, with nothing to hover with and no Shift-Return: there a
 * tap on a message shows what you can do with it, and Return in the box
 * starts a new line, leaving sending to the Send button. */
export function isTouch(): boolean {
  return typeof window !== "undefined" && window.matchMedia("(hover: none)").matches;
}

/** Whether a key press is part of typing with an input method (Japanese,
 * Chinese…): Safari ends the composition before the Return that confirms
 * it arrives, flagging it only with keyCode 229. */
export function composing(event: KeyboardEvent<HTMLElement>): boolean {
  return event.nativeEvent.isComposing || event.keyCode === 229;
}

/** For text cut short with "…": its whole, as the tooltip, but only while
 * it's cut, so text that fits shows none. Given as `onMouseEnter`. */
export function titleIfCut(event: MouseEvent<HTMLElement>) {
  const el = event.currentTarget;
  const cut = el.scrollWidth > el.clientWidth + 1;
  if (cut) el.title = el.textContent ?? "";
  else el.removeAttribute("title");
}

/** A file's name, cut short in its middle when it doesn't fit, so what
 * tells files apart (the version, the date, the extension) stays:
 * "IMG_20250914_183022_HD…_edited.HEIC". Whole while it fits, so no word
 * is split for nothing (an Arabic name's letters join across it), and laid
 * out in the name's own direction. */
export function MiddleCut({ text, className = "" }: { text: string; className?: string }) {
  const box = useRef<HTMLSpanElement>(null);
  const [cut, setCut] = useState(false);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    // Cut when all of it is wider than the box, as measured in its font.
    const measure = () => setCut(wholeWidth(el, text) > el.clientWidth + 1);
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(el);
    return () => watch.disconnect();
  }, [text]);
  const letters = [...new Intl.Segmenter().segment(text)].map((part) => part.segment);
  const keep = cut && letters.length > 16 ? 12 : 0;
  return (
    <span ref={box} dir="auto" className={`flex min-w-0 overflow-hidden ${className}`} title={text}>
      {keep > 0 ? (
        <>
          <span className="truncate whitespace-pre">{letters.slice(0, letters.length - keep).join("")}</span>
          <span className="shrink-0 whitespace-pre">{letters.slice(-keep).join("")}</span>
        </>
      ) : (
        <span className="truncate whitespace-pre">{text}</span>
      )}
    </span>
  );
}

/** How wide `text` is in `el`'s font. */
function wholeWidth(el: HTMLElement, text: string): number {
  const canvas = (wholeWidth as { canvas?: HTMLCanvasElement }).canvas ?? ((wholeWidth as { canvas?: HTMLCanvasElement }).canvas = document.createElement("canvas"));
  const context = canvas.getContext("2d");
  if (!context) return Infinity;
  const style = getComputedStyle(el);
  context.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
  return context.measureText(text).width;
}

/** Draws again at `when`, for something that changes then, as a status
 * ending. */
export function useRedrawAt(when: number | undefined) {
  const [, redraw] = useState(0);
  useEffect(() => {
    if (when === undefined) return;
    const wait = when - Date.now();
    // Further than a timer can wait: it'll be drawn again before then.
    if (wait > 2 ** 31 - 1) return;
    const timer = setTimeout(() => redraw((n) => n + 1), Math.max(wait, 0) + 500);
    return () => clearTimeout(timer);
  }, [when]);
}

export function picturePath(workspaceId: string, person?: Person): string | undefined {
  return person?.picture ? `/api/workspaces/${encodeURIComponent(workspaceId)}/pictures/${person.picture.id}` : undefined;
}

/** Someone's picture, or their default figure, with whether they're online. */
export function PersonPicture({
  person,
  workspaceId,
  size,
  online,
  onClick,
}: {
  person?: Person;
  workspaceId: string;
  size: number;
  online?: boolean;
  onClick?: () => void;
}) {
  const id = person?.user_id ?? "someone";
  const [background, figure] = avatarColors(id);
  const src = picturePath(workspaceId, person);
  // A picture that won't load (gone, or offline) shows the figure, not a
  // broken image.
  const [broken, setBroken] = useState<string | undefined>();
  const inner = (
    <>
      {src && broken !== src ? (
        <img src={src} alt="" width={size} height={size} onError={() => setBroken(src)} className="rounded-[26%] object-cover" style={{ width: size, height: size }} />
      ) : (
        <svg aria-hidden="true" width={size} height={size} viewBox="0 0 100 100">
          <rect width="100" height="100" rx="26" fill={background} />
          <circle cx="50" cy="40" r="17" fill={figure} />
          <path d="M13 100C13 79 29 66 50 66s37 13 37 34Z" fill={figure} />
        </svg>
      )}
      {online !== undefined && (
        <span
          className={`absolute -right-0.5 -bottom-0.5 size-2.5 rounded-full border-2 border-paper ${online ? "bg-[#2e8540]" : "bg-[#c4ccd8]"}`}
        />
      )}
    </>
  );
  if (onClick) {
    return (
      <button
        type="button"
        onClick={onClick}
        aria-label={person ? `${person.name}'s profile` : "Profile"}
        className="relative inline-flex shrink-0 cursor-pointer"
        style={{ width: size, height: size }}
      >
        {inner}
      </button>
    );
  }
  return (
    <span className="relative inline-flex shrink-0" style={{ width: size, height: size }}>
      {inner}
    </span>
  );
}

export function Dot({ online }: { online: boolean }) {
  return (
    <span
      aria-label={online ? "online" : "away"}
      className={`inline-block size-2 rounded-full ${online ? "bg-[#2e8540]" : "border border-ink-soft"}`}
    />
  );
}

/** Someone's status emoji, beside their name, saying the rest when pointed at. */
export function StatusMark({ status }: { status?: Status }) {
  if (!status) return null;
  return (
    <span title={statusLine(status)} className="shrink-0 cursor-default">
      {status.emoji}
    </span>
  );
}

// --- Icons, as the app draws them ---

type IconName =
  | "plug"
  | "lock"
  | "pin"
  | "bookmark"
  | "thread"
  | "pencil"
  | "trash"
  | "smile"
  | "bell"
  | "bell-off"
  | "info"
  | "search"
  | "close"
  | "chevron-down"
  | "chevron-right"
  | "more"
  | "moon"
  | "paperclip"
  | "mic"
  | "globe";

const PATHS: Record<IconName, ReactNode> = {
  globe: (
    <>
      <circle cx="8" cy="8" r="6" />
      <path d="M2 8h12M8 2c1.7 1.8 2.5 3.8 2.5 6s-.8 4.2-2.5 6c-1.7-1.8-2.5-3.8-2.5-6S6.3 3.8 8 2Z" />
    </>
  ),
  plug: (
    <>
      <path d="M6 1.5v3.5M10 1.5v3.5" />
      <path d="M4 5h8v2.5a4 4 0 0 1-8 0V5Z" />
      <path d="M8 11.5v3" />
    </>
  ),
  lock: (
    <>
      <rect x="3" y="7" width="10" height="7" rx="1.5" />
      <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
    </>
  ),
  pin: <path d="M9.5 2.5 13.5 6.5 11 8l-1 4-6-6 4-1 1.5-2.5ZM6.5 9.5 3 13" />,
  bookmark: <path d="M4.5 2.5h7v11l-3.5-2.5-3.5 2.5Z" />,
  thread: <path d="M2.5 3.5h11v7H8l-3 2.5v-2.5H2.5Z" />,
  pencil: <path d="m10.5 2.5 3 3-8 8h-3v-3ZM9 4l3 3" />,
  trash: <path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.7 8.5h5.6l.7-8.5" />,
  smile: (
    <>
      <circle cx="8" cy="8" r="5.5" />
      <path d="M5.8 9.5c.5.8 1.3 1.2 2.2 1.2s1.7-.4 2.2-1.2M6 6.5h.01M10 6.5h.01" />
    </>
  ),
  bell: <path d="M4 11V7a4 4 0 0 1 8 0v4l1 1.5H3ZM6.8 14a1.4 1.4 0 0 0 2.4 0" />,
  "bell-off": <path d="M4 11V7a4 4 0 0 1 6.6-3M12 7v4l1 1.5H5M6.8 14a1.4 1.4 0 0 0 2.4 0M2.5 2.5l11 11" />,
  info: (
    <>
      <circle cx="8" cy="8" r="5.5" />
      <path d="M8 7.5v3.5M8 5h.01" />
    </>
  ),
  search: (
    <>
      <circle cx="7" cy="7" r="4" />
      <path d="m10 10 3.5 3.5" />
    </>
  ),
  close: <path d="m4 4 8 8M12 4l-8 8" />,
  "chevron-down": <path d="m4.5 6.5 3.5 3.5 3.5-3.5" />,
  "chevron-right": <path d="m6.5 4.5 3.5 3.5-3.5 3.5" />,
  more: <path d="M3.5 8h.01M8 8h.01M12.5 8h.01" strokeWidth="2.4" />,
  moon: <path d="M12.5 10A5.5 5.5 0 0 1 6 3.5a5.5 5.5 0 1 0 6.5 6.5Z" />,
  paperclip: <path d="m13 7.5-5.3 5.3a3 3 0 0 1-4.2-4.2l5.6-5.6a2 2 0 0 1 2.8 2.8L6.4 11.3a1 1 0 0 1-1.4-1.4l4.9-4.9" />,
  mic: (
    <>
      <rect x="6" y="2" width="4" height="7.5" rx="2" />
      <path d="M3.8 7.5a4.2 4.2 0 0 0 8.4 0M8 11.7V14" />
    </>
  ),
};

export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 16 16" width={size} height={size} fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
      {PATHS[name]}
    </svg>
  );
}

export function LockMark() {
  return <Icon name="lock" size={12} />;
}

// --- Badges ---

export function roleName(role: Role): string {
  return { owner: "Owner", admin: "Admin", member: "Member" }[role];
}

export function Pill({ children, tone = "plain" }: { children: ReactNode; tone?: "plain" | "blue" | "amber" }) {
  const colors = { plain: "bg-[#e8ecf2] text-ink-soft", blue: "bg-blue-wash text-blue-deep", amber: "bg-[#fdf0c4] text-[#7a5300]" }[tone];
  return <span className={`shrink-0 rounded-full px-2 py-0.5 text-[11px] font-semibold ${colors}`}>{children}</span>;
}

export function guestLabel(access: GuestAccess): string {
  const kind = access.single_channel ? "Single-channel guest" : "Guest";
  const until = access.until_ms
    ? ` · until ${new Date(access.until_ms).toLocaleDateString(undefined, { month: "short", day: "numeric" })}`
    : "";
  return kind + until;
}

// --- Panes ---

export function PaneFrame({ title, back, children, wide }: { title: ReactNode; back: () => void; children: ReactNode; wide?: boolean }) {
  return (
    <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
      <header className="flex min-h-12 items-center gap-2 border-b border-line px-3 md:px-4">
        <button type="button" onClick={back} className="cursor-pointer px-1 text-[18px] text-ink-soft" aria-label="Back">
          ‹
        </button>
        <h2 className="min-w-0 truncate text-[16px] font-bold">{title}</h2>
      </header>
      <div className={`p-4 ${wide ? "" : "max-w-xl"}`}>{children}</div>
    </div>
  );
}

export function SectionTitle({ children }: { children: ReactNode }) {
  return <h3 className="mt-6 mb-2 text-[13px] font-semibold text-ink-soft">{children}</h3>;
}

export function LinkButton({ children, onClick, danger, disabled }: { children: ReactNode; onClick: () => void; danger?: boolean; disabled?: boolean }) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className={`cursor-pointer text-left text-[14px] font-semibold hover:underline disabled:cursor-default disabled:opacity-40 ${danger ? "text-coral" : "text-blue"}`}
    >
      {children}
    </button>
  );
}

export function PrimaryButton({ children, onClick, disabled, danger, type = "button" }: { children: ReactNode; onClick?: () => void; disabled?: boolean; danger?: boolean; type?: "button" | "submit" }) {
  return (
    <button
      type={type}
      onClick={onClick}
      disabled={disabled}
      className={`min-h-9 cursor-pointer rounded-lg px-4 py-1.5 text-[14px] font-semibold text-white disabled:cursor-default disabled:opacity-40 ${danger ? "bg-coral" : "bg-blue"}`}
    >
      {children}
    </button>
  );
}

export function Empty({ back, children }: { back: () => void; children: ReactNode }) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center text-ink-soft">
      {children}
      <button type="button" onClick={back} className="cursor-pointer font-semibold text-blue md:hidden">
        Back
      </button>
    </div>
  );
}

export function Gone({ title, body, link }: { title: string; body: string; link: { to: string; label: string } }) {
  return (
    <div className="mx-auto max-w-md p-8 text-center">
      <h1 className="text-[22px] font-bold">{title}</h1>
      <p className="mt-2 text-ink-soft">{body}</p>
      <a href={link.to} className="mt-4 inline-block font-semibold text-blue">
        {link.label}
      </a>
    </div>
  );
}

// --- Times ---

export function dayOf(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
}

/** "Today", "Yesterday", or the date. */
export function dayLabel(ms: number): string {
  const d = new Date(ms);
  const today = new Date();
  const yesterday = addDays(today, -1);
  if (dayOf(ms) === dayOf(today.getTime())) return "Today";
  if (dayOf(ms) === dayOf(yesterday.getTime())) return "Yesterday";
  return d.toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
    year: d.getFullYear() === today.getFullYear() ? undefined : "numeric",
  });
}

// Reuse the formatter across the whole history, including hover titles.
const clock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });

export function timeOf(ms: number): string {
  return clock.format(ms);
}

/** "Today at 3:04 PM", "Yesterday at…", or the date at the time. */
export function whenSaid(ms: number): string {
  return `${dayLabel(ms)} at ${timeOf(ms)}`;
}

function startOfDay(d: Date): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate());
}

function addDays(d: Date, days: number): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + days);
}

/** The end of today: midnight, here. */
export function endOfDay(now = new Date()): number {
  return addDays(startOfDay(now), 1).getTime();
}

/** The end of this week: midnight going into Monday, here. */
export function endOfWeek(now = new Date()): number {
  const sinceMonday = (now.getDay() + 6) % 7;
  return addDays(startOfDay(now), 7 - sinceMonday).getTime();
}

/** The next nine in the morning, here: today's if it's still to come. */
export function nextMorning(now = new Date()): number {
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate(), 9);
  return now < today ? today.getTime() : new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 9).getTime();
}

function weekday(d: Date, long: boolean): string {
  return d.toLocaleDateString(undefined, { weekday: long ? "long" : "short" });
}

function monthDay(d: Date): string {
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

/** When a status clears itself, in words: "until 3:00 PM", "until tomorrow
 * 9:00 AM", and for one that lasts to the end of a day, "today" or "until
 * Sunday", not "until 12:00 AM" (until_note). */
export function untilNote(untilMs: number): string | undefined {
  if (untilMs > Date.now() + 2 * MAX_STATUS_MS) return undefined;
  const until = new Date(untilMs);
  const today = startOfDay(new Date());
  const inAWeek = addDays(today, 7);
  if (until.getHours() === 0 && until.getMinutes() === 0 && until.getSeconds() === 0 && until.getMilliseconds() === 0) {
    const day = addDays(until, -1);
    if (dayOf(day.getTime()) === dayOf(today.getTime())) return "today";
    return day < inAWeek ? `until ${weekday(day, true)}` : `until ${monthDay(day)}`;
  }
  const time = timeOf(untilMs);
  if (dayOf(untilMs) === dayOf(today.getTime())) return `until ${time}`;
  if (dayOf(untilMs) === dayOf(addDays(today, 1).getTime())) return `until tomorrow ${time}`;
  return until < inAWeek ? `until ${weekday(until, false)} ${time}` : `until ${monthDay(until)}`;
}

/** A status in a line: "📅 In a meeting · until 3:00 PM" (status_line). */
export function statusLine(status: Status): string {
  let line = status.emoji;
  if (status.text) line += ` ${status.text}`;
  const note = status.until_ms !== undefined ? untilNote(status.until_ms) : undefined;
  if (note) line += ` · ${note}`;
  return line;
}

/** "Paused until 4:30 PM", or "until tomorrow 9:00 AM" (pause_note). */
export function pauseNote(untilMs: number): string {
  const today = startOfDay(new Date());
  const time = timeOf(untilMs);
  if (dayOf(untilMs) === dayOf(today.getTime())) return `Paused until ${time}`;
  if (dayOf(untilMs) === dayOf(addDays(today, 1).getTime())) return `Paused until tomorrow ${time}`;
  return `Paused until ${weekday(new Date(untilMs), false)} ${time}`;
}

export function capitalized(text: string): string {
  return text ? text[0].toUpperCase() + text.slice(1) : text;
}

export function fileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}
