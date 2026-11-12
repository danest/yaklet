/** The yaklet mark: a speech bubble with a pair of yak horns. */
export function Logo({
  size = 30,
  bubble = "#1f5fbf",
  horns = "#ffffff",
}: {
  size?: number;
  bubble?: string;
  horns?: string;
}) {
  return (
    <svg width={size} height={size} viewBox="0 0 30 30" aria-hidden="true">
      <path
        d="M4 6a4 4 0 0 1 4-4h14a4 4 0 0 1 4 4v12a4 4 0 0 1-4 4h-9l-6 5v-5.3A4 4 0 0 1 4 18z"
        fill={bubble}
      />
      <path
        d="M10 8c0 4 2 6.5 5 6.5s5-2.5 5-6.5"
        fill="none"
        stroke={horns}
        strokeWidth="2.2"
        strokeLinecap="round"
      />
    </svg>
  );
}
