import {
  Link,
  createFileRoute,
  redirect,
  useRouter,
} from "@tanstack/react-router";
import { useState } from "react";
import type { FormEvent } from "react";
import { Button, Card, Field, Page, Problem } from "#/components/ui";
import { Landing } from "#/components/Landing";
import { SOMETHING_WRONG } from "#/lib/messages";
import type { Invite, Me } from "#/lib/types";
import {
  acceptInvite,
  createWorkspace,
  getServerInfo,
  updateName,
} from "#/server/yaklet";

export const Route = createFileRoute("/")({
  loader: async ({ context }) => {
    const info = await getServerInfo();
    // The homepage sells the hosted service; a team's own server skips it.
    if (!context.me && !info.hosted) throw redirect({ to: "/signin" });
    return info;
  },
  component: Index,
});

function Index() {
  const { me } = Route.useRouteContext();
  return me ? <Home me={me} /> : <Landing />;
}

function Home({ me }: { me: Me }) {
  const info = Route.useLoaderData();
  const mayCreate = info.can_create_workspace;

  return (
    <Page>
      <div className="space-y-3">
        <Greeting name={me.user.name} />

        {me.invites.map((invite) => (
          <InviteCard key={invite.id} invite={invite} />
        ))}

        {me.workspaces.length > 0 && (
          <Card>
            <h2 className="text-[15px] font-semibold">Your workspaces</h2>
            <ul className="mt-2.5 space-y-1.5">
              {me.workspaces.map((workspace) => (
                <li key={workspace.id}>
                  <Link
                    to="/w/$workspaceId"
                    params={{ workspaceId: workspace.id }}
                    className="flex items-center justify-between rounded-lg bg-blue-tint px-3 py-2 text-ink no-underline hover:bg-blue-wash"
                  >
                    <span className="min-w-0 truncate font-semibold">
                      {workspace.name}
                    </span>
                    <span className="shrink-0 pl-3 text-[13px] text-ink-soft">
                      {workspace.role === "owner" ? "You own this" : "Member"}
                    </span>
                  </Link>
                </li>
              ))}
            </ul>
          </Card>
        )}

        {mayCreate && <CreateWorkspace first={me.workspaces.length === 0} />}

        {!mayCreate &&
          me.workspaces.length === 0 &&
          me.invites.length === 0 && (
            <Card>
              <h2 className="text-[15px] font-semibold">Nothing here yet</h2>
              <p className="mt-0.5 text-sm text-ink-soft">
                Ask your workspace owner to invite {me.user.email}.
              </p>
            </Card>
          )}
      </div>
    </Page>
  );
}

function Greeting({ name }: { name: string }) {
  const router = useRouter();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(name);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");

  async function save(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    try {
      const result = await updateName({ data: { name: draft } });
      if (!result.ok) return setProblem(result.error);
      // Close the form once the new name has loaded, so the old one doesn't
      // flash back.
      await router.invalidate();
      setEditing(false);
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  if (!editing) {
    return (
      <div className="flex flex-wrap items-baseline gap-x-3">
        <h1 className="min-w-0 text-[22px] font-bold break-words">
          Hi, {name}!
        </h1>
        <Button
          variant="quiet"
          onClick={() => {
            setDraft(name);
            setEditing(true);
          }}
        >
          Change name
        </Button>
      </div>
    );
  }

  return (
    <div>
      <form onSubmit={save} className="flex flex-wrap items-end gap-2">
        <div className="min-w-48 flex-1">
          <Field
            label="Your name"
            name="name"
            autoComplete="name"
            maxLength={32}
            required
            autoFocus
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
          />
        </div>
        <Button type="submit" busy={busy}>
          Save
        </Button>
        <Button type="button" variant="quiet" onClick={() => setEditing(false)}>
          Cancel
        </Button>
      </form>
      <Problem>{problem}</Problem>
    </div>
  );
}

function InviteCard({ invite }: { invite: Invite }) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");

  async function join() {
    setBusy(true);
    setProblem("");
    try {
      const result = await acceptInvite({ data: { inviteId: invite.id } });
      if (!result.ok) return setProblem(result.error);
      await router.invalidate();
      await router.navigate({
        to: "/w/$workspaceId",
        params: { workspaceId: result.value.id },
      });
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card className="bg-blue-wash">
      <h2 className="text-[15px] font-semibold">
        {invite.invited_by} invited you to {invite.workspace_name}
      </h2>
      <Button className="mt-3" busy={busy} onClick={join}>
        Join {invite.workspace_name}
      </Button>
      <Problem>{problem}</Problem>
    </Card>
  );
}

function CreateWorkspace({ first }: { first: boolean }) {
  const router = useRouter();
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");

  async function create(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    try {
      const result = await createWorkspace({ data: { name } });
      if (!result.ok) return setProblem(result.error);
      await router.invalidate();
      await router.navigate({
        to: "/w/$workspaceId",
        params: { workspaceId: result.value.id },
      });
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card>
      <h2 className="text-[15px] font-semibold">
        {first ? "Start a workspace" : "Start another workspace"}
      </h2>
      <p className="mt-0.5 text-sm text-ink-soft">
        A workspace is your team’s home. You can invite people next.
      </p>
      <form onSubmit={create} className="mt-3 flex flex-wrap items-end gap-2">
        <div className="min-w-48 flex-1">
          <Field
            label="Workspace name"
            name="workspace"
            placeholder="Acme Bakery"
            maxLength={32}
            required
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
        </div>
        <Button type="submit" busy={busy}>
          Create workspace
        </Button>
      </form>
      <Problem>{problem}</Problem>
    </Card>
  );
}
