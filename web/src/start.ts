// Options for TanStack Start itself, picked up from this file by name.

import { createCsrfMiddleware, createStart } from "@tanstack/react-start";

// Server functions act with the visitor's session cookie, so another site
// must not be able to call them. This turns away any server function call
// the browser says came from elsewhere: Sec-Fetch-Site must be same-origin,
// or on browsers without it, Origin or Referer must be this site. Pages are
// left alone, so links from emails and other sites still open.
const csrf = createCsrfMiddleware({
  filter: (ctx) => ctx.handlerType === "serverFn",
});

export const startInstance = createStart(() => ({
  requestMiddleware: [csrf],
}));
