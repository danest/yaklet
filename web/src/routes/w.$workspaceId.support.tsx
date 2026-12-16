import {
  type Customer,
  type Desk,
  type Order,
  money,
  request,
} from "#/lib/support";
import { ActionSettings } from "#/components/support/Actions";
import { Reports } from "#/components/support/Reports";
import { Tickets } from "#/components/support/Tickets";
import { createFileRoute, Link } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import { Button, Card, Problem } from "#/components/ui";

export const Route = createFileRoute("/w/$workspaceId/support")({
  ssr: false,
  head: () => ({ meta: [{ title: "Support · yaklet" }] }),
  component: Support,
});
function Support() {
  const { workspace, me } = Route.useRouteContext();
  return <DeskView key={workspace.id + me.user.id} workspace={workspace.id} />;
}
function OrderLookup({
  workspace,
  customer,
  suggestion,
}: {
  workspace: string;
  customer: Customer;
  suggestion: string;
}) {
  const [order, setOrder] = useState<Order>();
  const [id, setId] = useState(suggestion);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  async function lookup() {
    setBusy(true);
    setOrder(undefined);
    setError("");
    try {
      setOrder(
        await request<Order>(workspace, {
          action: "order",
          customer: customer.id,
          query: id.trim(),
        }),
      );
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Card className="space-y-4">
      <form
        className="flex flex-wrap items-center gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          void lookup();
        }}
      >
        <div className="mr-auto">
          <h2 className="text-lg font-semibold">Order lookup</h2>
          <p className="text-sm text-ink-soft">
            Check fulfillment for {customer.name ?? customer.id} · {customer.id}
          </p>
        </div>
        <input
          className="min-h-10 w-44 max-w-full rounded-lg border border-field px-3 text-sm"
          aria-label="Order ID"
          required
          maxLength={96}
          disabled={busy}
          placeholder="Order ID"
          value={id}
          onChange={(e) => {
            setOrder(undefined);
            setError("");
            setId(e.target.value);
          }}
        />
        <Button busy={busy} disabled={!id.trim()}>
          {order ? "Refresh order" : "Fetch order"}
        </Button>
      </form>
      {error && <Problem>{error}</Problem>}
      {order && (
        <div className="flex flex-wrap items-center gap-3 rounded-lg bg-blue-wash p-4 text-sm">
          <strong>{order.id}</strong>
          <span className="rounded-full bg-blue-tint px-3 py-1 font-semibold text-blue-deep capitalize">
            {order.status}
          </span>
          {order.carrier && <span>{order.carrier}</span>}
          <span className="ml-auto text-ink-soft">
            {order.source} · Checked{" "}
            {new Date(order.checked_ms).toLocaleTimeString()}
          </span>
        </div>
      )}
    </Card>
  );
}
function DeskView({ workspace }: { workspace: string }) {
  const [view, setView] = useState("Tickets");
  const [desk, setDesk] = useState<Desk>();
  const [error, setError] = useState("");
  const [term, setTerm] = useState("");
  const [busy, setBusy] = useState(false);
  const generation = useRef(0);
  async function load(query = "", action = "list") {
    const n = ++generation.current;
    setBusy(true);
    setTerm(query);
    setError("");
    setDesk(undefined);
    try {
      const d = await request<Desk>(workspace, { action, query });
      if (n === generation.current) setDesk(d);
    } catch (e) {
      if (n === generation.current) setError((e as Error).message);
    } finally {
      if (n === generation.current) setBusy(false);
    }
  }
  useEffect(() => {
    void load();
    return () => {
      generation.current++;
    };
  }, [workspace]);
  const access = (collection: string, title: string) => (
    <Link
      className="inline-flex min-h-7 items-center text-xs text-ink-soft hover:text-ink"
      to="/w/$workspaceId/knowledge"
      params={{ workspaceId: workspace }}
      search={{ collection }}
    >
      {title} ↗
    </Link>
  );
  return (
    <div
      data-desk
      className="mx-auto max-w-6xl px-4 pt-4 pb-10 text-ink wrap-anywhere md:px-7 md:pt-5"
    >
      <header className="mb-2 flex flex-wrap items-center gap-x-3 gap-y-1">
        <h1 className="text-lg font-semibold">Support</h1>
        {desk && (
          <span className="text-xs font-medium text-ink-soft">
            {desk.mode === "demo" ? "Simulated data" : "Stripe test mode"}
          </span>
        )}
        <div className="flex flex-wrap items-center gap-4 sm:ml-auto">
          {desk?.manage && access("support_desk", "Customer access")}
          {desk?.billing && access("support_billing", "Payment access")}
        </div>
      </header>
      {!desk?.setup && (
        <nav className="mb-3 flex flex-wrap justify-between gap-x-1 border-b border-line sm:justify-start sm:gap-5">
          {[
            "Tickets",
            "Customers & payments",
            "Reports",
            ...(desk?.manage ? ["Actions"] : []),
          ].map((tab) => (
            <button
              key={tab}
              aria-pressed={tab === view}
              className={
                "min-h-9 cursor-pointer border-b-2 text-[13px] font-medium hover:text-ink " +
                (tab === view
                  ? "border-ink text-ink"
                  : "border-transparent text-ink-soft")
              }
              onClick={() => {
                setView(tab);
                if (tab !== "Reports") void load();
              }}
            >
              {tab === "Customers & payments" ? (
                <>
                  Customers
                  <span className="max-sm:sr-only"> &amp; payments</span>
                </>
              ) : (
                tab
              )}
            </button>
          ))}
        </nav>
      )}
      {error && <Problem>{error}</Problem>}
      {desk?.setup ? (
        <Card className="max-w-xl space-y-4 md:p-7">
          <h2 className="text-xl font-bold">Open a private support desk</h2>
          <p>
            Only you have access at first. Grant customer and payment access
            separately in Knowledge.
          </p>
          <Button onClick={() => load("", "setup")}>
            {desk.mode === "demo"
              ? "Start sample workspace"
              : "Enable test events"}
          </Button>
        </Card>
      ) : view === "Actions" ? (
        <ActionSettings workspace={workspace} />
      ) : view === "Reports" ? (
        <Reports workspace={workspace} />
      ) : view === "Tickets" ? (
        desk ? (
          <Tickets desk={desk} workspace={workspace} refresh={() => load()} />
        ) : busy ? (
          <p>Opening queue…</p>
        ) : null
      ) : (
        <>
          <form
            className="mb-5 flex flex-wrap items-center gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              void load(term);
            }}
          >
            <input
              type="search"
              aria-label="Find a customer"
              className="min-h-10 min-w-48 flex-1 rounded-lg border border-field bg-paper px-3"
              placeholder={
                desk?.billing
                  ? "Name, email, customer ID, payment ID or order ID"
                  : "Name, email or customer ID"
              }
              value={term}
              onChange={(e) => setTerm(e.target.value)}
            />
            <Button busy={busy}>Search</Button>
            <Button type="button" variant="plain" onClick={() => load()}>
              Show all
            </Button>
          </form>
          {desk && (
            <div className="space-y-5">
              {desk.customers.length === 1 && (
                <OrderLookup
                  key={desk.customers[0].id}
                  workspace={workspace}
                  customer={desk.customers[0]}
                  suggestion={
                    desk.payments.find(
                      (p) => p.customer === desk.customers[0].id && p.order,
                    )?.order ?? ""
                  }
                />
              )}
              <div className="grid items-start gap-5 grid-cols-1 md:grid-cols-[minmax(225px,1fr)_minmax(0,2fr)]">
                <Card className="space-y-3">
                  <h2 className="text-lg font-semibold">Customers</h2>
                  {!desk.customers.length && <p>No matching customers.</p>}
                  {desk.customers.map((c) => (
                    <button
                      type="button"
                      key={c.id}
                      onClick={() => load(c.id)}
                      className="block w-full cursor-pointer rounded-md px-2 py-1.5 text-left wrap-anywhere hover:bg-ground"
                    >
                      <strong className="block text-sm">
                        {c.name || c.id}
                      </strong>
                      <span className="block text-sm text-ink-soft">
                        {c.email}
                      </span>
                      <span className="font-mono text-xs text-blue">
                        {c.id}
                      </span>
                    </button>
                  ))}
                </Card>
                {desk.billing ? (
                  <Card>
                    <h2 className="text-lg font-semibold">Payment events</h2>
                    <p className="mt-1 mb-4 text-sm text-ink-soft">
                      Latest 100 Stripe events · One payment can have multiple
                      events.
                    </p>
                    {!desk.payments.length && <p>No matching events.</p>}
                    {desk.payments.map((p) => (
                      <div
                        key={p.event}
                        className="flex flex-wrap items-center gap-3 border-t border-blue-tint py-4"
                      >
                        <div className="min-w-28 flex-1">
                          <div className="font-semibold">
                            {p.order ?? "No order"}
                          </div>
                          <button
                            className="cursor-pointer text-sm text-blue"
                            onClick={() => load(p.customer)}
                          >
                            {p.customer}
                          </button>
                        </div>
                        <div className="min-w-28 flex-1 text-sm">
                          <div className="font-mono text-xs">{p.id}</div>
                          <time className="text-xs text-ink-soft">
                            {new Date(p.created * 1000).toLocaleString(
                              undefined,
                              {
                                month: "short",
                                day: "numeric",
                                hour: "numeric",
                                minute: "2-digit",
                              },
                            )}
                          </time>
                        </div>
                        <span
                          className={
                            "rounded-full px-2.5 py-1 text-xs font-semibold " +
                            (p.status === "succeeded"
                              ? "bg-emerald-50 text-emerald-800"
                              : p.status === "processing"
                                ? "bg-amber-50 text-amber-800"
                                : "bg-rose-50 text-rose-800")
                          }
                        >
                          {p.status.replace("_", " ")}
                        </span>
                        <strong className="min-w-24 text-right text-sm tabular-nums">
                          {money(p)}
                        </strong>
                      </div>
                    ))}
                  </Card>
                ) : (
                  <Card>Payment events require separate access.</Card>
                )}
              </div>
            </div>
          )}
        </>
      )}
    </div>
  );
}
