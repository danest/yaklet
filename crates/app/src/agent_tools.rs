//! What yaklet's tools offer an agent (see `mcp.rs`), and the rule for what
//! they can see: what everyone in the agent's conversation can see.
//!
//! - In its owner's conversation with it, which only they see: everything
//!   its owner can see.
//! - In a public channel's thread: the public channels.
//! - In a private channel's thread: the public channels, and that one.
//!
//! So what it reads, and could repeat, is never news to anyone who sees
//! what it writes. Files it can get are those attached to what it's been
//! shown, and those it can share are in its own folder.

use chrono::{Local, TimeZone};
use serde_json::{Value, json};
use yaklet_protocol::{Channel, ChannelKind, Message};

/// What the tools are for, as the MCP server introduces them.
pub const INSTRUCTIONS: &str = "Tools for the yaklet workspace you're in: read its channels and \
threads, search what's been said, see who's here, get files people attached, and share files \
from your folder into the conversation you're in. You see only what everyone in your \
conversation can see.";

/// The tools, as MCP's `tools/list` gives them.
pub fn tools() -> Value {
    json!([
        {
            "name": "list_channels",
            "description": "The channels you can read from this conversation: each's id, name, \
                kind (public, private or direct), topic and number of members.",
            "inputSchema": { "type": "object", "properties": {} },
        },
        {
            "name": "read_channel",
            "description": "A channel's messages, oldest first: up to 100, the most recent unless \
                `before` says otherwise. Replies are in threads: a message with replies says how \
                many, and read_thread reads them. Each message has its id, author, time, text \
                and attached files (their ids are for get_file).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "channel": { "type": "string", "description": "Its name, as general or #general, or its id." },
                    "before": { "type": "integer", "description": "Only messages older than this message id, for the page before." },
                },
                "required": ["channel"],
            },
        },
        {
            "name": "read_thread",
            "description": "A message and the replies in its thread, oldest first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "channel": { "type": "string", "description": "The channel's name or id." },
                    "message_id": { "type": "integer", "description": "The message the thread is under." },
                },
                "required": ["channel", "message_id"],
            },
        },
        {
            "name": "search",
            "description": "Messages with these words, newest first, in the channels you can \
                read. Words match the start of words, in any case; \"quotes\" find a phrase; \
                in:#channel and from:name narrow it down.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "before": { "type": "integer", "description": "Only messages older than this id, for more results." },
                },
                "required": ["query"],
            },
        },
        {
            "name": "list_people",
            "description": "Everyone in the workspace: their name, role, status, whether \
                they're online, and which are agents and whose.",
            "inputSchema": { "type": "object", "properties": {} },
        },
        {
            "name": "get_file",
            "description": "Saves a file attached to a message you've been shown into your \
                folder's attachments folder, and says where, so you can read it.",
            "inputSchema": {
                "type": "object",
                "properties": { "file_id": { "type": "string" } },
                "required": ["file_id"],
            },
        },
        {
            "name": "share_file",
            "description": "Shares a file from your folder in this conversation, as a message of \
                yours with the file attached, and with `message` as its text if you give one. \
                Images show as pictures. Only files in your folder can be shared.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "In your folder, or relative to it." },
                    "message": { "type": "string" },
                },
                "required": ["path"],
            },
        },
    ])
}

/// The channels a conversation in `conversation`'s tools can read, of
/// `channels`, which are those its owner can see.
pub fn readable<'a>(channels: &'a [Channel], conversation: &Channel) -> Vec<&'a Channel> {
    channels
        .iter()
        .filter(|channel| match conversation.kind {
            ChannelKind::Direct => true,
            ChannelKind::Public => channel.kind == ChannelKind::Public,
            ChannelKind::Private => {
                channel.kind == ChannelKind::Public || channel.id == conversation.id
            }
        })
        .collect()
}

/// The channel `asked` names, by id or by name with or without its `#`, of
/// those that can be read.
pub fn find_channel<'a>(readable: &[&'a Channel], asked: &str) -> Option<&'a Channel> {
    let asked = asked.trim();
    let name = asked.trim_start_matches('#').to_lowercase();
    readable
        .iter()
        .find(|channel| channel.id == asked)
        .or_else(|| {
            readable
                .iter()
                .find(|channel| channel.kind != ChannelKind::Direct && channel.name == name)
        })
        .copied()
}

/// A file attached to something an agent was shown, which it may get.
#[derive(Clone, Debug, PartialEq)]
pub struct Attached {
    pub id: String,
    pub name: String,
    pub image: bool,
}

/// The files attached to `messages`.
pub fn attached(messages: &[Message]) -> Vec<Attached> {
    messages
        .iter()
        .flat_map(|message| {
            message
                .images
                .iter()
                .map(|image| Attached {
                    id: image.id.clone(),
                    name: image.name.clone(),
                    image: true,
                })
                .chain(message.files.iter().map(|file| Attached {
                    id: file.id.clone(),
                    name: file.name.clone(),
                    image: false,
                }))
        })
        .collect()
}

/// `messages` as a tool answers with them: each with what an agent needs
/// to follow it, by name rather than id, and its time in local time.
pub fn describe(messages: &[Message], name_of: &dyn Fn(&str) -> String) -> Vec<Value> {
    messages
        .iter()
        .map(|message| {
            let mut described = json!({
                "id": message.id,
                "author": name_of(&message.author_id),
                "at": Local
                    .timestamp_millis_opt(message.sent_at_ms)
                    .single()
                    .map(|at| at.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default(),
                "text": message.body,
            });
            if let Some(parent) = message.parent_id {
                described["in_thread_of"] = json!(parent);
            }
            if let Some(replies) = &message.replies {
                described["replies"] = json!(replies.count);
            }
            let files = attached(std::slice::from_ref(message));
            if !files.is_empty() {
                described["files"] = files
                    .into_iter()
                    .map(|file| json!({ "id": file.id, "name": file.name }))
                    .collect();
            }
            described
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: &str, kind: ChannelKind, name: &str) -> Channel {
        Channel {
            id: id.into(),
            kind,
            name: name.into(),
            ..Channel::default()
        }
    }

    #[test]
    fn a_conversation_reads_what_everyone_in_it_can() {
        let channels = vec![
            channel("g", ChannelKind::Public, "general"),
            channel("s", ChannelKind::Private, "salaries"),
            channel("m", ChannelKind::Private, "managers"),
            channel("d", ChannelKind::Direct, ""),
        ];
        let ids = |conversation: &Channel| -> Vec<String> {
            readable(&channels, conversation)
                .into_iter()
                .map(|channel| channel.id.clone())
                .collect()
        };
        // Its owner's conversation with it: all they can see.
        assert_eq!(ids(&channels[3]), ["g", "s", "m", "d"]);
        // A public channel: the public ones.
        assert_eq!(ids(&channels[0]), ["g"]);
        // A private one: those, and itself.
        assert_eq!(ids(&channels[2]), ["g", "m"]);
    }

    #[test]
    fn channels_are_found_by_name_or_id() {
        let channels = [
            channel("g", ChannelKind::Public, "general"),
            channel("d", ChannelKind::Direct, ""),
        ];
        let readable: Vec<&Channel> = channels.iter().collect();
        assert_eq!(
            find_channel(&readable, "#General").map(|c| &c.id),
            Some(&"g".to_string())
        );
        assert_eq!(
            find_channel(&readable, "d").map(|c| &c.id),
            Some(&"d".to_string())
        );
        // A direct message has no name to find it by.
        assert_eq!(find_channel(&readable, ""), None);
        assert_eq!(find_channel(&readable, "#nope"), None);
    }

    #[test]
    fn every_tool_says_what_it_takes() {
        for tool in tools().as_array().unwrap() {
            assert!(tool["name"].is_string());
            assert!(tool["description"].as_str().unwrap().len() > 20);
            assert_eq!(tool["inputSchema"]["type"], "object");
        }
    }
}
