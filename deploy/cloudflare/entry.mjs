// Keep browser sessions on the web gateway. Desktop uses explicit bearer tokens.
import { withEnv } from "cloudflare:workers";
import web from "./web/index.js";
export {
  default as YakletApi,
  Directory,
  Workspace,
  Hub,
} from "./api/index.js";

export default {
  fetch(request, env, ctx) {
    const bindings = { ...env, API: ctx.exports.YakletApi };
    const path = new URL(request.url).pathname;
    const publicRoute =
      (path === "/info" && request.method === "GET") ||
      (/^\/auth\/(code|verify|link)$/.test(path) && request.method === "POST");
    const signedRoute =
      /^\/(workspaces|me|invites)(\/|$)/.test(path) || path === "/auth/logout";
    if (publicRoute || signedRoute) {
      if (
        request.headers.has("Cookie") ||
        request.headers.has("Origin") ||
        (signedRoute &&
          !request.headers.get("Authorization")?.startsWith("Bearer "))
      ) {
        return new Response("Sign in through the app.", { status: 401 });
      }
      return bindings.API.fetch(request);
    }
    return withEnv(bindings, () => web.fetch(request, bindings, ctx));
  },
};
