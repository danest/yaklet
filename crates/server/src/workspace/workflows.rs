//! The deployment defines available connectors. A client never chooses a host,
//! grants itself a scope or supplies authoritative record data.
use super::*;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use yaklet_protocol::knowledge::Permission;

mod gateway;
mod rules;
use gateway::Gateway;

pub(super) fn init(sql: &SqlStorage) {
    rules::init(sql);
    sql.exec("CREATE TABLE IF NOT EXISTS workflow_runs(
 key TEXT PRIMARY KEY,scope TEXT NOT NULL,mode TEXT NOT NULL,connector TEXT NOT NULL,
 record TEXT NOT NULL,actor TEXT NOT NULL,started INTEGER NOT NULL,finished INTEGER,state TEXT NOT NULL);
 CREATE INDEX IF NOT EXISTS workflow_times ON workflow_runs(mode,started DESC);",None).expect("workflow tables");
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Connector {
    id: String,
    name: String,
    scope: String,
    button: String,
    example: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Query {
    action: String,
    #[serde(default)]
    connector: String,
    #[serde(default)]
    record: String,
    #[serde(default)]
    preview: String,
    #[serde(default)]
    confirmed: bool,
    rule: Option<rules::Rule>,
    request: Option<String>,
    task: Option<String>,
    days: Option<u8>,
    period: Option<String>,
}
fn denied() -> Failure {
    Failure(403, "This workflow is unavailable for your account.".into())
}
fn hash(v: Value) -> String {
    hex(&Sha256::digest(v.to_string().as_bytes()))
}
fn valid(id: &str) -> bool {
    id.len() <= 96 && crate::plain(id)
}
fn samples() -> Vec<[&'static str; 6]> {
    vec![
        [
            "sales",
            "Sales",
            "DEAL-104",
            "Acme · annual renewal",
            "Proposal sent",
            "Schedule follow-up",
        ],
        [
            "issues",
            "Engineering",
            "INC-27",
            "Checkout errors · version 4.2",
            "Investigating",
            "Create issue",
        ],
        [
            "billing",
            "Finance",
            "INV-268",
            "Summit Books · USD 640",
            "14 days overdue",
            "Draft reminder",
        ],
        [
            "onboarding",
            "People",
            "EMP-28",
            "Riley Chen · design",
            "Starts Monday",
            "Create checklist",
        ],
        [
            "inventory",
            "Operations",
            "SKU-321",
            "Canvas totes · 12 left",
            "Below reorder point",
            "Draft purchase order",
        ],
        [
            "marketing",
            "Marketing",
            "AD-48",
            "Spring campaign · 4,320 visits",
            "Running",
            "Prepare report",
        ],
        [
            "access",
            "IT",
            "REQ-75",
            "Analytics · read access",
            "Needs review",
            "Request access review",
        ],
        [
            "contracts",
            "Legal",
            "DOC-72",
            "Vendor agreement · renewal",
            "Awaiting counsel",
            "Request legal review",
        ],
        [
            "launch",
            "Projects",
            "PRJ-59",
            "Mobile launch · two blockers",
            "At risk",
            "Schedule review",
        ],
        [
            "support",
            "Support",
            "CASE-412",
            "Checkout retry · payment question",
            "Needs verification",
            "Assign follow-up",
        ],
    ]
}
struct Catalog {
    mode: &'static str,
    items: Vec<Connector>,
    gateway: Option<Gateway>,
}
impl Workspace {
    fn catalog(&self) -> Api<Catalog> {
        let setting = |k: &str| self.env.var(k).ok().map(|v| v.to_string());
        if setting("WORKFLOW_WORKSPACE").is_none() && dev_tools(&self.env) {
            return Ok(Catalog {
                mode: "demo",
                gateway: None,
                items: samples()
                    .into_iter()
                    .map(|[id, name, example, _, _, button]| Connector {
                        id: id.into(),
                        name: name.into(),
                        example: example.into(),
                        button: button.into(),
                        scope: if id == "billing" {
                            "support_billing"
                        } else {
                            "company"
                        }
                        .into(),
                    })
                    .collect(),
            });
        }
        let err = || {
            Failure(
                503,
                "Configure the workspace connector in the API Worker.".into(),
            )
        };
        let Some(workspace) = setting("WORKFLOW_WORKSPACE") else {
            return Ok(Catalog {
                mode: "off",
                items: vec![],
                gateway: None,
            });
        };
        if self.workspace_name()?.as_deref() != Some(workspace.as_str()) {
            return Err(denied());
        }
        let items: Vec<Connector> =
            serde_json::from_str(&setting("WORKFLOW_CATALOG").ok_or_else(err)?)
                .map_err(|_| err())?;
        let mut ids = HashSet::new();
        if items.len() > 64
            || items.iter().any(|c| {
                !valid(&c.id)
                    || !valid(&c.scope)
                    || !ids.insert(&c.id)
                    || c.name.trim().is_empty()
                    || c.name.len() > 60
                    || c.button.trim().is_empty()
                    || c.button.len() > 64
                    || !c.example.is_empty()
            })
        {
            return Err(err());
        }
        let url = Url::parse(&setting("WORKFLOW_URL").ok_or_else(err)?).map_err(|_| err())?;
        let token = self
            .env
            .secret("WORKFLOW_TOKEN")
            .map_err(|_| err())?
            .to_string();
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || token.trim().is_empty()
        {
            return Err(err());
        }
        Ok(Catalog {
            mode: "connected",
            items,
            gateway: Some(Gateway { url, token }),
        })
    }
    fn workflow_role(&self, caller: &Identity, scope: &str) -> Api<Permission> {
        if caller.guest || self.person(&caller.user_id)?.is_none_or(|p| p.removed) {
            return Err(denied());
        }
        self.support_grants(caller, None)?
            .into_iter()
            .find(|c| c.id == scope)
            .map(|c| c.permission)
            .ok_or_else(denied)
    }
    pub(super) async fn workflow(&self, caller: &Identity, q: Query) -> Api<Response> {
        let cat = self.catalog()?;
        let mode = cat.mode;
        if q.action == "activity" {
            return self.workflow_activity(caller, &cat, q.period.as_deref().unwrap_or("7"));
        }
        if matches!(q.action.as_str(), "inbox" | "task" | "complete" | "decline") {
            return self.inbox(caller, &cat, &q);
        }
        if q.action == "list" {
            let grants = self.support_grants(caller, None)?;
            let items: Vec<_> =
                cat.items
                    .iter()
                    .filter_map(|c| {
                        grants.iter().find(|g| g.id == c.scope).map(
                            |g| json!({"connector":c,"permission":g.permission,"group":g.name}),
                        )
                    })
                    .collect();
            let mut items = items;
            for item in &mut items {
                let c = cat
                    .items
                    .iter()
                    .find(|c| item["connector"]["id"] == c.id)
                    .ok_or_else(denied)?;
                item["rule"] = json!(self.workflow_rule(mode, c)?);
            }
            return json(
                &json!({"mode":mode,"items":items,"manager":caller.role.unwrap_or_default().manages_people()}),
            );
        }
        let c = cat
            .items
            .iter()
            .find(|c| c.id == q.connector)
            .ok_or_else(denied)?;
        let role = self.workflow_role(caller, &c.scope)?;
        if q.action == "configure" {
            if role != Permission::Manage {
                return Err(denied());
            }
            return self.change_rule(mode, c, q.rule);
        }
        if !matches!(q.action.as_str(), "lookup" | "run" | "approve") || !valid(&q.record) {
            return fail(400, "Enter a valid record ID.");
        }
        let payload = json!({"operation":"lookup","connector":c.id,"record":q.record});
        let record = if let Some(g) = &cat.gateway {
            g.call(payload, None).await?
        } else {
            let Some([_, _, id, title, status, _]) = samples()
                .into_iter()
                .find(|s| s[0] == c.id && s[2] == q.record)
            else {
                return fail(404, "No matching sample. Use the suggested ID.");
            };
            json!({"id":id,"title":title,"status":status,"version":"1"})
        };
        let permission = self.workflow_role(caller, &c.scope)?;
        let rule = self.workflow_rule(mode, c)?;
        let eligible = rule.eligible(&record["status"]);
        let preview = hash(json!([
            mode,
            c,
            rule,
            record,
            cat.gateway.as_ref().map(|g| g.url.as_str())
        ]));
        if q.action == "lookup" {
            return json(
                &json!({"record":record,"preview":preview,"checked":now_ms(),"eligible":eligible,"rule":rule}),
            );
        }
        if !matches!(permission, Permission::Edit | Permission::Manage) {
            return Err(denied());
        }
        if !eligible || (!rule.review() && q.action == "approve") {
            return Err(denied());
        }
        if !q.confirmed || q.preview != preview {
            return fail(409, "The record changed. Check it again before confirming.");
        }
        let key = hash(json!([
            self.workspace_name()?,
            mode,
            c.id,
            q.record,
            record["version"]
        ]));
        if self.count(
            "SELECT COUNT(*) AS n FROM workflow_runs WHERE key=?",
            vec![key.clone().into()],
        )? > 0
        {
            return fail(
                409,
                "Already requested for this version. Check activity before repeating.",
            );
        }
        if rule.review()
            && let Some(response) = self.require_review(caller, mode, c, &q, permission)?
        {
            return Ok(response);
        }
        self.sql.exec("INSERT INTO workflow_runs(key,scope,mode,connector,record,actor,started,state) VALUES(?,?,?,?,?,?,?,'pending')",vec![key.clone().into(),c.scope.clone().into(),mode.into(),c.id.clone().into(),q.record.clone().into(),caller.user_id.clone().into(),now_ms().into()])?;
        let state = if let Some(g) = &cat.gateway {
            if g.call(json!({"operation":"execute","connector":c.id,"record":q.record,"version":record["version"]}),Some(&key)).await.is_ok(){"accepted"}else{"unconfirmed"}
        } else {
            "simulated"
        };
        self.sql.exec(
            "UPDATE workflow_runs SET state=?,finished=? WHERE key=?",
            vec![state.into(), now_ms().into(), key.into()],
        )?;
        self.workflow_role(caller, &c.scope)?;
        if state == "unconfirmed" {
            return fail(502, "Outcome unknown. Check the provider.");
        }
        json(&json!({"state":state}))
    }
}
impl Workspace {
    fn workflow_activity(&self, caller: &Identity, cat: &Catalog, period: &str) -> Api<Response> {
        let days = match period {
            "1" => 1_i64,
            "7" => 7,
            "30" => 30,
            _ => return fail(400, "Choose a day, week or month."),
        };
        let since = now_ms() - days * 86_400_000;
        let grants = self.support_grants(caller, None)?;
        let mut rows = Vec::new();
        for c in &cat.items {
            if !grants
                .iter()
                .any(|g| g.id == c.scope && g.permission == Permission::Manage)
            {
                continue;
            }
            let args = || {
                vec![
                    cat.mode.into(),
                    c.scope.clone().into(),
                    c.id.clone().into(),
                    since.into(),
                ]
            };
            #[derive(Deserialize)]
            struct Counts {
                runs: i64,
                success: i64,
                unknown: i64,
                elapsed: i64,
            }
            let counts=self.sql.exec("SELECT COUNT(*) AS runs,COUNT(CASE WHEN state IN ('accepted','simulated') THEN 1 END) AS success,
 COUNT(CASE WHEN state='unconfirmed' THEN 1 END) AS unknown,COALESCE(SUM(finished-started),0) AS elapsed
 FROM workflow_runs WHERE mode=? AND scope=? AND connector=? AND started>=?",args())?.to_array::<Counts>()?.pop().ok_or_else(denied)?;
            let waiting=self.count("SELECT COUNT(*) AS n FROM workflow_requests WHERE mode=? AND scope=? AND connector=? AND created>=? AND state='waiting'",args())?;
            let declined=self.count("SELECT COUNT(*) AS n FROM workflow_requests WHERE mode=? AND scope=? AND connector=? AND created>=? AND state='declined'",args())?;
            if counts.runs + waiting + declined > 0 {
                rows.push(json!({"id":c.id,"name":c.name,"button":c.button,"runs":counts.runs,"success":counts.success,"unknown":counts.unknown,"elapsed":counts.elapsed,"waiting":waiting,"declined":declined}));
            }
        }
        json(&json!({"rows":rows,"checked":now_ms(),"mode":cat.mode}))
    }
}
