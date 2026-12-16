// The emoji picker, as the desktop app's (emoji_picker.rs): those used
// lately first, then every category, or what a search finds, with the one
// pointed at named underneath.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {TeamGrid} from "./TeamEmoji";
import { createPortal } from "react-dom";
import { loadEmoji, recentEmoji, searchEmoji, usedEmoji } from "#/lib/emoji";
import type { Emoji, EmojiData } from "#/lib/emoji";
import { capitalized, composing, isTouch } from "./shared";

const COLUMNS = 8;
const CELL = 36;
const WIDTH = CELL * COLUMNS + 16;
const GRID_HEIGHT = CELL * 7;

interface Section {
  glyph: string;
  name: string;
  emoji: Emoji[];
}

export function EmojiPicker({ anchor, onPick, onClose, custom }: { custom?: boolean; anchor: HTMLElement | null; onPick: (glyph: string) => void; onClose: () => void }) {
  const [failed, setFailed] = useState(false);
  const [data, setData] = useState<EmojiData | undefined>();
  const [query, setQuery] = useState("");
  const [hovered, setHovered] = useState<Emoji | undefined>();
  const [place, setPlace] = useState<{ left: number; top: number; origin: string } | undefined>();
  const panel = useRef<HTMLDivElement>(null);
  const grid = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const sheet = typeof window !== "undefined" && window.innerWidth < 480;

  useEffect(() => {
    let live = true;
    void loadEmoji().then((loaded) => live && setData(loaded), () => live && setFailed(true));
    return () => {
      live = false;
    };
  }, []);

  // Beside the button that opened it, below if there's room, else above.
  useLayoutEffect(() => {
    if (sheet || !anchor || !panel.current) return;
    const at = anchor.getBoundingClientRect();
    const height = panel.current.offsetHeight;
    const left = Math.min(Math.max(8, at.right - WIDTH), window.innerWidth - WIDTH - 8);
    const below = at.bottom + 6;
    const fits = below + height <= window.innerHeight - 8;
    const top = fits ? below : Math.max(8, at.top - height - 6);
    // It grows out of the button's corner: its top right below it, its
    // bottom right above.
    setPlace({ left, top, origin: fits ? "top right" : "bottom right" });
  }, [anchor, sheet, data]);

  // A press outside it, or Esc, closes it.
  useEffect(() => {
    const press = (event: PointerEvent) => {
      const target = event.target as Node;
      if (panel.current?.contains(target) || anchor?.contains(target)) return;
      onClose();
    };
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
    };
    document.addEventListener("pointerdown", press);
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("pointerdown", press);
      document.removeEventListener("keydown", key, true);
    };
  }, [anchor, onClose]);

  useEffect(() => {
    if (!isTouch()) search.current?.focus();
  }, []);

  const sections = useMemo<Section[]>(() => {
    if (!data) return [];
    if (query.trim()) return [{ glyph: "", name: "", emoji: searchEmoji(data, query) }];
    const byGlyph = new Map(data.emoji.map((one) => [one.glyph, one]));
    const used = recentEmoji().map((glyph) => byGlyph.get(glyph)).filter((one): one is Emoji => !!one);
    const all: Section[] = used.length ? [{ glyph: "🕘", name: "Frequently used", emoji: used }] : [];
    data.groups.forEach((group, index) => {
      all.push({ glyph: group.glyph, name: group.name, emoji: data.emoji.filter((one) => one.group === index) });
    });
    return all;
  }, [data, query]);

  function pick(one: Emoji) {
    usedEmoji(one.glyph);
    onPick(one.glyph);
  }

  const first = sections.find((section) => section.emoji.length)?.emoji[0];
  const shown = hovered ?? first;
  const searching = !!query.trim();

  const body = (
    <div
      ref={panel}
      role="dialog"
      aria-label="Emoji"
      className={`floating z-50 flex flex-col rounded-xl bg-paper ${sheet ? "appear-up fixed inset-x-2 bottom-[max(0.5rem,env(safe-area-inset-bottom))]" : "appear fixed"}`}
      style={sheet ? undefined : { width: WIDTH, left: place?.left ?? -9999, top: place?.top ?? -9999, transformOrigin: place?.origin }}
    >
      <div className="p-2 pb-1">
        <input
          ref={search}
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setHovered(undefined);
            grid.current?.scrollTo({ top: 0 });
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !composing(event) && first) {
              event.preventDefault();
              pick(first);
            }
          }}
          placeholder="Search emoji"
          aria-label="Search emoji"
          className="min-h-9 w-full rounded-lg border border-field bg-paper px-2.5 text-base md:text-[14px]"
        />
      </div>
      {!searching && data && (
        <div className="flex justify-between px-2" role="tablist">
          {sections.map((section) => (
            <button
              key={section.name}
              type="button"
              title={section.name}
              aria-label={section.name}
              className="flex size-8 cursor-pointer items-center justify-center rounded-md text-[16px] hover:bg-blue-tint"
              onClick={() => {
                const heading = grid.current?.querySelector<HTMLElement>(`[data-section="${CSS.escape(section.name)}"]`);
                if (heading && grid.current) grid.current.scrollTo({ top: heading.offsetTop - grid.current.offsetTop });
              }}
            >
              {section.glyph}
            </button>
          ))}
        </div>
      )}
      <div ref={grid} className="relative overflow-y-auto overscroll-contain px-2" style={{ height: GRID_HEIGHT }}>
        {custom && <TeamGrid query={query} onPick={onPick}/>}
        {!data && <p className="p-4 text-center text-[13px] text-ink-soft">{failed ? "Couldn’t load emoji. Reopen to try again." : "Loading…"}</p>}
        {data && searching && !first && <p className="p-4 text-center text-[13px] text-ink-soft">No emoji found.</p>}
        {sections.map((section) => (
          <div key={section.name || "found"}>
            {section.name && (
              <div data-section={section.name} className="sticky top-0 bg-paper py-1 text-[12px] font-semibold text-ink-soft">
                {section.name}
              </div>
            )}
            <div className="grid" style={{ gridTemplateColumns: `repeat(${COLUMNS}, ${CELL}px)` }}>
              {section.emoji.map((one) => (
                <button
                  key={one.glyph}
                  type="button"
                  title={capitalized(one.name)}
                  aria-label={one.name}
                  onPointerEnter={() => setHovered(one)}
                  onFocus={() => setHovered(one)}
                  onClick={() => pick(one)}
                  className="flex cursor-pointer items-center justify-center rounded-md text-[22px] hover:bg-blue-tint focus-visible:bg-blue-tint"
                  style={{ width: CELL, height: CELL }}
                >
                  {one.glyph}
                </button>
              ))}
            </div>
          </div>
        ))}
      </div>
      <div className="flex min-h-11 items-center gap-2 border-t border-line px-3 text-[13px]">
        {shown && (
          <>
            <span className="text-[22px]">{shown.glyph}</span>
            <span className="min-w-0 truncate font-semibold">{capitalized(shown.name)}</span>
            {shown.codes[0] && <span className="truncate text-ink-soft">:{shown.codes[0]}:</span>}
          </>
        )}
      </div>
    </div>
  );
  return createPortal(body, document.body);
}
