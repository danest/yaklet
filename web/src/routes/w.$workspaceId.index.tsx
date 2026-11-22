import { createFileRoute } from "@tanstack/react-router";
import { ChatApp } from "#/components/chat/ChatApp";

// The workspace's chat. Drawn in the browser only: it lives on a live
// connection, which the server has no part in.
export const Route = createFileRoute("/w/$workspaceId/")({
  ssr: false,
  head: ({ match }) => ({
    meta: [{ title: `${match.context.workspace.name} · yaklet` }],
  }),
  component: Workspace,
  pendingComponent: () => (
    <p className="p-8 text-center text-ink-soft">Opening the chat…</p>
  ),
});

function Workspace() {
  const { workspace, me } = Route.useRouteContext();
  return (
    <ChatApp
      // A new chat for each person and workspace: nothing carries over between them.
      key={`${me.user.id}/${workspace.id}`}
      userId={me.user.id}
      workspaceId={workspace.id}
      workspaceName={workspace.name}
      guest={!!workspace.guest}
    />
  );
}
