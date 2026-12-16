//! One workspace: its channels, who is in each private channel and direct
//! message, every message, and every open WebSocket.
//!
//! Each person keeps one WebSocket per workspace. Sockets are tagged with
//! their user id, so a message in a private channel or direct message goes
//! only to the sockets of the people in it.
//!
//! It also records every shared image: which channel it was uploaded to, by
//! whom, and which message it was sent with. The bytes are in R2 (see
//! `images.rs`). And it previews the links in messages (see `previews.rs`),
//! keeping each preview's picture in R2 the same way.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use worker::*;
use yaklet_protocol::api::{
    AddToChannel, CreateChannel, EXPORT_PAGE, ExportPage, ExportStart, JoinShared, NewAgent,
    NewApp, NewModelToken, NewWebhook, OpenDirect, ReadPages, Role, SetAi, SetModels, SetSecret,
    SetStatus, SetWebTools, ShareChannel, UpdateAgent, UpdateApp, UpdateChannel, UpdateProfile,
    WebSearch,
};
use yaklet_protocol::connect::What;
use yaklet_protocol::{
    Agent, BROADCASTS, Channel, ChannelKind, ClientMsg, FileInfo, ImageInfo, Label, LabelChange,
    LinkPreview, MAX_BIO_CHARS, MAX_BODY_CHARS, MAX_DIRECT_PEOPLE, MAX_FILES_PER_MESSAGE,
    MAX_IMAGES_PER_MESSAGE, MAX_PAUSE_MS, MAX_PICTURE_BYTES, MAX_PICTURE_SIDE, MAX_PINS,
    MAX_REACTIONS, MAX_REPLIERS, MAX_SAVED, MAX_STATUS_MS, MAX_THREAD_REPLIES, MAX_TOPIC_CHARS,
    MAX_UNREAD_COUNTED, Message, PICTURE_TYPES, Person, Reaction, Replies, SEARCH_PAGE,
    SearchQuery, ServerMsg, Status, Unread, change_labels, channel_name, file_name, file_type,
    find_links, find_mentions, image_name, is_broadcast, is_reaction, link_url, parse_search,
    tidy_bio, tidy_labels, tidy_status, tidy_topic,
};
use yaklet_protocol::{
    MAX_AGENT_BODY_CHARS, MAX_AGENTS_EACH, MAX_NAME_CHARS, PING, PONG, Work, folded,
    is_broadcast_name, is_runtime_id, name_mixes_up, spaced, tidy_work, visible,
};

mod ai;
mod apps;
mod balances;
mod connect;
mod guests;
mod knowledge;
use guests::Guestness;
mod calls;
mod checklist;
mod emoji;
mod inbox;
mod library;
mod migration;
mod models;
pub(crate) mod pages;
pub(crate) mod push;
mod schedule;
mod sites;
mod support;
mod usage;
mod vault;
mod web;
mod workflows;

use crate::http::*;
use crate::images::Kind;
use crate::mail::Missed;
use crate::previews::previews_for;
use crate::{
    DevSeed, Identity, MissedNews, NewFile, NewImage, PersonNews, Removal, UploadCheck, dev_tools,
};

/// Past any message id, for asking for the most recent page: JavaScript's
/// largest exact integer, as SQL values cross into JavaScript.
const NEWEST: i64 = (1 << 53) - 1;
/// Messages previewed at once; see `Workspace::previewing`.
const MAX_PREVIEWING: usize = 2;
/// How many messages a page of a channel's history holds.
const HISTORY_LIMIT: i64 = 100;
/// Widest or tallest image the server accepts, in pixels: what the app will
/// decode.
const MAX_IMAGE_SIDE: u32 = 20_000;
/// Images added to the box but never sent are deleted after a day, bytes
/// and all.
const UNSENT_KEPT_MS: i64 = 24 * 60 * 60 * 1000;
/// Images and files one person can add without sending in that day.
/// Removing one from the box doesn't tell the server, so this is generous.
const MAX_UNSENT_IMAGES: i64 = 200;
/// And how many bytes of them: files can be 100 MB, so this is what keeps
/// one person from filling the bucket.
const MAX_UNSENT_BYTES: i64 = 1024 * 1024 * 1024;
/// How soon the alarm tries again when deleting bytes from R2 failed.
const RETRY_MS: i64 = 5 * 60 * 1000;
/// How soon the alarm deletes the bytes of a deleted message's images.
const CLEAN_UP_SOON_MS: i64 = 1000;
/// How long a signed-out session is remembered, to refuse a socket that
/// was on its way in as it ended.
const ENDED_KEPT_MS: i64 = 10 * 60 * 1000;

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS people (
        user_id TEXT PRIMARY KEY,
        name TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS channels (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        name TEXT NOT NULL,
        direct_key TEXT UNIQUE,
        created_by TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL
    );
    CREATE UNIQUE INDEX IF NOT EXISTS channel_names ON channels (name) WHERE kind != 'direct';
    CREATE TABLE IF NOT EXISTS channel_members (
        channel_id TEXT NOT NULL REFERENCES channels (id),
        user_id TEXT NOT NULL,
        PRIMARY KEY (channel_id, user_id)
    );
    CREATE INDEX IF NOT EXISTS memberships_by_person ON channel_members (user_id, channel_id);
    -- Direct messages and mentions to email someone about, if they're
    -- still unread then, and yaklet is closed.
    CREATE TABLE IF NOT EXISTS email_due (
        user_id TEXT NOT NULL,
        message_id INTEGER NOT NULL,
        due_at_ms INTEGER NOT NULL,
        PRIMARY KEY (user_id, message_id)
    );
    CREATE INDEX IF NOT EXISTS email_due_by_time ON email_due (due_at_ms);
    -- Messages pinned to their channel, and by whom.
    CREATE TABLE IF NOT EXISTS pins (
        message_id INTEGER PRIMARY KEY REFERENCES messages (id),
        channel_id TEXT NOT NULL REFERENCES channels (id),
        pinned_by TEXT NOT NULL,
        pinned_at_ms INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS pins_by_channel ON pins (channel_id, pinned_at_ms);
    -- Where the workspace's agents get AI models (see models.rs): one row.
    CREATE TABLE IF NOT EXISTS models (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        source TEXT NOT NULL DEFAULT 'off',
        gateway TEXT,
        account TEXT,
        gateway_id TEXT,
        key_sealed TEXT,
        key_set_at_ms INTEGER,
        key_set_by TEXT,
        monthly_tokens INTEGER
    );
    -- Tokens agents make model calls with, by a hash of each.
    CREATE TABLE IF NOT EXISTS model_tokens (
        hash TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        agent_id TEXT,
        expires_at_ms INTEGER NOT NULL
    );
    -- What each model call used.
    CREATE TABLE IF NOT EXISTS model_use (
        id INTEGER PRIMARY KEY,
        user_id TEXT NOT NULL,
        agent_id TEXT,
        model TEXT NOT NULL,
        prompt_tokens INTEGER NOT NULL,
        completion_tokens INTEGER NOT NULL,
        cost REAL NOT NULL DEFAULT 0,
        at_ms INTEGER NOT NULL,
        settled INTEGER NOT NULL DEFAULT 1
    );
    CREATE INDEX IF NOT EXISTS model_use_by_time ON model_use (at_ms);
    -- Whether the workspace's agents search the web, and with whose
    -- TinyFish key (see web.rs): one row.
    CREATE TABLE IF NOT EXISTS web_tools (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        source TEXT NOT NULL DEFAULT 'off',
        key_sealed TEXT,
        key_set_at_ms INTEGER,
        key_set_by TEXT,
        search_on INTEGER NOT NULL DEFAULT 1,
        pages_on INTEGER NOT NULL DEFAULT 1
    );
    -- Channels shared through a hub with other servers' workspaces (see
    -- connect.rs): this workspace's member id there and its secret,
    -- sealed, the last of the hub's events applied, and the other members,
    -- as JSON.
    CREATE TABLE IF NOT EXISTS shares (
        share_id TEXT PRIMARY KEY,
        hub TEXT NOT NULL,
        channel_id TEXT NOT NULL,
        member_id TEXT NOT NULL,
        secret_sealed TEXT NOT NULL,
        last_seq INTEGER NOT NULL DEFAULT 0,
        members TEXT NOT NULL DEFAULT '[]',
        made_here INTEGER NOT NULL DEFAULT 0,
        ended INTEGER NOT NULL DEFAULT 0,
        created_at_ms INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS shares_by_channel ON shares (channel_id, ended);
    -- Which event is which message here, both ways.
    CREATE TABLE IF NOT EXISTS share_events (
        share_id TEXT NOT NULL,
        event_id TEXT NOT NULL,
        message_id INTEGER NOT NULL,
        PRIMARY KEY (share_id, event_id)
    );
    CREATE INDEX IF NOT EXISTS share_events_by_message ON share_events (message_id);
    -- Events to send to a hub, in order, until it has them.
    CREATE TABLE IF NOT EXISTS share_outbox (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        share_id TEXT NOT NULL,
        event TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS share_outbox_by_share ON share_outbox (share_id, id);
    -- Pages: a channel's tabs, each a small web page (pages.rs). Each
    -- version lists its files, as JSON, whose bytes are in R2 by hash.
    CREATE TABLE IF NOT EXISTS pages (
        id TEXT PRIMARY KEY,
        channel_id TEXT NOT NULL,
        title TEXT NOT NULL,
        version INTEGER NOT NULL,
        created_by TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL,
        updated_by TEXT NOT NULL,
        updated_at_ms INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS pages_by_channel ON pages (channel_id, created_at_ms);
    CREATE TABLE IF NOT EXISTS page_versions (
        page_id TEXT NOT NULL,
        version INTEGER NOT NULL,
        files TEXT NOT NULL,
        made_by TEXT NOT NULL,
        made_at_ms INTEGER NOT NULL,
        note TEXT,
        PRIMARY KEY (page_id, version)
    );
    -- What a page was allowed to ask of the vault (its yaklet.json's asks),
    -- for the version it was then, by an owner or admin.
    CREATE TABLE IF NOT EXISTS page_approvals (
        page_id TEXT PRIMARY KEY,
        version INTEGER NOT NULL,
        asks TEXT NOT NULL,
        allowed_by TEXT NOT NULL,
        allowed_at_ms INTEGER NOT NULL
    );
    -- Pages published at a public address, by a random id the address has.
    CREATE TABLE IF NOT EXISTS published_pages (
        page_id TEXT PRIMARY KEY,
        publish_id TEXT NOT NULL UNIQUE,
        published_by TEXT NOT NULL,
        published_at_ms INTEGER NOT NULL,
        version INTEGER
    );
    -- Pages' data: their values, by key, as any JSON (see workspace/pages.rs).
    CREATE TABLE IF NOT EXISTS page_data (
        page_id TEXT NOT NULL,
        key TEXT NOT NULL,
        value TEXT NOT NULL,
        updated_by TEXT NOT NULL,
        updated_at_ms INTEGER NOT NULL,
        PRIMARY KEY (page_id, key)
    );
    -- Shares this workspace left while their hub couldn't be told, each as
    -- the member it was, to tell it later.
    CREATE TABLE IF NOT EXISTS shares_left (
        share_id TEXT NOT NULL,
        member_id TEXT NOT NULL,
        hub TEXT NOT NULL,
        secret_sealed TEXT NOT NULL,
        left_at_ms INTEGER NOT NULL,
        PRIMARY KEY (share_id, member_id)
    );
    -- Apps: bots that post through the API and webhooks (see apps.rs).
    -- Each is a person too, whose row says who added it (app_by).
    CREATE TABLE IF NOT EXISTS apps (
        user_id TEXT PRIMARY KEY,
        about TEXT NOT NULL DEFAULT '',
        scopes TEXT NOT NULL DEFAULT '[]',
        added_by TEXT NOT NULL,
        added_at_ms INTEGER NOT NULL,
        token_hash TEXT UNIQUE,
        token_set_at_ms INTEGER,
        used_at_ms INTEGER
    );
    CREATE TABLE IF NOT EXISTS webhooks (
        id TEXT PRIMARY KEY,
        app_id TEXT NOT NULL,
        channel_id TEXT NOT NULL,
        secret_hash TEXT NOT NULL,
        created_by TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL,
        used_at_ms INTEGER
    );
    -- Each person's agents' searches and pages read, by the day (UTC),
    -- counted in days since the Unix epoch.
    CREATE TABLE IF NOT EXISTS web_use (
        day INTEGER NOT NULL,
        user_id TEXT NOT NULL,
        searches INTEGER NOT NULL DEFAULT 0,
        pages INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (day, user_id)
    );
    -- Secrets the workspace's agents use, each value sealed (see vault.rs).
    CREATE TABLE IF NOT EXISTS vault (
        name TEXT PRIMARY KEY,
        sealed TEXT NOT NULL,
        note TEXT NOT NULL DEFAULT '',
        agents TEXT,
        updated_by TEXT NOT NULL,
        updated_at_ms INTEGER NOT NULL,
        value_set_at_ms INTEGER,
        used_by TEXT,
        used_at_ms INTEGER
    );
    -- The addresses agents' answers linked to, by host, so a site deployed
    -- there can say where it came from (see sites.rs).
    CREATE TABLE IF NOT EXISTS site_links (
        host TEXT NOT NULL,
        message_id INTEGER NOT NULL,
        channel_id TEXT NOT NULL,
        parent_id INTEGER,
        agent_id TEXT NOT NULL,
        at_ms INTEGER NOT NULL,
        PRIMARY KEY (host, message_id)
    );
    CREATE INDEX IF NOT EXISTS site_links_by_message ON site_links (message_id);
    -- Messages people saved for later, each for themselves.
    CREATE TABLE IF NOT EXISTS saved (
        user_id TEXT NOT NULL,
        message_id INTEGER NOT NULL REFERENCES messages (id),
        saved_at_ms INTEGER NOT NULL,
        PRIMARY KEY (user_id, message_id)
    );
    CREATE INDEX IF NOT EXISTS saved_by_message ON saved (message_id);
    -- Channels and direct messages someone has muted: they don't notify.
    CREATE TABLE IF NOT EXISTS muted_channels (
        user_id TEXT NOT NULL,
        channel_id TEXT NOT NULL REFERENCES channels (id),
        PRIMARY KEY (user_id, channel_id)
    );
    -- Conversations someone has closed: out of their sidebar until they
    -- open one again, or it has something for them. Unlike leaving, they
    -- stay in it, and it still counts as unread and notifies.
    CREATE TABLE IF NOT EXISTS closed_channels (
        user_id TEXT NOT NULL,
        channel_id TEXT NOT NULL REFERENCES channels (id),
        PRIMARY KEY (user_id, channel_id)
    );
    -- How someone sorts their sidebar: a JSON list of labels, each with the
    -- channels under it.
    CREATE TABLE IF NOT EXISTS sidebar_labels (
        user_id TEXT PRIMARY KEY,
        labels TEXT NOT NULL
    );
    -- Public channels someone has left: out of their sidebar, unread and
    -- notifications, until they join again. Everyone else is in every
    -- public channel.
    CREATE TABLE IF NOT EXISTS left_channels (
        user_id TEXT NOT NULL,
        channel_id TEXT NOT NULL REFERENCES channels (id),
        PRIMARY KEY (user_id, channel_id)
    );
    -- The public channels each guest is in: a guest sees no others.
    CREATE TABLE IF NOT EXISTS guest_channels (
        user_id TEXT NOT NULL,
        channel_id TEXT NOT NULL REFERENCES channels (id),
        PRIMARY KEY (user_id, channel_id)
    );
    CREATE INDEX IF NOT EXISTS guests_by_channel ON guest_channels (channel_id, user_id);
    CREATE TABLE IF NOT EXISTS messages (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        channel_id TEXT NOT NULL REFERENCES channels (id),
        author_id TEXT NOT NULL,
        author TEXT NOT NULL,
        body TEXT NOT NULL,
        sent_at_ms INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS messages_by_channel ON messages (channel_id, id);
    CREATE TABLE IF NOT EXISTS images (
        id TEXT PRIMARY KEY,
        channel_id TEXT NOT NULL REFERENCES channels (id),
        uploader_id TEXT NOT NULL,
        -- Empty until the image is sent with a message.
        message_id INTEGER REFERENCES messages (id),
        position INTEGER NOT NULL DEFAULT 0,
        name TEXT NOT NULL,
        content_type TEXT NOT NULL,
        size INTEGER NOT NULL,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        uploaded_at_ms INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS images_by_message ON images (message_id, position);
    CREATE TABLE IF NOT EXISTS link_previews (
        message_id INTEGER NOT NULL REFERENCES messages (id),
        position INTEGER NOT NULL,
        url TEXT NOT NULL,
        site TEXT,
        title TEXT,
        description TEXT,
        -- The server's copy of its picture, if it has one.
        image_id TEXT,
        image_name TEXT,
        image_type TEXT,
        image_size INTEGER,
        image_width INTEGER,
        image_height INTEGER,
        PRIMARY KEY (message_id, position)
    );
    CREATE INDEX IF NOT EXISTS link_previews_by_image ON link_previews (image_id);
    CREATE TABLE IF NOT EXISTS reactions (
        message_id INTEGER NOT NULL REFERENCES messages (id),
        emoji TEXT NOT NULL,
        user_id TEXT NOT NULL,
        reacted_at_ms INTEGER NOT NULL,
        PRIMARY KEY (message_id, emoji, user_id)
    );
    -- What the object knows about itself, such as its name, which an alarm
    -- isn't told.
    CREATE TABLE IF NOT EXISTS about (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    -- Images deleted whose bytes are still to delete from R2.
    CREATE TABLE IF NOT EXISTS doomed_images (
        id TEXT PRIMARY KEY
    );
    -- Who each message mentions, to count the mentions people haven't read.
    CREATE TABLE IF NOT EXISTS mentions (
        message_id INTEGER NOT NULL REFERENCES messages (id),
        channel_id TEXT NOT NULL,
        user_id TEXT NOT NULL,
        PRIMARY KEY (message_id, user_id)
    );
    CREATE INDEX IF NOT EXISTS mentions_by_person ON mentions (user_id, channel_id, message_id);
    CREATE INDEX IF NOT EXISTS mentions_by_channel ON mentions (channel_id, message_id);
    -- How far each person has read each channel: up to and including
    -- message_id. Without a row, up to the person's read_since.
    CREATE TABLE IF NOT EXISTS reads (
        user_id TEXT NOT NULL,
        channel_id TEXT NOT NULL,
        message_id INTEGER NOT NULL,
        PRIMARY KEY (user_id, channel_id)
    );
";

/// A channel with its members as one comma-separated column. Public channels
/// have no member rows: everyone in the workspace can see them.
const CHANNEL_COLUMNS: &str = "
    SELECT c.id, c.kind, c.name, c.topic, c.archived_at_ms, c.created_by, c.direct_key,
        (SELECT group_concat(m.user_id) FROM channel_members m WHERE m.channel_id = c.id)
            AS member_ids,
        (SELECT group_concat(g.user_id) FROM guest_channels g WHERE g.channel_id = c.id)
            AS guest_ids,
        (SELECT json_group_array(DISTINCT json_extract(m.value, '$.org'))
             FROM shares s, json_each(s.members) m WHERE s.channel_id = c.id AND s.ended = 0)
            AS shared_with,
        (SELECT json_group_array(json_object('id', p.id, 'title', p.title,
                    'version', p.version, 'created_by', p.created_by,
                    'updated_by', p.updated_by, 'updated_at_ms', p.updated_at_ms,
                    'published', (SELECT json_object('id', pp.publish_id, 'version', pp.version)
                        FROM published_pages pp WHERE pp.page_id = p.id)))
             FROM (SELECT * FROM pages WHERE channel_id = c.id ORDER BY created_at_ms) p)
            AS pages
    FROM channels c";

const MESSAGE_COLUMNS: &str =
    "id, channel_id, author_id, author, body, sent_at_ms, client_id, edited_at_ms, parent_id";

/// The same, from `messages m` joined to another table.
const JOINED_MESSAGE_COLUMNS: &str = "m.id AS id, m.channel_id AS channel_id,
    m.author_id AS author_id, m.author AS author, m.body AS body, m.sent_at_ms AS sent_at_ms,
    m.client_id AS client_id, m.edited_at_ms AS edited_at_ms, m.parent_id AS parent_id";

/// Longest search read, in characters: far more than anyone types.
const MAX_SEARCH_CHARS: usize = 200;
/// Most words and phrases one search looks for.
const MAX_SEARCH_TERMS: usize = 12;

/// How long a direct message or mention waits, unread, before its person
/// is emailed about it, if yaklet is closed; on a development server, a few
/// seconds, to try it.
const EMAIL_AFTER_MS: i64 = 10 * 60 * 1000;
const DEV_EMAIL_AFTER_MS: i64 = 30 * 1000;
/// The least time between two such emails to one person: what comes
/// meanwhile waits for the next.
const EMAIL_GAP_MS: i64 = 60 * 60 * 1000;
const DEV_EMAIL_GAP_MS: i64 = 60 * 1000;
/// Most messages one email lists; it says how many more there are.
const MAX_EMAILED: usize = 10;
/// Most of a message an email quotes, in characters.
const MAX_EMAILED_CHARS: usize = 300;

/// Most times one person is said to be typing in a second, wherever:
/// enough for a channel's box and a thread's at once.
const TYPING_PER_SECOND: u32 = 2;
/// Most times one person can change which agents their apps run in ten
/// seconds: each change tells everyone connected.
const HOSTS_PER_TEN_SECONDS: u32 = 10;
/// Most agents one person can have added, removed ones that said something
/// included, which are kept for what they said: enough that someone who
/// tries agents out over the years never runs out, as those still here
/// have a limit of their own (`MAX_AGENTS_EACH`).
const MAX_AGENTS_KEPT: i64 = 500;

/// What a [`ClientMsg::Send`] asks to post.
struct Posting<'a> {
    channel_id: &'a str,
    body: &'a str,
    image_ids: &'a [String],
    file_ids: &'a [String],
    client_id: Option<String>,
    parent_id: Option<i64>,
    /// For an agent's message, its work on it so far, and its owner.
    agent: Option<(Work, String)>,
    /// When it was said, if not now: elsewhere, in a shared channel.
    sent_at_ms: Option<i64>,
}

/// Which page of a channel's history to send.
#[derive(Clone, Copy)]
enum Page {
    Newest,
    Before(i64),
    After(i64),
    Around(i64),
}

/// Changes to tables made by earlier versions, run after [`SCHEMA`]. Each
/// runs once: it's skipped when what it adds is already there.
const MIGRATIONS: [(&str, &str, &str); 34] = [
    // The version a published page shows, which an owner or admin chose.
    (
        "published_pages",
        "version",
        "ALTER TABLE published_pages ADD COLUMN version INTEGER",
    ),
    // Who wrote a page's version's files, when that's not whoever made it
    // (a rename, or going back): whose rights its channel reading follows.
    (
        "page_versions",
        "files_by",
        "ALTER TABLE page_versions ADD COLUMN files_by TEXT",
    ),
    (
        "messages",
        "client_id",
        "ALTER TABLE messages ADD COLUMN client_id TEXT",
    ),
    // The newest message when someone joined, or first connected after
    // unread counts came in: everything up to it counts as read, so nobody
    // starts out with a workspace's whole history unread.
    (
        "people",
        "read_since",
        "ALTER TABLE people ADD COLUMN read_since INTEGER",
    ),
    (
        "messages",
        "edited_at_ms",
        "ALTER TABLE messages ADD COLUMN edited_at_ms INTEGER",
    ),
    // The images table holds every shared file: 'image' for images, shown
    // in messages, and 'file' for anything else, with a width and height
    // of 0.
    (
        "images",
        "kind",
        "ALTER TABLE images ADD COLUMN kind TEXT NOT NULL DEFAULT 'image'",
    ),
    // A file's picture: a row of kind 'preview', sent and deleted with it.
    (
        "images",
        "preview_id",
        "ALTER TABLE images ADD COLUMN preview_id TEXT",
    ),
    // Someone's profile here: what they've written about themselves, and
    // their picture as the JSON of an ImageInfo, its bytes in R2 like an
    // image's.
    (
        "people",
        "bio",
        "ALTER TABLE people ADD COLUMN bio TEXT NOT NULL DEFAULT ''",
    ),
    (
        "people",
        "picture",
        "ALTER TABLE people ADD COLUMN picture TEXT",
    ),
    // For a reply, the message whose thread it's in. Replies are left out
    // of a channel's history.
    (
        "messages",
        "parent_id",
        "ALTER TABLE messages ADD COLUMN parent_id INTEGER",
    ),
    // Their role, as the directory last said: 'owner', 'admin' or 'member'.
    (
        "people",
        "role",
        "ALTER TABLE people ADD COLUMN role TEXT NOT NULL DEFAULT 'member'",
    ),
    // When they were last removed from the workspace, and last joined it,
    // by the directory's clock. They're removed if the removal is the later.
    (
        "people",
        "removed_at_ms",
        "ALTER TABLE people ADD COLUMN removed_at_ms INTEGER",
    ),
    (
        "people",
        "joined_at_ms",
        "ALTER TABLE people ADD COLUMN joined_at_ms INTEGER",
    ),
    // What a channel's for, shown beside its name.
    (
        "channels",
        "topic",
        "ALTER TABLE channels ADD COLUMN topic TEXT NOT NULL DEFAULT ''",
    ),
    // When it was archived: read-only from then. Null while it's in use.
    (
        "channels",
        "archived_at_ms",
        "ALTER TABLE channels ADD COLUMN archived_at_ms INTEGER",
    ),
    // Until when someone's notifications are paused, if they are.
    (
        "people",
        "paused_until_ms",
        "ALTER TABLE people ADD COLUMN paused_until_ms INTEGER",
    ),
    // When they were last emailed about messages they'd missed.
    (
        "people",
        "emailed_at_ms",
        "ALTER TABLE people ADD COLUMN emailed_at_ms INTEGER",
    ),
    // What they say they're up to: an emoji, a few words, and when it
    // clears itself. No emoji is no status.
    (
        "people",
        "status_emoji",
        "ALTER TABLE people ADD COLUMN status_emoji TEXT",
    ),
    (
        "people",
        "status_text",
        "ALTER TABLE people ADD COLUMN status_text TEXT",
    ),
    (
        "people",
        "status_until_ms",
        "ALTER TABLE people ADD COLUMN status_until_ms INTEGER",
    ),
    // For an agent: whose it is, and what kind. Null for a person.
    (
        "people",
        "agent_owner",
        "ALTER TABLE people ADD COLUMN agent_owner TEXT",
    ),
    (
        "people",
        "agent_runtime",
        "ALTER TABLE people ADD COLUMN agent_runtime TEXT",
    ),
    // For an agent's message, how its work on it is going: a Work, as JSON.
    (
        "messages",
        "agent_work",
        "ALTER TABLE messages ADD COLUMN agent_work TEXT",
    ),
    // The model an agent uses, by name, as its owner's app says.
    (
        "people",
        "agent_model",
        "ALTER TABLE people ADD COLUMN agent_model TEXT",
    ),
    // For a guest, what they may reach: a GuestAccess, as JSON.
    (
        "people",
        "guest",
        "ALTER TABLE people ADD COLUMN guest TEXT",
    ),
    // Whether a model call's use is what it used, or what it might while
    // it's under way (see models.rs).
    (
        "model_use",
        "settled",
        "ALTER TABLE model_use ADD COLUMN settled INTEGER NOT NULL DEFAULT 1",
    ),
    // When a secret's value last changed, as its note can change alone.
    (
        "vault",
        "value_set_at_ms",
        "ALTER TABLE vault ADD COLUMN value_set_at_ms INTEGER",
    ),
    // What agents may do with web search: search, read pages, or both.
    (
        "web_tools",
        "search_on",
        "ALTER TABLE web_tools ADD COLUMN search_on INTEGER NOT NULL DEFAULT 1",
    ),
    (
        "web_tools",
        "pages_on",
        "ALTER TABLE web_tools ADD COLUMN pages_on INTEGER NOT NULL DEFAULT 1",
    ),
    // An app's bot: who added it (see apps.rs).
    (
        "people",
        "app_by",
        "ALTER TABLE people ADD COLUMN app_by TEXT",
    ),
    // Someone from another workspace, met in a shared channel (connect.rs):
    // their organization, and the share.
    (
        "people",
        "external_org",
        "ALTER TABLE people ADD COLUMN external_org TEXT",
    ),
    (
        "people",
        "external_share",
        "ALTER TABLE people ADD COLUMN external_share TEXT",
    ),
    // A share's other members, for a table made while Connect was being
    // written, before it kept them.
    (
        "shares",
        "members",
        "ALTER TABLE shares ADD COLUMN members TEXT NOT NULL DEFAULT '[]'",
    ),
    // The member ids a workspace had in a share before it left and joined
    // again, whose events are its own.
    (
        "shares",
        "former_members",
        "ALTER TABLE shares ADD COLUMN former_members TEXT NOT NULL DEFAULT '[]'",
    ),
];

const IMAGE_COLUMNS: &str = "id, kind, name, content_type, size, width, height, channel_id,
    uploader_id, message_id, preview_id";

#[derive(Deserialize)]
struct ImageRow {
    id: String,
    /// What [`Kind::as_str`] says.
    kind: String,
    name: String,
    content_type: String,
    size: u64,
    width: u32,
    height: u32,
    channel_id: String,
    uploader_id: String,
    message_id: Option<i64>,
    /// A file's picture.
    preview_id: Option<String>,
}

impl ImageRow {
    fn is(&self, kind: Kind) -> bool {
        self.kind == kind.as_str()
    }
}

impl From<ImageRow> for ImageInfo {
    fn from(row: ImageRow) -> Self {
        ImageInfo {
            id: row.id,
            name: row.name,
            content_type: row.content_type,
            size: row.size,
            width: row.width,
            height: row.height,
        }
    }
}

impl From<ImageRow> for FileInfo {
    /// Without its picture, which is a row of its own.
    fn from(row: ImageRow) -> Self {
        FileInfo {
            id: row.id,
            name: row.name,
            content_type: row.content_type,
            size: row.size,
            preview: None,
        }
    }
}

const PREVIEW_COLUMNS: &str = "p.message_id, p.url, p.site, p.title, p.description,
    p.image_id, p.image_name, p.image_type, p.image_size, p.image_width, p.image_height,
    m.channel_id";

#[derive(Deserialize)]
struct PreviewRow {
    message_id: i64,
    url: String,
    site: Option<String>,
    title: Option<String>,
    description: Option<String>,
    image_id: Option<String>,
    image_name: Option<String>,
    image_type: Option<String>,
    image_size: Option<u64>,
    image_width: Option<u32>,
    image_height: Option<u32>,
    channel_id: String,
}

impl PreviewRow {
    fn image(&self) -> Option<ImageInfo> {
        Some(ImageInfo {
            id: self.image_id.clone()?,
            name: self.image_name.clone()?,
            content_type: self.image_type.clone()?,
            size: self.image_size?,
            width: self.image_width?,
            height: self.image_height?,
        })
    }
}

impl From<PreviewRow> for LinkPreview {
    fn from(row: PreviewRow) -> Self {
        LinkPreview {
            image: row.image(),
            url: row.url,
            site: row.site,
            title: row.title,
            description: row.description,
        }
    }
}

#[derive(Deserialize)]
struct ReactionRow {
    message_id: i64,
    emoji: String,
    user_id: String,
}

/// Groups reaction rows, oldest first, into each message's reactions in
/// the order their emoji were first used.
fn group_reactions(rows: Vec<ReactionRow>) -> HashMap<i64, Vec<Reaction>> {
    let mut by_message: HashMap<i64, Vec<Reaction>> = HashMap::new();
    for row in rows {
        let reactions = by_message.entry(row.message_id).or_default();
        match reactions
            .iter_mut()
            .find(|reaction| reaction.emoji == row.emoji)
        {
            Some(reaction) => reaction.user_ids.push(row.user_id),
            None => reactions.push(Reaction {
                emoji: row.emoji,
                user_ids: vec![row.user_id],
            }),
        }
    }
    by_message
}

/// The session the directory says was signed out.
#[derive(Deserialize)]
struct EndedSession {
    session: String,
}

/// The workspace's settings, as the directory says they are now.
#[derive(Deserialize)]
struct Settings {
    members_can_invite: bool,
    #[serde(default)]
    primary_owner_id: Option<String>,
}

#[derive(Deserialize)]
struct ChannelRow {
    id: String,
    kind: ChannelKind,
    name: String,
    topic: Option<String>,
    archived_at_ms: Option<i64>,
    created_by: Option<String>,
    /// A direct message's people, sorted and joined with `:`: two for one
    /// between two people, more for a group, and none for a group that
    /// removing someone has left with two, or with people who already have
    /// a group of their own.
    direct_key: Option<String>,
    member_ids: Option<String>,
    /// For a public channel, the guests in it.
    #[serde(default)]
    guest_ids: Option<String>,
    /// Shared with other servers' workspaces: their organizations, as JSON.
    #[serde(default)]
    shared_with: Option<String>,
    /// Its pages, as tabs, as JSON.
    #[serde(default)]
    pages: Option<String>,
}

impl From<ChannelRow> for Channel {
    fn from(row: ChannelRow) -> Self {
        Channel {
            id: row.id,
            kind: row.kind,
            name: row.name,
            member_ids: row
                .member_ids
                .iter()
                .chain(row.guest_ids.iter())
                .flat_map(|ids| ids.split(','))
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .collect(),
            topic: row.topic.unwrap_or_default(),
            archived: row.archived_at_ms.is_some(),
            created_by: row.created_by.unwrap_or_default(),
            group: row.kind == ChannelKind::Direct
                && row
                    .direct_key
                    .as_ref()
                    .is_none_or(|key| key.split(':').count() > 2),
            shared_with: row
                .shared_with
                .and_then(|orgs| serde_json::from_str(&orgs).ok())
                .unwrap_or_default(),
            pages: row
                .pages
                .and_then(|pages| serde_json::from_str(&pages).ok())
                .unwrap_or_default(),
        }
    }
}

#[derive(Deserialize)]
struct NameRow {
    name: String,
}

#[derive(Deserialize)]
struct PersonRow {
    user_id: String,
    name: String,
    bio: Option<String>,
    /// An ImageInfo, as JSON.
    picture: Option<String>,
    role: Option<Role>,
    removed_at_ms: Option<i64>,
    joined_at_ms: Option<i64>,
    status_emoji: Option<String>,
    status_text: Option<String>,
    status_until_ms: Option<i64>,
    agent_owner: Option<String>,
    agent_runtime: Option<String>,
    agent_model: Option<String>,
    guest: Option<String>,
    /// For an app's bot: who added it.
    app_by: Option<String>,
    /// For someone in another workspace, met in a shared channel: their
    /// organization.
    external_org: Option<String>,
}

impl PersonRow {
    /// Removed, and not invited back since.
    fn removed(&self) -> bool {
        self.removed_at_ms
            .is_some_and(|removed| removed > self.joined_at_ms.unwrap_or(0))
    }
}

impl From<PersonRow> for Person {
    fn from(row: PersonRow) -> Self {
        let removed = row.removed();
        Person {
            user_id: row.user_id,
            name: row.name,
            bio: row.bio.unwrap_or_default(),
            picture: row
                .picture
                .and_then(|picture| serde_json::from_str(&picture).ok()),
            role: row.role.unwrap_or_default(),
            removed,
            // Not once it's over, nor for someone who's gone.
            status: row
                .status_emoji
                .filter(|emoji| !emoji.is_empty() && !removed)
                .map(|emoji| Status {
                    emoji,
                    text: row.status_text.unwrap_or_default(),
                    until_ms: row.status_until_ms,
                })
                .filter(|status| status.current(now_ms())),
            agent: row.agent_owner.map(|owner_id| Agent {
                owner_id,
                runtime: row.agent_runtime.unwrap_or_default(),
                model: row.agent_model,
            }),
            guest: row
                .guest
                .map(|guest| serde_json::from_str(&guest).unwrap_or_default()),
            app: row
                .app_by
                .map(|added_by| yaklet_protocol::BotOf { added_by }),
            external: row.external_org,
        }
    }
}

const PERSON_COLUMNS: &str = "user_id, name, bio, picture, role, removed_at_ms, joined_at_ms,
    status_emoji, status_text, status_until_ms, agent_owner, agent_runtime, agent_model, guest,
    app_by, external_org";

#[derive(Deserialize)]
struct PictureRow {
    picture: String,
}

#[derive(Deserialize)]
struct ValueRow {
    value: String,
}

/// A `SELECT MIN(…) AS n` row, which is null when there are no rows.
#[derive(Deserialize)]
struct MaybeCount {
    n: Option<i64>,
}

#[derive(Deserialize)]
struct IdRow {
    id: String,
}

/// How many images and files someone has waiting unsent, and their bytes.
#[derive(Deserialize)]
struct UnsentRow {
    n: i64,
    bytes: i64,
}

#[derive(Deserialize)]
struct UserIdRow {
    user_id: String,
}

/// A message someone saved, and where it is.
#[derive(Deserialize)]
struct SavedRow {
    message_id: i64,
    channel_id: String,
}

#[derive(Deserialize)]
struct BodyRow {
    body: String,
}

#[derive(Deserialize)]
struct MentionRow {
    message_id: i64,
    user_id: String,
}

/// How many replies a message has, and the newest.
#[derive(Deserialize)]
struct ReplyCountRow {
    parent_id: i64,
    n: i64,
    newest_id: i64,
    newest_at_ms: i64,
}

#[derive(Deserialize)]
struct ReplierRow {
    parent_id: i64,
    author_id: String,
}

#[derive(Deserialize)]
struct AuthorRow {
    author_id: String,
}

/// How many unread messages a channel has, the newest one's id (null when
/// there are none), and how many mention the reader.
#[derive(Deserialize)]
struct UnreadRow {
    channel_id: String,
    after: i64,
    n: i64,
    newest: Option<i64>,
    mentions: i64,
}

/// A channel's newest message, and how far someone has read it.
#[derive(Deserialize)]
struct ReadPosition {
    newest: Option<i64>,
    read: Option<i64>,
}

#[durable_object]
pub struct Workspace {
    state: State,
    env: Env,
    sql: SqlStorage,
    /// Messages whose links are being previewed right now. Each holds a
    /// picture in memory while copying it, so only a few go at once.
    previewing: Cell<usize>,
    /// Sessions signed out lately, and when.
    calls: RefCell<HashMap<String, calls::Call>>,
    ended_sessions: RefCell<HashMap<String, i64>>,
    /// For each person, when the second began in which they were last said
    /// to be typing, and how many times in it, so a busy or misbehaving app
    /// can't flood the others.
    typing_passed: RefCell<HashMap<String, (i64, u32)>>,
    /// Likewise, when ten seconds began in which they last changed which
    /// agents their apps run, and how many times in them.
    hosts_passed: RefCell<HashMap<String, (i64, u32)>>,
    /// How much of each app's and webhook's allowance is left (see apps.rs).
    app_limits: RefCell<HashMap<String, apps::Allowance>>,
    /// The company's sites, as last read from Cloudflare, and when.
    sites_kept: RefCell<Option<(i64, yaklet_protocol::api::Sites)>>,
    /// Cloudflare's being asked for them just now.
    sites_fetching: Cell<bool>,
    /// Counts changes to the vault, so a list read before one isn't kept.
    sites_generation: Cell<u64>,
    /// The gateway's list of models, as last read, with when and from
    /// where (see models.rs).
    models_list: RefCell<Option<(i64, String, String)>>,
    /// Its shared channels' hubs: sockets to them, and what's being sent
    /// and caught up (see connect.rs).
    hubs: connect::Hubs,
    /// Log every socket message, on a development server.
    trace: bool,
    /// A page's being changed: one at a time (see pages.rs).
    page_writing: Cell<bool>,
    /// For each person (or agent) and page, when ten seconds began in which
    /// they last set its values, and how many times in them.
    page_data_passed: RefCell<HashMap<String, (i64, u32)>>,
    /// Likewise for pages' requests with the vault's keys, and how many
    /// are under way (see pages/requests.rs).
    page_fetch_passed: RefCell<HashMap<String, (i64, u32)>>,
    page_fetching: Cell<usize>,
    page_fetching_each: RefCell<HashMap<String, usize>>,
}

impl DurableObject for Workspace {
    fn new(state: State, env: Env) -> Self {
        let sql = state.storage().sql();
        sql.exec(SCHEMA, None).expect("create workspace tables");
        for (table, column, change) in MIGRATIONS {
            let present = sql
                .exec(
                    "SELECT COUNT(*) AS n FROM pragma_table_info(?) WHERE name = ?",
                    vec![table.into(), column.into()],
                )
                .and_then(|cursor| cursor.one::<Count>())
                .is_ok_and(|row| row.n > 0);
            if !present && let Err(error) = sql.exec(change, None) {
                // Most likely there already, if the check above couldn't see.
                console_error!("updating {table}.{column}: {error}");
            }
        }
        sql.exec(
            "CREATE INDEX IF NOT EXISTS messages_by_client_id ON messages (author_id, client_id)",
            None,
        )
        .expect("index messages by client id");
        // To find whose picture an id is, as every fetch of one asks.
        sql.exec(
            "CREATE INDEX IF NOT EXISTS people_by_picture ON people (json_extract(picture, '$.id'))",
            None,
        )
        .expect("index people by picture");
        // A thread's replies, and a channel's messages that aren't replies.
        sql.exec(
            "CREATE INDEX IF NOT EXISTS messages_by_parent ON messages (parent_id, id)",
            None,
        )
        .expect("index replies by thread");
        // Whether someone had replied in a thread before a reply, for
        // counting it unread, without reading the whole thread each time.
        sql.exec(
            "CREATE INDEX IF NOT EXISTS messages_by_replier ON messages (parent_id, author_id, id)",
            None,
        )
        .expect("index replies by who wrote them");
        // A person's agents.
        sql.exec(
            "CREATE INDEX IF NOT EXISTS people_by_agent_owner ON people (agent_owner)",
            None,
        )
        .expect("index agents by owner");
        create_search_index(&sql);
        knowledge::init(&sql);
        support::init(&sql);
        workflows::init(&sql);
        schedule::init(&sql);
        migration::init(&sql);
        push::init(&sql);
        checklist::init(&sql);
        emoji::init(&sql);
        inbox::init(&sql);
        let workspace = Self {
            state,
            sql,
            trace: dev_tools(&env),
            env,
            page_writing: Cell::new(false),
            page_data_passed: RefCell::default(),
            page_fetch_passed: RefCell::default(),
            page_fetching: Cell::new(0),
            page_fetching_each: RefCell::default(),
            previewing: Cell::new(0),
            calls: RefCell::default(),
            ended_sessions: RefCell::default(),
            typing_passed: RefCell::default(),
            hosts_passed: RefCell::default(),
            app_limits: RefCell::default(),
            sites_kept: RefCell::default(),
            sites_fetching: Cell::default(),
            sites_generation: Cell::default(),
            models_list: RefCell::default(),
            hubs: connect::Hubs::default(),
        };
        if workspace.ensure_general().is_err() {
            console_error!("could not create #general");
        }
        workspace
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        match self.route(req).await {
            Ok(response) => Ok(response),
            Err(failure) => failure_response(failure),
        }
    }

    /// Set when an image is added, to delete the images nobody sent, and
    /// when a message is deleted or its links change, to delete the bytes
    /// of its images and previews.
    async fn alarm(&self) -> Result<Response> {
        if let Err(Failure(_, error)) = self.forget_unsent().await {
            console_error!("deleting unsent images: {error}");
        }
        if let Err(Failure(_, error)) = self.email_missed().await {
            console_error!("emailing about missed messages: {error}");
        }
        if let Err(Failure(_, error)) = self.wake_for_emails().await {
            console_error!("setting the alarm for emails: {error}");
        }
        if let Err(Failure(_, error)) = self.deliver().await {
            console_error!("scheduled delivery: {error}");
            self.wake_by(now_ms() + 60000)
                .await
                .map_err(|e| Error::RustError(e.1))?;
        }
        if let Err(Failure(_, err)) = self.push_due().await {
            console_error!("Push failed: {err}");
            let _ = self.wake_by(now_ms() + 60_000).await;
        }
        // Last, as what's above may set the alarm for later.
        if let Err(Failure(_, error)) = self.connect_alarm().await {
            console_error!("trying the Connect hubs again: {error}");
        }
        Response::empty()
    }

    async fn websocket_message(&self, ws: WebSocket, msg: WebSocketIncomingMessage) -> Result<()> {
        let WebSocketIncomingMessage::String(text) = msg else {
            return Ok(());
        };
        let Some(sender) = ws.deserialize_attachment::<Identity>()? else {
            return Ok(());
        };
        // A session that's run out since the socket opened: close it, and the
        // app finds out when reconnecting is refused.
        if sender
            .expires_at_ms
            .is_some_and(|expires| expires <= now_ms())
        {
            let _ = ws.close(Some(4001), Some("session ended"));
            return Ok(());
        }
        // Even a fully escaped agent message with 50 steps fits easily.
        // Limit the frame before parsing JSON or copying it into a trace.
        if text.len() > 512 * 1024 {
            ws.close(Some(1009), Some("message too big"))?;
            return Ok(());
        }
        if self.trace {
            console_log!("socket ⇡ from {}: {text}", sender.name);
        }
        self.keep_live();
        let mut about = None;
        let result = match serde_json::from_str(&text) {
            Ok(ClientMsg::Send {
                channel_id,
                body,
                image_ids,
                file_ids,
                client_id,
                parent_id,
                agent_id,
                work,
            }) => 'send: {
                about = client_id.clone();
                // As an agent of theirs this socket runs, or as themselves.
                // Where its owner can write, too.
                let author = match &agent_id {
                    Some(agent) => match self
                        .speaking_for(&sender, agent)
                        .and_then(|()| self.writable_channel(&channel_id, &sender.user_id))
                    {
                        Ok(_) => agent.as_str(),
                        Err(failure) => break 'send Err(failure),
                    },
                    None => sender.user_id.as_str(),
                };
                let agent = agent_id.as_ref().map(|_| {
                    let work = work.unwrap_or(Work {
                        state: yaklet_protocol::WorkState::Done,
                        steps: Vec::new(),
                        asking: None,
                        note: None,
                    });
                    (tidy_work(&work), sender.user_id.clone())
                });
                let posting = Posting {
                    channel_id: &channel_id,
                    body: &body,
                    image_ids: &image_ids,
                    file_ids: &file_ids,
                    client_id,
                    parent_id,
                    agent,
                    sent_at_ms: None,
                };
                match self.post(Some(&ws), author, posting) {
                    Ok(Some((channel, message))) => {
                        if let Err(Failure(_, error)) = self.plan_emails(&channel, &message).await {
                            console_error!("planning emails about a message: {error}");
                        }
                        self.add_previews(&channel, &message).await
                    }
                    Ok(None) => Ok(()),
                    Err(failure) => Err(failure),
                }
            }
            Ok(ClientMsg::Edit {
                channel_id,
                message_id,
                body,
            }) => match self
                .edit(&sender.user_id, &channel_id, message_id, &body)
                .await
            {
                Ok(Some((channel, message))) => self.add_previews(&channel, &message).await,
                Ok(None) => Ok(()),
                Err(failure) => Err(failure),
            },
            Ok(ClientMsg::Delete {
                channel_id,
                message_id,
            }) => self.delete(&sender.user_id, &channel_id, message_id).await,
            Ok(ClientMsg::Pin {
                channel_id,
                message_id,
                pinned,
            }) => self.pin(&sender.user_id, &channel_id, message_id, pinned),
            Ok(ClientMsg::LoadPins { channel_id }) => {
                self.send_pins(&ws, &sender.user_id, &channel_id)
            }
            Ok(ClientMsg::Save {
                channel_id,
                message_id,
                saved,
            }) => self.save(&sender.user_id, &channel_id, message_id, saved),
            Ok(ClientMsg::LoadSaved) => self.send_saved(&ws, &sender.user_id),
            Ok(ClientMsg::Mute { channel_id, muted }) => {
                self.mute(&sender.user_id, &channel_id, muted)
            }
            Ok(ClientMsg::Close { channel_id, closed }) => {
                self.close(&sender.user_id, &channel_id, closed)
            }
            Ok(ClientMsg::ChangeLabels { change, request }) => {
                self.change_labels(&ws, &sender.user_id, &change, request)
            }
            Ok(ClientMsg::Pause { until_ms }) => self.pause(&sender.user_id, until_ms).await,
            Ok(ClientMsg::Host { agent_ids }) => self.host(&ws, &sender, agent_ids),
            Ok(ClientMsg::Progress {
                channel_id,
                message_id,
                body,
                work,
            }) => {
                // So the app can tell what of an agent's was refused.
                about = Some(format!("progress:{message_id}"));
                self.progress(&sender, &channel_id, message_id, &body, &work)
            }
            Ok(ClientMsg::LoadHistory {
                channel_id,
                before,
                after,
                around,
                request,
            }) => {
                // A refusal says which request it's about.
                about = request.as_ref().map(|request| format!("request:{request}"));
                let page = match (around, after, before) {
                    (Some(id), _, _) => Page::Around(id),
                    (None, Some(id), _) => Page::After(id),
                    (None, None, Some(id)) => Page::Before(id),
                    (None, None, None) => Page::Newest,
                };
                self.send_history(&ws, &sender.user_id, &channel_id, page, request)
            }
            Ok(ClientMsg::Search {
                query,
                before,
                request,
            }) => {
                about = request.as_ref().map(|request| format!("request:{request}"));
                self.search(&ws, &sender.user_id, &query, before, request)
            }
            Ok(ClientMsg::LoadThread {
                channel_id,
                parent_id,
                request,
            }) => {
                about = request.as_ref().map(|request| format!("request:{request}"));
                self.send_thread(&ws, &sender.user_id, &channel_id, parent_id, request)
            }
            // Nobody needs to hear why typing went nowhere.
            Ok(ClientMsg::Typing {
                channel_id,
                parent_id,
            }) => {
                self.pass_on_typing(&sender.user_id, &channel_id, parent_id);
                Ok(())
            }
            Ok(ClientMsg::React {
                channel_id,
                message_id,
                emoji,
                on,
            }) => self.react(&sender.user_id, &channel_id, message_id, &emoji, on),
            // The app marks channels read in the background, so a failure
            // isn't the person's to see: the next read covers this one.
            Ok(ClientMsg::Read {
                channel_id,
                message_id,
            }) => {
                let read = self
                    .visible_channel(&channel_id, &sender.user_id)
                    .and_then(|channel| self.mark_read(&sender.user_id, &channel.id, message_id));
                if let Err(Failure(status, error)) = read
                    && status >= 500
                {
                    console_error!("marking a channel read: {error}");
                }
                Ok(())
            }
            Err(_) => Ok(()),
        };
        match result {
            Ok(()) => {}
            Err(Failure(500, _)) => {
                console_error!("handling a message from {} failed", sender.user_id);
                let _ = ws.send_with_str(
                    ServerMsg::Error {
                        client_id: about,
                        message: "Something went wrong on the server. Try again.".to_string(),
                    }
                    .to_json(),
                );
            }
            // Refused: say why, so the app can put a message back in its box.
            Err(Failure(_, message)) => {
                let _ = ws.send_with_str(
                    ServerMsg::Error {
                        client_id: about,
                        message,
                    }
                    .to_json(),
                );
            }
        }
        Ok(())
    }

    async fn websocket_close(&self, ws: WebSocket, _: usize, _: String, _: bool) -> Result<()> {
        self.left(&ws);
        Ok(())
    }

    async fn websocket_error(&self, ws: WebSocket, _: Error) -> Result<()> {
        self.left(&ws);
        Ok(())
    }
}

impl Workspace {
    async fn route(&self, mut req: Request) -> Api<Response> {
        let path = req.path();
        let segments: Vec<&str> = path.trim_matches('/').split('/').collect();

        // The directory, when someone joins the workspace, is renamed, has a
        // new role or is removed, and when it sets up the development
        // workspace.
        match segments.as_slice() {
            // An agent's model call, from the Worker, with a model token
            // this checks.
            ["internal", "models", rest @ ..] => {
                let rest: Vec<String> = rest.iter().map(|s| s.to_string()).collect();
                let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
                return self.model_call(req, &rest).await;
            }
            // An app's call and an incoming webhook, from the Worker, with
            // a token or secret this checks.
            ["internal", "api", method] => {
                let method = method.to_string();
                return self.app_call(req, &method).await;
            }
            ["internal", "workflows"] => return self.workflow_event(&mut req).await,
            ["internal", "stripe"] => return self.support_event(&mut req, false).await,
            ["internal", "tickets"] => return self.support_event(&mut req, true).await,
            ["internal", "hook", hook] => {
                let hook = hook.to_string();
                return self.hook_post(req, &hook).await;
            }
            // This object, calling itself for its shared channels' hubs.
            ["internal", "connect", what, rest @ ..] if rest.len() <= 1 => {
                let what = what.to_string();
                let share = rest.first().map(|share| share.to_string());
                return self.connect_call(req, &what, share.as_deref()).await;
            }
            ["internal", "person"] => {
                let news: PersonNews = body(&mut req).await?;
                let person = news.person;
                self.remember(
                    &person.user_id,
                    &person.name,
                    Some(person.role),
                    news.joined_at_ms,
                    Guestness::Exactly(person.guest.as_ref()),
                )?;
                self.welcome_guest(
                    &person.user_id,
                    &news.guest_channels,
                    news.guest_invited_by.as_deref(),
                )?;
                return no_content();
            }
            ["internal", "remove-person"] => {
                let removal: Removal = body(&mut req).await?;
                self.remove_person(&removal)?;
                return no_content();
            }
            ["internal", "settings"] => {
                let settings: Settings = body(&mut req).await?;
                self.change_settings(settings.members_can_invite, settings.primary_owner_id)?;
                return no_content();
            }
            ["internal", "dev-seed"] => {
                let seed: DevSeed = body(&mut req).await?;
                self.seed(seed)?;
                return no_content();
            }
            // Someone signed out: close that session's sockets.
            ["internal", "close-session"] => {
                let ended: EndedSession = body(&mut req).await?;
                self.sql.exec(
                    "DELETE FROM devices WHERE session=?",
                    vec![ended.session.as_str().into()],
                )?;
                {
                    let now = now_ms();
                    let mut sessions = self.ended_sessions.borrow_mut();
                    sessions.retain(|_, at| now - *at < ENDED_KEPT_MS);
                    sessions.insert(ended.session.clone(), now);
                }
                let sockets = self
                    .state
                    .get_websockets_with_tag(&format!("session:{}", ended.session));
                if self.trace {
                    console_log!("signed out: closing {} socket(s)", sockets.len());
                }
                let mut gone: Vec<Identity> = Vec::new();
                for socket in sockets {
                    if let Ok(Some(identity)) = socket.deserialize_attachment::<Identity>() {
                        gone.push(identity);
                    }
                    let _ = socket.close(Some(4001), Some("signed out"));
                }
                self.closed_by_us(gone);
                return no_content();
            }
            _ => {}
        }

        // Every other route comes through the Worker, which has checked who
        // is calling and that they belong to this workspace.
        let Ok(caller) = req.query::<Identity>() else {
            return fail(400, "missing caller");
        };
        self.remember(
            &caller.user_id,
            &caller.name,
            caller.role,
            caller.joined_at_ms,
            Guestness::Flag(caller.guest),
        )?;
        // Removed after the directory let this through: as if they weren't.
        if self
            .person(&caller.user_id)?
            .is_some_and(|person| person.removed)
        {
            return fail(404, "No such workspace.");
        }
        if self.guest_refused(&caller, &segments) {
            return fail(403, "Guests can’t do that here.");
        }

        match (req.method(), segments.as_slice()) {
            (Method::Get, ["ws"]) => {
                let response = self.open_socket(&req, caller)?;
                self.someone_connected();
                Ok(response)
            }
            (Method::Post, ["library"]) => self.library(&caller, body(&mut req).await?),
            (Method::Post, ["schedule"]) => self.schedule(&caller, body(&mut req).await?).await,
            (Method::Post, ["migration"]) => self.migration(&caller, body(&mut req).await?),
            (Method::Post, ["push"]) => self.push_device(&caller, body(&mut req).await?),
            (Method::Post, ["calls"]) => self.call_signals(&caller, body(&mut req).await?),
            (Method::Post, ["checklist"]) => self.checklist(&caller, body(&mut req).await?),
            (Method::Post, ["emoji"]) => self.emoji(&caller, body(&mut req).await?),
            (Method::Post, ["usage"]) => self.workspace_usage(&caller),
            (Method::Post, ["inbox"]) => self.chat_inbox(&caller, body(&mut req).await?),
            (Method::Post, ["workflows"]) => self.workflow(&caller, body(&mut req).await?).await,
            (Method::Post, ["support"]) => self.support(&caller, body(&mut req).await?).await,
            (Method::Post, ["knowledge"]) => {
                let request = body(&mut req).await?;
                self.knowledge(&caller, request)
            }
            (Method::Get, ["export"]) => self.export_start(&caller),
            (Method::Get, ["export", "channels", channel, after]) => {
                let Ok(after) = after.parse() else {
                    return fail(400, "That’s not a message id.");
                };
                self.export_page(&caller, channel, after)
            }
            // The channels you can see, as the web page lists them.
            (Method::Get, ["channels"]) => json(&self.visible_channels(&caller.user_id)?),
            (Method::Post, ["channels"]) => {
                let body: CreateChannel = body(&mut req).await?;
                self.create_channel(&caller, body)
            }
            (Method::Patch, ["channels", channel]) => {
                let body: UpdateChannel = body(&mut req).await?;
                self.update_channel(&caller, channel, body)
            }
            (Method::Post, ["channels", channel, "members"]) => {
                let body: AddToChannel = body(&mut req).await?;
                self.add_to_channel(&caller, channel, body)
            }
            // Its pages, as tabs (pages.rs).
            (Method::Get, ["channels", channel, "pages"]) => {
                json(&self.list_pages(&caller, channel)?)
            }
            (Method::Post, ["channels", channel, "pages"]) => {
                let _turn = self.page_writing().await?;
                let new = page_body(&mut req).await?;
                json(&self.create_page(&caller, channel, new).await?)
            }
            (Method::Get, ["pages", page]) => json(&self.page_for(&caller, page)?),
            (Method::Patch, ["pages", page]) => {
                let _turn = self.page_writing().await?;
                let update = page_body(&mut req).await?;
                json(&self.update_page(&caller, page, update).await?)
            }
            (Method::Delete, ["pages", page]) => {
                let _turn = self.page_writing().await?;
                self.remove_page(&caller, page).await?;
                no_content()
            }
            (Method::Get, ["pages", page, "versions"]) => json(&self.page_versions(&caller, page)?),
            (Method::Post, ["pages", page, "restore"]) => {
                let _turn = self.page_writing().await?;
                let restore = body(&mut req).await?;
                json(&self.restore_page(&caller, page, restore).await?)
            }
            (Method::Get, ["pages", page, "data"]) => json(&self.page_data(&caller, page)?),
            (Method::Put, ["pages", page, "data"]) => {
                let set = body(&mut req).await?;
                json(&self.set_page_datum(&caller, page, set)?)
            }
            (Method::Post, ["pages", page, "channel"]) => {
                let read: pages::ReadPageChannel = body(&mut req).await?;
                json(&self.page_channel(&caller, page, read)?)
            }
            (Method::Post, ["pages", page, "read"]) => {
                let read = body(&mut req).await?;
                json(&self.read_page_file(&caller, page, read).await?)
            }
            // For the Worker, to sign an address to see it by.
            (Method::Get, ["pages", page, "open"]) => {
                let (version, published) = self.may_open_page(&caller, page)?;
                json(&serde_json::json!({ "version": version, "published": published }))
            }
            (Method::Get, ["pages", page, "requests"]) => {
                json(&self.page_asks(&caller, page).await?)
            }
            (Method::Post, ["pages", page, "requests", "allow"]) => {
                let allow = body(&mut req).await?;
                json(&self.allow_page_asks(&caller, page, allow).await?)
            }
            (Method::Delete, ["pages", page, "requests", "allow"]) => {
                self.forbid_page_asks(&caller, page)?;
                no_content()
            }
            (Method::Post, ["pages", page, "fetch"]) => {
                let fetch = body(&mut req).await?;
                json(&self.page_fetch(&caller, page, fetch).await?)
            }
            (Method::Post, ["pages", page, "publish"]) => {
                let _turn = self.page_writing().await?;
                json(&serde_json::json!({ "published": self.publish_page(&caller, page).await? }))
            }
            (Method::Delete, ["pages", page, "publish"]) => {
                let _turn = self.page_writing().await?;
                self.unpublish_page(&caller, page).await?;
                no_content()
            }
            (Method::Delete, ["channels", channel, "members", member]) => {
                self.take_out_of_channel(&caller, channel, member)?;
                no_content()
            }
            // Shared with other organizations (connect.rs).
            (Method::Post, ["channels", channel, "share"]) => {
                let body: ShareChannel = body(&mut req).await?;
                json(&self.share_channel(&caller, channel, body).await?)
            }
            (Method::Get, ["shares"]) => json(&self.shares(&caller)?),
            (Method::Post, ["shares", "join"]) => {
                let body: JoinShared = body(&mut req).await?;
                json(&self.join_share(&caller, body).await?)
            }
            (Method::Post, ["shares", share, "invites"]) => {
                json(&self.new_invite(&caller, share).await?)
            }
            (Method::Delete, ["shares", share]) => {
                self.leave_share(&caller, share).await?;
                no_content()
            }
            (Method::Post, ["dms"]) => {
                let body: OpenDirect = body(&mut req).await?;
                self.open_direct(&caller, body)
            }
            (Method::Get, ["apps"]) => json(&self.apps(&caller)?),
            (Method::Post, ["apps"]) => {
                let new: NewApp = body(&mut req).await?;
                json(&self.create_app(&caller, new)?)
            }
            (Method::Patch, ["apps", app]) => {
                let update: UpdateApp = body(&mut req).await?;
                json(&self.update_app(&caller, app, update)?)
            }
            (Method::Delete, ["apps", app]) => {
                self.remove_app(&caller, app)?;
                no_content()
            }
            (Method::Post, ["apps", app, "token"]) => json(&self.new_app_token(&caller, app)?),
            (Method::Post, ["apps", app, "webhooks"]) => {
                let new: NewWebhook = body(&mut req).await?;
                json(&self.add_webhook(&caller, app, new)?)
            }
            (Method::Post, ["apps", app, "webhooks", hook, "secret"]) => {
                json(&self.new_webhook_secret(&caller, app, hook)?)
            }
            (Method::Delete, ["apps", app, "webhooks", hook]) => {
                self.remove_webhook(&caller, app, hook)?;
                no_content()
            }
            (Method::Get, ["ai"]) => json(&self.ai_settings()?),
            (Method::Put, ["ai"]) => {
                let body: SetAi = body(&mut req).await?;
                json(&self.set_ai(&caller, body)?)
            }
            (Method::Post, ["agents"]) => {
                self.agents_on()?;
                let body: NewAgent = body(&mut req).await?;
                json(&self.create_agent(&caller, body)?)
            }
            (Method::Patch, ["agents", agent]) => {
                self.agents_on()?;
                let body: UpdateAgent = body(&mut req).await?;
                json(&self.update_agent(&caller, agent, body)?)
            }
            (Method::Delete, ["agents", agent]) => {
                self.remove_agent(&caller, agent)?;
                no_content()
            }
            (Method::Get, ["vault"]) => json(&self.secrets()?),
            (Method::Get, ["models"]) => json(&self.models(&caller)?),
            (Method::Put, ["models"]) => {
                let body: SetModels = body(&mut req).await?;
                json(&self.set_models(&caller, body)?)
            }
            (Method::Post, ["models", "tokens"]) => {
                let body: NewModelToken = body(&mut req).await?;
                json(&self.model_token(&caller, body)?)
            }
            (Method::Get, ["balances"]) => json(&self.balances(&caller).await?),
            (Method::Get, ["web"]) => json(&self.web_tools(&caller)?),
            (Method::Put, ["web"]) => {
                let body: SetWebTools = body(&mut req).await?;
                json(&self.set_web_tools(&caller, body)?)
            }
            (Method::Post, ["web", "search"]) => {
                let body: WebSearch = body(&mut req).await?;
                json(&self.web_search(&caller, body).await?)
            }
            (Method::Post, ["web", "pages"]) => {
                let body: ReadPages = body(&mut req).await?;
                json(&self.read_pages(&caller, body).await?)
            }
            (Method::Get, ["sites"]) => json(&self.sites(&caller, false).await?),
            // Asks Cloudflare again now, rather than for what it said lately.
            (Method::Get, ["sites", "fresh"]) => json(&self.sites(&caller, true).await?),
            (Method::Post, ["vault", "agents", agent]) => json(&self.secrets_for(&caller, agent)?),
            (Method::Put, ["vault", name]) => {
                let body: SetSecret = body(&mut req).await?;
                json(&self.set_secret(&caller, name, body)?)
            }
            (Method::Delete, ["vault", name]) => {
                self.remove_secret(&caller, name)?;
                no_content()
            }
            (Method::Post, ["profile"]) => {
                let update: UpdateProfile = body(&mut req).await?;
                json(&self.set_bio(&caller, update)?)
            }
            (Method::Post, ["status"]) => {
                let update: SetStatus = body(&mut req).await?;
                json(&self.set_status(&caller, update)?)
            }
            // The Worker, once it has stored a picture's bytes, or to go back
            // to the default figure.
            (Method::Post, ["pictures"]) => {
                let picture: ImageInfo = body(&mut req).await?;
                json(&self.set_picture(&caller.user_id, Some(picture)).await?)
            }
            (Method::Delete, ["pictures"]) => json(&self.set_picture(&caller.user_id, None).await?),
            // An agent's, by its owner.
            (Method::Post, ["pictures", "agents", agent]) => {
                self.agents_on()?;
                let picture: ImageInfo = body(&mut req).await?;
                self.own_agent(&caller, agent)?;
                json(&self.set_picture(agent, Some(picture)).await?)
            }
            (Method::Delete, ["pictures", "agents", agent]) => {
                self.own_agent(&caller, agent)?;
                json(&self.set_picture(agent, None).await?)
            }
            // The Worker, before it hands out a picture's bytes.
            (Method::Get, ["pictures", id]) => json(&self.picture_for(id)?),
            // The Worker, once it has stored an image's bytes.
            (Method::Post, ["images"]) => {
                let new: NewImage = body(&mut req).await?;
                let image = self.add_image(&caller, new)?;
                if let Err(Failure(_, error)) = self.forget_unsent_later().await {
                    console_error!("setting the alarm for unsent images: {error}");
                }
                json(&image)
            }
            // The Worker, before it hands out an image's bytes.
            (Method::Get, ["images", id]) => json(&self.image_for(&caller, id)?),
            // The same, for any other file.
            (Method::Post, ["files"]) => {
                let new: NewFile = body(&mut req).await?;
                let file = self.add_file(&caller, new)?;
                if let Err(Failure(_, error)) = self.forget_unsent_later().await {
                    console_error!("setting the alarm for unsent files: {error}");
                }
                json(&file)
            }
            (Method::Get, ["files", id]) => json(&self.file_for(&caller, id)?),
            // The Worker, before it stores an upload's bytes.
            (Method::Post, ["uploads", "check"]) => {
                let check: UploadCheck = body(&mut req).await?;
                self.check_upload(&caller, check)?;
                no_content()
            }
            _ => fail(404, "not found"),
        }
    }

    fn open_socket(&self, req: &Request, caller: Identity) -> Api<Response> {
        if req.headers().get("Upgrade")?.as_deref() != Some("websocket") {
            return fail(426, "expected a WebSocket upgrade");
        }
        // Checked by the directory just before it was signed out.
        if caller
            .session
            .as_ref()
            .is_some_and(|session| self.ended_sessions.borrow().contains_key(session))
        {
            return fail(401, "Your session has ended. Sign in again.");
        }
        let was_online = self.connected(&caller.user_id, None);
        let pair = WebSocketPair::new()?;
        // Hibernation API: the object can be evicted from memory between
        // messages while Cloudflare keeps the sockets open. The tag and the
        // attachment both survive that.
        let session = format!("session:{}", caller.session.as_deref().unwrap_or_default());
        // A browser can't send a ping frame, so the web chat sends "ping" as
        // text to find out whether the link still works; Cloudflare answers
        // "pong" itself, without waking the object.
        if let Ok(answer) = worker_sys::WebSocketRequestResponsePair::new(PING, PONG) {
            self.state.set_websocket_auto_response(&answer);
        }
        self.state
            .accept_websocket_with_tags(&pair.server, &[&caller.user_id, &session]);
        pair.server.serialize_attachment(&caller)?;

        let channels = self.visible_channels(&caller.user_id)?;
        let left = self.left_channels(&caller.user_id)?;
        // Nothing counts as unread where nobody can say anything, nor where
        // you've left.
        let left_ids: HashSet<_> = left.iter().collect();
        let followed: Vec<&str> = channels
            .iter()
            .filter(|channel| !channel.archived && !left_ids.contains(&channel.id))
            .map(|channel| channel.id.as_str())
            .collect();
        let unread = self.unread(&caller.user_id, &followed)?;
        let saved = self.saved_ids(&caller.user_id, &channels)?;
        // A guest meets only the people in their channels.
        let people = self.people_for(&caller.user_id)?;
        let mut online = self.online();
        if self.is_guest(&caller.user_id)? {
            let seen: HashSet<&str> = people.iter().map(|p| p.user_id.as_str()).collect();
            online.retain(|id| seen.contains(id.as_str()));
        }
        let labels = self.labels_of(&caller.user_id, &channels)?;
        // Only those still to be seen: not one you've been taken out of.
        let mut closed = self.closed_channels(&caller.user_id)?;
        closed.retain(|id| channels.iter().any(|channel| channel.id == *id));
        let hello = ServerMsg::Hello {
            unread,
            channels,
            left,
            muted: self.muted_channels(&caller.user_id)?,
            closed,
            labels,
            web_tools: self.web_tool_set(),
            ai: self.ai(),
            paused_until: self.paused_until(&caller.user_id)?,
            saved,
            people,
            search: true,
            online,
            members_can_invite: self.members_can_invite()?,
            user_id: caller.user_id.clone(),
        };
        pair.server.send_with_str(hello.to_json())?;
        if !was_online {
            self.tell_presence(&caller.user_id, true);
        }
        Ok(Response::from_websocket(pair.client)?)
    }

    // --- Channels ---

    fn create_channel(&self, caller: &Identity, body: CreateChannel) -> Api<Response> {
        if caller.guest {
            return fail(403, "Guests can’t make channels.");
        }
        let name = match channel_name(&body.name) {
            Ok(name) => name,
            Err(problem) => return fail(400, problem),
        };
        let taken = self.count(
            "SELECT COUNT(*) AS n FROM channels WHERE kind != 'direct' AND name = ?",
            vec![name.clone().into()],
        )?;
        if taken > 0 {
            return fail(409, &format!("There’s already a channel called #{name}."));
        }

        let kind = if body.private {
            ChannelKind::Private
        } else {
            ChannelKind::Public
        };
        let id = random_hex(8)?;
        self.insert_channel(&id, kind, &name, None, &caller.user_id)?;
        if kind == ChannelKind::Private {
            self.add_member(&id, &caller.user_id)?;
        }

        let channel = self.channel(&id)?;
        self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        json(&channel)
    }

    fn add_to_channel(
        &self,
        caller: &Identity,
        channel_id: &str,
        body: AddToChannel,
    ) -> Api<Response> {
        let channel = self.writable_channel(channel_id, &caller.user_id)?;
        // Your own id joins a public channel you'd left.
        if channel.kind == ChannelKind::Public && body.user_id == caller.user_id {
            self.sql.exec(
                "DELETE FROM left_channels WHERE user_id = ? AND channel_id = ?",
                vec![caller.user_id.clone().into(), channel.id.clone().into()],
            )?;
            self.tell_joined(&caller.user_id, &channel.id, true);
            // Joined again, it's back in your sidebar too.
            self.reopen(&caller.user_id, &channel.id)?;
            return json(&channel);
        }
        if caller.guest {
            return fail(403, "Guests can’t add people to channels.");
        }
        if !self.is_person(&body.user_id)? {
            return fail(404, "That person isn’t in this workspace.");
        }
        // A guest, by an owner or admin, to a public channel as well.
        if self.is_guest(&body.user_id)? && channel.kind != ChannelKind::Direct {
            return json(&self.add_guest(caller, &channel, &body.user_id)?);
        }
        if channel.kind != ChannelKind::Private {
            return fail(400, "Only private channels have people to add.");
        }
        // It sees what it's added to on its owner's computer, so it's
        // theirs to add, to a channel they're in.
        if let Some(owner) = self.owner_of(&body.user_id)?
            && owner != caller.user_id
        {
            let owner = self.name_of(&owner)?.unwrap_or_default();
            return fail(
                403,
                &format!("Only {owner} can add their agent to a channel."),
            );
        }
        json(&self.add_to_private(&channel, &body.user_id)?)
    }

    /// Adds `user_id` to a private channel, if they're not in it, and tells
    /// those in it, introducing them to its guests.
    pub(super) fn add_to_private(&self, channel: &Channel, user_id: &str) -> Api<Channel> {
        if !channel.visible_to(user_id) {
            self.add_member(&channel.id, user_id)?;
            // Added back to one they'd closed before being removed: it
            // shows again.
            self.reopen(user_id, &channel.id)?;
            // Someone added to a channel starts with what was said before
            // them read, as someone joining the workspace does.
            let newest = self.count(
                "SELECT COALESCE(MAX(id), 0) AS n FROM messages WHERE channel_id = ?",
                vec![channel.id.clone().into()],
            )?;
            self.save_read(user_id, &channel.id, newest)?;
        }

        let channel = self.channel(&channel.id)?;
        self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        // The guests there meet whoever was added.
        for guest in self.guests_in(&channel)? {
            if guest != user_id {
                self.introduce(&guest, &[user_id.to_string()])?;
            }
        }
        Ok(channel)
    }

    /// Renames a channel, changes its topic, or archives it or brings it
    /// back. Anyone who can see it changes the topic; the rest is for those
    /// who may manage it.
    fn update_channel(
        &self,
        caller: &Identity,
        channel_id: &str,
        body: UpdateChannel,
    ) -> Api<Response> {
        let channel = self.visible_channel(channel_id, &caller.user_id)?;
        if channel.kind == ChannelKind::Direct {
            return fail(400, "A direct message has no name or topic.");
        }
        let managing = body.name.is_some() || body.archived.is_some();
        if managing && channel.is_general() {
            return fail(400, "#general keeps its name and can’t be archived.");
        }
        if managing && !self.may_manage(&channel, caller)? {
            return fail(
                403,
                &format!(
                    "Only whoever made #{}, or an owner or admin, can do that.",
                    channel.name
                ),
            );
        }
        // Archived, only bringing it back changes anything.
        let unarchiving = body.archived == Some(false);
        if channel.archived && !unarchiving {
            return fail(403, &format!("#{} is archived.", channel.name));
        }
        if body.archived == Some(true) && self.share_in(&channel.id)?.is_some() {
            return fail(
                409,
                "It’s shared with another organization: stop sharing it first.",
            );
        }
        // Everything is checked before anything is saved, so a change is
        // made whole or not at all.
        let name = match &body.name {
            Some(typed) => {
                let name = match channel_name(typed) {
                    Ok(name) => name,
                    Err(problem) => return fail(400, problem),
                };
                let taken = self.count(
                    "SELECT COUNT(*) AS n FROM channels
                     WHERE kind != 'direct' AND name = ? AND id != ?",
                    vec![name.clone().into(), channel.id.clone().into()],
                )?;
                if taken > 0 {
                    return fail(409, &format!("There’s already a channel called #{name}."));
                }
                Some(name)
            }
            None => None,
        };
        let topic = match &body.topic {
            Some(typed) => match tidy_topic(typed) {
                Some(topic) => Some(topic),
                None => {
                    return fail(
                        400,
                        &format!("A topic can be up to {MAX_TOPIC_CHARS} characters."),
                    );
                }
            },
            None => None,
        };
        if let Some(archived) = body.archived {
            let at: Option<i64> = archived.then(now_ms);
            self.sql.exec(
                "UPDATE channels SET archived_at_ms = ? WHERE id = ?",
                vec![at.into(), channel.id.clone().into()],
            )?;
        }
        if let Some(name) = name {
            self.sql.exec(
                "UPDATE channels SET name = ? WHERE id = ?",
                vec![name.into(), channel.id.clone().into()],
            )?;
        }
        if let Some(topic) = topic {
            self.sql.exec(
                "UPDATE channels SET topic = ? WHERE id = ?",
                vec![topic.into(), channel.id.clone().into()],
            )?;
        }
        let channel = self.channel(&channel.id)?;
        self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        json(&channel)
    }

    /// Takes `user_id` out of a channel. Your own id leaves it: a private
    /// channel stops listing you, and a public one leaves your sidebar
    /// until you join again. Whoever may manage a private channel can take
    /// others out of it. Nobody leaves #general or a direct message.
    fn take_out_of_channel(&self, caller: &Identity, channel_id: &str, user_id: &str) -> Api<()> {
        let channel = self.visible_channel(channel_id, &caller.user_id)?;
        if channel.kind == ChannelKind::Direct {
            return fail(400, "You can’t leave a direct message.");
        }
        if channel.is_general() {
            return fail(400, "Everyone stays in #general.");
        }
        let you = user_id == caller.user_id;
        // Your agent you can take out as you can leave.
        let yours = self.owner_of(user_id)?.as_deref() == Some(caller.user_id.as_str());
        match channel.kind {
            ChannelKind::Public if !you && self.is_guest(user_id)? => {
                return self.take_guest_out(caller, &channel, user_id);
            }
            ChannelKind::Public if you => {
                self.sql.exec(
                    "INSERT OR IGNORE INTO left_channels (user_id, channel_id) VALUES (?, ?)",
                    vec![user_id.into(), channel.id.clone().into()],
                )?;
                self.tell_joined(user_id, &channel.id, false);
                return Ok(());
            }
            ChannelKind::Public => {
                return fail(400, "Everyone can see a public channel.");
            }
            _ => {}
        }
        // Archived, only leaving changes anything.
        if !you && !yours && channel.archived {
            return fail(403, &format!("#{} is archived.", channel.name));
        }
        if !you && !yours && !self.may_manage(&channel, caller)? {
            return fail(
                403,
                &format!(
                    "Only whoever made #{}, or an owner or admin, can take people out of it.",
                    channel.name
                ),
            );
        }
        if !channel.visible_to(user_id) {
            return fail(404, "They aren’t in this channel.");
        }
        self.sql.exec(
            "DELETE FROM channel_members WHERE channel_id = ? AND user_id = ?",
            vec![channel.id.clone().into(), user_id.into()],
        )?;
        self.forget_saves_in(user_id, &channel.id)?;
        // Their agents go with them: an agent is only where its owner is.
        for agent in self.agents_of(user_id)? {
            if channel.member_ids.contains(&agent.user_id) {
                self.sql.exec(
                    "DELETE FROM channel_members WHERE channel_id = ? AND user_id = ?",
                    vec![channel.id.clone().into(), agent.user_id.into()],
                )?;
            }
        }
        // The others see who's left, and so do they: their apps let it go.
        let channel = self.channel(&channel.id)?;
        let frame = ServerMsg::Channel(channel.clone()).to_json();
        self.send_to_channel(&channel, &frame);
        self.send_to_person(user_id, &frame);
        Ok(())
    }

    /// Tells `user_id`'s sockets that they joined or left a public channel.
    fn tell_joined(&self, user_id: &str, channel_id: &str, joined: bool) {
        let frame = ServerMsg::Joined {
            channel_id: channel_id.to_string(),
            joined,
        }
        .to_json();
        self.send_to_person(user_id, &frame);
    }

    /// Sends `frame` to every open socket of `user_id`'s.
    fn send_to_person(&self, user_id: &str, frame: &str) {
        let sockets = self.live(self.state.get_websockets_with_tag(user_id));
        self.trace_sending(&sockets, frame);
        for (socket, _) in sockets {
            let _ = socket.send_with_str(frame);
        }
    }

    // --- Exporting ---

    /// The start of the workspace's export, for its owners: its people and
    /// its public channels, archived ones too. Private channels and direct
    /// messages stay out.
    fn export_start(&self, caller: &Identity) -> Api<Response> {
        if caller.role != Some(Role::Owner) {
            return fail(403, "Only the workspace’s owners can export it.");
        }
        let rows: Vec<ChannelRow> = self
            .sql
            .exec(
                &format!("{CHANNEL_COLUMNS} WHERE c.kind = 'public' ORDER BY c.created_at_ms"),
                None,
            )?
            .to_array()?;
        json(&ExportStart {
            workspace: self.workspace_name()?.unwrap_or_default(),
            exported_at_ms: now_ms(),
            people: self.people()?,
            channels: rows.into_iter().map(Channel::from).collect(),
        })
    }

    /// A page of a public channel's messages after `after`, oldest first,
    /// for its export: a page at a time, so a big workspace is never all
    /// in memory at once.
    fn export_page(&self, caller: &Identity, channel_id: &str, after: i64) -> Api<Response> {
        if caller.role != Some(Role::Owner) {
            return fail(403, "Only the workspace’s owners can export it.");
        }
        let channel = self.channel(channel_id)?;
        if channel.kind != ChannelKind::Public {
            return fail(404, "No such channel.");
        }
        let mut messages: Vec<Message> = self
            .sql
            .exec(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM messages
                     WHERE channel_id = ? AND id > ? ORDER BY id LIMIT ?"
                ),
                vec![
                    channel.id.clone().into(),
                    after.into(),
                    (EXPORT_PAGE as i64 + 1).into(),
                ],
            )?
            .to_array()?;
        let more = messages.len() > EXPORT_PAGE;
        messages.truncate(EXPORT_PAGE);
        self.attach_extras(&mut messages)?;
        for message in &mut messages {
            // Who sent what from where is nobody else's business.
            message.client_id = None;
        }
        json(&ExportPage { messages, more })
    }

    // --- Pins ---

    /// Pins a message to its channel, or unpins it, and tells everyone who
    /// can see the channel. Anyone who can write there can.
    fn pin(&self, user_id: &str, channel_id: &str, message_id: i64, pinned: bool) -> Api<()> {
        let channel = self.writable_channel(channel_id, user_id)?;
        let there = self.count(
            "SELECT COUNT(*) AS n FROM messages WHERE id = ? AND channel_id = ?",
            vec![message_id.into(), channel.id.clone().into()],
        )? > 0;
        if !there {
            return fail(404, "That message is gone.");
        }
        if pinned {
            let already = self.count(
                "SELECT COUNT(*) AS n FROM pins WHERE message_id = ?",
                vec![message_id.into()],
            )? > 0;
            if already {
                return Ok(());
            }
            let count = self.count(
                "SELECT COUNT(*) AS n FROM pins WHERE channel_id = ?",
                vec![channel.id.clone().into()],
            )?;
            if count >= MAX_PINS as i64 {
                return fail(
                    400,
                    &format!(
                        "A channel can have up to {MAX_PINS} pinned messages. Unpin one first."
                    ),
                );
            }
            self.sql.exec(
                "INSERT INTO pins (message_id, channel_id, pinned_by, pinned_at_ms)
                 VALUES (?, ?, ?, ?)",
                vec![
                    message_id.into(),
                    channel.id.clone().into(),
                    user_id.into(),
                    now_ms().into(),
                ],
            )?;
        } else {
            let pinned = self.count(
                "SELECT COUNT(*) AS n FROM pins WHERE message_id = ?",
                vec![message_id.into()],
            )? > 0;
            // Not pinned: nothing to tell anyone.
            if !pinned {
                return Ok(());
            }
            self.sql.exec(
                "DELETE FROM pins WHERE message_id = ?",
                vec![message_id.into()],
            )?;
        }
        let frame = ServerMsg::Pinned {
            channel_id: channel.id.clone(),
            message_id,
            pinned_by: pinned.then(|| user_id.to_string()),
        }
        .to_json();
        self.send_to_channel(&channel, &frame);
        Ok(())
    }

    /// Sends `ws` a channel's pinned messages, the most recently pinned
    /// first. Only those messages are filled in, however far apart.
    fn send_pins(&self, ws: &WebSocket, user_id: &str, channel_id: &str) -> Api<()> {
        let channel = self.visible_channel(channel_id, user_id)?;
        let mut messages: Vec<Message> = self
            .sql
            .exec(
                &format!(
                    "SELECT {JOINED_MESSAGE_COLUMNS} FROM pins p
                     JOIN messages m ON m.id = p.message_id
                     WHERE p.channel_id = ? ORDER BY p.pinned_at_ms DESC, m.id DESC"
                ),
                vec![channel.id.clone().into()],
            )?
            .to_array()?;
        self.attach_extras(&mut messages)?;
        for message in &mut messages {
            // Only its sender's own apps learn how they sent it.
            if message.author_id != user_id {
                message.client_id = None;
            }
        }
        ws.send_with_str(
            ServerMsg::Pins {
                channel_id: channel.id,
                messages,
            }
            .to_json(),
        )?;
        Ok(())
    }

    // --- Saved for later ---

    /// Saves a message for `user_id` alone, or stops saving it, and tells
    /// all their devices, even when it was already as asked, so they agree.
    /// Saving needs only to see the channel, archived or not; unsaving not
    /// even that, so nothing saved is ever stuck.
    fn save(&self, user_id: &str, channel_id: &str, message_id: i64, saved: bool) -> Api<()> {
        let frame = |channel_id: String| {
            ServerMsg::Saved {
                channel_id,
                message_id,
                saved,
            }
            .to_json()
        };
        if !saved {
            self.sql.exec(
                "DELETE FROM saved WHERE user_id = ? AND message_id = ?",
                vec![user_id.into(), message_id.into()],
            )?;
            self.send_to_person(user_id, &frame(channel_id.to_string()));
            return Ok(());
        }
        let channel = self.visible_channel(channel_id, user_id)?;
        let there = self.count(
            "SELECT COUNT(*) AS n FROM messages WHERE id = ? AND channel_id = ?",
            vec![message_id.into(), channel.id.clone().into()],
        )? > 0;
        if !there {
            return fail(404, "That message is gone.");
        }
        let already = self.count(
            "SELECT COUNT(*) AS n FROM saved WHERE user_id = ? AND message_id = ?",
            vec![user_id.into(), message_id.into()],
        )? > 0;
        if !already {
            let count = self.count(
                "SELECT COUNT(*) AS n FROM saved WHERE user_id = ?",
                vec![user_id.into()],
            )?;
            if count >= MAX_SAVED as i64 {
                return fail(
                    400,
                    &format!("You can save up to {MAX_SAVED} messages. Remove one first."),
                );
            }
            self.sql.exec(
                "INSERT INTO saved (user_id, message_id, saved_at_ms) VALUES (?, ?, ?)",
                vec![user_id.into(), message_id.into(), now_ms().into()],
            )?;
        }
        self.send_to_person(user_id, &frame(channel.id));
        Ok(())
    }

    /// Forgets what `user_id` saved in a channel they can no longer see, and
    /// tells their devices, so it neither shows nor counts towards their
    /// limit, nor comes back unseen if they're let in again.
    fn forget_saves_in(&self, user_id: &str, channel_id: &str) -> Api<()> {
        let rows: Vec<SavedRow> = self
            .sql
            .exec(
                "SELECT s.message_id, m.channel_id FROM saved s
                 JOIN messages m ON m.id = s.message_id
                 WHERE s.user_id = ? AND m.channel_id = ?",
                vec![user_id.into(), channel_id.into()],
            )?
            .to_array()?;
        for row in rows {
            self.sql.exec(
                "DELETE FROM saved WHERE user_id = ? AND message_id = ?",
                vec![user_id.into(), row.message_id.into()],
            )?;
            let frame = ServerMsg::Saved {
                channel_id: row.channel_id,
                message_id: row.message_id,
                saved: false,
            }
            .to_json();
            self.send_to_person(user_id, &frame);
        }
        Ok(())
    }

    /// The ids of the messages `user_id` has saved in the channels they can
    /// see, `visible`.
    fn saved_ids(&self, user_id: &str, visible: &[Channel]) -> Api<Vec<i64>> {
        let visible: HashSet<&str> = visible.iter().map(|channel| channel.id.as_str()).collect();
        let rows: Vec<SavedRow> = self
            .sql
            .exec(
                "SELECT s.message_id, m.channel_id FROM saved s
                 JOIN messages m ON m.id = s.message_id
                 WHERE s.user_id = ? ORDER BY s.saved_at_ms DESC",
                vec![user_id.into()],
            )?
            .to_array()?;
        Ok(rows
            .into_iter()
            .filter(|row| visible.contains(row.channel_id.as_str()))
            .map(|row| row.message_id)
            .collect())
    }

    /// Sends `ws` the messages `user_id` has saved, the most recently saved
    /// first, leaving out those in channels they can no longer see. Each
    /// comes with its images and files, all in one query, and nothing else
    /// the list doesn't show, so even 500 cost little.
    fn send_saved(&self, ws: &WebSocket, user_id: &str) -> Api<()> {
        let visible: HashSet<String> = self
            .visible_channels(user_id)?
            .into_iter()
            .map(|channel| channel.id)
            .collect();
        let mut messages: Vec<Message> = self
            .sql
            .exec(
                &format!(
                    "SELECT {JOINED_MESSAGE_COLUMNS} FROM saved s
                     JOIN messages m ON m.id = s.message_id
                     WHERE s.user_id = ? ORDER BY s.saved_at_ms DESC, m.id DESC"
                ),
                vec![user_id.into()],
            )?
            .to_array()?;
        messages.retain(|message| visible.contains(&message.channel_id));
        let rows: Vec<ImageRow> = self
            .sql
            .exec(
                &format!(
                    "SELECT {IMAGE_COLUMNS} FROM images
                     WHERE message_id IN (SELECT message_id FROM saved WHERE user_id = ?)
                     ORDER BY message_id, position"
                ),
                vec![user_id.into()],
            )?
            .to_array()?;
        attach_files(rows, &mut messages);
        for message in &mut messages {
            // Only its sender's own apps learn how they sent it.
            if message.author_id != user_id {
                message.client_id = None;
            }
        }
        ws.send_with_str(ServerMsg::SavedMessages { messages }.to_json())?;
        Ok(())
    }

    /// Who has muted a channel.
    fn muted_by(&self, channel_id: &str) -> Api<Vec<String>> {
        let rows: Vec<UserIdRow> = self
            .sql
            .exec(
                "SELECT user_id FROM muted_channels WHERE channel_id = ?",
                vec![channel_id.into()],
            )?
            .to_array()?;
        Ok(rows.into_iter().map(|row| row.user_id).collect())
    }

    /// Who has left a public channel.
    fn left_by(&self, channel_id: &str) -> Api<Vec<String>> {
        let rows: Vec<UserIdRow> = self
            .sql
            .exec(
                "SELECT user_id FROM left_channels WHERE channel_id = ?",
                vec![channel_id.into()],
            )?
            .to_array()?;
        Ok(rows.into_iter().map(|row| row.user_id).collect())
    }

    /// Mutes a channel or direct message for `user_id`, or unmutes it, and
    /// tells all their devices.
    fn mute(&self, user_id: &str, channel_id: &str, muted: bool) -> Api<()> {
        let channel = self.visible_channel(channel_id, user_id)?;
        let change = if muted {
            "INSERT OR IGNORE INTO muted_channels (user_id, channel_id) VALUES (?, ?)"
        } else {
            "DELETE FROM muted_channels WHERE user_id = ? AND channel_id = ?"
        };
        self.sql
            .exec(change, vec![user_id.into(), channel.id.clone().into()])?;
        let frame = ServerMsg::Muted {
            channel_id: channel.id,
            muted,
        }
        .to_json();
        self.send_to_person(user_id, &frame);
        Ok(())
    }

    fn muted_channels(&self, user_id: &str) -> Api<Vec<String>> {
        let rows: Vec<IdRow> = self
            .sql
            .exec(
                "SELECT channel_id AS id FROM muted_channels WHERE user_id = ?",
                vec![user_id.into()],
            )?
            .to_array()?;
        Ok(rows.into_iter().map(|row| row.id).collect())
    }

    /// Closes a channel or direct message for `user_id`, taking it out of
    /// their sidebar, or opens it again, and tells all their devices.
    fn close(&self, user_id: &str, channel_id: &str, closed: bool) -> Api<()> {
        let channel = self.visible_channel(channel_id, user_id)?;
        let change = if closed {
            "INSERT OR IGNORE INTO closed_channels (user_id, channel_id) VALUES (?, ?)"
        } else {
            "DELETE FROM closed_channels WHERE user_id = ? AND channel_id = ?"
        };
        self.sql
            .exec(change, vec![user_id.into(), channel.id.clone().into()])?;
        let frame = ServerMsg::Closed {
            channel_id: channel.id,
            closed,
        }
        .to_json();
        self.send_to_person(user_id, &frame);
        Ok(())
    }

    /// Opens a channel `user_id` had closed, if they had, telling their
    /// devices.
    fn reopen(&self, user_id: &str, channel_id: &str) -> Api<()> {
        let was_closed = self.count(
            "SELECT COUNT(*) AS n FROM closed_channels WHERE user_id = ? AND channel_id = ?",
            vec![user_id.into(), channel_id.into()],
        )? > 0;
        if was_closed {
            self.sql.exec(
                "DELETE FROM closed_channels WHERE user_id = ? AND channel_id = ?",
                vec![user_id.into(), channel_id.into()],
            )?;
            let frame = ServerMsg::Closed {
                channel_id: channel_id.to_string(),
                closed: false,
            }
            .to_json();
            self.send_to_person(user_id, &frame);
        }
        Ok(())
    }

    fn closed_channels(&self, user_id: &str) -> Api<Vec<String>> {
        let rows: Vec<IdRow> = self
            .sql
            .exec(
                "SELECT channel_id AS id FROM closed_channels WHERE user_id = ?",
                vec![user_id.into()],
            )?
            .to_array()?;
        Ok(rows.into_iter().map(|row| row.id).collect())
    }

    /// Makes `change` to `user_id`'s labels as they're kept here, and tells
    /// all their devices, with `request` so the one that asked knows its
    /// answer. Refused, the one that asked hears the labels as they were,
    /// to put back what it showed.
    fn change_labels(
        &self,
        ws: &WebSocket,
        user_id: &str,
        change: &LabelChange,
        request: Option<String>,
    ) -> Api<()> {
        let channels = self.visible_channels(user_id)?;
        let before = self.labels_of(user_id, &channels)?;
        let labels = match tidy_labels(change_labels(before.clone(), change)) {
            Ok(labels) => only_seen(labels, &channels),
            Err(problem) => {
                let _ = ws.send_with_str(
                    ServerMsg::Labels {
                        labels: before,
                        request,
                    }
                    .to_json(),
                );
                return fail(400, &problem);
            }
        };
        let stored =
            serde_json::to_string(&labels).map_err(|error| Failure(500, error.to_string()))?;
        self.sql.exec(
            "INSERT INTO sidebar_labels (user_id, labels) VALUES (?, ?)
             ON CONFLICT (user_id) DO UPDATE SET labels = excluded.labels",
            vec![user_id.into(), stored.into()],
        )?;
        let frame = ServerMsg::Labels { labels, request }.to_json();
        self.send_to_person(user_id, &frame);
        Ok(())
    }

    /// `user_id`'s labels, with only those of `channels` they can see.
    fn labels_of(&self, user_id: &str, channels: &[Channel]) -> Api<Vec<Label>> {
        #[derive(Deserialize)]
        struct LabelsRow {
            labels: String,
        }
        let row = self
            .sql
            .exec(
                "SELECT labels FROM sidebar_labels WHERE user_id = ?",
                vec![user_id.into()],
            )?
            .to_array::<LabelsRow>()?
            .pop();
        let labels: Vec<Label> = row
            .and_then(|row| serde_json::from_str(&row.labels).ok())
            .unwrap_or_default();
        Ok(only_seen(labels, channels))
    }

    /// Pauses `user_id`'s notifications until `until_ms`, at most
    /// [`MAX_PAUSE_MS`] away, or resumes them, and tells all their devices.
    /// Emails held for the end of a pause come no later than they would
    /// have without it.
    async fn pause(&self, user_id: &str, until_ms: Option<i64>) -> Api<()> {
        let now = now_ms();
        let until = until_ms
            .filter(|until| *until > now)
            .map(|until| until.min(now + MAX_PAUSE_MS));
        self.sql.exec(
            "UPDATE people SET paused_until_ms = ? WHERE user_id = ?",
            vec![until.into(), user_id.into()],
        )?;
        self.send_to_person(user_id, &ServerMsg::Paused { until_ms: until }.to_json());
        let soonest = until.unwrap_or(now) + self.email_after();
        self.sql.exec(
            "UPDATE email_due SET due_at_ms = ? WHERE user_id = ? AND due_at_ms > ?",
            vec![soonest.into(), user_id.into(), soonest.into()],
        )?;
        self.wake_for_emails().await
    }

    /// Until when `user_id`'s notifications are paused, if that's still to
    /// come.
    fn paused_until(&self, user_id: &str) -> Api<Option<i64>> {
        let until = self
            .sql
            .exec(
                "SELECT paused_until_ms AS n FROM people WHERE user_id = ?",
                vec![user_id.into()],
            )?
            .to_array::<MaybeCount>()?
            .pop()
            .and_then(|row| row.n);
        Ok(until.filter(|until| *until > now_ms()))
    }

    /// The public channels `user_id` has left.
    fn left_channels(&self, user_id: &str) -> Api<Vec<String>> {
        let rows: Vec<IdRow> = self
            .sql
            .exec(
                "SELECT channel_id AS id FROM left_channels WHERE user_id = ?",
                vec![user_id.into()],
            )?
            .to_array()?;
        Ok(rows.into_iter().map(|row| row.id).collect())
    }

    /// Opens the direct message between the caller and whoever `body`
    /// names, one or several, starting it if there isn't one: the same
    /// people always make the same one.
    fn open_direct(&self, caller: &Identity, body: OpenDirect) -> Api<Response> {
        let named =
            std::iter::once(body.user_id.as_str()).chain(body.user_ids.iter().map(String::as_str));
        let (people, key) = match direct_people(&caller.user_id, named) {
            Ok(found) => found,
            Err(problem) => return fail(400, &problem),
        };
        let mut together = people.clone();
        together.push(&caller.user_id);
        self.guests_may_meet(&caller.user_id, &together)?;
        for id in &people {
            if !self.is_person(id)? {
                return fail(404, "That person isn’t in this workspace.");
            }
            // An agent takes messages from its owner alone, one to one.
            if let Some(owner) = self.owner_of(id)? {
                let agent = self.name_of(id)?.unwrap_or_default();
                if owner != caller.user_id {
                    let owner = self.name_of(&owner)?.unwrap_or_default();
                    return fail(403, &format!("Only {owner} can message {agent} for now."));
                }
                if people.len() > 1 {
                    return fail(400, &format!("{agent} can’t be in a group message."));
                }
            }
        }
        let mut everyone = people.clone();
        everyone.push(&caller.user_id);

        let existing = self
            .sql
            .exec(
                "SELECT id FROM channels WHERE direct_key = ?",
                vec![key.clone().into()],
            )?
            .to_array::<IdRow>()?
            .pop();
        if let Some(existing) = existing {
            return json(&self.channel(&existing.id)?);
        }

        let id = random_hex(8)?;
        self.insert_channel(&id, ChannelKind::Direct, "", Some(&key), &caller.user_id)?;
        for member in &everyone {
            self.add_member(&id, member)?;
        }

        let channel = self.channel(&id)?;
        let frame = ServerMsg::Channel(channel.clone()).to_json();
        // A group reaches the others with its first message, so groups
        // nobody writes in don't fill their sidebars.
        if people.len() > 1 {
            self.send_to_person(&caller.user_id, &frame);
        } else {
            self.send_to_channel(&channel, &frame);
        }
        json(&channel)
    }

    /// Adds the development workspace's private channels, unless a channel by
    /// that name is already there.
    fn seed(&self, seed: DevSeed) -> Api<()> {
        for wanted in seed.private_channels {
            let taken = self.count(
                "SELECT COUNT(*) AS n FROM channels WHERE kind != 'direct' AND name = ?",
                vec![wanted.name.clone().into()],
            )?;
            if taken > 0 {
                continue;
            }
            let id = random_hex(8)?;
            let creator = wanted.member_ids.first().map_or("", String::as_str);
            self.insert_channel(&id, ChannelKind::Private, &wanted.name, None, creator)?;
            for user_id in &wanted.member_ids {
                self.add_member(&id, user_id)?;
            }
            let channel = self.channel(&id)?;
            self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        }
        Ok(())
    }

    /// Every workspace starts with a public #general.
    fn ensure_general(&self) -> Api<()> {
        let exists = self.count(
            "SELECT COUNT(*) AS n FROM channels WHERE kind = 'public' AND name = 'general'",
            vec![],
        )?;
        if exists == 0 {
            self.insert_channel(&random_hex(8)?, ChannelKind::Public, "general", None, "")?;
        }
        Ok(())
    }

    fn insert_channel(
        &self,
        id: &str,
        kind: ChannelKind,
        name: &str,
        direct_key: Option<&str>,
        created_by: &str,
    ) -> Api<()> {
        let kind = match kind {
            ChannelKind::Public => "public",
            ChannelKind::Private => "private",
            ChannelKind::Direct => "direct",
        };
        let direct_key = match direct_key {
            Some(key) => SqlStorageValue::from(key.to_string()),
            None => SqlStorageValue::Null,
        };
        self.sql.exec(
            "INSERT INTO channels (id, kind, name, direct_key, created_by, created_at_ms)
             VALUES (?, ?, ?, ?, ?, ?)",
            vec![
                id.into(),
                kind.into(),
                name.into(),
                direct_key,
                created_by.into(),
                now_ms().into(),
            ],
        )?;
        Ok(())
    }

    fn add_member(&self, channel_id: &str, user_id: &str) -> Api<()> {
        self.sql.exec(
            "INSERT OR IGNORE INTO channel_members (channel_id, user_id) VALUES (?, ?)",
            vec![channel_id.into(), user_id.into()],
        )?;
        Ok(())
    }

    fn channel(&self, id: &str) -> Api<Channel> {
        let row = self
            .sql
            .exec(
                &format!("{CHANNEL_COLUMNS} WHERE c.id = ?"),
                vec![id.into()],
            )?
            .to_array::<ChannelRow>()?
            .pop();
        match row {
            Some(row) => Ok(row.into()),
            None => fail(404, "No such channel."),
        }
    }

    /// The channel, if `user_id` can see it. Fails the same way for a channel
    /// that does not exist and one the user is not in.
    fn visible_channel(&self, id: &str, user_id: &str) -> Api<Channel> {
        let channel = self.channel(id)?;
        if self.sees(&channel, user_id)? {
            Ok(channel)
        } else {
            fail(404, "No such channel.")
        }
    }

    /// The channel, if `user_id` can see it and it isn't archived, as
    /// nothing can be said or changed in an archived channel.
    fn writable_channel(&self, id: &str, user_id: &str) -> Api<Channel> {
        let channel = self.visible_channel(id, user_id)?;
        if channel.archived {
            return fail(403, &format!("#{} is archived.", channel.name));
        }
        // With a guest who no longer sees everyone in it: they wouldn't
        // hear.
        if channel.kind == ChannelKind::Direct
            && let Some(guest) = self.guests()?.stranger_in(&channel)
        {
            let name = self.name_of(&guest)?.unwrap_or_default();
            return fail(
                403,
                &format!("{name} is a guest, and isn’t in a channel with everyone here."),
            );
        }
        Ok(channel)
    }

    /// Every channel `user_id` can see: public ones, and the private
    /// channels and direct messages they're in, but not someone else's
    /// group they haven't written in yet.
    fn visible_channels(&self, user_id: &str) -> Api<Vec<Channel>> {
        let guest = self.is_guest(user_id)?;
        let public = self.public_seen(user_id)?;
        let rows: Vec<ChannelRow> = self
            .sql
            .exec(
                &format!(
                    "{CHANNEL_COLUMNS}
                     WHERE {public}
                        OR (c.id IN (SELECT channel_id FROM channel_members WHERE user_id = ?1)
                            AND NOT (c.kind = 'direct' AND c.created_by != ?1
                                AND (c.direct_key IS NULL OR c.direct_key LIKE '%:%:%')
                                AND NOT EXISTS (SELECT 1 FROM messages
                                     WHERE channel_id = c.id)))
                     ORDER BY c.created_at_ms"
                ),
                vec![user_id.into()],
            )?
            .to_array()?;
        let mut channels: Vec<Channel> = rows.into_iter().map(Channel::from).collect();
        // A guest's direct messages only with people they see.
        if guest {
            let guests = self.guests()?;
            channels.retain(|channel| guests.sees(channel, user_id));
        }
        Ok(channels)
    }

    // --- Messages ---

    /// Saves and sends a message, returning it so its links can be
    /// previewed. `None` when there was nothing to send. The ids are of its
    /// images and of its other files.
    /// Posts a message by `user_id`, from `ws`, or from an app without a
    /// socket.
    fn post(
        &self,
        ws: Option<&WebSocket>,
        user_id: &str,
        posting: Posting,
    ) -> Api<Option<(Channel, Message)>> {
        let Posting {
            channel_id,
            body,
            image_ids,
            file_ids,
            client_id,
            parent_id,
            agent,
            sent_at_ms,
        } = posting;
        let channel = self.writable_channel(channel_id, user_id)?;
        if let Some(gone) = self.removed_from_direct(&channel, user_id)? {
            return fail(403, &format!("{gone} is no longer in this workspace."));
        }
        if agent.is_some() && self.share_in(&channel.id)?.is_some() {
            return fail(
                403,
                "Agents stay out of channels shared with other organizations.",
            );
        }
        let client_id = client_id.filter(|id| !id.is_empty() && id.len() <= 64);
        // Sent again by an app that never heard it arrive: answer with the
        // one already posted, to that app only, rather than posting it twice.
        if let Some(id) = &client_id {
            let mut posted: Vec<Message> = self
                .sql
                .exec(
                    &format!(
                        "SELECT {MESSAGE_COLUMNS} FROM messages
                         WHERE author_id = ? AND client_id = ? AND channel_id = ?"
                    ),
                    vec![
                        user_id.into(),
                        id.as_str().into(),
                        channel.id.clone().into(),
                    ],
                )?
                .to_array()?;
            if !posted.is_empty() {
                self.attach_extras(&mut posted)?;
                for message in posted {
                    if let Some(ws) = ws {
                        ws.send_with_str(ServerMsg::Message(message).to_json())?;
                    }
                }
                return Ok(None);
            }
        }
        // A reply goes in the thread of a message in the same channel that
        // isn't a reply itself.
        if let Some(parent_id) = parent_id {
            let parent = self.count(
                "SELECT COUNT(*) AS n FROM messages
                 WHERE id = ? AND channel_id = ? AND parent_id IS NULL",
                vec![parent_id.into(), channel.id.clone().into()],
            )?;
            if parent == 0 {
                return fail(404, "The message you’re replying to is gone.");
            }
        }
        let longest = if agent.is_some() {
            MAX_AGENT_BODY_CHARS
        } else {
            MAX_BODY_CHARS
        };
        let body: String = body.trim().chars().take(longest).collect();
        // An agent's are uploaded by its owner's app.
        let uploader = agent.as_ref().map_or(user_id, |(_, owner)| owner.as_str());
        let images = self.unsent(Kind::Image, &channel.id, uploader, image_ids)?;
        let files = self.unsent(Kind::File, &channel.id, uploader, file_ids)?;
        // An agent's starts empty as it gets to work.
        if body.is_empty() && images.is_empty() && files.is_empty() && agent.is_none() {
            return Ok(None);
        }
        let work_json = agent
            .as_ref()
            .map(|(work, _)| serde_json::to_string(work))
            .transpose()
            .map_err(|error| Failure(500, error.to_string()))?;
        let author = self
            .name_of(user_id)?
            .unwrap_or_else(|| "someone".to_string());
        let mut message: Message = self
            .sql
            .exec(
                &format!(
                    "INSERT INTO messages
                         (channel_id, author_id, author, body, sent_at_ms, client_id, parent_id,
                          agent_work)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING {MESSAGE_COLUMNS}"
                ),
                vec![
                    channel.id.clone().into(),
                    user_id.into(),
                    author.into(),
                    body.into(),
                    sent_at_ms.unwrap_or_else(now_ms).into(),
                    client_id.into(),
                    parent_id.into(),
                    work_json.into(),
                ],
            )?
            .one()?;
        message.work = agent.as_ref().map(|(work, _)| work.clone());
        for attached in [&images, &files] {
            for (position, row) in attached.iter().enumerate() {
                self.sql.exec(
                    "UPDATE images SET message_id = ?, position = ? WHERE id = ?",
                    vec![
                        message.id.into(),
                        (position as i64).into(),
                        row.id.clone().into(),
                    ],
                )?;
            }
        }
        // Files' pictures go with them.
        self.sql.exec(
            "UPDATE images SET message_id = ?
             WHERE kind = ? AND id IN (
                 SELECT preview_id FROM images WHERE message_id = ? AND kind = ?
             )",
            vec![
                message.id.into(),
                Kind::Preview.as_str().into(),
                message.id.into(),
                Kind::File.as_str().into(),
            ],
        )?;
        message.images = images.into_iter().map(ImageInfo::from).collect();
        for row in files {
            let preview_id = row.preview_id.clone();
            let mut file = FileInfo::from(row);
            if let Some(preview_id) = preview_id {
                file.preview = self.preview(&preview_id)?;
            }
            message.files.push(file);
        }
        // Found by its text and its files' names. Search is worth less than
        // the message, so failing here doesn't stop it going.
        let file_names: Vec<&str> = message
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        let indexed = self.sql.exec(
            "INSERT INTO message_search (rowid, body, files) VALUES (?, ?, ?)",
            vec![
                message.id.into(),
                message.body.clone().into(),
                file_names.join("\n").into(),
            ],
        );
        if let Err(error) = indexed {
            console_error!("adding a message to the search index: {error}");
        }
        // An agent can't call on anyone.
        if agent.is_none() {
            message.mentions =
                self.mentioned(&channel, user_id, &message.body, message.parent_id, None)?;
        }
        for mentioned in &message.mentions {
            self.sql.exec(
                "INSERT OR IGNORE INTO mentions (message_id, channel_id, user_id) VALUES (?, ?, ?)",
                vec![
                    message.id.into(),
                    channel.id.clone().into(),
                    mentioned.as_str().into(),
                ],
            )?;
        }
        if let Some(parent_id) = parent_id {
            message.thread_people = self
                .thread_people(parent_id, message.id)?
                .into_iter()
                .filter(|person| person != user_id)
                .collect();
        }
        // A group's first message brings it to the others' sidebars.
        if channel.kind == ChannelKind::Direct
            && channel.group
            && self.count(
                "SELECT COUNT(*) AS n FROM messages WHERE channel_id = ?",
                vec![channel.id.clone().into()],
            )? == 1
        {
            self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        }
        let owner = agent.as_ref().map(|(_, owner)| owner.as_str());
        // An agent's message that's written already: the sites it links to
        // remember it.
        if agent
            .as_ref()
            .is_some_and(|(work, _)| work.state != yaklet_protocol::WorkState::Working)
            && let Err(Failure(_, error)) = self.remember_site_links(&message)
        {
            console_error!("remembering an answer's links: {error}");
        }
        self.send_message(&channel, &message, owner);
        if let Some(parent_id) = parent_id {
            self.tell_replies(&channel, parent_id);
        }
        // It's out here; a hub's failure mustn't say otherwise.
        if let Err(Failure(_, error)) = self.relay_message(&channel, &message) {
            console_error!("queueing a shared message: {error}");
        }
        // They've stopped typing: if they start again, it's passed on.
        self.typing_passed.borrow_mut().remove(user_id);
        // Writing in a channel means you've read it, and it's the newest
        // message, so nothing's left unread. It has gone out, so failing
        // here mustn't tell the app it didn't. Not so a reply, which can be
        // written in a thread opened from a search, well short of the
        // channel's newest; your own replies are never unread to you anyway.
        if parent_id.is_none() && agent.is_none() {
            match self.save_read(user_id, &channel.id, message.id) {
                Ok(()) => self.tell_read(user_id, &channel.id, message.id, None),
                Err(Failure(_, error)) => console_error!("marking a channel read: {error}"),
            }
        }
        Ok(Some((channel, message)))
    }

    /// Fetches what the links in `message` point to, saves it and sends it
    /// to the channel. Runs after the message has gone out, so a slow site
    /// never holds it up.
    async fn add_previews(&self, channel: &Channel, message: &Message) -> Api<()> {
        let Some(workspace) = self.state.id().name() else {
            return Ok(());
        };
        // A burst of messages with links goes unpreviewed rather than taking
        // the object's memory.
        if self.previewing.get() >= MAX_PREVIEWING {
            return Ok(());
        }
        let bucket = self.env.bucket("FILES")?;
        self.previewing.set(self.previewing.get() + 1);
        let previews = previews_for(&bucket, &workspace, &message.body).await;
        self.previewing.set(self.previewing.get() - 1);
        if previews.is_empty() {
            return Ok(());
        }
        // Deleted while its links were fetched, edited to have others, or
        // previewed already by another fetch of the same links (edited away
        // and back): these previews are for nothing, and their pictures go.
        let now = self
            .sql
            .exec(
                "SELECT body FROM messages WHERE id = ?",
                vec![message.id.into()],
            )?
            .to_array::<BodyRow>()?
            .pop();
        let previewed = self.count(
            "SELECT COUNT(*) AS n FROM link_previews WHERE message_id = ?",
            vec![message.id.into()],
        )? > 0;
        if previewed || now.is_none_or(|now| links_of(&now.body) != links_of(&message.body)) {
            for image in previews.iter().filter_map(|preview| preview.image.as_ref()) {
                self.sql.exec(
                    "INSERT OR IGNORE INTO doomed_images (id) VALUES (?)",
                    vec![image.id.clone().into()],
                )?;
            }
            return self.clean_up_if_doomed().await;
        }
        for (position, preview) in previews.iter().enumerate() {
            let image = preview.image.as_ref();
            self.sql.exec(
                "INSERT INTO link_previews (message_id, position, url, site, title,
                     description, image_id, image_name, image_type, image_size,
                     image_width, image_height)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                vec![
                    message.id.into(),
                    (position as i64).into(),
                    preview.url.clone().into(),
                    preview.site.clone().into(),
                    preview.title.clone().into(),
                    preview.description.clone().into(),
                    image.map(|image| image.id.clone()).into(),
                    image.map(|image| image.name.clone()).into(),
                    image.map(|image| image.content_type.clone()).into(),
                    image.map(|image| image.size as i64).into(),
                    image.map(|image| i64::from(image.width)).into(),
                    image.map(|image| i64::from(image.height)).into(),
                ],
            )?;
        }
        let frame = ServerMsg::Previews {
            channel_id: channel.id.clone(),
            message_id: message.id,
            previews,
        };
        self.send_to_channel(channel, &frame.to_json());
        Ok(())
    }

    /// Sends a page of up to [`HISTORY_LIMIT`] messages: the most recent,
    /// those just before or after a message, or those around one, half
    /// either side.
    fn send_history(
        &self,
        ws: &WebSocket,
        user_id: &str,
        channel_id: &str,
        page: Page,
        request: Option<String>,
    ) -> Api<()> {
        let channel = self.visible_channel(channel_id, user_id)?;
        let mut messages = match page {
            Page::Newest => self.messages_before(&channel.id, NEWEST, HISTORY_LIMIT)?,
            Page::Before(id) => self.messages_before(&channel.id, id, HISTORY_LIMIT)?,
            Page::After(id) => self.messages_after(&channel.id, id, HISTORY_LIMIT)?,
            Page::Around(id) => {
                let mut messages =
                    self.messages_before(&channel.id, id.saturating_add(1), HISTORY_LIMIT / 2)?;
                messages.extend(self.messages_after(&channel.id, id, HISTORY_LIMIT / 2)?);
                messages
            }
        };

        let exists = |condition: &str, id: i64| -> Api<bool> {
            Ok(self.count(
                &format!(
                    "SELECT COUNT(*) AS n FROM (
                         SELECT 1 FROM messages
                         WHERE channel_id = ? AND parent_id IS NULL AND id {condition} ?
                         LIMIT 1
                     )"
                ),
                vec![channel.id.clone().into(), id.into()],
            )? > 0)
        };
        let (Some(oldest), Some(newest)) = (
            messages.first().map(|message| message.id),
            messages.last().map(|message| message.id),
        ) else {
            return self.send_page(ws, channel.id, messages, page, (false, false), request);
        };
        let more = match page {
            // A page short of full was the last.
            Page::Newest | Page::Before(_) if messages.len() < HISTORY_LIMIT as usize => false,
            _ => exists("<", oldest)?,
        };
        let newer = match page {
            Page::Newest | Page::Before(_) => false,
            Page::After(_) | Page::Around(_) => exists(">", newest)?,
        };
        self.attach_extras(&mut messages)?;
        for message in &mut messages {
            if message.author_id != user_id {
                message.client_id = None;
            }
        }
        self.send_page(ws, channel.id, messages, page, (more, newer), request)
    }

    /// Sends a page of history, saying whether there are older messages and
    /// newer ones (`more`, `newer`).
    fn send_page(
        &self,
        ws: &WebSocket,
        channel_id: String,
        messages: Vec<Message>,
        page: Page,
        (more, newer): (bool, bool),
        request: Option<String>,
    ) -> Api<()> {
        let (before, after, around) = match page {
            Page::Newest => (None, None, None),
            Page::Before(id) => (Some(id), None, None),
            Page::After(id) => (None, Some(id), None),
            Page::Around(id) => (None, None, Some(id)),
        };
        ws.send_with_str(
            ServerMsg::History {
                channel_id,
                messages,
                before,
                after,
                around,
                more,
                newer,
                request,
            }
            .to_json(),
        )?;
        Ok(())
    }

    /// Up to `limit` of a channel's messages just before `before`, oldest
    /// first.
    fn messages_before(&self, channel_id: &str, before: i64, limit: i64) -> Api<Vec<Message>> {
        let mut messages: Vec<Message> = self
            .sql
            .exec(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM messages WHERE channel_id = ?
                     AND parent_id IS NULL AND id < ? ORDER BY id DESC LIMIT ?"
                ),
                vec![channel_id.into(), before.into(), limit.into()],
            )?
            .to_array()?;
        messages.reverse();
        Ok(messages)
    }

    /// Up to `limit` of a channel's messages just after `after`, oldest
    /// first.
    fn messages_after(&self, channel_id: &str, after: i64, limit: i64) -> Api<Vec<Message>> {
        Ok(self
            .sql
            .exec(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM messages WHERE channel_id = ?
                     AND parent_id IS NULL AND id > ? ORDER BY id LIMIT ?"
                ),
                vec![channel_id.into(), after.into(), limit.into()],
            )?
            .to_array()?)
    }

    // --- Searching ---

    /// Sends a page of the messages `typed` finds, newest first, of those
    /// older than `before`: only from channels `user_id` can see.
    fn search(
        &self,
        ws: &WebSocket,
        user_id: &str,
        typed: &str,
        before: Option<i64>,
        request: Option<String>,
    ) -> Api<()> {
        let short: String = typed.chars().take(MAX_SEARCH_CHARS).collect();
        let mut query = parse_search(&short);
        query.words.truncate(MAX_SEARCH_TERMS);
        query
            .phrases
            .truncate(MAX_SEARCH_TERMS.saturating_sub(query.words.len()));
        let mut messages = if query.is_empty() {
            Vec::new()
        } else {
            self.find(user_id, &query, before.unwrap_or(NEWEST))?
        };
        let more = messages.len() > SEARCH_PAGE;
        messages.truncate(SEARCH_PAGE);
        self.attach_extras(&mut messages)?;
        for message in &mut messages {
            if message.author_id != user_id {
                message.client_id = None;
            }
        }
        ws.send_with_str(
            ServerMsg::SearchResults {
                query: typed.to_string(),
                before,
                messages,
                more,
                request,
            }
            .to_json(),
        )?;
        Ok(())
    }

    /// Up to one more than a page of the messages `query` finds before
    /// `before`, newest first, in channels `user_id` can see.
    fn find(&self, user_id: &str, query: &SearchQuery, before: i64) -> Api<Vec<Message>> {
        let mut sql = format!("SELECT {JOINED_MESSAGE_COLUMNS} FROM ");
        let mut bindings: Vec<SqlStorageValue> = Vec::new();
        match match_expression(query) {
            Some(expression) => {
                sql.push_str(
                    "message_search s JOIN messages m ON m.id = s.rowid
                     WHERE message_search MATCH ? AND ",
                );
                bindings.push(expression.into());
            }
            None => sql.push_str("messages m WHERE "),
        }
        // A guest finds only what's in their own channels.
        if self.is_guest(user_id)? {
            sql.push_str(
                "m.id < ? AND m.channel_id IN (
                     SELECT channel_id FROM guest_channels WHERE user_id = ?
                     UNION SELECT channel_id FROM channel_members WHERE user_id = ?
                 )",
            );
            bindings.push(before.into());
            bindings.push(user_id.into());
            bindings.push(user_id.into());
        } else {
            sql.push_str(
                "m.id < ? AND m.channel_id IN (
                     SELECT id FROM channels WHERE kind = 'public'
                     UNION SELECT channel_id FROM channel_members WHERE user_id = ?
                 )",
            );
            bindings.push(before.into());
            bindings.push(user_id.into());
        }
        // Compared with plain string functions, not LIKE, whose patterns a
        // Durable Object keeps to 50 bytes, less than a long name. A
        // channel's name starting with what was typed, in any case:
        if let Some(channel) = &query.channel {
            sql.push_str(
                " AND m.channel_id IN (
                     SELECT id FROM channels WHERE kind != 'direct'
                         AND lower(substr(name, 1, length(?))) = lower(?)
                 )",
            );
            bindings.push(channel.clone().into());
            bindings.push(channel.clone().into());
        }
        // and a word of someone's name starting with what was typed.
        if let Some(with) = &query.with {
            sql.push_str(
                " AND m.channel_id IN (
                     SELECT c.id FROM channels c
                     JOIN channel_members cm ON cm.channel_id = c.id
                     JOIN people p ON p.user_id = cm.user_id
                     WHERE c.kind = 'direct' AND cm.user_id != ?
                         AND instr(lower(' ' || p.name), lower(' ' || ?)) > 0
                 )",
            );
            bindings.push(user_id.into());
            bindings.push(with.clone().into());
        }
        match &query.from {
            Some(from) if from.eq_ignore_ascii_case("me") => {
                sql.push_str(" AND m.author_id = ?");
                bindings.push(user_id.into());
            }
            Some(from) => {
                sql.push_str(
                    " AND m.author_id IN (
                         SELECT user_id FROM people
                         WHERE instr(lower(' ' || name), lower(' ' || ?)) > 0
                     )",
                );
                bindings.push(from.clone().into());
            }
            None => {}
        }
        sql.push_str(" ORDER BY m.id DESC LIMIT ?");
        bindings.push((SEARCH_PAGE as i64 + 1).into());
        Ok(self.sql.exec(&sql, bindings)?.to_array()?)
    }

    /// Fills in only the messages the caller has already selected and
    /// authorized. IDs are unique across the workspace. Bind one JSON array
    /// so a sparse thread, pins or a search across channels costs one query
    /// per kind of extra, even for more than 100 IDs. Keep the original order.
    fn attach_extras(&self, messages: &mut [Message]) -> Api<()> {
        if messages.is_empty() {
            return Ok(());
        }
        let ids = serde_json::to_string(&messages.iter().map(|m| m.id).collect::<Vec<_>>())
            .map_err(|error| Failure(500, error.to_string()))?;
        let rows: Vec<ImageRow> = self
            .sql
            .exec(
                &format!(
                    "SELECT {IMAGE_COLUMNS} FROM images
                         WHERE message_id IN (SELECT value FROM json_each(?))
                         ORDER BY message_id, position"
                ),
                vec![ids.as_str().into()],
            )?
            .to_array()?;
        attach_files(rows, messages);

        // Agents' messages say how their work went.
        #[derive(Deserialize)]
        struct WorkRow {
            id: i64,
            agent_work: String,
        }
        let rows: Vec<WorkRow> = self
            .sql
            .exec(
                "SELECT id, agent_work FROM messages
                     WHERE id IN (SELECT value FROM json_each(?)) AND agent_work IS NOT NULL",
                vec![ids.as_str().into()],
            )?
            .to_array()?;
        let mut works: HashMap<i64, Work> = rows
            .into_iter()
            .filter_map(|row| Some((row.id, serde_json::from_str(&row.agent_work).ok()?)))
            .collect();
        for message in messages.iter_mut() {
            message.work = works.remove(&message.id);
        }

        let rows: Vec<PreviewRow> = self
            .sql
            .exec(
                &format!(
                    "SELECT {PREVIEW_COLUMNS} FROM link_previews p
                         JOIN messages m ON m.id = p.message_id
                         WHERE p.message_id IN (SELECT value FROM json_each(?))
                         ORDER BY p.message_id, p.position"
                ),
                vec![ids.as_str().into()],
            )?
            .to_array()?;
        let mut by_message: HashMap<i64, Vec<LinkPreview>> = HashMap::new();
        for row in rows {
            by_message
                .entry(row.message_id)
                .or_default()
                .push(row.into());
        }
        for message in messages.iter_mut() {
            message.previews = by_message.remove(&message.id).unwrap_or_default();
        }

        let rows: Vec<ReactionRow> = self
            .sql
            .exec(
                "SELECT message_id, emoji, user_id FROM reactions
                     WHERE message_id IN (SELECT value FROM json_each(?))
                     ORDER BY reacted_at_ms",
                vec![ids.as_str().into()],
            )?
            .to_array()?;
        let mut by_message = group_reactions(rows);
        for message in messages.iter_mut() {
            message.reactions = by_message.remove(&message.id).unwrap_or_default();
        }

        #[derive(Deserialize)]
        struct PinRow {
            message_id: i64,
            pinned_by: String,
        }
        let pins: Vec<PinRow> = self
            .sql
            .exec(
                "SELECT message_id, pinned_by FROM pins
                     WHERE message_id IN (SELECT value FROM json_each(?))",
                vec![ids.as_str().into()],
            )?
            .to_array()?;
        let mut pinned: HashMap<i64, String> = pins
            .into_iter()
            .map(|pin| (pin.message_id, pin.pinned_by))
            .collect();
        for message in messages.iter_mut() {
            message.pinned_by = pinned.remove(&message.id);
        }

        let rows: Vec<MentionRow> = self
            .sql
            .exec(
                "SELECT message_id, user_id FROM mentions
                     WHERE message_id IN (SELECT value FROM json_each(?))",
                vec![ids.as_str().into()],
            )?
            .to_array()?;
        let mut by_message: HashMap<i64, Vec<String>> = HashMap::new();
        for row in rows {
            by_message
                .entry(row.message_id)
                .or_default()
                .push(row.user_id);
        }
        for message in messages.iter_mut() {
            message.mentions = by_message.remove(&message.id).unwrap_or_default();
        }

        if messages.iter().any(|message| message.parent_id.is_none()) {
            let mut summaries = self.reply_summaries(&ids)?;
            for message in messages.iter_mut().filter(|m| m.parent_id.is_none()) {
                message.replies = summaries.remove(&message.id);
            }
        }
        Ok(())
    }

    /// Replies to the selected parents, by the indexed parent ID. Keep
    /// the channel check even though a reply must be in its parent's channel.
    fn reply_summaries(&self, ids: &str) -> Api<HashMap<i64, Replies>> {
        let counts: Vec<ReplyCountRow> = self
            .sql
            .exec(
                "SELECT parent_id, COUNT(*) AS n, MAX(id) AS newest_id,
                     MAX(sent_at_ms) AS newest_at_ms
                 FROM messages r WHERE parent_id IN (SELECT value FROM json_each(?))
                     AND channel_id = (SELECT p.channel_id FROM messages p WHERE p.id = r.parent_id)
                 GROUP BY parent_id",
                vec![ids.into()],
            )?
            .to_array()?;
        if counts.is_empty() {
            return Ok(HashMap::new());
        }
        let mut summaries: HashMap<i64, Replies> = counts
            .into_iter()
            .map(|row| {
                let replies = Replies {
                    count: row.n as u32,
                    newest_id: row.newest_id,
                    newest_at_ms: row.newest_at_ms,
                    user_ids: Vec::new(),
                };
                (row.parent_id, replies)
            })
            .collect();
        // Who replied, by their latest reply, most recent first.
        let repliers: Vec<ReplierRow> = self
            .sql
            .exec(
                "SELECT parent_id, author_id, MAX(id) AS latest
                 FROM messages r WHERE parent_id IN (SELECT value FROM json_each(?))
                     AND channel_id = (SELECT p.channel_id FROM messages p WHERE p.id = r.parent_id)
                 GROUP BY parent_id, author_id ORDER BY latest DESC",
                vec![ids.into()],
            )?
            .to_array()?;
        for row in repliers {
            if let Some(summary) = summaries.get_mut(&row.parent_id)
                && summary.user_ids.len() < MAX_REPLIERS
            {
                summary.user_ids.push(row.author_id);
            }
        }
        Ok(summaries)
    }

    /// Tells everyone who can see `channel` how many replies `parent_id`
    /// has now. It's gone out by the time this is called, so a failure is
    /// only logged.
    fn tell_replies(&self, channel: &Channel, parent_id: i64) {
        match self.reply_summaries(&format!("[{parent_id}]")) {
            Ok(mut summaries) => {
                let frame = ServerMsg::Replies {
                    channel_id: channel.id.clone(),
                    message_id: parent_id,
                    replies: summaries.remove(&parent_id),
                };
                self.send_to_channel(channel, &frame.to_json());
            }
            Err(Failure(_, error)) => console_error!("counting a thread's replies: {error}"),
        }
    }

    /// Who's in the thread of `parent_id` before `before`: whoever wrote it
    /// and whoever replied, each once.
    fn thread_people(&self, parent_id: i64, before: i64) -> Api<Vec<String>> {
        let rows: Vec<AuthorRow> = self
            .sql
            .exec(
                "SELECT author_id FROM messages WHERE id = ?
                 UNION SELECT author_id FROM messages WHERE parent_id = ? AND id < ?",
                vec![parent_id.into(), parent_id.into(), before.into()],
            )?
            .to_array()?;
        Ok(rows.into_iter().map(|row| row.author_id).collect())
    }

    /// Sends a message and its replies, oldest first, to `ws`: the newest
    /// [`MAX_THREAD_REPLIES`] of them. If it's gone, says so instead.
    fn send_thread(
        &self,
        ws: &WebSocket,
        user_id: &str,
        channel_id: &str,
        parent_id: i64,
        request: Option<String>,
    ) -> Api<()> {
        let channel = self.visible_channel(channel_id, user_id)?;
        let parent: Option<Message> = self
            .sql
            .exec(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM messages
                     WHERE id = ? AND channel_id = ? AND parent_id IS NULL"
                ),
                vec![parent_id.into(), channel.id.clone().into()],
            )?
            .to_array()?
            .pop();
        let Some(mut parent) = parent else {
            // Asked for by a tool, it's no thread there, not something
            // deleted: the app mustn't take it away.
            if request.is_some() {
                return fail(
                    404,
                    "That isn’t the first message of a thread in that channel.",
                );
            }
            let gone = ServerMsg::Deleted {
                channel_id: channel.id,
                message_id: parent_id,
            };
            ws.send_with_str(gone.to_json())?;
            return Ok(());
        };
        let mut replies: Vec<Message> = self
            .sql
            .exec(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM messages
                     WHERE parent_id = ? AND channel_id = ? ORDER BY id DESC LIMIT ?"
                ),
                vec![
                    parent_id.into(),
                    channel.id.clone().into(),
                    (MAX_THREAD_REPLIES as i64).into(),
                ],
            )?
            .to_array()?;
        replies.reverse();
        self.attach_extras(std::slice::from_mut(&mut parent))?;
        self.attach_extras(&mut replies)?;
        for message in std::iter::once(&mut parent).chain(replies.iter_mut()) {
            if message.author_id != user_id {
                message.client_id = None;
            }
        }
        ws.send_with_str(
            ServerMsg::Thread {
                channel_id: channel.id,
                parent,
                replies,
                request,
            }
            .to_json(),
        )?;
        Ok(())
    }

    /// Who `body` mentions, of the people who can see `channel`, leaving out
    /// its author. Names are matched against everyone in the workspace, so
    /// "@Ana Lopez" never mentions an Ana who is in the channel when Ana
    /// Lopez isn't. `@channel`, `@everyone` and `@here` mention those they
    /// reach (see [`Self::reached`]), but not in a direct message. An edit
    /// that keeps the same ones passes the message's mentions as `kept`:
    /// they reached those people then, whoever is online now.
    fn mentioned(
        &self,
        channel: &Channel,
        author_id: &str,
        body: &str,
        parent_id: Option<i64>,
        kept: Option<&[String]>,
    ) -> Api<Vec<String>> {
        if !body.contains('@') {
            return Ok(Vec::new());
        }
        let people = self.people()?;
        let guests = self.guests()?;
        // Nobody can mention someone removed, nor someone from another
        // workspace but in a channel shared with it.
        let elsewhere = self.external_elsewhere(&channel.id)?;
        let mut named: Vec<(&str, &str)> = people
            .iter()
            .filter(|person| !person.removed && !elsewhere.contains(&person.user_id))
            .map(|person| (person.user_id.as_str(), person.name.as_str()))
            .collect();
        // An app mentions people, but never everyone: its @here, @channel
        // and @everyone are words, as written.
        let app = people
            .iter()
            .any(|person| person.user_id == author_id && person.app.is_some());
        if !app {
            named.extend(BROADCASTS);
        }
        let ids: Vec<&str> = find_mentions(body, &named)
            .into_iter()
            .flat_map(|(_, ids)| ids)
            .collect();
        let mut mentioned: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut add = |id: &str| {
            if id != author_id && guests.sees(channel, id) && seen.insert(id.to_string()) {
                mentioned.push(id.to_string());
            }
        };
        for id in ids.iter().filter(|id| !is_broadcast(id)) {
            add(id);
        }
        let all = ids.iter().any(|id| *id == "!channel" || *id == "!everyone");
        let here = ids.contains(&"!here");
        if (all || here) && channel.kind != ChannelKind::Direct {
            let reached = match kept {
                Some(kept) => kept.to_vec(),
                None => self.reached(channel, parent_id, !all)?,
            };
            for id in &reached {
                add(id);
            }
        }
        Ok(mentioned)
    }

    /// Whether `body` has `@channel` or `@everyone`, and whether `@here`.
    fn broadcasts_in(&self, body: &str) -> Api<(bool, bool)> {
        if !body.contains('@') {
            return Ok((false, false));
        }
        let people = self.people()?;
        let mut named: Vec<(&str, &str)> = people
            .iter()
            .map(|person| (person.user_id.as_str(), person.name.as_str()))
            .collect();
        named.extend(BROADCASTS);
        let ids: Vec<&str> = find_mentions(body, &named)
            .into_iter()
            .flat_map(|(_, ids)| ids)
            .collect();
        Ok((
            ids.iter().any(|id| *id == "!channel" || *id == "!everyone"),
            ids.contains(&"!here"),
        ))
    }

    /// Who `@channel` and `@everyone` reach in `channel`, or `@here` when
    /// `online_only`: everyone who can see it, or for a reply in the thread
    /// of `parent_id`, everyone in that thread. Not those who've muted the
    /// channel nor, in a public channel, left it; for `@here`, only those
    /// with the app open.
    fn reached(
        &self,
        channel: &Channel,
        parent_id: Option<i64>,
        online_only: bool,
    ) -> Api<Vec<String>> {
        let people = self.people()?;
        let guests = self.guests()?;
        // Agents and apps aren't told of everything said to everyone, nor
        // people from other workspaces, whose own tell them.
        let removed: HashSet<&str> = people
            .iter()
            .filter(|person| {
                person.removed
                    || person.agent.is_some()
                    || person.app.is_some()
                    || person.external.is_some()
            })
            .map(|person| person.user_id.as_str())
            .collect();
        let candidates: Vec<String> = match parent_id {
            Some(parent_id) => self.thread_people(parent_id, NEWEST)?,
            None if channel.kind == ChannelKind::Public => {
                people.iter().map(|person| person.user_id.clone()).collect()
            }
            None => channel.member_ids.clone(),
        };
        let mut quiet: HashSet<String> = self.muted_by(&channel.id)?.into_iter().collect();
        if channel.kind == ChannelKind::Public {
            quiet.extend(self.left_by(&channel.id)?);
        }
        let online: HashSet<String> = if online_only {
            self.online().into_iter().collect()
        } else {
            HashSet::new()
        };
        Ok(candidates
            .into_iter()
            .filter(|id| guests.sees(channel, id) && !removed.contains(id.as_str()))
            .filter(|id| !quiet.contains(id))
            .filter(|id| !online_only || online.contains(id))
            .collect())
    }

    // --- Reading ---

    /// Notes that `user_id` has read `channel_id` up to `message_id`, and
    /// tells their sockets, so their other devices catch up. Never moves
    /// backwards, nor past the channel's newest message.
    fn mark_read(&self, user_id: &str, channel_id: &str, message_id: i64) -> Api<()> {
        let position: ReadPosition = self
            .sql
            .exec(
                "SELECT (SELECT MAX(id) FROM messages WHERE channel_id = ?) AS newest,
                     COALESCE(
                         (SELECT message_id FROM reads WHERE user_id = ? AND channel_id = ?),
                         (SELECT read_since FROM people WHERE user_id = ?)
                     ) AS read",
                vec![
                    channel_id.into(),
                    user_id.into(),
                    channel_id.into(),
                    user_id.into(),
                ],
            )?
            .one()?;
        let message_id = message_id.min(position.newest.unwrap_or(0));
        if message_id <= position.read.unwrap_or(0) {
            return Ok(());
        }
        self.save_read(user_id, channel_id, message_id)?;
        let unread = self.unread_after(user_id, channel_id, message_id)?;
        self.tell_read(user_id, channel_id, message_id, unread);
        Ok(())
    }

    /// Records how far `user_id` has read `channel_id`, unless they'd
    /// already read further.
    fn save_read(&self, user_id: &str, channel_id: &str, message_id: i64) -> Api<()> {
        self.sql.exec(
            "INSERT INTO reads (user_id, channel_id, message_id) VALUES (?, ?, ?)
             ON CONFLICT (user_id, channel_id)
                 DO UPDATE SET message_id = MAX(message_id, excluded.message_id)",
            vec![user_id.into(), channel_id.into(), message_id.into()],
        )?;
        Ok(())
    }

    /// Tells every socket of `user_id` how far they've read `channel_id`,
    /// and what's still unread after that.
    fn tell_read(&self, user_id: &str, channel_id: &str, message_id: i64, unread: Option<Unread>) {
        let frame = ServerMsg::Read {
            channel_id: channel_id.to_string(),
            message_id,
            unread,
        }
        .to_json();
        for (socket, _) in self.live(self.state.get_websockets_with_tag(user_id)) {
            let _ = socket.send_with_str(&frame);
        }
    }

    fn unread_after(&self, user_id: &str, channel_id: &str, read: i64) -> Api<Option<Unread>> {
        Ok(self.unread_counts(user_id, &[channel_id], read)?.pop())
    }

    /// One round trip to storage for the whole hello. Only look at the
    /// channels already selected for this reader. Keep the indexed, capped
    /// counts per channel even when a workspace has a long history.
    fn unread_counts(&self, user_id: &str, channels: &[&str], since: i64) -> Api<Vec<Unread>> {
        let ids =
            serde_json::to_string(channels).map_err(|error| Failure(500, error.to_string()))?;
        let limit = i64::from(MAX_UNREAD_COUNTED);
        // A reply counts only if it mentions them, or is in a thread they
        // started or had replied in by then.
        let theirs = "(m.parent_id IS NULL
            OR EXISTS (SELECT 1 FROM mentions x WHERE x.message_id = m.id AND x.user_id = ?3)
            OR EXISTS (SELECT 1 FROM thread_choices f WHERE f.owner=?3 AND f.mid=m.parent_id AND f.mode='follow')
            OR (NOT EXISTS (SELECT 1 FROM thread_choices f WHERE f.owner=?3 AND f.mid=m.parent_id AND f.mode='mute') AND
            (EXISTS (SELECT 1 FROM messages t WHERE t.id = m.parent_id AND t.author_id = ?3)
            OR EXISTS (SELECT 1 FROM messages t
                WHERE t.parent_id = m.parent_id AND t.author_id = ?3 AND t.id < m.id))))";
        let rows: Vec<UnreadRow> = self
            .sql
            .exec(
                &format!(
                    "WITH positions AS (
                         SELECT c.value AS room, COALESCE(r.message_id, ?2) AS seen
                         FROM json_each(?1) c LEFT JOIN reads r
                             ON r.user_id = ?3 AND r.channel_id = c.value
                     )
                     SELECT room AS channel_id, seen AS after,
                         (SELECT COUNT(*) FROM (
                             SELECT 1 FROM messages m
                             WHERE m.channel_id = room AND m.id > seen AND m.author_id != ?3
                                 AND {theirs}
                             LIMIT ?4
                         )) AS n,
                         (SELECT MAX(m.id) FROM messages m
                             WHERE m.channel_id = room AND m.id > seen AND m.author_id != ?3
                                 AND {theirs}) AS newest,
                         (SELECT COUNT(*) FROM (
                             SELECT 1 FROM mentions
                             WHERE user_id = ?3 AND channel_id = room AND message_id > seen LIMIT ?4
                         )) AS mentions
                     FROM positions"
                ),
                vec![ids.into(), since.into(), user_id.into(), limit.into()],
            )?
            .to_array()?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                Some(Unread {
                    channel_id: row.channel_id,
                    messages: row.n as u32,
                    mentions: row.mentions as u32,
                    newest: row.newest?,
                    after: row.after,
                })
            })
            .collect())
    }

    /// The last message `user_id` has read in `channel_id`.
    fn read_position(&self, user_id: &str, channel_id: &str) -> Api<i64> {
        let read = self
            .sql
            .exec(
                "SELECT COALESCE(
                     (SELECT message_id FROM reads WHERE user_id = ? AND channel_id = ?),
                     (SELECT read_since FROM people WHERE user_id = ?)
                 ) AS n",
                vec![user_id.into(), channel_id.into(), user_id.into()],
            )?
            .to_array::<MaybeCount>()?
            .pop()
            .and_then(|row| row.n);
        Ok(read.unwrap_or(0))
    }

    /// After `message_id` went, or changed whom it mentions, tells everyone
    /// connected who hadn't read it what they have unread in `channel` now,
    /// as a [`ServerMsg::Read`] of how far they'd read. Their apps count
    /// from the server's numbers rather than working it out themselves.
    fn recount_unread(&self, channel: &Channel, message_id: i64, author_id: &str) -> Api<()> {
        let mut people: Vec<String> = Vec::new();
        for (_, identity) in self.channel_sockets(channel) {
            if let Some(identity) = identity
                && identity.user_id != author_id
                && !people.contains(&identity.user_id)
            {
                people.push(identity.user_id);
            }
        }
        for user_id in people {
            let read = self.read_position(&user_id, &channel.id)?;
            if read < message_id {
                let unread = self.unread_after(&user_id, &channel.id, read)?;
                self.tell_read(&user_id, &channel.id, read, unread);
            }
        }
        Ok(())
    }

    /// What `user_id` hasn't read of `channels`, for their hello. Someone
    /// connecting for the first time since unread counts came in starts
    /// with everything read.
    fn unread(&self, user_id: &str, channels: &[&str]) -> Api<Vec<Unread>> {
        let since = self
            .sql
            .exec(
                "SELECT read_since AS n FROM people WHERE user_id = ?",
                vec![user_id.into()],
            )?
            .to_array::<MaybeCount>()?
            .pop()
            .and_then(|row| row.n);
        let since = match since {
            Some(since) => since,
            None => {
                let newest =
                    self.count("SELECT COALESCE(MAX(id), 0) AS n FROM messages", vec![])?;
                self.sql.exec(
                    "UPDATE people SET read_since = ? WHERE user_id = ?",
                    vec![newest.into(), user_id.into()],
                )?;
                newest
            }
        };
        self.unread_counts(user_id, channels, since)
    }

    // --- Editing and deleting ---

    /// `message_id` in `channel`, if `user_id` sent it. Fails the same way
    /// for one that's gone as for one in another channel.
    fn own_message(
        &self,
        channel: &Channel,
        message_id: i64,
        user_id: &str,
        verb: &str,
    ) -> Api<Message> {
        let message = self
            .sql
            .exec(
                &format!("SELECT {MESSAGE_COLUMNS} FROM messages WHERE id = ? AND channel_id = ?"),
                vec![message_id.into(), channel.id.clone().into()],
            )?
            .to_array::<Message>()?
            .pop();
        match message {
            None => fail(404, "That message is gone."),
            Some(message) if message.author_id != user_id => {
                fail(403, &format!("Only whoever sent a message can {verb} it."))
            }
            Some(message) => Ok(message),
        }
    }

    /// `message_id`, if it's in `channel`.
    fn message_in(&self, channel: &Channel, message_id: i64) -> Api<Message> {
        self.sql
            .exec(
                &format!("SELECT {MESSAGE_COLUMNS} FROM messages WHERE id = ? AND channel_id = ?"),
                vec![message_id.into(), channel.id.clone().into()],
            )?
            .to_array::<Message>()?
            .pop()
            .map_or_else(|| fail(404, "That message is gone."), Ok)
    }

    /// Changes the text of `user_id`'s message and tells the channel,
    /// finding its mentions again. Returns it when its links changed, so
    /// they're previewed again; their old previews go.
    async fn edit(
        &self,
        user_id: &str,
        channel_id: &str,
        message_id: i64,
        body: &str,
    ) -> Api<Option<(Channel, Message)>> {
        let channel = self.writable_channel(channel_id, user_id)?;
        let mut message = self.own_message(&channel, message_id, user_id, "edit")?;
        let body: String = body.trim().chars().take(MAX_BODY_CHARS).collect();
        if body == message.body {
            return Ok(None);
        }
        let images = self.count(
            "SELECT COUNT(*) AS n FROM images WHERE message_id = ?",
            vec![message_id.into()],
        )?;
        if body.is_empty() && images == 0 {
            return fail(400, "A message needs some text. To remove it, delete it.");
        }
        let edited_at_ms = now_ms();
        self.sql.exec(
            "UPDATE messages SET body = ?, edited_at_ms = ? WHERE id = ?",
            vec![body.clone().into(), edited_at_ms.into(), message_id.into()],
        )?;
        let indexed = self.sql.exec(
            "UPDATE message_search SET body = ? WHERE rowid = ?",
            vec![body.clone().into(), message_id.into()],
        );
        if let Err(error) = indexed {
            console_error!("changing a message in the search index: {error}");
        }
        let mut mentioned_before = self.mentions_of(message_id)?;
        // The same @channel or @here as before reached the same people, so
        // fixing a typo doesn't move it to whoever is online now.
        let broadcasts = self.broadcasts_in(&body)?;
        let kept = (broadcasts != (false, false)
            && broadcasts == self.broadcasts_in(&message.body)?)
        .then_some(mentioned_before.as_slice());
        let mut mentioned = self.mentioned(&channel, user_id, &body, message.parent_id, kept)?;
        mentioned_before.sort();
        mentioned.sort();
        let mentions_changed = mentioned != mentioned_before;
        if mentions_changed {
            self.sql.exec(
                "DELETE FROM mentions WHERE message_id = ?",
                vec![message_id.into()],
            )?;
            for user_id in &mentioned {
                self.sql.exec(
                    "INSERT OR IGNORE INTO mentions (message_id, channel_id, user_id)
                     VALUES (?, ?, ?)",
                    vec![
                        message_id.into(),
                        channel.id.clone().into(),
                        user_id.as_str().into(),
                    ],
                )?;
            }
        }
        let links_changed = links_of(&message.body) != links_of(&body);
        if links_changed {
            self.forget_previews(message_id)?;
        }
        message.body = body;
        message.edited_at_ms = Some(edited_at_ms);
        message.client_id = None;
        self.attach_extras(std::slice::from_mut(&mut message))?;
        self.send_to_channel(&channel, &ServerMsg::Edited(message.clone()).to_json());
        let shared = connect::shared_body(&message);
        if let Err(Failure(_, error)) = self.relay_change(&channel, message_id, user_id, |of| {
            Ok(What::Edit { of, body: shared })
        }) {
            console_error!("queueing a shared edit: {error}");
        }
        if mentions_changed {
            self.recount_unread(&channel, message_id, user_id)?;
        }
        if links_changed {
            if let Err(Failure(_, error)) = self.clean_up_if_doomed().await {
                console_error!("setting the alarm for old previews: {error}");
            }
            return Ok(Some((channel, message)));
        }
        Ok(None)
    }

    /// Who a message mentions.
    fn mentions_of(&self, message_id: i64) -> Api<Vec<String>> {
        Ok(self
            .sql
            .exec(
                "SELECT user_id FROM mentions WHERE message_id = ?",
                vec![message_id.into()],
            )?
            .to_array::<UserIdRow>()?
            .into_iter()
            .map(|row| row.user_id)
            .collect())
    }

    /// Deletes `user_id`'s message for everyone, or one of their agent's,
    /// with its images, previews, reactions and mentions, and its replies if
    /// it has any, and tells the channel.
    async fn delete(&self, user_id: &str, channel_id: &str, message_id: i64) -> Api<()> {
        let channel = self.writable_channel(channel_id, user_id)?;
        let message = match self.own_message(&channel, message_id, user_id, "delete") {
            Err(Failure(403, refusal)) => {
                let message = self.message_in(&channel, message_id)?;
                if self.owner_of(&message.author_id)?.as_deref() != Some(user_id) {
                    return fail(403, &refusal);
                }
                message
            }
            found => found?,
        };
        // Its replies go with it, first.
        let replies: Vec<i64> = match message.parent_id {
            Some(_) => Vec::new(),
            None => self
                .sql
                .exec(
                    "SELECT id AS n FROM messages WHERE parent_id = ? ORDER BY id",
                    vec![message_id.into()],
                )?
                .to_array::<Count>()?
                .into_iter()
                .map(|row| row.n)
                .collect(),
        };
        for reply in &replies {
            self.delete_rows(*reply)?;
        }
        self.delete_rows(message_id)?;
        for gone in replies.iter().copied().chain([message_id]) {
            let frame = ServerMsg::Deleted {
                channel_id: channel.id.clone(),
                message_id: gone,
            };
            self.send_to_channel(&channel, &frame.to_json());
        }
        // Its replies go with it there too.
        if let Err(Failure(_, error)) =
            self.relay_change(&channel, message_id, user_id, |of| Ok(What::Delete { of }))
        {
            console_error!("queueing a shared deletion: {error}");
        }
        if let Some(parent_id) = message.parent_id {
            self.tell_replies(&channel, parent_id);
        }
        // Replies by others may have been unread for whoever deletes, as
        // the thread's starter, so they're counted again too.
        let newest = replies.last().copied().unwrap_or(message_id);
        let skip = if replies.is_empty() { user_id } else { "" };
        self.recount_unread(&channel, newest, skip)?;
        if let Err(Failure(_, error)) = self.clean_up_if_doomed().await {
            console_error!("setting the alarm for a deleted message's images: {error}");
        }
        Ok(())
    }

    /// Deletes a message's rows: it, its images, previews, reactions and
    /// mentions, and its place in the search index. The bytes of its images
    /// wait in doomed_images for the alarm, as unsent images' do.
    fn delete_rows(&self, message_id: i64) -> Api<()> {
        self.sql.exec(
            "INSERT OR IGNORE INTO doomed_images (id) SELECT id FROM images WHERE message_id = ?",
            vec![message_id.into()],
        )?;
        self.sql.exec(
            "DELETE FROM images WHERE message_id = ?",
            vec![message_id.into()],
        )?;
        self.forget_previews(message_id)?;
        for table in ["reactions", "mentions", "pins", "saved", "site_links"] {
            self.sql.exec(
                &format!("DELETE FROM {table} WHERE message_id = ?"),
                vec![message_id.into()],
            )?;
        }
        self.sql
            .exec("DELETE FROM messages WHERE id = ?", vec![message_id.into()])?;
        let unindexed = self.sql.exec(
            "DELETE FROM message_search WHERE rowid = ?",
            vec![message_id.into()],
        );
        if let Err(error) = unindexed {
            console_error!("taking a message out of the search index: {error}");
        }
        Ok(())
    }

    /// Takes away a message's link previews, leaving their pictures'
    /// bytes in doomed_images for the alarm.
    fn forget_previews(&self, message_id: i64) -> Api<()> {
        self.sql.exec(
            "INSERT OR IGNORE INTO doomed_images (id)
             SELECT image_id FROM link_previews WHERE message_id = ? AND image_id IS NOT NULL",
            vec![message_id.into()],
        )?;
        self.sql.exec(
            "DELETE FROM link_previews WHERE message_id = ?",
            vec![message_id.into()],
        )?;
        Ok(())
    }

    // --- Reactions ---

    /// Adds or takes back `user_id`'s `emoji` on a message, then tells the
    /// channel its reactions now.
    fn react(
        &self,
        user_id: &str,
        channel_id: &str,
        message_id: i64,
        emoji: &str,
        on: bool,
    ) -> Api<()> {
        let channel = self.writable_channel(channel_id, user_id)?;
        if on && !is_reaction(emoji) && !self.custom_reaction(emoji)? {
            return fail(400, "A reaction is one emoji.");
        }
        let exists = self.count(
            "SELECT COUNT(*) AS n FROM messages WHERE id = ? AND channel_id = ?",
            vec![message_id.into(), channel.id.clone().into()],
        )?;
        if exists == 0 {
            return fail(404, "No such message.");
        }
        if on {
            let kinds = self.count(
                "SELECT COUNT(DISTINCT emoji) AS n FROM reactions WHERE message_id = ?",
                vec![message_id.into()],
            )?;
            let used = self.count(
                "SELECT COUNT(*) AS n FROM reactions WHERE message_id = ? AND emoji = ?",
                vec![message_id.into(), emoji.into()],
            )?;
            if used == 0 && kinds >= MAX_REACTIONS as i64 {
                return Ok(());
            }
            self.sql.exec(
                "INSERT OR IGNORE INTO reactions (message_id, emoji, user_id, reacted_at_ms)
                 VALUES (?, ?, ?, ?)",
                vec![
                    message_id.into(),
                    emoji.into(),
                    user_id.into(),
                    now_ms().into(),
                ],
            )?;
        } else {
            self.sql.exec(
                "DELETE FROM reactions WHERE message_id = ? AND emoji = ? AND user_id = ?",
                vec![message_id.into(), emoji.into(), user_id.into()],
            )?;
        }
        let rows: Vec<ReactionRow> = self
            .sql
            .exec(
                "SELECT message_id, emoji, user_id FROM reactions WHERE message_id = ?
                 ORDER BY reacted_at_ms",
                vec![message_id.into()],
            )?
            .to_array()?;
        let reactions = group_reactions(rows)
            .remove(&message_id)
            .unwrap_or_default();
        let frame = ServerMsg::Reactions {
            channel_id: channel.id.clone(),
            message_id,
            reactions,
        };
        self.send_to_channel(&channel, &frame.to_json());
        // Who, asked only for a shared channel's.
        let relayed = self.relay_change(&channel, message_id, user_id, |of| {
            let (author, emoji) = (self.author(user_id)?, emoji.to_string());
            Ok(match on {
                true => What::React { of, author, emoji },
                false => What::Unreact { of, author, emoji },
            })
        });
        if let Err(Failure(_, error)) = relayed {
            console_error!("queueing a shared reaction: {error}");
        }
        Ok(())
    }

    // --- Images ---

    /// Makes sure the alarm that deletes unsent images is set, and that the
    /// alarm will know where their bytes are.
    async fn forget_unsent_later(&self) -> Api<()> {
        self.remember_name()?;
        let storage = self.state.storage();
        if storage.get_alarm().await?.is_none() {
            storage.set_alarm(UNSENT_KEPT_MS).await?;
        }
        Ok(())
    }

    /// Sets the alarm to delete the bytes waiting in doomed_images in a
    /// moment, rather than when the next unsent image is due, if there are
    /// any.
    async fn clean_up_if_doomed(&self) -> Api<()> {
        if self.count("SELECT COUNT(*) AS n FROM doomed_images", vec![])? == 0 {
            return Ok(());
        }
        self.remember_name()?;
        self.wake_by(now_ms() + CLEAN_UP_SOON_MS).await?;
        Ok(())
    }

    // --- Emails about missed messages ---

    /// Who a new message should email about it if they haven't read it in a
    /// while: the others in a direct message, and whoever it mentions by
    /// name elsewhere. Not @channel, @everyone or @here, which would let
    /// anyone email the whole workspace, and not those who've muted it.
    async fn plan_emails(&self, channel: &Channel, message: &Message) -> Api<()> {
        let recipients: Vec<String> = match channel.kind {
            ChannelKind::Direct => channel
                .member_ids
                .iter()
                .filter(|id| **id != message.author_id)
                .cloned()
                .collect(),
            // Broadcasts reaching nobody leaves the names.
            _ => self.mentioned(
                channel,
                &message.author_id,
                &message.body,
                message.parent_id,
                Some(&[]),
            )?,
        };
        if recipients.is_empty() {
            return Ok(());
        }
        // An agent has no inbox, nor an app; an agent's owner hears from
        // their own app.
        let agents: HashSet<String> = self.agent_ids()?.into_iter().collect();
        let recipients: Vec<String> = recipients
            .into_iter()
            .filter(|id| !agents.contains(id))
            .collect();
        let muted: HashSet<String> = self.muted_by(&channel.id)?.into_iter().collect();
        let due = now_ms() + self.email_after();
        let mut planned = false;
        for user_id in recipients.iter().filter(|id| !muted.contains(*id)) {
            self.sql.exec(
                "INSERT OR IGNORE INTO email_due (user_id, message_id, due_at_ms) VALUES (?, ?, ?)",
                vec![user_id.as_str().into(), message.id.into(), due.into()],
            )?;
            planned = true;
        }
        self.queue_push(message.id).await?;
        if planned {
            self.remember_name()?;
            self.wake_for_emails().await?;
        }
        Ok(())
    }

    /// How long a direct message or mention waits before it's emailed.
    fn email_after(&self) -> i64 {
        if self.trace {
            DEV_EMAIL_AFTER_MS
        } else {
            EMAIL_AFTER_MS
        }
    }

    /// Makes sure the alarm goes off by the time the next email is due,
    /// leaving it alone if it's set for sooner.
    async fn wake_for_emails(&self) -> Api<()> {
        let next = self
            .sql
            .exec("SELECT MIN(due_at_ms) AS n FROM email_due", None)?
            .to_array::<MaybeCount>()?
            .pop()
            .and_then(|row| row.n);
        match next {
            Some(next) => self.wake_by(next).await,
            None => Ok(()),
        }
    }

    /// Makes sure the alarm goes off by `at`, leaving it alone if it's set
    /// for sooner.
    pub(super) async fn wake_by(&self, at: i64) -> Api<()> {
        self.remember_name()?;
        let storage = self.state.storage();
        let sooner = storage.get_alarm().await?.is_some_and(|set| set <= at);
        if !sooner {
            storage.set_alarm((at - now_ms()).max(1000)).await?;
        }
        Ok(())
    }

    /// Emails everyone with a direct message or mention due about it, if
    /// they still haven't read it and don't have yaklet open, listing all
    /// they haven't read, due or not. Someone with notifications paused is
    /// emailed once the pause is over; someone emailed lately, once
    /// [`EMAIL_GAP_MS`] has passed.
    async fn email_missed(&self) -> Api<()> {
        let now = now_ms();
        let due: Vec<UserIdRow> = self
            .sql
            .exec(
                "SELECT DISTINCT user_id FROM email_due WHERE due_at_ms <= ?",
                vec![now.into()],
            )?
            .to_array()?;
        let gap = if self.trace {
            DEV_EMAIL_GAP_MS
        } else {
            EMAIL_GAP_MS
        };
        for UserIdRow { user_id } in due {
            let later = |at: i64| {
                self.sql.exec(
                    "UPDATE email_due SET due_at_ms = ? WHERE user_id = ? AND due_at_ms < ?",
                    vec![at.into(), user_id.as_str().into(), at.into()],
                )
            };
            // Up to the newest message looked at: one posted while the
            // directory sends this email waits for the next.
            let forget = |upto: i64| {
                self.sql.exec(
                    "DELETE FROM email_due WHERE user_id = ? AND message_id <= ?",
                    vec![user_id.as_str().into(), upto.into()],
                )
            };
            let newest = self.count(
                "SELECT COALESCE(MAX(message_id), 0) AS n FROM email_due WHERE user_id = ?",
                vec![user_id.as_str().into()],
            )?;
            let present = self
                .person_row(&user_id)?
                .is_some_and(|person| !person.removed());
            if !present {
                forget(newest)?;
                continue;
            }
            // With yaklet open, they had a notification for what's due;
            // what isn't due yet may still be missed.
            if self.connected(&user_id, None) {
                self.sql.exec(
                    "DELETE FROM email_due WHERE user_id = ? AND due_at_ms <= ?",
                    vec![user_id.as_str().into(), now.into()],
                )?;
                continue;
            }
            if let Some(until) = self.paused_until(&user_id)? {
                later(until)?;
                continue;
            }
            let emailed = self
                .sql
                .exec(
                    "SELECT emailed_at_ms AS n FROM people WHERE user_id = ?",
                    vec![user_id.as_str().into()],
                )?
                .to_array::<MaybeCount>()?
                .pop()
                .and_then(|row| row.n);
            if let Some(emailed) = emailed.filter(|emailed| now - emailed < gap) {
                later(emailed + gap)?;
                continue;
            }
            let missed = self.missed_by(&user_id, newest)?;
            if missed.is_empty() {
                forget(newest)?;
                continue;
            }
            let more = missed.len().saturating_sub(MAX_EMAILED);
            let news = MissedNews {
                workspace: self.workspace_name()?.unwrap_or_default(),
                user_id: user_id.clone(),
                missed: missed.into_iter().take(MAX_EMAILED).collect(),
                more,
            };
            // Should the directory send it but its answer be lost, it's sent
            // again: twice is better than never.
            if self.ask_directory_to_email(&news).await {
                forget(newest)?;
                self.sql.exec(
                    "UPDATE people SET emailed_at_ms = ? WHERE user_id = ?",
                    vec![now.into(), user_id.as_str().into()],
                )?;
            } else {
                later(now + RETRY_MS)?;
            }
        }
        Ok(())
    }

    /// What's waiting to be emailed to `user_id`, up to message `upto`,
    /// that they still haven't read, oldest first: not what's gone, nor
    /// where they can no longer look, have muted, have left or is archived,
    /// nor a mention since edited out.
    fn missed_by(&self, user_id: &str, upto: i64) -> Api<Vec<Missed>> {
        #[derive(Deserialize)]
        struct DueRow {
            id: i64,
            channel_id: String,
            author_id: String,
            author: String,
            body: String,
            parent_id: Option<i64>,
        }
        let rows: Vec<DueRow> = self
            .sql
            .exec(
                "SELECT m.id, m.channel_id, m.author_id, m.author, m.body, m.parent_id
                 FROM email_due d JOIN messages m ON m.id = d.message_id
                 WHERE d.user_id = ? AND d.message_id <= ? ORDER BY m.id",
                vec![user_id.into(), upto.into()],
            )?
            .to_array()?;
        let muted: HashSet<String> = self.muted_channels(user_id)?.into_iter().collect();
        let left: HashSet<String> = self.left_channels(user_id)?.into_iter().collect();
        let mut missed = Vec::new();
        for row in rows {
            let Ok(channel) = self.visible_channel(&row.channel_id, user_id) else {
                continue;
            };
            if channel.archived
                || muted.contains(&channel.id)
                || left.contains(&channel.id)
                || self.read_position(user_id, &channel.id)? >= row.id
            {
                continue;
            }
            let still_mentioned = channel.kind == ChannelKind::Direct
                || self.count(
                    "SELECT COUNT(*) AS n FROM mentions WHERE message_id = ? AND user_id = ?",
                    vec![row.id.into(), user_id.into()],
                )? > 0;
            if !still_mentioned {
                continue;
            }
            let place = match (channel.kind, row.parent_id) {
                (ChannelKind::Direct, _) if channel.group => {
                    let mut others: Vec<String> = Vec::new();
                    for id in channel.member_ids.iter().filter(|id| *id != user_id) {
                        others.push(self.name_of(id)?.unwrap_or_else(|| "someone".to_string()));
                    }
                    others.sort_by_key(|name| name.to_lowercase());
                    format!("in a group message with {}", others.join(", "))
                }
                (ChannelKind::Direct, _) => "in a direct message".to_string(),
                (_, Some(_)) => format!("in a thread in #{}", channel.name),
                _ => format!("in #{}", channel.name),
            };
            let mut text: String = row.body.chars().take(MAX_EMAILED_CHARS).collect();
            if row.body.chars().count() > MAX_EMAILED_CHARS {
                text.push('…');
            }
            if text.is_empty() {
                text = "(a picture or file)".to_string();
            }
            missed.push(Missed {
                from: self.name_of(&row.author_id)?.unwrap_or(row.author),
                place,
                text,
                mention: channel.kind != ChannelKind::Direct,
            });
        }
        Ok(missed)
    }

    /// Hands `news` to the directory, which knows the person's address and
    /// sends the email. Whether it took it.
    async fn ask_directory_to_email(&self, news: &MissedNews) -> bool {
        let sent = async {
            let headers = Headers::new();
            headers.set("Content-Type", "application/json")?;
            let request = Request::new_with_init(
                "https://directory/internal/email-missed",
                RequestInit::new()
                    .with_method(Method::Post)
                    .with_headers(headers)
                    .with_body(Some(serde_json::to_string(news)?.into())),
            )?;
            let response = self
                .env
                .durable_object("DIRECTORY")?
                .get_by_name("directory")?
                .fetch_with_request(request)
                .await?;
            Ok::<bool, Error>((200..300).contains(&response.status_code()))
        };
        match sent.await {
            Ok(sent) => sent,
            Err(error) => {
                console_error!("asking the directory to email: {error}");
                false
            }
        }
    }

    /// Keeps the workspace's name, which an alarm isn't told, for finding
    /// its images' bytes.
    fn remember_name(&self) -> Api<()> {
        if let Some(name) = self.state.id().name() {
            self.sql.exec(
                "INSERT INTO about (key, value) VALUES ('name', ?)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                vec![name.into()],
            )?;
        }
        Ok(())
    }

    /// Deletes images added a day ago or more and never sent, bytes and
    /// all, then sets the alarm for the next to go. If deleting the bytes
    /// fails, the alarm comes back to try again.
    async fn forget_unsent(&self) -> Api<()> {
        let cutoff = now_ms() - UNSENT_KEPT_MS;
        // One step, with nothing else running between: the rows go, so none
        // can be sent, and their ids wait in doomed_images until their bytes
        // are gone too.
        self.sql.exec(
            "INSERT OR IGNORE INTO doomed_images (id)
             SELECT id FROM images WHERE message_id IS NULL AND uploaded_at_ms <= ?",
            vec![cutoff.into()],
        )?;
        self.sql.exec(
            "DELETE FROM images WHERE message_id IS NULL AND uploaded_at_ms <= ?",
            vec![cutoff.into()],
        )?;
        let doomed: Vec<IdRow> = self
            .sql
            .exec("SELECT id FROM doomed_images LIMIT 1000", None)?
            .to_array()?;
        let storage = self.state.storage();
        if !doomed.is_empty() {
            storage.set_alarm(RETRY_MS).await?;
            let Some(name) = self.workspace_name()? else {
                return fail(500, "the workspace's name isn't known yet");
            };
            let keys: Vec<String> = doomed
                .iter()
                .map(|image| format!("{name}/{}", image.id))
                .collect();
            self.env.bucket("FILES")?.delete_multiple(keys).await?;
            for image in &doomed {
                self.sql.exec(
                    "DELETE FROM doomed_images WHERE id = ?",
                    vec![image.id.clone().into()],
                )?;
            }
            if self.trace {
                console_log!("deleted {} unsent image(s)", doomed.len());
            }
        }
        let more = self.count("SELECT COUNT(*) AS n FROM doomed_images", vec![])? > 0;
        let next = self
            .sql
            .exec(
                "SELECT MIN(uploaded_at_ms) AS n FROM images WHERE message_id IS NULL",
                None,
            )?
            .to_array::<MaybeCount>()?
            .pop()
            .and_then(|row| row.n);
        if more {
            storage.set_alarm(60_000).await?;
        } else if let Some(oldest) = next {
            let due = (oldest + UNSENT_KEPT_MS - now_ms()).max(60_000);
            storage.set_alarm(due).await?;
        } else if !doomed.is_empty() {
            storage.delete_alarm().await?;
        }
        Ok(())
    }

    /// The workspace's name, which its images' keys start with. An alarm
    /// isn't told it, so it's kept in `about` as well.
    fn workspace_name(&self) -> Api<Option<String>> {
        if let Some(name) = self.state.id().name() {
            return Ok(Some(name));
        }
        Ok(self
            .sql
            .exec("SELECT value FROM about WHERE key = 'name'", None)?
            .to_array::<ValueRow>()?
            .pop()
            .map(|row| row.value))
    }

    /// Records an image the Worker stored for `caller`, if they can post in
    /// its channel.
    fn add_image(&self, caller: &Identity, new: NewImage) -> Api<ImageInfo> {
        let channel = self.writable_channel(&new.channel_id, &caller.user_id)?;
        self.check_unsent(caller, new.image.size)?;
        let mut image = new.image;
        image.name = image_name(&image.name);
        let sensible = 1..=MAX_IMAGE_SIDE;
        if !sensible.contains(&image.width) || !sensible.contains(&image.height) {
            return fail(400, "That image’s width and height don’t look right.");
        }
        self.sql.exec(
            "INSERT INTO images (id, kind, channel_id, uploader_id, name, content_type, size,
                                 width, height, uploaded_at_ms)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            vec![
                image.id.clone().into(),
                Kind::Image.as_str().into(),
                channel.id.into(),
                caller.user_id.clone().into(),
                image.name.clone().into(),
                image.content_type.clone().into(),
                (image.size as i64).into(),
                i64::from(image.width).into(),
                i64::from(image.height).into(),
                now_ms().into(),
            ],
        )?;
        Ok(image)
    }

    /// Records any other file the Worker stored for `caller`, likewise.
    fn add_file(&self, caller: &Identity, new: NewFile) -> Api<FileInfo> {
        let channel = self.writable_channel(&new.channel_id, &caller.user_id)?;
        self.check_unsent(caller, new.file.size)?;
        let mut file = new.file;
        file.name = file_name(&file.name);
        file.content_type = file_type(&file.content_type);
        // Its picture: an image this person just uploaded here and hasn't
        // sent, which from now on goes with the file instead. Any other is
        // left out, and the file goes without one.
        let preview = match &new.preview_id {
            Some(preview_id) => self
                .sql
                .exec(
                    &format!(
                        "SELECT {IMAGE_COLUMNS} FROM images
                         WHERE id = ? AND kind = ? AND channel_id = ? AND uploader_id = ?
                           AND message_id IS NULL"
                    ),
                    vec![
                        preview_id.as_str().into(),
                        Kind::Image.as_str().into(),
                        channel.id.clone().into(),
                        caller.user_id.clone().into(),
                    ],
                )?
                .to_array::<ImageRow>()?
                .pop(),
            None => None,
        };
        let preview_id = preview.as_ref().map(|preview| preview.id.clone());
        self.sql.exec(
            "INSERT INTO images (id, kind, channel_id, uploader_id, name, content_type, size,
                                 width, height, uploaded_at_ms, preview_id)
             VALUES (?, ?, ?, ?, ?, ?, ?, 0, 0, ?, ?)",
            vec![
                file.id.clone().into(),
                Kind::File.as_str().into(),
                channel.id.into(),
                caller.user_id.clone().into(),
                file.name.clone().into(),
                file.content_type.clone().into(),
                (file.size as i64).into(),
                now_ms().into(),
                preview_id.into(),
            ],
        )?;
        // Recorded after the file, so a picture never belongs to nothing.
        if let Some(preview) = preview {
            self.sql.exec(
                "UPDATE images SET kind = ? WHERE id = ?",
                vec![Kind::Preview.as_str().into(), preview.id.clone().into()],
            )?;
            file.preview = Some(preview.into());
        }
        Ok(file)
    }

    /// Whether `caller` may upload `size` bytes to a channel: asked by the
    /// Worker before it stores anything.
    fn check_upload(&self, caller: &Identity, check: UploadCheck) -> Api<()> {
        self.writable_channel(&check.channel_id, &caller.user_id)?;
        self.check_unsent(caller, check.size)
    }

    /// Refuses another upload of `size` bytes from someone who's added a
    /// great many images and files lately without sending them, or a great
    /// deal of them.
    fn check_unsent(&self, caller: &Identity, size: u64) -> Api<()> {
        let unsent: UnsentRow = self
            .sql
            .exec(
                // A file's picture doesn't count apart from its file.
                "SELECT COUNT(*) AS n, COALESCE(SUM(size), 0) AS bytes FROM images
                 WHERE uploader_id = ? AND message_id IS NULL AND uploaded_at_ms > ?
                   AND kind != 'preview'",
                vec![
                    caller.user_id.clone().into(),
                    (now_ms() - UNSENT_KEPT_MS).into(),
                ],
            )?
            .one()?;
        if unsent.n >= MAX_UNSENT_IMAGES
            || unsent.bytes.saturating_add(size as i64) > MAX_UNSENT_BYTES
        {
            return fail(
                429,
                "You’ve added a lot of images and files without sending them. Try again tomorrow.",
            );
        }
        Ok(())
    }

    /// The image, if `caller` may see it: anyone who can see its channel once
    /// it is sent, and only its uploader before then. Fails the same way for
    /// an image that does not exist, so nobody learns which ids are real.
    fn image_for(&self, caller: &Identity, id: &str) -> Api<ImageInfo> {
        match self.shared_row(caller, id)? {
            Some(row) if row.is(Kind::Image) || row.is(Kind::Preview) => Ok(row.into()),
            Some(_) => fail(404, "No such image."),
            None => self.preview_image_for(caller, id),
        }
    }

    /// A file's picture, by its id.
    fn preview(&self, id: &str) -> Api<Option<ImageInfo>> {
        Ok(self
            .sql
            .exec(
                &format!("SELECT {IMAGE_COLUMNS} FROM images WHERE id = ? AND kind = ?"),
                vec![id.into(), Kind::Preview.as_str().into()],
            )?
            .to_array::<ImageRow>()?
            .pop()
            .map(ImageInfo::from))
    }

    /// Any other file, on the same terms as an image.
    fn file_for(&self, caller: &Identity, id: &str) -> Api<FileInfo> {
        match self.shared_row(caller, id)? {
            Some(row) if row.is(Kind::File) => Ok(row.into()),
            _ => fail(404, "No such file."),
        }
    }

    /// The images table's row for `id`, if there is one; fails if `caller`
    /// mayn't see it.
    fn shared_row(&self, caller: &Identity, id: &str) -> Api<Option<ImageRow>> {
        let row = self
            .sql
            .exec(
                &format!("SELECT {IMAGE_COLUMNS} FROM images WHERE id = ?"),
                vec![id.into()],
            )?
            .to_array::<ImageRow>()?
            .pop();
        let Some(row) = row else {
            return Ok(None);
        };
        let visible = match row.message_id {
            Some(_) => self
                .visible_channel(&row.channel_id, &caller.user_id)
                .is_ok(),
            None => row.uploader_id == caller.user_id,
        };
        if visible {
            Ok(Some(row))
        } else {
            fail(404, "No such file.")
        }
    }

    /// A link preview's picture, for anyone who can see the message.
    fn preview_image_for(&self, caller: &Identity, id: &str) -> Api<ImageInfo> {
        let row = self
            .sql
            .exec(
                &format!(
                    "SELECT {PREVIEW_COLUMNS} FROM link_previews p
                     JOIN messages m ON m.id = p.message_id
                     WHERE p.image_id = ?"
                ),
                vec![id.into()],
            )?
            .to_array::<PreviewRow>()?
            .pop();
        match row {
            Some(row)
                if self
                    .visible_channel(&row.channel_id, &caller.user_id)
                    .is_ok() =>
            {
                row.image().map_or_else(|| fail(404, "No such image."), Ok)
            }
            _ => fail(404, "No such image."),
        }
    }

    /// The images, or other files, that `user_id` uploaded to `channel_id`
    /// and hasn't sent yet, in the order asked for.
    fn unsent(
        &self,
        kind: Kind,
        channel_id: &str,
        user_id: &str,
        ids: &[String],
    ) -> Api<Vec<ImageRow>> {
        let (most, things, a_thing, thing) = match kind {
            Kind::File => (MAX_FILES_PER_MESSAGE, "files", "A file", "file"),
            // Files' pictures are sent with them, never by id, and people's
            // pictures of themselves never.
            Kind::Image | Kind::Preview | Kind::Picture => {
                (MAX_IMAGES_PER_MESSAGE, "images", "An image", "image")
            }
        };
        if ids.len() > most {
            return fail(400, &format!("A message can have up to {most} {things}."));
        }
        let mut rows: Vec<ImageRow> = Vec::new();
        for id in ids {
            if rows.iter().any(|row| &row.id == id) {
                continue;
            }
            let row = self
                .sql
                .exec(
                    &format!(
                        "SELECT {IMAGE_COLUMNS} FROM images
                         WHERE id = ? AND kind = ? AND channel_id = ? AND uploader_id = ?
                           AND message_id IS NULL"
                    ),
                    vec![
                        id.as_str().into(),
                        kind.as_str().into(),
                        channel_id.into(),
                        user_id.into(),
                    ],
                )?
                .to_array::<ImageRow>()?
                .pop();
            match row {
                Some(row) => rows.push(row),
                None if self.count(
                    "SELECT COUNT(*) AS n FROM images WHERE id = ?",
                    vec![id.as_str().into()],
                )? == 0 =>
                {
                    return fail(
                        400,
                        &format!(
                            "{a_thing} was added over a day ago and is gone. Remove it and add it again."
                        ),
                    );
                }
                None => return fail(400, &format!("That {thing} can’t be sent here.")),
            }
        }
        Ok(rows)
    }

    /// The open sockets of everyone who can see `channel`, with who each
    /// is; see [`Self::live`].
    fn channel_sockets(&self, channel: &Channel) -> Vec<(WebSocket, Option<Identity>)> {
        let sockets = match channel.kind {
            ChannelKind::Public => self.state.get_websockets(),
            ChannelKind::Private | ChannelKind::Direct => channel
                .member_ids
                .iter()
                .flat_map(|user_id| self.state.get_websockets_with_tag(user_id))
                .collect(),
        };
        let live = self.live(sockets);
        if channel.kind == ChannelKind::Private {
            return live;
        }
        // Not to guests who aren't in it, or a direct message to one who
        // doesn't see everyone in it. If who they are can't be read,
        // nothing goes to any guest.
        let guests = self.guests().ok();
        live.into_iter()
            .filter(|(_, identity)| match (&guests, identity) {
                (Some(guests), Some(identity)) => guests.sees(channel, &identity.user_id),
                (None, Some(identity)) => !identity.guest,
                (_, None) => false,
            })
            .collect()
    }

    /// `sockets` with who each is, closing and leaving out those whose
    /// session has run out, which an idle app wouldn't otherwise notice.
    fn live(&self, sockets: Vec<WebSocket>) -> Vec<(WebSocket, Option<Identity>)> {
        let now = now_ms();
        let mut ended: Vec<Identity> = Vec::new();
        let live = sockets
            .into_iter()
            .filter_map(|socket| {
                // Closing already: nothing more goes to it.
                let raw: &web_sys::WebSocket = socket.as_ref();
                if raw.ready_state() != web_sys::WebSocket::OPEN {
                    return None;
                }
                let identity = socket.deserialize_attachment::<Identity>().ok().flatten();
                let expired = identity
                    .as_ref()
                    .and_then(|identity| identity.expires_at_ms)
                    .is_some_and(|expires| expires <= now);
                if expired {
                    let _ = socket.close(Some(4001), Some("session ended"));
                    ended.extend(identity);
                    return None;
                }
                Some((socket, identity))
            })
            .collect();
        // Closed, so not met again by the telling.
        self.closed_by_us(ended);
        live
    }

    /// On a development server, logs who `frame` is going to.
    fn trace_sending(&self, sockets: &[(WebSocket, Option<Identity>)], frame: &str) {
        if self.trace {
            let names: Vec<&str> = sockets
                .iter()
                .filter_map(|(_, identity)| identity.as_ref().map(|i| i.name.as_str()))
                .collect();
            console_log!("socket ⇣ to [{}]: {frame}", names.join(", "));
        }
    }

    /// Sends `frame` to every open socket of everyone who can see `channel`.
    fn send_to_channel(&self, channel: &Channel, frame: &str) {
        let sockets = self.channel_sockets(channel);
        self.trace_sending(&sockets, frame);
        for (socket, _) in sockets {
            // A socket that is mid-close fails to send; the others still should.
            let _ = socket.send_with_str(frame);
        }
    }

    /// Sends a new message to everyone who can see its channel. Only the
    /// sender's own sockets get its `client_id`, and for an agent's message
    /// its owner's: to anyone else it would show how many messages they've
    /// sent elsewhere.
    fn send_message(&self, channel: &Channel, message: &Message, owner: Option<&str>) {
        let mine = ServerMsg::Message(message.clone()).to_json();
        let theirs = ServerMsg::Message(Message {
            client_id: None,
            ..message.clone()
        })
        .to_json();
        let sockets = self.channel_sockets(channel);
        if self.trace {
            let names: Vec<&str> = sockets
                .iter()
                .filter_map(|(_, identity)| identity.as_ref().map(|i| i.name.as_str()))
                .collect();
            console_log!("socket ⇣ to [{}]: {mine}", names.join(", "));
        }
        for (socket, identity) in sockets {
            let sender = identity.is_some_and(|identity| {
                identity.user_id == message.author_id || Some(identity.user_id.as_str()) == owner
            });
            let _ = socket.send_with_str(if sender { &mine } else { &theirs });
        }
    }

    // --- Who's here, and typing ---

    /// Whether `user_id` has a socket open here, other than `leaving`.
    fn connected(&self, user_id: &str, leaving: Option<&WebSocket>) -> bool {
        self.state
            .get_websockets_with_tag(user_id)
            .iter()
            .any(|socket| {
                let socket: &web_sys::WebSocket = socket.as_ref();
                socket.ready_state() == web_sys::WebSocket::OPEN
                    && leaving.is_none_or(|leaving| socket != leaving.as_ref())
            })
    }

    /// Everyone with a socket open here, each once.
    fn online(&self) -> Vec<String> {
        let mut online: Vec<String> = Vec::new();
        for (socket, identity) in self.live(self.state.get_websockets()) {
            let socket: &web_sys::WebSocket = socket.as_ref();
            let Some(identity) = identity else {
                continue;
            };
            if socket.ready_state() != web_sys::WebSocket::OPEN {
                continue;
            }
            // Its person, and the agents it runs.
            for id in std::iter::once(identity.user_id).chain(identity.hosting) {
                if !online.contains(&id) {
                    online.push(id);
                }
            }
        }
        online
    }

    /// A socket closed: if it was its person's last, everyone hears they've
    /// gone, and likewise for each agent it ran that nothing else runs.
    fn left(&self, ws: &WebSocket) {
        let Ok(Some(identity)) = ws.deserialize_attachment::<Identity>() else {
            return;
        };
        if !self.connected(&identity.user_id, Some(ws)) {
            self.tell_presence(&identity.user_id, false);
        }
        for agent in &identity.hosting {
            if !self.hosted(&identity.user_id, agent, Some(ws)) {
                self.agent_offline(agent);
            }
        }
        self.quiet_if_alone(Some(ws));
    }

    fn tell_presence(&self, user_id: &str, online: bool) {
        let frame = ServerMsg::Presence {
            user_id: user_id.to_string(),
            online,
        }
        .to_json();
        let sockets = self.sockets_seeing(self.live(self.state.get_websockets()), user_id);
        self.trace_sending(&sockets, &frame);
        for (socket, _) in sockets {
            let _ = socket.send_with_str(&frame);
        }
    }

    /// Whoever had these sockets, closed by the server, and has no other
    /// open: everyone hears they've gone, now rather than once their app
    /// answers. So do the agents the sockets ran, unless another runs them.
    fn closed_by_us(&self, closed: Vec<Identity>) {
        let mut told: Vec<String> = Vec::new();
        for identity in closed {
            let user_id = identity.user_id;
            if !told.contains(&user_id) && !self.connected(&user_id, None) {
                self.tell_presence(&user_id, false);
                told.push(user_id.clone());
            }
            for agent in identity.hosting {
                if !told.contains(&agent) && !self.hosted(&user_id, &agent, None) {
                    self.agent_offline(&agent);
                    told.push(agent);
                }
            }
        }
        self.quiet_if_alone(None);
    }

    /// Whether an open socket of `owner_id`'s other than `leaving` runs
    /// their agent `agent_id`.
    fn hosted(&self, owner_id: &str, agent_id: &str, leaving: Option<&WebSocket>) -> bool {
        self.state
            .get_websockets_with_tag(owner_id)
            .iter()
            .any(|socket| {
                let raw: &web_sys::WebSocket = socket.as_ref();
                raw.ready_state() == web_sys::WebSocket::OPEN
                    && leaving.is_none_or(|leaving| raw != leaving.as_ref())
                    && socket
                        .deserialize_attachment::<Identity>()
                        .ok()
                        .flatten()
                        .is_some_and(|identity| identity.hosting.iter().any(|id| id == agent_id))
            })
    }

    /// Tells everyone else who can see `channel_id` that `user_id` is
    /// typing there, or in the thread of `parent_id`, a message in it: at
    /// most [`TYPING_PER_SECOND`] times a second for one person, wherever.
    fn pass_on_typing(&self, user_id: &str, channel_id: &str, parent_id: Option<i64>) {
        let Ok(channel) = self.writable_channel(channel_id, user_id) else {
            return;
        };
        if let Some(parent_id) = parent_id {
            let threaded = self.count(
                "SELECT COUNT(*) AS n FROM messages
                 WHERE id = ? AND channel_id = ? AND parent_id IS NULL",
                vec![parent_id.into(), channel.id.clone().into()],
            );
            if !threaded.is_ok_and(|n| n > 0) {
                return;
            }
        }
        let now = now_ms();
        {
            let mut passed = self.typing_passed.borrow_mut();
            passed.retain(|_, (since, _)| now - *since < 1000);
            let (_, times) = passed.entry(user_id.to_string()).or_insert((now, 0));
            if *times >= TYPING_PER_SECOND {
                return;
            }
            *times += 1;
        }
        let frame = ServerMsg::Typing {
            channel_id: channel.id.clone(),
            parent_id,
            user_id: user_id.to_string(),
        }
        .to_json();
        let others: Vec<(WebSocket, Option<Identity>)> = self
            .channel_sockets(&channel)
            .into_iter()
            .filter(|(_, identity)| identity.as_ref().is_some_and(|i| i.user_id != user_id))
            .collect();
        self.trace_sending(&others, &frame);
        for (socket, _) in others {
            let _ = socket.send_with_str(&frame);
        }
    }

    // --- People ---

    /// Records someone's current name, their role if it's known, and when
    /// they joined, if that's later than it knew, telling everyone
    /// connected if anything changed. Their profile stays as it is.
    /// Someone removed who has joined since is back, starting with
    /// everything said till now read, as anyone joining does.
    fn remember(
        &self,
        user_id: &str,
        name: &str,
        role: Option<Role>,
        joined_at_ms: Option<i64>,
        guest: Guestness,
    ) -> Api<()> {
        let known = self.person_row(user_id)?;
        let was_removed = known.as_ref().is_some_and(PersonRow::removed);
        let newer_join = joined_at_ms.is_some_and(|joined| {
            known
                .as_ref()
                .and_then(|row| row.joined_at_ms)
                .is_none_or(|before| joined > before)
        });
        let same = known.as_ref().is_some_and(|row| {
            row.name == name && role.is_none_or(|role| row.role.unwrap_or_default() == role)
        });
        if same && !newer_join {
            // Whether they're a guest, recorded before anyone's told, so
            // guests hear of them only if they'd see them.
            if self.store_guest(user_id, guest)? {
                self.tell_about(user_id)?;
            }
            return Ok(());
        }
        let role: Option<String> = role.map(|role| role.as_str().to_string());
        // Someone new has read everything said before they joined.
        self.sql.exec(
            "INSERT INTO people (user_id, name, role, joined_at_ms, read_since)
             VALUES (?1, ?2, COALESCE(?3, 'member'), ?4,
                 (SELECT COALESCE(MAX(id), 0) FROM messages))
             ON CONFLICT (user_id) DO UPDATE SET name = excluded.name,
                 role = COALESCE(?3, people.role),
                 joined_at_ms = MAX(COALESCE(people.joined_at_ms, 0), COALESCE(?4, 0))",
            vec![
                user_id.into(),
                name.into(),
                role.into(),
                joined_at_ms.into(),
            ],
        )?;
        let back = was_removed
            && !self
                .person_row(user_id)?
                .as_ref()
                .is_some_and(PersonRow::removed);
        if back {
            self.sql.exec(
                "UPDATE people SET read_since = (SELECT COALESCE(MAX(id), 0) FROM messages)
                 WHERE user_id = ?",
                vec![user_id.into()],
            )?;
            self.sql
                .exec("DELETE FROM reads WHERE user_id = ?", vec![user_id.into()])?;
        }
        self.store_guest(user_id, guest)?;
        self.tell_about(user_id)
    }

    /// The directory removed someone from the workspace. Unless they've
    /// been invited back since, which it may tell first, they're taken out
    /// of its private channels, whose others hear so, and their sockets
    /// close; their app finds out when reconnecting is refused. They stay
    /// among its people, marked removed, so what they said keeps a name.
    fn remove_person(&self, removal: &Removal) -> Api<()> {
        let user_id = removal.user_id.as_str();
        self.sql
            .exec("DELETE FROM devices WHERE owner=?", vec![user_id.into()])?;
        self.sql
            .exec("DELETE FROM deliveries WHERE owner=?", vec![user_id.into()])?;
        self.sql.exec(
            "DELETE FROM inbox_flags WHERE owner=?",
            vec![user_id.into()],
        )?;
        self.sql.exec(
            "DELETE FROM thread_reads WHERE owner=?",
            vec![user_id.into()],
        )?;
        self.sql.exec(
            "DELETE FROM thread_choices WHERE owner=?",
            vec![user_id.into()],
        )?;
        // Someone it hasn't met yet is remembered, removed, so a request
        // the directory let through just before can't bring them in.
        self.sql.exec(
            "INSERT INTO people (user_id, name, read_since)
             VALUES (?, ?, (SELECT COALESCE(MAX(id), 0) FROM messages))
             ON CONFLICT (user_id) DO NOTHING",
            vec![user_id.into(), removal.name.clone().into()],
        )?;
        self.sql.exec(
            "UPDATE people SET removed_at_ms = MAX(COALESCE(removed_at_ms, 0), ?),
                 status_emoji = NULL, status_text = NULL, status_until_ms = NULL
             WHERE user_id = ?",
            vec![removal.removed_at_ms.into(), user_id.into()],
        )?;
        if !self
            .person_row(user_id)?
            .as_ref()
            .is_some_and(PersonRow::removed)
        {
            return Ok(());
        }
        self.revoke_knowledge(user_id)?;
        // What they saved goes with them; their sockets are about to close.
        self.sql
            .exec("DELETE FROM saved WHERE user_id = ?", vec![user_id.into()])?;
        self.forget_guest_channels(user_id)?;
        let private: Vec<IdRow> = self
            .sql
            .exec(
                "SELECT c.id FROM channels c JOIN channel_members m ON m.channel_id = c.id
                 WHERE m.user_id = ? AND c.kind = 'private'",
                vec![user_id.into()],
            )?
            .to_array()?;
        for channel in &private {
            self.sql.exec(
                "DELETE FROM channel_members WHERE channel_id = ? AND user_id = ?",
                vec![channel.id.clone().into(), user_id.into()],
            )?;
            let channel = self.channel(&channel.id)?;
            self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        }
        // Out of their groups too, so that if they're invited back they
        // don't find what was said there while they were gone. A one-to-one
        // direct message keeps them, so it still says who it was with, and
        // so does a group down to them and one other: nobody can write in
        // it then anyway.
        let groups: Vec<IdRow> = self
            .sql
            .exec(
                "SELECT c.id FROM channels c JOIN channel_members m ON m.channel_id = c.id
                 WHERE m.user_id = ? AND c.kind = 'direct'
                   AND (SELECT COUNT(*) FROM channel_members n WHERE n.channel_id = c.id) > 2",
                vec![user_id.into()],
            )?
            .to_array()?;
        for group in &groups {
            self.sql.exec(
                "DELETE FROM channel_members WHERE channel_id = ? AND user_id = ?",
                vec![group.id.clone().into(), user_id.into()],
            )?;
            let channel = self.channel(&group.id)?;
            // Known now by who's left, unless they already have one, or
            // they're two: a group stays a group, apart from their own.
            let mut left: Vec<&str> = channel.member_ids.iter().map(String::as_str).collect();
            left.sort();
            let key = left.join(":");
            let taken = left.len() <= 2
                || self.count(
                    "SELECT COUNT(*) AS n FROM channels WHERE direct_key = ? AND id != ?",
                    vec![key.clone().into(), group.id.clone().into()],
                )? > 0;
            let key = if taken {
                SqlStorageValue::Null
            } else {
                SqlStorageValue::from(key)
            };
            self.sql.exec(
                "UPDATE channels SET direct_key = ? WHERE id = ?",
                vec![key, group.id.clone().into()],
            )?;
            // An empty group is only its starter's to see.
            let frame = ServerMsg::Channel(channel.clone()).to_json();
            let said = self.count(
                "SELECT COUNT(*) AS n FROM messages WHERE channel_id = ?",
                vec![group.id.clone().into()],
            )? > 0;
            if said {
                self.send_to_channel(&channel, &frame);
            } else {
                self.send_to_person(&channel.created_by, &frame);
            }
        }
        // Their agents go with them, as nobody runs them now.
        for agent in self.agents_of(user_id)? {
            self.retire_agent(&agent)?;
        }
        let sockets = self.state.get_websockets_with_tag(user_id);
        if self.trace {
            console_log!("removed: closing {} socket(s)", sockets.len());
        }
        let mut closed: Vec<Identity> = Vec::new();
        for socket in sockets {
            if let Ok(Some(identity)) = socket.deserialize_attachment::<Identity>() {
                closed.push(identity);
            }
            let _ = socket.close(Some(4003), Some("removed from the workspace"));
        }
        self.closed_by_us(closed);
        self.tell_about(user_id)
    }

    /// For a direct message, the name of the other person if they've been
    /// removed from the workspace, as nobody can message them then; in a
    /// group, once everyone else has been, or taken out of it.
    fn removed_from_direct(&self, channel: &Channel, user_id: &str) -> Api<Option<String>> {
        if channel.kind != ChannelKind::Direct {
            return Ok(None);
        }
        let mut gone = Vec::new();
        for other in channel.member_ids.iter().filter(|id| *id != user_id) {
            match self.person(other)? {
                Some(person) if person.removed => gone.push(person.name),
                _ => return Ok(None),
            }
        }
        Ok(match gone.as_slice() {
            [one] => Some(one.clone()),
            _ => Some("Everyone else".to_string()),
        })
    }

    fn members_can_invite(&self) -> Api<bool> {
        Ok(self
            .sql
            .exec(
                "SELECT value FROM about WHERE key = 'members_can_invite'",
                None,
            )?
            .to_array::<ValueRow>()?
            .pop()
            .is_some_and(|row| row.value == "true"))
    }

    /// Keeps the workspace's settings, as the directory says they are now,
    /// and tells everyone connected.
    fn change_settings(
        &self,
        members_can_invite: bool,
        primary_owner_id: Option<String>,
    ) -> Api<()> {
        self.sql.exec(
            "INSERT INTO about (key, value) VALUES ('members_can_invite', ?)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            vec![members_can_invite.to_string().into()],
        )?;
        let frame = ServerMsg::Settings {
            members_can_invite,
            primary_owner_id,
        }
        .to_json();
        let sockets = self.member_sockets();
        self.trace_sending(&sockets, &frame);
        for (socket, _) in sockets {
            let _ = socket.send_with_str(&frame);
        }
        Ok(())
    }

    /// Tells everyone connected who `user_id` is now, profile and all.
    fn tell_about(&self, user_id: &str) -> Api<()> {
        if let Some(person) = self.person(user_id)? {
            self.tell(&person);
        }
        Ok(())
    }

    fn tell(&self, person: &Person) {
        let frame = ServerMsg::Person(person.clone()).to_json();
        let sockets = self.live(self.state.get_websockets());
        let mut sockets = self.sockets_seeing(sockets, &person.user_id);
        // Someone from elsewhere, to those who see the channel they're in.
        if person.external.is_some() {
            sockets = self.sockets_seeing_external(sockets, &person.user_id);
        }
        for (socket, _) in sockets {
            let _ = socket.send_with_str(&frame);
        }
    }

    fn people(&self) -> Api<Vec<Person>> {
        let rows: Vec<PersonRow> = self
            .sql
            .exec(
                &format!("SELECT {PERSON_COLUMNS} FROM people ORDER BY name"),
                None,
            )?
            .to_array()?;
        Ok(rows.into_iter().map(Person::from).collect())
    }

    fn person(&self, user_id: &str) -> Api<Option<Person>> {
        Ok(self.person_row(user_id)?.map(Person::from))
    }

    fn person_row(&self, user_id: &str) -> Api<Option<PersonRow>> {
        Ok(self
            .sql
            .exec(
                &format!("SELECT {PERSON_COLUMNS} FROM people WHERE user_id = ?"),
                vec![user_id.into()],
            )?
            .to_array()?
            .pop())
    }

    /// Changes what `caller` has written about themselves.
    fn set_bio(&self, caller: &Identity, update: UpdateProfile) -> Api<Person> {
        let Some(bio) = tidy_bio(&update.bio) else {
            return fail(
                400,
                &format!("A bio can be up to {MAX_BIO_CHARS} characters."),
            );
        };
        self.sql.exec(
            "UPDATE people SET bio = ? WHERE user_id = ?",
            vec![bio.into(), caller.user_id.clone().into()],
        )?;
        self.tell_about(&caller.user_id)?;
        self.person(&caller.user_id)?
            .map_or_else(|| fail(404, "You aren't in this workspace."), Ok)
    }

    /// Sets or clears `caller`'s status, and tells everyone connected.
    fn set_status(&self, caller: &Identity, update: SetStatus) -> Api<Person> {
        let status = match update.status.as_ref().map(tidy_status) {
            Some(Err(problem)) => return fail(400, &problem),
            Some(Ok(status)) => status,
            None => None,
        };
        let now = now_ms();
        if status.as_ref().is_some_and(|status| !status.current(now)) {
            return fail(400, "That time has already passed.");
        }
        // Far enough ahead and the time can't even be stored, nor shown.
        if status
            .as_ref()
            .and_then(|status| status.until_ms)
            .is_some_and(|until| until > now + MAX_STATUS_MS)
        {
            return fail(
                400,
                "A status can end up to a year from now. For longer, don’t have it clear.",
            );
        }
        let (emoji, text, until_ms) = match status {
            Some(status) => (Some(status.emoji), Some(status.text), status.until_ms),
            None => (None, None, None),
        };
        self.sql.exec(
            "UPDATE people SET status_emoji = ?, status_text = ?, status_until_ms = ?
             WHERE user_id = ?",
            vec![
                emoji.into(),
                text.into(),
                until_ms.into(),
                caller.user_id.clone().into(),
            ],
        )?;
        self.tell_about(&caller.user_id)?;
        self.person(&caller.user_id)?
            .map_or_else(|| fail(404, "You aren't in this workspace."), Ok)
    }

    /// Makes `picture`, whose bytes the Worker has just stored, `user_id`'s
    /// picture, or with `None` goes back to the default figure. The one
    /// before is deleted, bytes and all.
    async fn set_picture(&self, user_id: &str, picture: Option<ImageInfo>) -> Api<Person> {
        if let Some(picture) = &picture {
            let sensible = PICTURE_TYPES.contains(&picture.content_type.as_str())
                && (1..=MAX_PICTURE_SIDE).contains(&picture.width)
                && (1..=MAX_PICTURE_SIDE).contains(&picture.height)
                && picture.size <= MAX_PICTURE_BYTES;
            if !sensible {
                return fail(400, "That picture can’t be used.");
            }
        }
        let Some(before) = self.person(user_id)? else {
            return fail(404, "You aren't in this workspace.");
        };
        let stored = picture
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| Failure(500, error.to_string()))?;
        self.sql.exec(
            "UPDATE people SET picture = ? WHERE user_id = ?",
            vec![stored.into(), user_id.into()],
        )?;
        // From here the new picture is set, so nothing may fail the upload:
        // the Worker would delete its bytes. At worst the old one's stay.
        let person = Person {
            picture,
            ..before.clone()
        };
        if let Some(old) = before.picture {
            let doomed = self.sql.exec(
                "INSERT OR IGNORE INTO doomed_images (id) VALUES (?)",
                vec![old.id.into()],
            );
            if let Err(error) = doomed {
                console_error!("dooming an old picture: {error}");
            } else if let Err(Failure(_, error)) = self.clean_up_if_doomed().await {
                console_error!("setting the alarm for an old picture: {error}");
            }
        }
        self.tell(&person);
        Ok(person)
    }

    /// Someone's current picture: anyone in the workspace may see it.
    fn picture_for(&self, id: &str) -> Api<ImageInfo> {
        let row: Option<PictureRow> = self
            .sql
            .exec(
                "SELECT picture FROM people WHERE json_extract(picture, '$.id') = ?",
                vec![id.into()],
            )?
            .to_array()?
            .pop();
        row.and_then(|row| serde_json::from_str(&row.picture).ok())
            .map_or_else(|| fail(404, "That picture has been changed."), Ok)
    }

    fn name_of(&self, user_id: &str) -> Api<Option<String>> {
        Ok(self
            .sql
            .exec(
                "SELECT name FROM people WHERE user_id = ?",
                vec![user_id.into()],
            )?
            .to_array::<NameRow>()?
            .pop()
            .map(|row| row.name))
    }

    /// Whether `user_id` is in the workspace, and not removed.
    /// Whether `user_id` is in the workspace: not removed, and not from
    /// another workspace, who's only in the channel shared with it.
    fn is_person(&self, user_id: &str) -> Api<bool> {
        Ok(self.count(
            "SELECT COUNT(*) AS n FROM people WHERE user_id = ? AND external_share IS NULL
                 AND (removed_at_ms IS NULL OR removed_at_ms <= COALESCE(joined_at_ms, 0))",
            vec![user_id.into()],
        )? > 0)
    }

    // --- Agents ---

    /// Adds an agent of `caller`'s, and tells everyone connected.
    fn create_agent(&self, caller: &Identity, new: NewAgent) -> Api<Person> {
        let name = self.agent_name(&new.name, None, &caller.user_id)?;
        if !is_runtime_id(&new.runtime) {
            return fail(400, "That isn’t a kind of agent.");
        }
        if self.owner_of(&caller.user_id)?.is_some() {
            return fail(403, "An agent can’t add agents.");
        }
        // Removed ones that said something are kept, so there's a limit to
        // those too.
        let kept = self.count(
            "SELECT COUNT(*) AS n FROM people WHERE agent_owner = ?",
            vec![caller.user_id.clone().into()],
        )?;
        if kept >= MAX_AGENTS_KEPT {
            return fail(400, "You’ve added as many agents here as one person can.");
        }
        if self.agents_of(&caller.user_id)?.len() >= MAX_AGENTS_EACH {
            return fail(
                400,
                &format!(
                    "You can have up to {MAX_AGENTS_EACH} agents here. Remove one to add another."
                ),
            );
        }
        let id = format!("agent-{}", random_hex(8)?);
        // As someone joining, it starts with everything said till now read.
        self.sql.exec(
            "INSERT INTO people
                 (user_id, name, role, joined_at_ms, read_since, agent_owner, agent_runtime)
             VALUES (?, ?, 'member', ?, (SELECT COALESCE(MAX(id), 0) FROM messages), ?, ?)",
            vec![
                id.clone().into(),
                name.into(),
                now_ms().into(),
                caller.user_id.clone().into(),
                new.runtime.into(),
            ],
        )?;
        self.tell_about(&id)?;
        self.person(&id)?
            .map_or_else(|| fail(500, "The agent wasn’t saved."), Ok)
    }

    /// `typed` tidied into a name for an agent, `agent_id` or a new one, as
    /// a person's is, unless it's no name, means everyone, or is someone
    /// else's here: mentioning it mustn't mention anyone else too.
    fn agent_name(&self, typed: &str, agent_id: Option<&str>, owner: &str) -> Api<String> {
        self.member_name(typed, agent_id, owner, "agent")
    }

    /// As [`Self::agent_name`], for an agent or an app (`what`), whose
    /// owner may name it as their own ("Ana's Claude").
    pub(super) fn member_name(
        &self,
        typed: &str,
        agent_id: Option<&str>,
        owner: &str,
        what: &str,
    ) -> Api<String> {
        // Kept as it's typed: its spaces plain, without invisible marks.
        let name: String = spaced(&visible(typed))
            .chars()
            .take(MAX_NAME_CHARS)
            .collect();
        let name = name.trim().to_string();
        let a = if what.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        };
        if name.is_empty() {
            let mut said = format!("{a} {what} needs a name.");
            said[..1].make_ascii_uppercase();
            return fail(400, &said);
        }
        if is_broadcast_name(&name) {
            return fail(
                400,
                &format!("@{name} means everyone, so {a} {what} can’t be called that."),
            );
        }
        // "here." and the like would take @here's place.
        if let Some((_, word)) = BROADCASTS
            .iter()
            .find(|(_, word)| broadcast_lookalike(&name, word))
        {
            return fail(
                400,
                &format!("@{word} means everyone, so {a} {what} can’t be called that."),
            );
        }
        // Anyone it could be mistaken for in a mention, even someone removed
        // who could be invited back. Not an agent removed, which can't be,
        // nor someone from another organization, whose name is theirs to
        // choose: they're only ever in a shared channel.
        let taken = self.people()?.into_iter().find(|person| {
            let bot = person.agent.is_some() || person.app.is_some();
            Some(person.user_id.as_str()) != agent_id
                && !(person.removed && bot)
                && person.external.is_none()
                && name_mixes_up(&name, &person.name, person.user_id == owner, bot)
        });
        if let Some(person) = taken {
            return fail(
                409,
                &format!(
                    "{} is here, and mentions of them and of {name} would get mixed up.",
                    person.name
                ),
            );
        }
        Ok(name)
    }

    /// `agent_id`, if it's an agent of `caller`'s still here: only they
    /// change its name and picture.
    fn own_agent(&self, caller: &Identity, agent_id: &str) -> Api<PersonRow> {
        match self.person_row(agent_id)? {
            Some(row) if row.agent_owner.is_none() || row.removed() => fail(404, "No such agent."),
            Some(row) if row.agent_owner.as_deref() != Some(caller.user_id.as_str()) => {
                fail(403, "Only whoever added an agent can change it.")
            }
            Some(row) => Ok(row),
            None => fail(404, "No such agent."),
        }
    }

    /// Renames an agent of `caller`'s, and tells everyone connected, whose
    /// apps show its messages under the new name.
    fn update_agent(&self, caller: &Identity, agent_id: &str, update: UpdateAgent) -> Api<Person> {
        self.own_agent(caller, agent_id)?;
        // Both checked before either's changed.
        let name = match &update.name {
            Some(typed) => Some(self.agent_name(typed, Some(agent_id), &caller.user_id)?),
            None => None,
        };
        let model = match &update.model {
            Some(model) => {
                let model = visible(model)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if model.chars().count() > yaklet_protocol::MAX_MODEL_CHARS {
                    return fail(
                        400,
                        &format!(
                            "A model's name can be up to {} characters.",
                            yaklet_protocol::MAX_MODEL_CHARS
                        ),
                    );
                }
                Some(model)
            }
            None => None,
        };
        if let Some(name) = name {
            self.sql.exec(
                "UPDATE people SET name = ? WHERE user_id = ?",
                vec![name.into(), agent_id.into()],
            )?;
        }
        if let Some(model) = model {
            self.sql.exec(
                "UPDATE people SET agent_model = ? WHERE user_id = ?",
                vec![(!model.is_empty()).then_some(model).into(), agent_id.into()],
            )?;
        }
        self.tell_about(agent_id)?;
        self.person(agent_id)?
            .map_or_else(|| fail(404, "No such agent."), Ok)
    }

    /// Removes an agent, for its owner or an owner or admin.
    fn remove_agent(&self, caller: &Identity, agent_id: &str) -> Api<()> {
        let Some(row) = self
            .person_row(agent_id)?
            .filter(|row| row.agent_owner.is_some())
        else {
            return fail(404, "No such agent.");
        };
        if row.removed() {
            return Ok(());
        }
        let theirs = row.agent_owner.as_deref() == Some(caller.user_id.as_str());
        if !theirs && !caller.role.unwrap_or_default().manages_people() {
            return fail(
                403,
                "Only whoever added an agent, or an owner or admin, can remove it.",
            );
        }
        self.retire_agent(&row)
    }

    /// Stops whatever runs an agent and removes it as a person is removed:
    /// out of private channels, marked removed, and kept for what it said.
    fn retire_agent(&self, agent: &PersonRow) -> Api<()> {
        if let Some(owner) = &agent.agent_owner
            && self.stop_hosting(owner, &agent.user_id)
        {
            self.agent_offline(&agent.user_id);
        }
        self.remove_person(&Removal {
            user_id: agent.user_id.clone(),
            name: agent.name.clone(),
            // After it was added, however soon.
            removed_at_ms: now_ms().max(agent.joined_at_ms.unwrap_or(0) + 1),
        })?;
        self.forget_if_silent(&agent.user_id)
    }

    /// Forgets an agent or app altogether if it never said or reacted to
    /// anything and is in no conversation, so adding and removing them
    /// leaves nothing behind.
    pub(super) fn forget_if_silent(&self, id: &str) -> Api<()> {
        let said = self.count(
            "SELECT (SELECT COUNT(*) FROM messages WHERE author_id = ?)
                  + (SELECT COUNT(*) FROM reactions WHERE user_id = ?) AS n",
            vec![id.into(), id.into()],
        )?;
        let in_any = self.count(
            "SELECT COUNT(*) AS n FROM channel_members WHERE user_id = ?",
            vec![id.into()],
        )?;
        if said == 0 && in_any == 0 {
            for table in [
                "reads",
                "mentions",
                "muted_channels",
                "closed_channels",
                "sidebar_labels",
                "left_channels",
                "people",
            ] {
                self.sql.exec(
                    &format!("DELETE FROM {table} WHERE user_id = ?"),
                    vec![id.into()],
                )?;
            }
        }
        Ok(())
    }

    /// Makes those of `agent_ids` that are `sender`'s agents the ones `ws`
    /// runs, telling everyone of any that came online or went offline.
    fn host(&self, ws: &WebSocket, sender: &Identity, agent_ids: Vec<String>) -> Api<()> {
        // With agents off, none runs: those running go offline.
        let agent_ids = if self.ai().agents {
            agent_ids
        } else {
            Vec::new()
        };
        // A misbehaving app can't make everyone hear of it over and over:
        // past the limit, what it runs still changes, so it can speak for
        // them, but nobody's told till next time.
        let now = now_ms();
        let quiet = {
            let mut passed = self.hosts_passed.borrow_mut();
            passed.retain(|_, (since, _)| now - *since < 10_000);
            let (_, times) = passed.entry(sender.user_id.clone()).or_insert((now, 0));
            *times += 1;
            *times > HOSTS_PER_TEN_SECONDS
        };
        let theirs: HashSet<String> = self
            .agents_of(&sender.user_id)?
            .into_iter()
            .map(|agent| agent.user_id)
            .collect();
        let mut hosting: Vec<String> = Vec::new();
        for id in agent_ids {
            if theirs.contains(&id) && !hosting.contains(&id) {
                hosting.push(id);
            }
        }
        // Run by another socket already, they're online already.
        let started: Vec<String> = hosting
            .iter()
            .filter(|id| {
                !sender.hosting.contains(id) && !self.hosted(&sender.user_id, id, Some(ws))
            })
            .cloned()
            .collect();
        let stopped: Vec<String> = sender
            .hosting
            .iter()
            .filter(|id| !hosting.contains(id))
            .cloned()
            .collect();
        ws.serialize_attachment(&Identity {
            hosting,
            ..sender.clone()
        })?;
        if quiet {
            return Ok(());
        }
        for id in started {
            self.tell_presence(&id, true);
        }
        for id in stopped {
            if !self.hosted(&sender.user_id, &id, None) {
                self.agent_offline(&id);
            }
        }
        Ok(())
    }

    /// Stops `owner_id`'s sockets running `agent_id`. Whether any were.
    fn stop_hosting(&self, owner_id: &str, agent_id: &str) -> bool {
        let mut stopped = false;
        for socket in self.state.get_websockets_with_tag(owner_id) {
            if let Ok(Some(mut identity)) = socket.deserialize_attachment::<Identity>()
                && identity.hosting.iter().any(|id| id == agent_id)
            {
                identity.hosting.retain(|id| id != agent_id);
                let _ = socket.serialize_attachment(&identity);
                stopped = true;
            }
        }
        stopped
    }

    /// Whether `sender` may speak for `agent_id`: an agent of theirs, still
    /// here.
    fn speaking_for(&self, sender: &Identity, agent_id: &str) -> Api<()> {
        self.agents_on()?;
        // Any of their apps: one that's just reconnected, say, may send
        // what it was writing before it says again which agents it runs.
        let theirs = self.agents_of(&sender.user_id)?;
        if !theirs.iter().any(|agent| agent.user_id == agent_id) {
            return fail(403, "That isn’t an agent of yours.");
        }
        Ok(())
    }

    /// Changes a message of an agent `sender`'s socket runs as it works on
    /// it, and tells the channel. Not marked edited: it's still being
    /// written. Its text and work replace what it had.
    fn progress(
        &self,
        sender: &Identity,
        channel_id: &str,
        message_id: i64,
        body: &str,
        work: &Work,
    ) -> Api<()> {
        let channel = self.writable_channel(channel_id, &sender.user_id)?;
        let mut message = self.message_in(&channel, message_id)?;
        self.speaking_for(sender, &message.author_id)?;
        if !channel.visible_to(&message.author_id) {
            return fail(404, "No such channel.");
        }
        let body: String = body.trim().chars().take(MAX_AGENT_BODY_CHARS).collect();
        let work = tidy_work(work);
        let work_json =
            serde_json::to_string(&work).map_err(|error| Failure(500, error.to_string()))?;
        self.sql.exec(
            "UPDATE messages SET body = ?, agent_work = ? WHERE id = ?",
            vec![body.clone().into(), work_json.into(), message_id.into()],
        )?;
        // Found by its text once it's written, not as it's written.
        if body != message.body && work.state != yaklet_protocol::WorkState::Working {
            let indexed = self.sql.exec(
                "UPDATE message_search SET body = ? WHERE rowid = ?",
                vec![body.clone().into(), message_id.into()],
            );
            if let Err(error) = indexed {
                console_error!("changing a message in the search index: {error}");
            }
        }
        message.body = body;
        message.client_id = None;
        self.attach_extras(std::slice::from_mut(&mut message))?;
        // Written: the sites it links to remember it.
        if work.state != yaklet_protocol::WorkState::Working
            && let Err(Failure(_, error)) = self.remember_site_links(&message)
        {
            console_error!("remembering an answer's links: {error}");
        }
        message.work = Some(work);
        self.send_to_channel(&channel, &ServerMsg::Edited(message).to_json());
        Ok(())
    }

    /// Nothing runs `agent_id` now: everyone hears it's offline, and what
    /// it was writing stops where it got to, as nothing will finish it.
    fn agent_offline(&self, agent_id: &str) {
        self.agent_stopped(agent_id, "yaklet closed on the computer running it.");
    }

    /// As [`Self::agent_offline`], saying why what it was writing stopped.
    pub(super) fn agent_stopped(&self, agent_id: &str, why: &str) {
        self.tell_presence(agent_id, false);
        if let Err(Failure(_, error)) = self.stop_work(agent_id, why) {
            console_error!("stopping an agent's work: {error}");
        }
    }

    /// Stops every socket running any agent, and takes the agents offline,
    /// saying why: whether or not their apps hear of it.
    pub(super) fn stop_all_hosting(&self, why: &str) {
        let mut agents: Vec<String> = Vec::new();
        for socket in self.state.get_websockets() {
            if let Ok(Some(mut identity)) = socket.deserialize_attachment::<Identity>()
                && !identity.hosting.is_empty()
            {
                agents.append(&mut identity.hosting);
                let _ = socket.serialize_attachment(&identity);
            }
        }
        agents.sort();
        agents.dedup();
        for agent in agents {
            self.agent_stopped(&agent, why);
        }
    }

    /// Marks what `agent_id` was writing stopped, saying `why`, and tells
    /// each channel.
    fn stop_work(&self, agent_id: &str, why: &str) -> Api<()> {
        #[derive(Deserialize)]
        struct WorkingRow {
            id: i64,
            channel_id: String,
            agent_work: String,
        }
        let working: Vec<WorkingRow> = self
            .sql
            .exec(
                "SELECT id, channel_id, agent_work FROM messages
                 WHERE author_id = ? AND json_extract(agent_work, '$.state') = 'working'",
                vec![agent_id.into()],
            )?
            .to_array()?;
        for row in working {
            let Ok(mut work) = serde_json::from_str::<Work>(&row.agent_work) else {
                continue;
            };
            work.state = yaklet_protocol::WorkState::Stopped;
            work.asking = None;
            work.note = Some(why.to_string());
            let json =
                serde_json::to_string(&work).map_err(|error| Failure(500, error.to_string()))?;
            self.sql.exec(
                "UPDATE messages SET agent_work = ? WHERE id = ?",
                vec![json.into(), row.id.into()],
            )?;
            let Ok(channel) = self.channel(&row.channel_id) else {
                continue;
            };
            let mut message = self.message_in(&channel, row.id)?;
            message.client_id = None;
            self.attach_extras(std::slice::from_mut(&mut message))?;
            self.send_to_channel(&channel, &ServerMsg::Edited(message).to_json());
        }
        Ok(())
    }

    /// `owner_id`'s agents, not those removed.
    fn agents_of(&self, owner_id: &str) -> Api<Vec<PersonRow>> {
        let rows: Vec<PersonRow> = self
            .sql
            .exec(
                &format!("SELECT {PERSON_COLUMNS} FROM people WHERE agent_owner = ?"),
                vec![owner_id.into()],
            )?
            .to_array()?;
        Ok(rows.into_iter().filter(|row| !row.removed()).collect())
    }

    /// Whose agent `user_id` is, if it's an agent.
    fn owner_of(&self, user_id: &str) -> Api<Option<String>> {
        Ok(self.person_row(user_id)?.and_then(|row| row.agent_owner))
    }

    /// Every agent's and app's id, removed ones too.
    fn agent_ids(&self) -> Api<Vec<String>> {
        Ok(self
            .sql
            .exec(
                "SELECT user_id FROM people WHERE agent_owner IS NOT NULL OR app_by IS NOT NULL",
                None,
            )?
            .to_array::<UserIdRow>()?
            .into_iter()
            .map(|row| row.user_id)
            .collect())
    }

    fn count(&self, query: &str, bindings: Vec<SqlStorageValue>) -> Api<i64> {
        Ok(self.sql.exec(query, bindings)?.one::<Count>()?.n)
    }
}

/// Puts each message's images and files, `rows` of the images table, on
/// it, with each file's picture.
fn attach_files(rows: Vec<ImageRow>, messages: &mut [Message]) {
    let mut images: HashMap<i64, Vec<ImageInfo>> = HashMap::new();
    let mut files: HashMap<i64, Vec<FileInfo>> = HashMap::new();
    // Files' pictures, and which file wants which.
    let mut previews: HashMap<String, ImageInfo> = HashMap::new();
    let mut wanted: Vec<(i64, usize, String)> = Vec::new();
    for row in rows {
        let Some(message_id) = row.message_id else {
            continue;
        };
        if row.is(Kind::Preview) {
            previews.insert(row.id.clone(), row.into());
        } else if row.is(Kind::File) {
            let list = files.entry(message_id).or_default();
            if let Some(preview_id) = row.preview_id.clone() {
                wanted.push((message_id, list.len(), preview_id));
            }
            list.push(row.into());
        } else {
            images.entry(message_id).or_default().push(row.into());
        }
    }
    for (message_id, index, preview_id) in wanted {
        if let Some(file) = files
            .get_mut(&message_id)
            .and_then(|list| list.get_mut(index))
        {
            file.preview = previews.remove(&preview_id);
        }
    }
    for message in messages.iter_mut() {
        message.images = images.remove(&message.id).unwrap_or_default();
        message.files = files.remove(&message.id).unwrap_or_default();
    }
}

/// Who a direct message started by `caller` with the people `named` is
/// with, besides them, each once and in order, and the key the same people
/// always make. Refused when that's nobody else, or more than
/// [`MAX_DIRECT_PEOPLE`] with the caller.
fn direct_people<'a>(
    caller: &'a str,
    named: impl Iterator<Item = &'a str>,
) -> Result<(Vec<&'a str>, String), String> {
    let mut people: Vec<&str> = named.filter(|id| !id.is_empty() && *id != caller).collect();
    people.sort();
    people.dedup();
    if people.is_empty() {
        return Err("Pick someone other than yourself.".to_string());
    }
    if people.len() + 1 > MAX_DIRECT_PEOPLE {
        return Err(format!(
            "A direct message can have up to {MAX_DIRECT_PEOPLE} people, you included."
        ));
    }
    let mut everyone = people.clone();
    everyone.push(caller);
    everyone.sort();
    Ok((people, everyone.join(":")))
}

/// `labels` with only the channels in `channels` under them, so none
/// names a channel its owner can no longer see.
fn only_seen(mut labels: Vec<Label>, channels: &[Channel]) -> Vec<Label> {
    let seen: HashSet<&str> = channels.iter().map(|c| c.id.as_str()).collect();
    for label in &mut labels {
        label.channel_ids.retain(|id| seen.contains(id.as_str()));
    }
    labels
}

/// Whether `name` is `word`, one of the [`BROADCASTS`], with nothing but
/// punctuation after it, as "here." is: a mention of it would be taken for
/// the broadcast's.
fn broadcast_lookalike(name: &str, word: &str) -> bool {
    folded(name)
        .strip_prefix(word)
        .is_some_and(|rest| !rest.chars().any(char::is_alphanumeric))
}

/// Makes the search index if there isn't one: every message's text and the
/// names of the files sent with it, which `post`, `edit` and `delete` keep
/// up to date. Then adds any messages newer than the newest it has: all of
/// them the first time, and any sent by a version of the server from
/// before search, if one ran since. One that fails is tried again the next
/// time the workspace starts.
fn create_search_index(sql: &SqlStorage) {
    // Accents are ignored, so "cafe" finds "café".
    sql.exec(
        "CREATE VIRTUAL TABLE IF NOT EXISTS message_search
         USING fts5(body, files, tokenize = 'unicode61 remove_diacritics 2')",
        None,
    )
    .expect("create the search index");
    let filled = sql.exec(
        "INSERT INTO message_search (rowid, body, files)
         SELECT m.id, m.body, COALESCE(
             (SELECT group_concat(name, char(10)) FROM images
              WHERE message_id = m.id AND kind = ?),
             '')
         FROM messages m
         WHERE m.id > COALESCE(
             (SELECT rowid FROM message_search ORDER BY rowid DESC LIMIT 1),
             0)",
        vec![Kind::File.as_str().into()],
    );
    if let Err(error) = filled {
        console_error!("adding messages to the search index: {error}");
    }
}

/// What to give FTS5 to find `query`'s words and phrases, or `None` when it
/// has neither. Each is quoted, so nothing typed is read as FTS5's own
/// syntax, and words are matched as the start of a word.
fn match_expression(query: &SearchQuery) -> Option<String> {
    let quoted = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
    let terms: Vec<String> = query
        .words
        .iter()
        .map(|word| quoted(word) + "*")
        .chain(query.phrases.iter().map(|phrase| quoted(phrase)))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// The addresses of the links in `body`, to tell whether an edit changed
/// them.
fn links_of(body: &str) -> Vec<String> {
    find_links(body)
        .into_iter()
        .map(|range| link_url(&body[range]))
        .collect()
}

/// A page made or changed: its files are bigger than most requests.
async fn page_body<T: serde::de::DeserializeOwned>(req: &mut Request) -> Api<T> {
    let bytes = read_body_up_to(req, yaklet_protocol::pages::MAX_PAGE_REQUEST_BYTES).await?;
    serde_json::from_slice(&bytes).map_err(|_| {
        Failure(
            400,
            "The request body is not the expected JSON.".to_string(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_people_make_the_same_direct_message() {
        let key = |caller: &str, named: &[&str]| {
            direct_people(caller, named.iter().copied()).map(|(_, key)| key)
        };
        // As one-to-one direct messages always were: the pair, sorted.
        assert_eq!(key("b2", &["a1"]), Ok("a1:b2".to_string()));
        assert_eq!(key("a1", &["b2"]), Ok("a1:b2".to_string()));
        // A group, whoever starts it, in any order, named twice or with
        // themselves.
        let group = Ok("a1:b2:c3".to_string());
        assert_eq!(key("a1", &["c3", "b2"]), group);
        assert_eq!(key("c3", &["b2", "a1", "a1", "c3"]), group);
        assert_eq!(
            direct_people("c3", ["b2", "", "a1"].into_iter()).map(|(people, _)| people),
            Ok(vec!["a1", "b2"])
        );
        assert!(key("a1", &["a1", ""]).is_err());
        let crowd: Vec<String> = (0..MAX_DIRECT_PEOPLE).map(|i| format!("p{i}")).collect();
        let crowd: Vec<&str> = crowd.iter().map(String::as_str).collect();
        assert!(key("me", &crowd).is_err());
        assert!(key("me", &crowd[1..]).is_ok());
    }

    #[test]
    fn searches_never_reach_fts5_as_syntax() {
        let expression = |typed: &str| match_expression(&parse_search(typed));
        assert_eq!(expression("invoice"), Some(r#""invoice"*"#.to_string()));
        assert_eq!(
            expression(r#"march "total due" from:ana"#),
            Some(r#""march"* "total due""#.to_string())
        );
        // FTS5's own words and marks are only words here.
        assert_eq!(
            expression(r#"NOT a*b body:x"#),
            Some(r#""NOT"* "a*b"* "body:x"*"#.to_string())
        );
        assert_eq!(
            expression(r#"say"hi""#),
            Some(r#""say""hi"""*"#.to_string())
        );
        assert_eq!(expression("from:ana in:#sales"), None);
    }

    #[test]
    fn broadcasts_have_no_lookalikes() {
        assert!(broadcast_lookalike("here.", "here"));
        assert!(broadcast_lookalike("Channel,", "channel"));
        assert!(broadcast_lookalike("everyone", "everyone"));
        assert!(!broadcast_lookalike("Here Bot", "here"));
        assert!(!broadcast_lookalike("Hereford", "here"));
    }
}
