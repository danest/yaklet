//! Channels shared with other organizations' workspaces, on whatever server
//! each runs, through a Connect hub (see `docs/connect.md` and `hub.rs`).
//!
//! - **Owners and admins** share a channel, which makes a share at this
//!   server's hub (`CONNECT_HUB_URL`) and gives a link for the other
//!   organization, and join one with a link they're sent, which makes a
//!   private channel here.
//! - **What's said here goes to the hub** through `share_outbox`, in order,
//!   each message named by an event id of its own (`share_events`). What
//!   can't reach the hub waits for the next try.
//! - **What's said elsewhere comes from the hub,** over a WebSocket kept
//!   open while anyone's connected here, and asked for when it opens. Its
//!   people are people here too, marked with their organization and share
//!   (`external_org`, `external_share`), and they're never told anything.
//! - **The object calls itself** for whatever waits on a hub, so neither a
//!   socket opening nor a message sent waits for one.

use std::time::Duration;

use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use worker::wasm_bindgen::JsValue;
use worker::wasm_bindgen_futures::spawn_local;
use yaklet_protocol::api::{JoinShared, ShareChannel, ShareInvite, Shared};
use yaklet_protocol::connect::{
    Author, Event, Events, InviteMade, JoinShare, MAX_EVENTS_PAGE, NewShare, ShareJoined,
    ShareMade, ShareMember, What, invite_link, parse_invite,
};
use yaklet_protocol::{MAX_CHANNEL_NAME_CHARS, api::ApiError};

use super::*;
use crate::hub::sign;

/// How often a message from someone connected checks that every share is
/// live, in case this object was away from memory and lost its sockets.
const CHECK_LIVE_EVERY_MS: i64 = 30_000;
/// How long to wait before trying a hub again, after one failure, two, …
const RETRY_AFTER_SECS: [u64; 5] = [2, 5, 15, 30, 60];
/// Most events sent to hubs in one go, before looking for more.
const SEND_AT_ONCE: i64 = 100;
/// Who's from an organization this workspace hasn't heard the name of.
const SOMEWHERE_ELSE: &str = "another organization";

/// What a workspace keeps in memory about its hubs.
#[derive(Default)]
pub(super) struct Hubs {
    /// Each share's live socket to its hub.
    sockets: RefCell<HashMap<String, WebSocket>>,
    /// Opening them now.
    opening: Cell<bool>,
    /// A try at opening them again is waiting.
    retrying: Cell<bool>,
    /// Tries in a row that couldn't reach a hub.
    failures: Cell<u32>,
    /// Sending the outbox now, and whether more was queued meanwhile.
    sending: Cell<bool>,
    send_again: Cell<bool>,
    /// The shares being caught up, each with whether more was heard of
    /// meanwhile.
    catching_up: RefCell<HashMap<String, bool>>,
    /// When it last checked that every share's live.
    checked_at_ms: Cell<i64>,
}

#[derive(Deserialize)]
pub(super) struct ShareRow {
    share_id: String,
    hub: String,
    channel_id: String,
    member_id: String,
    secret_sealed: String,
    last_seq: i64,
    members: String,
    made_here: i64,
    ended: i64,
}

const SHARE_COLUMNS: &str =
    "share_id, hub, channel_id, member_id, secret_sealed, last_seq, members, made_here, ended";

impl ShareRow {
    /// The other workspaces in it.
    fn members(&self) -> Vec<ShareMember> {
        serde_json::from_str(&self.members).unwrap_or_default()
    }

    /// Their organizations, each once.
    fn orgs(&self) -> Vec<String> {
        let mut orgs: Vec<String> = Vec::new();
        for member in self.members() {
            if !orgs.contains(&member.org) {
                orgs.push(member.org);
            }
        }
        orgs
    }

    fn org_of(&self, member_id: &str) -> String {
        self.members()
            .into_iter()
            .find(|member| member.member_id == member_id)
            .map_or_else(|| SOMEWHERE_ELSE.to_string(), |member| member.org)
    }
}

#[derive(Deserialize)]
struct OutboxRow {
    id: i64,
    share_id: String,
    event: String,
}

#[derive(Deserialize)]
struct EventIdRow {
    event_id: String,
}

#[derive(Deserialize)]
struct AuthorIdRow {
    author_id: String,
}

/// Something a hub's event did here, to finish once they're all applied.
enum Applied {
    Posted(Channel, Message),
    Edited(Channel, Message),
}

impl Workspace {
    // --- What owners and admins do ---

    /// Shares a channel: makes a share at the hub, and gives a link to
    /// invite another organization's workspace with. A channel shared
    /// already gets another link, for one more.
    pub(super) async fn share_channel(
        &self,
        caller: &Identity,
        channel_id: &str,
        share: ShareChannel,
    ) -> Api<ShareInvite> {
        manages_shares(caller)?;
        let channel = self.writable_channel(channel_id, &caller.user_id)?;
        if channel.kind == ChannelKind::Direct {
            return fail(
                400,
                "Direct messages can’t be shared with another organization.",
            );
        }
        if let Some(share) = self.share_in(&channel.id)? {
            return self.new_invite(caller, &share.share_id).await;
        }
        let hub = self.hub_address()?;
        let new = NewShare {
            name: channel.name.clone(),
            org: share.org,
        };
        let made: ShareMade = self
            .hub_json(
                self.to_hub(&hub, Method::Post, "/connect/shares", Some(&new), None)
                    .await?,
            )
            .await?;
        if !plain_id(&made.share_id) || !plain_id(&made.member_id) {
            return fail(502, "The Connect hub answered with something odd.");
        }
        self.sql.exec(
            "INSERT INTO shares
                 (share_id, hub, channel_id, member_id, secret_sealed, made_here, created_at_ms)
             VALUES (?, ?, ?, ?, ?, 1, ?)",
            vec![
                made.share_id.clone().into(),
                hub.clone().into(),
                channel.id.clone().into(),
                made.member_id.clone().into(),
                self.seal(&secret_name(&made.share_id), &made.secret)?
                    .into(),
                now_ms().into(),
            ],
        )?;
        self.wake("live");
        Ok(ShareInvite {
            link: invite_link(&hub, &made.share_id, &made.invite),
            share_id: made.share_id,
        })
    }

    /// Another link for a shared channel, for one more organization.
    pub(super) async fn new_invite(&self, caller: &Identity, share_id: &str) -> Api<ShareInvite> {
        manages_shares(caller)?;
        let Some(share) = self.active_share(share_id)? else {
            return fail(404, "That channel isn’t shared.");
        };
        let path = format!("/connect/shares/{share_id}/invites");
        let response = self
            .to_hub(&share.hub, Method::Post, &path, None::<&()>, Some(&share))
            .await?;
        let made: InviteMade = self.hub_json(response).await?;
        Ok(ShareInvite {
            link: invite_link(&share.hub, share_id, &made.invite),
            share_id: share_id.to_string(),
        })
    }

    /// Joins a channel another organization shared, with the link it sent:
    /// the channel's made here, private, with whoever joined it in it.
    pub(super) async fn join_share(&self, caller: &Identity, join: JoinShared) -> Api<Channel> {
        manages_shares(caller)?;
        let Some((hub, share_id, code)) = parse_invite(&join.link) else {
            return fail(
                400,
                "That isn’t a link to a shared channel: one starts with yaklet-connect:",
            );
        };
        if !hub.starts_with("https://") && !self.trace {
            return fail(400, "A Connect hub’s address starts with https://.");
        }
        match self.share_row(&share_id)? {
            Some(share) if share.ended == 0 => {
                return fail(409, "This workspace is in that channel already.");
            }
            // Left before: what it knew of that share goes.
            Some(_) => self.forget_share(&share_id)?,
            None => {}
        }
        let path = format!("/connect/shares/{share_id}/join");
        let body = JoinShare {
            invite: code,
            org: join.org,
        };
        let joined: ShareJoined = self
            .hub_json(
                self.to_hub(&hub, Method::Post, &path, Some(&body), None)
                    .await?,
            )
            .await?;
        if !plain_id(&joined.member_id) {
            return fail(502, "The Connect hub answered with something odd.");
        }
        let name = self.free_channel_name(&joined.name)?;
        let channel_id = random_hex(8)?;
        self.insert_channel(
            &channel_id,
            ChannelKind::Private,
            &name,
            None,
            &caller.user_id,
        )?;
        self.add_member(&channel_id, &caller.user_id)?;
        let others: Vec<ShareMember> = joined
            .members
            .into_iter()
            .filter(|member| member.member_id != joined.member_id)
            .collect();
        self.sql.exec(
            "INSERT INTO shares
                 (share_id, hub, channel_id, member_id, secret_sealed, members, created_at_ms)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            vec![
                share_id.clone().into(),
                hub.into(),
                channel_id.clone().into(),
                joined.member_id.into(),
                self.seal(&secret_name(&share_id), &joined.secret)?.into(),
                to_json(&others)?.into(),
                now_ms().into(),
            ],
        )?;
        let channel = self.channel(&channel_id)?;
        self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        // Live, and with what was said since it was shared.
        self.wake("live");
        Ok(channel)
    }

    /// Stops sharing a channel, here: it leaves the hub's share, and keeps
    /// what was said as an ordinary channel.
    pub(super) async fn leave_share(&self, caller: &Identity, share_id: &str) -> Api<()> {
        manages_shares(caller)?;
        let Some(share) = self.active_share(share_id)? else {
            return fail(404, "That channel isn’t shared.");
        };
        let path = format!("/connect/shares/{share_id}/leave");
        let response = self
            .to_hub(&share.hub, Method::Post, &path, None::<&()>, Some(&share))
            .await?;
        // Gone from it already, or it's gone: left all the same.
        let status = response.status_code();
        if status >= 300 && !matches!(status, 401 | 403 | 404 | 410) {
            return Err(self.hub_failure(response).await);
        }
        self.end_share(share_id)
    }

    /// The channels shared here, for owners and admins.
    pub(super) fn shares(&self, caller: &Identity) -> Api<Vec<Shared>> {
        manages_shares(caller)?;
        let rows: Vec<ShareRow> = self
            .sql
            .exec(
                &format!(
                    "SELECT {SHARE_COLUMNS} FROM shares WHERE ended = 0 ORDER BY created_at_ms"
                ),
                None,
            )?
            .to_array()?;
        let sockets = self.hubs.sockets.borrow();
        rows.into_iter()
            .map(|row| {
                Ok(Shared {
                    unsent: self.count(
                        "SELECT COUNT(*) AS n FROM share_outbox WHERE share_id = ?",
                        vec![row.share_id.clone().into()],
                    )? as u32,
                    live: sockets.contains_key(&row.share_id),
                    orgs: row.orgs(),
                    made_here: row.made_here != 0,
                    share_id: row.share_id,
                    channel_id: row.channel_id,
                    hub: row.hub,
                })
            })
            .collect()
    }

    // --- Sending what's said here ---

    /// After a message is posted here: it goes to the hub too, if its
    /// channel's shared, unless it came from there.
    pub(super) fn relay_message(&self, channel: &Channel, message: &Message) -> Api<()> {
        let Some(share) = self.share_in(&channel.id)? else {
            return Ok(());
        };
        if self.is_external(&message.author_id)? {
            return Ok(());
        }
        // A reply to something said before it was shared goes on its own.
        let thread = match message.parent_id {
            Some(parent) => self.event_of(&share.share_id, parent)?,
            None => None,
        };
        let id = event_id(&share)?;
        self.sql.exec(
            "INSERT INTO share_events (share_id, event_id, message_id) VALUES (?, ?, ?)",
            vec![
                share.share_id.clone().into(),
                id.clone().into(),
                message.id.into(),
            ],
        )?;
        let what = What::Message {
            author: Author {
                id: message.author_id.clone(),
                name: message.author.clone(),
            },
            body: shared_body(message),
            thread,
        };
        self.queue(&share, id, what)
    }

    /// After `actor` changed a message here, or reacted to it: the hub
    /// hears, if its channel's shared and the hub has it.
    pub(super) fn relay_change(
        &self,
        channel: &Channel,
        message_id: i64,
        actor: &str,
        what: impl FnOnce(String) -> What,
    ) -> Api<()> {
        let Some(share) = self.share_in(&channel.id)? else {
            return Ok(());
        };
        if self.is_external(actor)? {
            return Ok(());
        }
        let Some(of) = self.event_of(&share.share_id, message_id)? else {
            return Ok(());
        };
        self.queue(&share, event_id(&share)?, what(of))
    }

    /// An author, as the hub hears of them.
    pub(super) fn author(&self, user_id: &str) -> Api<Author> {
        Ok(Author {
            id: user_id.to_string(),
            name: self
                .name_of(user_id)?
                .unwrap_or_else(|| "someone".to_string()),
        })
    }

    fn queue(&self, share: &ShareRow, id: String, what: What) -> Api<()> {
        let event = Event {
            seq: 0,
            id,
            member: String::new(),
            at_ms: 0,
            what,
        };
        self.sql.exec(
            "INSERT INTO share_outbox (share_id, event) VALUES (?, ?)",
            vec![share.share_id.clone().into(), to_json(&event)?.into()],
        )?;
        self.wake("send");
        Ok(())
    }

    /// Sends what's waiting, in order. A share whose hub can't be reached
    /// keeps its events for the next try; the others' go.
    async fn send_outbox(&self) -> Api<()> {
        if self.hubs.sending.replace(true) {
            self.hubs.send_again.set(true);
            return Ok(());
        }
        let sent = self.send_waiting().await;
        self.hubs.sending.set(false);
        sent
    }

    async fn send_waiting(&self) -> Api<()> {
        let mut stuck: HashSet<String> = HashSet::new();
        loop {
            self.hubs.send_again.set(false);
            let rows: Vec<OutboxRow> = self
                .sql
                .exec(
                    "SELECT id, share_id, event FROM share_outbox ORDER BY id LIMIT ?",
                    vec![SEND_AT_ONCE.into()],
                )?
                .to_array()?;
            let mut sent_any = false;
            for row in &rows {
                if stuck.contains(&row.share_id) {
                    continue;
                }
                let Some(share) = self.active_share(&row.share_id)? else {
                    self.unqueue(row.id)?;
                    continue;
                };
                let path = format!("/connect/shares/{}/events", share.share_id);
                let sent = self
                    .to_hub_raw(
                        &share.hub,
                        Method::Post,
                        &path,
                        row.event.as_bytes().to_vec(),
                        Some(&share),
                    )
                    .await;
                let status = match sent {
                    Ok(response) => response.status_code(),
                    Err(_) => 0,
                };
                match status {
                    200..=299 => {
                        self.unqueue(row.id)?;
                        sent_any = true;
                    }
                    // Not in it any more, or it's over.
                    403 | 410 => {
                        self.end_share(&share.share_id)?;
                        stuck.insert(share.share_id.clone());
                    }
                    // Wait: the hub's away, busy, or can't tell who this is
                    // just now.
                    0 | 401 | 404 | 429 | 500.. => {
                        stuck.insert(share.share_id.clone());
                    }
                    // Never will be taken.
                    _ => {
                        console_error!("a Connect hub refused an event ({status})");
                        self.unqueue(row.id)?;
                    }
                }
            }
            let more = rows.len() as i64 == SEND_AT_ONCE && sent_any;
            if !more && !self.hubs.send_again.get() {
                return Ok(());
            }
        }
    }

    fn unqueue(&self, id: i64) -> Api<()> {
        self.sql
            .exec("DELETE FROM share_outbox WHERE id = ?", vec![id.into()])?;
        Ok(())
    }

    // --- Staying live ---

    /// Has this object call itself at `internal/connect/{what}`, so whatever
    /// waits on a hub doesn't hold up what asked for it.
    pub(super) fn wake(&self, what: &str) {
        let Ok(Some(workspace)) = self.workspace_name() else {
            return;
        };
        let env = self.env.clone();
        let path = format!("internal/connect/{what}");
        spawn_local(async move {
            if let Err(error) = call_self(&env, &workspace, &path, None).await {
                console_error!("waking for Connect ({path}): {error}");
            }
        });
    }

    /// While anyone's connected: every share has its live socket, and what
    /// waits to be sent goes. Checked when someone connects, and now and
    /// then as they talk, in case this object was away from memory.
    pub(super) fn keep_live(&self) {
        let now = now_ms();
        if now - self.hubs.checked_at_ms.get() < CHECK_LIVE_EVERY_MS {
            return;
        }
        self.hubs.checked_at_ms.set(now);
        let open = self.hubs.sockets.borrow().len() as i64;
        let wanted = self
            .count(
                "SELECT COUNT(*) AS n FROM shares WHERE ended = 0",
                Vec::new(),
            )
            .unwrap_or(0);
        let waiting = self
            .count("SELECT COUNT(*) AS n FROM share_outbox", Vec::new())
            .unwrap_or(0);
        if open < wanted || waiting > 0 {
            self.wake("live");
        }
    }

    /// Someone connected: checks at once.
    pub(super) fn someone_connected(&self) {
        self.hubs.checked_at_ms.set(0);
        self.keep_live();
    }

    /// Closes the hubs' sockets once nobody's here but `leaving`, so the
    /// object can sleep.
    pub(super) fn quiet_if_alone(&self, leaving: Option<&WebSocket>) {
        if self.anyone_here(leaving) {
            return;
        }
        let sockets: Vec<WebSocket> = self
            .hubs
            .sockets
            .borrow_mut()
            .drain()
            .map(|(_, s)| s)
            .collect();
        for socket in sockets {
            let _ = socket.close(Some(1000), Some("away"));
        }
    }

    fn anyone_here(&self, leaving: Option<&WebSocket>) -> bool {
        self.state.get_websockets().iter().any(|socket| {
            let raw: &web_sys::WebSocket = socket.as_ref();
            raw.ready_state() == web_sys::WebSocket::OPEN
                && leaving.is_none_or(|leaving| raw != leaving.as_ref())
        })
    }

    /// What the object's calls to itself ask for.
    pub(super) async fn connect_call(
        &self,
        mut req: Request,
        what: &str,
        share_id: Option<&str>,
    ) -> Api<Response> {
        match (what, share_id) {
            ("live", None) => self.go_live().await?,
            ("send", None) => self.send_outbox().await?,
            ("frame", Some(share_id)) => {
                let bytes = read_body(&mut req).await?;
                self.hear(share_id, &bytes).await?;
            }
            ("dropped", Some(share_id)) => self.dropped(share_id).await?,
            _ => return fail(404, "not found"),
        }
        no_content()
    }

    /// Opens a live socket for each share that hasn't one, while anyone's
    /// here, asks for what it missed, and sends what's waiting.
    async fn go_live(&self) -> Api<()> {
        self.hubs.retrying.set(false);
        if !self.anyone_here(None) || self.hubs.opening.replace(true) {
            return Ok(());
        }
        let opened = self.open_sockets().await;
        self.hubs.opening.set(false);
        self.send_outbox().await?;
        opened
    }

    async fn open_sockets(&self) -> Api<()> {
        let shares: Vec<ShareRow> = self
            .sql
            .exec(
                &format!("SELECT {SHARE_COLUMNS} FROM shares WHERE ended = 0"),
                None,
            )?
            .to_array()?;
        let mut failed = false;
        for share in shares {
            if self.hubs.sockets.borrow().contains_key(&share.share_id) {
                continue;
            }
            match self.open_live(&share).await {
                Ok(()) => {}
                Err(Failure(403 | 410, _)) => {
                    self.end_share(&share.share_id)?;
                    continue;
                }
                Err(Failure(_, error)) => {
                    console_error!("opening a Connect hub's socket: {error}");
                    failed = true;
                }
            }
            if let Err(Failure(_, error)) = self.catch_up(&share.share_id).await {
                console_error!("catching up with a Connect hub: {error}");
                failed = true;
            }
        }
        if failed {
            self.retry_later();
        } else {
            self.hubs.failures.set(0);
        }
        Ok(())
    }

    async fn open_live(&self, share: &ShareRow) -> Api<()> {
        let path = format!("/connect/shares/{}/live", share.share_id);
        let request = self.hub_request(
            &share.hub,
            Method::Get,
            &path,
            Vec::new(),
            Some(share),
            true,
        )?;
        let response = Fetch::Request(request)
            .send()
            .await
            .map_err(|_| unreachable())?;
        if response.status_code() != 101 {
            return Err(self.hub_failure(response).await);
        }
        let Some(socket) = response.websocket() else {
            return fail(502, "The Connect hub didn’t open a socket.");
        };
        socket.accept()?;
        self.hubs
            .sockets
            .borrow_mut()
            .insert(share.share_id.clone(), socket.clone());
        if self.trace {
            console_log!("connect: live with {} for {}", share.hub, share.share_id);
        }
        self.listen(share.share_id.clone(), socket);
        Ok(())
    }

    /// Passes each event the hub sends on `socket` to this object, in turn,
    /// and says when it closes.
    fn listen(&self, share_id: String, socket: WebSocket) {
        let Ok(Some(workspace)) = self.workspace_name() else {
            return;
        };
        let env = self.env.clone();
        let trace = self.trace;
        spawn_local(async move {
            if let Ok(mut events) = socket.events() {
                while let Some(event) = events.next().await {
                    match event {
                        Ok(WebsocketEvent::Message(message)) => {
                            let Some(text) = message.text() else {
                                continue;
                            };
                            let path = format!("internal/connect/frame/{share_id}");
                            if let Err(error) = call_self(&env, &workspace, &path, Some(text)).await
                            {
                                console_error!("passing on a Connect event: {error}");
                            }
                        }
                        Ok(WebsocketEvent::Close(closed)) => {
                            if trace {
                                console_log!(
                                    "connect: {share_id}'s socket closed ({} {})",
                                    closed.code(),
                                    closed.reason()
                                );
                            }
                            break;
                        }
                        Err(error) => {
                            if trace {
                                console_log!("connect: {share_id}'s socket failed: {error}");
                            }
                            break;
                        }
                    }
                }
            }
            let path = format!("internal/connect/dropped/{share_id}");
            if let Err(error) = call_self(&env, &workspace, &path, None).await {
                console_error!("saying a Connect socket closed: {error}");
            }
        });
    }

    /// A hub's socket closed: unless this closed it, or it's been opened
    /// again since, it asks the hub at once what it missed, which says if
    /// the share has ended, and opens it again soon, while anyone's here.
    async fn dropped(&self, share_id: &str) -> Api<()> {
        {
            let mut sockets = self.hubs.sockets.borrow_mut();
            let Some(socket) = sockets.get(share_id) else {
                return Ok(());
            };
            let raw: &web_sys::WebSocket = socket.as_ref();
            if raw.ready_state() == web_sys::WebSocket::OPEN {
                return Ok(());
            }
            sockets.remove(share_id);
        }
        if !self.anyone_here(None) {
            return Ok(());
        }
        let caught_up = self.catch_up(share_id).await;
        if self.active_share(share_id)?.is_some() {
            self.retry_later();
        }
        caught_up
    }

    /// Tries the hubs again after a while: longer, the more tries in a row
    /// have failed.
    fn retry_later(&self) {
        if self.hubs.retrying.replace(true) {
            return;
        }
        let failures = self.hubs.failures.get();
        self.hubs.failures.set(failures.saturating_add(1));
        let wait = RETRY_AFTER_SECS[(failures as usize).min(RETRY_AFTER_SECS.len() - 1)];
        if self.trace {
            console_log!("connect: trying the hubs again in {wait}s");
        }
        let Ok(Some(workspace)) = self.workspace_name() else {
            return;
        };
        let env = self.env.clone();
        spawn_local(async move {
            Delay::from(Duration::from_secs(wait)).await;
            if let Err(error) = call_self(&env, &workspace, "internal/connect/live", None).await {
                console_error!("trying a Connect hub again: {error}");
            }
        });
    }

    // --- Hearing what's said elsewhere ---

    /// An event from a hub's socket: applied if it's the next, or, if some
    /// were missed, after them.
    async fn hear(&self, share_id: &str, bytes: &[u8]) -> Api<()> {
        let Ok(event) = serde_json::from_slice::<Event>(bytes) else {
            return Ok(());
        };
        let Some(share) = self.active_share(share_id)? else {
            return Ok(());
        };
        let last = share.last_seq.max(0) as u64;
        if event.seq <= last {
            return Ok(());
        }
        if event.seq > last + 1 || self.hubs.catching_up.borrow().contains_key(share_id) {
            return self.catch_up(share_id).await;
        }
        self.apply(share_id, vec![event]).await
    }

    /// Asks the hub for every event since the last applied, and applies
    /// them, until there are no more.
    async fn catch_up(&self, share_id: &str) -> Api<()> {
        {
            let mut catching_up = self.hubs.catching_up.borrow_mut();
            if let Some(again) = catching_up.get_mut(share_id) {
                *again = true;
                return Ok(());
            }
            catching_up.insert(share_id.to_string(), false);
        }
        let caught_up = self.catch_up_now(share_id).await;
        self.hubs.catching_up.borrow_mut().remove(share_id);
        caught_up
    }

    async fn catch_up_now(&self, share_id: &str) -> Api<()> {
        loop {
            let Some(share) = self.active_share(share_id)? else {
                return Ok(());
            };
            if let Some(again) = self.hubs.catching_up.borrow_mut().get_mut(share_id) {
                *again = false;
            }
            let path = format!("/connect/shares/{share_id}/events?after={}", share.last_seq);
            let response = self
                .to_hub(&share.hub, Method::Get, &path, None::<&()>, Some(&share))
                .await?;
            match response.status_code() {
                403 | 410 => return self.end_share(share_id),
                300.. => return Err(self.hub_failure(response).await),
                _ => {}
            }
            let mut response = response;
            let page: Events = response
                .json()
                .await
                .map_err(|_| Failure(502, "The Connect hub answered with something odd.".into()))?;
            let full = page.events.len() >= MAX_EVENTS_PAGE;
            self.apply(share_id, page.events).await?;
            if let Some(share) = self.active_share(share_id)? {
                self.set_members(&share, page.members)?;
            }
            if page.ended {
                return self.end_share(share_id);
            }
            let again = self
                .hubs
                .catching_up
                .borrow()
                .get(share_id)
                .copied()
                .unwrap_or(false);
            if !full && !again {
                return Ok(());
            }
        }
    }

    /// Applies a hub's events here, in order, each once: what other
    /// workspaces said and did. This workspace's own come back too, and
    /// are only counted.
    async fn apply(&self, share_id: &str, events: Vec<Event>) -> Api<()> {
        let mut applied: Vec<Applied> = Vec::new();
        for event in events {
            // Read again each time: another call may have applied it.
            let Some(share) = self.active_share(share_id)? else {
                break;
            };
            if event.seq as i64 <= share.last_seq {
                continue;
            }
            self.sql.exec(
                "UPDATE shares SET last_seq = ? WHERE share_id = ?",
                vec![(event.seq as i64).into(), share_id.into()],
            )?;
            if event.member == share.member_id {
                continue;
            }
            match self.apply_one(&share, event).await {
                Ok(Some(done)) => applied.push(done),
                Ok(None) => {}
                Err(Failure(_, error)) => console_error!("applying a Connect event: {error}"),
            }
        }
        // Then, as for a message said here: emails, and links' previews.
        for done in applied {
            let (channel, message, posted) = match done {
                Applied::Posted(channel, message) => (channel, message, true),
                Applied::Edited(channel, message) => (channel, message, false),
            };
            if posted && let Err(Failure(_, error)) = self.plan_emails(&channel, &message).await {
                console_error!("planning emails about a shared message: {error}");
            }
            if let Err(Failure(_, error)) = self.add_previews(&channel, &message).await {
                console_error!("previewing a shared message's links: {error}");
            }
        }
        Ok(())
    }

    async fn apply_one(&self, share: &ShareRow, event: Event) -> Api<Option<Applied>> {
        let member = event.member.as_str();
        // Only its sender changes a message: ids start with their member's.
        let sent_by_member = |of: &str| {
            of.strip_prefix(member)
                .is_some_and(|rest| rest.starts_with(':'))
        };
        match event.what {
            What::Message {
                author,
                body,
                thread,
            } => {
                if self.message_of(&share.share_id, &event.id)?.is_some() {
                    return Ok(None);
                }
                let author_id = self.external_person(share, member, &author)?;
                let parent_id = match thread {
                    Some(thread) => self.thread_start(share, &thread)?,
                    None => None,
                };
                let posting = Posting {
                    channel_id: &share.channel_id,
                    body: &body,
                    image_ids: &[],
                    file_ids: &[],
                    client_id: None,
                    parent_id,
                    agent: None,
                };
                let Some((channel, message)) = self.post(None, &author_id, posting)? else {
                    return Ok(None);
                };
                self.sql.exec(
                    "INSERT OR IGNORE INTO share_events (share_id, event_id, message_id)
                     VALUES (?, ?, ?)",
                    vec![
                        share.share_id.clone().into(),
                        event.id.into(),
                        message.id.into(),
                    ],
                )?;
                Ok(Some(Applied::Posted(channel, message)))
            }
            What::Edit { of, body } if sent_by_member(&of) => {
                let Some((message_id, author_id)) = self.shared_message(share, &of)? else {
                    return Ok(None);
                };
                Ok(self
                    .edit(&author_id, &share.channel_id, message_id, &body)
                    .await?
                    .map(|(channel, message)| Applied::Edited(channel, message)))
            }
            What::Delete { of } if sent_by_member(&of) => {
                if let Some((message_id, author_id)) = self.shared_message(share, &of)? {
                    self.delete(&author_id, &share.channel_id, message_id)
                        .await?;
                }
                Ok(None)
            }
            What::React { of, author, emoji } => {
                self.apply_reaction(share, member, &of, &author, &emoji, true)?;
                Ok(None)
            }
            What::Unreact { of, author, emoji } => {
                self.apply_reaction(share, member, &of, &author, &emoji, false)?;
                Ok(None)
            }
            What::Joined { org } => {
                let mut members = share.members();
                if !members.iter().any(|known| known.member_id == member) {
                    members.push(ShareMember {
                        member_id: member.to_string(),
                        org,
                    });
                }
                self.set_members(share, members)?;
                Ok(None)
            }
            What::Left { .. } => {
                let mut members = share.members();
                members.retain(|known| known.member_id != member);
                self.set_members(share, members)?;
                Ok(None)
            }
            // Someone else's message, which only its sender changes.
            What::Edit { .. } | What::Delete { .. } => Ok(None),
        }
    }
}

impl Workspace {
    // --- The people and messages of shares ---

    /// Someone from another workspace, as a person here: made, or renamed,
    /// when they're heard from, and in the channel if it's private.
    fn external_person(&self, share: &ShareRow, member: &str, author: &Author) -> Api<String> {
        let user_id = external_id(&share.share_id, member, &author.id);
        let org = share.org_of(member);
        let name = match author.name.trim() {
            "" => "someone",
            name => name,
        };
        let known = self.person_row(&user_id)?;
        let changed = known.as_ref().is_none_or(|row| {
            row.name != name || row.external_org.as_deref() != Some(org.as_str())
        });
        if changed {
            self.sql.exec(
                "INSERT INTO people (user_id, name, role, read_since, external_org, external_share)
                 VALUES (?1, ?2, 'member', (SELECT COALESCE(MAX(id), 0) FROM messages), ?3, ?4)
                 ON CONFLICT (user_id) DO UPDATE SET name = excluded.name,
                     external_org = excluded.external_org",
                vec![
                    user_id.clone().into(),
                    name.into(),
                    org.into(),
                    share.share_id.clone().into(),
                ],
            )?;
            self.tell_about(&user_id)?;
        }
        let channel = self.channel(&share.channel_id)?;
        if channel.kind == ChannelKind::Private && !channel.member_ids.contains(&user_id) {
            self.add_member(&channel.id, &user_id)?;
            let channel = self.channel(&channel.id)?;
            self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        }
        Ok(user_id)
    }

    fn apply_reaction(
        &self,
        share: &ShareRow,
        member: &str,
        of: &str,
        author: &Author,
        emoji: &str,
        on: bool,
    ) -> Api<()> {
        let Some((message_id, _)) = self.shared_message(share, of)? else {
            return Ok(());
        };
        let user_id = self.external_person(share, member, author)?;
        self.react(&user_id, &share.channel_id, message_id, emoji, on)
    }

    /// The message a reply's thread starts with, if it's here and starts
    /// one.
    fn thread_start(&self, share: &ShareRow, thread: &str) -> Api<Option<i64>> {
        let Some(parent) = self.message_of(&share.share_id, thread)? else {
            return Ok(None);
        };
        let starts = self.count(
            "SELECT COUNT(*) AS n FROM messages WHERE id = ? AND channel_id = ? AND parent_id IS NULL",
            vec![parent.into(), share.channel_id.clone().into()],
        )?;
        Ok((starts > 0).then_some(parent))
    }

    /// The message an event named, here, and who sent it.
    fn shared_message(&self, share: &ShareRow, event_id: &str) -> Api<Option<(i64, String)>> {
        let Some(message_id) = self.message_of(&share.share_id, event_id)? else {
            return Ok(None);
        };
        Ok(self
            .sql
            .exec(
                "SELECT author_id FROM messages WHERE id = ? AND channel_id = ?",
                vec![message_id.into(), share.channel_id.clone().into()],
            )?
            .to_array::<AuthorIdRow>()?
            .pop()
            .map(|row| (message_id, row.author_id)))
    }

    fn message_of(&self, share_id: &str, event_id: &str) -> Api<Option<i64>> {
        Ok(self
            .sql
            .exec(
                "SELECT message_id AS n FROM share_events WHERE share_id = ? AND event_id = ?",
                vec![share_id.into(), event_id.into()],
            )?
            .to_array::<Count>()?
            .pop()
            .map(|row| row.n))
    }

    fn event_of(&self, share_id: &str, message_id: i64) -> Api<Option<String>> {
        Ok(self
            .sql
            .exec(
                "SELECT event_id FROM share_events WHERE share_id = ? AND message_id = ?",
                vec![share_id.into(), message_id.into()],
            )?
            .to_array::<EventIdRow>()?
            .pop()
            .map(|row| row.event_id))
    }

    /// Whether someone is from another workspace.
    pub(super) fn is_external(&self, user_id: &str) -> Api<bool> {
        Ok(self.count(
            "SELECT COUNT(*) AS n FROM people WHERE user_id = ? AND external_share IS NOT NULL",
            vec![user_id.into()],
        )? > 0)
    }

    /// People from other workspaces who aren't in `channel_id`'s share, so
    /// can't be mentioned there.
    pub(super) fn external_elsewhere(&self, channel_id: &str) -> Api<HashSet<String>> {
        Ok(self
            .sql
            .exec(
                "SELECT user_id FROM people WHERE external_share IS NOT NULL
                 AND external_share NOT IN
                     (SELECT share_id FROM shares WHERE channel_id = ? AND ended = 0)",
                vec![channel_id.into()],
            )?
            .to_array::<UserIdRow>()?
            .into_iter()
            .map(|row| row.user_id)
            .collect())
    }

    // --- Shares ---

    fn share_row(&self, share_id: &str) -> Api<Option<ShareRow>> {
        Ok(self
            .sql
            .exec(
                &format!("SELECT {SHARE_COLUMNS} FROM shares WHERE share_id = ?"),
                vec![share_id.into()],
            )?
            .to_array()?
            .pop())
    }

    fn active_share(&self, share_id: &str) -> Api<Option<ShareRow>> {
        Ok(self.share_row(share_id)?.filter(|share| share.ended == 0))
    }

    /// The share a channel's in, if it's shared.
    pub(super) fn share_in(&self, channel_id: &str) -> Api<Option<ShareRow>> {
        Ok(self
            .sql
            .exec(
                &format!("SELECT {SHARE_COLUMNS} FROM shares WHERE channel_id = ? AND ended = 0"),
                vec![channel_id.into()],
            )?
            .to_array()?
            .pop())
    }

    /// The other workspaces in a share now; its channel's people hear, if
    /// that's news.
    fn set_members(&self, share: &ShareRow, members: Vec<ShareMember>) -> Api<()> {
        let others: Vec<ShareMember> = members
            .into_iter()
            .filter(|member| member.member_id != share.member_id)
            .collect();
        let others = to_json(&others)?;
        if others == share.members {
            return Ok(());
        }
        self.sql.exec(
            "UPDATE shares SET members = ? WHERE share_id = ?",
            vec![others.into(), share.share_id.clone().into()],
        )?;
        self.tell_channel(&share.channel_id)
    }

    /// A share's over here: this workspace left it, or it ended. Its
    /// channel stays, with what was said, as an ordinary one; the people
    /// from elsewhere stay among its people, for their names, but leave it.
    fn end_share(&self, share_id: &str) -> Api<()> {
        let Some(share) = self.active_share(share_id)? else {
            return Ok(());
        };
        self.sql.exec(
            "UPDATE shares SET ended = 1 WHERE share_id = ?",
            vec![share_id.into()],
        )?;
        self.sql.exec(
            "DELETE FROM share_outbox WHERE share_id = ?",
            vec![share_id.into()],
        )?;
        if let Some(socket) = self.hubs.sockets.borrow_mut().remove(share_id) {
            let _ = socket.close(Some(1000), Some("left"));
        }
        self.sql.exec(
            "DELETE FROM channel_members WHERE channel_id = ?
             AND user_id IN (SELECT user_id FROM people WHERE external_share = ?)",
            vec![share.channel_id.clone().into(), share_id.into()],
        )?;
        self.tell_channel(&share.channel_id)
    }

    /// Forgets a share this workspace left, to join it again.
    fn forget_share(&self, share_id: &str) -> Api<()> {
        for table in ["shares", "share_events", "share_outbox"] {
            self.sql.exec(
                &format!("DELETE FROM {table} WHERE share_id = ?"),
                vec![share_id.into()],
            )?;
        }
        Ok(())
    }

    fn tell_channel(&self, channel_id: &str) -> Api<()> {
        let channel = self.channel(channel_id)?;
        self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        Ok(())
    }

    /// A free name for a shared channel joined here: its own, or with a
    /// number after it.
    fn free_channel_name(&self, wanted: &str) -> Api<String> {
        let name = channel_name(wanted).unwrap_or_else(|_| "shared".to_string());
        for n in 1..100 {
            let candidate = if n == 1 {
                name.clone()
            } else {
                let suffix = format!("-{n}");
                let room = MAX_CHANNEL_NAME_CHARS - suffix.len();
                format!(
                    "{}{suffix}",
                    name.chars()
                        .take(room)
                        .collect::<String>()
                        .trim_end_matches('-')
                )
            };
            let taken = self.count(
                "SELECT COUNT(*) AS n FROM channels WHERE kind != 'direct' AND name = ?",
                vec![candidate.clone().into()],
            )?;
            if taken == 0 {
                return Ok(candidate);
            }
        }
        fail(409, "There are too many channels with that name here.")
    }

    // --- Talking to hubs ---

    /// This server's hub, where its channels are shared.
    fn hub_address(&self) -> Api<String> {
        let hub = self
            .env
            .var("CONNECT_HUB_URL")
            .map(|value| value.to_string())
            .unwrap_or_default();
        let hub = hub.trim().trim_end_matches('/');
        if hub.starts_with("https://") || (self.trace && hub.starts_with("http://")) {
            return Ok(hub.to_string());
        }
        fail(
            503,
            "This server has no Connect hub to share channels through: whoever runs it sets CONNECT_HUB_URL.",
        )
    }

    /// Calls a hub, with `body` as JSON, signed as this workspace's member
    /// of `share`, if there's one.
    async fn to_hub<T: serde::Serialize>(
        &self,
        hub: &str,
        method: Method,
        path: &str,
        body: Option<&T>,
        share: Option<&ShareRow>,
    ) -> Api<Response> {
        let bytes = match body {
            Some(body) => to_json(body)?.into_bytes(),
            None => Vec::new(),
        };
        self.to_hub_raw(hub, method, path, bytes, share).await
    }

    async fn to_hub_raw(
        &self,
        hub: &str,
        method: Method,
        path: &str,
        body: Vec<u8>,
        share: Option<&ShareRow>,
    ) -> Api<Response> {
        let request = self.hub_request(hub, method, path, body, share, false)?;
        Fetch::Request(request).send().await.map_err(|error| {
            console_error!("reaching a Connect hub: {error}");
            unreachable()
        })
    }

    fn hub_request(
        &self,
        hub: &str,
        method: Method,
        path: &str,
        body: Vec<u8>,
        share: Option<&ShareRow>,
        websocket: bool,
    ) -> Api<Request> {
        let url = format!("{hub}{path}");
        let headers = Headers::new();
        if !body.is_empty() {
            headers.set("Content-Type", "application/json")?;
        }
        if websocket {
            headers.set("Upgrade", "websocket")?;
        }
        if let Some(share) = share {
            let secret = vault::open(
                &self.vault_cipher()?,
                &secret_name(&share.share_id),
                &share.secret_sealed,
            )?;
            let parsed =
                Url::parse(&url).map_err(|_| Failure(500, "A hub’s address is wrong.".into()))?;
            let signed_path = match parsed.query() {
                Some(query) => format!("{}?{query}", parsed.path()),
                None => parsed.path().to_string(),
            };
            let at = now_ms();
            headers.set("X-Connect-Member", &share.member_id)?;
            headers.set("X-Connect-Time", &at.to_string())?;
            headers.set(
                "X-Connect-Signature",
                &sign(&secret, method.as_ref(), &signed_path, at, &body),
            )?;
        }
        let mut init = RequestInit::new();
        init.with_method(method).with_headers(headers);
        if !body.is_empty() {
            init.with_body(Some(js_sys::Uint8Array::from(body.as_slice()).into()));
        }
        Ok(Request::new_with_init(&url, &init)?)
    }

    async fn hub_json<T: serde::de::DeserializeOwned>(&self, mut response: Response) -> Api<T> {
        if response.status_code() >= 300 {
            return Err(self.hub_failure(response).await);
        }
        response
            .json()
            .await
            .map_err(|_| Failure(502, "The Connect hub answered with something odd.".into()))
    }

    /// What a hub refused, as it said why.
    async fn hub_failure(&self, mut response: Response) -> Failure {
        let status = response.status_code();
        let said = response
            .json::<ApiError>()
            .await
            .map(|error| error.error)
            .unwrap_or_default();
        match status {
            400..=499 if !said.is_empty() => Failure(status, said),
            _ => {
                console_error!("a Connect hub answered {status}: {said}");
                unreachable()
            }
        }
    }
}

fn manages_shares(caller: &Identity) -> Api<()> {
    if caller.guest || !caller.role.unwrap_or_default().manages_people() {
        return fail(
            403,
            "Only owners and admins share channels with other organizations.",
        );
    }
    Ok(())
}

fn unreachable() -> Failure {
    Failure(
        502,
        "The Connect hub can’t be reached just now. Try again soon.".to_string(),
    )
}

/// An id from a hub, safe to keep and put in a path.
fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// What a share's secret is sealed as, in the vault's way.
fn secret_name(share_id: &str) -> String {
    format!("connect:{share_id}")
}

/// A new event's id: the workspace's member id, then one of its own.
fn event_id(share: &ShareRow) -> Api<String> {
    Ok(format!("{}:{}", share.member_id, random_hex(8)?))
}

/// Someone from another workspace's id here: the same for the same person,
/// in the same share, from the same workspace.
fn external_id(share_id: &str, member: &str, author_id: &str) -> String {
    let digest = Sha256::new()
        .chain_update(share_id.as_bytes())
        .chain_update(b"\0")
        .chain_update(member.as_bytes())
        .chain_update(b"\0")
        .chain_update(author_id.as_bytes())
        .finalize();
    format!("x{}", &hex(&digest)[..23])
}

/// A message's text as other workspaces get it: their files stay here, so
/// it says there were some.
pub(super) fn shared_body(message: &Message) -> String {
    with_files(&message.body, message.images.len() + message.files.len())
}

fn with_files(body: &str, files: usize) -> String {
    let note = match files {
        0 => return body.to_string(),
        1 => "[1 file, not shared]".to_string(),
        n => format!("[{n} files, not shared]"),
    };
    if body.is_empty() {
        note
    } else {
        format!("{body}\n{note}")
    }
}

fn to_json<T: serde::Serialize>(value: &T) -> Api<String> {
    serde_json::to_string(value).map_err(|error| Failure(500, error.to_string()))
}

/// Calls this workspace's own object, as a request of its own.
async fn call_self(env: &Env, workspace: &str, path: &str, body: Option<String>) -> Result<()> {
    let mut init = RequestInit::new();
    init.with_method(Method::Post);
    if let Some(body) = body {
        init.with_body(Some(JsValue::from_str(&body)));
    }
    let response = env
        .durable_object("WORKSPACE")?
        .get_by_name(workspace)?
        .fetch_with_request(Request::new_with_init(
            &format!("https://workspace/{path}"),
            &init,
        )?)
        .await?;
    match response.status_code() {
        200..=299 => Ok(()),
        status => Err(Error::RustError(format!("answered {status}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_from_elsewhere_have_ids_of_their_own() {
        let one = external_id("s1", "m1", "u1");
        assert_eq!(one, external_id("s1", "m1", "u1"));
        assert_ne!(one, external_id("s1", "m2", "u1"));
        assert_ne!(one, external_id("s2", "m1", "u1"));
        assert!(one.starts_with('x') && one.len() == 24 && plain_id(&one));
    }

    #[test]
    fn files_stay_but_are_mentioned() {
        assert_eq!(with_files("Here", 0), "Here");
        assert_eq!(with_files("Here", 1), "Here\n[1 file, not shared]");
        assert_eq!(with_files("", 2), "[2 files, not shared]");
    }
}
