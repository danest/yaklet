import { readTarget } from "./links";

export function desktopTarget(search: string, embedded: boolean) {
  if (!embedded) return;
  const query = new URLSearchParams(search);
  const tool = query.get("desktop");
  const room = query.get("room");
  const message = readTarget(query.get("at"));
  if (
    tool === "inbox" ||
    tool === "library" ||
    tool === "migration" ||
    tool === "usage"
  )
    return { tool } as const;
  if (
    (tool === "chat" || tool === "checklist" || tool === "call") &&
    room &&
    /^[\w-]{1,128}$/.test(room)
  ) {
    const id = query.get("thread");
    if (id === null) return { tool, room } as const;
    const parent = readTarget(room + "." + id);
    if (tool === "chat" && parent && !parent.parent_id)
      return { tool, room, thread: parent.id } as const;
    return;
  }
  if (tool === "actions" && message) return { tool, message } as const;
}
// Only changes presentation. Access is always checked against the session.
export function mobileAppearance(agent: string) {
  return /(?:^| )YakletMobile\/1 (system|light|dark|tokyo)$/.exec(agent)?.[1];
}
export function desktop() {
  return (
    typeof window !== "undefined" &&
    ((window as Window & { yakletDesktop?: boolean }).yakletDesktop === true ||
      !!mobileAppearance(window.navigator.userAgent))
  );
}
export const launch = () => desktopTarget(location.search, desktop());
