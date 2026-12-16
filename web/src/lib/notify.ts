// Telling you about messages you aren't looking at, as the desktop app does
// (crates/app/src/notify.rs): a browser notification for each direct
// message and mention, taken away once it's read. The browser asks your
// permission first, and only when you choose to turn them on.

interface Shown {
  messageId: number;
  notification: Notification;
}

/** The notifications showing, by channel. */
const shown = new Map<string, Shown[]>();

export type Permission = "granted" | "denied" | "default" | "unsupported";

/** Whether notifications can be shown here, or might be once asked. */
export function permission(): Permission {
  if (typeof window === "undefined" || !("Notification" in window)) return "unsupported";
  return Notification.permission;
}

/** Asks to show notifications. Browsers want this to follow a click. */
export async function askPermission(): Promise<Permission> {
  if (permission() === "unsupported") return "unsupported";
  try {
    return await Notification.requestPermission();
  } catch {
    return permission();
  }
}

export async function showNotice(notice: {
  pushWorkspace?: string;
  channelId: string;
  messageId: number;
  title: string;
  body: string;
  open: () => void;
}) {
  if (permission() !== "granted") return;
  if (notice.pushWorkspace && typeof caches !== "undefined") {
    try {
      if (await caches.match("/api/workspaces/" + notice.pushWorkspace + "/inbox", {cacheName:"yaklet-alerts"})) return;
    } catch { /* Private mode can disable cache storage. */ }
  }
  let notification: Notification;
  try {
    notification = new Notification(notice.title, { body: notice.body, icon: "/apple-touch-icon.png" });
  } catch {
    // Some browsers (Chrome on Android) show them only from a service
    // worker: there are none here, then.
    return;
  }
  notification.onclick = () => {
    window.focus();
    notice.open();
    notification.close();
  };
  notification.onclose = () => {
    const list = shown.get(notice.channelId)?.filter((one) => one.notification !== notification);
    if (list?.length) shown.set(notice.channelId, list);
    else shown.delete(notice.channelId);
  };
  shown.set(notice.channelId, [...(shown.get(notice.channelId) ?? []), { messageId: notice.messageId, notification }]);
}

/** Takes away a channel's notifications about messages up to `messageId`,
 * now they've been read, or about that one alone, which was deleted. */
export function forgetNotices(channelId: string, messageId: number, only = false) {
  const list = shown.get(channelId);
  if (!list) return;
  for (const one of list) {
    if (only ? one.messageId === messageId : one.messageId <= messageId) one.notification.close();
  }
}
