// Mirrors crates/protocol/src/knowledge.rs. Collection IDs always travel with
// requests, including history, restore, document references and searches.
export type Permission = "read" | "edit" | "manage" | "agent";
export type Grants = Record<string, Permission>;
export type Collection = {
  id: string;
  name: string;
  version: number;
  permission: Permission;
};
export type Source = { id: string; path: string; version: number };
export type Draft = {
  id?: string | null;
  base: number;
  path: string;
  body: string;
  note: string;
  review_days: number;
  sources: string[];
};
export type Doc = Source & {
  content_version: number;
  owner: string;
  author: string;
  agent?: string;
  updated_ms: number;
  review_days: number;
  archived: boolean;
  note: string;
  warnings: string[];
  sources: Source[];
};
export type Full = Doc & { body: string };
export type Hit = { document: Doc; line?: number; excerpt: string };
export type Results = { hits: Hit[]; next: number | null };
export type Proposal = {
  id: string;
  agent: string;
  draft: Draft;
  sources: Source[];
  created_ms: number;
};
export type Library = {
  documents: Doc[];
  collections: Collection[];
  grants: Grants;
  manager: boolean;
  candidates: { id: string; name: string; agent_owner?: string }[];
  agents: { id: string; name: string; access: "off" | "read" | "propose" }[];
  proposals: Proposal[];
};

export type Request = <T>(
  action: string,
  fields?: Record<string, unknown>,
) => Promise<T>;

export function client(workspace: string, collection: string): Request {
  return async <T>(action: string, fields?: Record<string, unknown>) => {
    const response = await fetch(
      `/api/workspaces/${encodeURIComponent(workspace)}/knowledge`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ ...fields, action, collection }),
      },
    );
    const data = await response.json().catch(() => null);
    if (!response.ok || data === null)
      throw new Error(
        (data as { error?: string } | null)?.error ??
          "Couldn’t reach the library. Please try again.",
      );
    return data as T;
  };
}

export const due = (d: Doc) => d.updated_ms + d.review_days * 86400000;
export const date = (ms: number) =>
  new Date(ms).toLocaleDateString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
