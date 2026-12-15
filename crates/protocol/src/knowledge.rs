//! A workspace's versioned Markdown library. All revision numbers are per document.
use serde::{Deserialize, Serialize};

pub const MAX_TEXT: usize = 32 * 1024;
pub const DAY: i64 = 86_400_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    #[default]
    Off,
    Read,
    Propose,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentAccess {
    pub id: String,
    pub name: String,
    pub access: Access,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Context {
    pub agent_id: String,
    pub channel_id: String,
}

pub const COMPANY: &str = "company";
fn company() -> String {
    COMPANY.to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Read,
    Edit,
    Manage,
    Agent,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub permission: Permission,
    pub version: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub agent_owner: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    #[serde(default = "company")]
    pub collection: String,
    #[serde(default)]
    pub agent: Option<Context>,
    #[serde(flatten)]
    pub operation: Operation,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Operation {
    Collections,
    List,
    SetCollection {
        name: String,
        base: u32,
        grants: std::collections::BTreeMap<String, Permission>,
    },
    Search {
        query: String,
        #[serde(default)]
        path: String,
        #[serde(default)]
        literal: bool,
        #[serde(default)]
        offset: usize,
    },
    Read {
        id: String,
        version: Option<u32>,
    },
    History {
        id: String,
        before: Option<u32>,
    },
    Save {
        draft: Draft,
    },
    Review {
        id: String,
        base: u32,
    },
    Archive {
        id: String,
        base: u32,
    },
    Restore {
        id: String,
        base: u32,
        version: u32,
    },
    Propose {
        draft: Draft,
    },
    Decide {
        proposal: String,
        accept: bool,
    },
    Access {
        agent_id: String,
        access: Access,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Draft {
    pub id: Option<String>,
    #[serde(default)]
    pub base: u32,
    pub path: String,
    pub body: String,
    pub note: String,
    pub review_days: u32,
    #[serde(default)]
    pub sources: Vec<String>,
}

impl Draft {
    pub fn validate(&self) -> Result<(), &'static str> {
        let path = &self.path;
        if !path.ends_with(".md")
            || path.len() > 180
            || path.split('/').count() > 8
            || path.split('/').any(|part| {
                part.is_empty()
                    || part.trim() != part
                    || part.starts_with('.')
                    || part.ends_with('.')
                    || !part
                        .chars()
                        .all(|c| c.is_alphanumeric() || " -_.".contains(c))
            })
        {
            return Err(
                "Use a relative Markdown path such as support/refunds.md (up to 180 bytes and 8 levels).",
            );
        }
        if self.body.trim().is_empty() || self.body.len() > MAX_TEXT || self.body.contains('\0') {
            return Err("Write some text, up to 32 KiB.");
        }
        if self.note.trim().is_empty()
            || self.note.chars().count() > 240
            || self.note.chars().any(char::is_control)
        {
            return Err("Describe the change in one line, up to 240 characters.");
        }
        if !(1..=730).contains(&self.review_days) || self.sources.len() > 8 {
            return Err("Review every 1–730 days and choose at most 8 sources.");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub path: String,
    /// Version of the last content change, excluding review-only revisions.
    pub version: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Document {
    pub id: String,
    pub version: u32,
    pub content_version: u32,
    pub path: String,
    pub owner_id: String,
    pub owner: String,
    pub author: String,
    #[serde(default)]
    pub author_id: String,
    pub agent: Option<String>,
    pub note: String,
    pub updated_ms: i64,
    pub review_days: u32,
    pub sources: Vec<Source>,
    pub archived: bool,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

impl Document {
    pub fn due_ms(&self) -> i64 {
        self.updated_ms + i64::from(self.review_days) * DAY
    }
    pub fn freshness(&self, now: i64, find: impl Fn(&str) -> Option<(u32, bool)>) -> Vec<String> {
        let mut reasons = vec![];
        if self.archived {
            reasons.push("Archived".into());
        }
        if now >= self.due_ms() {
            reasons.push("Review overdue".into());
        }
        for source in &self.sources {
            match find(&source.id) {
                Some((_, true)) | None => {
                    reasons.push(format!("{} is no longer available", source.path))
                }
                Some((v, false)) if v != source.version => {
                    reasons.push(format!("{} changed since v{}", source.path, source.version))
                }
                _ => {}
            }
        }
        reasons
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Proposal {
    pub id: String,
    pub agent: String,
    pub requester: String,
    pub draft: Draft,
    pub created_ms: i64,
    pub sources: Vec<Source>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Library {
    pub documents: Vec<Document>,
    pub proposals: Vec<Proposal>,
    pub agents: Vec<AgentAccess>,
    pub collections: Vec<Collection>,
    pub candidates: Vec<Candidate>,
    pub grants: std::collections::BTreeMap<String, Permission>,
    pub manager: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Hit {
    pub document: Document,
    pub line: Option<usize>,
    pub excerpt: String,
}

#[derive(Serialize, Deserialize)]
pub struct Results {
    pub hits: Vec<Hit>,
    pub next: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warnings_explain_expiry_and_source_drift_independently() {
        let d = Document {
            id: "runbook".into(),
            version: 1,
            content_version: 1,
            path: "guide.md".into(),
            owner_id: "u".into(),
            owner: "Ana".into(),
            author: "Ana".into(),
            author_id: "u".into(),
            agent: None,
            note: "Created".into(),
            updated_ms: 1000,
            review_days: 30,
            sources: vec![Source {
                id: "p".into(),
                path: "policy.md".into(),
                version: 2,
            }],
            archived: false,
            warnings: vec![],
            body: None,
        };
        assert!(
            d.freshness(1000 + 30 * DAY - 1, |_| Some((2, false)))
                .is_empty()
        );
        assert_eq!(
            d.freshness(1000 + 30 * DAY, |_| Some((2, false))),
            ["Review overdue"]
        );
        assert_eq!(d.freshness(1000 + 30 * DAY, |_| Some((3, false))).len(), 2);
        assert_eq!(
            d.freshness(1000, |_| Some((2, true))),
            ["policy.md is no longer available"]
        );
    }
}
