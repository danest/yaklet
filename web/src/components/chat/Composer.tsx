// The box to write in, a channel's or a thread's: Return sends, `@an`
// suggests people and `:ta` emoji, `:tada:` becomes 🎉, and what's typed is
// kept as a draft until it's sent.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import { draftKey as keyFor, typingKey } from "#/lib/chat";
import type { Attachment, Chat, ChatState } from "#/lib/chat";
import {
  MAX_SUGGESTIONS,
  emojiNow,
  loadEmoji,
  mentionSuggestions,
  searchEmoji,
  typedShortcode,
  typingMention,
  typingName,
} from "#/lib/emoji";
import type { Emoji } from "#/lib/emoji";
import { BROADCASTS, MAX_BODY_CHARS, visibleTo } from "#/lib/protocol";
import type { Channel } from "#/lib/protocol";
import { humanSize } from "#/lib/uploads";
import { MOST_SECONDS, Recorder } from "#/lib/voice";
import Clip from "./Clip";
import { Later } from "./Schedule";
import { EmojiPicker } from "./EmojiPicker";
import { FileBadge } from "./Media";
import { Icon, MiddleCut, PersonPicture, capitalized, composing, isTouch } from "./shared";

type Suggestion = { kind: "emoji"; emoji: Emoji } | { kind: "person"; id: string; name: string };

interface Suggesting {
  start: number;
  end: number;
  items: Suggestion[];
}

export function Composer({
  chat,
  state,
  channel,
  parentId,
  placeholder,
  editLast,
}: {
  chat: Chat;
  state: ChatState;
  channel: Channel;
  /** In this message's thread. */
  parentId?: number;
  placeholder: string;
  editLast: () => void;
}) {
  const draftKey = keyFor(chat.workspaceId, state.me ?? "", channel.id, parentId);
  const [text, setText] = useState(() => {
    try {
      return localStorage.getItem(draftKey) ?? "";
    } catch {
      return "";
    }
  });
  const box = useRef<HTMLTextAreaElement>(null);
  const emojiButton = useRef<HTMLButtonElement>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const [picking, setPicking] = useState(false);
  const attachments = state.attachments[typingKey(channel.id, parentId)] ?? [];
  const [recorder, setRecorder] = useState<Recorder | undefined>();
  const [starting, setStarting] = useState(false);
  /** Whether the box is still there, for a recording that starts late. */
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const [voiceNote, setVoiceNote] = useState("");
  const [, tick] = useState(0);
  const [suggesting, setSuggesting] = useState<Suggesting | undefined>();
  const [chosen, setChosen] = useState(0);
  /** Where suggestions were turned down, or a name was chosen: they stay
   * closed for what's typed from there. */
  const dismissedAt = useRef<number | undefined>(undefined);
  /** Where to put the cursor once the text's changed. */
  const cursorTo = useRef<number | undefined>(undefined);

  useEffect(() => {
    try {
      if (text) localStorage.setItem(draftKey, text);
      else localStorage.removeItem(draftKey);
    } catch {
      // A draft not kept is no great loss.
    }
  }, [text, draftKey]);
  // A draft moved here, as a deleted thread's reply is: read it again.
  const moved = state.draftsMoved;
  useEffect(() => {
    if (!moved) return;
    try {
      const kept = localStorage.getItem(draftKey) ?? "";
      if (kept !== text) setText(kept);
    } catch {
      // Nothing kept, then.
    }
    // Only when a draft's moved, not as it's typed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [moved, draftKey]);
  useEffect(() => {
    if (!isTouch()) box.current?.focus();
  }, []);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 240)}px`;
    if (cursorTo.current !== undefined) {
      el.setSelectionRange(cursorTo.current, cursorTo.current);
      cursorTo.current = undefined;
    }
  }, [text]);

  /** Who can be mentioned here: those who can see it, other than you, and
   * in a channel everyone at once, after them. */
  function people(typed: string): Suggestion[] {
    const here = Object.values(state.people)
      .filter((p) => p.user_id !== state.me && !p.removed && visibleTo(channel, p.user_id))
      // Someone from elsewhere only where their organization is.
      .filter((p) => !p.external || !!channel.shared_with?.includes(p.external))
      .map((p) => ({ id: p.user_id, name: p.name }));
    const broadcasts = channel.kind === "direct" ? [] : mentionSuggestions(typed, BROADCASTS);
    const found = mentionSuggestions(typed, here).slice(0, Math.max(0, MAX_SUGGESTIONS - broadcasts.length));
    return [...found, ...broadcasts].map((p) => ({ kind: "person" as const, id: p.id, name: p.name }));
  }

  /** What's typed changed, or the cursor moved: an emoji's name finished
   * becomes it, and suggestions show for a name part-way typed. */
  function consider(value: string, cursor: number) {
    const data = emojiNow();
    if (!data && /(?:^|\s):[A-Za-z0-9_+-]*:?$/.test(value.slice(0, cursor))) {
      // Recheck the current value, since typing can continue during the download.
      void loadEmoji().then(() => {
        const el = box.current;
        if (el) consider(el.value, el.selectionStart);
      }, () => { /* Offline. Leave what was typed alone. */ });
    }
    const finished = data && typedShortcode(data, value, cursor);
    if (finished) {
      const next = value.slice(0, finished.start) + finished.emoji.glyph + value.slice(cursor);
      cursorTo.current = finished.start + finished.emoji.glyph.length;
      setText(next);
      setSuggesting(undefined);
      return;
    }
    let found: { start: number; items: Suggestion[] } | undefined;
    const name = typingName(value, cursor);
    if (name) {
      found = data ? { start: name.start, items: searchEmoji(data, name.name).slice(0, MAX_SUGGESTIONS).map((emoji) => ({ kind: "emoji", emoji })) } : undefined;
    } else {
      const mention = typingMention(value, cursor);
      if (mention) found = { start: mention.start, items: people(mention.typed) };
    }
    if (!found) dismissedAt.current = undefined;
    if (!found || !found.items.length || dismissedAt.current === found.start) {
      setSuggesting(undefined);
      return;
    }
    if (found.start !== suggesting?.start) setChosen(0);
    setSuggesting({ start: found.start, end: cursor, items: found.items });
  }

  function accept(index: number) {
    const item = suggesting?.items[index];
    if (!suggesting || !item) return;
    let replacement: string;
    if (item.kind === "emoji") {
      replacement = `${item.emoji.glyph} `;
    } else {
      // A name can go on to look like the start of a longer one, as "Ana "
      // does "Ana Lopez": it's chosen, so stay closed.
      dismissedAt.current = suggesting.start;
      replacement = `@${item.name} `;
    }
    const next = text.slice(0, suggesting.start) + replacement + text.slice(suggesting.end);
    cursorTo.current = suggesting.start + replacement.length;
    setText(next);
    setSuggesting(undefined);
    box.current?.focus();
  }

  function insert(glyph: string) {
    const el = box.current;
    const start = el?.selectionStart ?? text.length;
    const end = el?.selectionEnd ?? text.length;
    cursorTo.current = start + glyph.length;
    setText(text.slice(0, start) + glyph + text.slice(end));
    setPicking(false);
    el?.focus();
  }

  // The time while recording, and recording stops if the box goes.
  useEffect(() => {
    if (!recorder) return;
    const timer = setInterval(() => tick((n) => n + 1), 250);
    return () => clearInterval(timer);
  }, [recorder]);
  useEffect(() => () => recorder?.cancel(), [recorder]);
  // Esc while recording stops the recording, and nothing else (not the
  // thread it's in), wherever the keyboard is.
  useEffect(() => {
    if (!recorder) return;
    const key = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape" || event.isComposing) return;
      event.preventDefault();
      event.stopPropagation();
      recorder.cancel();
      setRecorder(undefined);
    };
    document.addEventListener("keydown", key, true);
    return () => document.removeEventListener("keydown", key, true);
  }, [recorder]);

  async function listen() {
    if (starting || recorder) return;
    setVoiceNote("");
    setStarting(true);
    try {
      const started = await Recorder.start();
      // The box went while the browser asked: the microphone goes too.
      if (!mounted.current) return started.cancel();
      started.onFull = () => tick((n) => n + 1);
      setRecorder(started);
      // The mic button goes while recording: the box takes the keyboard,
      // for Return to send it.
      box.current?.focus();
    } catch (error) {
      if (mounted.current) setVoiceNote((error as Error).message);
    } finally {
      if (mounted.current) setStarting(false);
    }
  }

  /** Sends what's being said as a voice message, with what's in the box. */
  function sendVoice() {
    if (!recorder) return;
    const recorded = recorder.stop();
    setRecorder(undefined);
    if ("problem" in recorded) {
      setVoiceNote(recorded.problem);
      return;
    }
    chat.sendVoice(channel.id, recorded.wav, tooLong ? "" : text, parentId);
    if (!tooLong) setText("");
    box.current?.focus();
  }

  const [clip,showClip] = useState(false);
  const [later, schedule] = useState(false);
  const tooLong = [...text].length > MAX_BODY_CHARS;
  const failed = attachments.some((a) => a.failed);
  const sendable = !tooLong && !failed && (!!text.trim() || attachments.length > 0);
  function submit() {
    if (recorder) return sendVoice();
    if (!sendable) return;
    if (chat.send(channel.id, text, parentId)) {
      setText("");
      setSuggesting(undefined);
      dismissedAt.current = undefined;
    }
  }

  function keyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (composing(event)) return;
    if (suggesting) {
      const count = suggesting.items.length;
      if (event.key === "ArrowDown") {
        event.preventDefault();
        setChosen((chosen + 1) % count);
        return;
      }
      if (event.key === "ArrowUp") {
        event.preventDefault();
        setChosen((chosen + count - 1) % count);
        return;
      }
      if ((event.key === "Enter" && !event.shiftKey) || event.key === "Tab") {
        event.preventDefault();
        accept(chosen);
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        dismissedAt.current = suggesting.start;
        setSuggesting(undefined);
        return;
      }
    }
    if (event.key === "Enter" && !event.shiftKey && !isTouch()) {
      event.preventDefault();
      submit();
    } else if (event.key === "ArrowUp" && !text) {
      event.preventDefault();
      editLast();
    }
  }

  return (
    <div className="relative px-3 pb-[max(0.75rem,env(safe-area-inset-bottom))] md:px-4">
      {suggesting && (
        <ul
          role="listbox"
          aria-label="Suggestions"
          className="floating absolute right-3 bottom-full left-3 z-20 mb-1 max-h-72 overflow-y-auto rounded-lg bg-paper py-1 md:right-4 md:left-4"
        >
          {suggesting.items.map((item, index) => (
            <li key={item.kind === "emoji" ? item.emoji.glyph : item.id} role="option" aria-selected={index === chosen}>
              <button
                type="button"
                // Not taking the focus from the box.
                onPointerDown={(event) => event.preventDefault()}
                onClick={() => accept(index)}
                onPointerEnter={() => setChosen(index)}
                className={`flex w-full cursor-pointer items-center gap-2.5 px-3 py-1.5 text-left text-[14px] ${index === chosen ? "bg-blue-wash" : ""}`}
              >
                {item.kind === "emoji" ? (
                  <>
                    <span className="w-6 text-center text-[18px]">{item.emoji.glyph}</span>
                    <span className="font-semibold">:{item.emoji.codes[0] ?? item.emoji.name}:</span>
                    <span className="truncate text-ink-soft">{capitalized(item.emoji.name)}</span>
                  </>
                ) : item.id.startsWith("!") ? (
                  <>
                    <span className="flex w-6 justify-center font-bold text-ink-soft">@</span>
                    <span className="font-semibold">@{item.name}</span>
                    <span className="truncate text-ink-soft">
                      {item.name === "here" ? "Everyone online here" : "Everyone in this channel"}
                    </span>
                  </>
                ) : (
                  <>
                    <PersonPicture person={state.people[item.id]} workspaceId={chat.workspaceId} size={22} online={state.online.has(item.id)} />
                    <span className="font-semibold">{item.name}</span>
                  </>
                )}
              </button>
            </li>
          ))}
        </ul>
      )}
      {recorder && (
        <div className="mb-1.5 flex flex-wrap items-center gap-x-4 gap-y-1 rounded-lg bg-blue-tint px-3 py-2 text-[14px]">
          <span className="flex items-center gap-2 font-semibold text-blue-deep tabular-nums">
            <span className="size-2 animate-pulse rounded-full bg-coral" />
            {recorder.seconds() >= MOST_SECONDS ? "That's the longest a voice message can be:" : "Listening…"} {clock(recorder.seconds())}
          </span>
          <button type="button" className="cursor-pointer font-semibold text-blue hover:underline" onClick={sendVoice}>
            Send as voice message
          </button>
          <button
            type="button"
            className="cursor-pointer text-ink-soft hover:underline"
            onClick={() => {
              recorder.cancel();
              setRecorder(undefined);
            }}
          >
            Cancel
          </button>
        </div>
      )}
      {voiceNote && (
        <div className="mb-1.5 flex items-center gap-3 rounded-lg bg-coral-wash px-3 py-1.5 text-[13px] text-coral">
          {voiceNote}
          <button type="button" className="cursor-pointer font-semibold" onClick={() => setVoiceNote("")}>
            OK
          </button>
        </div>
      )}
      <div className="rounded-lg border border-line bg-paper shadow-xs focus-within:border-[#aaaeb9] focus-within:ring-1 focus-within:ring-line">
      {attachments.length > 0 && (
        <ul className="flex flex-wrap gap-2 px-3 pt-2.5" aria-label="Added to the message">
          {attachments.map((attachment) => (
            <AttachmentTile key={attachment.key} attachment={attachment} remove={() => chat.removeAttachment(channel.id, attachment.key, parentId)} />
          ))}
        </ul>
      )}
      <div className="flex items-end gap-1 py-1.5 pr-2 pl-1.5">
        <button
          type="button"
          aria-label="Add images or files"
          title="Add images or files"
          onClick={() => fileInput.current?.click()}
          className="flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-md text-ink-soft hover:bg-blue-tint"
        >
          <Icon name="paperclip" size={18} />
        </button>
        {!recorder && <button type="button" aria-label="Record a clip" title="Record a clip" className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-md text-ink-soft hover:bg-ground" onClick={()=>showClip(true)}>
          <svg width="17" height="17" viewBox="0 0 18 18" stroke="currentColor" strokeWidth="1.5" fill="none" aria-hidden><rect x="1" y="4" width="10" height="10" rx="2"/><path d="m11 8 5-3v8l-5-3z"/></svg>
        </button>}
        {clip && <Clip close={()=>showClip(false)} attach={file=>chat.attach(channel.id,[file],parentId)} />}
        <input
          ref={fileInput}
          type="file"
          multiple
          hidden
          onChange={(event) => {
            const files = [...(event.target.files ?? [])];
            event.target.value = "";
            if (files.length) chat.attach(channel.id, files, parentId);
            box.current?.focus();
          }}
        />
        {/* The hint is drawn over the box rather than being its
            placeholder, which browsers don't end in "…": a long channel's
            name, or a group's eight, stays one line, cut short. */}
        <div className="relative flex min-w-0 flex-1">
          {!text && (
            <span aria-hidden="true" data-field-hint className="pointer-events-none absolute inset-x-0 top-0 truncate text-base text-field md:text-[14px]">
              {placeholder}
            </span>
          )}
          <textarea
            ref={box}
            rows={1}
            enterKeyHint={isTouch() ? "enter" : "send"}
            value={text}
            aria-label={placeholder}
            onChange={(event) => {
              setText(event.target.value);
              if (event.target.value) chat.typing(channel.id, parentId);
              consider(event.target.value, event.target.selectionStart);
            }}
            onSelect={(event) => {
              const el = event.currentTarget;
              if (el.selectionStart === el.selectionEnd && suggesting && el.selectionStart !== suggesting.end) consider(el.value, el.selectionStart);
            }}
            onBlur={() => setSuggesting(undefined)}
            onPaste={(event) => {
              const files = [...event.clipboardData.files];
              if (!files.length) return;
              event.preventDefault();
              chat.attach(channel.id, files, parentId);
            }}
            onKeyDown={keyDown}
            className="max-h-60 min-h-6 flex-1 resize-none border-0 bg-transparent text-base md:text-[14px]"
            // The box round it shows it's focused; the site's focus outline
            // (styles.css, outside Tailwind's layers) would draw a second.
            style={{ outline: "none" }}
          />
        </div>
        <button
          ref={emojiButton}
          type="button"
          aria-label="Emoji"
          title="Emoji"
          onClick={() => setPicking(!picking)}
          className={`flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-md text-ink-soft hover:bg-blue-tint ${picking ? "bg-blue-wash" : ""}`}
        >
          <Icon name="smile" size={18} />
        </button>
        {!recorder && (
          <button
            type="button"
            aria-label="Record a voice message"
            title="Record a voice message"
            disabled={starting}
            onClick={() => void listen()}
            className="flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-md text-ink-soft hover:bg-blue-tint"
          >
            <Icon name="mic" size={18} />
          </button>
        )}
        {!recorder && !attachments.length && sendable && <button type="button" className="size-8 shrink-0 cursor-pointer rounded-md text-ink-soft hover:bg-ground" aria-label="Schedule message" title="Schedule message" onClick={()=>schedule(true)}>◷</button>}
        {later && <Later chat={chat} channel={channel.id} target={parentId} body={text} onDoneCancel={()=>schedule(false)} onDone={()=>{setText("");schedule(false)}}/>}
        <button
          type="button"
          onClick={submit}
          disabled={!recorder && !sendable}
          className="pressable min-h-8 cursor-pointer rounded-md bg-blue px-3 py-1 text-[14px] font-semibold text-white disabled:cursor-default disabled:opacity-40"
        >
          Send
        </button>
      </div>
      </div>
      {tooLong && <p className="mt-1 text-[12px] text-coral">{[...text].length - MAX_BODY_CHARS} characters too long.</p>}
      {failed && <p className="mt-1 text-[12px] text-coral">Take out what couldn't be added to send the message.</p>}
      {picking && <EmojiPicker custom anchor={emojiButton.current} onPick={insert} onClose={() => setPicking(false)} />}
    </div>
  );
}

/** Somewhere files can be dropped, to add them to a box. */
export function DropZone({ onFiles, label, className, children }: { onFiles?: (files: File[]) => void; label: string; className: string; children: React.ReactNode }) {
  const [over, setOver] = useState(false);
  const depth = useRef(0);
  const files = (event: React.DragEvent) => !!onFiles && [...event.dataTransfer.types].includes("Files");
  return (
    <div
      className={`relative ${className}`}
      onDragEnter={(event) => {
        if (!files(event)) return;
        event.preventDefault();
        depth.current += 1;
        setOver(true);
      }}
      onDragOver={(event) => {
        if (files(event)) event.preventDefault();
      }}
      onDragLeave={() => {
        depth.current = Math.max(0, depth.current - 1);
        if (!depth.current) setOver(false);
      }}
      onDrop={(event) => {
        if (!files(event)) return;
        event.preventDefault();
        depth.current = 0;
        setOver(false);
        onFiles?.([...event.dataTransfer.files]);
      }}
    >
      {children}
      {over && (
        <div className="pointer-events-none absolute inset-1 z-30 flex items-center justify-center rounded-xl border-2 border-dashed border-blue bg-blue-wash/85">
          <p className="text-[16px] font-semibold text-blue-deep">{label}</p>
        </div>
      )}
    </div>
  );
}

function clock(seconds: number): string {
  const whole = Math.floor(seconds);
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

/** Something added to the box: a picture of an image, or a file's badge,
 * with how far it's uploaded, and a way to take it out. */
export function AttachmentTile({ attachment, remove }: { attachment: Attachment; remove?: () => void }) {
  const uploaded = !!attachment.image || !!attachment.file;
  return (
    <li className={`relative flex max-w-[220px] items-center gap-2 rounded-lg border px-2 py-1.5 ${attachment.failed ? "border-coral bg-coral-wash" : "border-line bg-paper"}`}>
      {attachment.thumbnail ? (
        <img src={attachment.thumbnail} alt="" className="size-9 shrink-0 rounded-md object-cover" />
      ) : (
        <FileBadge name={attachment.name} />
      )}
      <span className="min-w-0 flex-1">
        <MiddleCut text={attachment.name} className="text-[13px] font-semibold" />
        <span className={`block truncate text-[11px] tabular-nums ${attachment.failed ? "text-coral" : "text-ink-soft"}`} title={attachment.failed}>
          {attachment.failed ?? (uploaded ? humanSize(attachment.size) : `Uploading… ${Math.round(attachment.progress * 100)}%`)}
        </span>
        {!uploaded && !attachment.failed && (
          <span className="mt-0.5 block h-0.5 rounded bg-line">
            <span className="block h-full rounded bg-blue" style={{ width: `${Math.round(attachment.progress * 100)}%` }} />
          </span>
        )}
      </span>
      {remove && (
        <button type="button" aria-label={`Take out ${attachment.name}`} onClick={remove} className="flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-ink-soft hover:bg-blue-tint">
          <Icon name="close" size={12} />
        </button>
      )}
    </li>
  );
}

export function EditBox({ initial, save, cancel }: { initial: string; save: (body: string) => void; cancel: () => void }) {
  const [text, setText] = useState(initial);
  return (
    <div className="mt-0.5">
      <textarea
        autoFocus
        value={text}
        aria-label="Edit message"
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && !event.shiftKey && !composing(event) && !isTouch()) {
            event.preventDefault();
            save(text);
          } else if (event.key === "Escape" && !composing(event)) {
            // Only the edit: not the thread it's in, whose Esc listens
            // where React does, on the document.
            event.preventDefault();
            event.stopPropagation();
            cancel();
          }
        }}
        className="w-full resize-y rounded-md border border-blue bg-paper px-2 py-1 text-base ring-1 ring-blue md:text-[14px]"
        style={{ outline: "none" }}
        rows={Math.min(8, text.split("\n").length + 1)}
      />
      <div className="flex gap-3 text-[12px] text-ink-soft">
        {isTouch() ? "" : "Return to save, Esc to cancel"}
        <button type="button" className="cursor-pointer font-semibold text-blue" onClick={() => save(text)}>
          Save
        </button>
        <button type="button" className="cursor-pointer" onClick={cancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}
