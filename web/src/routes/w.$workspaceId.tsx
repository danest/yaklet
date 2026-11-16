import {
  Link,
  createFileRoute,
  notFound,
  redirect,
  useRouter,
} from "@tanstack/react-router";
import { useState } from "react";
import type { FormEvent } from "react";
import { Avatar } from "#/components/Avatar";
import { Button, Card, Field, Page, Problem } from "#/components/ui";
import { SOMETHING_WRONG } from "#/lib/messages";
import type { Invite } from "#/lib/types";
import { createInvite, getWorkspace, revokeInvite } from "#/server/yaklet";

export const Route = createFileRoute("/w/$workspaceId")({
  beforeLoad: ({ context, params }) => {
    if (!context.me) throw redirect({ to: "/signin" });
    const workspace = context.me.workspaces.find(
      (candidate) => candidate.id === params.workspaceId,
    );
    if (!workspace) throw notFound();
    return { me: context.me, workspace };
  },
  loader: async ({ params }) => {
    const data = await getWorkspace({
      data: { workspaceId: params.workspaceId },
    });
    if (!data) throw notFound();
    return data;
  },
  component: WorkspacePage,
});

function WorkspacePage() {
  const { me, workspace } = Route.useRouteContext();
  const { members, invites } = Route.useLoaderData();
  const owner = workspace.role === "owner";

  return (
    <Page>
      <div className="space-y-3">
        <div>
          <Link
            to="/"
            className="text-sm font-medium text-blue no-underline hover:underline"
          >
            ← All workspaces
          </Link>
          <h1 className="mt-0.5 text-[22px] font-bold break-words">
            {workspace.name}
          </h1>
        </div>

        {owner && <InvitePeople workspaceId={workspace.id} invites={invites} />}

        <Card>
          <h2 className="text-[15px] font-semibold">
            {members.length === 1
              ? "Just you so far"
              : `${members.length} people`}
          </h2>
          <ul className="mt-2.5 space-y-2.5">
            {members.map((member) => (
              <li key={member.user_id} className="flex items-center gap-2.5">
                <Avatar id={member.user_id} />
                <div className="min-w-0 flex-1">
                  <div className="truncate font-semibold">
                    {member.name}
                    {member.user_id === me.user.id && (
                      <span className="font-normal text-ink-soft"> (you)</span>
                    )}
                  </div>
                  <div className="truncate text-[13px] text-ink-soft">
                    {member.email}
                  </div>
                </div>
                {member.role === "owner" && (
                  <span className="rounded-full bg-blue-wash px-2 py-0.5 text-xs font-semibold text-blue-deep">
                    Owner
                  </span>
                )}
              </li>
            ))}
          </ul>
        </Card>
      </div>
    </Page>
  );
}

function InvitePeople({
  workspaceId,
  invites,
}: {
  workspaceId: string;
  invites: Invite[];
}) {
  const router = useRouter();
  const [email, setEmail] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const [sentTo, setSentTo] = useState("");
  const [notEmailed, setNotEmailed] = useState(false);

  async function invite(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setProblem("");
    setSentTo("");
    setNotEmailed(false);
    try {
      const result = await createInvite({ data: { workspaceId, email } });
      if (!result.ok) return setProblem(result.error);
      setSentTo(result.value.email);
      setNotEmailed(result.value.emailed === false);
      setEmail("");
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  async function revoke(inviteId: string) {
    try {
      const result = await revokeInvite({ data: { workspaceId, inviteId } });
      if (!result.ok) setProblem(result.error);
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    }
  }

  return (
    <Card>
      <h2 className="text-[15px] font-semibold">Invite people</h2>
      <p className="mt-0.5 text-sm text-ink-soft">
        They sign in with the email you enter here and the invitation is waiting
        for them.
      </p>
      <form onSubmit={invite} className="mt-3 flex flex-wrap items-end gap-2">
        <div className="min-w-48 flex-1">
          <Field
            label="Their email address"
            type="email"
            name="invite-email"
            placeholder="name@company.com"
            required
            value={email}
            onChange={(event) => setEmail(event.target.value)}
          />
        </div>
        <Button type="submit" busy={busy}>
          Send invite
        </Button>
      </form>
      <Problem>{problem}</Problem>
      {sentTo && (
        <p
          role="status"
          className="mt-2 rounded-lg bg-mint-wash px-3 py-2 text-sm font-medium text-mint"
        >
          Invited {sentTo}.
          {notEmailed &&
            " They weren’t emailed this time; they’ll see the invitation when they sign in with that address."}
        </p>
      )}

      {invites.length > 0 && (
        <>
          <h3 className="mt-4 text-[13px] font-semibold text-ink-soft">
            Waiting to join
          </h3>
          <ul className="mt-1 divide-y divide-line">
            {invites.map((pending) => (
              <li
                key={pending.id}
                className="flex items-center justify-between gap-3 py-1 text-sm"
              >
                <span className="min-w-0 truncate">{pending.email}</span>
                <Button
                  variant="quiet"
                  className="shrink-0"
                  aria-label={`Cancel the invitation for ${pending.email}`}
                  onClick={() => revoke(pending.id)}
                >
                  Cancel invite
                </Button>
              </li>
            ))}
          </ul>
        </>
      )}
    </Card>
  );
}
