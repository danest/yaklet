// Mirrors crates/protocol/src/api.rs. Keep the two in step.

/** Owners change roles; owners and admins invite and remove people. */
export type Role = "owner" | "admin" | "member";

export interface ServerInfo {
  hosted: boolean;
  /** Whether it sends email; without it, people sign in with links. */
  sends_email: boolean;
  /** Whether it makes sign-in links for others: one team's own server. */
  links?: boolean;
  /** Whether it waits for its first owner to open the setup link. */
  setup?: boolean;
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
  /** Whether every member may invite people, not only owners and admins. */
  members_can_invite?: boolean;
  /** Its primary owner: the one owner who makes and unmakes owners. */
  primary_owner_id?: string;
  /** For a guest: what they may reach there. */
  guest?: GuestAccess;
}

/** What a guest may reach: only the channels they're added to. */
export interface GuestAccess {
  /** In one channel only. */
  single_channel?: boolean;
  /** When their access ends, in milliseconds since the Unix epoch. */
  until_ms?: number;
}

/** Invites someone as a guest, into these channels. */
export interface GuestInvite {
  channel_ids: string[];
  single_channel?: boolean;
  until_ms?: number;
}

/** A channel, as the web page needs one. */
export interface Channel {
  id: string;
  kind: "public" | "private" | "direct";
  name: string;
  archived?: boolean;
}

export interface Invite {
  id: string;
  email: string;
  workspace_id: string;
  workspace_name: string;
  invited_by: string;
  /** Only when it was just made: whether it was emailed. */
  emailed?: boolean;
  /** For an invitation as a guest: where to, and until when. */
  guest?: GuestInvite;
  /** Only when it was just made, on a server that makes sign-in links: one
   * to send them, which signs them in. */
  link?: SignInLink;
}

/** A one-time link that signs someone in. */
export interface SignInLink {
  link: string;
  expires_at_ms: number;
}

export interface Member {
  user_id: string;
  email: string;
  name: string;
  role: Role;
  /** Whether they're the workspace's primary owner. */
  primary?: boolean;
  /** For a guest: what they may reach. */
  guest?: GuestAccess;
}

/** A secret in a workspace's vault, as everyone sees it: never its value. */
export interface Secret {
  name: string;
  note?: string;
  /** The agents that may use it, by id; missing for the agents of owners and admins. */
  agents?: string[];
  updated_by: string;
  updated_at_ms: number;
  value_set_at_ms?: number;
  /** Its value can't be opened, as the server's key changed. */
  damaged?: boolean;
  used_by?: string;
  used_at_ms?: number;
}

/** A gateway agents reach AI models through. */
export type ModelGateway = "open_router" | "vercel" | "cloudflare";

export const GATEWAY_NAMES: Record<ModelGateway, string> = {
  open_router: "OpenRouter",
  vercel: "Vercel AI Gateway",
  cloudflare: "Cloudflare AI Gateway",
};

/** Where a workspace's agents get AI models. */
export type ModelSource = "off" | "provided" | "own";

/** Where a workspace's agents search the web: TinyFish, with the key whoever
 * runs the server provides, or the workspace's own. */
export type WebSource = "off" | "provided" | "own";

/** A workspace's web search for agents; only owners and admins get
 * `used_today`. */
export interface WebTools {
  source: WebSource;
  /** Whether agents can search now: off if the server stopped providing the
   * key the workspace chose. */
  on: boolean;
  /** What owners and admins let agents do: search the web, read pages. */
  search: boolean;
  pages: boolean;
  /** Whether this server provides a TinyFish key of its own. */
  provided: boolean;
  /** With the server's key, the most a day this workspace may use of it. */
  provided_daily_searches?: number;
  provided_daily_pages?: number;
  searches_today: number;
  pages_today: number;
  key_set_at_ms?: number;
  key_set_by?: string;
  used_today?: { user_id: string; searches: number; pages: number }[];
}

/** An app: a bot that posts through yaklet's API and incoming webhooks. */
export interface App {
  user_id: string;
  name: string;
  about?: string;
  scopes: string[];
  added_by: string;
  added_at_ms: number;
  token_set_at_ms?: number;
  used_at_ms?: number;
  webhooks: Webhook[];
}

/** An incoming webhook, posting to one channel; its path only as it's made. */
export interface Webhook {
  id: string;
  channel_id: string;
  created_by: string;
  created_at_ms: number;
  used_at_ms?: number;
  path?: string;
}

/** What an app's token may do, with what it means (APP_SCOPES). */
export const APP_SCOPES: [string, string][] = [
  ["chat:write", "Post, change and delete its own messages"],
  ["reactions:write", "Add and remove its reactions"],
  ["channels:read", "See the channels it can see, and who's in them"],
  ["channels:history", "Read messages in the channels it can see"],
  ["users:read", "See the workspace's people"],
];

/** A workspace's AI features: what's on, and whether the server has AI off
 * for every workspace on it. */
export interface AiSettings {
  features: { agents?: boolean; voice?: boolean };
  server_off?: boolean;
}

/** What's left to spend at a service the workspace uses with its own key,
 * as the service says. Owners and admins. */
export interface Balance {
  /** "tinyfish" or "models". */
  integration: string;
  said: string;
  low?: boolean;
}

/** A workspace's models; only owners and admins get `usage`. */
export interface Models {
  source: ModelSource;
  gateway?: ModelGateway;
  /** The gateway this server provides, if it does. */
  provided?: ModelGateway;
  account?: string;
  gateway_id?: string;
  key_set_at_ms?: number;
  key_set_by?: string;
  /** The workspace's own monthly limit, if it set one. */
  monthly_tokens?: number;
  /** The server's monthly limit for its models, if it provides them. */
  server_monthly_tokens?: number;
  used_tokens: number;
  used_cost: number;
  usage?: { user_id: string; tokens: number; cost: number; calls: number }[];
}

/** What's deployed in the company's Cloudflare account. */
export interface Sites {
  account?: string;
  sites: Site[];
  /** Why they couldn't be listed, such as the vault having no token. */
  problem?: string;
}

export interface Site {
  name: string;
  kind: "worker" | "pages";
  urls?: string[];
  updated_at_ms?: number;
  /** The agent's answer that last linked to it, if you can see it. */
  from?: {
    channel_id: string;
    message_id: number;
    agent_id: string;
    at_ms: number;
  };
}

export interface Me {
  user: User;
  workspaces: Workspace[];
  invites: Invite[];
  /** Whether they're emailed about direct messages and mentions they miss. */
  email_missed?: boolean;
}

/** What every action returns: the value, or a message to show the person. */
export type Result<T> = { ok: true; value: T } | { ok: false; error: string };
