//! One workspace: its channels, who is in each private channel and direct
//! message, every message, and every open WebSocket.
//!
//! Each person keeps one WebSocket per workspace. Sockets are tagged with
//! their user id, so a message in a private channel or direct message goes
//! only to the sockets of the people in it.

use serde::Deserialize;
use worker::*;
use yaklet_protocol::api::{AddToChannel, CreateChannel, OpenDirect};
use yaklet_protocol::{
    Channel, ChannelKind, ClientMsg, MAX_BODY_CHARS, Message, Person, ServerMsg, channel_name,
};

use crate::http::*;
use crate::{DevSeed, Identity, dev_tools};

/// How many recent messages a channel's history holds.
const HISTORY_LIMIT: i64 = 100;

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
    CREATE TABLE IF NOT EXISTS messages (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        channel_id TEXT NOT NULL REFERENCES channels (id),
        author_id TEXT NOT NULL,
        author TEXT NOT NULL,
        body TEXT NOT NULL,
        sent_at_ms INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS messages_by_channel ON messages (channel_id, id);
";

/// A channel with its members as one comma-separated column. Public channels
/// have no member rows: everyone in the workspace can see them.
const CHANNEL_COLUMNS: &str = "
    SELECT c.id, c.kind, c.name,
        (SELECT group_concat(m.user_id) FROM channel_members m WHERE m.channel_id = c.id)
            AS member_ids
    FROM channels c";

const MESSAGE_COLUMNS: &str = "id, channel_id, author_id, author, body, sent_at_ms";

#[derive(Deserialize)]
struct ChannelRow {
    id: String,
    kind: ChannelKind,
    name: String,
    member_ids: Option<String>,
}

impl From<ChannelRow> for Channel {
    fn from(row: ChannelRow) -> Self {
        Channel {
            id: row.id,
            kind: row.kind,
            name: row.name,
            member_ids: row
                .member_ids
                .map(|ids| ids.split(',').map(str::to_string).collect())
                .unwrap_or_default(),
        }
    }
}

#[derive(Deserialize)]
struct NameRow {
    name: String,
}

#[derive(Deserialize)]
struct IdRow {
    id: String,
}

#[durable_object]
pub struct Workspace {
    state: State,
    sql: SqlStorage,
    /// Log every socket message, on a development server.
    trace: bool,
}

impl DurableObject for Workspace {
    fn new(state: State, env: Env) -> Self {
        let sql = state.storage().sql();
        sql.exec(SCHEMA, None).expect("create workspace tables");
        let workspace = Self {
            state,
            sql,
            trace: dev_tools(&env),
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

    async fn websocket_message(&self, ws: WebSocket, msg: WebSocketIncomingMessage) -> Result<()> {
        let WebSocketIncomingMessage::String(text) = msg else {
            return Ok(());
        };
        let Some(sender) = ws.deserialize_attachment::<Identity>()? else {
            return Ok(());
        };
        if self.trace {
            console_log!("socket ⇡ from {}: {text}", sender.name);
        }
        let result = match serde_json::from_str(&text) {
            Ok(ClientMsg::Send { channel_id, body }) => {
                self.post(&sender.user_id, &channel_id, &body)
            }
            Ok(ClientMsg::LoadHistory { channel_id }) => {
                self.send_history(&ws, &sender.user_id, &channel_id)
            }
            Err(_) => Ok(()),
        };
        // A message for a channel the sender can't see is dropped quietly; the
        // client only offers channels it was told about.
        if let Err(Failure(500, _)) = result {
            console_error!("handling a message from {} failed", sender.user_id);
        }
        Ok(())
    }

    async fn websocket_close(&self, _: WebSocket, _: usize, _: String, _: bool) -> Result<()> {
        Ok(())
    }

    async fn websocket_error(&self, _: WebSocket, _: Error) -> Result<()> {
        Ok(())
    }
}

impl Workspace {
    async fn route(&self, mut req: Request) -> Api<Response> {
        let path = req.path();
        let segments: Vec<&str> = path.trim_matches('/').split('/').collect();

        // The directory, when someone joins the workspace or is renamed, and
        // when it sets up the development workspace.
        match segments.as_slice() {
            ["internal", "person"] => {
                let person: Person = body(&mut req).await?;
                self.remember(&person)?;
                return no_content();
            }
            ["internal", "dev-seed"] => {
                let seed: DevSeed = body(&mut req).await?;
                self.seed(seed)?;
                return no_content();
            }
            _ => {}
        }

        // Every other route comes through the Worker, which has checked who
        // is calling and that they belong to this workspace.
        let Ok(caller) = req.query::<Identity>() else {
            return fail(400, "missing caller");
        };
        self.remember(&Person {
            user_id: caller.user_id.clone(),
            name: caller.name.clone(),
        })?;

        match (req.method(), segments.as_slice()) {
            (Method::Get, ["ws"]) => self.open_socket(&req, caller),
            (Method::Post, ["channels"]) => {
                let body: CreateChannel = body(&mut req).await?;
                self.create_channel(&caller, body)
            }
            (Method::Post, ["channels", channel, "members"]) => {
                let body: AddToChannel = body(&mut req).await?;
                self.add_to_channel(&caller, channel, body)
            }
            (Method::Post, ["dms"]) => {
                let body: OpenDirect = body(&mut req).await?;
                self.open_direct(&caller, body)
            }
            _ => fail(404, "not found"),
        }
    }

    fn open_socket(&self, req: &Request, caller: Identity) -> Api<Response> {
        if req.headers().get("Upgrade")?.as_deref() != Some("websocket") {
            return fail(426, "expected a WebSocket upgrade");
        }
        let pair = WebSocketPair::new()?;
        // Hibernation API: the object can be evicted from memory between
        // messages while Cloudflare keeps the sockets open. The tag and the
        // attachment both survive that.
        self.state
            .accept_websocket_with_tags(&pair.server, &[&caller.user_id]);
        pair.server.serialize_attachment(&caller)?;

        let hello = ServerMsg::Hello {
            channels: self.visible_channels(&caller.user_id)?,
            people: self.people()?,
            user_id: caller.user_id,
        };
        pair.server.send_with_str(hello.to_json())?;
        Ok(Response::from_websocket(pair.client)?)
    }

    // --- Channels ---

    fn create_channel(&self, caller: &Identity, body: CreateChannel) -> Api<Response> {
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
        let channel = self.visible_channel(channel_id, &caller.user_id)?;
        if channel.kind != ChannelKind::Private {
            return fail(400, "Only private channels have people to add.");
        }
        if !self.is_person(&body.user_id)? {
            return fail(404, "That person isn’t in this workspace.");
        }
        self.add_member(&channel.id, &body.user_id)?;

        let channel = self.channel(&channel.id)?;
        self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        json(&channel)
    }

    fn open_direct(&self, caller: &Identity, body: OpenDirect) -> Api<Response> {
        if body.user_id == caller.user_id {
            return fail(400, "Pick someone other than yourself.");
        }
        if !self.is_person(&body.user_id)? {
            return fail(404, "That person isn’t in this workspace.");
        }
        let mut pair = [caller.user_id.as_str(), body.user_id.as_str()];
        pair.sort();
        let key = pair.join(":");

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
        self.add_member(&id, &caller.user_id)?;
        self.add_member(&id, &body.user_id)?;

        let channel = self.channel(&id)?;
        self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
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
        if channel.kind == ChannelKind::Public || channel.member_ids.iter().any(|m| m == user_id) {
            Ok(channel)
        } else {
            fail(404, "No such channel.")
        }
    }

    fn visible_channels(&self, user_id: &str) -> Api<Vec<Channel>> {
        let rows: Vec<ChannelRow> = self
            .sql
            .exec(
                &format!(
                    "{CHANNEL_COLUMNS}
                     WHERE c.kind = 'public'
                        OR c.id IN (SELECT channel_id FROM channel_members WHERE user_id = ?)
                     ORDER BY c.created_at_ms"
                ),
                vec![user_id.into()],
            )?
            .to_array()?;
        Ok(rows.into_iter().map(Channel::from).collect())
    }

    // --- Messages ---

    fn post(&self, user_id: &str, channel_id: &str, body: &str) -> Api<()> {
        let channel = self.visible_channel(channel_id, user_id)?;
        let body: String = body.trim().chars().take(MAX_BODY_CHARS).collect();
        if body.is_empty() {
            return Ok(());
        }
        let author = self
            .name_of(user_id)?
            .unwrap_or_else(|| "someone".to_string());
        let message: Message = self
            .sql
            .exec(
                &format!(
                    "INSERT INTO messages (channel_id, author_id, author, body, sent_at_ms)
                     VALUES (?, ?, ?, ?, ?) RETURNING {MESSAGE_COLUMNS}"
                ),
                vec![
                    channel.id.clone().into(),
                    user_id.into(),
                    author.into(),
                    body.into(),
                    now_ms().into(),
                ],
            )?
            .one()?;
        self.send_to_channel(&channel, &ServerMsg::Message(message).to_json());
        Ok(())
    }

    fn send_history(&self, ws: &WebSocket, user_id: &str, channel_id: &str) -> Api<()> {
        let channel = self.visible_channel(channel_id, user_id)?;
        let mut messages: Vec<Message> = self
            .sql
            .exec(
                &format!(
                    "SELECT {MESSAGE_COLUMNS} FROM messages WHERE channel_id = ?
                     ORDER BY id DESC LIMIT ?"
                ),
                vec![channel.id.clone().into(), HISTORY_LIMIT.into()],
            )?
            .to_array()?;
        messages.reverse();
        ws.send_with_str(
            ServerMsg::History {
                channel_id: channel.id,
                messages,
            }
            .to_json(),
        )?;
        Ok(())
    }

    /// Sends `frame` to every open socket of everyone who can see `channel`.
    fn send_to_channel(&self, channel: &Channel, frame: &str) {
        let sockets = match channel.kind {
            ChannelKind::Public => self.state.get_websockets(),
            ChannelKind::Private | ChannelKind::Direct => channel
                .member_ids
                .iter()
                .flat_map(|user_id| self.state.get_websockets_with_tag(user_id))
                .collect(),
        };
        if self.trace {
            let names: Vec<String> = sockets
                .iter()
                .filter_map(|socket| socket.deserialize_attachment::<Identity>().ok().flatten())
                .map(|identity| identity.name)
                .collect();
            console_log!("socket ⇣ to [{}]: {frame}", names.join(", "));
        }
        for socket in sockets {
            // A socket that is mid-close fails to send; the others still should.
            let _ = socket.send_with_str(frame);
        }
    }

    // --- People ---

    /// Records someone's current name, telling everyone connected if it is
    /// new or changed.
    fn remember(&self, person: &Person) -> Api<()> {
        if self.name_of(&person.user_id)?.as_deref() == Some(person.name.as_str()) {
            return Ok(());
        }
        self.sql.exec(
            "INSERT INTO people (user_id, name) VALUES (?, ?)
             ON CONFLICT (user_id) DO UPDATE SET name = excluded.name",
            vec![person.user_id.clone().into(), person.name.clone().into()],
        )?;
        let frame = ServerMsg::Person(person.clone()).to_json();
        for socket in self.state.get_websockets() {
            let _ = socket.send_with_str(&frame);
        }
        Ok(())
    }

    fn people(&self) -> Api<Vec<Person>> {
        Ok(self
            .sql
            .exec("SELECT user_id, name FROM people ORDER BY name", None)?
            .to_array()?)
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

    fn is_person(&self, user_id: &str) -> Api<bool> {
        Ok(self.name_of(user_id)?.is_some())
    }

    fn count(&self, query: &str, bindings: Vec<SqlStorageValue>) -> Api<i64> {
        Ok(self.sql.exec(query, bindings)?.one::<Count>()?.n)
    }
}
