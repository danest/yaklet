/**
 * Someone's default profile picture: a figure on a rounded square, in colors
 * picked from their user id. The desktop app draws the same picture
 * (crates/app/src/theme.rs, `avatar`); keep the two in step.
 */

/** Each a strong and a pale shade: a strong figure on the pale shade, or the other way round. */
const COLORS: [string, string][] = [
  ["#1f5fbf", "#e4eefc"], // blue
  ["#2a86c9", "#e2f1fb"], // sky
  ["#12806f", "#dcf2ee"], // teal
  ["#2e8540", "#e1f3e5"], // green
  ["#b77a06", "#fbf0d4"], // amber
  ["#c75a1c", "#fce9dd"], // orange
  ["#c03a32", "#fbe4e2"], // red
  ["#b8366f", "#fae3ee"], // pink
  ["#6d45b8", "#ece6fa"], // purple
  ["#4f2d6b", "#f0e9f5"], // plum
  ["#4a5872", "#e8ecf2"], // slate
];

/** Background and figure colors, the same as the desktop app picks. */
export function avatarColors(userId: string): [string, string] {
  // 32-bit FNV-1a over the id's UTF-8 bytes.
  let hash = 0x811c9dc5;
  for (const byte of new TextEncoder().encode(userId)) {
    hash = Math.imul(hash ^ byte, 0x01000193) >>> 0;
  }
  const pick = hash % (COLORS.length * 2);
  const [strong, pale] = COLORS[Math.floor(pick / 2)];
  return pick % 2 === 0 ? [pale, strong] : [strong, pale];
}

export function Avatar({ id, size = 32 }: { id: string; size?: number }) {
  const [background, figure] = avatarColors(id);
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 100 100"
      className="shrink-0"
    >
      <clipPath id="yaklet-avatar-tile">
        <rect width="100" height="100" rx="26" />
      </clipPath>
      <g clipPath="url(#yaklet-avatar-tile)">
        <rect width="100" height="100" fill={background} />
        <circle cx="50" cy="40" r="17" fill={figure} />
        <path d="M13 100C13 79 29 66 50 66s37 13 37 34Z" fill={figure} />
      </g>
    </svg>
  );
}
