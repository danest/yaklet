# Support

Open **Support** in the web sidebar as an owner or admin. In local development
with no SUPPORT_WORKSPACE setting, **Start sample workspace** loads fictional
customers and payment events. Data is stored separately from chat and Knowledge.
Selecting a customer searches by ID. Search also accepts partial names, exact
email addresses, payment IDs and order IDs. Choose **Show all** to reset.

Setup creates two restricted Knowledge collections. Their permissions govern
the corresponding Support records too. Only the initializer has access at first.
Use **Customer access → Manage access** to grant customer visibility.
Payment history requires both that grant and **Payment access**. Granting an
agent access may send results to the model provider. Review those grants first.
Managers should add a second manager to keep the collections recoverable.

## Receive Stripe test events

Set the API Worker's SUPPORT_WORKSPACE to one workspace ID and configure
STRIPE_WEBHOOK_SECRET as a Worker secret with that endpoint's signing secret.
Use a test-only Stripe destination pointing to the API host at
`POST /events/{workspace}/stripe`. Enable Support before subscribing. Use
[Stripe's snapshot webhook format](https://docs.stripe.com/webhooks) and select
customer.created, customer.updated, customer.deleted, payment_intent.succeeded,
payment_intent.payment_failed, payment_intent.processing and payment_intent.canceled.

Only test-mode events with a valid raw-body signature within five minutes
are accepted. Retries use the same event ID. Anonymous payments are skipped.
Include metadata.order_id to associate a PaymentIntent with an order.
The feed displays event history, including failed attempts. Amount is the
PaymentIntent amount in minor units, not a balance, refund, or settlement total.
Do not infer final state from delivery order. Profiles use event creation time
with receipt order to break ties and deletion taking precedence.

Demo and test data use separate rows with the same grants. Only enable a test
source after checking both access lists. Data persists in workspace SQLite.
Deleted customer profiles disappear from lookup, but history is retained.
Up to 100 matches per list are returned. There is no automated retention job,
live Stripe processing, balance reconciliation or card handling. Use synthetic
records only. The development server allows test sign-in and shared mail.

Run `worker-build --release` in crates/server and then `node test/support.mjs`
in web. The tests use disposable state and local signatures.

## Look up an order

Select a customer on the web and enter an order ID. Every fetch checks the
customer ID on the order. Demo mode simulates fulfillment locally.
For an external test system, set ORDERS_BASE_URL to an HTTPS collection path
like https://orders.example.test/v1/orders and install ORDERS_TOKEN as an API
Worker secret for the configured workspace. Use a read-only sandbox token.
The server sends a fresh GET to that path plus /{order_id} with bearer
authorization. Use plain letters, digits, hyphens and underscores in IDs.
The API should return a response of at most 32 KiB like this.

```json
{"id":"YS-1042","customer_id":"cus_mira","status":"shipped","carrier":"Parcel Express"}
```

Supported statuses are received, processing, packed, shipped, delivered,
canceled, returned and delayed. Carrier is optional. Only these fields and
the check time and source reach the caller. No order is cached. The check
time records when the API answered, not when a shipment changed. Redirects,
timeouts over six seconds, mismatched IDs and unknown statuses fail closed.

For a desktop agent, enable Read in Knowledge → Your agents. Grant both
the owner and the named agent access to Support · Customers. Add the
corresponding payment grants only if needed. In a direct chat ask the agent
to use `support_customer` with the exact customer ID and `support_order`
with both customer and order IDs. For example, ask “Check cus_mira and order
YS-1042. What happened to each payment attempt and has it shipped? Cite the
check time.” The agent can only read through these tools. A model provider
may receive this data. Never use real customer data in the demo.

## From a customer request to a reply

In **Tickets**, select **Load sample tickets** in an empty development
queue, or **New ticket** for a manual request. Open T-412 and choose
**Check customer & order**. Review the customer, the order match and
the payment attempts. **Prepare reply** creates a local editable template.
It does not call a model, send anything, or store the reply with the ticket.
**Copy request for agent DM** gives you a prompt for an authorized agent.
Its `support_ticket` tool takes one ticket ID. The agent can retrieve the
linked customer and order separately, then write a draft in the DM.

Customer collection readers can see ticket text. Keep sensitive details
out of it. Editors can create, resolve, mark waiting and reopen tickets.
A change records the actor and time, requires the current version and
preserves up to 100 changes. Refresh the queue for new tickets. Search by
exact ticket, order or customer ID. The queue shows up to 100 results.

### Connect a ticket source

On the configured API workspace set a separate TICKETS_WEBHOOK_SECRET
Worker secret. A trusted integration can POST synthetic requests to
`/events/{workspace}/tickets` with a JSON body like this one.

```json
{"id":"T-412","customer":"cus_mira","order":"YS-1042","subject":"Was I charged twice?","message":"Please check the two attempts and shipment."}
```

Use a Yaklet-Signature header of `t=<unix seconds>,v1=<lowercase hex>`.
Compute HMAC-SHA256 using the ticket secret over the decimal timestamp,
a period and the unmodified request bytes. Sign each delivery within five
minutes. Retries with the same ID and content are idempotent. A conflicting
ID returns 409. Only the five documented fields are allowed. Supply trusted
customer and order IDs from your backend. Do not expose signing keys to
customers or use a public browser to sign requests.

## Reports and verification

Select **Reports** to see ticket counts by current status or intake source
and switch between donut and bar charts. Choose a rolling 24 hours, 7 days,
30 days, or all time. Tickets use creation time and payments use the Stripe
event time. **Refresh** runs the aggregate queries again across the whole
period, even if a list only shows the latest 100. Identical Stripe event IDs
count once. Each distinct event counts separately, even for the same payment.

In the authorized private chat ask “Use support_report for the last seven days.
Make a text chart of tickets by status. If allowed, show payment events
separately.” The tool takes a period of "1", "7", "30" or "all". It returns
counts and a check time. Payment counts require both grants for the person
and the agent. The return value is null for a restricted series.

Run `npm run test:worker` in web to build the Worker and run all integration
suites. For just the three sample customer journeys and their dashboard,
run `node test/support-demo.mjs` after building the Worker. For the signed
receivers and a changing simulated HTTPS order service, use
`node test/support.mjs`. Both use throwaway workspaces.
