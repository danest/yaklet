use super::*;
use serde_json::json;
pub(super) fn init(sql: &SqlStorage) {
    sql.exec(
        "CREATE TABLE IF NOT EXISTS slack_rooms(source TEXT PRIMARY KEY, room TEXT UNIQUE);
 CREATE TABLE IF NOT EXISTS slack_history(room TEXT,ts TEXT,mid INTEGER,PRIMARY KEY(room,ts));",
        None,
    )
    .expect("slack history");
}
#[derive(Deserialize)]
pub(super) struct Batch {
    source: String,
    name: String,
    rows: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    ts: String,
    parent: Option<String>,
    author: String,
    body: String,
}
impl Workspace {
    fn slack_mid(&self, room: &str, ts: &str) -> Api<i64> {
        self.count(
            "SELECT coalesce(max(mid),0) AS n FROM slack_history WHERE room=? AND ts=?",
            vec![room.into(), ts.into()],
        )
    }
    pub(super) fn migration(&self, caller: &Identity, b: Batch) -> Api<Response> {
        if caller.guest || caller.role != Some(Role::Owner) {
            return fail(403, "Only workspace owners can import history.");
        }
        if !b.source.starts_with('C')
            || b.source.len() > 40
            || !b.source.bytes().all(|c| c.is_ascii_alphanumeric())
            || b.rows.is_empty()
            || b.rows.len() > 50
        {
            return fail(400, "Invalid public channel batch.");
        }
        for r in &b.rows {
            if r.ts.len() != 17
                || r.ts.as_bytes()[10] != b'.'
                || !r.ts[..]
                    .bytes()
                    .enumerate()
                    .all(|(i, c)| i == 10 || c.is_ascii_digit())
                || r.body.trim().is_empty()
                || r.body.chars().count() > MAX_BODY_CHARS
                || r.author.len() > 256
            {
                return fail(400, "Invalid Slack record.");
            }
        }
        #[derive(Deserialize)]
        struct Room {
            room: String,
        }
        let room = match self
            .sql
            .exec(
                "SELECT room FROM slack_rooms WHERE source=?",
                vec![b.source.as_str().into()],
            )?
            .to_array::<Room>()?
            .pop()
        {
            Some(v) => {
                let c = self.writable_channel(&v.room, &caller.user_id)?;
                if c.kind != ChannelKind::Public || self.share_in(&c.id)?.is_some() {
                    return fail(403, "Only local public channels can be imported.");
                }
                v.room
            }
            None => {
                let name = channel_name(&format!("slack-{}", b.name))
                    .map_err(|s| Failure(400, s.into()))?;
                if self.count(
                    "SELECT COUNT(*) AS n FROM channels WHERE name=?",
                    vec![name.as_str().into()],
                )? > 0
                {
                    return fail(
                        409,
                        "Channel name already taken. Rename the destination first.",
                    );
                }
                let id = random_hex(8)?;
                self.insert_channel(&id, ChannelKind::Public, &name, None, &caller.user_id)?;
                self.sql.exec(
                    "INSERT INTO slack_rooms VALUES(?,?)",
                    vec![b.source.into(), id.as_str().into()],
                )?;
                let c = self.channel(&id)?;
                self.send_to_channel(&c, &ServerMsg::Channel(c.clone()).to_json());
                id
            }
        };
        let mut added = 0;
        for r in b.rows {
            if self.slack_mid(&room, &r.ts)? != 0 {
                continue;
            }
            let parent = if let Some(ref ts) = r.parent {
                let mid = self.slack_mid(&room, ts)?;
                if mid==0||self.count("SELECT COUNT(*) AS n FROM messages WHERE id=? AND parent_id IS NULL AND channel_id=?",vec![mid.into(),room.as_str().into()])?==0{continue}
                mid
            } else {
                0
            };
            let millis =
                r.ts.replace('.', "")
                    .parse::<i64>()
                    .map_err(|_| Failure(400, "Invalid timestamp".into()))?
                    / 1000;
            #[derive(Deserialize)]
            struct Row {
                id: i64,
            }
            let id=self.sql.exec("INSERT INTO messages(channel_id,author_id,author,body,sent_at_ms,parent_id) VALUES(?,'slack-history',?,?,?,nullif(?,0)) RETURNING id",vec![room.as_str().into(),format!("{} (Slack)",r.author).into(),r.body.as_str().into(),millis.into(),parent.into()])?.one::<Row>()?.id;
            self.sql.exec(
                "INSERT INTO slack_history VALUES(?,?,?)",
                vec![room.as_str().into(), r.ts.into(), id.into()],
            )?;
            self.sql.exec(
                "INSERT INTO message_search(rowid,body,files) VALUES(?,?,'')",
                vec![id.into(), r.body.into()],
            )?;
            added += 1;
        }
        json(&json!({"channel":room,"added":added}))
    }
}
