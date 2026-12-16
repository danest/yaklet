use super::*;
pub(super) fn init(sql: &SqlStorage) {
    sql.exec("CREATE TABLE IF NOT EXISTS checklist(id INTEGER PRIMARY KEY AUTOINCREMENT,room TEXT,creator TEXT,title TEXT,assignee TEXT,done INTEGER);
 CREATE INDEX IF NOT EXISTS checklist_room ON checklist(room,done,id);",None).expect("checklist");
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Change {
    action: String,
    channel: String,
    id: i64,
    title: String,
    assignee: String,
    done: bool,
}
impl Workspace {
    pub(super) fn checklist(&self, caller: &Identity, q: Change) -> Api<Response> {
        let user = &caller.user_id;
        let c = self.visible_channel(&q.channel, user)?;
        if caller.guest || c.kind == ChannelKind::Direct || self.share_in(&c.id)?.is_some() {
            return fail(403, "Checklists are for local channel members.");
        }
        if q.action != "list" {
            self.writable_channel(&q.channel, user)?;
        }
        let room = c.id.as_str();
        match q.action.as_str() {
            "list" => {}
            "add" => {
                let title = q.title.trim();
                if title.is_empty() || title.chars().count() > 240 {
                    return fail(400, "Use 1 to 240 characters.");
                }
                if !q.assignee.is_empty()
                    && (!self.is_person(&q.assignee)?
                        || self.is_guest(&q.assignee)?
                        || self.visible_channel(room, &q.assignee).is_err()
                        || self.left_channels(&q.assignee)?.contains(&c.id))
                {
                    return fail(400, "Choose a current channel member.");
                }
                if self.count(
                    "SELECT COUNT(*) AS n FROM checklist WHERE room=?",
                    vec![room.into()],
                )? >= 100
                {
                    return fail(400, "Remove an item before adding another.");
                }
                self.sql.exec(
                    "INSERT INTO checklist(room,creator,title,assignee,done) VALUES(?,?,?,?,0)",
                    vec![
                        room.into(),
                        user.as_str().into(),
                        title.into(),
                        q.assignee.into(),
                    ],
                )?;
            }
            "check" => {
                self.sql.exec(
                    "UPDATE checklist SET done=? WHERE room=? AND id=?",
                    vec![i64::from(q.done).into(), room.into(), q.id.into()],
                )?;
            }
            "remove" => {
                if !caller.role.unwrap_or_default().manages_people()
                    && self.count(
                        "SELECT COUNT(*) AS n FROM checklist WHERE room=? AND id=? AND creator=?",
                        vec![room.into(), q.id.into(), user.as_str().into()],
                    )? == 0
                {
                    return fail(403, "Only the creator or a manager can delete this.");
                }
                self.sql.exec(
                    "DELETE FROM checklist WHERE room=? AND id=?",
                    vec![room.into(), q.id.into()],
                )?;
            }
            _ => return fail(400, "Invalid action."),
        }
        json(&self.sql.exec("SELECT id,creator,title,assignee,done FROM checklist WHERE room=? ORDER BY done,id",vec![room.into()])?.to_array::<serde_json::Value>()?)
    }
}
