use super::*;

pub(super) fn init(sql: &SqlStorage) {
    sql.exec("CREATE TABLE IF NOT EXISTS workflow_rules(mode TEXT,connector TEXT,scope TEXT,value TEXT NOT NULL,PRIMARY KEY(mode,connector,scope));
 CREATE TABLE IF NOT EXISTS workflow_requests(id TEXT PRIMARY KEY,mode TEXT,scope TEXT,connector TEXT,record TEXT,actor TEXT,preview TEXT,created INTEGER,state TEXT,reviewer TEXT,decided INTEGER);
 CREATE TABLE IF NOT EXISTS workflow_tasks(id TEXT PRIMARY KEY,owner TEXT NOT NULL,text TEXT NOT NULL,due INTEGER NOT NULL,done INTEGER);
 CREATE INDEX IF NOT EXISTS workflow_personal ON workflow_tasks(owner,done,due);
 CREATE UNIQUE INDEX IF NOT EXISTS workflow_waiting ON workflow_requests(mode,scope,connector,record) WHERE state='waiting';",None).expect("workflow rules");
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rule {
    version: u32,
    status: String,
    approval: bool,
    pub(super) paused: bool,
    #[serde(default)]
    pub(super) monitor: bool,
    #[serde(default)]
    note: String,
}
impl Rule {
    pub fn review(&self) -> bool {
        self.approval
    }
    pub fn eligible(&self, status: &Value) -> bool {
        !self.paused && (self.status.is_empty() || status == &self.status)
    }
}
#[derive(Deserialize, Serialize)]
struct Review {
    id: String,
    connector: String,
    record: String,
    actor: String,
    preview: String,
    created: i64,
    state: String,
    scope: String,
}

impl Workspace {
    pub(super) fn workflow_rule(&self, mode: &str, c: &Connector) -> Api<Rule> {
        let row = self
            .sql
            .exec(
                "SELECT value FROM workflow_rules WHERE mode=? AND connector=? AND scope=?",
                vec![mode.into(), c.id.clone().into(), c.scope.clone().into()],
            )?
            .to_array::<ValueRow>()?
            .pop();
        match row {
            None => Ok(Rule::default()),
            Some(r) => serde_json::from_str(&r.value).map_err(|_| denied()),
        }
    }
    pub(super) fn change_rule(
        &self,
        mode: &str,
        c: &Connector,
        next: Option<Rule>,
    ) -> Api<Response> {
        let mut r = next.ok_or_else(denied)?;
        if r.status.trim() != r.status
            || r.status.len() > 256
            || r.note.len() > 400
            || r.note.chars().any(char::is_control)
        {
            return fail(400, "Check the condition and instructions.");
        }
        if r.version != self.workflow_rule(mode, c)?.version {
            return fail(409, "Settings changed. Reload and review.");
        }
        r.version += 1;
        self.sql.exec(
            "INSERT OR REPLACE INTO workflow_rules VALUES(?,?,?,?)",
            vec![
                mode.into(),
                c.id.clone().into(),
                c.scope.clone().into(),
                json!(r).to_string().into(),
            ],
        )?;
        self.sql.exec("UPDATE workflow_requests SET state='expired',decided=? WHERE mode=? AND connector=? AND scope=? AND state='waiting'",vec![now_ms().into(),mode.into(),c.id.clone().into(),c.scope.clone().into()])?;
        json(&json!(r))
    }
    pub(super) fn require_review(
        &self,
        caller: &Identity,
        mode: &str,
        c: &Connector,
        q: &Query,
        role: Permission,
    ) -> Api<Option<Response>> {
        if q.action == "run" {
            if self.count("SELECT COUNT(*) AS n FROM workflow_requests WHERE mode=? AND scope=? AND connector=? AND record=? AND state='waiting'",vec![mode.into(),c.scope.clone().into(),c.id.clone().into(),q.record.clone().into()])?>0{return fail(409,"Already awaiting approval.")}
            let id = random_hex(12)?;
            self.sql.exec("INSERT INTO workflow_requests(id,mode,scope,connector,record,actor,preview,created,state) VALUES(?,?,?,?,?,?,?,?,'waiting')",vec![id.clone().into(),mode.into(),c.scope.clone().into(),c.id.clone().into(),q.record.clone().into(),caller.user_id.clone().into(),q.preview.clone().into(),now_ms().into()])?;
            return Ok(Some(json(&json!({"state":"awaiting approval","id":id}))?));
        }
        if role != Permission::Manage {
            return Err(denied());
        }
        let entry=self.sql.exec("SELECT id,connector,record,actor,preview,created,state,scope FROM workflow_requests WHERE mode=? AND id=? AND state='waiting'",vec![mode.into(),q.request.clone().unwrap_or_default().into()])?.to_array::<Review>()?.pop().ok_or_else(denied)?;
        if entry.actor == caller.user_id
            || entry.connector != c.id
            || entry.scope != c.scope
            || entry.record != q.record
            || entry.preview != q.preview
        {
            return Err(denied());
        }
        let mut owner = caller.clone();
        owner.user_id = entry.actor;
        let p = self.person(&owner.user_id)?.ok_or_else(denied)?;
        owner.role = Some(p.role);
        owner.guest = p.guest.is_some();
        if !matches!(
            self.workflow_role(&owner, &c.scope)?,
            Permission::Manage | Permission::Edit
        ) {
            return Err(denied());
        }
        self.sql.exec(
            "UPDATE workflow_requests SET state='approved',reviewer=?,decided=? WHERE id=?",
            vec![
                caller.user_id.clone().into(),
                now_ms().into(),
                entry.id.into(),
            ],
        )?;
        Ok(None)
    }
}

impl Workspace {
    pub(super) fn inbox(&self, caller: &Identity, cat: &Catalog, q: &Query) -> Api<Response> {
        let user = &caller.user_id;
        match q.action.as_str() {
            "task" => {
                let task = q.task.as_deref().unwrap_or("").trim();
                if task.is_empty() || task.len() > 500 || task.chars().any(char::is_control) {
                    return fail(400, "Write one short task.");
                }
                let due = now_ms() + i64::from(q.days.unwrap_or(1)) * 86_400_000;
                self.sql.exec(
                    "INSERT INTO workflow_tasks(id,owner,text,due) VALUES(?,?,?,?)",
                    vec![
                        random_hex(12)?.into(),
                        user.clone().into(),
                        task.into(),
                        due.into(),
                    ],
                )?;
            }
            "complete" => {
                self.sql.exec(
                    "UPDATE workflow_tasks SET done=? WHERE id=? AND owner=? AND done IS NULL",
                    vec![
                        now_ms().into(),
                        q.request.clone().unwrap_or_default().into(),
                        user.clone().into(),
                    ],
                )?;
            }
            "dismiss" => {
                let c = cat
                    .items
                    .iter()
                    .find(|c| c.id == q.connector)
                    .ok_or_else(denied)?;
                if self.workflow_role(caller, &c.scope)? != Permission::Manage {
                    return Err(denied());
                }
                self.sql.exec("UPDATE workflow_events SET closed=? WHERE mode=? AND event=? AND scope=? AND connector=? AND closed IS NULL",vec![now_ms().into(),cat.mode.into(),q.request.clone().unwrap_or_default().into(),c.scope.clone().into(),c.id.clone().into()])?;
            }
            "decline" => {
                let id = q.request.as_deref().ok_or_else(denied)?;
                let row=self.sql.exec("SELECT id,connector,record,actor,preview,created,state,scope FROM workflow_requests WHERE id=? AND mode=? AND state='waiting'",vec![id.into(),cat.mode.into()])?.to_array::<Review>()?.pop().ok_or_else(denied)?;
                let role = self.workflow_role(caller, &row.scope)?;
                if user != &row.actor && role != Permission::Manage {
                    return Err(denied());
                }
                let state = if user == &row.actor {
                    "withdrawn"
                } else {
                    "declined"
                };
                self.sql.exec(
                    "UPDATE workflow_requests SET state=?,reviewer=?,decided=? WHERE id=?",
                    vec![
                        state.into(),
                        user.clone().into(),
                        now_ms().into(),
                        id.into(),
                    ],
                )?;
            }
            _ => {}
        }
        let tasks=self.sql.exec("SELECT json_object('id',id,'text',text,'due',due) AS value FROM workflow_tasks WHERE owner=? AND done IS NULL ORDER BY due,id LIMIT 100",vec![user.clone().into()])?.to_array::<ValueRow>()?.into_iter().map(|r|serde_json::from_str::<Value>(&r.value).map_err(|_|denied())).collect::<Api<Vec<_>>>()?;
        let mut requests = vec![];
        let mut events = vec![];
        let grants = self.support_grants(caller, None)?;
        for c in &cat.items {
            let Some(g) = grants.iter().find(|g| g.id == c.scope) else {
                continue;
            };
            if g.permission == Permission::Manage {
                for row in self.sql.exec("SELECT json_object('id',event,'record',record,'connector',connector,'received',received) AS value FROM workflow_events WHERE mode=? AND scope=? AND connector=? AND closed IS NULL ORDER BY received DESC LIMIT 50",vec![cat.mode.into(),c.scope.clone().into(),c.id.clone().into()])?.to_array::<ValueRow>()?{
                let mut v:Value=serde_json::from_str(&row.value).map_err(|_|denied())?;
                v["button"]=json!(c.button);
                events.push(v)
             }
            }
            let rows=self.sql.exec("SELECT id,connector,record,actor,preview,created,state,scope FROM workflow_requests WHERE mode=? AND scope=? AND connector=? AND (actor=? OR ?=1) AND state='waiting' ORDER BY created LIMIT 50",vec![cat.mode.into(),c.scope.clone().into(),c.id.clone().into(),user.clone().into(),i32::from(g.permission==Permission::Manage).into()])?.to_array::<Review>()?;
            for r in rows {
                let name = self.person(&r.actor)?.map(|p| p.name).unwrap_or_default();
                requests.push(json!({"id":r.id,"connector":r.connector,"button":c.button,"record":r.record,"mine":&r.actor==user,"name":name,"preview":r.preview,"created":r.created}));
            }
        }
        json(&json!({"tasks":tasks,"requests":requests,"events":events}))
    }
}
