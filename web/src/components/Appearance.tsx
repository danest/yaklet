import { desktop, mobileAppearance } from "#/lib/desktop";
import { useEffect, useState } from "react";

export const themes = {
  system: "System",
  light: "Light",
  dark: "Dark",
  tokyo: "Tokyo Night",
};
type Theme = keyof typeof themes;
const key = "yaklet.appearance";
export function resolveTheme(
  value: string | null,
  dark: boolean,
): Exclude<Theme, "system"> {
  if (value === "light" || value === "dark" || value === "tokyo") return value;
  return dark ? "dark" : "light";
}
export function Appearance() {
  const [choice, choose] = useState<Theme>("system");
  useEffect(() => {
    const read = () => {
      try {
        const v = mobileAppearance(navigator.userAgent) ?? localStorage.getItem(key);
        choose(v && Object.hasOwn(themes, v) ? (v as Theme) : "system");
      } catch {}
    };
    document.documentElement.toggleAttribute("data-native", desktop());
    read();
    window.addEventListener("storage", read);
    return () => window.removeEventListener("storage", read);
  }, []);
  useEffect(() => {
    const mq = matchMedia("(prefers-color-scheme: dark)");
    const paint = () => {
      const mode = resolveTheme(choice, mq.matches);
      document.documentElement.dataset.appearance = mode;
      document
        .querySelector('meta[name="theme-color"]')
        ?.setAttribute(
          "content",
          { tokyo: "#16161e", dark: "#18191c", light: "#fafafa" }[mode],
        );
    };
    paint();
    mq.addEventListener("change", paint);
    return () => {
      mq.removeEventListener("change", paint);
      delete document.documentElement.dataset.appearance;
    };
  }, [choice]);
  return (
    <label
      className="relative flex h-8 w-8 shrink-0 items-center justify-center rounded-md hover:bg-line"
      title={"Appearance · " + themes[choice]}
    >
      <svg
        width="16"
        height="16"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        aria-hidden
      >
        <circle cx="8" cy="8" r="6" />
        <path d="M8 2a6 6 0 010 12Z" fill="currentColor" />
      </svg>
      <select
        aria-label="Appearance"
        className="absolute inset-0 w-full cursor-pointer opacity-0"
        value={choice}
        onChange={(e) => {
          choose(e.target.value as Theme);
          try {
            localStorage.setItem(key, e.target.value);
          } catch {}
        }}
      >
        {Object.entries(themes).map(([id, label]) => (
          <option value={id} key={id}>
            {label}
          </option>
        ))}
      </select>
    </label>
  );
}
