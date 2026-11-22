// The box to write in, a channel's or a thread's: Return sends, `@an`
// suggests people and `:ta` emoji, `:tada:` becomes 🎉, and what's typed is
// kept as a draft until it's sent.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import { draftKey as keyFor } from "#/lib/chat";
import type { Chat, ChatState } from "#/lib/chat";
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
import { EmojiPicker } from "./EmojiPicker";
import { Icon, PersonPicture, capitalized, composing, isTouch } from "./shared";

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
  const [picking, setPicking] = useState(false);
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
      .map((p) => ({ id: p.user_id, name: p.name }));
    const broadcasts = channel.kind === "direct" ? [] : mentionSuggestions(typed, BROADCASTS);
    const found = mentionSuggestions(typed, here).slice(0, Math.max(0, MAX_SUGGESTIONS - broadcasts.length));
    return [...found, ...broadcasts].map((p) => ({ kind: "person" as const, id: p.id, name: p.name }));
  }

  /** What's typed changed, or the cursor moved: an emoji's name finished
   * becomes it, and suggestions show for a name part-way typed. */
  function consider(value: string, cursor: number) {
    const data = emojiNow();
    if (!data && value.includes(":")) void loadEmoji().then(() => box.current && consider(box.current.value, box.current.selectionStart));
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

  const tooLong = [...text].length > MAX_BODY_CHARS;
  function submit() {
    if (tooLong || !text.trim()) return;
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
    <div className="relative px-3 pb-3 md:px-4">
      {suggesting && (
        <ul
          role="listbox"
          aria-label="Suggestions"
          className="absolute right-3 bottom-full left-3 z-20 mb-1 max-h-72 overflow-y-auto rounded-lg border border-line bg-paper py-1 shadow-lg md:right-4 md:left-4"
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
      <div className="flex items-end gap-1.5 rounded-lg border border-field bg-paper py-2 pr-2 pl-3 focus-within:border-blue focus-within:ring-1 focus-within:ring-blue">
        <textarea
          ref={box}
          rows={1}
          enterKeyHint={isTouch() ? "enter" : "send"}
          value={text}
          placeholder={placeholder}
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
          onFocus={() => void loadEmoji()}
          onBlur={() => setSuggesting(undefined)}
          onKeyDown={keyDown}
          className="max-h-60 min-h-6 flex-1 resize-none border-0 bg-transparent text-base md:text-[15px]"
          // The box round it shows it's focused; the site's focus outline
          // (styles.css, outside Tailwind's layers) would draw a second.
          style={{ outline: "none" }}
        />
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
        <button
          type="button"
          onClick={submit}
          disabled={!text.trim() || tooLong}
          className="min-h-8 cursor-pointer rounded-md bg-blue px-3 py-1 text-[14px] font-semibold text-white disabled:cursor-default disabled:opacity-40"
        >
          Send
        </button>
      </div>
      {tooLong && <p className="mt-1 text-[12px] text-coral">{[...text].length - MAX_BODY_CHARS} characters too long.</p>}
      {picking && <EmojiPicker anchor={emojiButton.current} onPick={insert} onClose={() => setPicking(false)} />}
    </div>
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
            event.stopPropagation();
            cancel();
          }
        }}
        className="w-full resize-y rounded-md border border-blue bg-paper px-2 py-1 text-base ring-1 ring-blue md:text-[15px]"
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
