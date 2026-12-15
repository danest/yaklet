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
