use super::*;
use serde_json::json;
impl Workspace {
    pub(super) fn workspace_usage(&self, c: &Identity) -> Api<Response> {
        if c.guest || c.role != Some(Role::Owner) {
            return fail(403, "Only owners can view workspace usage.");
        }
        // Only counts. No conversation, filename, member or secret details.
        let count = |sql: &str| self.count(sql, vec![]);
        let configured = |key: &str| {
            self.env
                .var(key)
                .ok()
                .is_some_and(|v| !v.to_string().is_empty())
        };
        json(&json!({
        "messages":count("SELECT COUNT(*) AS n FROM messages")?,
        "channels":count("SELECT COUNT(*) AS n FROM channels WHERE kind!='direct' AND archived_at_ms IS NULL")?,
        "attachments":count("SELECT COUNT(*) AS n FROM images WHERE message_id IS NOT NULL")?,
        "bytes":count("SELECT coalesce(sum(size),0) AS n FROM images WHERE message_id IS NOT NULL")?,
        "history":count("SELECT COUNT(*) AS n FROM slack_history JOIN messages ON messages.id=slack_history.mid")?,
        "hosted":self.env.var("HOSTED").ok().is_some_and(|v|v.to_string()=="true"),
        "email":configured("EMAIL_FROM"),
        "push":configured("PUSH_CONTACT")&&self.env.secret("PUSH_JWK").is_ok(),
        "app":configured("APP_URL"),
        "ai_disabled":self.env.var("AI").ok().is_some_and(|s|s.to_string()=="off"),
        "setup":self.env.secret("SETUP_TOKEN").is_ok()
        }))
    }
}
