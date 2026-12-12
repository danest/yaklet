// Signing out must close every chat synchronously, even on another
// route. Keep this small so sign-in and the homepage need no chat code.
import type { Chat } from "./chat";

/** The chats opened in this tab, by person and workspace. */
const chats = new Map<string, Chat>();
let chatsFor: string | undefined;

export function chatsForUser(userId: string): Map<string, Chat> {
  if (chatsFor !== userId) forgetChats();
  chatsFor = userId;
  if (typeof window !== "undefined" && !askingBeforeLeaving) {
    askingBeforeLeaving = true;
    // Closing the tab with anything on its way, in any workspace's chat (one
    // finishing in the background too), the browser asks first.
    window.addEventListener("beforeunload", (event) => {
      if (![...chats.values()].some((one) => one.busy())) return;
      event.preventDefault();
      event.returnValue = "";
    });
  }
  return chats;
}

let askingBeforeLeaving = false;

/** Closes and forgets every chat in this tab, as signing out does. */
export function forgetChats() {
  for (const chat of chats.values()) chat.endSession("signed-out");
  chats.clear();
  chatsFor = undefined;
}

/** Forgets every draft kept in this browser, as signing out does. */
export function forgetDrafts() {
  try {
    for (const key of Object.keys(localStorage)) if (key.startsWith("yaklet:draft:")) localStorage.removeItem(key);
  } catch {
    // Storage isn't available here: nothing was kept.
  }
}
