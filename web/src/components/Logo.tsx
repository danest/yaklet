/**
 * The yaklet mark: a speech bubble with a yak's horns and someone typing.
 * Same shapes as the app icon (crates/app/assets/icon.svg), cropped to the mark.
 */
export function Logo({
  height = 22,
  color = "#1f5fbf",
  dots = "#ffffff",
}: {
  height?: number;
  /** The bubble and horns. */
  color?: string;
  /** The typing dots inside the bubble. */
  dots?: string;
}) {
  return (
    <svg
      height={height}
      width={(height * 704) / 586}
      viewBox="160 236 704 586"
      aria-hidden="true"
    >
      <g fill={color} stroke={color} strokeLinejoin="round">
        <path
          d="M330 470 C 222 462 168 384 204 246 C 222 330 272 378 404 394 Z"
          strokeWidth="8"
        />
        <path
          d="M694 470 C 802 462 856 384 820 246 C 802 330 752 378 620 394 Z"
          strokeWidth="8"
        />
        <rect x="252" y="380" width="520" height="360" rx="150" stroke="none" />
        <path d="M340 690 L 300 812 L 450 718 Z" strokeWidth="12" />
      </g>
      <g fill={dots}>
        <circle cx="414" cy="560" r="34" />
        <circle cx="512" cy="560" r="34" />
        <circle cx="610" cy="560" r="34" />
      </g>
    </svg>
  );
}
