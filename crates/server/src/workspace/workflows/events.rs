//! Incoming events can queue a check. They cannot approve or execute an action.
use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    event: String,
    connector: String,
    record: String,
}

pub(super) fn init(sql: &SqlStorage) {
    sql.exec("CREATE TABLE IF NOT EXISTS workflow_events(mode TEXT,event TEXT,scope TEXT,connector TEXT,record TEXT,received INTEGER,closed INTEGER,PRIMARY KEY(mode,event));
 CREATE INDEX IF NOT EXISTS workflow_queue ON workflow_events(mode,scope,connector,closed,received DESC);",None).expect("workflow events");
}

impl Workspace {
    pub(in crate::workspace) async fn workflow_event(&self, req: &mut Request) -> Api<Response> {
        let cat = self.catalog()?;
        let secret = self
            .env
            .secret("WORKFLOW_WEBHOOK_SECRET")
            .map_err(|_| denied())?;
        let header = req.headers().get("Yaklet-Signature")?.unwrap_or_default();
        let raw = read_body_up_to(req, crate::MAX_APP_CALL_BYTES).await?;
        if cat.mode != "connected"
            || !super::super::support::signed(&raw, &header, &secret.to_string(), now_ms() / 1000)
        {
            return fail(400, "Invalid event signature.");
        }
        let e: Event =
            serde_json::from_slice(&raw).map_err(|_| Failure(400, "Invalid event.".into()))?;
        let c = cat
            .items
            .iter()
            .find(|c| c.id == e.connector)
            .ok_or_else(denied)?;
        self.queue_event(&cat, c, &e.event, &e.record).await
    }
    pub(super) async fn queue_event(
        &self,
        cat: &Catalog,
        c: &Connector,
        event: &str,
        record: &str,
    ) -> Api<Response> {
        if !valid(event) || !valid(record) {
            return fail(400, "Check the record and event IDs.");
        }
        if self.count(
            "SELECT COUNT(*) AS n FROM workflow_events WHERE mode=? AND event=?",
            vec![cat.mode.into(), event.into()],
        )? > 0
        {
            return json(&json!({"state":"duplicate"}));
        }
        let rule = self.workflow_rule(cat.mode, c)?;
        if !rule.monitor || rule.paused {
            return json(&json!({"state":"off"}));
        }
        let current = if let Some(g) = &cat.gateway {
            g.call(
                json!({"operation":"lookup","connector":c.id,"record":record}),
                None,
            )
            .await?
        } else {
            simulation::example(c, record)?
        };
        let rule = self.workflow_rule(cat.mode, c)?;
        let matches = rule.monitor && rule.eligible(&current["status"]);
        let at = now_ms();
        self.sql.exec(
            "INSERT OR IGNORE INTO workflow_events VALUES(?,?,?,?,?,?,?)",
            vec![
                cat.mode.into(),
                event.into(),
                c.scope.clone().into(),
                c.id.clone().into(),
                record.into(),
                at.into(),
                if matches { None } else { Some(at) }.into(),
            ],
        )?;
        json(&json!({"state":if matches{"queued"}else{"filtered"}}))
    }
}
