use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
pub(super) fn init(sql: &SqlStorage) {
    sql.exec(
        "CREATE TABLE IF NOT EXISTS custom_emoji(code TEXT PRIMARY KEY,png TEXT)",
        None,
    )
    .expect("emoji");
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Edit {
    action: String,
    name: String,
    png: String,
}
impl Workspace {
    pub(super) fn custom_reaction(&self, code: &str) -> Api<bool> {
        Ok(code.starts_with(':')
            && self.count(
                "SELECT COUNT(*) AS n FROM custom_emoji WHERE code=?",
                vec![code.into()],
            )? > 0)
    }
    pub(super) fn emoji(&self, c: &Identity, q: Edit) -> Api<Response> {
        if q.action != "list" {
            if c.guest || !c.role.unwrap_or_default().manages_people() {
                return fail(403, "Only owners and admins can change team emoji.");
            }
            if !(2..=24).contains(&q.name.len())
                || !q
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                return fail(400, "Use 2–24 lowercase letters, digits or underscores.");
            }
            let code = format!(":{}:", q.name);
            match q.action.as_str() {
                "add" => {
                    if self.custom_reaction(&code)? {
                        return fail(409, "This emoji name is taken.");
                    }
                    if self.count("SELECT COUNT(*) AS n FROM custom_emoji", vec![])? >= 32 {
                        return fail(400, "Remove an emoji first.");
                    }
                    let data = STANDARD.decode(&q.png).unwrap_or_default();
                    if data.len() > 16384
                        || !data.starts_with(b"\x89PNG\r\n\x1a\n")
                        || !imagesize::blob_size(&data).is_ok_and(|s| {
                            s.width > 0 && s.width <= 64 && s.height > 0 && s.height <= 64
                        })
                    {
                        return fail(400, "Choose a smaller PNG.");
                    }
                    self.sql.exec(
                        "INSERT INTO custom_emoji VALUES(?,?)",
                        vec![code.into(), q.png.into()],
                    )?;
                }
                "remove" => {
                    self.sql
                        .exec("DELETE FROM custom_emoji WHERE code=?", vec![code.into()])?;
                }
                _ => return fail(400, "Unknown emoji action."),
            }
        }
        json(
            &self
                .sql
                .exec("SELECT code,png FROM custom_emoji ORDER BY code", None)?
                .to_array::<serde_json::Value>()?,
        )
    }
}
