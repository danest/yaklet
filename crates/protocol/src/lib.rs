//! Types shared by the yaklet desktop app and the Cloudflare Worker.
//!
//! The top level holds the WebSocket chat protocol: every frame is a JSON text
//! frame holding one [`ClientMsg`] or [`ServerMsg`]. A client opens one socket
//! per workspace and receives everything for the channels it can see. [`api`]
//! holds the JSON bodies of the HTTP API (sign-in, workspaces, invites,
//! creating channels).

use serde::{Deserialize, Serialize};

pub mod api;

/// Longest message body the server accepts, in characters.
pub const MAX_BODY_CHARS: usize = 4000;
/// Longest display name or workspace name the server accepts, in characters.
pub const MAX_NAME_CHARS: usize = 32;
/// Longest channel name the server accepts, in characters.
pub const MAX_CHANNEL_NAME_CHARS: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    /// Everyone in the workspace can see it.
    Public,
    /// Only the people added to it can see it.
    Private,
    /// A conversation between two people.
    Direct,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub kind: ChannelKind,
    /// Empty for a direct message, which is shown under the other person's name.
    pub name: String,
    /// Who belongs to a private channel or direct message. Empty for a public
    /// channel, which everyone in the workspace can see.
    pub member_ids: Vec<String>,
}

/// Someone in the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub user_id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Increases with every message in a workspace.
    pub id: i64,
    pub channel_id: String,
    pub author_id: String,
    /// The author's display name when the message was sent.
    pub author: String,
    pub body: String,
    /// Milliseconds since the Unix epoch, stamped by the server.
    pub sent_at_ms: i64,
}

/// Sent by the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Send {
        channel_id: String,
        body: String,
    },
    /// Asks for a channel's recent messages; answered with [`ServerMsg::History`].
    LoadHistory {
        channel_id: String,
    },
}

/// Sent by the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    /// Sent once, right after connecting: who you are, the channels you can
    /// see and everyone in the workspace.
    Hello {
        user_id: String,
        channels: Vec<Channel>,
        people: Vec<Person>,
    },
    /// A channel's recent messages, oldest first.
    History {
        channel_id: String,
        messages: Vec<Message>,
    },
    /// A message someone just posted, including the sender's own.
    Message(Message),
    /// A channel you can now see, or one whose members changed.
    Channel(Channel),
    /// Someone joined the workspace or changed their name.
    Person(Person),
}

impl ClientMsg {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("ClientMsg serializes")
    }
}

impl ServerMsg {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("ServerMsg serializes")
    }
}

/// Turns what someone typed into a channel name: lowercase, with runs of
/// spaces and punctuation as single hyphens. "Sales & Marketing" becomes
/// "sales-marketing".
pub fn channel_name(typed: &str) -> Result<String, &'static str> {
    let mut name = String::new();
    for letter in typed.trim().trim_start_matches('#').chars() {
        if letter.is_alphanumeric() {
            name.extend(letter.to_lowercase());
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    let name: String = name
        .trim_end_matches('-')
        .chars()
        .take(MAX_CHANNEL_NAME_CHARS)
        .collect();
    let name = name.trim_end_matches('-').to_string();
    if name.is_empty() {
        Err("A channel name needs at least one letter or number.")
    } else {
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_is_stable() {
        assert_eq!(
            ClientMsg::Send {
                channel_id: "c1".into(),
                body: "hi".into()
            }
            .to_json(),
            r#"{"type":"send","channel_id":"c1","body":"hi"}"#
        );
        let msg = Message {
            id: 1,
            channel_id: "c1".into(),
            author_id: "u1".into(),
            author: "kev".into(),
            body: "hi".into(),
            sent_at_ms: 5,
        };
        assert_eq!(
            ServerMsg::Message(msg.clone()).to_json(),
            r#"{"type":"message","id":1,"channel_id":"c1","author_id":"u1","author":"kev","body":"hi","sent_at_ms":5}"#
        );
        let channel = Channel {
            id: "c1".into(),
            kind: ChannelKind::Private,
            name: "managers".into(),
            member_ids: vec!["u1".into()],
        };
        assert_eq!(
            ServerMsg::Channel(channel).to_json(),
            r#"{"type":"channel","id":"c1","kind":"private","name":"managers","member_ids":["u1"]}"#
        );
        let json = ServerMsg::History {
            channel_id: "c1".into(),
            messages: vec![msg],
        }
        .to_json();
        assert_eq!(
            serde_json::from_str::<ServerMsg>(&json).unwrap().to_json(),
            json
        );
    }

    #[test]
    fn roles_use_lowercase_names() {
        assert_eq!(
            serde_json::to_string(&api::Role::Owner).unwrap(),
            r#""owner""#
        );
    }

    #[test]
    fn channel_names_are_tidied() {
        assert_eq!(
            channel_name("Sales & Marketing").unwrap(),
            "sales-marketing"
        );
        assert_eq!(channel_name("  #general ").unwrap(), "general");
        assert_eq!(channel_name("front_desk").unwrap(), "front-desk");
        assert_eq!(channel_name("Café Crew!").unwrap(), "café-crew");
        assert_eq!(channel_name("--q4--plans--").unwrap(), "q4-plans");
        assert!(channel_name("  &&  ").is_err());
        assert!(channel_name("").is_err());
        let long = channel_name(&"a ".repeat(60)).unwrap();
        assert!(long.chars().count() <= MAX_CHANNEL_NAME_CHARS);
        assert!(!long.ends_with('-'));
    }
}
