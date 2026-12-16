use super::*;
use serde_json::json;

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Filter {
    term: String,
    channel: String,
    author: String,
    kind: String,
    scope: String,
    start: Option<i64>,
    end: Option<i64>,
    before: Option<i64>,
}

impl Workspace {
    pub(super) fn library(&self, caller: &Identity, q: Filter) -> Api<Response> {
        let user = caller.user_id.as_str();
        if q.term.len() > 500 || q.author.len() > 200 {
            return fail(400, "Search is too long.");
        }
        let visible = self
            .visible_channels(user)?
            .into_iter()
            .filter(|c| q.channel.is_empty() || c.id == q.channel)
            .map(|c| c.id)
            .collect::<Vec<_>>();
        let kind = match q.kind.as_str() {
            "Files" => "1",
            "Images" => "content_type LIKE 'image/%'",
            "Video" => "content_type LIKE 'video/%'",
            "Audio" => "content_type LIKE 'audio/%'",
            "Messages" | "" => "1",
            _ => return fail(400, "Unknown type."),
        };
        let scope = match q.scope.as_str() {
            "Saved" => "EXISTS(SELECT 1 FROM saved WHERE user_id=?1 AND message_id=m.id)",
            "Pinned" => "EXISTS(SELECT 1 FROM pins WHERE message_id=m.id)",
            "All" | "" => "?1 IS NOT NULL",
            _ => return fail(400, "Unknown scope."),
        };
        let required = if q.kind == "Messages" || q.kind.is_empty() {
            "1"
        } else {
            "files IS NOT NULL"
        };
        let sql=format!("SELECT m.id,m.channel_id,m.parent_id,m.author,m.sent_at_ms,substr(m.body,1,300) AS body,
 (SELECT group_concat(name,', ') FROM images WHERE message_id=m.id AND {kind}) AS files
 FROM messages m WHERE m.channel_id IN (SELECT value FROM json_each(?2)) AND m.id<?3
 AND m.sent_at_ms>=?4 AND m.sent_at_ms<?5 AND instr(lower(m.author),lower(?6))>0
 AND ({scope}) AND {required} AND (instr(lower(m.body),lower(?7))>0 OR instr(lower(files),lower(?7))>0)
 ORDER BY m.id DESC LIMIT 50");
        let rows = self
            .sql
            .exec(
                &sql,
                vec![
                    user.into(),
                    json!(visible).to_string().into(),
                    q.before.unwrap_or(NEWEST).into(),
                    q.start.unwrap_or(0).into(),
                    q.end.unwrap_or(NEWEST).into(),
                    q.author.trim().into(),
                    q.term.trim().into(),
                ],
            )?
            .to_array::<serde_json::Value>()?;
        json(&rows)
    }
}
