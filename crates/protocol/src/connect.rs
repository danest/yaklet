//! yaklet Connect: a channel shared between workspaces on different servers,
//! through a hub they all connect out to (see `docs/connect.md`). These are
//! what a hub and a workspace say to each other.

use serde::{Deserialize, Serialize};

/// What an invite link starts with.
pub const INVITE_SCHEME: &str = "yaklet-connect:";
/// Most events a hub gives at once.
pub const MAX_EVENTS_PAGE: usize = 500;
/// How long a hub keeps a share's events, for a workspace that was away to
/// catch up.
pub const EVENTS_KEPT_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// How long an invite works.
pub const INVITE_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// Longest an organization's name can be, as a hub keeps it.
pub const MAX_ORG_CHARS: usize = 80;

/// Makes a share at a hub, for the channel `name`, by the workspace of the
/// organization `org`, as it calls itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewShare {
    pub name: String,
    pub org: String,
}

/// A share just made: its id, the maker's member id and secret, and a first
/// invite code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareMade {
    pub share_id: String,
    pub member_id: String,
    pub secret: String,
    pub invite: String,
}

/// A new invite code, for one more workspace to join with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteMade {
    pub invite: String,
}

/// Joins a share with an invite code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinShare {
    pub invite: String,
    pub org: String,
}

/// A share just joined: the joiner's member id and secret, the channel's
/// name, and who's in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareJoined {
    pub member_id: String,
    pub secret: String,
    pub name: String,
    pub members: Vec<ShareMember>,
}

/// A workspace in a share, and its organization's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareMember {
    pub member_id: String,
    pub org: String,
}

/// Someone who said or did something in a shared channel, as their own
/// workspace knows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    pub id: String,
    pub name: String,
}

/// Something that happened in a shared channel, in the hub's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// The hub's: one more than the last. 0 while it's being sent.
    #[serde(default)]
    pub seq: u64,
    /// The sending workspace's: its member id, then an id of its own. The
    /// same id twice is one event.
    pub id: String,
    /// The workspace it came from (for `joined` and `left`, the hub says).
    #[serde(default)]
    pub member: String,
    #[serde(default)]
    pub at_ms: i64,
    #[serde(flatten)]
    pub what: What,
}

/// What an event says happened. Messages are named by their events' ids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum What {
    Message {
        author: Author,
        body: String,
        /// For a reply, its thread's first message.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<String>,
    },
    Edit {
        of: String,
        body: String,
    },
    Delete {
        of: String,
    },
    React {
        of: String,
        author: Author,
        emoji: String,
    },
    Unreact {
        of: String,
        author: Author,
        emoji: String,
    },
    /// A workspace joined the share, or left it; the hub says.
    Joined {
        org: String,
    },
    Left {
        org: String,
    },
    /// A kind from a later version, which this one skips.
    #[serde(other)]
    Other,
}

/// An event added, with its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventAdded {
    pub seq: u64,
}

/// Events after the one asked from, oldest first, and whether the share has
/// ended.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Events {
    pub events: Vec<Event>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ended: bool,
    /// The share's members now, still in it.
    #[serde(default)]
    pub members: Vec<ShareMember>,
}

/// An invite link: `yaklet-connect:<hub>/<share>/<code>`.
pub fn invite_link(hub: &str, share: &str, code: &str) -> String {
    format!(
        "{INVITE_SCHEME}{}/{share}/{code}",
        hub.trim_end_matches('/')
    )
}

/// A link's hub, share and code, if it's an invite link.
pub fn parse_invite(link: &str) -> Option<(String, String, String)> {
    let rest = link.trim().strip_prefix(INVITE_SCHEME)?;
    let (rest, code) = rest.rsplit_once('/')?;
    let (hub, share) = rest.rsplit_once('/')?;
    let plain = |part: &str| {
        !part.is_empty()
            && part.len() <= 64
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    (is_hub_address(hub) && plain(share) && plain(code))
        .then(|| (hub.to_string(), share.to_string(), code.to_string()))
}

/// Whether `hub` is a hub's address: http or https, a host and maybe a
/// port, and nothing else, so a link can't steer requests anywhere but
/// `/connect/…` on it.
pub fn is_hub_address(hub: &str) -> bool {
    let Some(host) = hub
        .strip_prefix("https://")
        .or_else(|| hub.strip_prefix("http://"))
    else {
        return false;
    };
    !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':' | '[' | ']'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_links_go_and_come_back() {
        let link = invite_link("https://connect.yaklet.app/", "s1a2", "c3d4");
        assert_eq!(link, "yaklet-connect:https://connect.yaklet.app/s1a2/c3d4");
        assert_eq!(
            parse_invite(&format!(" {link} ")),
            Some((
                "https://connect.yaklet.app".to_string(),
                "s1a2".to_string(),
                "c3d4".to_string()
            ))
        );
        assert_eq!(parse_invite("https://connect.yaklet.app/s1/c1"), None);
        assert_eq!(parse_invite("yaklet-connect:ftp://x/s/c"), None);
        assert_eq!(parse_invite("yaklet-connect:https://x/s/c?d"), None);
        // Only a hub's address before the share: no path, query or user.
        assert_eq!(parse_invite("yaklet-connect:https://x/any/path/s/c"), None);
        assert_eq!(parse_invite("yaklet-connect:https://x/p?x=/s/c"), None);
        assert_eq!(parse_invite("yaklet-connect:https://u@x/s/c"), None);
        assert!(parse_invite("yaklet-connect:http://localhost:8788/s/c").is_some());
    }

    #[test]
    fn events_say_what_they_are() {
        let event = Event {
            seq: 3,
            id: "m1:42".into(),
            member: "m1".into(),
            at_ms: 5,
            what: What::Message {
                author: Author {
                    id: "u1".into(),
                    name: "Ana".into(),
                },
                body: "hi".into(),
                thread: None,
            },
        };
        let json = serde_json::to_string(&event).unwrap();
        assert_eq!(
            json,
            r#"{"seq":3,"id":"m1:42","member":"m1","at_ms":5,"kind":"message","author":{"id":"u1","name":"Ana"},"body":"hi"}"#
        );
        assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), event);
        // A later version's kind is skipped, not refused.
        let later: Event =
            serde_json::from_str(r#"{"seq":4,"id":"m1:43","kind":"pin","of":"m1:42"}"#).unwrap();
        assert_eq!((later.seq, later.what), (4, What::Other));
    }
}
