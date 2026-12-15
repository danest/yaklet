//! Human-confirmed support operations. Only the deployment selects the destination.
use super::*;
use futures_util::future::{Either, select};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::time::Duration;

pub(super) fn init(sql: &SqlStorage) {
    sql.exec(
        "CREATE TABLE IF NOT EXISTS support_buttons(
        mode TEXT PRIMARY KEY, version INTEGER NOT NULL, buttons TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS support_receipts(
        key TEXT PRIMARY KEY, mode TEXT NOT NULL,ticket TEXT NOT NULL,kind TEXT NOT NULL,
        actor TEXT NOT NULL, stamp INTEGER NOT NULL, state TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS receipts_by_ticket ON support_receipts(mode,ticket,stamp DESC);",
        None,
    )
    .expect("create support actions");
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Buttons {
    version: u32,
    check: bool,
    reply: bool,
    task: bool,
    refund: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Approval {
    kind: String,
    preview: String,
    confirmed: bool,
    #[serde(default)]
    text: String,
}

fn hash(value: &Value) -> String {
    hex(&Sha256::digest(value.to_string().as_bytes()))
}

fn editable(permission: Permission) -> bool {
    matches!(permission, Permission::Manage | Permission::Edit)
}

struct Connector {
    url: Url,
    token: String,
}

impl Workspace {
    fn action_connector(&self) -> Option<Connector> {
        let url = Url::parse(&self.env.var("SUPPORT_ACTIONS_URL").ok()?.to_string()).ok()?;
        let token = self.env.secret("SUPPORT_ACTIONS_TOKEN").ok()?.to_string();
        if url.scheme() != "https"
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || token.trim().is_empty()
            || token.chars().any(char::is_control)
        {
            return None;
        }
        Some(Connector { url, token })
    }

    fn buttons(&self, mode: &str) -> Api<Buttons> {
        let row = self
            .sql
            .exec(
                "SELECT buttons AS value FROM support_buttons WHERE mode=?",
                vec![mode.into()],
            )?
            .to_array::<ValueRow>()?
            .pop();
        let demo = mode == "demo";
        match row {
            Some(r) => serde_json::from_str(&r.value).map_err(|_| invalid()),
            None => Ok(Buttons {
                version: 0,
                check: true,
                reply: demo,
                task: demo,
                refund: demo,
            }),
        }
    }

    // Require one unambiguous successful PaymentIntent. The receiving system
    // must still verify the current refundable balance before acting.
    fn refund_candidate(&self, mode: &str, customer: &str, order: &str) -> Api<Option<Value>> {
        let mut rows=self.sql.exec("WITH ranked AS (
            SELECT summary,object,ROW_NUMBER() OVER(PARTITION BY object ORDER BY created DESC,rowid DESC) AS pos
            FROM support_events WHERE mode=?1 AND kind='payment' AND customer=?2)
            SELECT summary AS value FROM ranked WHERE pos=1 AND json_extract(summary,'$.order')=?3
            AND json_extract(summary,'$.status')='succeeded' AND json_extract(summary,'$.amount')>0 LIMIT 2",
            vec![mode.into(),customer.into(),order.into()])?.to_array::<ValueRow>()?;
        if rows.len() != 1 {
            return Ok(None);
        }
        serde_json::from_str(&rows.remove(0).value)
            .map(Some)
            .map_err(|_| invalid())
    }

    pub(super) async fn action_request(
        &self,
        caller: &Identity,
        mode: &str,
        desk: Permission,
        billing: Option<Permission>,
        q: Query,
    ) -> Api<Response> {
        if q.agent.is_some() {
            return Err(denied());
        }
        let demo = mode == "demo";
        let connector = if demo { None } else { self.action_connector() };
        let ready = demo || connector.is_some();
        let mut buttons = self.buttons(mode)?;
        let manage = desk == Permission::Manage;
        let finance = billing.is_some_and(editable);
        if q.action == "configure_actions" {
            if !manage {
                return Err(denied());
            }
            let mut next = q.buttons.ok_or_else(invalid)?;
            if next.version != buttons.version {
                return fail(409, "Buttons changed. Refresh settings.");
            }
            if next.refund != buttons.refund && billing != Some(Permission::Manage) {
                return Err(denied());
            }
            next.version += 1;
            self.sql.exec(
                "INSERT INTO support_buttons(mode,version,buttons) VALUES(?,?,?)
              ON CONFLICT(mode) DO UPDATE SET buttons=excluded.buttons,version=excluded.version",
                vec![
                    mode.into(),
                    i64::from(next.version).into(),
                    json!(next).to_string().into(),
                ],
            )?;
            buttons = next;
        }
        let mut view = json!({"mode":mode,"ready":ready,"buttons":buttons,"edit":editable(desk),
            "manage":manage,"manage_refund":billing==Some(Permission::Manage),"finance":finance});
        if q.action == "configure_actions" || (q.action == "actions" && q.query.is_empty()) {
            return json(&view);
        }
        let id = q.query.trim();
        let entry = self
            .support_rows(&format!("{} AND id=?2", tickets::SELECT), mode, id)?
            .pop()
            .ok_or_else(|| Failure(404, "Ticket unavailable.".into()))?;
        let ticket = &entry["ticket"];
        let customer = ticket["customer"].as_str().ok_or_else(invalid)?;
        let order = ticket["order"].as_str().ok_or_else(invalid)?;
        let profile=self.support_rows("SELECT summary AS value FROM support_events WHERE mode=?1 AND customer=?2 AND kind='profile'
            ORDER BY json_extract(summary,'$.deleted') DESC,created DESC,rowid DESC LIMIT 1",mode,customer)?
            .pop().filter(|p|p["deleted"]==false);
        let refund = if finance && buttons.refund && profile.is_some() {
            self.refund_candidate(mode, customer, order)?
        } else {
            None
        };
        let preview = hash(&json!([
            mode,
            connector.as_ref().map(|c| c.url.as_str()),
            buttons,
            entry,
            profile,
            refund
        ]));
        if q.action == "actions" {
            let sql = if finance { "" } else { " AND kind!='refund'" };
            let receipts=self.support_rows(&format!("SELECT json_object('kind',kind,'actor',actor,'stamp',stamp,'state',state) AS value
                FROM support_receipts WHERE mode=?1 AND ticket=?2{sql} ORDER BY stamp DESC LIMIT 8"),mode,id)?;
            view["entry"] = entry;
            view["profile"] = json!(profile);
            view["refund"] = json!(refund);
            view["preview"] = json!(preview);
            view["receipts"] = json!(receipts);
            return json(&view);
        }
        let a = q.approval.ok_or_else(invalid)?;
        if !editable(desk)
            || !match a.kind.as_str() {
                "reply" => buttons.reply,
                "task" => buttons.task,
                "refund" => buttons.refund && finance,
                _ => false,
            }
        {
            return Err(denied());
        }
        if !a.confirmed {
            return fail(400, "Review and confirm this action.");
        }
        if !ready || profile.is_none() || a.preview != preview {
            return fail(
                409,
                "The destination or records changed. Refresh and review again.",
            );
        }
        let mut payload = json!({"action":a.kind,"ticket_id":id,"customer_id":customer,"order_id":order,"mode":mode});
        let workspace = self.workspace_name()?;
        let key = if a.kind == "refund" {
            let payment = refund.ok_or_else(|| {
                Failure(409, "No unique successful payment for this order.".into())
            })?;
            if !a.text.is_empty() {
                return Err(invalid());
            }
            payload["payment_intent_id"] = payment["id"].clone();
            payload["amount"] = payment["amount"].clone();
            payload["currency"] = payment["currency"].clone();
            hash(&json!([workspace, mode, "refund", payment["id"]]))
        } else {
            let text = a.text.trim();
            if text.is_empty() || text.len() > 8000 || text.contains('\0') {
                return fail(400, "Enter up to 8,000 bytes of text.");
            }
            payload["text"] = json!(text);
            hash(&json!([workspace, payload]))
        };
        // No await between reviewing the latest state and reserving the key.
        // Retain ambiguous attempts for reconciliation, even across restarts.
        if self.count(
            "SELECT COUNT(*) AS n FROM support_receipts WHERE key=?",
            vec![key.clone().into()],
        )? != 0
        {
            return fail(
                409,
                "Already requested. Check the activity and provider before trying another action.",
            );
        }
        let state = if demo { "simulated" } else { "pending" };
        self.sql.exec("INSERT INTO support_receipts(key,mode,ticket,kind,actor,stamp,state) VALUES(?,?,?,?,?,?,?)",
            vec![key.clone().into(),mode.into(),id.into(),a.kind.clone().into(),caller.user_id.clone().into(),now_ms().into(),state.into()])?;
        if let Some(connector) = connector {
            let accepted = connector.dispatch(&key, &payload).await.unwrap_or(false);
            let state = if accepted { "accepted" } else { "unconfirmed" };
            self.sql.exec(
                "UPDATE support_receipts SET state=? WHERE key=?",
                vec![state.into(), key.into()],
            )?;
            let scopes = self.support_grants(caller, None)?;
            if !scopes
                .iter()
                .any(|c| c.id == DESK && editable(c.permission))
                || (a.kind == "refund"
                    && !scopes
                        .iter()
                        .any(|c| c.id == BILLING && editable(c.permission)))
            {
                return Err(denied());
            }
            if !accepted {
                return fail(
                    502,
                    "Outcome unknown. Check the provider before taking further action.",
                );
            }
        }
        json(&json!({"state":if demo{"simulated"}else{"accepted"}}))
    }
}

impl Connector {
    async fn dispatch(&self, key: &str, payload: &Value) -> Api<bool> {
        let headers = Headers::new();
        headers.set("Authorization", &format!("Bearer {}", self.token))?;
        headers.set("Idempotency-Key", key)?;
        headers.set("Content-Type", "application/json")?;
        let mut init = RequestInit::new();
        init.with_method(Method::Post)
            .with_headers(headers)
            .with_redirect(RequestRedirect::Manual)
            .with_cache(CacheMode::NoStore)
            .with_body(Some(payload.to_string().into()));
        let request = Request::new_with_init(self.url.as_str(), &init)?;
        let controller = AbortController::default();
        let signal = controller.signal();
        let fetch = Fetch::Request(request);
        let work = fetch.send_with_signal(&signal);
        let accepted = match select(
            std::pin::pin!(work),
            std::pin::pin!(Delay::from(Duration::from_secs(6))),
        )
        .await
        {
            Either::Left((Ok(response), _)) => response.status_code() == 204,
            _ => false,
        };
        controller.abort();
        Ok(accepted)
    }
}
