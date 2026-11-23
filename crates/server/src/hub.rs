//! A Connect hub: one object per shared channel, which puts its events in
//! order and passes them to every workspace in it (see `docs/connect.md`).
//!
//! - **Workspaces connect out to it,** never the other way: they send events
//!   with signed requests, ask for what they missed, and while anyone of
//!   theirs is online, keep a WebSocket open to hear new events as they're
//!   added. Its accepted sockets hibernate, so an idle share costs nothing.
//! - **Members prove who they are** with a secret made from this server's
//!   `VAULT_KEY`, the share and the member, so nothing secret is kept:
//!   it's made again to check each request's signature.
//! - **It keeps a rolling window** of events, [`EVENTS_KEPT_MS`], for a
//!   workspace that was away to catch up. A share nobody joined ends once
//!   its invites have run out, and an ended one is let go of after the
//!   window, all but a note that it ended.
//! - **On** where `CONNECT_HUB` is "on": yaklet's hosted service, or any
//!   company's own deployment. With `CONNECT_HUB_KEY` set, making a share
//!   needs that key.

use std::cell::Cell;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use worker::*;
use yaklet_protocol::connect::{
    EVENTS_KEPT_MS, Event, EventAdded, Events, INVITE_MS, InviteMade, JoinShare, MAX_EVENTS_PAGE,
    MAX_ORG_CHARS, NewShare, ShareJoined, ShareMade, ShareMember, What,
};
use yaklet_protocol::{MAX_BODY_CHARS, MAX_NAME_CHARS, one_line};

use crate::http::*;

/// What member secrets are signed for, apart from every other token.
pub(crate) const MEMBER_SECRETS: &str = "yaklet connect members";
/// How far a request's time may be from the hub's.
const CLOCK_SKEW_MS: i64 = 5 * 60 * 1000;
/// Most events a member adds a minute.
const EVENTS_PER_MINUTE: i64 = 300;
/// How often old events and invites are let go of.
const CLEAN_EVERY_MS: i64 = 24 * 60 * 60 * 1000;
/// Longest a shared channel's name can be.
const MAX_SHARE_NAME_CHARS: usize = 80;

/// Longest an event's id, or the id of the message it's about.
const MAX_EVENT_ID_CHARS: usize = 200;
/// Most workspaces in one share, and open invites to it.
const MAX_MEMBERS: usize = 50;
const MAX_OPEN_INVITES: i64 = 20;
/// About the most a page of events comes to, in bytes, so catching up never
/// holds much in memory, on either side.
const PAGE_BYTES: usize = 1024 * 1024;

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS share (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        share_id TEXT NOT NULL,
        name TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL,
        -- When it ended, or 0.
        ended INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE IF NOT EXISTS members (
        member_id TEXT PRIMARY KEY,
        org TEXT NOT NULL,
        joined_at_ms INTEGER NOT NULL,
        left_at_ms INTEGER
    );
    CREATE TABLE IF NOT EXISTS invites (
        code_hash TEXT PRIMARY KEY,
        made_by TEXT NOT NULL,
        expires_at_ms INTEGER NOT NULL,
        used INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE IF NOT EXISTS events (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        id TEXT NOT NULL UNIQUE,
        member TEXT NOT NULL,
        at_ms INTEGER NOT NULL,
        event TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS events_by_time ON events (at_ms);
";

#[durable_object]
pub struct Hub {
    state: State,
    env: Env,
    sql: SqlStorage,
    /// Its tables are known to be there.
    made: Cell<bool>,
}

#[derive(Deserialize)]
struct ShareRow {
    name: String,
    ended: i64,
}

#[derive(Deserialize)]
struct MemberRow {
    member_id: String,
    org: String,
    left_at_ms: Option<i64>,
}

#[derive(Deserialize)]
struct EventRow {
    seq: i64,
    event: String,
}

impl DurableObject for Hub {
    /// Its tables are made with the share, so a call naming a share that
    /// was never made keeps nothing.
    fn new(state: State, env: Env) -> Self {
        let sql = state.storage().sql();
        Self {
            state,
            env,
            sql,
            made: Cell::new(false),
        }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        match self.route(req).await {
            Ok(response) => Ok(response),
            Err(failure) => failure_response(failure),
        }
    }

    /// Lets go of events past the window and invites that have run out,
    /// ends a share nobody joined once no invite's left, and lets go of an
    /// ended one's members and events once the window's past.
    async fn alarm(&self) -> Result<Response> {
        if !self.made() {
            return Response::empty();
        }
        let now = now_ms();
        self.sql.exec(
            "DELETE FROM events WHERE at_ms < ?",
            vec![(now - EVENTS_KEPT_MS).into()],
        )?;
        self.sql.exec(
            "DELETE FROM invites WHERE expires_at_ms < ?",
            vec![now.into()],
        )?;
        let Ok(Some(share)) = self.share() else {
            return Response::empty();
        };
        let storage = self.state.storage();
        if share.ended != 0 {
            let left = share.ended + EVENTS_KEPT_MS - now;
            if left <= 0 {
                for table in ["members", "invites", "events"] {
                    self.sql.exec(&format!("DELETE FROM {table}"), None)?;
                }
            } else {
                storage.set_alarm(left).await?;
            }
            return Response::empty();
        }
        let count = |table: &str| {
            self.count(&format!("SELECT COUNT(*) AS n FROM {table}"), Vec::new())
                .unwrap_or(1)
        };
        if count("members") < 2 && count("invites") == 0 {
            self.end();
            storage.set_alarm(EVENTS_KEPT_MS).await?;
        } else {
            storage.set_alarm(CLEAN_EVERY_MS).await?;
        }
        Response::empty()
    }

    /// Workspaces only listen on their sockets; anything they say is
    /// ignored.
    async fn websocket_message(&self, _: WebSocket, _: WebSocketIncomingMessage) -> Result<()> {
        Ok(())
    }

    async fn websocket_close(&self, _: WebSocket, _: usize, _: String, _: bool) -> Result<()> {
        Ok(())
    }
}

/// A Connect call to this server's hub: makes a share, in an object of its
/// own, or passes one share's call to its object. From the Worker, for any
/// server; `trusted` from this server's own workspaces, which need no key.
pub(crate) async fn call(req: Request, env: &Env, trusted: bool) -> Result<Response> {
    let path = req.path();
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    match segments.as_slice() {
        ["connect", "shares"] if req.method() == Method::Post => {
            if !trusted && !keyed(&req, env) {
                return failure_response(Failure(
                    403,
                    "This hub makes shares only for the servers it's told of.".to_string(),
                ));
            }
            new_share(req, env).await
        }
        // Made only as above, with an id of the hub's.
        ["connect", "shares", share, rest @ ..]
            if crate::plain(share) && rest.first() != Some(&"create") =>
        {
            env.durable_object("HUB")?
                .get_by_name(share)?
                .fetch_with_request(req)
                .await
        }
        _ => Response::error("not found", 404),
    }
}

/// Whether a request carries the hub's key, if it has one.
fn keyed(req: &Request, env: &Env) -> bool {
    let Ok(key) = env.secret("CONNECT_HUB_KEY").map(|key| key.to_string()) else {
        return true;
    };
    let given = req
        .headers()
        .get("Authorization")
        .ok()
        .flatten()
        .unwrap_or_default();
    given
        .strip_prefix("Bearer ")
        .is_some_and(|given| crate::same(given.trim(), key.trim()))
}

/// Makes a share, in a new object of its own.
async fn new_share(mut req: Request, env: &Env) -> Result<Response> {
    let bytes = match read_body(&mut req).await {
        Ok(bytes) => bytes,
        Err(failure) => return failure_response(failure),
    };
    let share = random_hex(12)?;
    let headers = Headers::new();
    headers.set("Content-Type", "application/json")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_headers(headers)
        .with_body(Some(js_sys::Uint8Array::from(bytes.as_slice()).into()));
    env.durable_object("HUB")?
        .get_by_name(&share)?
        .fetch_with_request(Request::new_with_init(
            &format!("https://hub/connect/shares/{share}/create"),
            &init,
        )?)
        .await
}

impl Hub {
    async fn route(&self, mut req: Request) -> Api<Response> {
        let path = req.path();
        let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
        let Some(share_id) = segments.get(2).map(|id| id.to_string()) else {
            return fail(404, "No such share.");
        };
        let rest: Vec<&str> = segments.iter().skip(3).copied().collect();
        match (req.method(), rest.as_slice()) {
            (Method::Post, ["create"]) => {
                let new: NewShare = body(&mut req).await?;
                json(&self.create(&share_id, new).await?)
            }
            (Method::Post, ["join"]) => {
                let join: JoinShare = body(&mut req).await?;
                json(&self.join(&share_id, join)?)
            }
            _ => {
                match self.share()? {
                    None => return fail(404, "No such shared channel."),
                    // Ended long ago: nothing's left to sign for.
                    Some(share) if share.ended != 0 && now_ms() - share.ended > EVENTS_KEPT_MS => {
                        return fail(410, "This shared channel has ended.");
                    }
                    Some(_) => {}
                }
                let bytes = if req.method() == Method::Post {
                    read_body(&mut req).await?
                } else {
                    Vec::new()
                };
                let member = self.signed_by(&req, &share_id, &bytes)?;
                match (req.method(), rest.as_slice()) {
                    (Method::Post, ["invites"]) => json(&self.invite(&member)?),
                    (Method::Post, ["events"]) => {
                        let event: Event = serde_json::from_slice(&bytes)
                            .map_err(|_| Failure(400, "That isn't an event.".to_string()))?;
                        json(&self.add(&member, event)?)
                    }
                    (Method::Get, ["events"]) => {
                        let after = req
                            .url()?
                            .query_pairs()
                            .find(|(key, _)| key == "after")
                            .and_then(|(_, value)| value.parse::<i64>().ok())
                            .unwrap_or(0);
                        json(&self.events_after(after)?)
                    }
                    (Method::Get, ["live"]) => self.live(&member),
                    (Method::Post, ["leave"]) => {
                        self.leave(&member)?;
                        Ok(Response::empty()?.with_status(204))
                    }
                    _ => fail(404, "Not here."),
                }
            }
        }
    }

    /// Makes the share, with its maker as its first member and an invite
    /// for the next.
    async fn create(&self, share_id: &str, new: NewShare) -> Api<ShareMade> {
        self.sql.exec(SCHEMA, None)?;
        if self.share()?.is_some() {
            return fail(409, "That share is made already.");
        }
        let name = one_line(&new.name, MAX_SHARE_NAME_CHARS);
        if name.is_empty() {
            return fail(400, "A shared channel needs a name.");
        }
        let org = org_name(&new.org)?;
        // Its secret first: nothing's kept if there's no key to make it.
        let member_id = new_member_id()?;
        let secret = self.secret(share_id, &member_id)?;
        self.sql.exec(
            "INSERT INTO share (id, share_id, name, created_at_ms) VALUES (1, ?, ?, ?)",
            vec![share_id.into(), name.into(), now_ms().into()],
        )?;
        self.add_member(&member_id, &org)?;
        let invite = self.invite(&member_id)?.invite;
        self.state.storage().set_alarm(CLEAN_EVERY_MS).await?;
        Ok(ShareMade {
            share_id: share_id.to_string(),
            member_id,
            secret,
            invite,
        })
    }

    /// A new invite code, used once, for a week. Only its hash is kept.
    fn invite(&self, member_id: &str) -> Api<InviteMade> {
        self.open_share()?;
        let open = self.count(
            "SELECT COUNT(*) AS n FROM invites WHERE used = 0 AND expires_at_ms > ?",
            vec![now_ms().into()],
        )?;
        if open >= MAX_OPEN_INVITES {
            return fail(
                429,
                "There are enough unused invites to this channel: use those, or wait for them to run out.",
            );
        }
        let code = random_hex(16)?;
        self.sql.exec(
            "INSERT INTO invites (code_hash, made_by, expires_at_ms) VALUES (?, ?, ?)",
            vec![
                hash(&code).into(),
                member_id.into(),
                (now_ms() + INVITE_MS).into(),
            ],
        )?;
        Ok(InviteMade { invite: code })
    }

    /// Joins with an invite code, once, within a week, while whoever made
    /// it is still in the share.
    fn join(&self, share_id: &str, join: JoinShare) -> Api<ShareJoined> {
        let share = self.open_share()?;
        let org = org_name(&join.org)?;
        #[derive(Deserialize)]
        struct InviteRow {
            made_by: String,
            expires_at_ms: i64,
            used: i64,
        }
        let code_hash = hash(join.invite.trim());
        let invite: Option<InviteRow> = self
            .sql
            .exec(
                "SELECT made_by, expires_at_ms, used FROM invites WHERE code_hash = ?",
                vec![code_hash.clone().into()],
            )?
            .to_array()?
            .pop();
        let invite = match invite {
            Some(invite) if invite.used != 0 => {
                return fail(410, "That invite has been used. Ask for a new one.");
            }
            Some(invite) if invite.expires_at_ms <= now_ms() => {
                return fail(410, "That invite has run out. Ask for a new one.");
            }
            Some(invite) => invite,
            None => return fail(404, "That invite isn't one of this channel's."),
        };
        if self
            .member(&invite.made_by)
            .is_ok_and(|maker| maker.left_at_ms.is_some())
        {
            return fail(
                410,
                "Whoever sent that invite has left the channel. Ask for a new one.",
            );
        }
        let members = self.members()?;
        if members.len() >= MAX_MEMBERS {
            return fail(
                409,
                "That channel is shared with as many organizations as it can be.",
            );
        }
        // Everything that can fail first, so a failure leaves the invite
        // as it was.
        let member_id = new_member_id()?;
        let secret = self.secret(share_id, &member_id)?;
        self.sql.exec(
            "UPDATE invites SET used = 1 WHERE code_hash = ?",
            vec![code_hash.into()],
        )?;
        self.add_member(&member_id, &org)?;
        self.announce(&member_id, What::Joined { org })?;
        Ok(ShareJoined {
            secret,
            member_id,
            name: share.name,
            members: self.members()?,
        })
    }

    /// Adds a member's event, once, in order, and passes it on to everyone
    /// listening.
    fn add(&self, member: &str, mut event: Event) -> Api<EventAdded> {
        self.open_share()?;
        if !event.id.starts_with(&format!("{member}:")) || event.id.len() > MAX_EVENT_ID_CHARS {
            return fail(400, "An event's id starts with its member's.");
        }
        let too_long = |id: &str| id.len() > MAX_EVENT_ID_CHARS;
        match &mut event.what {
            What::Joined { .. } | What::Left { .. } => {
                return fail(400, "Only the hub says who joined or left.");
            }
            What::Other => return fail(400, "This hub doesn't know that kind of event."),
            What::Message { thread, .. } if thread.as_deref().is_some_and(too_long) => {
                return fail(400, "That's not a message's id.");
            }
            What::Edit { of, .. }
            | What::Delete { of }
            | What::React { of, .. }
            | What::Unreact { of, .. }
                if too_long(of) =>
            {
                return fail(400, "That's not a message's id.");
            }
            What::Message { author, body, .. } => {
                tidy_author(author);
                *body = body.chars().take(MAX_BODY_CHARS).collect();
            }
            What::Edit { body, .. } => *body = body.chars().take(MAX_BODY_CHARS).collect(),
            What::React { author, emoji, .. } | What::Unreact { author, emoji, .. } => {
                tidy_author(author);
                *emoji = emoji.chars().take(16).collect();
            }
            What::Delete { .. } => {}
        }
        // Sent again: it's in already.
        if let Some(seq) = self.seq_of(&event.id)? {
            return Ok(EventAdded { seq });
        }
        let recent = self.count(
            "SELECT COUNT(*) AS n FROM events WHERE member = ? AND at_ms > ?",
            vec![member.into(), (now_ms() - 60_000).into()],
        )?;
        if recent >= EVENTS_PER_MINUTE {
            return fail(429, "Too much at once. Try again in a minute.");
        }
        event.member = member.to_string();
        let seq = self.append(event)?;
        Ok(EventAdded { seq })
    }

    /// Says what the hub saw happen: a member joined or left.
    fn announce(&self, member: &str, what: What) -> Api<u64> {
        let event = Event {
            seq: 0,
            id: format!("hub:{}", random_hex(8)?),
            member: member.to_string(),
            at_ms: 0,
            what,
        };
        self.append(event)
    }

    /// Stores an event with the next `seq`, and passes it to every socket.
    fn append(&self, mut event: Event) -> Api<u64> {
        event.at_ms = now_ms();
        let body = serde_json::to_string(&event).map_err(|e| Failure(500, e.to_string()))?;
        let seq = self
            .sql
            .exec(
                "INSERT INTO events (id, member, at_ms, event) VALUES (?, ?, ?, ?) RETURNING seq AS n",
                vec![
                    event.id.clone().into(),
                    event.member.clone().into(),
                    event.at_ms.into(),
                    body.into(),
                ],
            )?
            .one::<Count>()?
            .n as u64;
        event.seq = seq;
        let frame = serde_json::to_string(&event).map_err(|e| Failure(500, e.to_string()))?;
        for socket in self.state.get_websockets() {
            let _ = socket.send_with_str(&frame);
        }
        Ok(seq)
    }

    /// Events after `after`, oldest first: at most [`MAX_EVENTS_PAGE`], and
    /// about [`PAGE_BYTES`], but always one.
    fn events_after(&self, after: i64) -> Api<Events> {
        let rows: Vec<EventRow> = self
            .sql
            .exec(
                "SELECT seq, event FROM events WHERE seq > ? ORDER BY seq LIMIT ?",
                vec![after.into(), (MAX_EVENTS_PAGE as i64).into()],
            )?
            .to_array()?;
        let mut bytes = 0;
        let mut events = Vec::new();
        for row in rows {
            bytes += row.event.len();
            if bytes > PAGE_BYTES && !events.is_empty() {
                break;
            }
            if let Ok(mut event) = serde_json::from_str::<Event>(&row.event) {
                event.seq = row.seq as u64;
                events.push(event);
            }
        }
        Ok(Events {
            events,
            ended: self.ended(),
            members: self.members()?,
        })
    }

    /// A WebSocket that hears every new event.
    fn live(&self, member: &str) -> Api<Response> {
        self.open_share()?;
        let pair = WebSocketPair::new()?;
        self.state
            .accept_websocket_with_tags(&pair.server, &[member]);
        Ok(Response::from_websocket(pair.client)?)
    }

    /// A member leaves; with one left, the share ends.
    fn leave(&self, member: &str) -> Api<()> {
        let row = self.member(member)?;
        if row.left_at_ms.is_some() {
            return Ok(());
        }
        self.sql.exec(
            "UPDATE members SET left_at_ms = ? WHERE member_id = ?",
            vec![now_ms().into(), member.into()],
        )?;
        for socket in self.state.get_websockets_with_tag(member) {
            let _ = socket.close(Some(1000), Some("left"));
        }
        if !self.ended() {
            self.announce(member, What::Left { org: row.org })?;
        }
        if self.members()?.len() < 2 {
            self.end();
        }
        Ok(())
    }

    /// Ends the share: nothing more is said in it, and every socket closes.
    /// The alarm lets go of it after the window.
    fn end(&self) {
        if self.ended() {
            return;
        }
        if let Err(error) = self
            .sql
            .exec("UPDATE share SET ended = ?", vec![now_ms().into()])
        {
            console_error!("ending a share: {error}");
        }
        for socket in self.state.get_websockets() {
            let _ = socket.close(Some(1000), Some("ended"));
        }
    }

    /// The member a request is signed by, if its signature is good: an HMAC
    /// of its method, path, time and body's hash, with the member's secret.
    fn signed_by(&self, req: &Request, share_id: &str, body: &[u8]) -> Api<String> {
        let header = |name: &str| req.headers().get(name).ok().flatten().unwrap_or_default();
        let (member, time, signature) = (
            header("X-Connect-Member"),
            header("X-Connect-Time"),
            header("X-Connect-Signature"),
        );
        let refused = || fail(401, "That request isn't signed by a member of this share.");
        let Ok(at) = time.parse::<i64>() else {
            return refused();
        };
        if (now_ms() - at).abs() > CLOCK_SKEW_MS {
            return fail(401, "That request's time is too far from the hub's.");
        }
        let url = req.url()?;
        let path = match url.query() {
            Some(query) => format!("{}?{query}", url.path()),
            None => url.path().to_string(),
        };
        let Ok(secret) = self.secret(share_id, &member) else {
            return refused();
        };
        let expected = sign(&secret, req.method().as_ref(), &path, at, body);
        if !crate::same(&expected, &signature) {
            return refused();
        }
        let Ok(row) = self.member(&member) else {
            return refused();
        };
        if row.left_at_ms.is_some() {
            return fail(403, "That workspace has left this share.");
        }
        Ok(member)
    }

    fn secret(&self, share_id: &str, member_id: &str) -> Api<String> {
        crate::token_signature(&self.env, MEMBER_SECRETS, share_id, member_id).map_or_else(
            || fail(503, "This hub has no vault key to make secrets with."),
            Ok,
        )
    }

    fn add_member(&self, member_id: &str, org: &str) -> Api<()> {
        self.sql.exec(
            "INSERT INTO members (member_id, org, joined_at_ms) VALUES (?, ?, ?)",
            vec![member_id.into(), org.into(), now_ms().into()],
        )?;
        Ok(())
    }

    fn member(&self, member_id: &str) -> Api<MemberRow> {
        self.sql
            .exec(
                "SELECT member_id, org, left_at_ms FROM members WHERE member_id = ?",
                vec![member_id.into()],
            )?
            .to_array::<MemberRow>()?
            .pop()
            .map_or_else(|| fail(404, "No such member."), Ok)
    }

    /// Those still in the share.
    fn members(&self) -> Api<Vec<ShareMember>> {
        Ok(self
            .sql
            .exec(
                "SELECT member_id, org, left_at_ms FROM members
                 WHERE left_at_ms IS NULL ORDER BY joined_at_ms",
                None,
            )?
            .to_array::<MemberRow>()?
            .into_iter()
            .map(|row| ShareMember {
                member_id: row.member_id,
                org: row.org,
            })
            .collect())
    }

    /// Whether the share was made here, with its tables.
    fn made(&self) -> bool {
        if !self.made.get() {
            self.made.set(
                self.count(
                    "SELECT COUNT(*) AS n FROM pragma_table_info('share')",
                    Vec::new(),
                )
                .is_ok_and(|n| n > 0),
            );
        }
        self.made.get()
    }

    fn share(&self) -> Api<Option<ShareRow>> {
        if !self.made() {
            return Ok(None);
        }
        Ok(self
            .sql
            .exec("SELECT name, ended FROM share WHERE id = 1", None)?
            .to_array::<ShareRow>()?
            .pop())
    }

    /// The share, if it's made and hasn't ended.
    fn open_share(&self) -> Api<ShareRow> {
        match self.share()? {
            Some(share) if share.ended != 0 => fail(410, "This shared channel has ended."),
            Some(share) => Ok(share),
            None => fail(404, "No such shared channel."),
        }
    }

    fn ended(&self) -> bool {
        self.share()
            .ok()
            .flatten()
            .is_some_and(|share| share.ended != 0)
    }

    fn seq_of(&self, id: &str) -> Api<Option<u64>> {
        Ok(self
            .sql
            .exec("SELECT seq AS n FROM events WHERE id = ?", vec![id.into()])?
            .to_array::<Count>()?
            .pop()
            .map(|row| row.n as u64))
    }

    fn count(&self, query: &str, bindings: Vec<SqlStorageValue>) -> Api<i64> {
        Ok(self.sql.exec(query, bindings)?.one::<Count>()?.n)
    }
}

/// A request's signature: an HMAC-SHA256, with `secret`, of its method,
/// path (with its query), time and body's SHA-256, each on its own line.
pub(crate) fn sign(secret: &str, method: &str, path: &str, at_ms: i64, body: &[u8]) -> String {
    let text = format!("{method}\n{path}\n{at_ms}\n{}", hex(&Sha256::digest(body)));
    hex(&crate::hmac_sha256(secret.as_bytes(), text.as_bytes()))
}

fn new_member_id() -> Api<String> {
    Ok(format!("m{}", random_hex(6)?))
}

fn hash(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// An organization's name, tidied, and needed.
fn org_name(org: &str) -> Api<String> {
    let org = one_line(org, MAX_ORG_CHARS);
    if org.is_empty() {
        return fail(400, "Say which organization this is.");
    }
    Ok(org)
}

fn tidy_author(author: &mut yaklet_protocol::connect::Author) {
    author.name = one_line(&author.name, MAX_NAME_CHARS);
    author.id = author.id.chars().take(64).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_cover_method_path_time_and_body() {
        let one = sign("secret", "POST", "/connect/shares/s1/events", 5, b"{}");
        assert_eq!(
            one,
            sign("secret", "POST", "/connect/shares/s1/events", 5, b"{}")
        );
        assert_ne!(
            one,
            sign("other", "POST", "/connect/shares/s1/events", 5, b"{}")
        );
        assert_ne!(
            one,
            sign("secret", "GET", "/connect/shares/s1/events", 5, b"{}")
        );
        assert_ne!(
            one,
            sign("secret", "POST", "/connect/shares/s2/events", 5, b"{}")
        );
        assert_ne!(
            one,
            sign("secret", "POST", "/connect/shares/s1/events", 6, b"{}")
        );
        assert_ne!(
            one,
            sign("secret", "POST", "/connect/shares/s1/events", 5, b"{ }")
        );
    }

    #[test]
    fn names_are_one_line_and_needed() {
        assert_eq!(one_line("  Acme\n Inc  ", 80), "Acme Inc");
        assert!(org_name(" \n ").is_err());
        assert_eq!(org_name("Acme  Inc").ok(), Some("Acme Inc".into()));
    }
}
