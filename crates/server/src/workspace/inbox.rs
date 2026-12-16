use super::*;
use serde_json::json;

pub(super) fn init(sql: &SqlStorage) {
    sql.exec("CREATE TABLE IF NOT EXISTS inbox_flags(owner TEXT, mid INTEGER, state TEXT, PRIMARY KEY(owner,mid));
 CREATE TABLE IF NOT EXISTS thread_reads(owner TEXT, root INTEGER, seen INTEGER, PRIMARY KEY(owner,root));
 INSERT OR IGNORE INTO thread_reads VALUES('',0,(SELECT coalesce(max(id),0) FROM messages));
 CREATE TABLE IF NOT EXISTS thread_choices(owner TEXT, mid INTEGER, mode TEXT, PRIMARY KEY(owner,mid));",None).expect("inbox");
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Inbox {
    action: String,
    channel: String,
    id: i64,
    before: Option<i64>,
    filter: String,
}

impl Workspace {
    pub(super) fn chat_inbox(&self, caller: &Identity, q: Inbox) -> Api<Response> {
        let user = caller.user_id.as_str();
        if q.action != "list" {
            let c = self.visible_channel(&q.channel, user)?;
            let message = self.message_in(&c, q.id)?;
            let root = message.parent_id.unwrap_or(q.id);
            match q.action.as_str() {
                "seen" if message.parent_id.is_some() => {
                    self.sql.exec("INSERT INTO thread_reads VALUES(?,?,?) ON CONFLICT(owner,root) DO UPDATE SET seen=max(seen,excluded.seen)",vec![user.into(), root.into(), q.id.into()])?;
                    return json(&true);
                }
                "read" | "unread" => {
                    self.sql.exec(
                        "INSERT OR REPLACE INTO inbox_flags VALUES(?,?,?)",
                        vec![user.into(), q.id.into(), q.action.into()],
                    )?;
                }
                "follow" | "mute" | "auto" => {
                    self.sql.exec(
                        "INSERT OR REPLACE INTO thread_choices VALUES(?,?,?)",
                        vec![user.into(), root.into(), q.action.into()],
                    )?;
                }
                "status" => {}
                _ => return fail(400, "Unknown inbox action."),
            }
            #[derive(Deserialize)]
            struct StatusRow {
                mode: String,
            }
            let mode=self.sql.exec("SELECT COALESCE((SELECT mode FROM thread_choices WHERE owner=? AND mid=?),'auto') AS mode",vec![user.into(),root.into()])?.one::<StatusRow>()?.mode;
            return json(&json!({"mode":mode}));
        }
        let visible = self
            .visible_channels(user)?
            .into_iter()
            .map(|c| c.id)
            .collect::<Vec<_>>();
        let filter = match q.filter.as_str() {
            "Mentions" => "mention=1",
            "Replies" => "parent_id IS NOT NULL",
            "DMs" => "direct=1",
            "Unread" => "unread=1",
            "All" | "" => "1",
            _ => return fail(400, "Unknown inbox view."),
        };
        let sql=format!("WITH feed AS (
 SELECT m.id, m.channel_id,m.parent_id,m.author,substr(m.body,1,320) AS body,m.sent_at_ms,
 c.kind='direct' AS direct, x.user_id IS NOT NULL AS mention,
 coalesce(f.state='unread',m.id>CASE WHEN m.parent_id IS NOT NULL AND m.id>(SELECT seen FROM thread_reads WHERE owner='' AND root=0)
 THEN coalesce(v.seen,p.read_since) ELSE coalesce(r.message_id,p.read_since) END) AS unread
 FROM messages m JOIN channels c ON c.id=m.channel_id JOIN people p ON p.user_id=?1
 LEFT JOIN thread_reads v ON v.owner=?1 AND v.root=m.parent_id
 LEFT JOIN reads r ON r.user_id=?1 AND r.channel_id=m.channel_id
 LEFT JOIN inbox_flags f ON f.owner=?1 AND f.mid=m.id
 LEFT JOIN mentions x ON x.user_id=?1 AND x.message_id=m.id
 LEFT JOIN thread_choices t ON t.owner=?1 AND t.mid=m.parent_id
 WHERE m.id<?3 AND m.channel_id IN (SELECT value FROM json_each(?2))
 AND (f.state='unread' OR (m.author_id!=?1 AND m.id>p.read_since
 AND (x.user_id IS NOT NULL OR (coalesce(t.mode,'auto')!='mute' AND
 (c.kind='direct' OR t.mode='follow' OR EXISTS(SELECT 1 FROM messages a WHERE a.id=m.parent_id AND a.author_id=?1)
 OR EXISTS(SELECT 1 FROM messages a WHERE a.parent_id=m.parent_id AND a.id<m.id AND a.author_id=?1)))))))
 SELECT * FROM feed WHERE {filter} ORDER BY id DESC LIMIT 50");
        let rows = self
            .sql
            .exec(
                &sql,
                vec![
                    user.into(),
                    json!(visible).to_string().into(),
                    q.before.unwrap_or(NEWEST).into(),
                ],
            )?
            .to_array::<serde_json::Value>()?;
        json(&rows)
    }
}
