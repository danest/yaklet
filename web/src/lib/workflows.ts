export type Rule = {
  version: number;
  status: string;
  approval: boolean;
  paused: boolean;
  monitor: boolean;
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

// Only suggest one unambiguous ID. The person always chooses whether to look it up.
export function recordIn(body: string) {
  const found = new Set(
    body.match(/(?<![\w-])[A-Z][A-Z0-9_]{1,19}-[0-9]{1,32}(?![\w-])/g),
  );
  return found.size === 1 ? [...found][0] : "";
}
export function suggestRecord(body: string, catalog: Catalog) {
  const record = recordIn(body);
  if (!record) return { id: "", record: "" };
  const prefix = record.split("-")[0].toLowerCase();
  const matches = catalog.items.filter(
    ({ connector: c }) =>
      c.id.toLowerCase() === prefix ||
      c.example.toLowerCase().startsWith(prefix + "-"),
  );
  return { id: matches.length === 1 ? matches[0].connector.id : "", record };
}
