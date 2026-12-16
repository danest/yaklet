use super::*;
use serde_json::json;

pub(super) fn init(sql: &SqlStorage) {
    sql.exec("CREATE TABLE IF NOT EXISTS deliveries(owner TEXT,token TEXT,channel TEXT,target INTEGER,body TEXT,due INTEGER,state TEXT,PRIMARY KEY(owner,token));
CREATE INDEX IF NOT EXISTS due_jobs ON deliveries(state,due);",None).expect("schedule");
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct RequestData {
    action: String,
    token: String,
    channel: String,
    target: Option<i64>,
    body: String,
    due: i64,
}
#[derive(Deserialize)]
struct Job {
    owner: String,
    token: String,
    channel: String,
    target: Option<i64>,
    body: String,
}

impl Workspace {
    pub(super) async fn schedule(&self, caller: &Identity, q: RequestData) -> Api<Response> {
        let user = caller.user_id.as_str();
        if q.action == "list" {
            let visible = self
                .visible_channels(user)?
                .into_iter()
                .map(|c| c.id)
                .collect::<Vec<_>>();
            return json(&self.sql.exec("SELECT d.token,d.channel,d.target,d.due,d.state,substr(coalesce(nullif(d.body,''),m.body,'Attachment'),1,240) AS summary,m.parent_id
 FROM deliveries d LEFT JOIN messages m ON m.id=d.target AND m.channel_id=d.channel
 WHERE d.owner=? AND d.channel IN (SELECT value FROM json_each(?)) ORDER BY due",vec![user.into(),json!(visible).to_string().into()])?.to_array::<serde_json::Value>()?);
        }
        if q.action == "cancel" {
            self.sql.exec(
                "DELETE FROM deliveries WHERE owner=? AND token=?",
                vec![user.into(), q.token.into()],
            )?;
            return json(&true);
        }
        if q.token.len() != 36
            || !q.token.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
            || q.due <= now_ms()
            || q.due > now_ms() + 366 * 86400000
        {
            return fail(400, "Choose a time within the next year.");
        }
        let c = self.visible_channel(&q.channel, user)?;
        if let Some(mid) = q.target {
            self.message_in(&c, mid)?;
        }
        match q.action.as_str() {
            "send" if !q.body.trim().is_empty() && q.body.chars().count() <= MAX_BODY_CHARS => {
                self.writable_channel(&q.channel, user)?;
            }
            "remind" if q.target.is_some() && q.body.is_empty() => {}
            _ => return fail(400, "Invalid delivery."),
        }
        if self.count(
            "SELECT COUNT(*) AS n FROM deliveries WHERE owner=?",
            vec![user.into()],
        )? >= 100
        {
            return fail(400, "Clear an item in Inbox first.");
        }
        self.sql.exec(
            "INSERT OR IGNORE INTO deliveries VALUES(?,?,?,nullif(?,0),?,?,'waiting')",
            vec![
                user.into(),
                q.token.into(),
                q.channel.into(),
                q.target.unwrap_or(0).into(),
                q.body.into(),
                q.due.into(),
            ],
        )?;
        self.wake_by(q.due).await?;
        json(&true)
    }
    fn dispatch_job(&self, j: &Job) -> Api<Option<(Channel, Message)>> {
        let owner = &j.owner;
        if !self.person(owner)?.is_some_and(|p| !p.removed)
            || self.left_channels(owner)?.contains(&j.channel)
        {
            return fail(403, "No longer a member.");
        }
        if j.body.is_empty() {
            let c = self.visible_channel(&j.channel, owner)?;
            let m = self.message_in(&c, j.target.unwrap_or(0))?;
            self.sql.exec(
                "INSERT OR REPLACE INTO inbox_flags VALUES(?,?,'unread')",
                vec![owner.as_str().into(), m.id.into()],
            )?;
            return Ok(None);
        }
        self.post(
            None,
            owner,
            Posting {
                channel_id: &j.channel,
                body: &j.body,
                image_ids: &[],
                file_ids: &[],
                client_id: Some(format!("later-{}", j.token)),
                parent_id: j.target,
                agent: None,
                sent_at_ms: None,
            },
        )
    }
    pub(super) async fn deliver(&self) -> Api<()> {
        let jobs = self
            .sql
            .exec(
                "SELECT * FROM deliveries WHERE state='waiting' AND due<=? ORDER BY due LIMIT 25",
                vec![now_ms().into()],
            )?
            .to_array::<Job>()?;
        let mut sent = Vec::new();
        for j in jobs {
            let state = match self.dispatch_job(&j) {
                Ok(Some(pair)) => {
                    sent.push(pair);
                    "sent"
                }
                Ok(None) if j.body.is_empty() => "reminder",
                Ok(None) => "sent",
                Err(_) => "failed",
            };
            self.sql.exec(
                "UPDATE deliveries SET state=? WHERE owner=? AND token=?",
                vec![state.into(), j.owner.into(), j.token.into()],
            )?;
        }
        self.sql
            .exec("DELETE FROM deliveries WHERE state='sent'", None)?;
        let due = self.count(
            "SELECT coalesce(min(due),0) AS n FROM deliveries WHERE state='waiting'",
            vec![],
        )?;
        if due > 0 {
            self.wake_by(due).await?
        }
        for (c, m) in sent {
            self.plan_emails(&c, &m).await?;
            self.add_previews(&c, &m).await?
        }
        Ok(())
    }
}
