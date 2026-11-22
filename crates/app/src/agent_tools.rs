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

/// Longest a message's text is in a tool's answer, in characters.
const MAX_TEXT_CHARS: usize = 1500;
/// Most characters of messages' text one answer holds, so it's within
/// what an agent takes from a tool.
const MAX_ANSWER_CHARS: usize = 40_000;

/// Cuts `messages` down to what one answer holds, keeping the newest: the
/// last when they're oldest first, the first when they're newest first.
/// Whether any were left out.
pub fn fit(messages: &mut Vec<Message>, newest_first: bool) -> bool {
    let mut total = 0;
    let keep = |message: &Message, total: &mut usize| {
        *total += message.body.chars().count().min(MAX_TEXT_CHARS) + 200;
        *total <= MAX_ANSWER_CHARS
    };
    let before = messages.len();
    if newest_first {
        let mut kept = Vec::new();
        for message in messages.drain(..) {
            if !keep(&message, &mut total) {
                break;
            }
            kept.push(message);
        }
        *messages = kept;
    } else {
        let mut kept = Vec::new();
        for message in messages.drain(..).rev() {
            if !keep(&message, &mut total) {
                break;
            }
            kept.push(message);
        }
        kept.reverse();
        *messages = kept;
    }
    messages.len() < before
}

/// `messages` as a tool answers with them: each with what an agent needs
/// to follow it, by name rather than id, where it is, and its time in
/// local time. A long message is cut short.
pub fn describe(
    messages: &[Message],
    name_of: &dyn Fn(&str) -> String,
    channel_of: &dyn Fn(&str) -> String,
) -> Vec<Value> {
    messages
        .iter()
        .map(|message| {
            let length = message.body.chars().count();
            let text = if length > MAX_TEXT_CHARS {
                let cut: String = message.body.chars().take(MAX_TEXT_CHARS).collect();
                format!("{cut}… ({} more characters)", length - MAX_TEXT_CHARS)
            } else {
                message.body.clone()
            };
            let mut described = json!({
                "id": message.id,
                "channel_id": message.channel_id,
                "channel": channel_of(&message.channel_id),
                "author": name_of(&message.author_id),
                "at": Local
                    .timestamp_millis_opt(message.sent_at_ms)
                    .single()
                    .map(|at| at.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default(),
                "text": text,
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

/// A copy of a file to share, in a folder of its own, gone with it.
pub struct Copy {
    pub path: std::path::PathBuf,
    folder: std::path::PathBuf,
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Copies the file at `path` to share: opened once, not through a link,
/// and refused if it has other names (a hard link to something outside
/// the folder), so what's sent is what was checked.
pub fn copy_to_share(path: &std::path::Path) -> Result<Copy, String> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    #[cfg(target_os = "macos")]
    const NO_FOLLOW: i32 = 0x0100;
    #[cfg(not(target_os = "macos"))]
    const NO_FOLLOW: i32 = 0o400000;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(NO_FOLLOW)
        .open(path)
        .map_err(|_| "It can’t be opened, or it’s a link.".to_string())?;
    let metadata = file.metadata().map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err("It isn’t a plain file of its own.".to_string());
    }
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).map_err(|error| error.to_string())?;
    let folder = std::env::temp_dir().join(format!(
        "yaklet-share-{}",
        random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    ));
    std::fs::create_dir(&folder).map_err(|error| error.to_string())?;
    let name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| "file".into());
    let copy = Copy {
        path: folder.join(name),
        folder,
    };
    let mut out = std::fs::File::create(&copy.path).map_err(|error| error.to_string())?;
    std::io::copy(&mut file, &mut out).map_err(|error| error.to_string())?;
    Ok(copy)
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
    fn answers_keep_the_newest_within_their_size() {
        let message = |id: i64| Message {
            id,
            channel_id: "c".into(),
            author_id: "u".into(),
            author: "U".into(),
            body: "x".repeat(MAX_TEXT_CHARS * 2),
            sent_at_ms: 0,
            images: vec![],
            files: vec![],
            previews: vec![],
            reactions: vec![],
            client_id: None,
            mentions: vec![],
            edited_at_ms: None,
            parent_id: None,
            replies: None,
            thread_people: vec![],
            pinned_by: None,
            work: None,
        };
        let mut oldest_first: Vec<Message> = (1..=100).map(message).collect();
        assert!(fit(&mut oldest_first, false));
        assert_eq!(oldest_first.last().map(|m| m.id), Some(100));
        let mut newest_first: Vec<Message> = (1..=100).rev().map(message).collect();
        assert!(fit(&mut newest_first, true));
        assert_eq!(newest_first.first().map(|m| m.id), Some(100));
        let described = describe(&newest_first[..1], &|_| "Ana".into(), &|_| {
            "#general".into()
        });
        assert!(
            described[0]["text"]
                .as_str()
                .unwrap()
                .ends_with("(1500 more characters)")
        );
        assert_eq!(described[0]["channel"], "#general");
    }

    #[test]
    fn only_a_plain_file_is_copied_to_share() {
        let folder = std::env::temp_dir().join(format!("yaklet-share-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let plain = folder.join("notes.txt");
        std::fs::write(&plain, "hi").unwrap();
        let copy = copy_to_share(&plain).unwrap();
        assert_eq!(std::fs::read_to_string(&copy.path).unwrap(), "hi");
        let copied = copy.path.clone();
        drop(copy);
        assert!(!copied.exists(), "the copy goes with it");
        // A link, or a file with another name, isn't.
        std::os::unix::fs::symlink(&plain, folder.join("link")).unwrap();
        assert!(copy_to_share(&folder.join("link")).is_err());
        std::fs::hard_link(&plain, folder.join("other-name")).unwrap();
        assert!(copy_to_share(&plain).is_err());
        let _ = std::fs::remove_dir_all(&folder);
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
