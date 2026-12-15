use super::*;
use serde::Serialize;

pub(super) fn init(sql: &SqlStorage) {
    sql.exec(
        "CREATE TABLE IF NOT EXISTS support_tickets(
      mode TEXT NOT NULL,id TEXT NOT NULL,customer TEXT NOT NULL,order_id TEXT NOT NULL,
      input TEXT NOT NULL,source TEXT NOT NULL,created INTEGER NOT NULL,
      status TEXT NOT NULL,version INTEGER NOT NULL,changes TEXT NOT NULL,
      PRIMARY KEY(mode,id));
      CREATE INDEX IF NOT EXISTS ticket_queue ON support_tickets(mode,status,created DESC);",
        None,
    )
    .expect("create tickets");
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    id: String,
    customer: String,
    order: String,
    subject: String,
    message: String,
}

pub(super) const SELECT:&str="SELECT json_object('ticket',json(input),'source',source,'created_ms',created,
    'status',status,'version',version,'changes',json(changes)) AS value FROM support_tickets WHERE mode=?1";

impl Workspace {
    pub(super) fn new_ticket(&self, mode: &str, t: Input, source: &str) -> Api<()> {
        if !identifier(&t.id)
            || !identifier(&t.customer)
            || !t.customer.starts_with("cus_")
            || !identifier(&t.order)
            || t.subject.trim().is_empty()
            || t.subject.len() > 120
            || t.subject.chars().any(char::is_control)
            || t.message.trim().is_empty()
            || t.message.len() > 2000
            || t.message.contains('\0')
        {
            return fail(
                400,
                "Provide a ticket ID, customer ID, order ID, short subject and request.",
            );
        }
        let payload = json!(t).to_string();
        let prior = self
            .sql
            .exec(
                "SELECT input AS value FROM support_tickets WHERE mode=? AND id=?",
                vec![mode.into(), t.id.clone().into()],
            )?
            .to_array::<ValueRow>()?
            .pop();
        if let Some(old) = prior {
            if old.value == payload {
                return Ok(());
            }
            return fail(409, "That ticket ID already belongs to another request.");
        }
        self.sql.exec("INSERT INTO support_tickets(mode,id,customer,order_id,input,source,created,status,version,changes)
            VALUES(?,?,?,?,?,?,?,'open',1,'[]')",vec![mode.into(),t.id.into(),t.customer.into(),t.order.into(),payload.into(),source.into(),now_ms().into()])?;
        Ok(())
    }

    pub(super) fn ticket_list(&self, mode: &str, term: &str) -> Api<Vec<Value>> {
        self.support_rows(
            &format!(
                "{SELECT} AND (?2='' OR customer=?2 OR order_id=?2 OR id=?2)
            ORDER BY status='resolved',created DESC,id LIMIT 100"
            ),
            mode,
            term,
        )
    }

    pub(super) fn ticket_request(
        &self,
        caller: &Identity,
        mode: &str,
        role: Permission,
        q: Query,
    ) -> Api<Response> {
        if q.action == "ticket" {
            let item = self
                .support_rows(&format!("{SELECT} AND id=?2"), mode, q.query.trim())?
                .pop()
                .ok_or_else(|| Failure(404, "Ticket unavailable.".into()))?;
            return json(&item);
        }
        if q.agent.is_some() || role == Permission::Read {
            return Err(denied());
        }
        match q.action.as_str() {
            "sample_tickets" if mode == "demo" && role == Permission::Manage => {
                for (id, customer, order, subject, message) in [
                    (
                        "T-410",
                        "cus_sana",
                        "YS-1038",
                        "Package not found",
                        "The tracking page says delivered. Can you help me locate the parcel?",
                    ),
                    (
                        "T-411",
                        "cus_jon",
                        "YS-1041",
                        "Can I change the delivery address?",
                        "I moved last week. Has my order already shipped?",
                    ),
                    (
                        "T-412",
                        "cus_mira",
                        "YS-1042",
                        "Was I charged twice?",
                        "I tried checkout twice and see two entries. Can you check the payment and tell me if my order shipped?",
                    ),
                ] {
                    self.new_ticket(
                        mode,
                        Input {
                            id: id.into(),
                            customer: customer.into(),
                            order: order.into(),
                            subject: subject.into(),
                            message: message.into(),
                        },
                        "simulation",
                    )?;
                }
            }
            "create_ticket" => self.new_ticket(mode, q.ticket.ok_or_else(invalid)?, "manual")?,
            "set_status" => {
                let status = q
                    .status
                    .as_deref()
                    .filter(|s| matches!(*s, "open" | "waiting" | "resolved"))
                    .ok_or_else(invalid)?;
                let base = i64::from(q.base.ok_or_else(invalid)?);
                let change = json!({"status":status,"by":caller.name,"by_id":caller.user_id,"at_ms":now_ms()});
                let rows=self.sql.exec("UPDATE support_tickets SET status=?1,version=version+1,
                    changes=json_insert(changes,'$[#]',json(?2)) WHERE mode=?3 AND id=?4 AND version=?5
                    AND status!=?1 AND version<101 RETURNING id AS value",
                    vec![status.into(),change.to_string().into(),mode.into(),q.query.into(),base.into()])?.to_array::<ValueRow>()?;
                if rows.is_empty() {
                    return fail(
                        409,
                        "Ticket changed or reached its history limit. Refresh the queue.",
                    );
                }
            }
            _ => return Err(denied()),
        }
        json(&json!({"saved":true}))
    }
}
