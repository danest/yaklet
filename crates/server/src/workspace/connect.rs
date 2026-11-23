//! Channels shared with other organizations' workspaces, on whatever server
//! each runs, through a Connect hub (see `docs/connect.md` and `hub.rs`).
//!
//! - **Owners and admins** share a channel, which makes a share at this
//!   server's hub (`CONNECT_HUB_URL`) and gives a link for the other
//!   organization, and join one with a link they're sent, which makes a
//!   private channel here. Stopping always works here, hub or no hub.
//! - **What's said here goes to the hub** through `share_outbox`, in order,
//!   each message named by an event id of its own (`share_events`). What
//!   can't reach a hub waits, and is tried again a little later each time.
//! - **What's said elsewhere comes from the hub,** over a WebSocket kept
//!   open while anyone's connected here, and asked for when it opens. Its
//!   people are people here too, marked with their organization and share
//!   (`external_org`, `external_share`): seen only by those who see the
//!   channel, in it alone, and never told anything.
//! - **A hub is someone else's server,** so what it says is read with a
//!   limit, tidied, and kept to the shared channel.
//! - **The object calls itself** for whatever waits on a hub, so neither a
//!   socket opening nor a message sent waits for one. A hub on this same
//!   server is called directly, not over the internet.

use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use worker::wasm_bindgen::JsValue;
use worker::wasm_bindgen_futures::spawn_local;
use yaklet_protocol::api::{JoinShared, ShareChannel, ShareInvite, Shared};
use yaklet_protocol::connect::{
    Author, EVENTS_KEPT_MS, Event, Events, InviteMade, JoinShare, MAX_ORG_CHARS, NewShare,
    ShareJoined, ShareMade, ShareMember, What, invite_link, is_hub_address, parse_invite,
};
use yaklet_protocol::{MAX_CHANNEL_NAME_CHARS, api::ApiError, one_line, plain_id};

use super::*;
use crate::hub::sign;

/// How often a message from someone connected checks that every share is
/// live, in case this object was away from memory and lost its sockets.
const CHECK_LIVE_EVERY_MS: i64 = 30_000;
/// How long to wait before trying the hubs again, after one failure, two, …
const RETRY_AFTER_MS: [i64; 5] = [2_000, 5_000, 15_000, 30_000, 60_000];
/// With nobody here, after this many tries in a row, how long to wait
/// between the next, for what's still to be sent.
const RETRIES_ALONE: u32 = 8;
const RETRY_ALONE_MS: i64 = 10 * 60_000;
/// Most of a share's events sent to its hub in one go.
const SEND_AT_ONCE: i64 = 50;
/// Most pages of events one catch-up asks for; a gap asks again.
const CATCH_UP_PAGES: usize = 20;
/// The most a hub's answer is read: a page of events, or anything else.
const MOST_PAGE_BYTES: usize = 4 * 1024 * 1024;
const MOST_ANSWER_BYTES: usize = 64 * 1024;
/// Most other workspaces a share's kept with.
const MOST_MEMBERS: usize = 50;
/// Most people from elsewhere a share makes here; past that, anyone else
/// is one person, so a hub can't fill this workspace with them.
const MOST_PEOPLE: i64 = 2_000;
/// Who's from an organization this workspace hasn't heard the name of.
const SOMEWHERE_ELSE: &str = "another organization";

/// What a workspace keeps in memory about its hubs.
#[derive(Default)]
pub(super) struct Hubs {
    /// Each share's live socket to its hub.
    sockets: RefCell<HashMap<String, WebSocket>>,
    /// Opening them now, and whether to look again once done.
    opening: Cell<bool>,
    open_again: Cell<bool>,
    /// A try at the hubs again is waiting.
    retrying: Cell<bool>,
    /// Sending the outbox now, and whether more was queued meanwhile.
    sending: Cell<bool>,
    send_again: Cell<bool>,
    /// The shares being caught up, each with whether more was heard of
    /// meanwhile.
    catching_up: RefCell<HashMap<String, bool>>,
    /// Channels being shared and shares being joined just now, so doing
    /// it twice at once can't make two.
    busy: RefCell<HashSet<String>>,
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
    former_members: String,
    made_here: i64,
    ended: i64,
}

const SHARE_COLUMNS: &str = "share_id, hub, channel_id, member_id, secret_sealed, last_seq,
    members, former_members, made_here, ended";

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

    /// Whether an event came from this workspace: as its member now, or
    /// before it left and joined again.
    fn ours(&self, member_id: &str) -> bool {
        member_id == self.member_id
            || serde_json::from_str::<Vec<String>>(&self.former_members)
                .is_ok_and(|former| former.iter().any(|id| id == member_id))
    }
}

/// How a request is signed as a member of a share.
struct Signer {
    member_id: String,
    secret: String,
}

#[derive(Deserialize)]
struct OutboxRow {
    id: i64,
    event: String,
}

#[derive(Deserialize)]
struct ShareIdRow {
    share_id: String,
}

#[derive(Deserialize)]
struct EventIdRow {
    event_id: String,
}

#[derive(Deserialize)]
struct AuthorIdRow {
    author_id: String,
}

#[derive(Deserialize)]
struct ExternalRow {
    user_id: String,
    channel_id: String,
}

/// Something a hub's event did here, to finish once they're all applied.
enum Applied {
    Posted(Channel, Message),
    Edited(Channel, Message),
}

/// What became of a share's waiting events.
enum Sent {
    /// All gone, or let go of.
    All,
    /// Some wait for its hub.
    Waiting,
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
        if channel.is_general() {
            return fail(
                400,
                "#general is everyone’s here, so it can’t be shared. Share another channel.",
            );
        }
        if let Some(share) = self.share_in(&channel.id)? {
            return self.new_invite(caller, &share.share_id).await;
        }
        let hub = self.hub_address()?;
        let _busy = self.busy(&channel.id, "That channel is being shared just now.")?;
        let new = NewShare {
            name: channel.name.clone(),
            org: share.org,
        };
        let made: ShareMade = self
            .hub_json(
                self.to_hub(&hub, Method::Post, "/connect/shares", Some(&new), None)
                    .await?,
                MOST_ANSWER_BYTES,
            )
            .await?;
        if !plain_id(&made.share_id) || !plain_id(&made.member_id) || !plain_id(&made.invite) {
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
        let share = self.managed_share(caller, share_id, false)?;
        let path = format!("/connect/shares/{share_id}/invites");
        let signer = self.signer(&share)?;
        let response = self
            .to_hub(&share.hub, Method::Post, &path, None::<&()>, Some(&signer))
            .await?;
        let made: InviteMade = self.hub_json(response, MOST_ANSWER_BYTES).await?;
        if !plain_id(&made.invite) {
            return fail(502, "The Connect hub answered with something odd.");
        }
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
        let earlier = self.share_row(&share_id)?;
        if earlier.as_ref().is_some_and(|share| share.ended == 0) {
            return fail(409, "This workspace is in that channel already.");
        }
        let _busy = self.busy(&share_id, "That channel is being joined just now.")?;
        let path = format!("/connect/shares/{share_id}/join");
        let body = JoinShare {
            invite: code,
            org: join.org,
        };
        let joined: ShareJoined = self
            .hub_json(
                self.to_hub(&hub, Method::Post, &path, Some(&body), None)
                    .await?,
                MOST_ANSWER_BYTES,
            )
            .await?;
        if !plain_id(&joined.member_id) {
            return fail(502, "The Connect hub answered with something odd.");
        }
        let signer = Signer {
            member_id: joined.member_id.clone(),
            secret: joined.secret.clone(),
        };
        match self.keep_joined(caller, &hub, &share_id, earlier, joined) {
            Ok(channel) => {
                self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
                // Live, and with what was said since it was shared.
                self.wake("live");
                Ok(channel)
            }
            // Joined at the hub but not here: it's left again, so the
            // share doesn't keep a member that isn't there.
            Err(failure) => {
                let path = format!("/connect/shares/{share_id}/leave");
                if let Err(Failure(_, error)) = self
                    .to_hub(&hub, Method::Post, &path, None::<&()>, Some(&signer))
                    .await
                {
                    console_error!("leaving a share that couldn't be kept: {error}");
                }
                Err(failure)
            }
        }
    }

    /// Makes the channel for a share just joined, and keeps the share. One
    /// this workspace left before keeps its place, so what it said then
    /// isn't heard again as someone else's. A step that fails takes back
    /// those before it.
    fn keep_joined(
        &self,
        caller: &Identity,
        hub: &str,
        share_id: &str,
        earlier: Option<ShareRow>,
        joined: ShareJoined,
    ) -> Api<Channel> {
        let (last_seq, former) = match &earlier {
            Some(share) => {
                let mut former: Vec<String> =
                    serde_json::from_str(&share.former_members).unwrap_or_default();
                former.push(share.member_id.clone());
                (share.last_seq, former)
            }
            None => (0, Vec::new()),
        };
        let secret = self.seal(&secret_name(share_id), &joined.secret)?;
        let name = self.free_channel_name(&joined.name)?;
        // Not this workspace, as it is now or was before.
        let mut others = tidy_members(joined.members, &joined.member_id);
        others.retain(|member| !former.contains(&member.member_id));
        let others = to_json(&others)?;
        let former = to_json(&former)?;
        let channel_id = random_hex(8)?;
        let kept = || -> Api<()> {
            self.insert_channel(
                &channel_id,
                ChannelKind::Private,
                &name,
                None,
                &caller.user_id,
            )?;
            self.add_member(&channel_id, &caller.user_id)?;
            // One step, in place of the one left before.
            self.sql.exec(
                "INSERT OR REPLACE INTO shares
                     (share_id, hub, channel_id, member_id, secret_sealed, last_seq, members,
                      former_members, created_at_ms)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                vec![
                    share_id.into(),
                    hub.into(),
                    channel_id.clone().into(),
                    joined.member_id.into(),
                    secret.into(),
                    last_seq.into(),
                    others.into(),
                    former.into(),
                    now_ms().into(),
                ],
            )?;
            Ok(())
        };
        if let Err(failure) = kept() {
            for table in ["channel_members WHERE channel_id", "channels WHERE id"] {
                let _ = self.sql.exec(
                    &format!("DELETE FROM {table} = ?"),
                    vec![channel_id.clone().into()],
                );
            }
            return Err(failure);
        }
        // What was waiting to be sent, or matched, before it left.
        if earlier.is_some() {
            for table in ["share_events", "share_outbox"] {
                self.sql.exec(
                    &format!("DELETE FROM {table} WHERE share_id = ?"),
                    vec![share_id.into()],
                )?;
            }
        }
        self.channel(&channel_id)
    }

    /// Stops sharing a channel, here: it leaves the hub's share, and keeps
    /// what was said as an ordinary channel. If the hub can't be told, it's
    /// stopped here all the same, and the hub's told later.
    pub(super) async fn leave_share(&self, caller: &Identity, share_id: &str) -> Api<()> {
        let share = self.managed_share(caller, share_id, true)?;
        let told = match self.signer(&share) {
            Ok(signer) => self.tell_left(&share.hub, share_id, &signer).await,
            Err(_) => false,
        };
        self.end_share(share_id)?;
        if !told {
            self.sql.exec(
                "INSERT OR REPLACE INTO shares_left
                     (share_id, member_id, hub, secret_sealed, left_at_ms)
                 VALUES (?, ?, ?, ?, ?)",
                vec![
                    share_id.into(),
                    share.member_id.clone().into(),
                    share.hub.clone().into(),
                    share.secret_sealed.clone().into(),
                    now_ms().into(),
                ],
            )?;
            self.retry_later().await;
        }
        Ok(())
    }

    /// Tells a share's hub that `signer`'s workspace has left it: whether it
    /// heard, or says it's not in it, or it's over, anyway.
    async fn tell_left(&self, hub: &str, share_id: &str, signer: &Signer) -> bool {
        let path = format!("/connect/shares/{share_id}/leave");
        match self
            .to_hub(hub, Method::Post, &path, None::<&()>, Some(signer))
            .await
        {
            Ok(response) if response.status_code() < 300 => true,
            Ok(response) => self.hub_says_over(response).await,
            Err(Failure(_, error)) => {
                console_error!("couldn't tell a Connect hub of leaving: {error}");
                false
            }
        }
    }

    /// Tells the hubs of shares left while they couldn't be reached, each as
    /// the member it was, until the hub's let go of the share anyway. Whether
    /// any were there, and whether some are still to be told.
    async fn tell_unleft(&self) -> Api<(bool, bool)> {
        #[derive(Deserialize)]
        struct LeftRow {
            share_id: String,
            member_id: String,
            hub: String,
            secret_sealed: String,
        }
        self.sql.exec(
            "DELETE FROM shares_left WHERE left_at_ms < ?",
            vec![(now_ms() - EVENTS_KEPT_MS).into()],
        )?;
        let left: Vec<LeftRow> = self
            .sql
            .exec(
                "SELECT share_id, member_id, hub, secret_sealed FROM shares_left",
                None,
            )?
            .to_array()?;
        let any = !left.is_empty();
        let mut waiting = false;
        for row in left {
            let signer = Signer {
                secret: vault::open(
                    &self.vault_cipher()?,
                    &secret_name(&row.share_id),
                    &row.secret_sealed,
                )?,
                member_id: row.member_id.clone(),
            };
            if self.tell_left(&row.hub, &row.share_id, &signer).await {
                self.sql.exec(
                    "DELETE FROM shares_left WHERE share_id = ? AND member_id = ?",
                    vec![row.share_id.into(), row.member_id.into()],
                )?;
            } else {
                waiting = true;
            }
        }
        Ok((any, waiting))
    }

    /// The channels shared here that an owner or admin sees: not a private
    /// one they're not in, unless nobody from here is.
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
            .filter(|row| self.manages_share(caller, row, true))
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

    /// A share an owner or admin may change: one whose channel they see,
    /// so a private channel's stays with those in it. One with nobody from
    /// here left in it, any may stop.
    fn managed_share(&self, caller: &Identity, share_id: &str, stopping: bool) -> Api<ShareRow> {
        manages_shares(caller)?;
        match self.active_share(share_id)? {
            Some(share) if self.manages_share(caller, &share, stopping) => Ok(share),
            _ => fail(404, "That channel isn’t shared."),
        }
    }

    fn manages_share(&self, caller: &Identity, share: &ShareRow, stopping: bool) -> bool {
        self.visible_channel(&share.channel_id, &caller.user_id)
            .is_ok()
            || (stopping && self.nobody_here_in(&share.channel_id).unwrap_or(false))
    }

    /// Whether nobody from this workspace is in a channel, only people from
    /// elsewhere: its last left, or was removed.
    fn nobody_here_in(&self, channel_id: &str) -> Api<bool> {
        Ok(self.count(
            "SELECT COUNT(*) AS n FROM channel_members
             WHERE channel_id = ? AND user_id NOT IN
                 (SELECT user_id FROM people WHERE external_share IS NOT NULL)",
            vec![channel_id.into()],
        )? == 0)
    }

    /// Marks `key` busy until what's returned is dropped, unless it's busy
    /// already.
    fn busy(&self, key: &str, already: &str) -> Api<Busy<'_>> {
        if !self.hubs.busy.borrow_mut().insert(key.to_string()) {
            return fail(409, already);
        }
        Ok(Busy {
            hubs: &self.hubs,
            key: key.to_string(),
        })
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
        what: impl FnOnce(String) -> Api<What>,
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
        self.queue(&share, event_id(&share)?, what(of)?)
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

    /// Sends what's waiting, each share's in order. A share whose hub can't
    /// be reached keeps its events, and doesn't hold up the others'; the
    /// hubs are tried again later.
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
        loop {
            self.hubs.send_again.set(false);
            let shares: Vec<ShareIdRow> = self
                .sql
                .exec("SELECT DISTINCT share_id FROM share_outbox", None)?
                .to_array()?;
            let mut waiting = false;
            let sent_any = !shares.is_empty();
            for row in shares {
                if let Sent::Waiting = self.send_share(&row.share_id).await? {
                    waiting = true;
                }
            }
            // After what's said, which a slow hub here mustn't hold up.
            let (told_any, untold) = self.tell_unleft().await?;
            waiting |= untold;
            if self.hubs.send_again.get() {
                continue;
            }
            if waiting {
                self.retry_later().await;
            } else if sent_any || told_any {
                self.hubs_reached()?;
            }
            return Ok(());
        }
    }

    async fn send_share(&self, share_id: &str) -> Api<Sent> {
        loop {
            let Some(share) = self.active_share(share_id)? else {
                self.sql.exec(
                    "DELETE FROM share_outbox WHERE share_id = ?",
                    vec![share_id.into()],
                )?;
                return Ok(Sent::All);
            };
            let rows: Vec<OutboxRow> = self
                .sql
                .exec(
                    "SELECT id, event FROM share_outbox WHERE share_id = ? ORDER BY id LIMIT ?",
                    vec![share_id.into(), SEND_AT_ONCE.into()],
                )?
                .to_array()?;
            if rows.is_empty() {
                return Ok(Sent::All);
            }
            let signer = self.signer(&share)?;
            let path = format!("/connect/shares/{share_id}/events");
            for row in rows {
                let sent = self
                    .to_hub_raw(
                        &share.hub,
                        Method::Post,
                        &path,
                        row.event.into_bytes(),
                        Some(&signer),
                    )
                    .await;
                let Ok(response) = sent else {
                    return Ok(Sent::Waiting);
                };
                match response.status_code() {
                    200..=299 => self.unqueue(row.id)?,
                    // Not in it any more, or it's over, if the hub says so.
                    403 | 410 => {
                        if self.hub_says_over(response).await {
                            self.end_share(share_id)?;
                            return Ok(Sent::All);
                        }
                        return Ok(Sent::Waiting);
                    }
                    // Wait: the hub's away, busy, or can't tell who this is
                    // just now.
                    401 | 404 | 429 | 500.. => return Ok(Sent::Waiting),
                    // Never will be taken.
                    status => {
                        console_error!("a Connect hub refused an event ({status})");
                        self.unqueue(row.id)?;
                    }
                }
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
        if open < wanted || self.to_send().unwrap_or(false) {
            self.wake("live");
        }
    }

    /// Whether anything waits to go to a hub: events, or that this
    /// workspace left a share.
    fn to_send(&self) -> Api<bool> {
        Ok(self.count(
            "SELECT (SELECT COUNT(*) FROM share_outbox)
                  + (SELECT COUNT(*) FROM shares_left) AS n",
            Vec::new(),
        )? > 0)
    }

    /// The alarm went off: if something waits for a hub, or someone's here
    /// and a share isn't live, it's tried again.
    pub(super) async fn connect_alarm(&self) -> Api<()> {
        self.hubs.retrying.set(false);
        let missing = self.anyone_here(None)
            && (self.hubs.sockets.borrow().len() as i64)
                < self.count(
                    "SELECT COUNT(*) AS n FROM shares WHERE ended = 0",
                    Vec::new(),
                )?;
        if missing || self.to_send()? {
            self.go_live().await?;
        }
        Ok(())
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
            .map(|(_, socket)| socket)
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

    /// While anyone's here, opens a live socket for each share that hasn't
    /// one and asks for what it missed; and sends what's waiting.
    async fn go_live(&self) -> Api<()> {
        self.hubs.retrying.set(false);
        let opened = if self.anyone_here(None) {
            self.open_sockets().await
        } else {
            Ok(())
        };
        self.send_outbox().await?;
        opened
    }

    async fn open_sockets(&self) -> Api<()> {
        if self.hubs.opening.replace(true) {
            self.hubs.open_again.set(true);
            return Ok(());
        }
        let opened = loop {
            self.hubs.open_again.set(false);
            let opened = self.open_missing().await;
            if !self.hubs.open_again.get() || opened.is_err() {
                break opened;
            }
        };
        self.hubs.opening.set(false);
        opened
    }

    async fn open_missing(&self) -> Api<()> {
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
            // Everyone left while it opened: it closes again.
            if !self.anyone_here(None) {
                self.quiet_if_alone(None);
                return Ok(());
            }
            if let Err(Failure(_, error)) = self.catch_up(&share.share_id).await {
                console_error!("catching up with a Connect hub: {error}");
                failed = true;
            }
        }
        if failed {
            self.retry_later().await;
        } else {
            self.hubs_reached()?;
        }
        Ok(())
    }

    async fn open_live(&self, share: &ShareRow) -> Api<()> {
        let path = format!("/connect/shares/{}/live", share.share_id);
        let signer = self.signer(share)?;
        let request = self.hub_request(
            &share.hub,
            Method::Get,
            &path,
            Vec::new(),
            Some(&signer),
            true,
        )?;
        let response = self.send_to_hub(&share.hub, request).await?;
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
            self.retry_later().await;
        }
        caught_up
    }

    /// Tries the hubs again after a while: longer, the more tries in a row
    /// have failed, and longer still with nobody here; not at all once
    /// they've failed for as long as a hub keeps anything, until someone
    /// connects or something new is said. The object's alarm does, so it's
    /// tried even if the object leaves memory meanwhile.
    async fn retry_later(&self) {
        if self.hubs.retrying.replace(true) {
            return;
        }
        let wait = match self.failed_again() {
            Ok(Some(failures)) if failures > RETRIES_ALONE && !self.anyone_here(None) => {
                RETRY_ALONE_MS
            }
            Ok(Some(failures)) => {
                RETRY_AFTER_MS[(failures as usize - 1).min(RETRY_AFTER_MS.len() - 1)]
            }
            Ok(None) => {
                self.hubs.retrying.set(false);
                return;
            }
            Err(Failure(_, error)) => {
                console_error!("counting a Connect hub's failures: {error}");
                RETRY_ALONE_MS
            }
        };
        if self.trace {
            console_log!("connect: trying the hubs again in {}s", wait / 1000);
        }
        if let Err(Failure(_, error)) = self.wake_by(now_ms() + wait).await {
            console_error!("setting the alarm to try a Connect hub again: {error}");
            self.hubs.retrying.set(false);
        }
    }

    /// Counts another failure to reach the hubs, kept with the workspace,
    /// as what's in memory goes when it sleeps: the tries in a row now, or
    /// none if they've failed for longer than a hub keeps anything.
    fn failed_again(&self) -> Api<Option<u32>> {
        #[derive(Deserialize)]
        struct FailingRow {
            value: String,
        }
        let mut kept = self
            .sql
            .exec(
                "SELECT value FROM about WHERE key = 'connect_failing'",
                None,
            )?
            .to_array::<FailingRow>()?
            .pop()
            .and_then(|row| {
                let (failures, since) = row.value.split_once(' ')?;
                Some((failures.parse::<u32>().ok()?, since.parse::<i64>().ok()?))
            })
            .unwrap_or((0, now_ms()));
        if now_ms() - kept.1 > EVENTS_KEPT_MS {
            return Ok(None);
        }
        kept.0 = kept.0.saturating_add(1);
        self.sql.exec(
            "INSERT INTO about (key, value) VALUES ('connect_failing', ?)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            vec![format!("{} {}", kept.0, kept.1).into()],
        )?;
        Ok(Some(kept.0))
    }

    /// The hubs were reached: the next failure is the first.
    fn hubs_reached(&self) -> Api<()> {
        self.sql
            .exec("DELETE FROM about WHERE key = 'connect_failing'", None)?;
        Ok(())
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
    /// them, a page at a time, while there's more.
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
        for _ in 0..CATCH_UP_PAGES {
            let Some(share) = self.active_share(share_id)? else {
                return Ok(());
            };
            if let Some(again) = self.hubs.catching_up.borrow_mut().get_mut(share_id) {
                *again = false;
            }
            let path = format!("/connect/shares/{share_id}/events?after={}", share.last_seq);
            let signer = self.signer(&share)?;
            let response = self
                .to_hub(&share.hub, Method::Get, &path, None::<&()>, Some(&signer))
                .await?;
            if response.status_code() >= 300 {
                return match self.hub_failure(response).await {
                    // Not in it any more, or it's over, as the hub says.
                    Failure(403 | 410, _) => self.end_share(share_id),
                    failure => Err(failure),
                };
            }
            let page: Events = self.hub_json(response, MOST_PAGE_BYTES).await?;
            let more = !page.events.is_empty();
            self.apply(share_id, page.events).await?;
            let Some(after) = self.active_share(share_id)? else {
                return Ok(());
            };
            self.set_members(&after, page.members)?;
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
            // Done once a page brings nothing new; a hub that sends the
            // same page again gets nowhere.
            if !(more && after.last_seq > share.last_seq) && !again {
                return Ok(());
            }
        }
        Ok(())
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
            if share.ours(&event.member) {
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
                    // When it was said there, if that's believable.
                    sent_at_ms: (event.at_ms > 0).then(|| event.at_ms.min(now_ms())),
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
            // Someone else's message, which only its sender changes, or a
            // kind from a later version.
            What::Edit { .. } | What::Delete { .. } | What::Other => Ok(None),
        }
    }
}

/// Keeps a channel or share busy while it's alive.
struct Busy<'a> {
    hubs: &'a Hubs,
    key: String,
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.hubs.busy.borrow_mut().remove(&self.key);
    }
}

impl Workspace {
    // --- The people and messages of shares ---

    /// Someone from another workspace, as a person here: made, or renamed,
    /// when they're heard from, and in the channel if it's private.
    fn external_person(&self, share: &ShareRow, member: &str, author: &Author) -> Api<String> {
        let mut org = share.org_of(member);
        let mut user_id = external_id(&share.share_id, member, &author.id);
        let mut name = external_name(&author.name, &org);
        let mut known = self.person_row(&user_id)?;
        if known.is_none()
            && self.count(
                "SELECT COUNT(*) AS n FROM people WHERE external_share = ?",
                vec![share.share_id.clone().into()],
            )? >= MOST_PEOPLE
        {
            // One for the share, whichever workspace a hub says they're
            // from, as it could say any.
            user_id = external_id(&share.share_id, "", "");
            name = "Others from elsewhere".to_string();
            org = SOMEWHERE_ELSE.to_string();
            known = self.person_row(&user_id)?;
        }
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

    /// People from other workspaces `user_id` doesn't see: those of shares
    /// whose channel they can't see.
    pub(super) fn externals_hidden_from(&self, user_id: &str) -> Api<HashSet<String>> {
        let rows: Vec<ExternalRow> = self
            .sql
            .exec(
                "SELECT p.user_id, s.channel_id FROM people p
                 JOIN shares s ON s.share_id = p.external_share",
                None,
            )?
            .to_array()?;
        let mut seen: HashMap<String, bool> = HashMap::new();
        let mut hidden = HashSet::new();
        for row in rows {
            let sees = match seen.get(&row.channel_id) {
                Some(sees) => *sees,
                None => {
                    let sees = self
                        .channel(&row.channel_id)
                        .and_then(|channel| self.sees(&channel, user_id))
                        .unwrap_or(false);
                    seen.insert(row.channel_id.clone(), sees);
                    sees
                }
            };
            if !sees {
                hidden.insert(row.user_id);
            }
        }
        Ok(hidden)
    }

    /// Of `sockets`, those whose people see `external`, someone from
    /// another workspace: those who see their share's channel.
    pub(super) fn sockets_seeing_external(
        &self,
        sockets: Vec<(WebSocket, Option<Identity>)>,
        external: &str,
    ) -> Vec<(WebSocket, Option<Identity>)> {
        let channel = self
            .sql
            .exec(
                "SELECT p.user_id, s.channel_id FROM people p
                 JOIN shares s ON s.share_id = p.external_share WHERE p.user_id = ?",
                vec![external.into()],
            )
            .and_then(|rows| rows.to_array::<ExternalRow>())
            .ok()
            .and_then(|mut rows| rows.pop())
            .and_then(|row| self.channel(&row.channel_id).ok());
        let Some(channel) = channel else {
            return Vec::new();
        };
        sockets
            .into_iter()
            .filter(|(_, identity)| {
                identity
                    .as_ref()
                    .is_some_and(|identity| self.sees(&channel, &identity.user_id).unwrap_or(false))
            })
            .collect()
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
        let mut others = tidy_members(members, &share.member_id);
        others.retain(|member| !share.ours(&member.member_id));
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

    /// This server's hub, where its channels are shared, if it's set.
    fn own_hub(&self) -> Option<String> {
        let hub = self.env.var("CONNECT_HUB_URL").ok()?.to_string();
        let hub = hub.trim().trim_end_matches('/');
        (is_hub_address(hub) && (hub.starts_with("https://") || self.trace))
            .then(|| hub.to_string())
    }

    fn hub_address(&self) -> Api<String> {
        self.own_hub().map_or_else(
            || {
                fail(
                    503,
                    "This server has no Connect hub to share channels through: whoever runs it sets CONNECT_HUB_URL.",
                )
            },
            Ok,
        )
    }

    /// How a share's requests are signed: as its member, with its secret.
    fn signer(&self, share: &ShareRow) -> Api<Signer> {
        Ok(Signer {
            member_id: share.member_id.clone(),
            secret: vault::open(
                &self.vault_cipher()?,
                &secret_name(&share.share_id),
                &share.secret_sealed,
            )?,
        })
    }

    /// Calls a hub, with `body` as JSON, signed by `signer`, if there's one.
    async fn to_hub<T: serde::Serialize>(
        &self,
        hub: &str,
        method: Method,
        path: &str,
        body: Option<&T>,
        signer: Option<&Signer>,
    ) -> Api<Response> {
        let bytes = match body {
            Some(body) => to_json(body)?.into_bytes(),
            None => Vec::new(),
        };
        self.to_hub_raw(hub, method, path, bytes, signer).await
    }

    async fn to_hub_raw(
        &self,
        hub: &str,
        method: Method,
        path: &str,
        body: Vec<u8>,
        signer: Option<&Signer>,
    ) -> Api<Response> {
        let request = self.hub_request(hub, method, path, body, signer, false)?;
        self.send_to_hub(hub, request).await
    }

    /// Sends a request to a hub: this server's own directly, as a Worker
    /// can't always fetch its own address, and any other over the internet.
    async fn send_to_hub(&self, hub: &str, request: Request) -> Api<Response> {
        let own = crate::hub_on(&self.env) && self.own_hub().as_deref() == Some(hub);
        let sent = if own {
            crate::hub::call(request, &self.env, true).await
        } else {
            Fetch::Request(request).send().await
        };
        sent.map_err(|error| {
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
        signer: Option<&Signer>,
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
        // Making a share, at this server's hub, which may ask for its key.
        // Never to another's: joining needs only the invite.
        if path == "/connect/shares"
            && let Ok(key) = self.env.secret("CONNECT_HUB_KEY")
        {
            headers.set(
                "Authorization",
                &format!("Bearer {}", key.to_string().trim()),
            )?;
        }
        if let Some(signer) = signer {
            let parsed =
                Url::parse(&url).map_err(|_| Failure(500, "A hub’s address is wrong.".into()))?;
            let signed_path = match parsed.query() {
                Some(query) => format!("{}?{query}", parsed.path()),
                None => parsed.path().to_string(),
            };
            let at = now_ms();
            headers.set("X-Connect-Member", &signer.member_id)?;
            headers.set("X-Connect-Time", &at.to_string())?;
            headers.set(
                "X-Connect-Signature",
                &sign(&signer.secret, method.as_ref(), &signed_path, at, &body),
            )?;
        }
        let mut init = RequestInit::new();
        init.with_method(method).with_headers(headers);
        if !body.is_empty() {
            init.with_body(Some(js_sys::Uint8Array::from(body.as_slice()).into()));
        }
        Ok(Request::new_with_init(&url, &init)?)
    }

    /// A hub's answer, as `T`, read up to `most` bytes.
    async fn hub_json<T: serde::de::DeserializeOwned>(
        &self,
        response: Response,
        most: usize,
    ) -> Api<T> {
        if response.status_code() >= 300 {
            return Err(self.hub_failure(response).await);
        }
        let bytes = read_capped(response, most).await?;
        serde_json::from_slice(&bytes).map_err(|_| odd())
    }

    /// Whether a hub's 403 or 410 is the hub's own, saying this workspace
    /// isn't in the share any more or it's over: not a page from something
    /// in front of it, which only means waiting.
    async fn hub_says_over(&self, response: Response) -> bool {
        matches!(self.hub_failure(response).await, Failure(403 | 410, _))
    }

    /// What a hub refused, as it said why.
    async fn hub_failure(&self, response: Response) -> Failure {
        let status = response.status_code();
        let said = read_capped(response, MOST_ANSWER_BYTES)
            .await
            .ok()
            .and_then(|bytes| serde_json::from_slice::<ApiError>(&bytes).ok())
            .map(|error| one_line(&error.error, 300))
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

/// Reads at most `most` bytes of an answer, or fails.
async fn read_capped(mut response: Response, most: usize) -> Api<Vec<u8>> {
    let mut stream = response.stream().map_err(|_| odd())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| unreachable())?;
        if bytes.len() + chunk.len() > most {
            return Err(Failure(
                502,
                "The Connect hub answered with too much.".to_string(),
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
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

fn odd() -> Failure {
    Failure(
        502,
        "The Connect hub answered with something odd.".to_string(),
    )
}

/// The other workspaces in a share, as a hub said, tidied: not this one,
/// with plain ids and names of a sensible length, and not too many.
fn tidy_members(members: Vec<ShareMember>, ours: &str) -> Vec<ShareMember> {
    members
        .into_iter()
        .filter(|member| member.member_id != ours && plain_id(&member.member_id))
        .take(MOST_MEMBERS)
        .map(|member| ShareMember {
            org: match one_line(&member.org, MAX_ORG_CHARS) {
                org if org.is_empty() => SOMEWHERE_ELSE.to_string(),
                org => org,
            },
            member_id: member.member_id,
        })
        .collect()
}

/// Someone from elsewhere's name here: tidied, and never one that reads as
/// `@here` or `@channel`.
fn external_name(name: &str, org: &str) -> String {
    let name = match one_line(name, MAX_NAME_CHARS) {
        name if name.is_empty() => "someone".to_string(),
        name => name,
    };
    if is_broadcast_name(&name) {
        format!("{name} ({org})")
    } else {
        name
    }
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

/// With the note after it, shortened to make room, so it's never longer
/// than a message here and the note always arrives.
fn with_files(body: &str, files: usize) -> String {
    let note = match files {
        0 => return body.to_string(),
        1 => "[1 file, not shared]".to_string(),
        n => format!("[{n} files, not shared]"),
    };
    if body.is_empty() {
        return note;
    }
    let room = MAX_BODY_CHARS.saturating_sub(note.chars().count() + 1);
    let body: String = body.chars().take(room).collect();
    format!("{}\n{note}", body.trim_end())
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
        let long = with_files(&"a".repeat(MAX_BODY_CHARS), 1);
        assert_eq!(long.chars().count(), MAX_BODY_CHARS);
        assert!(long.ends_with("a\n[1 file, not shared]"));
    }

    #[test]
    fn names_from_elsewhere_are_tidied() {
        assert_eq!(external_name("  Dana\n Ruiz\u{200b} ", "Acme"), "Dana Ruiz");
        assert_eq!(external_name("", "Acme"), "someone");
        assert_eq!(external_name("here", "Acme"), "here (Acme)");
        assert_eq!(
            external_name(&"a".repeat(500), "Acme").chars().count(),
            MAX_NAME_CHARS
        );
    }

    #[test]
    fn a_hubs_members_are_tidied() {
        let members = vec![
            ShareMember {
                member_id: "m1".into(),
                org: "Us".into(),
            },
            ShareMember {
                member_id: "m2".into(),
                org: " Acme\n Inc ".into(),
            },
            ShareMember {
                member_id: "m/3".into(),
                org: "Odd".into(),
            },
            ShareMember {
                member_id: "m4".into(),
                org: "".into(),
            },
        ];
        let tidied = tidy_members(members, "m1");
        assert_eq!(
            tidied
                .iter()
                .map(|m| (m.member_id.as_str(), m.org.as_str()))
                .collect::<Vec<_>>(),
            vec![("m2", "Acme Inc"), ("m4", SOMEWHERE_ELSE)]
        );
    }
}
