export type Rule = {
  version: number;
  status: string;
  approval: boolean;
  paused: boolean;
  note: string;
};
export type Item = {
  rule: Rule;
  connector: {
    id: string;
    name: string;
    example: string;
    button: string;
    scope: string;
  };
  permission: "manage" | "edit" | "read";
  group: string;
};
export type Catalog = {
  items: Item[];
  mode: "demo" | "connected" | "off";
  manager: boolean;
};
export type Result = {
  rule: Rule;
  eligible: boolean;
  record: { id: string; title: string; status: string; version: string };
  checked: number;
  preview: string;
};
export async function flow<T>(
  workspace: string,
  action: string,
  fields: object = {},
): Promise<T> {
  const res = await fetch(
    "/api/workspaces/" + encodeURIComponent(workspace) + "/workflows",
    {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ...fields, action }),
    },
  );
  const data = await res.json().catch(() => null);
  if (!res.ok || !data)
    throw Error(
      (data as { error?: string } | null)?.error ?? "Unable to open workflows.",
    );
  return data as T;
}
export const input =
  "min-h-10 min-w-0 rounded-lg border border-field bg-paper px-3 text-sm";
