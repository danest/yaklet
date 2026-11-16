// Mirrors crates/protocol/src/api.rs. Keep the two in step.

export type Role = "owner" | "member";

export interface ServerInfo {
  hosted: boolean;
  sends_email: boolean;
  can_create_workspace: boolean;
  dev?: boolean;
  /** On a development server, the page showing every email it would have sent. */
  dev_inbox?: string;
}

export interface User {
  id: string;
  email: string;
  name: string;
}

export interface Workspace {
  id: string;
  name: string;
  role: Role;
}

export interface Invite {
  id: string;
  email: string;
  workspace_id: string;
  workspace_name: string;
  invited_by: string;
  /** Only when it was just made: whether it was emailed. */
  emailed?: boolean;
}

export interface Member {
  user_id: string;
  email: string;
  name: string;
  role: Role;
}

export interface Me {
  user: User;
  workspaces: Workspace[];
  invites: Invite[];
}

/** What every action returns: the value, or a message to show the person. */
export type Result<T> = { ok: true; value: T } | { ok: false; error: string };
