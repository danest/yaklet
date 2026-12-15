//! One company library per workspace. Every operation resolves a collection
//! from current membership before touching documents, search or history.
use super::*;
use std::collections::BTreeMap;
use yaklet_protocol::knowledge::{
    self as kb, Access, AgentAccess, COMPANY, Candidate, Collection, Document, Draft, Hit, Library,
    Operation, Permission, Proposal, Results, Source,
};

type Grants = BTreeMap<String, Permission>;

pub(super) fn init(sql: &SqlStorage) {
    sql.exec("
        CREATE TABLE IF NOT EXISTS knowledge_collections (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, version INTEGER NOT NULL, grants TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS knowledge_agents (id TEXT PRIMARY KEY, access TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS knowledge_versions (
            seq INTEGER PRIMARY KEY, scope TEXT NOT NULL, doc TEXT NOT NULL, version INTEGER NOT NULL,
            meta TEXT NOT NULL, body TEXT NOT NULL, UNIQUE(scope, doc, version));
        CREATE TABLE IF NOT EXISTS knowledge_heads (
            scope TEXT NOT NULL, doc TEXT NOT NULL, seq INTEGER NOT NULL UNIQUE,
            PRIMARY KEY(scope, doc));
        CREATE TABLE IF NOT EXISTS knowledge_proposals (
            id TEXT PRIMARY KEY, scope TEXT NOT NULL, proposal TEXT NOT NULL);
        CREATE VIRTUAL TABLE IF NOT EXISTS knowledge_search
            USING fts5(path, body, tokenize = 'unicode61 remove_diacritics 2');
        CREATE TRIGGER IF NOT EXISTS knowledge_publish AFTER INSERT ON knowledge_versions BEGIN
            DELETE FROM knowledge_search WHERE rowid =
                (SELECT seq FROM knowledge_heads WHERE scope = NEW.scope AND doc = NEW.doc);
            INSERT OR REPLACE INTO knowledge_heads(scope, doc, seq) VALUES (NEW.scope, NEW.doc, NEW.seq);
            INSERT INTO knowledge_search(rowid, path, body)
                SELECT NEW.seq, json_extract(NEW.meta, '$.path'), NEW.body
                WHERE NOT json_extract(NEW.meta, '$.archived');
        END;
    ", None).expect("create knowledge library");
}

#[derive(Deserialize)]
struct Encoded {
    data: String,
}

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> Api<T> {
    serde_json::from_str(text)
        .map_err(|_| Failure(500, "Could not read the stored document.".into()))
}

fn encode<T: serde::Serialize>(value: &T) -> Api<String> {
    serde_json::to_string(value).map_err(|_| Failure(500, "Could not save the document.".into()))
}

#[derive(Deserialize)]
struct Group {
    id: String,
    name: String,
    version: u32,
    grants: String,
}

struct Audience {
    collections: Vec<Collection>,
    grants: Grants,
    agent: Option<String>,
}

fn missing() -> Failure {
    Failure(404, "That document or collection is unavailable.".into())
}
fn conflict() -> Failure {
    Failure(
        409,
        "This changed since you opened it. Compare with the latest version before saving.".into(),
    )
}

impl Workspace {
    pub(super) fn revoke_knowledge(&self, user: &str) -> Api<()> {
        // Rejoining or ceasing to be a guest never resurrects a grant.
        self.sql.exec(
            "UPDATE knowledge_collections
            SET grants = json_remove(grants, ?), version = version + 1
            WHERE json_type(grants, ?) IS NOT NULL",
            vec![
                format!("$.\"{user}\"").into(),
                format!("$.\"{user}\"").into(),
            ],
        )?;
        Ok(())
    }

    fn knowledge_access(&self, id: &str) -> Api<Access> {
        let entry = self
            .sql
            .exec(
                "SELECT access AS data FROM knowledge_agents WHERE id = ?",
                vec![id.into()],
            )?
            .to_array::<Encoded>()?
            .pop();
        entry.map(|r| decode(&r.data)).unwrap_or(Ok(Access::Off))
    }

    // Operations data lives in separate tables. Reuse the same grants, owner,
    // agent opt-in and private-conversation checks as the linked collections.
    pub(super) fn support_grants(
        &self,
        caller: &Identity,
        agent: Option<kb::Context>,
    ) -> Api<Vec<Collection>> {
        let req = kb::Request {
            agent,
            collection: COMPANY.into(),
            operation: Operation::Collections,
        };
        Ok(self.audience(caller, &req)?.collections)
    }

    fn audience(&self, caller: &Identity, req: &kb::Request) -> Api<Audience> {
        let mut direct = None;
        let mut agent = None;
        if let Some(ctx) = &req.agent {
            self.agents_on()?;
            let person = self.own_agent(caller, &ctx.agent_id)?;
            let access = self.knowledge_access(&ctx.agent_id)?;
            if access == Access::Off {
                return fail(403, "Knowledge access is off for this agent.");
            }
            let channel = self.writable_channel(&ctx.channel_id, &caller.user_id)?;
            if !channel.visible_to(&ctx.agent_id)
                || !channel.shared_with.is_empty()
                || !self.guests_in(&channel)?.is_empty()
            {
                return fail(403, "Knowledge is unavailable in this conversation.");
            }
            if channel.kind == ChannelKind::Direct && channel.member_ids.len() == 2 {
                direct = Some(&ctx.agent_id);
            }
            match &req.operation {
                Operation::Collections | Operation::Search { .. } | Operation::Read { .. } => {}
                Operation::Propose { .. }
                    if access == Access::Propose
                        && req.collection == COMPANY
                        && channel.kind == ChannelKind::Public => {}
                _ => {
                    return fail(
                        403,
                        "Agents can only read or propose changes from an internal public channel.",
                    );
                }
            }
            agent = Some(person.name);
        }
        let manager = caller.role.unwrap_or_default().manages_people();
        let mut collections = vec![Collection {
            id: COMPANY.into(),
            name: "Company".into(),
            version: 0,
            permission: if agent.is_some() {
                Permission::Read
            } else if manager {
                Permission::Manage
            } else {
                Permission::Edit
            },
        }];
        let mut grants = Grants::new();
        if agent.is_none() || direct.is_some() {
            let groups: Vec<Group> = self
                .sql
                .exec("SELECT * FROM knowledge_collections ORDER BY name", None)?
                .to_array()?;
            for group in groups {
                let acl: Grants = decode(&group.grants)?;
                let Some(&role) = acl.get(&caller.user_id) else {
                    continue;
                };
                if role == Permission::Agent
                    || direct.is_some_and(|id| acl.get(id) != Some(&Permission::Agent))
                {
                    continue;
                }
                if group.id == req.collection && role == Permission::Manage && agent.is_none() {
                    grants = acl;
                }
                collections.push(Collection {
                    id: group.id,
                    name: group.name,
                    version: group.version,
                    permission: if agent.is_some() {
                        Permission::Read
                    } else {
                        role
                    },
                });
            }
        }
        Ok(Audience {
            collections,
            grants,
            agent,
        })
    }

    fn knowledge_people(&self) -> Api<Vec<Candidate>> {
        Ok(self
            .sql
            .exec(
                "SELECT user_id AS id, name, agent_owner FROM people
            WHERE guest IS NULL AND external_share IS NULL AND app_by IS NULL
            AND (removed_at_ms IS NULL OR removed_at_ms <= COALESCE(joined_at_ms,0))
            ORDER BY name",
                None,
            )?
            .to_array()?)
    }

    fn set_collection(
        &self,
        caller: &Identity,
        collection: &Collection,
        name: &str,
        base: u32,
        grants: Grants,
    ) -> Api<Response> {
        if collection.permission != Permission::Manage {
            return fail(403, "Only collection managers can change access.");
        }
        if collection.version != base {
            return Err(conflict());
        }
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 64
            || name.chars().any(char::is_control)
            || name.eq_ignore_ascii_case("company")
            || grants.len() > 200
            || grants.get(&caller.user_id) != Some(&Permission::Manage)
        {
            return fail(
                400,
                "Choose a distinct name and keep yourself as a manager. Up to 200 grants.",
            );
        }
        let people = self.knowledge_people()?;
        for (id, role) in &grants {
            let Some(p) = people.iter().find(|p| p.id == *id) else {
                return fail(400, "Select current members only.");
            };
            if p.agent_owner.is_some() != (*role == Permission::Agent)
                || p.agent_owner
                    .as_ref()
                    .is_some_and(|owner| !grants.contains_key(owner))
            {
                return fail(400, "An agent needs a separate grant for its owner.");
            }
        }
        let id = if collection.id == COMPANY {
            if self.count("SELECT COUNT(*) AS n FROM knowledge_collections", vec![])? >= 64 {
                return fail(409, "This workspace already has 64 restricted collections.");
            }
            random_hex(12)?
        } else {
            collection.id.clone()
        };
        self.sql.exec("INSERT INTO knowledge_collections(id,name,version,grants) VALUES(?,?,?,?)
            ON CONFLICT(id) DO UPDATE SET name=excluded.name,version=excluded.version,grants=excluded.grants",
            vec![id.clone().into(), name.into(), i64::from(base+1).into(), encode(&grants)?.into()])?;
        json(&id)
    }

    pub(super) fn knowledge(&self, caller: &Identity, req: kb::Request) -> Api<Response> {
        let audience = self.audience(caller, &req)?;
        let scope = req.collection.as_str();
        let collection = audience
            .collections
            .iter()
            .find(|c| c.id == scope)
            .ok_or_else(missing)?;
        let manager = collection.permission == Permission::Manage;
        let editor = matches!(collection.permission, Permission::Edit | Permission::Manage);
        // Checking for revocation requires only the access list.
        if matches!(req.operation, Operation::Collections) {
            return json(&audience.collections);
        }
        let docs = self.knowledge_heads(scope)?;
        let doc = |id: &str| docs.iter().find(|d| d.id == id).ok_or_else(missing);
        let edit = |id: &str, base: u32| -> Api<&Document> {
            let d = doc(id)?;
            if !editor {
                return fail(403, "This collection is read only.");
            }
            if d.version != base {
                return Err(conflict());
            }
            Ok(d)
        };
        match req.operation {
            Operation::Collections => unreachable!(),
            Operation::SetCollection { name, base, grants } => {
                self.set_collection(caller, collection, &name, base, grants)
            }
            Operation::Access { agent_id, access } => {
                self.agents_on()?;
                self.own_agent(caller, &agent_id)?;
                self.sql.exec(
                    "INSERT OR REPLACE INTO knowledge_agents(id,access) VALUES (?,?)",
                    vec![agent_id.into(), encode(&access)?.into()],
                )?;
                json(&access)
            }
            Operation::List => {
                let mut agents = vec![];
                if self.ai().agents {
                    for p in self.agents_of(&caller.user_id)? {
                        agents.push(AgentAccess {
                            access: self.knowledge_access(&p.user_id)?,
                            id: p.user_id,
                            name: p.name,
                        });
                    }
                }
                let mut proposals = vec![];
                for row in self
                    .sql
                    .exec(
                        "SELECT proposal AS data FROM knowledge_proposals WHERE scope=?",
                        vec![scope.into()],
                    )?
                    .to_array::<Encoded>()?
                {
                    let proposal: Proposal = decode(&row.data)?;
                    if manager || proposal.requester == caller.user_id {
                        proposals.push(proposal)
                    }
                }
                json(&Library {
                    documents: docs,
                    proposals,
                    agents,
                    manager,
                    collections: audience.collections,
                    candidates: if manager {
                        self.knowledge_people()?
                    } else {
                        vec![]
                    },
                    grants: audience.grants,
                })
            }
            Operation::Search {
                query,
                path,
                literal,
                offset,
            } => self.search_knowledge(scope, &docs, &query, &path, literal, offset),
            Operation::Read { id, version } => {
                let current = doc(&id)?;
                if audience.agent.is_some()
                    && (current.archived || version.is_some_and(|v| v != current.version))
                {
                    return Err(missing());
                }
                let mut entry =
                    self.knowledge_version(scope, &id, version.unwrap_or(current.version))?;
                if entry.version == current.version {
                    entry.warnings = current.warnings.clone();
                } else {
                    entry.warnings.push(format!(
                        "Historical version. Latest is v{}",
                        current.version
                    ));
                }
                json(&entry)
            }
            Operation::History { id, before } => {
                doc(&id)?;
                let rows = self.sql.exec("SELECT meta AS data FROM knowledge_versions WHERE scope=? AND doc=? AND version<? ORDER BY version DESC LIMIT 50",
                    vec![scope.into(),id.into(),i64::from(before.unwrap_or(u32::MAX)).into()])?.to_array::<Encoded>()?;
                json(
                    &rows
                        .iter()
                        .map(|r| decode::<Document>(&r.data))
                        .collect::<Api<Vec<_>>>()?,
                )
            }
            Operation::Save { draft } => {
                if !editor {
                    return fail(403, "This collection is read only.");
                }
                let entry = prepare(&docs, caller, &draft, None)?;
                self.publish_knowledge(scope, entry, &draft.body, None)
            }
            Operation::Review { ref id, base }
            | Operation::Archive { ref id, base }
            | Operation::Restore { ref id, base, .. } => {
                let current = edit(id, base)?;
                let restore = matches!(req.operation, Operation::Restore { .. });
                let archive = matches!(req.operation, Operation::Archive { .. });
                if current.archived && !restore {
                    return fail(409, "Restore this document before changing it.");
                }
                let v = if let Operation::Restore { version, .. } = req.operation {
                    version
                } else {
                    base
                };
                let mut entry = self.knowledge_version(scope, id, v)?;
                let text = entry.body.take().unwrap_or_default();
                if restore
                    && docs
                        .iter()
                        .any(|d| d.id != *id && d.path.to_lowercase() == entry.path.to_lowercase())
                {
                    return fail(409, "That path is already in use.");
                }
                if !restore && !archive {
                    for source in &mut entry.sources {
                        *source = snapshot(doc(&source.id)?)?;
                    }
                }
                entry.note = if archive {
                    "Archived".into()
                } else if restore {
                    format!("Restored v{v}")
                } else {
                    "Reviewed and confirmed".into()
                };
                entry.archived = archive;
                entry.updated_ms = now_ms();
                entry.author = caller.name.clone();
                entry.author_id = caller.user_id.clone();
                entry.agent = None;
                entry.version = base + 1;
                if restore {
                    entry.content_version = entry.version
                }
                self.publish_knowledge(scope, entry, &text, None)
            }
            Operation::Propose { draft } => {
                let Some(agent) = audience.agent else {
                    return fail(403, "Use an agent to propose a change.");
                };
                let entry = prepare(&docs, caller, &draft, None)?;
                if self.count(
                    "SELECT COUNT(*) AS n FROM knowledge_proposals WHERE scope=?",
                    vec![scope.into()],
                )? >= 20
                {
                    return fail(409, "Review pending proposals first.");
                }
                let proposal = Proposal {
                    id: random_hex(12)?,
                    agent,
                    requester: caller.user_id.clone(),
                    draft,
                    created_ms: now_ms(),
                    sources: entry.sources,
                };
                self.sql.exec(
                    "INSERT INTO knowledge_proposals(id,scope,proposal) VALUES (?,?,?)",
                    vec![
                        proposal.id.clone().into(),
                        scope.into(),
                        encode(&proposal)?.into(),
                    ],
                )?;
                json(&serde_json::json!({"pending_review":proposal.id}))
            }
            Operation::Decide { proposal, accept } => {
                if !manager {
                    return fail(403, "Only managers can review proposals.");
                }
                let row = self
                    .sql
                    .exec(
                        "SELECT proposal AS data FROM knowledge_proposals WHERE scope=? AND id=?",
                        vec![scope.into(), proposal.clone().into()],
                    )?
                    .to_array::<Encoded>()?
                    .pop()
                    .ok_or_else(missing)?;
                if accept {
                    let p: Proposal = decode(&row.data)?;
                    let entry = prepare(&docs, caller, &p.draft, Some(p.agent))?;
                    if entry
                        .sources
                        .iter()
                        .zip(&p.sources)
                        .any(|(a, b)| a.version != b.version)
                    {
                        return Err(conflict());
                    }
                    self.publish_knowledge(scope, entry, &p.draft.body, Some(&proposal))
                } else {
                    self.sql.exec(
                        "DELETE FROM knowledge_proposals WHERE id=?",
                        vec![proposal.into()],
                    )?;
                    json(&true)
                }
            }
        }
    }

    fn knowledge_heads(&self, scope: &str) -> Api<Vec<Document>> {
        let rows = self.sql.exec("SELECT v.meta AS data FROM knowledge_heads h JOIN knowledge_versions v ON v.seq=h.seq WHERE h.scope=?",
            vec![scope.into()])?.to_array::<Encoded>()?;
        let mut docs = rows
            .iter()
            .map(|r| decode::<Document>(&r.data))
            .collect::<Api<Vec<_>>>()?;
        let states: HashMap<_, _> = docs
            .iter()
            .map(|d| (d.id.clone(), (d.content_version, d.archived)))
            .collect();
        let now = now_ms();
        for d in &mut docs {
            d.warnings = d.freshness(now, |id| states.get(id).copied());
        }
        // Read only current, same-collection declarations. The length cap keeps
        // scans bounded even for collections with large pasted documents.
        #[derive(Deserialize)]
        struct Claims {
            doc: String,
            body: String,
        }
        let claims=self.sql.exec("SELECT h.doc,substr(v.body,1,4097) AS body FROM knowledge_heads h JOIN knowledge_versions v ON v.seq=h.seq
            WHERE h.scope=? AND NOT json_extract(v.meta,'$.archived') AND (instr(substr(v.body,1,4096),'Fact:') OR instr(substr(v.body,1,4096),'Needs:'))",vec![scope.into()])?.to_array::<Claims>()?;
        let mut facts: BTreeMap<String, HashSet<String>> = BTreeMap::new();
        let mut references: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
        for row in claims {
            let mut fenced = false;
            let body = if row.body.chars().count() > 4096 {
                row.body.rsplit_once('\n').map_or("", |(s, _)| s)
            } else {
                &row.body
            };
            for line in body.lines().take(64) {
                let line = line.trim();
                if line.starts_with("```") || line.starts_with("~~~") {
                    fenced = !fenced;
                    continue;
                }
                if fenced || line.len() > 220 {
                    continue;
                }
                let key = if let Some((key, value)) =
                    line.strip_prefix("Fact:").and_then(|s| s.split_once('='))
                {
                    let k = key.trim().to_lowercase();
                    if k.is_empty() || value.trim().is_empty() {
                        continue;
                    }
                    facts
                        .entry(k.clone())
                        .or_default()
                        .insert(value.trim().to_lowercase());
                    k
                } else if let Some(k) = line
                    .strip_prefix("Needs:")
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    k.to_lowercase()
                } else {
                    continue;
                };
                references.entry(row.doc.clone()).or_default().insert(key);
            }
        }
        for d in &mut docs {
            if let Some(keys) = references.get(&d.id) {
                for k in keys {
                    match facts.get(k){
                  None=>d.warnings.push(format!("Missing guidance for {k}.")),
                  Some(values) if values.len()>1=>d.warnings.push(format!("Conflicting values for {k}. Compare documents before relying on this policy.")),
                  _=>{}
                }
                }
            }
        }
        // Propagate warnings through source chains. Visit each edge at most once,
        // even for documents that reference one another.
        let mut dependents: HashMap<String, Vec<usize>> = HashMap::new();
        let mut queue = Vec::new();
        for (index, doc) in docs.iter().enumerate() {
            if !doc.warnings.is_empty() {
                queue.push(index);
            }
            for source in &doc.sources {
                dependents.entry(source.id.clone()).or_default().push(index);
            }
        }
        while let Some(index) = queue.pop() {
            if let Some(children) = dependents.remove(&docs[index].id) {
                let reason = format!("Source needs review: {}", docs[index].path);
                for child in children {
                    if docs[child].warnings.is_empty() {
                        docs[child].warnings.push(reason.clone());
                        queue.push(child);
                    }
                }
            }
        }
        docs.sort_by_cached_key(|d| d.path.to_lowercase());
        Ok(docs)
    }

    fn knowledge_version(&self, scope: &str, id: &str, version: u32) -> Api<Document> {
        #[derive(Deserialize)]
        struct Row {
            meta: String,
            body: String,
        }
        let row = self
            .sql
            .exec(
                "SELECT meta,body FROM knowledge_versions WHERE scope=? AND doc=? AND version=?",
                vec![scope.into(), id.into(), i64::from(version).into()],
            )?
            .to_array::<Row>()?
            .pop()
            .ok_or_else(missing)?;
        let mut entry: Document = decode(&row.meta)?;
        entry.body = Some(row.body);
        Ok(entry)
    }

    fn publish_knowledge(
        &self,
        scope: &str,
        entry: Document,
        body: &str,
        proposal: Option<&str>,
    ) -> Api<Response> {
        // The trigger advances the head and index in the same SQL statement.
        self.sql.exec(
            "INSERT INTO knowledge_versions(scope,doc,version,meta,body) VALUES(?,?,?,?,?)",
            vec![
                scope.into(),
                entry.id.clone().into(),
                i64::from(entry.version).into(),
                encode(&entry)?.into(),
                body.into(),
            ],
        )?;
        if let Some(id) = proposal {
            self.sql.exec(
                "DELETE FROM knowledge_proposals WHERE id=?",
                vec![id.into()],
            )?;
        }
        json(&entry)
    }

    fn search_knowledge(
        &self,
        scope: &str,
        docs: &[Document],
        query: &str,
        path: &str,
        literal: bool,
        offset: usize,
    ) -> Api<Response> {
        if query.len() > 240
            || path.len() > 180
            || query.contains('\0')
            || query.contains('\n')
            || (literal && query.is_empty())
        {
            return fail(400, "Use a single line up to 240 bytes.");
        }
        let mut matching = HashSet::new();
        if !literal && !query.trim().is_empty() {
            let words: Vec<_> = query
                .split_whitespace()
                .take(12)
                .map(|w| format!("\"{}\"*", w.replace('"', "\"\"")))
                .collect();
            for row in self.sql.exec("SELECT h.doc AS data FROM knowledge_search s
                JOIN knowledge_heads h ON h.seq=s.rowid WHERE knowledge_search MATCH ? AND h.scope=?",
                vec![words.join(" ").into(),scope.into()])?.to_array::<Encoded>()? {
                matching.insert(row.data);
            }
        }
        let mut hits = vec![];
        let mut next = None;
        let mut scanned = 0;
        for (i, d) in docs.iter().enumerate().skip(offset) {
            if d.archived || !d.path.starts_with(path) {
                continue;
            }
            if hits.len() >= 10 || scanned >= 32 {
                next = Some(i);
                break;
            }
            if !literal && !query.trim().is_empty() && !matching.contains(&d.id) {
                continue;
            }
            let mut line = None;
            let mut excerpt = String::new();
            if !query.is_empty() {
                scanned += 1;
                let text = self
                    .knowledge_version(scope, &d.id, d.version)?
                    .body
                    .unwrap_or_default();
                let needle = query
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_lowercase();
                if let Some((idx, s)) = text.lines().enumerate().find(|(_, s)| {
                    if literal {
                        s.contains(query)
                    } else {
                        s.to_lowercase().contains(&needle)
                    }
                }) {
                    line = Some(idx + 1);
                    let start = s
                        .find(query)
                        .map(|at| s[..at].chars().count().saturating_sub(60))
                        .unwrap_or(0);
                    excerpt = s.chars().skip(start).take(300).collect();
                } else if literal && !d.path.contains(query) {
                    continue;
                }
            }
            hits.push(Hit {
                document: d.clone(),
                line,
                excerpt,
            });
        }
        json(&Results { hits, next })
    }
}

fn snapshot(d: &Document) -> Api<Source> {
    if d.archived {
        return fail(409, "Remove or replace archived sources before confirming.");
    }
    Ok(Source {
        id: d.id.clone(),
        path: d.path.clone(),
        version: d.content_version,
    })
}

fn prepare(
    docs: &[Document],
    caller: &Identity,
    draft: &Draft,
    agent: Option<String>,
) -> Api<Document> {
    draft.validate().map_err(|msg| Failure(400, msg.into()))?;
    let find = |id: &str| docs.iter().find(|d| d.id == id).ok_or_else(missing);
    let old = draft.id.as_deref().map(find).transpose()?;
    if old.map_or(0, |d| d.version) != draft.base || old.is_some_and(|d| d.archived) {
        return Err(conflict());
    }
    if old.is_none() && docs.len() >= 256 {
        return fail(409, "This collection has reached 256 documents.");
    }
    if docs.iter().any(|d| {
        Some(&d.id) != draft.id.as_ref() && d.path.to_lowercase() == draft.path.to_lowercase()
    }) {
        return fail(409, "A document already uses this path.");
    }
    let mut sources = vec![];
    for id in &draft.sources {
        if Some(id) == draft.id.as_ref() || sources.iter().any(|s: &Source| s.id == *id) {
            return fail(400, "Choose different documents as sources.");
        }
        sources.push(snapshot(find(id)?)?);
    }
    Ok(Document {
        id: match old {
            Some(d) => d.id.clone(),
            None => random_hex(12)?,
        },
        version: draft.base + 1,
        content_version: draft.base + 1,
        path: draft.path.clone(),
        author: caller.name.clone(),
        author_id: caller.user_id.clone(),
        agent,
        owner: old.map_or(&caller.name, |d| &d.owner).clone(),
        owner_id: old.map_or(&caller.user_id, |d| &d.owner_id).clone(),
        note: draft.note.clone(),
        updated_ms: now_ms(),
        review_days: draft.review_days,
        sources,
        archived: false,
        warnings: vec![],
        body: None,
    })
}
