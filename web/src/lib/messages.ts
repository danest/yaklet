// Messages for when something fails, shared by the server functions and the
// pages that show them.

/** Shown when an action fails and the server gave no reason. */
export const SOMETHING_WRONG = "Something went wrong. Try again.";

/**
 * Thrown when the API is down or failing, so a page says so instead of
 * acting as if nobody is signed in.
 */
export const UNREACHABLE =
  "Can’t reach the yaklet server right now. Try again in a moment.";
