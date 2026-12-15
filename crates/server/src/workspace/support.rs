//! Customer records are separate from chat, export and full-text Knowledge.
use super::*;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use yaklet_protocol::knowledge::{Context, Permission};

const DESK: &str = "support_desk";
const BILLING: &str = "support_billing";
pub(super) fn init(sql: &SqlStorage) {
    tickets::init(sql);
    actions::init(sql);
    sql.exec("CREATE TABLE IF NOT EXISTS support_events(
        mode TEXT NOT NULL,event TEXT NOT NULL,created INTEGER NOT NULL,
        customer TEXT NOT NULL, kind TEXT NOT NULL, object TEXT NOT NULL,
        summary TEXT NOT NULL, PRIMARY KEY(mode,event));
        CREATE INDEX IF NOT EXISTS support_by_customer ON support_events(mode,customer,kind,created DESC);
        CREATE INDEX IF NOT EXISTS support_recent ON support_events(mode,kind,created DESC);",None).expect("create support events");
}

#[derive(Deserialize)]
pub(super) struct Query {
    action: String,
    #[serde(default)]
    query: String,
    agent: Option<Context>,
    #[serde(default)]
    customer: String,
    ticket: Option<tickets::Input>,
    status: Option<String>,
    base: Option<u32>,
    buttons: Option<actions::Buttons>,
    approval: Option<actions::Approval>,
}

fn invalid() -> Failure {
    Failure(400, "Invalid support event.".into())
}
fn denied() -> Failure {
    Failure(
        403,
        "Request access to the restricted Support collection.".into(),
    )
}
fn identifier(s: &str) -> bool {
    s.len() <= 96 && crate::plain(s)
}

pub(super) fn signed(raw: &[u8], signature: &str, key: &str, now: i64) -> bool {
    if key.is_empty() || signature.len() > 2048 {
        return false;
    }
    let mut fields = signature.split(',').map(str::trim);
    let Some(t) = fields.clone().find_map(|f| f.strip_prefix("t=")) else {
        return false;
    };
    if !t.parse::<i64>().is_ok_and(|n| now.abs_diff(n) <= 300) {
        return false;
    }
    let Ok(mut mac) = Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes()) else {
        return false;
    };
    mac.update(t.as_bytes());
    mac.update(b".");
    mac.update(raw);
    let signature = hex(&mac.finalize().into_bytes());
    fields.any(|f| {
        f.strip_prefix("v1=")
            .is_some_and(|v| crate::same(&signature, v))
    })
}

impl Workspace {
    fn support_mode(&self) -> Api<&'static str> {
        if let Ok(id) = self.env.var("SUPPORT_WORKSPACE") {
            if self.workspace_name()?.as_deref() == Some(id.to_string().as_str()) {
                return Ok("test");
            }
        } else if dev_tools(&self.env) {
            return Ok("demo");
        }
        fail(404, "Support is not configured for this workspace.")
    }

    pub(super) async fn support_event(&self, req: &mut Request, ticket: bool) -> Api<Response> {
        let mode = self.support_mode()?;
        let (secret, header) = if ticket {
            ("TICKETS_WEBHOOK_SECRET", "Yaklet-Signature")
        } else {
            ("STRIPE_WEBHOOK_SECRET", "Stripe-Signature")
        };
        let key = self.env.secret(secret).map_err(|_| denied())?;
        let signature = req.headers().get(header)?.unwrap_or_default();
        let raw = read_body_up_to(req, crate::MAX_APP_CALL_BYTES).await?;
        if mode != "test" || !signed(&raw, &signature, &key.to_string(), now_ms() / 1000) {
            return fail(400, "Invalid webhook signature.");
        }
        if !self.desk_ready()? {
            return fail(409, "Initialize Support before subscribing.");
        }
        if ticket {
            let input = serde_json::from_slice(&raw).map_err(|_| invalid())?;
            self.new_ticket(mode, input, "webhook")?;
            return json(&json!({"received":true}));
        }
        let event: Value = serde_json::from_slice(&raw).map_err(|_| invalid())?;
        self.ingest(mode, &event)?;
        json(&json!({"received":true}))
    }

    // Only an allowlist leaves the request. No card, address, secret, metadata
    // map, raw provider payload or provider error messages enter storage.
    fn ingest(&self, mode: &str, e: &Value) -> Api<()> {
        if e["livemode"] != false {
            return fail(400, "Only test events are accepted.");
        }
        let id = e["id"]
            .as_str()
            .filter(|s| identifier(s) && s.starts_with("evt_"))
            .ok_or_else(invalid)?;
        let created = e["created"]
            .as_i64()
            .filter(|v| (1..=now_ms() / 1000 + 300).contains(v))
            .ok_or_else(invalid)?;
        let event = e["type"].as_str().ok_or_else(invalid)?;
        let o = &e["data"]["object"];
        let field = |name: &str| {
            o[name]
                .as_str()
                .filter(|s| s.len() <= 160 && !s.chars().any(char::is_control))
        };
        let (kind, customer, summary) = match event {
            "customer.created" | "customer.updated" | "customer.deleted" => {
                let customer = field("id").ok_or_else(invalid)?;
                let removed = event == "customer.deleted";
                (
                    "profile",
                    customer,
                    json!({"id":customer,"deleted":removed,
                    "name":if removed{None}else{field("name")},"email":if removed{None}else{field("email")}}),
                )
            }
            "payment_intent.succeeded"
            | "payment_intent.payment_failed"
            | "payment_intent.processing"
            | "payment_intent.canceled" => {
                // Stripe also allows anonymous payments. There is no customer to attach these to.
                let Some(customer) = field("customer") else {
                    return Ok(());
                };
                let payment = field("id")
                    .filter(|s| identifier(s) && s.starts_with("pi_"))
                    .ok_or_else(invalid)?;
                let amount = o["amount"]
                    .as_u64()
                    .filter(|n| *n <= 99_999_999)
                    .ok_or_else(invalid)?;
                let currency = field("currency")
                    .filter(|v| v.len() == 3 && v.bytes().all(|b| b.is_ascii_lowercase()))
                    .ok_or_else(invalid)?;
                let order = o["metadata"]["order_id"].as_str().filter(|s| identifier(s));
                (
                    "payment",
                    customer,
                    json!({"id":payment,"customer":customer,"order":order,
                    "amount":amount,"currency":currency,"status":event.trim_start_matches("payment_intent."),"created":created,"event":id}),
                )
            }
            _ => return Ok(()),
        };
        if !identifier(customer) || !customer.starts_with("cus_") {
            return Err(invalid());
        }
        self.sql.exec("INSERT OR IGNORE INTO support_events(mode,event,created,customer,kind,object,summary) VALUES(?,?,?,?,?,?,?)",
            vec![mode.into(),id.into(),created.into(),customer.into(),kind.into(),summary["id"].as_str().ok_or_else(invalid)?.into(),summary.to_string().into()])?;
        Ok(())
    }

    fn desk_ready(&self) -> Api<bool> {
        Ok(self.count("SELECT COUNT(*) AS n FROM knowledge_collections WHERE id IN ('support_desk','support_billing')",vec![])?==2)
    }

    fn seed_support(&self) -> Api<()> {
        let now = now_ms() / 1000;
        for (i, (suffix, name, email)) in [
            ("mira", "Mira Patel", "mira@example.test"),
            ("jon", "Jon Ellis", "jon@example.test"),
            ("sana", "Sana Brooks", "sana@example.test"),
            ("leo", "Leo Santos", "leo@example.test"),
        ]
        .iter()
        .enumerate()
        {
            self.ingest("demo",&json!({"id":format!("evt_{suffix}"),"type":"customer.created","created":now-86400-i as i64,"livemode":false,
                "data":{"object":{"id":format!("cus_{suffix}"),"name":name,"email":email}}}))?;
        }
        for (i, (suffix, order, amount, status, minutes)) in [
            ("mira", "YS-1042", 8900, "succeeded", 18),
            ("mira", "YS-1042", 8900, "payment_failed", 21),
            ("jon", "YS-1041", 5400, "processing", 65),
            ("sana", "YS-1038", 12400, "succeeded", 120),
            ("leo", "YS-1036", 3200, "succeeded", 290),
        ]
        .iter()
        .enumerate()
        {
            self.ingest("demo",&json!({"id":format!("evt_pay_{i}"),"type":format!("payment_intent.{status}"),"created":now-60*minutes,"livemode":false,
                "data":{"object":{"id":format!("pi_demo_{i}"),"customer":format!("cus_{suffix}"),"amount":amount,"currency":"usd","metadata":{"order_id":order}}}}))?;
        }
        Ok(())
    }

    fn support_rows(&self, statement: &str, mode: &str, term: &str) -> Api<Vec<Value>> {
        self.sql
            .exec(statement, vec![mode.into(), term.into()])?
            .to_array::<ValueRow>()?
            .into_iter()
            .map(|r| serde_json::from_str(&r.value).map_err(|_| invalid()))
            .collect()
    }

    // Aggregate in SQL independently of the 100-row display limit. No
    // customer identifiers or free-form ticket text enter a report.
    fn support_report(&self, mode: &str, period: &str, billing: bool) -> Api<Response> {
        let checked = now_ms();
        let since = match period {
            "1" | "7" | "30" => {
                checked - period.parse::<i64>().map_err(|_| invalid())? * 86_400_000
            }
            "all" => 0,
            _ => return fail(400, "Choose 1, 7 or 30 days, or all history."),
        };
        #[derive(Deserialize)]
        struct Bucket {
            label: String,
            n: i64,
        }
        let counts = |statement: &str, cutoff: i64| -> Api<Value> {
            let rows = self
                .sql
                .exec(statement, vec![mode.into(), cutoff.into()])?
                .to_array::<Bucket>()?;
            Ok(Value::Object(
                rows.into_iter()
                    .map(|r| (r.label, Value::from(r.n)))
                    .collect(),
            ))
        };
        let tickets = counts(
            "SELECT status AS label,COUNT(*) AS n FROM support_tickets
            WHERE mode=? AND created>=? GROUP BY status",
            since,
        )?;
        let sources = counts(
            "SELECT source AS label,COUNT(*) AS n FROM support_tickets
            WHERE mode=? AND created>=? GROUP BY source",
            since,
        )?;
        let payments = if billing {
            counts(
                "SELECT json_extract(summary,'$.status') AS label,COUNT(*) AS n FROM support_events
                WHERE mode=? AND created>=? AND kind='payment' GROUP BY label",
                (since + 999) / 1000,
            )?
        } else {
            Value::Null
        };
        json(
            &json!({"tickets":tickets,"sources":sources,"payment_events":payments,"since_ms":since,"checked_ms":checked,"mode":mode}),
        )
    }

    pub(super) async fn support(&self, caller: &Identity, q: Query) -> Api<Response> {
        let mode = self.support_mode()?;
        let admin = caller.role.unwrap_or_default().manages_people() && q.agent.is_none();
        if !self.desk_ready()? {
            if !admin {
                return Err(denied());
            }
            if q.action == "setup" {
                let grants = json!({&caller.user_id:"manage"}).to_string();
                self.sql.exec("INSERT INTO knowledge_collections(id,name,version,grants) VALUES
                  ('support_desk','Support · Customers',1,?1),('support_billing','Support · Payments',1,?1)",vec![grants.into()])?;
                if mode == "demo" {
                    self.seed_support()?
                }
            } else {
                return json(&json!({"setup":true,"mode":mode}));
            }
        }
        let scopes = self.support_grants(caller, q.agent.clone())?;
        let desk = scopes.iter().find(|c| c.id == DESK).ok_or_else(denied)?;
        let billing = scopes.iter().any(|c| c.id == BILLING);
        let term = q.query.trim();
        if term.len() > 160 || term.chars().any(char::is_control) {
            return fail(400, "Use a shorter search.");
        }
        if matches!(
            q.action.as_str(),
            "ticket" | "create_ticket" | "set_status" | "sample_tickets"
        ) {
            return self.ticket_request(caller, mode, desk.permission, q);
        }
        if matches!(
            q.action.as_str(),
            "actions" | "configure_actions" | "execute_action"
        ) {
            let payments = scopes
                .iter()
                .find(|c| c.id == BILLING)
                .map(|c| c.permission);
            return self
                .action_request(caller, mode, desk.permission, payments, q)
                .await;
        }
        if q.action == "report" {
            return self.support_report(mode, term, billing);
        }
        if q.action == "order" {
            if !identifier(term) || !identifier(&q.customer) || !q.customer.starts_with("cus_") {
                return fail(400, "Specify an order and a customer ID.");
            }
            let order = self.lookup_order(mode, term, &q.customer).await?;
            // A grant or the DM can change while the external request is in flight.
            if !self
                .support_grants(caller, q.agent)?
                .iter()
                .any(|c| c.id == DESK)
            {
                return Err(denied());
            }
            return json(&order);
        }
        let specific = q.action == "customer";
        if specific && !(identifier(term) && term.starts_with("cus_")) {
            return fail(400, "Use the exact customer ID.");
        }
        if !specific && (!matches!(q.action.as_str(), "list" | "setup") || q.agent.is_some()) {
            return Err(denied());
        }
        let mut customers=self.support_rows("WITH profiles AS (
          SELECT summary AS value,created,customer,ROW_NUMBER() OVER(PARTITION BY customer ORDER BY json_extract(summary,'$.deleted') DESC,created DESC,rowid DESC) AS pos
          FROM support_events WHERE mode=?1 AND kind='profile')
          SELECT value FROM profiles WHERE pos=1 AND NOT json_extract(value,'$.deleted')
          AND (?2='' OR customer=?2 OR lower(json_extract(value,'$.email'))=lower(?2)
          OR instr(lower(json_extract(value,'$.name')),lower(?2))>0)
          ORDER BY created DESC,customer LIMIT 100",mode,term)?;
        let mut payments = if billing {
            self.support_rows("SELECT summary AS value FROM support_events
          WHERE mode=?1 AND kind='payment' AND (?2='' OR customer=?2 OR object=?2 OR json_extract(summary,'$.order')=?2)
          ORDER BY created DESC,event LIMIT 100",mode,term)?
        } else {
            vec![]
        };
        if specific {
            customers.retain(|c| c["id"] == term);
            payments.retain(|p| p["customer"] == term);
            if customers.is_empty() {
                return fail(404, "Customer unavailable.");
            }
            return json(
                &json!({"mode":mode,"customer":customers[0],"payment_access":billing,"payment_events":payments,"source":"Stripe event history","checked_ms":now_ms()}),
            );
        }
        let tickets = self.ticket_list(mode, term)?;
        json(
            &json!({"tickets":tickets,"mode":mode,"customers":customers,"payments":payments,"billing":billing,
            "manage":desk.permission==Permission::Manage,"edit":matches!(desk.permission,Permission::Manage|Permission::Edit)}),
        )
    }
}

mod actions;
mod orders;
mod tickets;
