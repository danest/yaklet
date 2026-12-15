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
