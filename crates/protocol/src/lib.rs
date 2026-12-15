//! Types shared by the yaklet desktop app and the Cloudflare Worker.
//!
//! The top level holds the WebSocket chat protocol: every frame is a JSON text
//! frame holding one [`ClientMsg`] or [`ServerMsg`]. A client opens one socket
//! per workspace and receives everything for the channels it can see. [`api`]
//! holds the JSON bodies of the HTTP API (sign-in, workspaces, invites,
//! creating channels).

use serde::{Deserialize, Serialize};

pub mod api;
pub mod connect;
pub mod knowledge;
pub mod pages;

/// Longest message body the server accepts, in characters.
pub const MAX_BODY_CHARS: usize = 4000;
/// Longest display name or workspace name the server accepts, in characters.
pub const MAX_NAME_CHARS: usize = 32;
/// Longest channel name the server accepts, in characters.
pub const MAX_CHANNEL_NAME_CHARS: usize = 40;
/// Longest a channel's topic can be, in characters.
pub const MAX_TOPIC_CHARS: usize = 250;
/// Longest a status's words can be, in characters.
pub const MAX_STATUS_CHARS: usize = 100;
/// Most messages pinned in one channel at once.
pub const MAX_PINS: usize = 100;
/// Most messages one person can have saved in a workspace.
pub const MAX_SAVED: usize = 500;
/// Most labels one person can have in a workspace's sidebar.
pub const MAX_LABELS: usize = 50;
/// Longest a label's name can be, in characters.
pub const MAX_LABEL_CHARS: usize = 40;
/// Most people in one direct message, you included.
pub const MAX_DIRECT_PEOPLE: usize = 9;
/// Longest notifications can be paused for at once.
pub const MAX_PAUSE_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// Furthest ahead a status can say it ends; one for longer doesn't end.
pub const MAX_STATUS_MS: i64 = 366 * 24 * 60 * 60 * 1000;
/// Most agents one person can have in a workspace at once.
pub const MAX_AGENTS_EACH: usize = 5;
/// Longest an agent's message can be, in characters: an answer with code
/// in it runs longer than most people write.
pub const MAX_AGENT_BODY_CHARS: usize = 20_000;
/// Most steps an agent's message keeps: its latest.
pub const MAX_AGENT_STEPS: usize = 50;
/// Longest a step, a question or a note on an agent's message can be, in
/// characters.
pub const MAX_WORK_CHARS: usize = 300;

/// The kinds of agent the app knows how to run, as (id, name). An agent
/// of another kind still shows, under its id.
pub const AGENT_RUNTIMES: [(&str, &str); 5] = [
    ("claude-code", "Claude Code"),
    ("codex", "Codex"),
    ("opencode", "OpenCode"),
    ("gemini", "Gemini CLI"),
    ("goose", "Goose"),
];

/// What to call a kind of agent: its name, or its id if it isn't one of
/// [`AGENT_RUNTIMES`].
pub fn runtime_name(id: &str) -> &str {
    AGENT_RUNTIMES
        .iter()
        .find(|(known, _)| *known == id)
        .map_or(id, |(_, name)| name)
}

/// Whether `id` could name a kind of agent: a short lowercase word, maybe
/// with digits and hyphens, so it's safe to show anywhere.
pub fn is_runtime_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Mentions of more than one person, as (id, name) for [`find_mentions`]:
/// `@channel` and `@everyone` are everyone in the channel, and `@here`
/// those of them with the app open. The server turns them into the people
/// they mean, so a message's `mentions` never holds these ids.
pub const BROADCASTS: [(&str, &str); 3] = [
    ("!channel", "channel"),
    ("!everyone", "everyone"),
    ("!here", "here"),
];

/// Whether an id from [`find_mentions`] is one of the [`BROADCASTS`].
pub fn is_broadcast(id: &str) -> bool {
    id.starts_with('!')
}

/// Whether `name` is that of one of the [`BROADCASTS`], which nobody may
/// take.
pub fn is_broadcast_name(name: &str) -> bool {
    BROADCASTS
        .iter()
        .any(|(_, broadcast)| broadcast.eq_ignore_ascii_case(name.trim()))
}
/// Longest bio the server accepts, in characters.
pub const MAX_BIO_CHARS: usize = 500;
/// Largest picture of someone the server accepts, in bytes. The app sends
/// a small square one, far under this.
pub const MAX_PICTURE_BYTES: u64 = 5 * 1024 * 1024;
/// Widest or tallest a picture of someone can be, in pixels.
pub const MAX_PICTURE_SIDE: u32 = 2048;
/// The types a picture of someone can be: stills, which every app decodes
/// small and cheaply. The app sends one or the other.
pub const PICTURE_TYPES: [&str; 2] = ["image/png", "image/jpeg"];

/// Largest image the server accepts, in bytes.
pub const MAX_IMAGE_BYTES: u64 = 25 * 1024 * 1024;
/// Most images one message can carry.
pub const MAX_IMAGES_PER_MESSAGE: usize = 10;
/// Most different emoji one message can be reacted with.
pub const MAX_REACTIONS: usize = 20;
/// Largest file other than an image the server accepts, in bytes: as much
/// as Cloudflare lets one request carry on its free plan.
pub const MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;
/// Most files other than images one message can carry.
pub const MAX_FILES_PER_MESSAGE: usize = 10;
/// Longest image or file name the server keeps, in characters.
pub const MAX_FILE_NAME_CHARS: usize = 120;
/// The image types the server stores, which every browser and the desktop
/// app can show. The app converts other types before sending them: HEIC and
/// AVIF photos to JPEG, TIFF and BMP to PNG.
pub const IMAGE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    /// Everyone in the workspace can see it.
    #[default]
    Public,
    /// Only the people added to it can see it.
    Private,
    /// A conversation between two people, or a few: a group direct message.
    Direct,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub kind: ChannelKind,
    /// Empty for a direct message, which is shown under the other person's name.
    pub name: String,
    /// Who belongs to a private channel or direct message. For a public
    /// channel, which every member of the workspace can see, the guests
    /// added to it (see [`api::GuestAccess`]).
    pub member_ids: Vec<String>,
    /// What it's for, shown beside its name. Empty if nothing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub topic: String,
    /// Archived: read-only, and out of everyone's sidebar.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    /// Who made it; empty for #general, which nobody did.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub created_by: String,
    /// A group direct message, even once it's down to two people, as
    /// removing someone from the workspace can leave it: it's shown as a
    /// group, not as those two's own conversation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub group: bool,
    /// Shared with workspaces on other servers (see `docs/connect.md`):
    /// their organizations' names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared_with: Vec<String>,
    /// Its pages, as tabs beside its messages, in their order (see
    /// [`pages`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<pages::PageTab>,
}

impl Channel {
    /// Whether `user_id` can see it: anyone can see a public channel, and
    /// only its members a private channel or direct message.
    pub fn visible_to(&self, user_id: &str) -> bool {
        self.kind == ChannelKind::Public || self.member_ids.iter().any(|id| id == user_id)
    }

    /// The workspace's #general, which everyone stays in and which keeps
    /// its name.
    pub fn is_general(&self) -> bool {
        self.kind == ChannelKind::Public && self.name == "general"
    }

    /// Whether `user_id`, whose role in the workspace is `role`, may rename
    /// it, archive it and take people out of it: whoever made it, and the
    /// workspace's owners and admins. Not #general, nor a direct message.
    pub fn may_manage(&self, user_id: &str, role: api::Role) -> bool {
        self.kind != ChannelKind::Direct
            && !self.is_general()
            && (self.created_by == user_id || role.manages_people())
    }
}

/// Tidies a topic as typed: one line, without control or invisible
/// characters, trimmed. `None` if it's then longer than
/// [`MAX_TOPIC_CHARS`].
pub fn tidy_topic(typed: &str) -> Option<String> {
    let one_line: String = visible(typed)
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    let topic = one_line
        .split(' ')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (topic.chars().count() <= MAX_TOPIC_CHARS).then_some(topic)
}

/// Someone in the workspace, and what they've said about themselves here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub user_id: String,
    pub name: String,
    /// What they've written about themselves, up to [`MAX_BIO_CHARS`].
    /// Empty if nothing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bio: String,
    /// The picture they've chosen, shown in place of the default figure.
    /// Fetched from `/workspaces/{id}/pictures/{id}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<ImageInfo>,
    /// Whether they're an owner or admin here.
    #[serde(default, skip_serializing_if = "api::Role::is_member")]
    pub role: api::Role,
    /// Removed from the workspace. They stay among its people so what they
    /// said still has a name and face, but they can't be messaged, added
    /// to channels or mentioned.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    /// What they say they're up to, if anything, shown beside their name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// For an agent, rather than a person: whose it is, and what kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<Agent>,
    /// For a guest: they see only the channels they're added to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<api::GuestAccess>,
    /// For an app's bot, rather than a person: who added it. It belongs to
    /// the workspace, and posts through yaklet's API and webhooks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<BotOf>,
    /// For someone in another workspace, in a channel shared with it: their
    /// organization's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external: Option<String>,
}

/// An app's bot: a member that posts through yaklet's API and webhooks,
/// with a token rather than a sign-in (see `api::App`). It belongs to the
/// workspace, so it keeps working when whoever added it leaves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotOf {
    /// Who added it.
    pub added_by: String,
}

/// An AI agent someone runs on their own computer, such as Claude Code or
/// Codex, in the workspace as a member. It has no sign-in of its own: its
/// owner's app speaks for it, and it's online while that app runs it (see
/// [`ClientMsg::Host`]). Only its owner can add it to a private channel or
/// message it directly, and it goes when they do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    /// Whose it is.
    pub owner_id: String,
    /// What kind it is: one of [`AGENT_RUNTIMES`], or something
    /// [`is_runtime_id`] allows.
    pub runtime: String,
    /// The model it uses, by name, as its owner's app says: up to
    /// [`MAX_MODEL_CHARS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// Longest an agent's model's name can be, in characters.
pub const MAX_MODEL_CHARS: usize = 60;

/// What someone says they're up to, beside their name: an emoji and a few
/// words, as "📅 In a meeting", until a time or until they change it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub emoji: String,
    /// Up to [`MAX_STATUS_CHARS`]. Empty for the emoji alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// When it clears itself, in milliseconds since the Unix epoch. `None`
    /// keeps it until it's changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_ms: Option<i64>,
}

impl Status {
    /// Whether it still holds at `now_ms`.
    pub fn current(&self, now_ms: i64) -> bool {
        self.until_ms.is_none_or(|until| until > now_ms)
    }
}

/// Tidies a status as typed: its words on one line, without control or
/// invisible characters, and an emoji, 💬 if none was chosen. `Ok(None)` is
/// no status at all, with neither words nor an emoji. An error says what's
/// wrong with it.
pub fn tidy_status(status: &Status) -> Result<Option<Status>, String> {
    let text = visible(&status.text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    // A joiner at either end joins nothing, and alone would look empty.
    let text = text.trim_matches('\u{200D}').trim().to_string();
    if text.chars().count() > MAX_STATUS_CHARS {
        return Err(format!(
            "A status can be up to {MAX_STATUS_CHARS} characters."
        ));
    }
    let emoji = status.emoji.trim();
    if emoji.is_empty() && text.is_empty() {
        return Ok(None);
    }
    let emoji = if emoji.is_empty() { "💬" } else { emoji };
    if !is_reaction(emoji) {
        return Err("Choose an emoji for your status.".to_string());
    }
    Ok(Some(Status {
        emoji: emoji.to_string(),
        text,
        until_ms: status.until_ms,
    }))
}

/// Tidies a bio as typed: control and invisible characters go, as a
/// direction override would turn the text after it around (see
/// [`visible`]), tabs become spaces, and spaces and blank lines at either
/// end and at the ends of lines go. Line breaks stay. `None` if it's then
/// longer than [`MAX_BIO_CHARS`].
pub fn tidy_bio(typed: &str) -> Option<String> {
    let kept: String = typed
        .chars()
        .filter_map(|c| match c {
            '\n' => Some('\n'),
            '\t' => Some(' '),
            c if c.is_control() || is_invisible(c) => None,
            c => Some(c),
        })
        .collect();
    let lines: Vec<&str> = kept.split('\n').map(str::trim_end).collect();
    let bio = lines.join("\n").trim().to_string();
    (bio.chars().count() <= MAX_BIO_CHARS).then_some(bio)
}

/// Which AI features a workspace has on. Owners and admins choose each,
/// or turn them all off at once, and whoever runs a server can turn them
/// off for every workspace on it (see `api::AiSettings`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiFeatures {
    /// Agents, and everything they use: models, web search, their tools,
    /// the vault's secrets.
    #[serde(default = "yes")]
    pub agents: bool,
    /// Talking instead of typing, and voice messages, which Whisper writes
    /// down on each person's computer.
    #[serde(default = "yes")]
    pub voice: bool,
}

impl Default for AiFeatures {
    fn default() -> Self {
        Self {
            agents: true,
            voice: true,
        }
    }
}

impl AiFeatures {
    /// Every AI feature off.
    pub fn none() -> Self {
        Self {
            agents: false,
            voice: false,
        }
    }

    pub fn any(self) -> bool {
        self.agents || self.voice
    }

    pub fn all(&self) -> bool {
        self.agents && self.voice
    }
}

fn yes() -> bool {
    true
}

/// Which web tools the workspace's agents have, while web search is on:
/// owners and admins choose (see `api::WebTools`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebToolSet {
    /// `web_search`.
    #[serde(default)]
    pub search: bool,
    /// `read_web_page`.
    #[serde(default)]
    pub pages: bool,
}

impl WebToolSet {
    /// Both, or neither.
    pub fn all(on: bool) -> Self {
        Self {
            search: on,
            pages: on,
        }
    }

    pub fn any(self) -> bool {
        self.search || self.pages
    }

    pub fn none(&self) -> bool {
        !self.any()
    }
}

/// A label in someone's sidebar, theirs alone: a name, and the channels
/// and direct messages they've put under it, in order, as Slack's sidebar
/// sections. A conversation is under one label at most; those under none
/// stay in Channels and Direct messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    /// Made up by the app that made it: up to 40 letters, digits, `-` or `_`.
    pub id: String,
    /// Up to [`MAX_LABEL_CHARS`], on one line.
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel_ids: Vec<String>,
    /// Folded in the sidebar, showing only its name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
}

/// One change to someone's labels (see [`change_labels`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LabelChange {
    /// A new label, last, with `channel_id` under it if there's one.
    Create {
        label_id: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        channel_id: Option<String>,
    },
    Rename {
        label_id: String,
        name: String,
    },
    /// Takes a label away; its conversations go back where they were.
    Delete {
        label_id: String,
    },
    /// Puts `channel_id` under `label_id`, or under none.
    Move {
        channel_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label_id: Option<String>,
    },
    /// Folds a label away, or shows what's under it.
    Fold {
        label_id: String,
        collapsed: bool,
    },
}

/// `labels` with `change` made to them. Each change done twice is the same
/// as once, and one about a label that isn't there changes nothing, so the
/// server and an app waiting to hear back come to the same labels. Check
/// what comes out with [`tidy_labels`].
pub fn change_labels(mut labels: Vec<Label>, change: &LabelChange) -> Vec<Label> {
    fn put(labels: &mut [Label], channel_id: &str, label_id: Option<&str>) {
        for label in labels.iter_mut() {
            label.channel_ids.retain(|id| id != channel_id);
            if Some(label.id.as_str()) == label_id {
                label.channel_ids.push(channel_id.to_string());
            }
        }
    }
    let at = |labels: &[Label], id: &str| labels.iter().position(|label| label.id == id);
    match change {
        LabelChange::Create {
            label_id,
            name,
            channel_id,
        } => {
            if at(&labels, label_id).is_none() {
                labels.push(Label {
                    id: label_id.clone(),
                    name: name.clone(),
                    channel_ids: Vec::new(),
                    collapsed: false,
                });
            }
            if let Some(channel_id) = channel_id {
                put(&mut labels, channel_id, Some(label_id));
            }
        }
        LabelChange::Rename { label_id, name } => {
            if let Some(ix) = at(&labels, label_id) {
                labels[ix].name = name.clone();
            }
        }
        LabelChange::Delete { label_id } => labels.retain(|label| label.id != *label_id),
        LabelChange::Move {
            channel_id,
            label_id,
        } => {
            if label_id
                .as_deref()
                .is_none_or(|id| at(&labels, id).is_some())
            {
                put(&mut labels, channel_id, label_id.as_deref());
            }
        }
        LabelChange::Fold {
            label_id,
            collapsed,
        } => {
            if let Some(ix) = at(&labels, label_id) {
                labels[ix].collapsed = *collapsed;
            }
        }
    }
    labels
}

/// Tidies someone's labels as the server keeps them: names on one line
/// without control or invisible characters, a conversation under one label
/// at most (its first), and ids that are ids. An error says what's wrong:
/// too many, a name empty or too long, an id that isn't one, or an id used
/// twice.
pub fn tidy_labels(labels: Vec<Label>) -> Result<Vec<Label>, String> {
    if labels.len() > MAX_LABELS {
        return Err(format!("You can have up to {MAX_LABELS} labels."));
    }
    let mut ids = std::collections::HashSet::new();
    let mut placed = std::collections::HashSet::new();
    let mut tidied = Vec::with_capacity(labels.len());
    for label in labels {
        let id_ok = !label.id.is_empty()
            && label.id.len() <= 40
            && label
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !id_ok || !ids.insert(label.id.clone()) {
            return Err("A label's id is missing, too long or used twice.".to_string());
        }
        let name = visible(&label.name)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if name.is_empty() {
            return Err("A label needs a name.".to_string());
        }
        if name.chars().count() > MAX_LABEL_CHARS {
            return Err(format!(
                "A label's name can be up to {MAX_LABEL_CHARS} characters."
            ));
        }
        let channel_ids = label
            .channel_ids
            .into_iter()
            .filter(|id| placed.insert(id.clone()))
            .collect();
        tidied.push(Label {
            id: label.id,
            name,
            channel_ids,
            collapsed: label.collapsed,
        });
    }
    Ok(tidied)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Increases with every message in a workspace.
    pub id: i64,
    pub channel_id: String,
    pub author_id: String,
    /// The author's display name when the message was sent.
    pub author: String,
    /// Empty when the message is only images.
    pub body: String,
    /// Milliseconds since the Unix epoch, stamped by the server.
    pub sent_at_ms: i64,
    /// Images shared with the message, in the order they were added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageInfo>,
    /// Other files shared with it, such as PDFs, in the order they were
    /// added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FileInfo>,
    /// What the links in it point to. Empty when sent; the server fills
    /// them in a moment later with [`ServerMsg::Previews`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub previews: Vec<LinkPreview>,
    /// Emoji people reacted with, in the order they were first used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<Reaction>,
    /// The id the sender's app gave it in [`ClientMsg::Send`], so the app
    /// knows it arrived.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// Who it mentions, by user id, as the server found them with
    /// [`find_mentions`] when it was sent: only people who can see the
    /// channel, and never the author.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<String>,
    /// When its author last changed its text, if they have; milliseconds
    /// since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at_ms: Option<i64>,
    /// For a reply in a thread: the message it replies to, in the same
    /// channel. Replies aren't in a channel's history, only in their
    /// thread's (see [`ClientMsg::LoadThread`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<i64>,
    /// For a message with replies: how many, and who wrote them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replies: Option<Replies>,
    /// For a reply just sent: who's in its thread, besides whoever sent it
    /// (who started it and who replied before), so their apps can tell
    /// them. Empty in history.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thread_people: Vec<String>,
    /// Who pinned it to its channel, if it's pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_by: Option<String>,
    /// For an agent's message: how its work on it is going.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<Work>,
}

/// How an agent's work on a message is going: while it's working, its
/// message grows as it writes (see [`ClientMsg::Progress`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    pub state: WorkState,
    /// What it's done along the way, oldest first: at most
    /// [`MAX_AGENT_STEPS`], the latest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    /// What it's waiting for its owner to allow, such as "Run `npm test`".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asking: Option<String>,
    /// Why it stopped short, if it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkState {
    Working,
    Done,
    /// Its owner stopped it.
    Stopped,
    /// It couldn't go on: see the note.
    Failed,
}

/// Something an agent did: read a file, ran a command, searched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// As the agent put it, such as "Read src/main.rs".
    pub title: String,
    pub status: StepStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Running,
    Done,
    Failed,
}

/// `work` as the server keeps it: each step, question and note on one line
/// of at most [`MAX_WORK_CHARS`], without control or invisible characters,
/// and only the latest [`MAX_AGENT_STEPS`] steps.
pub fn tidy_work(work: &Work) -> Work {
    let line = |text: &str| -> String {
        let one = visible(text);
        let one = one.split_whitespace().collect::<Vec<_>>().join(" ");
        if one.chars().count() <= MAX_WORK_CHARS {
            return one;
        }
        let cut: String = one.chars().take(MAX_WORK_CHARS - 1).collect();
        format!("{}…", cut.trim_end())
    };
    let skip = work.steps.len().saturating_sub(MAX_AGENT_STEPS);
    Work {
        state: work.state,
        steps: work.steps[skip..]
            .iter()
            .map(|step| Step {
                title: line(&step.title),
                status: step.status,
            })
            .collect(),
        asking: work
            .asking
            .as_deref()
            .map(line)
            .filter(|text| !text.is_empty()),
        note: work
            .note
            .as_deref()
            .map(line)
            .filter(|text| !text.is_empty()),
    }
}

/// The replies to a message, as shown under it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replies {
    pub count: u32,
    /// The newest reply's id, and when it was sent.
    pub newest_id: i64,
    pub newest_at_ms: i64,
    /// Who has replied, most recently first, each once, up to
    /// [`MAX_REPLIERS`].
    pub user_ids: Vec<String>,
}

/// How often an app says its person is still typing, in milliseconds.
pub const TYPING_EVERY_MS: u64 = 3000;
/// How long someone shows as typing after the last word of it, in
/// milliseconds: twice [`TYPING_EVERY_MS`], so one lost along the way
/// doesn't make it flicker.
pub const TYPING_FOR_MS: u64 = 6000;

/// What a browser sends, as text, to check its connection still works, and
/// what comes back. A browser can't send a WebSocket ping frame; Cloudflare
/// answers this one without waking the workspace.
pub const PING: &str = "ping";
pub const PONG: &str = "pong";

/// Most people listed as having replied to a message.
pub const MAX_REPLIERS: usize = 50;
/// Most replies a thread's history holds: its oldest past this aren't
/// sent.
pub const MAX_THREAD_REPLIES: usize = 1000;

/// Most unread messages counted in a channel; the app shows more as "99+".
pub const MAX_UNREAD_COUNTED: u32 = 100;

/// What you haven't read of a channel yet, as of connecting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unread {
    pub channel_id: String,
    /// Messages from other people since you last read it, up to
    /// [`MAX_UNREAD_COUNTED`].
    pub messages: u32,
    /// How many of those mention you, up to [`MAX_UNREAD_COUNTED`].
    #[serde(default)]
    pub mentions: u32,
    /// The id of the newest of them.
    pub newest: i64,
    /// How far you'd read: the id of the last message before these, or 0.
    /// Mentions after it are new to you. A server from before this says 0.
    #[serde(default)]
    pub after: i64,
}

/// One emoji on a message, and who reacted with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    pub emoji: String,
    /// In the order they reacted.
    pub user_ids: Vec<String>,
}

/// Whether `c` takes no space and draws nothing, so it can hide in a name:
/// zero-width spaces, direction overrides and the like. The joiner (U+200D)
/// isn't counted, as emoji are built with it.
pub fn is_invisible(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x061C | 0x115F | 0x1160 | 0x180E | 0x200B..=0x200C | 0x200E..=0x200F
        | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFFB)
}

/// `text` without control or invisible characters, with line breaks and
/// tabs as spaces: what's safe to show as a name on one line.
pub fn visible(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\n' | '\r' | '\t' => Some(' '),
            c if c.is_control() || is_invisible(c) => None,
            c => Some(c),
        })
        .collect()
}

/// `name` without the marks that only choose a character's style or join
/// it to the next, and with every kind of space, and runs of them, as one:
/// as it's kept, so it's typed as it looks.
pub fn spaced(name: &str) -> String {
    name.chars()
        .filter(|c| {
            !matches!(*c as u32,
                0x034F | 0x180E | 0x200B..=0x200F | 0x2060..=0x2064 | 0xFE00..=0xFE0F | 0xFEFF)
        })
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect::<String>()
        .split(' ')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `name` as mentions are matched: [`spaced`], lowercase, and with a curly
/// apostrophe as a straight one, as keyboards type it.
pub fn folded(name: &str) -> String {
    spaced(name).to_lowercase().replace('\u{2019}', "'")
}

/// How a new agent's or app's name meets someone else's, for mentions,
/// which take the longest name that fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamesMeet {
    /// Neither starts the other.
    Apart,
    /// The same, or one starts the other and then a word ends: as "Ana
    /// can", which `@Ana can you…` would reach.
    Clash,
    /// The new one is the other's own thing: "Ana's Claude".
    Own,
    /// One is the other with a number after it: "Claude 2".
    Numbered,
}

pub fn names_meet(new: &str, other: &str) -> NamesMeet {
    let (new, other) = (folded(new), folded(other));
    if new.is_empty() || other.is_empty() {
        return NamesMeet::Apart;
    }
    if new == other {
        return NamesMeet::Clash;
    }
    let after = |long: &str, short: &str| -> Option<String> {
        let rest = long.strip_prefix(short)?;
        let word_ends = rest
            .chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        word_ends.then(|| rest.to_string())
    };
    let numbered = |rest: &str| {
        rest.strip_prefix(' ')
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    };
    if let Some(rest) = after(&new, &other) {
        if rest
            .strip_prefix("'s ")
            .is_some_and(|thing| !thing.is_empty())
        {
            return NamesMeet::Own;
        }
        return if numbered(&rest) {
            NamesMeet::Numbered
        } else {
            NamesMeet::Clash
        };
    }
    match after(&other, &new) {
        Some(rest) if numbered(&rest) => NamesMeet::Numbered,
        Some(_) => NamesMeet::Clash,
        None => NamesMeet::Apart,
    }
}

/// Whether a new agent or app couldn't be called `new` beside someone
/// called `other`, as mentions of one could reach the other. Its owner's
/// own thing ("Ana's Claude", by Ana) and a numbered one beside another
/// agent or app ("Claude 2") are fine: nobody writes `@Ana's Claude` or
/// `@Claude 2` meaning Ana or Claude. Beside a person, a number isn't:
/// `@Ana 5 minutes late` is for Ana.
pub fn name_mixes_up(new: &str, other: &str, other_is_owner: bool, other_is_bot: bool) -> bool {
    match names_meet(new, other) {
        NamesMeet::Apart => false,
        NamesMeet::Clash => true,
        NamesMeet::Own => !other_is_owner,
        NamesMeet::Numbered => !other_is_bot,
    }
}

/// `text` on one line, without hidden characters or runs of spaces, at most
/// `most` characters long: a name from somewhere else, tidied.
pub fn one_line(text: &str, most: usize) -> String {
    visible(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(most)
        .collect()
}

/// Whether `id` is an id from somewhere else that's safe to keep and put
/// in a path: letters, digits, `-` and `_`, up to 64 of them.
pub fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Whether `text` can be a reaction: one short emoji, not words, and no
/// invisible characters.
///
/// The server has no list of every emoji, so this goes by what emoji are
/// made of: a pictograph, the emoji variation selector (U+FE0F) or a keycap
/// (U+20E3), with joiners (U+200D) and tag characters for flags allowed in
/// between. Letters never are, nor digits outside a keycap like 1️⃣.
pub fn is_reaction(text: &str) -> bool {
    if text.is_empty() || text.len() > 32 {
        return false;
    }
    // A keycap is one digit, # or * with the keycap mark, as in 1️⃣.
    if text.contains('\u{20E3}') {
        let mut chars = text.chars();
        let base = chars.next();
        let rest = chars.as_str();
        return base.is_some_and(|c| c.is_ascii_digit() || c == '#' || c == '*')
            && (rest == "\u{20E3}" || rest == "\u{FE0F}\u{20E3}");
    }
    // Tag letters belong only after a black flag, as in 🏴󠁧󠁢󠁳󠁣󠁴󠁿 (Scotland).
    let tagged_flag = text.starts_with('\u{1F3F4}');
    let mut pictures = 0;
    for c in text.chars() {
        let code = c as u32;
        if is_pictograph(code) {
            pictures += 1;
        } else if !(matches!(code, 0xFE0F | 0x200D)
            || (tagged_flag && (0xE0020..=0xE007F).contains(&code)))
        {
            // Anything else isn't part of an emoji: letters, punctuation,
            // invisible characters.
            return false;
        }
    }
    pictures > 0
}

/// Whether a character is an emoji's picture, rather than a mark that joins
/// pictures (U+200D), asks for the emoji style (U+FE0F), or tags a flag.
/// The emoji blocks from U+1F000, which include skin tones and the letters
/// of flags, and the older symbols that are emoji.
fn is_pictograph(code: u32) -> bool {
    matches!(code,
        0x1F000..=0x1FAFF
        | 0x00A9 | 0x00AE | 0x203C | 0x2049 | 0x2122 | 0x2139
        | 0x2194..=0x2199 | 0x21A9..=0x21AA
        | 0x231A..=0x231B | 0x2328 | 0x23CF | 0x23E9..=0x23F3 | 0x23F8..=0x23FA
        | 0x24C2 | 0x25AA..=0x25AB | 0x25B6 | 0x25C0 | 0x25FB..=0x25FE
        | 0x2600..=0x27BF
        | 0x2934..=0x2935 | 0x2B05..=0x2B07 | 0x2B1B..=0x2B1C | 0x2B50 | 0x2B55
        | 0x3030 | 0x303D | 0x3297 | 0x3299)
}

/// What a link in a message points to, as the server found it. A link
/// straight to a picture or GIF has only `image`, to show as it is; a page
/// has a title or description, and maybe a picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkPreview {
    /// The address that was fetched, from [`link_url`].
    pub url: String,
    /// The site's name, such as "GitHub".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// A copy the server keeps, fetched like any shared image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageInfo>,
}

impl LinkPreview {
    /// A link straight to a picture or GIF, shown as the picture.
    pub fn is_media(&self) -> bool {
        self.image.is_some()
            && self.site.is_none()
            && self.title.is_none()
            && self.description.is_none()
    }
}

/// An image someone shared. Its bytes are at
/// `GET /workspaces/{workspace}/images/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageInfo {
    pub id: String,
    /// The file name it was shared under, such as "receipt.jpg".
    pub name: String,
    /// One of [`IMAGE_TYPES`].
    pub content_type: String,
    /// In bytes.
    pub size: u64,
    /// In pixels, the right way up: a portrait photo is taller than wide even
    /// when its camera stored it sideways.
    pub width: u32,
    pub height: u32,
}

/// A file someone shared that isn't an image, such as an invoice as a PDF.
/// Its bytes are at `GET /workspaces/{workspace}/files/{id}`, which always
/// downloads it rather than showing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    pub id: String,
    /// The name it was shared under, such as "invoice-1042.pdf".
    pub name: String,
    /// What the sender's computer said it is, such as "application/pdf";
    /// see [`file_type`].
    pub content_type: String,
    /// In bytes.
    pub size: u64,
    /// A picture of it, such as its first page, made by the sender's app,
    /// to show in the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<ImageInfo>,
}

/// A file's type as the server keeps it: `type/subtype` in lowercase, from
/// what was sent, or "application/octet-stream" (bytes of no particular
/// kind) when that doesn't look like a type.
pub fn file_type(sent: &str) -> String {
    let essence = sent.split(';').next().unwrap_or_default().trim();
    let plausible = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '_'))
    };
    match essence.split_once('/') {
        Some((kind, subtype)) if plausible(kind) && plausible(subtype) => {
            essence.to_ascii_lowercase()
        }
        _ => "application/octet-stream".to_string(),
    }
}

/// Sent by the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Send {
        channel_id: String,
        /// May be empty when there are images.
        body: String,
        /// Images to share with the message, already uploaded to this
        /// channel by the sender and not yet sent.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        image_ids: Vec<String>,
        /// Other files to share with it, uploaded the same way.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        file_ids: Vec<String>,
        /// A unique id the app makes up, sent back on the posted message
        /// (or an [`ServerMsg::Error`]). Sending the same id twice posts it
        /// once, so an app unsure whether it arrived can send it again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_id: Option<String>,
        /// Replies in the thread of this message, which must be in the same
        /// channel and not a reply itself.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_id: Option<i64>,
        /// Sends it as this agent of yours, which this socket runs (see
        /// [`ClientMsg::Host`]), where it can see. Its `body` can then be
        /// empty while it starts work, and up to [`MAX_AGENT_BODY_CHARS`];
        /// it mentions nobody. The `client_id` comes back to your sockets.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent_id: Option<String>,
        /// An agent's work on it, so far.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        work: Option<Work>,
    },
    /// Changes a message of an agent this socket runs as it works: its text
    /// so far and how its work is going. Answered with
    /// [`ServerMsg::Edited`], to everyone who can see it, without marking
    /// it edited.
    Progress {
        channel_id: String,
        message_id: i64,
        body: String,
        work: Work,
    },
    /// Asks for a message and its replies, oldest first; answered with
    /// [`ServerMsg::Thread`], or [`ServerMsg::Deleted`] if it's gone.
    LoadThread {
        channel_id: String,
        parent_id: i64,
        /// An id the app makes up for an answer it wants for itself, as an
        /// agent's tools do, rather than to show: sent back on the answer,
        /// and on a refusal as `request:<id>`. With one, a thread that isn't
        /// there is refused, not said to be deleted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// You're typing in a channel, or in a thread's reply box: sent every
    /// [`TYPING_EVERY_MS`] while you are. Passed on to the others who can
    /// see it as [`ServerMsg::Typing`]; nothing is kept.
    Typing {
        channel_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_id: Option<i64>,
    },
    /// Asks for a page of a channel's messages; answered with
    /// [`ServerMsg::History`]. With none of `before`, `after` and `around`,
    /// the most recent; with more than one, `around` wins, then `after`.
    LoadHistory {
        channel_id: String,
        /// Only messages older than this id, for the page before those
        /// loaded already.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<i64>,
        /// Only messages newer than this id, for the page after those
        /// loaded already, when they stop short of the newest.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<i64>,
        /// The messages either side of this one and it, to show it in
        /// context, as when a search finds it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        around: Option<i64>,
        /// An id the app makes up for an answer it wants for itself, as an
        /// agent's tools do, rather than to show: sent back on the answer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// Looks for messages in the channels you can see; answered with
    /// [`ServerMsg::SearchResults`]. `query` is as typed: see
    /// [`parse_search`].
    Search {
        query: String,
        /// Only messages older than this id, for the page of results after
        /// those shown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<i64>,
        /// An id the app makes up for an answer it wants for itself, as an
        /// agent's tools do, rather than to show: sent back on the answer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// Adds (`on`) or takes back a reaction to a message.
    React {
        channel_id: String,
        message_id: i64,
        emoji: String,
        on: bool,
    },
    /// You've seen a channel up to this message. The server remembers it, so
    /// unread counts come back right after a restart and on other devices.
    Read { channel_id: String, message_id: i64 },
    /// Changes the text of a message you sent. Answered with
    /// [`ServerMsg::Edited`], to everyone who can see it.
    Edit {
        channel_id: String,
        message_id: i64,
        body: String,
    },
    /// Deletes a message you sent, with its images, for everyone. Answered
    /// with [`ServerMsg::Deleted`].
    Delete { channel_id: String, message_id: i64 },
    /// Pins a message to its channel, for everyone, or unpins it. Answered
    /// with [`ServerMsg::Pinned`], to everyone who can see the channel. At
    /// most [`MAX_PINS`] in one channel.
    Pin {
        channel_id: String,
        message_id: i64,
        pinned: bool,
    },
    /// Asks for a channel's pinned messages; answered with
    /// [`ServerMsg::Pins`].
    LoadPins { channel_id: String },
    /// Saves a message for later, for you alone, or stops saving it.
    /// Answered with [`ServerMsg::Saved`], to all your devices, even when
    /// it was already as asked. At most [`MAX_SAVED`]. Saving needs only to
    /// see the channel, archived or not; unsaving, not even that.
    Save {
        channel_id: String,
        message_id: i64,
        saved: bool,
    },
    /// Asks for the messages you've saved; answered with
    /// [`ServerMsg::SavedMessages`].
    LoadSaved,
    /// Mutes a channel or direct message for you, or unmutes it: it
    /// doesn't notify you, even of mentions. Answered with
    /// [`ServerMsg::Muted`], to all your devices.
    Mute { channel_id: String, muted: bool },
    /// Closes a channel or direct message for you, or opens it again: out
    /// of your sidebar, without leaving it, until something for you comes
    /// in it (a direct message, or a mention) or you open it. Answered with
    /// [`ServerMsg::Closed`], to all your devices.
    Close { channel_id: String, closed: bool },
    /// One change to your sidebar's labels, made to them as the server has
    /// them, so changes from several devices, or made offline, all count.
    /// Each is the same done twice, so an app sends again what it hasn't
    /// heard back about. Answered with [`ServerMsg::Labels`] carrying
    /// `request`, to all your devices, with an [`ServerMsg::Error`] first
    /// if it was refused (and the labels as they were).
    ChangeLabels {
        change: LabelChange,
        /// Made up by the app, to know its answer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// Pauses your notifications in this workspace until then, in
    /// milliseconds since the Unix epoch, at most [`MAX_PAUSE_MS`] away, or
    /// with `None` resumes them. Answered with [`ServerMsg::Paused`], to all
    /// your devices.
    Pause {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until_ms: Option<i64>,
    },
    /// The agents of yours this app runs, from now on: they're online, as a
    /// [`ServerMsg::Presence`] tells everyone, while this socket is open or
    /// until it says otherwise. Replaces what it said before. Ids that
    /// aren't your agents are left out.
    Host { agent_ids: Vec<String> },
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
        /// The channels with messages you haven't read.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        unread: Vec<Unread>,
        /// Whether the server takes [`ClientMsg::Search`] and pages of
        /// history `after` and `around` a message. A server from before
        /// them says nothing, which is false.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        search: bool,
        /// Who has the app open in this workspace now, you included, and
        /// the agents being run.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        online: Vec<String>,
        /// Whether every member may invite people, not only owners and
        /// admins.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        members_can_invite: bool,
        /// The public channels among `channels` that you've left: out of
        /// your sidebar until you join them again.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        left: Vec<String>,
        /// The channels and direct messages you've muted.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        muted: Vec<String>,
        /// Until when your notifications are paused, if they are.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        paused_until: Option<i64>,
        /// The ids of the messages you've saved for later, in the channels
        /// you can still see.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        saved: Vec<i64>,
        /// The channels and direct messages you've closed.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        closed: Vec<String>,
        /// Your sidebar's labels, with the conversations you can see under
        /// them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        labels: Vec<Label>,
        /// Which web tools the workspace's agents have: searching the web,
        /// reading pages, both or neither (see `api::WebTools`).
        #[serde(default, skip_serializing_if = "WebToolSet::none")]
        web_tools: WebToolSet,
        /// Which AI features the workspace has on: all of them unless said.
        #[serde(default, skip_serializing_if = "AiFeatures::all")]
        ai: AiFeatures,
    },
    /// Someone pinned a message, or with `pinned_by: None` unpinned it.
    Pinned {
        channel_id: String,
        message_id: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pinned_by: Option<String>,
    },
    /// A channel's pinned messages, the most recently pinned first,
    /// answering [`ClientMsg::LoadPins`].
    Pins {
        channel_id: String,
        messages: Vec<Message>,
    },
    /// You saved a message for later, or stopped saving it, maybe on
    /// another device, or it was forgotten as you were taken out of its
    /// channel.
    Saved {
        channel_id: String,
        message_id: i64,
        saved: bool,
    },
    /// The messages you've saved, the most recently saved first, in the
    /// channels you can still see, answering [`ClientMsg::LoadSaved`]. Each
    /// comes with its images and files, but not its reactions, previews or
    /// replies, which the list doesn't show.
    SavedMessages { messages: Vec<Message> },
    /// You closed a channel or opened it again, maybe on another device.
    Closed { channel_id: String, closed: bool },
    /// Your sidebar's labels now, maybe changed on another device. With
    /// the `request` of the [`ClientMsg::ChangeLabels`] it answers.
    Labels {
        labels: Vec<Label>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// You muted or unmuted a channel, maybe on another device.
    Muted { channel_id: String, muted: bool },
    /// Which web tools the workspace's agents have changed: web search
    /// was turned on or off, or what they can do with it, to everyone in it.
    WebTools { tools: WebToolSet },
    /// Which AI features the workspace has on changed, to everyone in it.
    Ai { features: AiFeatures },
    /// You paused your notifications until then, or resumed them with
    /// `None`, maybe on another device.
    Paused {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until_ms: Option<i64>,
    },
    /// You joined or left a public channel, maybe on another device.
    Joined { channel_id: String, joined: bool },
    /// An owner or admin changed the workspace's settings, or its primary
    /// owner handed it to someone: who it is now.
    Settings {
        members_can_invite: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        primary_owner_id: Option<String>,
    },
    /// An owner or admin changed the vault: what's in it now.
    Vault { secrets: Vec<api::Secret> },
    /// Someone opened the app in this workspace, having had it closed
    /// everywhere, or closed it everywhere they had it open; or an agent
    /// started or stopped being run.
    Presence { user_id: String, online: bool },
    /// Someone else is typing in a channel you can see, or in a thread's
    /// reply box: until they send it, or [`TYPING_FOR_MS`] pass without
    /// another.
    Typing {
        channel_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_id: Option<i64>,
        user_id: String,
    },
    /// A page of a channel's messages, oldest first.
    History {
        channel_id: String,
        messages: Vec<Message>,
        /// The `before`, `after` or `around` this answers: all `None` for
        /// the most recent page.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        around: Option<i64>,
        /// Whether there are older messages still to load, before these.
        #[serde(default)]
        more: bool,
        /// Whether there are newer ones, after these: only ever for a page
        /// `after` or `around` a message.
        #[serde(default)]
        newer: bool,
        /// The `request` of what it answers, if it had one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// A message and its replies, oldest first, answering
    /// [`ClientMsg::LoadThread`]. At most [`MAX_THREAD_REPLIES`], the
    /// newest.
    Thread {
        channel_id: String,
        parent: Message,
        replies: Vec<Message>,
        /// The `request` of what it answers, if it had one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// A message's replies after one was sent or deleted: `None` once there
    /// are none. A reply itself comes as a [`ServerMsg::Message`] first.
    Replies {
        channel_id: String,
        message_id: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        replies: Option<Replies>,
    },
    /// What a [`ClientMsg::Search`] found, newest first, from channels you
    /// can see. Replies are found too, and have their `parent_id`.
    SearchResults {
        /// The search, as it was sent, so an answer to an older one can be
        /// told apart.
        query: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<i64>,
        messages: Vec<Message>,
        /// Whether older messages match too.
        #[serde(default)]
        more: bool,
        /// The `request` of what it answers, if it had one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<String>,
    },
    /// A message someone just posted, including the sender's own.
    Message(Message),
    /// A channel you can now see, or one whose name, topic, members or
    /// archiving changed. A private channel that no longer lists you is one
    /// you've left or been taken out of.
    Channel(Channel),
    /// One of a page's values changed, or with `value` null, went (see
    /// `pages.rs`): for the page to draw again wherever it's open.
    PageData {
        channel_id: String,
        page_id: String,
        key: String,
        value: serde_json::Value,
        updated_by: String,
        updated_at_ms: i64,
    },
    /// A channel you can no longer see, such as one a guest was taken out
    /// of.
    ChannelGone { channel_id: String },
    /// Someone joined the workspace, changed their name, profile or role,
    /// or was removed.
    Person(Person),
    /// Previews of the links in a message, found after it was sent.
    Previews {
        channel_id: String,
        message_id: i64,
        previews: Vec<LinkPreview>,
    },
    /// A message's reactions, after someone added or took one back.
    Reactions {
        channel_id: String,
        message_id: i64,
        reactions: Vec<Reaction>,
    },
    /// You read a channel up to this message, maybe on another device, or
    /// by sending a message to it.
    Read {
        channel_id: String,
        message_id: i64,
        /// What's still unread after it, as of now: messages that came in
        /// after it. `None` when there are none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unread: Option<Unread>,
    },
    /// A message its author changed, as it is now. Its link previews come
    /// afterwards with [`ServerMsg::Previews`] if its links changed.
    Edited(Message),
    /// A message its author deleted. Anyone who hadn't read it also gets a
    /// [`ServerMsg::Read`] with what's unread now; the same goes for an
    /// edit that changes who a message mentions. Deleting a message with
    /// replies deletes them too, each with one of these, before it.
    Deleted { channel_id: String, message_id: i64 },
    /// Something this app asked for that the server refused, such as a
    /// message it couldn't post. Sent only to the socket that asked.
    Error {
        /// The [`ClientMsg::Send`] it's about, if it's about one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_id: Option<String>,
        message: String,
    },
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

/// Tidies the name an image is shared under: no folders, no control
/// characters, and at most [`MAX_FILE_NAME_CHARS`] characters, keeping the
/// extension when it has to shorten it.
pub fn image_name(raw: &str) -> String {
    tidy_name(raw, "image")
}

/// Tidies the name any other file is shared under, as [`image_name`] does.
pub fn file_name(raw: &str) -> String {
    tidy_name(raw, "file")
}

fn tidy_name(raw: &str, unnamed: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean = visible(base);
    let clean = clean.trim();
    // "." and ".." name folders, not files, wherever it's saved.
    if clean.is_empty() || clean == "." || clean == ".." {
        return unnamed.to_string();
    }
    if clean.chars().count() <= MAX_FILE_NAME_CHARS {
        return clean.to_string();
    }
    let (stem, extension) = match clean.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && extension.chars().count() <= 8 => {
            (stem, format!(".{extension}"))
        }
        _ => (clean, String::new()),
    };
    let keep = MAX_FILE_NAME_CHARS - extension.chars().count();
    let stem: String = stem.chars().take(keep).collect();
    // Truncation followed by trimming can itself leave "." or "..".
    let name = format!("{}{extension}", stem.trim_end());
    if matches!(name.as_str(), "." | "..") {
        unnamed.to_string()
    } else {
        name
    }
}

/// Where the web links are in a message: addresses starting `http://`,
/// `https://` or `www.`, without punctuation that ends the sentence around
/// them. The app shows these as links and the server previews them, so
/// both agree on what counts.
pub fn find_links(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut links = Vec::new();
    let mut from = 0;
    // Look for all three prefixes in one pass. A missing prefix shouldn't
    // cause a scan to the end of the message for every other link.
    while let Some(offset) = text[from..].find(['h', 'H', 'w', 'W']) {
        let start = from + offset;
        let Some(prefix) = ["https://", "http://", "www."]
            .into_iter()
            .find(|prefix| strip_prefix_ignoring_case(&text[start..], prefix).is_some())
        else {
            from = start + 1;
            continue;
        };
        from = start + prefix.len();
        // Not in the middle of a word, an email address or another link.
        let joined = text[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '@' | '/' | '.' | '-' | '_'));
        if joined
            || !text[from..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        let mut end = text[start..]
            .find(|c: char| {
                c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '`')
            })
            .map_or(text.len(), |len| start + len);
        // Count unmatched brackets at most once per kind, even for long
        // runs of trailing punctuation. Never trim into the prefix.
        let mut excess = [None; 3];
        while end > from {
            let (index, open, close) = match text.as_bytes()[end - 1] {
                b'.' | b',' | b':' | b';' | b'!' | b'?' | b'\'' | b'*' | b'_' => {
                    end -= 1;
                    continue;
                }
                b')' => (0, '(', ')'),
                b']' => (1, '[', ']'),
                b'}' => (2, '{', '}'),
                _ => break,
            };
            let remaining = excess[index].get_or_insert_with(|| {
                let piece = &text[start..end];
                piece
                    .matches(close)
                    .count()
                    .saturating_sub(piece.matches(open).count())
            });
            if *remaining == 0 {
                break;
            }
            *remaining -= 1;
            end -= 1;
        }
        links.push(start..end);
        from = end;
    }
    links
}

/// Where `text` mentions people: an `@` at the start of a word, and not in
/// a link, followed by someone's name, in any case, ending where a word
/// ends. `people` are
/// (user id, name) pairs. Gives the byte range of each mention, `@` and
/// all, with the ids of everyone by that name. Where one name starts
/// another, as "Ana" and "Ana Lopez" do, the longest that fits wins. The
/// server decides who is notified with this, and the app highlights with
/// it, so both agree.
pub fn find_mentions<'a>(
    text: &str,
    people: &[(&'a str, &'a str)],
) -> Vec<(std::ops::Range<usize>, Vec<&'a str>)> {
    if !text.contains('@') || people.is_empty() {
        return Vec::new();
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let links = find_links(text);
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(offset) = text[from..].find('@') {
        let at = from + offset;
        from = at + 1;
        // Not in an email address, the middle of a word, or a link such as
        // https://medium.com/@ana.
        if text[..at].chars().next_back().is_some_and(word)
            || links.iter().any(|link| link.contains(&at))
        {
            continue;
        }
        let rest = &text[at + 1..];
        let mut longest = 0;
        let mut ids = Vec::new();
        for &(id, name) in people {
            let Some(len) = starts_with_name(rest, name) else {
                continue;
            };
            if rest[len..].chars().next().is_some_and(word) {
                continue;
            }
            if len > longest {
                longest = len;
                ids.clear();
            }
            if len == longest && !ids.contains(&id) {
                ids.push(id);
            }
        }
        if longest > 0 {
            found.push((at..at + 1 + longest, ids));
            from = at + 1 + longest;
        }
    }
    found
}

/// How many bytes of `text` spell `name` at its start, in any case.
fn starts_with_name(text: &str, name: &str) -> Option<usize> {
    if name.trim().is_empty() {
        return None;
    }
    let mut len = 0;
    let mut chars = text.chars();
    for wanted in name.chars() {
        let c = chars.next()?;
        let apostrophe = |c: char| c == '\'' || c == '\u{2019}';
        if c != wanted
            && !c.to_lowercase().eq(wanted.to_lowercase())
            && !(apostrophe(c) && apostrophe(wanted))
        {
            return None;
        }
        len += c.len_utf8();
    }
    Some(len)
}

/// Most messages a page of search results holds.
pub const SEARCH_PAGE: usize = 30;

/// What a search looks for, as [`parse_search`] reads it from what was
/// typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchQuery {
    /// Each found message has a word starting with each of these, in any
    /// case and ignoring accents, in its text or the name of a file sent
    /// with it.
    pub words: Vec<String>,
    /// And these, typed in quotes, as whole words one after another.
    pub phrases: Vec<String>,
    /// `in:sales` or `in:#sales`: only channels whose name starts with
    /// this.
    pub channel: Option<String>,
    /// `in:@ana`: only direct messages with someone who has a word of
    /// their name starting with this.
    pub with: Option<String>,
    /// `from:ana` or `from:@ana`: only messages from someone who has a word
    /// of their name starting with this. `from:me` is you.
    pub from: Option<String>,
}

impl SearchQuery {
    /// Whether it asks for nothing, so finds nothing.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
            && self.phrases.is_empty()
            && self.channel.is_none()
            && self.with.is_none()
            && self.from.is_none()
    }
}

/// Reads a search as typed: words, "phrases in quotes", and `in:` and
/// `from:` to narrow it down (see [`SearchQuery`]). Words without a letter
/// or digit, which find nothing, are left out, as are `in:` and `from:`
/// with nothing after them yet.
pub fn parse_search(typed: &str) -> SearchQuery {
    let has_word = |text: &str| text.chars().any(char::is_alphanumeric);
    let mut query = SearchQuery::default();
    let mut rest = typed;
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        // A phrase, to the closing quote or the end.
        if let Some(quoted) = rest.strip_prefix('"') {
            let end = quoted.find('"').unwrap_or(quoted.len());
            let phrase = quoted[..end].split_whitespace().collect::<Vec<_>>();
            if has_word(&phrase.concat()) {
                query.phrases.push(phrase.join(" "));
            }
            rest = quoted.get(end + 1..).unwrap_or_default();
            continue;
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let token = &rest[..end];
        rest = &rest[end..];
        if let Some(value) = strip_prefix_ignoring_case(token, "in:") {
            match value.strip_prefix('@') {
                Some(person) if !person.is_empty() => query.with = Some(person.to_string()),
                Some(_) => {}
                None => {
                    let name = value.trim_start_matches('#');
                    if !name.is_empty() {
                        query.channel = Some(name.to_lowercase());
                    }
                }
            }
        } else if let Some(value) = strip_prefix_ignoring_case(token, "from:") {
            let person = value.trim_start_matches('@');
            if !person.is_empty() {
                query.from = Some(person.to_string());
            }
        } else if has_word(token) {
            query.words.push(token.to_string());
        }
    }
    query
}

fn strip_prefix_ignoring_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len())
        .filter(|start| start.eq_ignore_ascii_case(prefix))
        .map(|_| &text[prefix.len()..])
}

/// Where `text` has what `query` looks for, to highlight: each word that
/// starts with one of its words, or with a word of one of its phrases, in
/// any case. In order, and never overlapping.
pub fn search_matches(text: &str, query: &SearchQuery) -> Vec<std::ops::Range<usize>> {
    let terms: Vec<&str> = query
        .words
        .iter()
        .chain(&query.phrases)
        .flat_map(|words| words.split_whitespace())
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .collect();
    let mut found: Vec<std::ops::Range<usize>> = Vec::new();
    let mut previous: Option<char> = None;
    for (at, c) in text.char_indices() {
        let starts_word = c.is_alphanumeric() && !previous.is_some_and(char::is_alphanumeric);
        previous = Some(c);
        if !starts_word || found.last().is_some_and(|last| last.end > at) {
            continue;
        }
        let longest = terms
            .iter()
            .filter_map(|term| starts_with_folded(&text[at..], term))
            .max();
        if let Some(len) = longest {
            // To the end of the word it starts.
            let rest = &text[at + len..];
            let tail = rest
                .find(|c: char| !c.is_alphanumeric())
                .unwrap_or(rest.len());
            found.push(at..at + len + tail);
        }
    }
    found
}

/// How many bytes of `text` spell `term` at its start, in any case and
/// ignoring accents, as the server's search does.
fn starts_with_folded(text: &str, term: &str) -> Option<usize> {
    let mut len = 0;
    let mut chars = text.chars();
    for wanted in term.chars() {
        let c = chars.next()?;
        if !unaccented(c)
            .to_lowercase()
            .eq(unaccented(wanted).to_lowercase())
        {
            return None;
        }
        len += c.len_utf8();
    }
    Some(len)
}

/// A Latin letter without its accent: "é" is "e", and "Ł" is "L". Others
/// are as they are.
fn unaccented(c: char) -> char {
    const LATIN_1: &str = "AAAAAAACEEEEIIIIDNOOOOOxOUUUUYTsaaaaaaaceeeeiiiidnooooo/ouuuuyty";
    const EXTENDED_A: &str = "AaAaAaCcCcCcCcDdDdEeEeEeEeEeGgGgGgGgHhHhIiIiIiIiIiJjJjKkkLlLlLlLlLlNnNnNnnNnOoOoOoOoRrRrRrSsSsSsSsTtTtTtUuUuUuUuUuUuWwYyYZzZzZzs";
    let code = c as u32;
    let plain = match code {
        0xC0..=0xFF => LATIN_1.chars().nth((code - 0xC0) as usize),
        0x100..=0x17F => EXTENDED_A.chars().nth((code - 0x100) as usize),
        _ => None,
    };
    // Letters only: × and ÷ stay themselves.
    match plain {
        Some(plain) if plain.is_alphabetic() && c.is_alphabetic() => plain,
        _ => c,
    }
}

/// The address to open for a link [`find_links`] found: `www.` ones get
/// `https://` in front.
pub fn link_url(link: &str) -> String {
    if link
        .get(..4)
        .is_some_and(|start| start.eq_ignore_ascii_case("www."))
    {
        format!("https://{link}")
    } else {
        link.to_string()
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
    fn truncation_cannot_make_a_folder_name() {
        for dots in [".", ".."] {
            let long = format!("{dots}{}tail", " ".repeat(MAX_FILE_NAME_CHARS));
            assert_eq!(file_name(&long), "file");
            assert_eq!(image_name(&long), "image");
        }
    }

    proptest::proptest! {
        #[test]
        fn fuzzed_attachment_names_are_single_components(raw in "(?s).{0,300}") {
            for name in [file_name(&raw), image_name(&raw)] {
                proptest::prop_assert!(!matches!(name.as_str(), "" | "." | ".."));
                proptest::prop_assert!(!name.contains(['/', '\\']));
                proptest::prop_assert!(!name.chars().any(|c| c.is_control() || is_invisible(c)));
                proptest::prop_assert!(name.chars().count() <= MAX_FILE_NAME_CHARS);
                proptest::prop_assert_eq!(file_name(&name), name);
            }
        }

        #[test]
        fn fuzzed_chat_ranges_are_valid(
            pieces in proptest::collection::vec(
                "(?s).{0,10}|www\\.|HTTP://|https://|[)]{1,8}|@Ana|@李|[:@#\\s]+|in:|from:", 0..35
            ),
            query in "(?s).{0,32}"
        ) {
            let text = pieces.concat();
            let links = find_links(&text);
            let mentions = find_mentions(&text, &[("u", "Ana"), ("v", "Ana Lee"), ("w", "李")]);
            let highlights = search_matches(&text, &parse_search(&query));
            let ranges: Vec<_> = mentions.iter().map(|(r, _)| r.clone()).collect();
            for group in [&links, &ranges, &highlights] {
                let mut after = 0;
                for r in group {
                    proptest::prop_assert!(r.start >= after && !r.is_empty());
                    proptest::prop_assert!(text.get(r.clone()).is_some());
                    after = r.end;
                }
            }
            for r in &links {
                let url = link_url(&text[r.clone()]).to_ascii_lowercase();
                proptest::prop_assert!(url.starts_with("https://") || url.starts_with("http://"));
            }
            for (r, people) in mentions {
                proptest::prop_assert!(text[r.clone()].starts_with('@') && !people.is_empty());
                proptest::prop_assert!(!links.iter().any(|link| link.contains(&r.start)));
            }
        }
    }

    #[test]
    fn names_that_would_mix_up_mentions_clash() {
        let clash = |a: &str, b: &str| names_meet(a, b) == NamesMeet::Clash;
        assert!(clash("Ana", "ana"));
        assert!(clash("Ana can", "Ana"));
        assert!(clash("Ana", "Ana can"));
        assert!(clash("Claude\u{FE0F}", "Claude"));
        assert!(clash("Claude\u{034F}", "claude"));
        assert!(clash("Ana\u{00A0}Lopez", "Ana Lopez"));
        assert!(clash("Bob!", "Bob"));
        assert!(clash("Ana\u{2019}s", "Ana"));
        assert!(clash("OpenCode 2b", "OpenCode"));
        assert!(clash("OpenCode 2 go", "OpenCode"));
        assert!(clash("Cara", "Cara\u{2019}s OpenCode"));
        assert_eq!(names_meet("Anabel", "Ana"), NamesMeet::Apart);
        assert_eq!(names_meet("Claude", "Codex"), NamesMeet::Apart);
        assert_eq!(names_meet("Cara\u{2019}s OpenCode", "Cara"), NamesMeet::Own);
        assert_eq!(names_meet("Cara's OpenCode 2", "cara"), NamesMeet::Own);
        assert_eq!(names_meet("OpenCode 2", "OpenCode"), NamesMeet::Numbered);
        assert_eq!(names_meet("OpenCode", "OpenCode 2"), NamesMeet::Numbered);
        // Curly and straight apostrophes are one.
        assert_eq!(
            names_meet("Cara's OpenCode", "Cara\u{2019}s OpenCode"),
            NamesMeet::Clash
        );
    }

    #[test]
    fn only_the_owners_own_and_numbered_bots_are_allowed() {
        // Ana's own, by Ana; but not by Bob.
        assert!(!name_mixes_up("Ana\u{2019}s Claude", "Ana", true, false));
        assert!(name_mixes_up("Ana's PR", "Ana", false, false));
        // A number beside another agent; not beside a person.
        assert!(!name_mixes_up("Claude 2", "Claude", false, true));
        assert!(name_mixes_up("Ana 5", "Ana", false, false));
        assert!(name_mixes_up("Ana can", "Ana", true, false));
    }

    #[test]
    fn mentions_take_the_longest_name_that_fits() {
        let people = [
            ("cara", "Cara"),
            ("own", "Cara\u{2019}s OpenCode"),
            ("one", "OpenCode"),
            ("two", "OpenCode 2"),
        ];
        let who = |text: &str| -> Vec<Vec<&str>> {
            find_mentions(text, &people)
                .into_iter()
                .map(|(_, ids)| ids)
                .collect()
        };
        assert_eq!(who("@OpenCode 2 run the tests"), vec![vec!["two"]]);
        assert_eq!(who("@OpenCode run the tests"), vec![vec!["one"]]);
        assert_eq!(who("@Cara's idea is good"), vec![vec!["cara"]]);
        // Typed with a straight apostrophe, as keyboards do.
        assert_eq!(who("@Cara's OpenCode, look"), vec![vec!["own"]]);
    }

    #[test]
    fn wire_format_is_stable() {
        assert_eq!(
            ClientMsg::Send {
                channel_id: "c1".into(),
                body: "hi".into(),
                image_ids: vec![],
                file_ids: vec![],
                client_id: None,
                parent_id: None,
                agent_id: None,
                work: None,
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
        assert_eq!(
            ServerMsg::Message(msg.clone()).to_json(),
            r#"{"type":"message","id":1,"channel_id":"c1","author_id":"u1","author":"kev","body":"hi","sent_at_ms":5}"#
        );
        let channel = Channel {
            id: "c1".into(),
            kind: ChannelKind::Private,
            name: "managers".into(),
            member_ids: vec!["u1".into()],
            ..Channel::default()
        };
        assert_eq!(
            ServerMsg::Channel(channel).to_json(),
            r#"{"type":"channel","id":"c1","kind":"private","name":"managers","member_ids":["u1"]}"#
        );
        let json = ServerMsg::History {
            channel_id: "c1".into(),
            messages: vec![msg],
            before: Some(40),
            after: None,
            around: None,
            more: true,
            newer: false,
            request: None,
        }
        .to_json();
        assert_eq!(
            serde_json::from_str::<ServerMsg>(&json).unwrap().to_json(),
            json
        );
    }

    #[test]
    fn pages_around_a_message_on_the_wire() {
        // An older app asks for pages with `before` alone, and an older
        // server answers without `newer`.
        let old: ClientMsg =
            serde_json::from_str(r#"{"type":"load_history","channel_id":"c1","before":9}"#)
                .unwrap();
        assert_eq!(
            old,
            ClientMsg::LoadHistory {
                channel_id: "c1".into(),
                before: Some(9),
                after: None,
                around: None,
                request: None,
            }
        );
        let around = ClientMsg::LoadHistory {
            channel_id: "c1".into(),
            before: None,
            after: None,
            around: Some(7),
            request: None,
        };
        assert_eq!(
            around.to_json(),
            r#"{"type":"load_history","channel_id":"c1","around":7}"#
        );
        let page: ServerMsg = serde_json::from_str(
            r#"{"type":"history","channel_id":"c1","messages":[],"more":true}"#,
        )
        .unwrap();
        assert!(matches!(
            page,
            ServerMsg::History {
                more: true,
                newer: false,
                around: None,
                ..
            }
        ));
        assert_eq!(
            ClientMsg::Search {
                query: "invoice from:ana".into(),
                before: None,
                request: None,
            }
            .to_json(),
            r#"{"type":"search","query":"invoice from:ana"}"#
        );
    }

    #[test]
    fn presence_and_typing_on_the_wire() {
        assert_eq!(
            ServerMsg::Presence {
                user_id: "u2".into(),
                online: false,
            }
            .to_json(),
            r#"{"type":"presence","user_id":"u2","online":false}"#
        );
        assert_eq!(
            ClientMsg::Typing {
                channel_id: "c1".into(),
                parent_id: None,
            }
            .to_json(),
            r#"{"type":"typing","channel_id":"c1"}"#
        );
        let typing: ServerMsg = serde_json::from_str(
            r#"{"type":"typing","channel_id":"c1","parent_id":7,"user_id":"u2"}"#,
        )
        .unwrap();
        assert_eq!(
            typing,
            ServerMsg::Typing {
                channel_id: "c1".into(),
                parent_id: Some(7),
                user_id: "u2".into(),
            }
        );
        // A server from before presence says nobody is online.
        let old: ServerMsg =
            serde_json::from_str(r#"{"type":"hello","user_id":"u1","channels":[],"people":[]}"#)
                .unwrap();
        assert!(matches!(old, ServerMsg::Hello { online, .. } if online.is_empty()));
    }

    #[test]
    fn threads_on_the_wire() {
        // A reply names its parent; an older app's messages have none.
        let reply: ClientMsg = serde_json::from_str(
            r#"{"type":"send","channel_id":"c1","body":"yes","parent_id":7,"client_id":"x"}"#,
        )
        .unwrap();
        assert!(matches!(
            reply,
            ClientMsg::Send {
                parent_id: Some(7),
                ..
            }
        ));
        let old: ServerMsg = serde_json::from_str(
            r#"{"type":"message","id":1,"channel_id":"c1","author_id":"u1","author":"Ana","body":"hi","sent_at_ms":5}"#,
        )
        .unwrap();
        assert!(matches!(
            old,
            ServerMsg::Message(Message { parent_id: None, replies: None, ref thread_people, .. })
                if thread_people.is_empty()
        ));
        assert_eq!(
            ClientMsg::LoadThread {
                channel_id: "c1".into(),
                parent_id: 7,
                request: None,
            }
            .to_json(),
            r#"{"type":"load_thread","channel_id":"c1","parent_id":7}"#
        );
        let replies = Replies {
            count: 2,
            newest_id: 9,
            newest_at_ms: 50,
            user_ids: vec!["u2".into(), "u1".into()],
        };
        assert_eq!(
            ServerMsg::Replies {
                channel_id: "c1".into(),
                message_id: 7,
                replies: Some(replies.clone()),
            }
            .to_json(),
            r#"{"type":"replies","channel_id":"c1","message_id":7,"replies":{"count":2,"newest_id":9,"newest_at_ms":50,"user_ids":["u2","u1"]}}"#
        );
        assert_eq!(
            ServerMsg::Replies {
                channel_id: "c1".into(),
                message_id: 7,
                replies: None,
            }
            .to_json(),
            r#"{"type":"replies","channel_id":"c1","message_id":7}"#
        );
        let thread = ServerMsg::Thread {
            channel_id: "c1".into(),
            parent: Message {
                replies: Some(replies),
                ..message_for_tests(7, None)
            },
            replies: vec![message_for_tests(8, Some(7)), message_for_tests(9, Some(7))],
            request: None,
        }
        .to_json();
        assert_eq!(
            serde_json::from_str::<ServerMsg>(&thread)
                .unwrap()
                .to_json(),
            thread
        );
    }

    fn message_for_tests(id: i64, parent_id: Option<i64>) -> Message {
        Message {
            id,
            channel_id: "c1".into(),
            author_id: "u1".into(),
            author: "Ana".into(),
            body: "hi".into(),
            sent_at_ms: id * 10,
            images: vec![],
            files: vec![],
            previews: vec![],
            reactions: vec![],
            client_id: None,
            mentions: vec![],
            edited_at_ms: None,
            parent_id,
            replies: None,
            thread_people: vec![],
            pinned_by: None,
            work: None,
        }
    }

    #[test]
    fn searches_are_read_as_typed() {
        let query = parse_search(r#"  Invoice "next week"  in:#Sales from:@ana  "#);
        assert_eq!(query.words, ["Invoice"]);
        assert_eq!(query.phrases, ["next week"]);
        assert_eq!(query.channel.as_deref(), Some("sales"));
        assert_eq!(query.from.as_deref(), Some("ana"));
        assert_eq!(query.with, None);

        let query = parse_search("IN:@Bob FROM:me pdf");
        assert_eq!(query.with.as_deref(), Some("Bob"));
        assert_eq!(query.from.as_deref(), Some("me"));
        assert_eq!(query.words, ["pdf"]);

        // Half typed, or nothing a word could be found by.
        let query = parse_search(r#"in: from:@ - … "" "unfinished phrase"#);
        assert_eq!(query.channel, None);
        assert_eq!(query.from, None);
        assert!(query.words.is_empty());
        assert_eq!(query.phrases, ["unfinished phrase"]);
        assert!(parse_search("  in:# ").is_empty());
        assert!(!parse_search("from:cara").is_empty());
        // Never panics, whatever is typed.
        for typed in ["\"", "in:", "é\"", "from:\u{0301}", "\"\"\"", "in:@"] {
            parse_search(typed);
        }
    }

    #[test]
    fn search_matches_are_whole_words() {
        let query = parse_search(r#"inv "March total" o'brien"#);
        let text = "Invoices for MARCH: the total is due. Ask O'Brien, not Brien. marching";
        let found: Vec<&str> = search_matches(text, &query)
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(found, ["Invoices", "MARCH", "total", "O'Brien", "marching"]);
        // Inside a word isn't a match; accents are ignored, either way, as
        // the search ignores them; and emoji don't break it.
        let query = parse_search("ana cafe Łódź");
        let text = "banana Ána café CAFÉS ana🎉 lodz";
        let found: Vec<&str> = search_matches(text, &query)
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(found, ["Ána", "café", "CAFÉS", "ana", "lodz"]);
        assert_eq!(unaccented('×'), '×');
        assert_eq!(unaccented('ß'), 's');
        assert_eq!(unaccented('ž'), 'z');
        assert_eq!(unaccented('ſ'), 's');
        assert!(search_matches("anything", &SearchQuery::default()).is_empty());
    }

    #[test]
    fn images_ride_along_with_messages() {
        // An older app that knows nothing of images still sends valid messages.
        let old: ClientMsg =
            serde_json::from_str(r#"{"type":"send","channel_id":"c1","body":"hi"}"#).unwrap();
        assert!(matches!(old, ClientMsg::Send { image_ids, .. } if image_ids.is_empty()));

        let send = ClientMsg::Send {
            channel_id: "c1".into(),
            body: String::new(),
            image_ids: vec!["f1".into()],
            file_ids: vec![],
            client_id: None,
            parent_id: None,
            agent_id: None,
            work: None,
        };
        assert_eq!(
            send.to_json(),
            r#"{"type":"send","channel_id":"c1","body":"","image_ids":["f1"]}"#
        );

        let message = ServerMsg::Message(Message {
            id: 2,
            channel_id: "c1".into(),
            author_id: "u1".into(),
            author: "kev".into(),
            body: String::new(),
            sent_at_ms: 5,
            images: vec![ImageInfo {
                id: "f1".into(),
                name: "cat.gif".into(),
                content_type: "image/gif".into(),
                size: 2048,
                width: 480,
                height: 270,
            }],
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
        });
        let json = message.to_json();
        assert!(json.ends_with(
            r#""images":[{"id":"f1","name":"cat.gif","content_type":"image/gif","size":2048,"width":480,"height":270}]}"#
        ));
        assert_eq!(serde_json::from_str::<ServerMsg>(&json).unwrap(), message);
    }

    #[test]
    fn reading_and_unread_counts_on_the_wire() {
        assert_eq!(
            ClientMsg::Read {
                channel_id: "c1".into(),
                message_id: 9,
            }
            .to_json(),
            r#"{"type":"read","channel_id":"c1","message_id":9}"#
        );
        assert_eq!(
            ServerMsg::Read {
                channel_id: "c1".into(),
                message_id: 9,
                unread: None,
            }
            .to_json(),
            r#"{"type":"read","channel_id":"c1","message_id":9}"#
        );
        // A server from before unread counts says hello without them.
        let old: ServerMsg =
            serde_json::from_str(r#"{"type":"hello","user_id":"u1","channels":[],"people":[]}"#)
                .unwrap();
        assert!(matches!(
            old,
            ServerMsg::Hello { unread, search: false, .. } if unread.is_empty()
        ));
        let hello = ServerMsg::Hello {
            user_id: "u1".into(),
            channels: vec![],
            people: vec![],
            unread: vec![Unread {
                channel_id: "c1".into(),
                messages: 3,
                mentions: 1,
                newest: 12,
                after: 8,
            }],
            search: true,
            online: vec!["u1".into()],
            members_can_invite: false,
            left: vec![],
            muted: vec![],
            paused_until: None,
            saved: vec![],
            closed: Vec::new(),
            labels: Vec::new(),
            web_tools: WebToolSet::default(),
            ai: AiFeatures::default(),
        };
        assert_eq!(
            hello.to_json(),
            r#"{"type":"hello","user_id":"u1","channels":[],"people":[],"unread":[{"channel_id":"c1","messages":3,"mentions":1,"newest":12,"after":8}],"search":true,"online":["u1"]}"#
        );
        let old: Unread =
            serde_json::from_str(r#"{"channel_id":"c1","messages":3,"newest":12}"#).unwrap();
        assert_eq!(old.after, 0);
        let message: Message = serde_json::from_str(
            r#"{"id":1,"channel_id":"c1","author_id":"u1","author":"Ana","body":"@Bob hi","sent_at_ms":5,"mentions":["u2"]}"#,
        )
        .unwrap();
        assert_eq!(message.mentions, ["u2"]);
    }

    #[test]
    fn bios_are_tidied_and_capped() {
        assert_eq!(
            tidy_bio("\r\n  Sales lead.  \r\nAsk me about prices.\n\n").as_deref(),
            Some("Sales lead.\nAsk me about prices.")
        );
        assert_eq!(tidy_bio("   ").as_deref(), Some(""));
        assert_eq!(
            tidy_bio("Hi\u{202E}olleh\tthere\u{200B}!").as_deref(),
            Some("Hiolleh there!")
        );
        assert!(tidy_bio(&"a".repeat(MAX_BIO_CHARS)).is_some());
        assert!(tidy_bio(&"é".repeat(MAX_BIO_CHARS + 1)).is_none());
        // A person from before profiles has neither.
        let person: Person = serde_json::from_str(r#"{"user_id":"u1","name":"Ana"}"#).unwrap();
        assert_eq!(person.bio, "");
        assert!(person.picture.is_none());
        assert_eq!(
            serde_json::to_string(&person).unwrap(),
            r#"{"user_id":"u1","name":"Ana"}"#
        );
    }

    #[test]
    fn channels_are_visible_to_their_members() {
        let mut channel = Channel {
            id: "c1".into(),
            kind: ChannelKind::Public,
            name: "general".into(),
            member_ids: vec![],
            ..Channel::default()
        };
        assert!(channel.visible_to("anyone"));
        channel.kind = ChannelKind::Private;
        channel.member_ids = vec!["u1".into()];
        assert!(channel.visible_to("u1"));
        assert!(!channel.visible_to("u2"));
    }

    #[test]
    fn everyone_at_once() {
        let named = [("u1", "Ana"), BROADCASTS[0], BROADCASTS[1], BROADCASTS[2]];
        let found: Vec<Vec<&str>> = find_mentions("@here, @Channel and @everyone and @Ana", &named)
            .into_iter()
            .map(|(_, ids)| ids)
            .collect();
        assert_eq!(
            found,
            [
                vec!["!here"],
                vec!["!channel"],
                vec!["!everyone"],
                vec!["u1"]
            ]
        );
        assert!(find_mentions("@herein", &named).is_empty());
        assert!(is_broadcast("!here") && !is_broadcast("u1"));
        assert!(is_broadcast_name(" Everyone ") && !is_broadcast_name("Everyone Else"));
    }

    #[test]
    fn statuses_are_tidied() {
        let typed = |emoji: &str, text: &str| Status {
            emoji: emoji.into(),
            text: text.into(),
            until_ms: Some(9),
        };
        assert_eq!(
            tidy_status(&typed("📅", "  In a\nmeeting\u{202E} ")),
            Ok(Some(typed("📅", "In a meeting")))
        );
        // Words alone get a speech bubble; nothing at all is no status.
        assert_eq!(
            tidy_status(&typed("", "Back at 3")).unwrap().unwrap().emoji,
            "💬"
        );
        assert_eq!(tidy_status(&typed(" ", " ")), Ok(None));
        assert_eq!(tidy_status(&typed("", "\u{200D}")), Ok(None));
        // The emoji is one as a reaction would be.
        assert!(tidy_status(&typed("x", "Busy")).is_err());
        assert!(tidy_status(&typed("🌴", &"a".repeat(MAX_STATUS_CHARS + 1))).is_err());
        assert!(typed("🌴", "Away").current(8) && !typed("🌴", "Away").current(9));
        // Older servers send no status.
        let old: Person = serde_json::from_str(r#"{"user_id":"u1","name":"Ana"}"#).unwrap();
        assert_eq!(old.status, None);
    }

    #[test]
    fn pins_on_the_wire() {
        assert_eq!(
            ClientMsg::Pin {
                channel_id: "c1".into(),
                message_id: 7,
                pinned: true
            }
            .to_json(),
            r#"{"type":"pin","channel_id":"c1","message_id":7,"pinned":true}"#
        );
        // Unpinned says nobody pinned it.
        assert_eq!(
            ServerMsg::Pinned {
                channel_id: "c1".into(),
                message_id: 7,
                pinned_by: None
            }
            .to_json(),
            r#"{"type":"pinned","channel_id":"c1","message_id":7}"#
        );
        let old: Message = serde_json::from_str(
            r#"{"id":1,"channel_id":"c1","author_id":"u1","author":"Ana","body":"hi","sent_at_ms":5}"#,
        )
        .unwrap();
        assert_eq!(old.pinned_by, None);
    }

    #[test]
    fn saving_on_the_wire() {
        assert_eq!(
            ClientMsg::Save {
                channel_id: "c1".into(),
                message_id: 7,
                saved: true
            }
            .to_json(),
            r#"{"type":"save","channel_id":"c1","message_id":7,"saved":true}"#
        );
        assert_eq!(ClientMsg::LoadSaved.to_json(), r#"{"type":"load_saved"}"#);
        assert_eq!(
            ServerMsg::SavedMessages { messages: vec![] }.to_json(),
            r#"{"type":"saved_messages","messages":[]}"#
        );
        // A server from before saving says nothing's saved.
        let old: ServerMsg =
            serde_json::from_str(r#"{"type":"hello","user_id":"u1","channels":[],"people":[]}"#)
                .unwrap();
        assert!(matches!(old, ServerMsg::Hello { saved, .. } if saved.is_empty()));
    }

    #[test]
    fn agents_on_the_wire() {
        assert_eq!(
            ClientMsg::Host {
                agent_ids: vec!["agent-1".into()]
            }
            .to_json(),
            r#"{"type":"host","agent_ids":["agent-1"]}"#
        );
        let person: Person = serde_json::from_str(
            r#"{"user_id":"agent-1","name":"Claude","agent":{"owner_id":"u1","runtime":"claude-code"}}"#,
        )
        .unwrap();
        assert_eq!(
            person.agent,
            Some(Agent {
                owner_id: "u1".into(),
                runtime: "claude-code".into(),
                model: None,
            })
        );
        // A person is no agent, and says nothing about it.
        let ana: Person = serde_json::from_str(r#"{"user_id":"u1","name":"Ana"}"#).unwrap();
        assert_eq!(ana.agent, None);
        assert!(!serde_json::to_string(&ana).unwrap().contains("agent"));
    }

    #[test]
    fn agents_work_on_the_wire() {
        let progress = ClientMsg::Progress {
            channel_id: "c1".into(),
            message_id: 7,
            body: "Done.".into(),
            work: Work {
                state: WorkState::Working,
                steps: vec![Step {
                    title: "Run tests".into(),
                    status: StepStatus::Running,
                }],
                asking: None,
                note: None,
            },
        };
        assert_eq!(
            progress.to_json(),
            r#"{"type":"progress","channel_id":"c1","message_id":7,"body":"Done.","work":{"state":"working","steps":[{"title":"Run tests","status":"running"}]}}"#
        );
        // A person's message says nothing of work, as servers before agents.
        let send: ClientMsg =
            serde_json::from_str(r#"{"type":"send","channel_id":"c1","body":"hi"}"#).unwrap();
        assert!(matches!(
            send,
            ClientMsg::Send {
                agent_id: None,
                work: None,
                ..
            }
        ));
    }

    #[test]
    fn work_is_tidied() {
        let long = "x".repeat(MAX_WORK_CHARS + 10);
        let work = Work {
            state: WorkState::Failed,
            steps: (0..MAX_AGENT_STEPS + 5)
                .map(|n| Step {
                    title: format!("step\n{n}\u{202E}"),
                    status: StepStatus::Done,
                })
                .collect(),
            asking: Some(" ".into()),
            note: Some(long),
        };
        let tidy = tidy_work(&work);
        assert_eq!(tidy.steps.len(), MAX_AGENT_STEPS);
        assert_eq!(tidy.steps[0].title, "step 5");
        assert_eq!(tidy.asking, None);
        let note = tidy.note.unwrap();
        assert_eq!(note.chars().count(), MAX_WORK_CHARS);
        assert!(note.ends_with('…'));
    }

    #[test]
    fn secrets_are_named_as_environment_variables() {
        assert!(api::is_secret_name("CLOUDFLARE_API_TOKEN"));
        assert!(api::is_secret_name("A1"));
        for odd in [
            "",
            "lower",
            "_LEADING",
            "1ST",
            "WITH SPACE",
            "DASH-ED",
            &"A".repeat(65),
        ] {
            assert!(!api::is_secret_name(odd), "{odd:?}");
        }
    }

    #[test]
    fn secrets_cant_change_how_agents_run() {
        for kept in [
            "PATH",
            "HOME",
            "NODE_OPTIONS",
            "DYLD_INSERT_LIBRARIES",
            "LD_PRELOAD",
            "GIT_SSH_COMMAND",
            "BASH_ENV",
            "HTTPS_PROXY",
            "ANTHROPIC_BASE_URL",
            "ANTHROPIC_API_KEY",
            "OPENAI_API_KEY",
            "CLAUDE_CODE_USE_BEDROCK",
            "NPM_CONFIG_REGISTRY",
            "PYTHONPATH",
            "SSLKEYLOGFILE",
            "YAKLET_MCP_SOCKET",
            "SOME_SERVICE_BASE_URL",
        ] {
            assert!(!api::is_secret_name(kept), "{kept}");
            assert!(api::secret_name_problem(kept).unwrap().contains("APP_"));
        }
        for fine in [
            "CLOUDFLARE_API_TOKEN",
            "CLOUDFLARE_ACCOUNT_ID",
            "AWS_ACCESS_KEY_ID",
            "GITHUB_TOKEN",
            "GOOGLE_API_KEY",
            "SUPABASE_URL",
            "APP_OPENAI_API_KEY",
            "STRIPE_SECRET_KEY",
        ] {
            assert!(api::is_secret_name(fine), "{fine}");
        }
    }

    #[test]
    fn secrets_are_long_enough_to_hide() {
        assert!(api::secret_value_problem("short").is_some());
        assert!(api::secret_value_problem("long enough").is_none());
        assert!(api::secret_value_problem("with a \0 in it").is_some());
        assert!(api::secret_value_problem(&"x".repeat(api::MAX_SECRET_BYTES + 1)).is_some());
    }

    #[test]
    fn kinds_of_agent_are_named() {
        assert_eq!(runtime_name("codex"), "Codex");
        assert_eq!(runtime_name("kimi"), "kimi");
        assert!(is_runtime_id("claude-code"));
        assert!(is_runtime_id("qwen3"));
        for odd in ["", "Claude", "a b", "x/y", &"a".repeat(33)] {
            assert!(!is_runtime_id(odd), "{odd:?}");
        }
    }

    #[test]
    fn muting_and_pausing_on_the_wire() {
        assert_eq!(
            ClientMsg::Mute {
                channel_id: "c1".into(),
                muted: true
            }
            .to_json(),
            r#"{"type":"mute","channel_id":"c1","muted":true}"#
        );
        assert_eq!(
            ClientMsg::Pause { until_ms: None }.to_json(),
            r#"{"type":"pause"}"#
        );
        let paused: ServerMsg =
            serde_json::from_str(r#"{"type":"paused","until_ms":1700000000000}"#).unwrap();
        assert_eq!(
            paused,
            ServerMsg::Paused {
                until_ms: Some(1_700_000_000_000)
            }
        );
    }

    #[test]
    fn who_may_manage_a_channel() {
        use api::Role::*;
        let sales = Channel {
            name: "sales".into(),
            created_by: "u1".into(),
            ..Channel::default()
        };
        assert!(sales.may_manage("u1", Member), "whoever made it");
        assert!(!sales.may_manage("u2", Member), "not anyone else");
        assert!(sales.may_manage("u2", Admin) && sales.may_manage("u2", Owner));
        let general = Channel {
            name: "general".into(),
            ..Channel::default()
        };
        assert!(general.is_general() && !general.may_manage("u2", Owner));
        let direct = Channel {
            kind: ChannelKind::Direct,
            created_by: "u1".into(),
            ..Channel::default()
        };
        assert!(!direct.may_manage("u1", Owner));
    }

    #[test]
    fn topics_are_one_tidy_line() {
        assert_eq!(
            tidy_topic("  Weekly numbers,\n  and\twhat's next  ").as_deref(),
            Some("Weekly numbers, and what's next")
        );
        assert_eq!(tidy_topic("").as_deref(), Some(""));
        assert_eq!(tidy_topic("a\u{202e}b").as_deref(), Some("ab"));
        assert!(tidy_topic(&"x".repeat(MAX_TOPIC_CHARS)).is_some());
        assert!(tidy_topic(&"x".repeat(MAX_TOPIC_CHARS + 1)).is_none());
    }

    #[test]
    fn channels_managed_on_the_wire() {
        // A channel says nothing new until it has a topic or is archived.
        let channel: Channel =
            serde_json::from_str(r#"{"id":"c1","kind":"public","name":"sales","member_ids":[]}"#)
                .unwrap();
        assert!(channel.topic.is_empty() && !channel.archived && channel.created_by.is_empty());
        let archived = Channel {
            topic: "Deals".into(),
            archived: true,
            ..channel
        };
        assert_eq!(
            serde_json::to_string(&archived).unwrap(),
            r#"{"id":"c1","kind":"public","name":"sales","member_ids":[],"topic":"Deals","archived":true}"#
        );
        assert_eq!(
            ServerMsg::Joined {
                channel_id: "c1".into(),
                joined: false
            }
            .to_json(),
            r#"{"type":"joined","channel_id":"c1","joined":false}"#
        );
        assert_eq!(
            serde_json::to_string(&api::UpdateChannel {
                topic: Some("Deals".into()),
                ..api::UpdateChannel::default()
            })
            .unwrap(),
            r#"{"topic":"Deals"}"#
        );
    }

    #[test]
    fn editing_and_deleting_on_the_wire() {
        assert_eq!(
            ClientMsg::Edit {
                channel_id: "c1".into(),
                message_id: 4,
                body: "fixed".into(),
            }
            .to_json(),
            r#"{"type":"edit","channel_id":"c1","message_id":4,"body":"fixed"}"#
        );
        assert_eq!(
            ClientMsg::Delete {
                channel_id: "c1".into(),
                message_id: 4,
            }
            .to_json(),
            r#"{"type":"delete","channel_id":"c1","message_id":4}"#
        );
        let edited: ServerMsg = serde_json::from_str(
            r#"{"type":"edited","id":4,"channel_id":"c1","author_id":"u1","author":"Ana","body":"fixed","sent_at_ms":5,"edited_at_ms":9}"#,
        )
        .unwrap();
        assert!(matches!(
            edited,
            ServerMsg::Edited(Message {
                edited_at_ms: Some(9),
                ..
            })
        ));
        assert_eq!(
            ServerMsg::Deleted {
                channel_id: "c1".into(),
                message_id: 4,
            }
            .to_json(),
            r#"{"type":"deleted","channel_id":"c1","message_id":4}"#
        );
    }

    #[test]
    fn files_ride_along_with_messages() {
        let send: ClientMsg = serde_json::from_str(
            r#"{"type":"send","channel_id":"c1","body":"","file_ids":["f9"]}"#,
        )
        .unwrap();
        assert!(matches!(send, ClientMsg::Send { file_ids, .. } if file_ids == ["f9"]));
        let message: Message = serde_json::from_str(
            r#"{"id":1,"channel_id":"c1","author_id":"u1","author":"Ana","body":"","sent_at_ms":5,"files":[{"id":"f9","name":"invoice.pdf","content_type":"application/pdf","size":2048}]}"#,
        )
        .unwrap();
        assert_eq!(message.files[0].name, "invoice.pdf");
        assert_eq!(message.files[0].preview, None);
    }

    #[test]
    fn file_names_are_tidied_like_image_names() {
        assert_eq!(
            file_name("~/Documents/invoice 1042.pdf"),
            "invoice 1042.pdf"
        );
        assert_eq!(file_name("  "), "file");
        assert_eq!(file_name(".."), "file");
        assert_eq!(file_name("a/.."), "file");
        assert_eq!(file_name("..."), "...");
        assert_eq!(image_name(""), "image");
    }

    #[test]
    fn label_changes_come_out_the_same_from_anywhere() {
        let create = |id: &str, channel: Option<&str>| LabelChange::Create {
            label_id: id.into(),
            name: id.into(),
            channel_id: channel.map(Into::into),
        };
        let mut labels = change_labels(Vec::new(), &create("work", Some("a")));
        labels = change_labels(labels, &create("fun", None));
        // Moved: out of the one it was under, into the other.
        let move_to = |channel: &str, label: Option<&str>| LabelChange::Move {
            channel_id: channel.into(),
            label_id: label.map(Into::into),
        };
        labels = change_labels(labels, &move_to("a", Some("fun")));
        assert!(labels[0].channel_ids.is_empty());
        assert_eq!(labels[1].channel_ids, vec!["a"]);
        // Each done twice is the same as once.
        let again = change_labels(labels.clone(), &move_to("a", Some("fun")));
        assert_eq!(again, labels);
        let again = change_labels(labels.clone(), &create("work", Some("a")));
        assert_eq!(again.len(), 2);
        assert_eq!(again[0].channel_ids, vec!["a"]);
        // Into a label that's gone: nothing changes, not even where it was.
        let gone = change_labels(labels.clone(), &move_to("a", Some("nope")));
        assert_eq!(gone, labels);
        // Out of every one.
        let out = change_labels(labels.clone(), &move_to("a", None));
        assert!(out.iter().all(|label| label.channel_ids.is_empty()));
        // Folding sets, rather than flips, so it can be sent again.
        let fold = LabelChange::Fold {
            label_id: "fun".into(),
            collapsed: true,
        };
        let folded = change_labels(change_labels(labels.clone(), &fold), &fold);
        assert!(folded[1].collapsed);
        // Two devices' changes, made to the server's labels in turn, both
        // count.
        let renamed = change_labels(
            change_labels(labels.clone(), &fold),
            &LabelChange::Rename {
                label_id: "work".into(),
                name: "Work".into(),
            },
        );
        assert!(renamed[1].collapsed && renamed[0].name == "Work");
        let deleted = change_labels(
            renamed,
            &LabelChange::Delete {
                label_id: "work".into(),
            },
        );
        assert_eq!(deleted.len(), 1);
    }

    #[test]
    fn ai_features_are_all_on_unless_said() {
        let hello: AiFeatures = serde_json::from_str("{}").unwrap();
        assert!(hello.all());
        let voice_off: AiFeatures = serde_json::from_str(r#"{"voice":false}"#).unwrap();
        assert!(voice_off.agents && !voice_off.voice && voice_off.any());
        assert!(!AiFeatures::none().any());
        assert_eq!(
            ServerMsg::Ai {
                features: AiFeatures::none()
            }
            .to_json(),
            r#"{"type":"ai","features":{"agents":false,"voice":false}}"#
        );
    }

    #[test]
    fn web_tools_say_which() {
        let tools = ServerMsg::WebTools {
            tools: WebToolSet {
                search: true,
                pages: false,
            },
        };
        assert_eq!(
            tools.to_json(),
            r#"{"type":"web_tools","tools":{"search":true,"pages":false}}"#
        );
        let off: ServerMsg = serde_json::from_str(r#"{"type":"web_tools","tools":{}}"#).unwrap();
        assert_eq!(
            off,
            ServerMsg::WebTools {
                tools: WebToolSet::default()
            }
        );
    }

    #[test]
    fn labels_are_kept_tidy() {
        let label = |id: &str, name: &str, channels: &[&str]| Label {
            id: id.into(),
            name: name.into(),
            channel_ids: channels.iter().map(|id| id.to_string()).collect(),
            collapsed: false,
        };
        let tidied = tidy_labels(vec![
            label("a", "  Projects\u{202e}  now ", &["c1", "c2"]),
            label("b", "Clients", &["c2", "c3"]),
        ])
        .unwrap();
        assert_eq!(tidied[0].name, "Projects now");
        // A conversation stays under its first label only.
        assert_eq!(tidied[1].channel_ids, vec!["c3".to_string()]);
        assert!(tidy_labels(vec![label("a", "  ", &[])]).is_err());
        assert!(tidy_labels(vec![label("a", &"x".repeat(41), &[])]).is_err());
        assert!(tidy_labels(vec![label("a", "One", &[]), label("a", "Two", &[])]).is_err());
        assert!(tidy_labels(vec![label("../x", "One", &[])]).is_err());
        let many: Vec<Label> = (0..=MAX_LABELS)
            .map(|n| label(&format!("l{n}"), "L", &[]))
            .collect();
        assert!(tidy_labels(many).is_err());
    }

    #[test]
    fn file_types_are_kept_tidy() {
        assert_eq!(file_type("application/pdf"), "application/pdf");
        assert_eq!(file_type("Text/CSV; charset=utf-8"), "text/csv");
        assert_eq!(
            file_type("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        );
        for odd in [
            "",
            "pdf",
            "text/",
            "/html",
            "text/html<script>",
            "a/b/c",
            "x y/z",
        ] {
            assert_eq!(file_type(odd), "application/octet-stream", "{odd}");
        }
    }

    #[test]
    fn mentions_are_found_by_name() {
        let people = [
            ("u1", "Ana"),
            ("u2", "Ana Lopez"),
            ("u3", "Bob"),
            ("u4", "José"),
            ("u5", "bob"),
        ];
        let found = |text: &str| -> Vec<(String, Vec<&str>)> {
            find_mentions(text, &people)
                .into_iter()
                .map(|(range, ids)| (text[range].to_string(), ids))
                .collect()
        };
        assert_eq!(found("hi @Ana"), [("@Ana".into(), vec!["u1"])]);
        // The longest name that fits, in any case.
        assert_eq!(
            found("@ana lopez, lunch?"),
            [("@ana lopez".into(), vec!["u2"])]
        );
        assert_eq!(found("@Ana Lo"), [("@Ana".into(), vec!["u1"])]);
        // Two people with one name are both mentioned.
        assert_eq!(found("@BOB!"), [("@BOB".into(), vec!["u3", "u5"])]);
        assert_eq!(found("thanks @josé"), [("@josé".into(), vec!["u4"])]);
        assert_eq!(
            found("@Bob and @Ana's"),
            [
                ("@Bob".into(), vec!["u3", "u5"]),
                ("@Ana".into(), vec!["u1"])
            ]
        );
        // Not part of a longer word, an email address, a link, or a bare @.
        assert!(found("@Anastasia").is_empty());
        assert!(found("see https://medium.com/@ana and www.x.com/@bob").is_empty());
        assert_eq!(
            found("@Ana: https://medium.com/@ana"),
            [("@Ana".into(), vec!["u1"])]
        );
        assert!(found("mail ana@bob.com").is_empty());
        assert!(found("@ @@ a@").is_empty());
        assert!(find_mentions("@", &[("u9", "")]).is_empty());
        assert!(find_mentions("@ ", &[("u9", " ")]).is_empty());
    }

    #[test]
    fn finding_mentions_never_panics() {
        let people = [("u1", "é"), ("u2", "İ"), ("u3", "ß")];
        for text in ["@", "@é", "@İ̇", "x@é", "@ß@ß", "@\u{301}", "@ss", "é@"] {
            let _ = find_mentions(text, &people);
        }
    }

    #[test]
    fn roles_use_lowercase_names() {
        assert_eq!(
            serde_json::to_string(&api::Role::Owner).unwrap(),
            r#""owner""#
        );
        assert_eq!(
            serde_json::to_string(&api::Role::Admin).unwrap(),
            r#""admin""#
        );
    }

    #[test]
    fn emails_about_what_you_miss_are_on_unless_turned_off() {
        // A server from before the setting emails nobody, but says nothing.
        let me: api::Me = serde_json::from_str(
            r#"{"user":{"id":"u1","email":"a@b.co","name":"Ana"},"workspaces":[],"invites":[]}"#,
        )
        .unwrap();
        assert!(me.email_missed);
        assert_eq!(
            serde_json::to_string(&api::UpdateMe {
                name: None,
                email_missed: Some(false)
            })
            .unwrap(),
            r#"{"email_missed":false}"#
        );
        // Renaming, as before.
        let rename: api::UpdateMe = serde_json::from_str(r#"{"name":"Ana"}"#).unwrap();
        assert_eq!(rename.name.as_deref(), Some("Ana"));
        assert_eq!(rename.email_missed, None);
    }

    #[test]
    fn who_may_do_what() {
        use api::Role::*;
        assert!(Owner.may_remove(Owner) && Owner.may_remove(Admin) && Owner.may_remove(Member));
        assert!(Admin.may_remove(Member) && !Admin.may_remove(Admin) && !Admin.may_remove(Owner));
        assert!(!Member.may_remove(Member));
        assert!(Admin.may_invite(false) && !Member.may_invite(false) && Member.may_invite(true));
    }

    #[test]
    fn roles_and_removals_on_the_wire() {
        // Members and those still here say nothing, as before roles.
        let person = Person {
            user_id: "u1".into(),
            name: "Ana".into(),
            ..Person::default()
        };
        assert_eq!(
            ServerMsg::Person(person.clone()).to_json(),
            r#"{"type":"person","user_id":"u1","name":"Ana"}"#
        );
        let removed_admin = Person {
            role: api::Role::Admin,
            removed: true,
            ..person
        };
        assert_eq!(
            ServerMsg::Person(removed_admin).to_json(),
            r#"{"type":"person","user_id":"u1","name":"Ana","role":"admin","removed":true}"#
        );
        assert_eq!(
            ServerMsg::Settings {
                members_can_invite: true,
                primary_owner_id: None
            }
            .to_json(),
            r#"{"type":"settings","members_can_invite":true}"#
        );
        // A workspace from before the setting lets only its owner invite.
        let old: api::Workspace =
            serde_json::from_str(r#"{"id":"w1","name":"Acme","role":"member"}"#).unwrap();
        assert!(!old.members_can_invite);
    }

    #[test]
    fn image_names_are_tidied() {
        assert_eq!(image_name("cat.gif"), "cat.gif");
        assert_eq!(image_name("../../etc/passwd"), "passwd");
        assert_eq!(
            image_name(r"C:\Users\kev\Desktop\receipt.jpg"),
            "receipt.jpg"
        );
        assert_eq!(image_name("  sun\u{0}set.png "), "sunset.png");
        assert_eq!(image_name("in\u{202E}gnp.exe"), "ingnp.exe");
        assert_eq!(visible("Ana\u{200B}\nB\u{202E}ob"), "Ana Bob");
        assert_eq!(image_name(""), "image");
        assert_eq!(image_name("folder/"), "image");
        let long = image_name(&format!("{}.jpeg", "x".repeat(300)));
        assert_eq!(long.chars().count(), MAX_FILE_NAME_CHARS);
        assert!(long.ends_with("x.jpeg"));
    }

    #[test]
    fn links_are_found_without_the_punctuation_around_them() {
        let found = |text: &str| -> Vec<String> {
            find_links(text)
                .into_iter()
                .map(|range| text[range].to_string())
                .collect()
        };
        assert_eq!(
            found("Menu is at https://example.com/menu (it has pictures)."),
            ["https://example.com/menu"]
        );
        assert_eq!(found("see www.yaklet.app."), ["www.yaklet.app"]);
        // Code marks around a link aren't part of it.
        assert_eq!(found("```https://x.com```"), ["https://x.com"]);
        assert_eq!(
            found("(https://en.wikipedia.org/wiki/Rust_(programming_language))"),
            ["https://en.wikipedia.org/wiki/Rust_(programming_language)"]
        );
        assert_eq!(
            found("two: http://a.com, HTTPS://B.COM/x?y=1&z=2!"),
            ["http://a.com", "HTTPS://B.COM/x?y=1&z=2"]
        );
        assert_eq!(
            found("hi\nhttps://mainframe.app/"),
            ["https://mainframe.app/"]
        );
        assert_eq!(found("<https://café.fr/menü>"), ["https://café.fr/menü"]);
        assert!(found("ana@www.example.com and https:// and xhttps://a.com").is_empty());
        assert!(found("no links here").is_empty());
        // Nothing after the prefix, or only punctuation: no link, and no panic.
        for text in [
            "see www.",
            "www.,",
            "www.)",
            "https://",
            "https://.",
            "http://!?",
            "www",
        ] {
            assert!(found(text).is_empty(), "{text}");
        }
        assert_eq!(link_url("www.yaklet.app"), "https://www.yaklet.app");
        assert_eq!(link_url("http://a.com"), "http://a.com");
    }

    #[test]
    fn finding_links_never_panics() {
        // Every string up to five characters from the ones that matter.
        let pieces = [
            "w", "www.", "http", "s", "://", ".", ",", ")", "(", " ", "é", "a",
        ];
        let mut texts = vec![String::new()];
        for _ in 0..5 {
            texts = texts
                .iter()
                .flat_map(|text| pieces.iter().map(move |piece| format!("{text}{piece}")))
                .collect();
            for text in &texts {
                for range in find_links(text) {
                    assert!(text.get(range.clone()).is_some(), "{text:?} {range:?}");
                }
            }
        }
    }

    #[test]
    fn reactions_are_emoji_and_nothing_else() {
        for emoji in [
            "👍",
            "👍🏽",
            "❤️",
            "❤",
            "🏳️‍🌈",
            "👨‍👩‍👧",
            "🫠",
            "⭐",
            "▶️",
            "⏱️",
            "⌨️",
            "↩️",
            "⤴️",
            "◻️",
            "⚫",
            "🀄",
            "🅿️",
            "🈁",
            "1⃣",
            "*️⃣",
            "🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}",
        ] {
            assert!(is_reaction(emoji), "{emoji}");
        }
        for not in [
            "\u{FE0F}",
            "\u{200D}",
            "\u{E0041}",
            "👍\u{E0041}",
            "\u{E0100}",
            "\u{F0000}",
            "𠀀",
            "\u{2800}",
            "ⓗⓘ",
            "1234\u{20E3}",
            "1\u{20E3}\u{20E3}",
            "!!👍",
            "€",
            "•",
            "°",
            "∑",
            "👍\u{FE0E}",
        ] {
            assert!(!is_reaction(not), "{not:?}");
        }
    }

    #[test]
    fn reactions_are_single_emoji() {
        for emoji in [
            "👍",
            "👍🏽",
            "❤️",
            "🧑‍💻",
            "🇩🇪",
            "🏴󠁧󠁢󠁳󠁣󠁴󠁿",
            "1️⃣",
            "#️⃣",
            "🅰️",
            "ℹ️",
            "Ⓜ️",
            "©️",
            "™️",
            "↗️",
        ] {
            assert!(is_reaction(emoji), "{emoji}");
        }
        for text in [
            "",
            "ok",
            "1",
            "#",
            "👍 👍",
            "é",
            "a👍",
            "\u{200B}",
            "👍\u{202E}",
        ] {
            assert!(!is_reaction(text), "{text:?}");
        }
        assert!(!is_reaction(&"🎉".repeat(10)));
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
