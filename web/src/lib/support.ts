// A suggestion only. Linking a ticket always requires a separate user action.
export function draftSuggestion(body: string, ticketHint?:string) {
  // In a dedicated draft the reviewer controls the ticket. An empty hint
  // deliberately disables inferring a destination from agent prose.
  if (ticketHint !== undefined) return { ticket: ticketHint, text: body.trim() };
  const normalized = body.replace(/\r\n?/g, "\n").trim();
  const ids = new Set(
    normalized.match(/\bT-[a-zA-Z0-9_]+(?:-[a-zA-Z0-9_]+)*(?![\w-])/g),
  );
  const blocks = normalized.match(/^(?:> ?[^\n]*(?:\n|$))+/gm);
  const quote =
    blocks?.length === 1 ? blocks[0].replace(/^> ?/gm, "").trim() : "";
  const ticket = ids.size === 1 ? [...ids][0] : "";
  return {
    text: quote || normalized,
    ticket: ticket.length <= 96 ? ticket : "",
  };
}

export type Case = {
  ticket: {
    id: string;
    subject: string;
    message: string;
    customer: string;
    order: string;
  };
  source: string;
  created_ms: number;
  version: number;
  status: string;
  changes: { status: string; by: string; at_ms: number }[];
};
export type Customer = {
  id: string;
  name: string | null;
  email: string | null;
};
export type Payment = {
  id: string;
  event: string;
  customer: string;
  amount: number;
  currency: string;
  status: string;
  created: number;
  order: string | null;
};
export type Desk = {
  mode: "demo" | "test";
  setup?: boolean;
  billing: boolean;
  edit: boolean;
  manage: boolean;
  tickets: Case[];
  customers: Customer[];
  payments: Payment[];
};
export function money(p: Payment) {
  if (!["usd", "gbp", "eur", "aud", "cad"].includes(p.currency))
    return p.amount + " " + p.currency.toUpperCase() + " minor units";
  return new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: p.currency,
    currencyDisplay: "code",
  }).format(p.amount / 100);
}
export async function request<T>(workspace: string, body: object) {
  const response = await fetch(
    "/api/workspaces/" + encodeURIComponent(workspace) + "/support",
    {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    },
  );
  const data = await response.json().catch(() => null);
  if (!response.ok || !data)
    throw Error(
      (data as { error?: string } | null)?.error ?? "Support is unavailable.",
    );
  return data as T;
}
export type Order = {
  id: string;
  customer_id: string;
  source: string;
  checked_ms: number;
  status: string;
  carrier: string | null;
};
