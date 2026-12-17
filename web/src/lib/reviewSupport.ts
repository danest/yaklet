import { type Audience } from "./review";
import {
  request,
  money,
  type Payment,
  type Order,
  type Customer,
  type Case,
} from "./support";

type RecordCheck = {
  customer: Customer;
  payment_access: boolean;
  payment_events: Payment[];
  mode: string;
};
export type Query = { ticket: string; payments: boolean; name: boolean };
export type Snapshot = {
  query: Query;
  checked: number;
  text: string;
  version: number;
  customer: string;
  agent: Audience;
};
export async function lookup(
  workspace: string,
  agent: Audience,
  query: Query,
  call = request,
): Promise<Snapshot> {
  const read = <T>(action: string, id: string, fields = {}) =>
    call<T>(workspace, { action, agent, query: id, ...fields });
  const entry = await read<Case>("ticket", query.ticket);
  const t = entry.ticket;
  if (!t || t.id !== query.ticket || !t.order || !t.customer)
    throw Error("Check the ticket, order and customer IDs.");
  const order = await read<Order>("order", t.order, { customer: t.customer });
  if (
    order.customer_id !== t.customer ||
    order.id !== t.order ||
    !order.status ||
    !order.checked_ms
  )
    throw Error("Order and ticket do not match.");
  const lines = [
    "Ticket " + t.id + " · " + entry.status,
    "Order " + order.id + " · " + order.status + " (" + order.source + ")",
  ];
  if (query.name || query.payments) {
    const info = await read<RecordCheck>("customer", t.customer);
    if (info.customer?.id !== t.customer)
      throw Error("Customer does not match the ticket.");
    if (query.name)
      lines.push("Customer: " + (info.customer.name || "unknown"));
    if (query.payments) {
      if (!info.payment_access)
        throw Error("You and the agent need payment access.");
      const events = info.payment_events.filter(
        (e) => e.customer === t.customer && e.order === t.order,
      );
      lines.push(
        "Stripe event history (" +
          info.mode +
          "): " +
          (events.map((e) => e.status + " " + money(e)).join(", ") ||
            "No matching events") +
          ". Events may be incomplete. Do not infer a current balance.",
      );
    }
  }
  return {
    query,
    checked: order.checked_ms,
    text: lines.join("\n"),
    version: entry.version,
    customer: t.customer,
    agent,
  };
}
export function unchanged(a: Snapshot, b: Snapshot) {
  return (
    a.text === b.text &&
    a.version === b.version &&
    a.customer === b.customer &&
    a.agent.agent_id === b.agent.agent_id &&
    a.agent.channel_id === b.agent.channel_id
  );
}
