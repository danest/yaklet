import { readTarget, messagePath } from "#/lib/links";
import {
  Outlet,
  createFileRoute,
  notFound,
  redirect,
} from "@tanstack/react-router";

// A workspace you're in: its chat, and its settings. Finds the workspace
// for both, or sends you to sign in.
export const Route = createFileRoute("/w/$workspaceId")({
  beforeLoad: ({ context, params, location }) => {
    const target = readTarget(new URLSearchParams(location.searchStr).get("at"));
    if (!context.me) throw redirect({ to: "/signin", search: { returnTo: target ? messagePath(params.workspaceId,target) : undefined } });
    const workspace = context.me.workspaces.find(
      (candidate) => candidate.id === params.workspaceId,
    );
    if (!workspace) throw notFound();
    return { me: context.me, workspace };
  },
  component: () => <div data-workspace><Outlet /></div>,
  head: () => ({ meta: [{ name: "theme-color", content: "#fafafa" }] }),
});
