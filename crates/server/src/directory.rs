//! Accounts, sessions, workspaces, members and invites.
//!
//! A single Durable Object holds all of it in its SQLite database and serves
//! the HTTP API. SQL calls are synchronous and the object handles one request
//! at a time, so each handler's reads and writes are atomic as long as nothing
//! is awaited between them.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use worker::wasm_bindgen::JsValue;
use worker::*;
use yaklet_protocol::api::{
    ApiError, CreateInvite, CreateWorkspace, DEV_PEOPLE, DevSignIn, GuestAccess, GuestInvite,
    Invite, LinkPeek, MAX_GUEST_CHANNELS, Me, Member, RequestCode, Role, SIGN_IN_SCHEME,
    ServerInfo, Session, SetUp, SignInLink, TransferOwnership, UpdateMe, UpdateMember,
    UpdateWorkspace, UseLink, User, VerifyCode, Workspace, sign_in_token,
};
use yaklet_protocol::{MAX_NAME_CHARS, Person, is_broadcast_name, is_invisible, visible};

use crate::http::*;
use crate::mail;
use crate::{DevSeed, Identity, MissedNews, PersonNews, Removal, SeedChannel, dev_tools, plain};

/// The workspace the [`DEV_PEOPLE`] share on a development server.
const DEV_WORKSPACE_ID: &str = "dev-team";
const DEV_WORKSPACE_NAME: &str = "Dev Team";

const MINUTE_MS: i64 = 60 * 1000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;
/// How long a sign-in code stays valid.
const CODE_TTL_MS: i64 = 10 * MINUTE_MS;
/// Shortest wait before the same address can be sent another code.
const CODE_RESEND_MS: i64 = MINUTE_MS;
/// Wrong guesses allowed before a code is thrown away.
const CODE_MAX_ATTEMPTS: i64 = 5;
const HOUR_MS: i64 = 60 * MINUTE_MS;
/// Codes one address can be sent in a day. With five guesses each, that's
/// 50 guesses a day at a code with a million possibilities.
const CODES_PER_ADDRESS_PER_DAY: i64 = 10;
/// Codes asked for, and wrong codes tried, from one client in an hour, so
/// one person can't flood addresses with email or spoil others' codes.
const CODES_PER_CLIENT_PER_HOUR: i64 = 20;
const WRONG_CODES_PER_CLIENT_PER_HOUR: i64 = 30;
/// Invitations one person, or one client, can send. On a hosted server
/// anyone can make a workspace, so these stop it being used to send email.
const INVITES_PER_PERSON_PER_DAY: i64 = 50;
const INVITES_PER_CLIENT_PER_HOUR: i64 = 60;
/// Invitation emails one address gets in a day, from every workspace.
const INVITE_EMAILS_PER_ADDRESS_PER_DAY: i64 = 5;
const SESSION_TTL_MS: i64 = 90 * DAY_MS;
/// How long a sign-in link works, made for someone who's signed out or for
/// another device of your own; one sent with an invitation, as long as an
/// invitation might wait to be seen.
const LINK_TTL_MS: i64 = DAY_MS;
const INVITE_LINK_TTL_MS: i64 = 7 * DAY_MS;
/// Sign-in links one person can make in a day.
const LINKS_PER_PERSON_PER_DAY: i64 = 50;
/// The shortest `SETUP_TOKEN` taken: shorter, there's no setup link.
const MIN_SETUP_TOKEN_CHARS: usize = 16;
const WRONG_LINK: &str = "That link is wrong, used or has run out. Ask for a new one.";

/// A sign-in link to make: whose account, by whom, and what for, checked
/// again when it's used.
struct LinkFor {
    email: String,
    made_by: String,
    what: LinkWhat,
}

enum LinkWhat {
    /// For the maker, on another device.
    Own,
    /// For someone in a workspace, by an owner or admin ranked above them.
    Member { workspace: String, user: String },
    /// With an invitation, for someone with no account yet.
    Invite { invite: String },
}

#[derive(Deserialize)]
struct LinkRow {
    token_hash: String,
    email: String,
    made_by: String,
    kind: String,
    workspace_id: Option<String>,
    user_id: Option<String>,
    invite_id: Option<String>,
    expires_at_ms: i64,
}

const LINK_COLUMNS: &str =
    "token_hash, email, made_by, kind, workspace_id, user_id, invite_id, expires_at_ms";

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS users (
        id TEXT PRIMARY KEY,
        email TEXT NOT NULL UNIQUE,
        name TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL
    );
    -- One-time links that sign someone in, by their address: only a hash of
    -- each is kept, with what it was made for, checked again when it's used.
    -- kind: 'own', 'member' (workspace_id, user_id) or 'invite' (invite_id).
    CREATE TABLE IF NOT EXISTS one_time_links (
        token_hash TEXT PRIMARY KEY,
        email TEXT NOT NULL,
        made_by TEXT NOT NULL,
        kind TEXT NOT NULL,
        workspace_id TEXT,
        user_id TEXT,
        invite_id TEXT,
        expires_at_ms INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS login_codes (
        email TEXT PRIMARY KEY,
        code_hash TEXT NOT NULL,
        sent_at_ms INTEGER NOT NULL,
        attempts INTEGER NOT NULL DEFAULT 0
    );
    -- How often something has happened lately, for the limits on sign-in codes
    -- and invitations. Keys are like 'code:<email>' or 'wrong-code:<ip>'.
    CREATE TABLE IF NOT EXISTS limits (
        key TEXT PRIMARY KEY,
        window_start_ms INTEGER NOT NULL,
        count INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS limits_by_window ON limits (window_start_ms);
    CREATE TABLE IF NOT EXISTS sessions (
        token_hash TEXT PRIMARY KEY,
        user_id TEXT NOT NULL REFERENCES users(id),
        expires_at_ms INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS workspaces (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS members (
        workspace_id TEXT NOT NULL REFERENCES workspaces(id),
        user_id TEXT NOT NULL REFERENCES users(id),
        role TEXT NOT NULL,
        joined_at_ms INTEGER NOT NULL,
        PRIMARY KEY (workspace_id, user_id)
    );
    CREATE TABLE IF NOT EXISTS invites (
        id TEXT PRIMARY KEY,
        workspace_id TEXT NOT NULL REFERENCES workspaces(id),
        email TEXT NOT NULL,
        invited_by TEXT NOT NULL REFERENCES users(id),
        created_at_ms INTEGER NOT NULL,
        UNIQUE (workspace_id, email)
    );
    -- What a workspace's object still has to be told, oldest first: posted
    -- to its /internal/{route}, and kept, tried again by the alarm, until
    -- it answers that it has heard.
    CREATE TABLE IF NOT EXISTS outbox (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        workspace_id TEXT NOT NULL,
        route TEXT NOT NULL,
        body TEXT NOT NULL,
        tries INTEGER NOT NULL DEFAULT 0
    );
    -- Development servers keep every email here instead of sending it; see
    -- /dev/mail.
    CREATE TABLE IF NOT EXISTS dev_mail (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        to_address TEXT NOT NULL,
        subject TEXT NOT NULL,
        text_body TEXT NOT NULL,
        html_body TEXT NOT NULL,
        sent_at_ms INTEGER NOT NULL
    );
";

/// Changes to tables made by earlier versions, run after [`SCHEMA`], each
/// once: skipped when what it adds is already there.
const MIGRATIONS: [(&str, &str, &str); 5] = [
    // 1 when every member may invite people, not only owners and admins.
    (
        "workspaces",
        "members_can_invite",
        "ALTER TABLE workspaces ADD COLUMN members_can_invite INTEGER NOT NULL DEFAULT 0",
    ),
    // 0 when someone doesn't want emails about messages they've missed.
    (
        "users",
        "email_missed",
        "ALTER TABLE users ADD COLUMN email_missed INTEGER NOT NULL DEFAULT 1",
    ),
    // The workspace's primary owner, by user id: see `primary_owner`.
    (
        "workspaces",
        "primary_owner",
        "ALTER TABLE workspaces ADD COLUMN primary_owner TEXT",
    ),
    // For a guest, what they may reach: a GuestAccess, as JSON.
    (
        "members",
        "guest",
        "ALTER TABLE members ADD COLUMN guest TEXT",
    ),
    // For an invitation as a guest, where to: a GuestInvite, as JSON.
    (
        "invites",
        "guest",
        "ALTER TABLE invites ADD COLUMN guest TEXT",
    ),
];

/// How many emails the development inbox keeps.
const DEV_MAIL_KEPT: i64 = 200;

const INVITE_COLUMNS: &str = "
    SELECT i.id, i.email, i.workspace_id, w.name AS workspace_name, u.name AS invited_by
    FROM invites i
    JOIN workspaces w ON w.id = i.workspace_id
    JOIN users u ON u.id = i.invited_by";

#[derive(Deserialize)]
struct CodeRow {
    code_hash: String,
    sent_at_ms: i64,
    attempts: i64,
}

#[derive(Deserialize)]
struct UserSessionRow {
    id: String,
    email: String,
    name: String,
    expires_at_ms: i64,
}

#[derive(Deserialize)]
struct UserIdRow {
    user_id: String,
}

/// A session as workspaces know it.
struct SessionRow {
    id: String,
    expires_at_ms: i64,
}

/// What workspaces call a session: the start of its token's hash.
fn session_id(token_hash: &str) -> String {
    token_hash.chars().take(32).collect()
}

#[derive(Deserialize)]
struct CountRow {
    count: i64,
}

/// Who's asking, for limits per client: the address Cloudflare saw the
/// request come from, which nobody can set themselves. The web app passes
/// on its visitors' addresses. One computer can have a whole /64 of IPv6
/// addresses, so those count as one. Local development has one too
/// (127.0.0.1 or ::1), shared by the desktop and web apps.
fn client_of(req: &Request) -> Option<String> {
    let header = req.headers().get("CF-Connecting-IP").ok().flatten()?;
    match header.trim().parse::<std::net::IpAddr>().ok()? {
        std::net::IpAddr::V6(ip) if ip.to_ipv4_mapped().is_none() => {
            let s = ip.segments();
            Some(format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3]))
        }
        std::net::IpAddr::V6(ip) => ip.to_ipv4_mapped().map(|v4| v4.to_string()),
        std::net::IpAddr::V4(ip) => Some(ip.to_string()),
    }
}

/// The query string of the development inbox's pages.
#[derive(Deserialize, Default)]
struct InboxQuery {
    id: Option<i64>,
    view: Option<String>,
    name: Option<String>,
    after: Option<i64>,
}

#[derive(Deserialize)]
struct IdRow {
    id: i64,
}

#[derive(Deserialize)]
struct DevMailRow {
    id: i64,
    to_address: String,
    subject: String,
    text_body: String,
    html_body: String,
    sent_at_ms: i64,
}

impl From<DevMailRow> for mail::Caught {
    fn from(row: DevMailRow) -> Self {
        mail::Caught {
            id: row.id,
            email: mail::Email {
                to: row.to_address,
                subject: row.subject,
                text: row.text_body,
                html: row.html_body,
            },
            sent_at_ms: row.sent_at_ms,
        }
    }
}

/// "just now", "4 min ago", "2 h ago" or "3 days ago".
fn ago(ms: i64) -> String {
    let minutes = ms / MINUTE_MS;
    match minutes {
        0 => "just now".to_string(),
        1..=59 => format!("{minutes} min ago"),
        60..=1439 => format!("{} h ago", minutes / 60),
        _ => format!("{} days ago", minutes / 1440),
    }
}

#[derive(Deserialize)]
struct WorkspaceId {
    workspace_id: String,
}

#[derive(Deserialize)]
struct RoleRow {
    role: Role,
}

#[derive(Deserialize)]
struct WorkspaceRoleRow {
    workspace_id: String,
    role: Role,
}

/// Someone in a workspace, as the directory keeps them.
#[derive(Deserialize)]
struct MemberRow {
    user_id: String,
    email: String,
    name: String,
    role: Role,
    guest: Option<String>,
}

impl MemberRow {
    fn into_member(self, primary: Option<&str>) -> Member {
        Member {
            primary: primary == Some(self.user_id.as_str()),
            guest: self
                .guest
                .as_deref()
                .map(|guest| serde_json::from_str(guest).unwrap_or_default()),
            user_id: self.user_id,
            email: self.email,
            name: self.name,
            role: self.role,
        }
    }
}

#[derive(Deserialize)]
struct MembershipRow {
    role: Role,
    joined_at_ms: i64,
}

#[derive(Deserialize)]
struct OutboxRow {
    id: i64,
    workspace_id: String,
    route: String,
    body: String,
    tries: i64,
}

/// How soon the alarm tries the outbox again, doubling with each try up to
/// the longest; given up on after the last.
const OUTBOX_RETRY_MS: i64 = 15 * 1000;
const OUTBOX_LONGEST_RETRY_MS: i64 = 30 * MINUTE_MS;
const OUTBOX_TRIES: i64 = 60;

/// A workspace as someone in it sees it, with its setting as SQL keeps it.
#[derive(Deserialize)]
struct WorkspaceRow {
    id: String,
    name: String,
    role: Role,
    members_can_invite: i64,
    /// For a guest: a GuestAccess, as JSON.
    #[serde(default)]
    guest: Option<String>,
}

impl From<WorkspaceRow> for Workspace {
    fn from(row: WorkspaceRow) -> Self {
        Workspace {
            id: row.id,
            name: row.name,
            role: row.role,
            members_can_invite: row.members_can_invite != 0,
            primary_owner_id: None,
            guest: row
                .guest
                .as_deref()
                .map(|guest| serde_json::from_str(guest).unwrap_or_default()),
        }
    }
}

/// A workspace's settings, as its object is told them.
#[derive(serde::Serialize)]
struct Settings {
    members_can_invite: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    primary_owner_id: Option<String>,
}

#[durable_object]
pub struct Directory {
    state: State,
    sql: SqlStorage,
    env: Env,
}

impl DurableObject for Directory {
    fn new(state: State, env: Env) -> Self {
        let sql = state.storage().sql();
        sql.exec(SCHEMA, None).expect("create directory tables");
        for (table, column, change) in MIGRATIONS {
            let present = sql
                .exec(
                    "SELECT COUNT(*) AS n FROM pragma_table_info(?) WHERE name = ?",
                    vec![table.into(), column.into()],
                )
                .and_then(|cursor| cursor.one::<Count>())
                .is_ok_and(|row| row.n > 0);
            if !present && let Err(error) = sql.exec(change, None) {
                console_error!("updating {table}.{column}: {error}");
            }
        }
        Self { state, sql, env }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        match self.route(req).await {
            Ok(response) => Ok(response),
            Err(Failure(status, error)) => {
                Ok(Response::from_json(&ApiError { error })?.with_status(status))
            }
        }
    }

    /// Set when a workspace didn't hear something: tells it again.
    async fn alarm(&self) -> Result<Response> {
        if let Err(Failure(_, error)) = self.empty_outbox().await {
            console_error!("emptying the outbox: {error}");
        }
        if let Err(Failure(_, error)) = self.end_guests().await {
            console_error!("ending guests' access: {error}");
        }
        Response::empty()
    }
}

impl Directory {
    async fn route(&self, mut req: Request) -> Api<Response> {
        let path = req.path();
        let segments: Vec<&str> = path.trim_matches('/').split('/').collect();

        match (req.method(), segments.as_slice()) {
            (Method::Get, ["info"]) => json(&ServerInfo {
                hosted: self.hosted(),
                // A development server "sends" to its inbox.
                sends_email: self.email_on(self.dev(&req)),
                links: !self.hosted(),
                setup: self.setup_token().is_some()
                    && self.count("SELECT COUNT(*) AS n FROM workspaces", vec![])? == 0,
                can_create_workspace: self.may_create_workspace()?,
                dev: self.dev(&req),
                // Nothing goes there with email off.
                dev_inbox: if self.dev(&req) && self.email_on(true) {
                    Some(format!(
                        "{}/dev/mail",
                        req.url()?.origin().ascii_serialization()
                    ))
                } else {
                    None
                },
            }),
            (Method::Post, ["dev", "sign-in"]) if self.dev(&req) => {
                let body = body(&mut req).await?;
                self.dev_sign_in(body).await
            }
            (Method::Get, ["dev", "mail"]) if self.dev(&req) => self.dev_inbox(&req),
            (Method::Get, ["dev", "mail", "latest"]) if self.dev(&req) => {
                let query: InboxQuery = req.query().unwrap_or_default();
                json(&serde_json::json!({ "id": self.wait_for_mail(query.after).await? }))
            }
            (Method::Post, ["dev", "mail", "clear"]) if self.dev(&req) => {
                self.sql.exec("DELETE FROM dev_mail", None)?;
                let mut inbox = req.url()?;
                inbox.set_path("/dev/mail");
                inbox.set_query(None);
                Ok(Response::redirect_with_status(inbox, 303)?)
            }
            (Method::Get, ["dev", "mail", "previews"]) if self.dev(&req) => self.dev_previews(&req),
            (Method::Post, ["auth", "code"]) => {
                let body = body(&mut req).await?;
                self.request_code(body, &req).await
            }
            (Method::Post, ["auth", "verify"]) => {
                let body = body(&mut req).await?;
                self.verify_code(body, &req)
            }
            (Method::Post, ["auth", "link"]) => {
                let body: UseLink = body(&mut req).await?;
                self.use_link(body, &req)
            }
            (Method::Post, ["auth", "link", "peek"]) => {
                let body: UseLink = body(&mut req).await?;
                self.peek_link(body, &req)
            }
            (Method::Post, ["auth", "setup"]) => {
                let body: SetUp = body(&mut req).await?;
                self.set_up(body, &req)
            }
            (Method::Post, ["me", "sign-in-link"]) => self.own_link(&req),
            (Method::Post, ["workspaces", workspace, "members", member, "sign-in-link"]) => {
                self.member_link(&req, workspace, member)
            }
            (Method::Post, ["auth", "logout"]) => self.logout(&req).await,
            (Method::Get, ["me"]) => self.me(&req),
            (Method::Patch, ["me"]) => {
                let body = body(&mut req).await?;
                self.update_me(&req, body).await
            }
            (Method::Post, ["workspaces"]) => {
                let body = body(&mut req).await?;
                self.create_workspace(&req, body).await
            }
            (Method::Patch, ["workspaces", workspace]) => {
                let body = body(&mut req).await?;
                self.update_workspace(&req, workspace, body).await
            }
            (Method::Get, ["workspaces", workspace, "members"]) => self.members(&req, workspace),
            (Method::Post, ["workspaces", workspace, "primary-owner"]) => {
                let body = body(&mut req).await?;
                self.transfer_ownership(&req, workspace, body).await
            }
            (Method::Patch, ["workspaces", workspace, "members", member]) => {
                let body = body(&mut req).await?;
                self.update_member(&req, workspace, member, body).await
            }
            (Method::Delete, ["workspaces", workspace, "members", member]) => {
                self.remove_member(&req, workspace, member).await
            }
            (Method::Get, ["workspaces", workspace, "invites"]) => self.invites(&req, workspace),
            (Method::Post, ["workspaces", workspace, "invites"]) => {
                let body = body(&mut req).await?;
                self.create_invite(&req, workspace, body).await
            }
            (Method::Delete, ["workspaces", workspace, "invites", invite]) => {
                self.revoke_invite(&req, workspace, invite)
            }
            (Method::Post, ["invites", invite, "accept"]) => self.accept_invite(&req, invite).await,
            (Method::Get, ["internal", "authorize", workspace]) => {
                self.authorize(&req, workspace).await
            }
            // A workspace, about messages someone hasn't read.
            (Method::Post, ["internal", "email-missed"]) => {
                let news: MissedNews = body(&mut req).await?;
                self.email_missed(news, &req)
            }
            _ => fail(404, "not found"),
        }
    }

    // --- Signing in ---

    async fn request_code(&self, body: RequestCode, req: &Request) -> Api<Response> {
        let email = clean_email(&body.email)?;
        let now = now_ms();
        // A server to be set up, with a setup link, is set up with it, so
        // nobody else gets there first. Without email, people sign in with
        // links, and a server with no setup link can't be set up. Said the
        // same for every address, so it tells nobody who has an account,
        // and before the limits below, so asking twice gets the same answer.
        let emailed = self.email_on(self.dev(req));
        let setting_up = self.count("SELECT COUNT(*) AS n FROM workspaces", vec![])? == 0;
        if setting_up && self.setup_token().is_some() {
            return fail(
                409,
                "This server is set up with its setup link, which whoever runs it has.",
            );
        }
        if !emailed && setting_up {
            return fail(
                409,
                "This server doesn’t send email, so it’s set up with a setup link: whoever runs \
                 it sets a SETUP_TOKEN secret first.",
            );
        }
        if !emailed {
            return fail(
                409,
                "This server doesn’t send email. Ask an owner or admin of your workspace for a \
                 sign-in link.",
            );
        }

        if let Some(client) = client_of(req)
            && !self.allow(
                &format!("code-from:{client}"),
                CODES_PER_CLIENT_PER_HOUR,
                HOUR_MS,
            )?
        {
            return fail(
                429,
                "Too many codes asked for from here. Try again in an hour.",
            );
        }
        // These two count every address the same way, whether or not it may
        // sign in, so their answers don't tell anyone who has an account.
        // Asking again within a minute is quietly ignored, so a double
        // click doesn't spoil the code on its way.
        if !self.allow(&format!("code-wait:{email}"), 1, CODE_RESEND_MS)? {
            return no_content();
        }
        // A day's codes to one address, against guessing and mail floods.
        // Anyone can use them up, so say so rather than seeming to send.
        if !self.allow(
            &format!("code-to:{email}"),
            CODES_PER_ADDRESS_PER_DAY,
            DAY_MS,
        )? {
            return fail(
                429,
                "Too many codes have been sent to that address today. Try again tomorrow.",
            );
        }
        if !self.may_sign_in(&email)? {
            return no_content();
        }

        let code = format!("{:06}", random_u32()? % 1_000_000);
        self.sql.exec(
            "INSERT OR REPLACE INTO login_codes (email, code_hash, sent_at_ms, attempts)
             VALUES (?, ?, ?, 0)",
            vec![
                email.clone().into(),
                hash_code(&email, &code).into(),
                now.into(),
            ],
        )?;

        let site = self.site_name(req);
        let message = mail::sign_in_code(&email, &code, site.as_deref());
        if let Err(error) = self.deliver(&message, req) {
            console_error!("sending sign-in code failed: {error}");
            self.sql.exec(
                "DELETE FROM login_codes WHERE email = ?",
                vec![email.into()],
            )?;
            return fail(502, "Could not send the sign-in email. Try again later.");
        }
        no_content()
    }

    /// Whether `email` is allowed to receive a sign-in code.
    ///
    /// A hosted server lets anyone sign up. A self-hosted one is open until
    /// its workspace exists, and after that only to people who already have an
    /// account or an invitation.
    fn may_sign_in(&self, email: &str) -> Api<bool> {
        if self.hosted() || self.count("SELECT COUNT(*) AS n FROM workspaces", vec![])? == 0 {
            return Ok(true);
        }
        let known = self.count(
            "SELECT (SELECT COUNT(*) FROM users WHERE email = ?1)
                  + (SELECT COUNT(*) FROM invites WHERE email = ?1) AS n",
            vec![email.into()],
        )?;
        Ok(known > 0)
    }

    fn verify_code(&self, body: VerifyCode, req: &Request) -> Api<Response> {
        let email = clean_email(&body.email)?;
        let wrong = "That code is wrong or has expired.";
        let client = client_of(req);
        if let Some(client) = &client
            && self.over(
                &format!("wrong-code-from:{client}"),
                WRONG_CODES_PER_CLIENT_PER_HOUR,
                HOUR_MS,
            )?
        {
            return fail(429, "Too many wrong codes from here. Try again in an hour.");
        }
        // Every miss counts against the client, wherever it was aimed.
        let missed = || -> Api<Response> {
            if let Some(client) = &client {
                self.allow(
                    &format!("wrong-code-from:{client}"),
                    WRONG_CODES_PER_CLIENT_PER_HOUR,
                    HOUR_MS,
                )?;
            }
            fail(401, wrong)
        };
        let Some(code) = self.code_for(&email)? else {
            return missed();
        };
        // A code that's expired or been guessed at too often stays, used up,
        // until a new one replaces it: deleting it would let the next code be
        // asked for at once, and the guessing start over.
        if now_ms() - code.sent_at_ms > CODE_TTL_MS || code.attempts >= CODE_MAX_ATTEMPTS {
            return missed();
        }
        if hash_code(&email, body.code.trim()) != code.code_hash {
            self.sql.exec(
                "UPDATE login_codes SET attempts = attempts + 1 WHERE email = ?",
                vec![email.into()],
            )?;
            return missed();
        }
        self.sql.exec(
            "DELETE FROM login_codes WHERE email = ?",
            vec![email.clone().into()],
        )?;

        self.sign_in_as(email)
    }

    /// Signs in as `email`'s account, made if it's new, and answers with
    /// the session.
    fn sign_in_as(&self, email: String) -> Api<Response> {
        let user = match self.user_by_email(&email)? {
            Some(user) => user,
            None => {
                // New accounts start out named after the mailbox; PATCH /me changes it.
                let mut name: String = visible(email.split('@').next().unwrap_or_default())
                    .chars()
                    .take(MAX_NAME_CHARS - 1)
                    .collect();
                // "everyone@" isn't @everyone.
                if is_broadcast_name(&name) {
                    name.push('1');
                }
                self.create_user(email, name)?
            }
        };
        let token = self.start_session(&user.id)?;
        json(&Session { token, user })
    }

    // --- Sign-in links ---

    /// Whether this server sends email: from `EMAIL_FROM`, through Resend
    /// with a `RESEND_API_KEY` or Cloudflare's Email Service with its
    /// `EMAIL` binding; into the inbox on a development server (`dev`).
    /// `EMAIL_SENDING = "off"` turns it off all the same.
    fn email_on(&self, dev: bool) -> bool {
        if self
            .env
            .var("EMAIL_SENDING")
            .is_ok_and(|value| value.to_string().trim() == "off")
        {
            return false;
        }
        dev || (self.env.var("EMAIL_FROM").is_ok()
            && (self.env.secret("RESEND_API_KEY").is_ok() || self.env.send_email("EMAIL").is_ok()))
    }

    /// The setup link's token, if whoever runs the server set one long
    /// enough to be one. Never on the hosted service.
    fn setup_token(&self) -> Option<String> {
        if self.hosted() {
            return None;
        }
        let token = self.env.secret("SETUP_TOKEN").ok()?.to_string();
        let token = token.trim();
        (token.chars().count() >= MIN_SETUP_TOKEN_CHARS).then(|| token.to_string())
    }

    /// Counts a sign-in link made by `made_by` against their day's
    /// allowance.
    fn link_allowance(&self, made_by: &str) -> Api<()> {
        if !self.allow(
            &format!("links-by:{made_by}"),
            LINKS_PER_PERSON_PER_DAY,
            DAY_MS,
        )? {
            return fail(429, "That's a lot of sign-in links. Try again tomorrow.");
        }
        Ok(())
    }

    /// A one-time link that signs in as `email`, working for `ttl_ms`, for
    /// `link`'s maker to send them. What it's for is checked again when
    /// it's used.
    fn make_link(&self, req: &Request, link: LinkFor, ttl_ms: i64) -> Api<SignInLink> {
        let now = now_ms();
        // Those run out go now and then.
        self.sql.exec(
            "DELETE FROM one_time_links WHERE expires_at_ms < ?",
            vec![now.into()],
        )?;
        let token = random_hex(24)?;
        let expires_at_ms = now + ttl_ms;
        let (kind, workspace, user, invite) = match &link.what {
            LinkWhat::Own => ("own", None, Some(link.made_by.clone()), None),
            LinkWhat::Member { workspace, user } => {
                ("member", Some(workspace.clone()), Some(user.clone()), None)
            }
            LinkWhat::Invite { invite } => ("invite", None, None, Some(invite.clone())),
        };
        self.sql.exec(
            "INSERT INTO one_time_links
                 (token_hash, email, made_by, kind, workspace_id, user_id, invite_id, expires_at_ms)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            vec![
                sha256_hex(&token).into(),
                link.email.into(),
                link.made_by.into(),
                kind.into(),
                workspace.into(),
                user.into(),
                invite.into(),
                expires_at_ms.into(),
            ],
        )?;
        let link = match self.web_app(req) {
            Some(mut app) => {
                // Under any path APP_URL has, as an invitation's link is.
                if !app.path().ends_with('/') {
                    let path = format!("{}/", app.path());
                    app.set_path(&path);
                }
                let mut link = app.join("signin").unwrap_or(app);
                link.query_pairs_mut().append_pair("link", &token);
                link.to_string()
            }
            None => format!("{SIGN_IN_SCHEME}{token}"),
        };
        Ok(SignInLink {
            link,
            expires_at_ms,
        })
    }

    /// Links made by `user_id`, and for them, go: their role changed, they
    /// left, or they joined.
    fn forget_links_of(&self, user_id: &str) -> Api<()> {
        self.sql.exec(
            "DELETE FROM one_time_links WHERE made_by = ?1 OR user_id = ?1",
            vec![user_id.into()],
        )?;
        Ok(())
    }

    /// The link a token names, still to be used, or a refusal, counted
    /// against the client as a wrong code is.
    fn find_link(&self, typed: &str, req: &Request) -> Api<Option<LinkRow>> {
        let client = client_of(req);
        if let Some(client) = &client
            && self.over(
                &format!("wrong-code-from:{client}"),
                WRONG_CODES_PER_CLIENT_PER_HOUR,
                HOUR_MS,
            )?
        {
            return fail(429, "Too many wrong links from here. Try again in an hour.");
        }
        let found = match sign_in_token(typed) {
            Some(token) => self
                .sql
                .exec(
                    &format!("SELECT {LINK_COLUMNS} FROM one_time_links WHERE token_hash = ?"),
                    vec![sha256_hex(&token).into()],
                )?
                .to_array::<LinkRow>()?
                .pop()
                .filter(|link| link.expires_at_ms >= now_ms()),
            None => None,
        };
        if found.is_none()
            && let Some(client) = &client
        {
            self.allow(
                &format!("wrong-code-from:{client}"),
                WRONG_CODES_PER_CLIENT_PER_HOUR,
                HOUR_MS,
            )?;
        }
        Ok(found)
    }

    /// Whose account a sign-in link is for, without using it, so its page
    /// can ask before signing in.
    fn peek_link(&self, body: UseLink, req: &Request) -> Api<Response> {
        match self.find_link(&body.link, req)? {
            Some(link) => json(&LinkPeek { email: link.email }),
            None => fail(401, WRONG_LINK),
        }
    }

    /// Signs in with a sign-in link, once, before it runs out, if what it
    /// was made for still holds.
    fn use_link(&self, body: UseLink, req: &Request) -> Api<Response> {
        let Some(link) = self.find_link(&body.link, req)? else {
            return fail(401, WRONG_LINK);
        };
        // Used now, whatever follows.
        self.sql.exec(
            "DELETE FROM one_time_links WHERE token_hash = ?",
            vec![link.token_hash.clone().into()],
        )?;
        let refused = || fail(403, "That link no longer works. Ask for a new one.");
        match link.kind.as_str() {
            // For yourself: your account, as it was.
            "own" => {
                let mine = link.user_id.as_deref() == Some(link.made_by.as_str())
                    && self
                        .user_by_email(&link.email)?
                        .is_some_and(|user| user.id == link.made_by);
                if !mine {
                    return refused();
                }
            }
            // For someone in a workspace: its maker still in it, and still
            // ranked above them.
            "member" => {
                let (Some(workspace), Some(user)) = (&link.workspace_id, &link.user_id) else {
                    return refused();
                };
                if !self.outranks(workspace, &link.made_by, user)?
                    || self
                        .user_by_email(&link.email)?
                        .is_none_or(|account| &account.id != user)
                {
                    return refused();
                }
            }
            // With an invitation: still waiting, for someone in no
            // workspace here, as a new account or one that was in one.
            "invite" => {
                let waiting = match &link.invite_id {
                    Some(invite) => {
                        self.count(
                            "SELECT COUNT(*) AS n FROM invites WHERE id = ? AND email = ?",
                            vec![invite.clone().into(), link.email.clone().into()],
                        )? > 0
                    }
                    None => false,
                };
                if !waiting {
                    return fail(403, "That invitation has been taken back, or used.");
                }
                if !self.in_no_workspace(&link.email)? {
                    return fail(
                        403,
                        "That address is in a workspace here already: sign in as you did before.",
                    );
                }
            }
            _ => return refused(),
        }
        self.sign_in_as(link.email)
    }

    /// Whether `email` has no account here, or one in no workspace: someone
    /// removed, say. An invitation's link may sign them in: whoever sends
    /// it could make them one once they've joined anyway.
    fn in_no_workspace(&self, email: &str) -> Api<bool> {
        Ok(self.count(
            "SELECT COUNT(*) AS n FROM members m JOIN users u ON u.id = m.user_id
             WHERE u.email = ?",
            vec![email.into()],
        )? == 0)
    }

    /// Whether `maker` may make sign-in links for `user` in `workspace`:
    /// both in it, `maker` an owner or admin and no guest, ranked above
    /// them.
    fn outranks(&self, workspace: &str, maker: &str, user: &str) -> Api<bool> {
        let (Some(mine), Some(theirs)) = (
            self.member_role(workspace, maker)?,
            self.member_role(workspace, user)?,
        ) else {
            return Ok(false);
        };
        if !mine.manages_people() || self.guest_of(workspace, maker)?.is_some() {
            return Ok(false);
        }
        let primary = self.primary_owner(workspace)?;
        let rank = |who: &str, role: Role| match role {
            _ if primary.as_deref() == Some(who) => 3,
            Role::Owner => 2,
            Role::Admin => 1,
            Role::Member => 0,
        };
        Ok(rank(user, theirs) < rank(maker, mine))
    }

    /// Signs in with the server's setup link, made from its `SETUP_TOKEN`:
    /// as anyone, to make its workspace, while it has none; after that, as
    /// one of its owners, who can't otherwise without email.
    fn set_up(&self, body: SetUp, req: &Request) -> Api<Response> {
        let Some(secret) = self.setup_token() else {
            return fail(404, "This server has no setup link.");
        };
        let client = client_of(req);
        if let Some(client) = &client
            && self.over(
                &format!("wrong-code-from:{client}"),
                WRONG_CODES_PER_CLIENT_PER_HOUR,
                HOUR_MS,
            )?
        {
            return fail(429, "Too many wrong links from here. Try again in an hour.");
        }
        if !crate::same(body.token.trim(), &secret) {
            if let Some(client) = &client {
                self.allow(
                    &format!("wrong-code-from:{client}"),
                    WRONG_CODES_PER_CLIENT_PER_HOUR,
                    HOUR_MS,
                )?;
            }
            return fail(401, "That setup link is wrong.");
        }
        let email = clean_email(&body.email)?;
        let set_up = self.count("SELECT COUNT(*) AS n FROM workspaces", vec![])? > 0;
        let owner = self.count(
            "SELECT COUNT(*) AS n FROM members m JOIN users u ON u.id = m.user_id
             WHERE u.email = ? AND m.role = 'owner'",
            vec![email.clone().into()],
        )? > 0;
        if set_up && !owner {
            return fail(
                403,
                "This server is set up: its setup link signs in only its owners. Ask an owner \
                 or admin for a sign-in link.",
            );
        }
        self.sign_in_as(email)
    }

    /// A sign-in link for yourself, to sign in on another device.
    fn own_link(&self, req: &Request) -> Api<Response> {
        let user = self.user(req)?;
        self.link_allowance(&user.id)?;
        let link = LinkFor {
            email: user.email.clone(),
            made_by: user.id.clone(),
            what: LinkWhat::Own,
        };
        json(&self.make_link(req, link, LINK_TTL_MS)?)
    }

    /// A sign-in link for someone in a workspace, by one of its owners or
    /// admins, to send them however they like: on one team's own server,
    /// for someone ranked below them. Whoever has it signs in as them, so
    /// it goes only to them.
    fn member_link(&self, req: &Request, workspace: &str, member: &str) -> Api<Response> {
        if self.hosted() {
            return fail(
                403,
                "On this server, people sign in with a code sent to their email.",
            );
        }
        let caller = self.user(req)?;
        self.role(workspace, &caller.id)?;
        if member == caller.id {
            return self.own_link(req);
        }
        if self.member_role(workspace, member)?.is_none() {
            return fail(404, "That person isn’t in this workspace.");
        }
        if !self.outranks(workspace, &caller.id, member)? {
            return fail(
                403,
                "Owners and admins make sign-in links only for those ranked below them here.",
            );
        }
        let Some(email) = self.email_of(member)? else {
            return fail(404, "That person isn’t in this workspace.");
        };
        self.link_allowance(&caller.id)?;
        let link = LinkFor {
            email,
            made_by: caller.id.clone(),
            what: LinkWhat::Member {
                workspace: workspace.to_string(),
                user: member.to_string(),
            },
        };
        json(&self.make_link(req, link, LINK_TTL_MS)?)
    }

    fn email_of(&self, user_id: &str) -> Api<Option<String>> {
        #[derive(Deserialize)]
        struct EmailRow {
            email: String,
        }
        Ok(self
            .sql
            .exec("SELECT email FROM users WHERE id = ?", vec![user_id.into()])?
            .to_array::<EmailRow>()?
            .pop()
            .map(|row| row.email))
    }

    fn create_user(&self, email: String, name: String) -> Api<User> {
        let user = User {
            id: random_hex(8)?,
            email,
            name,
        };
        self.sql.exec(
            "INSERT INTO users (id, email, name, created_at_ms) VALUES (?, ?, ?, ?)",
            vec![
                user.id.clone().into(),
                user.email.clone().into(),
                user.name.clone().into(),
                now_ms().into(),
            ],
        )?;
        Ok(user)
    }

    /// Starts a session for the user and returns its token.
    fn start_session(&self, user_id: &str) -> Api<String> {
        let token = random_hex(32)?;
        self.sql.exec(
            "INSERT INTO sessions (token_hash, user_id, expires_at_ms) VALUES (?, ?, ?)",
            vec![
                sha256_hex(&token).into(),
                user_id.into(),
                (now_ms() + SESSION_TTL_MS).into(),
            ],
        )?;
        Ok(token)
    }

    async fn logout(&self, req: &Request) -> Api<Response> {
        let Some(token) = bearer_token(req) else {
            return no_content();
        };
        let hash = sha256_hex(&token);
        let user_id = self
            .sql
            .exec(
                "SELECT user_id FROM sessions WHERE token_hash = ?",
                vec![hash.clone().into()],
            )?
            .to_array::<UserIdRow>()?
            .pop()
            .map(|row| row.user_id);
        self.sql.exec(
            "DELETE FROM sessions WHERE token_hash = ?",
            vec![hash.clone().into()],
        )?;
        // Its open chat connections close too, in every workspace; the same
        // person's other devices stay connected.
        if let Some(user_id) = user_id {
            let workspaces: Vec<WorkspaceId> = self
                .sql
                .exec(
                    "SELECT workspace_id FROM members WHERE user_id = ?",
                    vec![user_id.into()],
                )?
                .to_array()?;
            let session = serde_json::json!({ "session": session_id(&hash) });
            for workspace in workspaces {
                self.tell(&workspace.workspace_id, "close-session", &session)
                    .await;
            }
        }
        no_content()
    }

    // --- The signed-in user ---

    fn me(&self, req: &Request) -> Api<Response> {
        let user = self.user(req)?;
        let workspaces = self
            .sql
            .exec(
                "SELECT w.id, w.name, m.role, w.members_can_invite, m.guest FROM members m
                 JOIN workspaces w ON w.id = m.workspace_id
                 WHERE m.user_id = ? ORDER BY m.joined_at_ms",
                vec![user.id.clone().into()],
            )?
            .to_array::<WorkspaceRow>()?
            .into_iter()
            .map(Workspace::from)
            // Where their time as a guest is up, not any more.
            .filter(|workspace| {
                !workspace
                    .guest
                    .as_ref()
                    .is_some_and(|guest| guest.ended(now_ms()))
            })
            .collect::<Vec<_>>();
        let mut workspaces = workspaces;
        for workspace in &mut workspaces {
            workspace.primary_owner_id = self.primary_owner(&workspace.id)?;
        }
        let invites = self
            .sql
            .exec(
                &format!("{INVITE_COLUMNS} WHERE i.email = ? ORDER BY i.created_at_ms"),
                vec![user.email.clone().into()],
            )?
            .to_array()?;
        let email_missed = self.count(
            "SELECT email_missed AS n FROM users WHERE id = ?",
            vec![user.id.clone().into()],
        )? != 0;
        json(&Me {
            user,
            workspaces,
            invites,
            email_missed,
        })
    }

    async fn update_me(&self, req: &Request, body: UpdateMe) -> Api<Response> {
        let mut user = self.user(req)?;
        // Checked before anything is saved, so a refused name changes nothing.
        let name = match body.name {
            Some(name) => {
                let name = clean_name(&name)?;
                if is_broadcast_name(&name) {
                    return fail(
                        400,
                        &format!(
                            "“{name}” is kept for mentioning everyone at once. Pick another name."
                        ),
                    );
                }
                Some(name)
            }
            None => None,
        };
        if let Some(on) = body.email_missed {
            self.sql.exec(
                "UPDATE users SET email_missed = ? WHERE id = ?",
                vec![i64::from(on).into(), user.id.clone().into()],
            )?;
        }
        let Some(name) = name else {
            return json(&user);
        };
        user.name = name;
        self.sql.exec(
            "UPDATE users SET name = ? WHERE id = ?",
            vec![user.name.clone().into(), user.id.clone().into()],
        )?;
        let workspaces: Vec<WorkspaceRoleRow> = self
            .sql
            .exec(
                "SELECT workspace_id, role FROM members WHERE user_id = ?",
                vec![user.id.clone().into()],
            )?
            .to_array()?;
        for workspace in workspaces {
            self.tell_workspace(&workspace.workspace_id, &user, workspace.role, None)
                .await;
        }
        json(&user)
    }

    /// Emails someone about direct messages and mentions they haven't read
    /// in a workspace, if they're still in it and want these emails.
    fn email_missed(&self, news: MissedNews, req: &Request) -> Api<Response> {
        if news.missed.is_empty()
            || !self.email_on(dev_tools(&self.env))
            || self.member_role(&news.workspace, &news.user_id)?.is_none()
        {
            return no_content();
        }
        // A guest whose time is up hears nothing more, even before they're
        // taken out.
        if self
            .guest_of(&news.workspace, &news.user_id)?
            .is_some_and(|guest| guest.ended(now_ms()))
        {
            return no_content();
        }
        #[derive(Deserialize)]
        struct Row {
            email: String,
            email_missed: i64,
            workspace_name: String,
        }
        let Some(row) = self
            .sql
            .exec(
                "SELECT u.email, u.email_missed, w.name AS workspace_name
                 FROM users u, workspaces w WHERE u.id = ? AND w.id = ?",
                vec![news.user_id.into(), news.workspace.into()],
            )?
            .to_array::<Row>()?
            .pop()
        else {
            return no_content();
        };
        if row.email_missed == 0 {
            return no_content();
        }
        let site = self.site_name(req);
        let message = mail::missed(
            &row.email,
            &row.workspace_name,
            &news.missed,
            news.more,
            site.as_deref(),
        );
        // A development server's workspaces are told so through DEV_TOOLS,
        // as their request isn't from this computer. (A deployed server
        // with DEV_TOOLS set by mistake would keep these in its inbox,
        // which only this computer can open.)
        if let Err(error) = self.send(&message, dev_tools(&self.env), None) {
            console_error!("emailing about missed messages failed: {error}");
            return fail(502, "Could not send the email.");
        }
        no_content()
    }

    // --- Workspaces ---

    async fn create_workspace(&self, req: &Request, body: CreateWorkspace) -> Api<Response> {
        let user = self.user(req)?;
        let name = clean_name(&body.name)?;
        if !self.may_create_workspace()? {
            return fail(
                403,
                "This server already has its workspace. Ask its owner for an invite.",
            );
        }
        let workspace = Workspace {
            id: random_hex(8)?,
            name,
            role: Role::Owner,
            members_can_invite: false,
            primary_owner_id: Some(user.id.clone()),
            guest: None,
        };
        // Whoever makes it is its primary owner.
        self.sql.exec(
            "INSERT INTO workspaces (id, name, created_at_ms, primary_owner) VALUES (?, ?, ?, ?)",
            vec![
                workspace.id.clone().into(),
                workspace.name.clone().into(),
                now_ms().into(),
                user.id.clone().into(),
            ],
        )?;
        self.add_member(&workspace.id, &user.id, Role::Owner)?;
        let joined = self.membership(&workspace.id, &user.id)?;
        self.tell_workspace(
            &workspace.id,
            &user,
            Role::Owner,
            joined.map(|m| m.joined_at_ms),
        )
        .await;
        json(&workspace)
    }

    fn members(&self, req: &Request, workspace: &str) -> Api<Response> {
        let user = self.user(req)?;
        self.role(workspace, &user.id)?;
        // Guests see who's in their channels, not the workspace's list.
        if self.guest_of(workspace, &user.id)?.is_some() {
            return fail(403, "Guests see only the people in their channels.");
        }
        let primary = self.primary_owner(workspace)?;
        let rows: Vec<MemberRow> = self
            .sql
            .exec(
                "SELECT u.id AS user_id, u.email, u.name, m.role, m.guest FROM members m
                 JOIN users u ON u.id = m.user_id
                 WHERE m.workspace_id = ? ORDER BY m.joined_at_ms",
                vec![workspace.into()],
            )?
            .to_array()?;
        let members: Vec<Member> = rows
            .into_iter()
            .map(|row| row.into_member(primary.as_deref()))
            .collect();
        json(&members)
    }

    /// Changes someone's role: owners change admins' and members', only the
    /// primary owner makes or unmakes owners, and nobody changes theirs.
    async fn update_member(
        &self,
        req: &Request,
        workspace: &str,
        user_id: &str,
        body: UpdateMember,
    ) -> Api<Response> {
        let caller = self.user(req)?;
        let mine = self.role(workspace, &caller.id)?;
        let Some(theirs) = self.member_role(workspace, user_id)? else {
            return fail(404, "That person isn’t in this workspace.");
        };
        // A guest given a role is a full member: owners and admins do that,
        // to member, an owner to admin too, the primary owner to owner.
        if self.guest_of(workspace, user_id)?.is_some() {
            let primary = self.primary_owner(workspace)?;
            let allowed = match body.role {
                Role::Member => mine.manages_people(),
                Role::Admin => mine == Role::Owner,
                Role::Owner => primary.as_deref() == Some(caller.id.as_str()),
            };
            if !allowed {
                return fail(403, "You can’t give a guest that role.");
            }
            self.sql.exec(
                "UPDATE members SET role = ?, guest = NULL WHERE workspace_id = ? AND user_id = ?",
                vec![body.role.as_str().into(), workspace.into(), user_id.into()],
            )?;
            self.forget_links_of(user_id)?;
            let member = self.member(workspace, user_id)?;
            let user = User {
                id: member.user_id.clone(),
                email: member.email.clone(),
                name: member.name.clone(),
            };
            self.tell_workspace(workspace, &user, member.role, None)
                .await;
            return json(&member);
        }
        if mine != Role::Owner {
            return fail(403, "Only the workspace’s owners can change roles.");
        }
        let primary = self.primary_owner(workspace)?;
        if primary.as_deref() == Some(user_id) {
            return fail(
                409,
                "The primary owner stays an owner. To step down, make someone else the \
                 primary owner first.",
            );
        }
        if (theirs == Role::Owner || body.role == Role::Owner)
            && theirs != body.role
            && primary.as_deref() != Some(caller.id.as_str())
        {
            return fail(403, "Only the primary owner can make or unmake owners.");
        }
        self.sql.exec(
            "UPDATE members SET role = ? WHERE workspace_id = ? AND user_id = ?",
            vec![body.role.as_str().into(), workspace.into(), user_id.into()],
        )?;
        // Ranks changed: links made by or for them go.
        self.forget_links_of(user_id)?;
        let member = self.member(workspace, user_id)?;
        let user = User {
            id: member.user_id.clone(),
            email: member.email.clone(),
            name: member.name.clone(),
        };
        self.tell_workspace(workspace, &user, member.role, None)
            .await;
        json(&member)
    }

    /// Removes someone from a workspace: owners can remove anyone else,
    /// admins only members. Their account stays, as do their other
    /// workspaces; this one's object signs them out of it.
    async fn remove_member(&self, req: &Request, workspace: &str, user_id: &str) -> Api<Response> {
        let caller = self.user(req)?;
        let mine = self.role(workspace, &caller.id)?;
        if caller.id == user_id {
            return fail(400, "You can’t remove yourself.");
        }
        let Some(theirs) = self.member_role(workspace, user_id)? else {
            return fail(404, "That person isn’t in this workspace.");
        };
        let primary = self.primary_owner(workspace)?;
        if primary.as_deref() == Some(user_id) {
            return fail(403, "The primary owner can’t be removed.");
        }
        if theirs == Role::Owner && primary.as_deref() != Some(caller.id.as_str()) {
            return fail(403, "Only the primary owner can remove owners.");
        }
        if !mine.may_remove(theirs) {
            return fail(
                403,
                if mine.manages_people() {
                    "Only owners can remove admins and owners."
                } else {
                    "Only owners and admins can remove people."
                },
            );
        }
        let member = self.member(workspace, user_id)?;
        self.sql.exec(
            "DELETE FROM members WHERE workspace_id = ? AND user_id = ?",
            vec![workspace.into(), user_id.into()],
        )?;
        self.forget_links_of(user_id)?;
        // From here the directory refuses them; the workspace closes what
        // they have open there now, or as soon as it hears.
        let removal = Removal {
            user_id: user_id.to_string(),
            name: member.name,
            removed_at_ms: now_ms(),
        };
        self.tell(workspace, "remove-person", &removal).await;
        no_content()
    }

    /// Hands the workspace's primary ownership to someone else in it, who
    /// becomes an owner if they weren't: its primary owner only, who stays
    /// an owner.
    async fn transfer_ownership(
        &self,
        req: &Request,
        workspace: &str,
        body: TransferOwnership,
    ) -> Api<Response> {
        let caller = self.user(req)?;
        self.role(workspace, &caller.id)?;
        if self.primary_owner(workspace)?.as_deref() != Some(caller.id.as_str()) {
            return fail(403, "Only the primary owner can hand the workspace over.");
        }
        if body.user_id == caller.id {
            return fail(400, "You’re its primary owner already.");
        }
        if self.guest_of(workspace, &body.user_id)?.is_some() {
            return fail(409, "Make them a full member first.");
        }
        let Some(theirs) = self.member_role(workspace, &body.user_id)? else {
            return fail(404, "That person isn’t in this workspace.");
        };
        self.sql.exec(
            "UPDATE members SET role = 'owner' WHERE workspace_id = ? AND user_id = ?",
            vec![workspace.into(), body.user_id.clone().into()],
        )?;
        self.sql.exec(
            "UPDATE workspaces SET primary_owner = ? WHERE id = ?",
            vec![body.user_id.clone().into(), workspace.into()],
        )?;
        // Ranks changed: links made by or for either go.
        self.forget_links_of(&body.user_id)?;
        self.forget_links_of(&caller.id)?;
        if theirs != Role::Owner {
            let member = self.member(workspace, &body.user_id)?;
            let user = User {
                id: member.user_id.clone(),
                email: member.email.clone(),
                name: member.name.clone(),
            };
            self.tell_workspace(workspace, &user, Role::Owner, None)
                .await;
        }
        // Everyone's apps learn who it is now.
        let settings = Settings {
            members_can_invite: self.members_can_invite(workspace)?,
            primary_owner_id: Some(body.user_id.clone()),
        };
        self.tell(workspace, "settings", &settings).await;
        json(&self.workspace_for(workspace, &caller.id)?)
    }

    /// The workspace's primary owner. Workspaces from before primary owners
    /// get one now: the owner who joined first. One whose primary owner is
    /// no longer an owner gets the same.
    fn primary_owner(&self, workspace: &str) -> Api<Option<String>> {
        #[derive(Deserialize)]
        struct Primary {
            primary_owner: Option<String>,
        }
        let stored = self
            .sql
            .exec(
                "SELECT primary_owner FROM workspaces WHERE id = ?",
                vec![workspace.into()],
            )?
            .to_array::<Primary>()?
            .pop()
            .and_then(|row| row.primary_owner);
        if let Some(stored) = &stored
            && self.member_role(workspace, stored)? == Some(Role::Owner)
        {
            return Ok(Some(stored.clone()));
        }
        #[derive(Deserialize)]
        struct Owner {
            user_id: String,
        }
        let first = self
            .sql
            .exec(
                "SELECT user_id FROM members WHERE workspace_id = ? AND role = 'owner'
                 ORDER BY joined_at_ms LIMIT 1",
                vec![workspace.into()],
            )?
            .to_array::<Owner>()?
            .pop()
            .map(|row| row.user_id);
        if let Some(first) = &first {
            self.sql.exec(
                "UPDATE workspaces SET primary_owner = ? WHERE id = ?",
                vec![first.clone().into(), workspace.into()],
            )?;
        }
        Ok(first)
    }

    /// Changes a workspace's settings: owners and admins.
    async fn update_workspace(
        &self,
        req: &Request,
        workspace: &str,
        body: UpdateWorkspace,
    ) -> Api<Response> {
        let caller = self.manager(req, workspace)?;
        self.sql.exec(
            "UPDATE workspaces SET members_can_invite = ? WHERE id = ?",
            vec![i64::from(body.members_can_invite).into(), workspace.into()],
        )?;
        let settings = Settings {
            members_can_invite: body.members_can_invite,
            primary_owner_id: None,
        };
        self.tell(workspace, "settings", &settings).await;
        json(&self.workspace_for(workspace, &caller.id)?)
    }

    // --- Invites ---

    fn invites(&self, req: &Request, workspace: &str) -> Api<Response> {
        self.manager(req, workspace)?;
        let invites: Vec<Invite> = self
            .sql
            .exec(
                &format!("{INVITE_COLUMNS} WHERE i.workspace_id = ? ORDER BY i.created_at_ms"),
                vec![workspace.into()],
            )?
            .to_array()?;
        json(&self.with_guests(invites)?)
    }

    async fn create_invite(
        &self,
        req: &Request,
        workspace: &str,
        body: CreateInvite,
    ) -> Api<Response> {
        let inviter = self.user(req)?;
        let role = self.role(workspace, &inviter.id)?;
        if self.guest_of(workspace, &inviter.id)?.is_some() {
            return fail(403, "Guests can’t invite people.");
        }
        if !role.may_invite(self.members_can_invite(workspace)?) {
            return fail(403, "Only owners and admins can invite people here.");
        }
        // Without email, an invitation's link is how they sign in, and
        // whoever has it does: owners and admins make those.
        let emailing = self.email_on(self.dev(req));
        if !emailing && !role.manages_people() {
            return fail(
                403,
                "This server doesn’t send email, so owners and admins invite people, with a link \
                 to send them.",
            );
        }
        // As a guest: where to, checked, and owners and admins only.
        let guest = match body.guest {
            Some(guest) => {
                if !role.manages_people() {
                    return fail(403, "Only owners and admins can invite guests.");
                }
                let mut channels: Vec<String> = Vec::new();
                for id in guest.channel_ids {
                    if !plain(&id) {
                        return fail(400, "That channel can’t be named.");
                    }
                    if !channels.contains(&id) {
                        channels.push(id);
                    }
                }
                if channels.is_empty() || channels.len() > MAX_GUEST_CHANNELS {
                    return fail(
                        400,
                        &format!(
                            "A guest is invited into one channel or more, up to \
                             {MAX_GUEST_CHANNELS}."
                        ),
                    );
                }
                if guest.single_channel && channels.len() != 1 {
                    return fail(400, "A single-channel guest is invited into one channel.");
                }
                if guest.until_ms.is_some_and(|until| until <= now_ms()) {
                    return fail(400, "A guest’s access ends later than now.");
                }
                Some(GuestInvite {
                    channel_ids: channels,
                    single_channel: guest.single_channel,
                    until_ms: guest.until_ms,
                })
            }
            None => None,
        };
        let email = clean_email(&body.email)?;
        let too_many = "That's a lot of invitations. Try again later.";
        if !self.allow(
            &format!("invite-by:{}", inviter.id),
            INVITES_PER_PERSON_PER_DAY,
            DAY_MS,
        )? {
            return fail(429, too_many);
        }
        if let Some(client) = client_of(req)
            && !self.allow(
                &format!("invite-from:{client}"),
                INVITES_PER_CLIENT_PER_HOUR,
                HOUR_MS,
            )?
        {
            return fail(429, too_many);
        }
        let already_member = self.count(
            "SELECT COUNT(*) AS n FROM members m JOIN users u ON u.id = m.user_id
             WHERE m.workspace_id = ? AND u.email = ?",
            vec![workspace.into(), email.clone().into()],
        )?;
        if already_member > 0 {
            return fail(409, "That person is already in this workspace.");
        }
        // Allowed for before the invitation's made, so a refusal leaves
        // none behind.
        let wants_link = !self.hosted() && !emailing && self.in_no_workspace(&email)?;
        if wants_link {
            self.link_allowance(&inviter.id)?;
        }

        // Inviting the same address twice keeps the first invitation, unless
        // it's as something else: an owner or admin changes it to what they
        // ask for now; anyone else is told it's waiting already.
        #[derive(Deserialize)]
        struct WaitingRow {
            guest: Option<String>,
        }
        let waiting = self
            .sql
            .exec(
                "SELECT guest FROM invites WHERE workspace_id = ? AND email = ?",
                vec![workspace.into(), email.clone().into()],
            )?
            .to_array::<WaitingRow>()?
            .pop();
        if let Some(waiting) = waiting {
            let before: Option<GuestInvite> = waiting
                .guest
                .as_deref()
                .map(|guest| serde_json::from_str(guest).unwrap_or_default());
            if before != guest {
                if !role.manages_people() {
                    return fail(409, "That address has an invitation waiting already.");
                }
                let json = guest
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(|error| Failure(500, error.to_string()))?;
                self.sql.exec(
                    "UPDATE invites SET guest = ?, invited_by = ? WHERE workspace_id = ? AND email = ?",
                    vec![
                        json.into(),
                        inviter.id.clone().into(),
                        workspace.into(),
                        email.clone().into(),
                    ],
                )?;
            }
        }
        let guest_json = guest
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| Failure(500, error.to_string()))?;
        self.sql.exec(
            "INSERT OR IGNORE INTO invites (id, workspace_id, email, invited_by, created_at_ms,
                 guest)
             VALUES (?, ?, ?, ?, ?, ?)",
            vec![
                random_hex(8)?.into(),
                workspace.into(),
                email.clone().into(),
                inviter.id.clone().into(),
                now_ms().into(),
                guest_json.into(),
            ],
        )?;
        let mut invite: Invite = self
            .sql
            .exec(
                &format!("{INVITE_COLUMNS} WHERE i.workspace_id = ? AND i.email = ?"),
                vec![workspace.into(), email.clone().into()],
            )?
            .one()?;
        invite.guest = self.invite_guest(&invite.id)?;

        let site = self.site_name(req);
        let link = self.web_app(req).map(|mut app| {
            // Under any path APP_URL has: "https://example.com/chat/" signs in
            // at "/chat/signin".
            if !app.path().ends_with('/') {
                let path = format!("{}/", app.path());
                app.set_path(&path);
            }
            let mut link = app.join("signin").unwrap_or(app);
            link.query_pairs_mut().append_pair("email", &email);
            link.to_string()
        });
        let message = mail::invitation(
            &email,
            &invite.invited_by,
            &invite.workspace_name,
            link.as_deref(),
            site.as_deref(),
        );
        // Inviting the same address again within the hour, or an address
        // that's had several invitations today, records the invitation
        // without emailing it again, and says so. Either way it stands, and
        // the invitee sees it as soon as they sign in.
        let emailed_lately = !self.allow(
            &format!("invite-email-workspace:{workspace}:{email}"),
            1,
            HOUR_MS,
        )?;
        let quiet = emailed_lately
            || !self.allow(
                &format!("invite-email-to:{email}"),
                INVITE_EMAILS_PER_ADDRESS_PER_DAY,
                DAY_MS,
            )?;
        let emailed = !quiet
            && emailing
            && match self.deliver(&message, req) {
                Ok(sent) => sent,
                Err(error) => {
                    console_error!("sending invite email failed: {error}");
                    false
                }
            };
        invite.emailed = Some(emailed);
        // Without email, a link to send however they like, which signs them
        // in: for someone in no workspace here, who has no other way.
        if wants_link {
            let link = LinkFor {
                email: email.clone(),
                made_by: inviter.id.clone(),
                what: LinkWhat::Invite {
                    invite: invite.id.clone(),
                },
            };
            invite.link = Some(self.make_link(req, link, INVITE_LINK_TTL_MS)?);
        }
        json(&invite)
    }

    fn revoke_invite(&self, req: &Request, workspace: &str, invite: &str) -> Api<Response> {
        self.manager(req, workspace)?;
        // Its link goes with it.
        self.sql.exec(
            "DELETE FROM one_time_links WHERE invite_id = ?",
            vec![invite.into()],
        )?;
        self.sql.exec(
            "DELETE FROM invites WHERE id = ? AND workspace_id = ?",
            vec![invite.into(), workspace.into()],
        )?;
        no_content()
    }

    async fn accept_invite(&self, req: &Request, invite: &str) -> Api<Response> {
        let user = self.user(req)?;
        // Signing in proved the user owns the address the invite was sent to.
        let Some(invite) = self
            .sql
            .exec(
                &format!("{INVITE_COLUMNS} WHERE i.id = ? AND i.email = ?"),
                vec![invite.into(), user.email.clone().into()],
            )?
            .to_array::<Invite>()?
            .pop()
        else {
            return fail(404, "That invitation no longer exists.");
        };
        let guest = self.invite_guest(&invite.id)?;
        let invited_by = self.invited_by(&invite.id)?;
        let new = self.membership(&invite.workspace_id, &user.id)?.is_none();
        self.add_member(&invite.workspace_id, &user.id, Role::Member)?;
        // Someone already in it keeps their role; someone new invited as a
        // guest is one.
        let channels = match (&guest, new) {
            (Some(guest), true) => {
                let access = GuestAccess {
                    single_channel: guest.single_channel,
                    until_ms: guest.until_ms,
                };
                self.sql.exec(
                    "UPDATE members SET guest = ? WHERE workspace_id = ? AND user_id = ?",
                    vec![
                        serde_json::to_string(&access)
                            .map_err(|error| Failure(500, error.to_string()))?
                            .into(),
                        invite.workspace_id.clone().into(),
                        user.id.clone().into(),
                    ],
                )?;
                guest.channel_ids.clone()
            }
            _ => Vec::new(),
        };
        self.sql.exec(
            "DELETE FROM invites WHERE id = ?",
            vec![invite.id.clone().into()],
        )?;
        self.sql.exec(
            "DELETE FROM one_time_links WHERE invite_id = ?",
            vec![invite.id.into()],
        )?;
        let workspace = self.workspace_for(&invite.workspace_id, &user.id)?;
        let joined = self.membership(&invite.workspace_id, &user.id)?;
        if let Some(until) = guest.as_ref().and_then(|guest| guest.until_ms)
            && new
        {
            self.wake_by(until).await?;
        }
        let invited_by = (!channels.is_empty()).then_some(invited_by).flatten();
        self.tell_workspace_joining(
            &invite.workspace_id,
            &user,
            workspace.role,
            joined.map(|m| m.joined_at_ms),
            channels,
            invited_by,
        )
        .await;
        json(&workspace)
    }

    // --- Development ---

    /// Whether to offer the development shortcuts: the server has
    /// `DEV_TOOLS=true` and is answering on this computer. Both are checked so
    /// a deployed server can't turn them on by mistake.
    fn dev(&self, req: &Request) -> bool {
        let local = req
            .url()
            .is_ok_and(|url| matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")));
        local && dev_tools(&self.env)
    }

    /// Signs in as one of the made-up [`DEV_PEOPLE`], without a code. The
    /// first time, this creates all of them, their workspace, and a private
    /// channel for Ana and Bob.
    async fn dev_sign_in(&self, body: DevSignIn) -> Api<Response> {
        let Some(wanted) = DEV_PEOPLE
            .iter()
            .position(|name| name.eq_ignore_ascii_case(body.name.trim()))
        else {
            return fail(400, "Pick one of the development people.");
        };

        let mut people = Vec::new();
        for name in DEV_PEOPLE {
            let email = format!("{}@yaklet.test", name.to_lowercase());
            let user = match self.user_by_email(&email)? {
                Some(user) => user,
                None => self.create_user(email, name.to_string())?,
            };
            people.push(user);
        }

        let new = self.count(
            "SELECT COUNT(*) AS n FROM workspaces WHERE id = ?",
            vec![DEV_WORKSPACE_ID.into()],
        )? == 0;
        if new {
            self.sql.exec(
                "INSERT INTO workspaces (id, name, created_at_ms) VALUES (?, ?, ?)",
                vec![
                    DEV_WORKSPACE_ID.into(),
                    DEV_WORKSPACE_NAME.into(),
                    now_ms().into(),
                ],
            )?;
            for (i, user) in people.iter().enumerate() {
                let role = if i == 0 { Role::Owner } else { Role::Member };
                self.add_member(DEV_WORKSPACE_ID, &user.id, role)?;
            }
            for (i, user) in people.iter().enumerate() {
                let role = if i == 0 { Role::Owner } else { Role::Member };
                self.tell_workspace(DEV_WORKSPACE_ID, user, role, None)
                    .await;
            }
            let seed = DevSeed {
                private_channels: vec![SeedChannel {
                    name: "managers".to_string(),
                    member_ids: vec![people[0].id.clone(), people[1].id.clone()],
                }],
            };
            self.tell(DEV_WORKSPACE_ID, "dev-seed", &seed).await;
        }

        let user = people.swap_remove(wanted);
        let token = self.start_session(&user.id)?;
        json(&Session { token, user })
    }

    // --- Called by the Worker ---

    /// Tells the Worker who is calling, if they belong to `workspace`.
    async fn authorize(&self, req: &Request, workspace: &str) -> Api<Response> {
        let (user, session) = self.session(req)?;
        let Some(membership) = self.membership(workspace, &user.id)? else {
            return fail(404, "No such workspace.");
        };
        let guest = self.guest_of(workspace, &user.id)?;
        // A guest whose time is up is taken out, as if removed, the first
        // time they come back; their app then forgets the workspace.
        if guest.as_ref().is_some_and(|guest| guest.ended(now_ms())) {
            self.end_guest(workspace, &user.id, &user.name).await?;
            return fail(404, "Your access to this workspace as a guest has ended.");
        }
        // A guest's sockets close when their time is up, as when a session
        // runs out.
        let expires = match guest.as_ref().and_then(|guest| guest.until_ms) {
            Some(until) => session.expires_at_ms.min(until),
            None => session.expires_at_ms,
        };
        json(&Identity {
            guest: guest.is_some(),
            user_id: user.id,
            name: user.name,
            session: Some(session.id),
            expires_at_ms: Some(expires),
            role: Some(membership.role),
            joined_at_ms: Some(membership.joined_at_ms),
            hosting: Vec::new(),
        })
    }

    // --- Helpers ---

    /// A hosted server takes any number of workspaces; a self-hosted one takes one.
    fn may_create_workspace(&self) -> Api<bool> {
        Ok(self.hosted() || self.count("SELECT COUNT(*) AS n FROM workspaces", vec![])? == 0)
    }

    /// Whether this is the multi-tenant hosted service rather than one team's own server.
    fn hosted(&self) -> bool {
        self.env
            .var("HOSTED")
            .is_ok_and(|value| value.to_string() == "true")
    }

    /// The user the request's bearer token belongs to, with that session.
    fn session(&self, req: &Request) -> Api<(User, SessionRow)> {
        let Some(token) = bearer_token(req) else {
            return fail(401, "Sign in first.");
        };
        let hash = sha256_hex(&token);
        let row = self
            .sql
            .exec(
                "SELECT u.id, u.email, u.name, s.expires_at_ms FROM sessions s
                 JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ? AND s.expires_at_ms > ?",
                vec![hash.clone().into(), now_ms().into()],
            )?
            .to_array::<UserSessionRow>()?
            .pop();
        match row {
            Some(row) => Ok((
                User {
                    id: row.id,
                    email: row.email,
                    name: row.name,
                },
                SessionRow {
                    id: session_id(&hash),
                    expires_at_ms: row.expires_at_ms,
                },
            )),
            None => fail(401, "Your session has ended. Sign in again."),
        }
    }

    /// The user the request's bearer token belongs to.
    fn user(&self, req: &Request) -> Api<User> {
        Ok(self.session(req)?.0)
    }

    /// The user's role in the workspace. Fails the same way for a workspace
    /// that does not exist and one the user is not in.
    fn role(&self, workspace: &str, user_id: &str) -> Api<Role> {
        let row = self
            .sql
            .exec(
                "SELECT role FROM members WHERE workspace_id = ? AND user_id = ?",
                vec![workspace.into(), user_id.into()],
            )?
            .to_array::<RoleRow>()?
            .pop();
        match row {
            Some(row) => Ok(row.role),
            None => fail(404, "No such workspace."),
        }
    }

    /// The signed-in user, if they're an owner or admin of the workspace.
    fn manager(&self, req: &Request, workspace: &str) -> Api<User> {
        let user = self.user(req)?;
        if self.role(workspace, &user.id)?.manages_people() {
            Ok(user)
        } else {
            fail(403, "Only owners and admins can do that.")
        }
    }

    /// Someone's role in the workspace and when they joined it, or `None`
    /// if they aren't in it.
    fn membership(&self, workspace: &str, user_id: &str) -> Api<Option<MembershipRow>> {
        Ok(self
            .sql
            .exec(
                "SELECT role, joined_at_ms FROM members WHERE workspace_id = ? AND user_id = ?",
                vec![workspace.into(), user_id.into()],
            )?
            .to_array::<MembershipRow>()?
            .pop())
    }

    /// Someone's role in the workspace, or `None` if they aren't in it.
    fn member_role(&self, workspace: &str, user_id: &str) -> Api<Option<Role>> {
        Ok(self
            .sql
            .exec(
                "SELECT role FROM members WHERE workspace_id = ? AND user_id = ?",
                vec![workspace.into(), user_id.into()],
            )?
            .to_array::<RoleRow>()?
            .pop()
            .map(|row| row.role))
    }

    fn member(&self, workspace: &str, user_id: &str) -> Api<Member> {
        let row: MemberRow = self
            .sql
            .exec(
                "SELECT u.id AS user_id, u.email, u.name, m.role, m.guest FROM members m
                 JOIN users u ON u.id = m.user_id
                 WHERE m.workspace_id = ? AND m.user_id = ?",
                vec![workspace.into(), user_id.into()],
            )?
            .one()?;
        Ok(row.into_member(self.primary_owner(workspace)?.as_deref()))
    }

    /// What a guest may reach, or `None` for a member.
    fn guest_of(&self, workspace: &str, user_id: &str) -> Api<Option<GuestAccess>> {
        #[derive(Deserialize)]
        struct GuestRow {
            guest: Option<String>,
        }
        Ok(self
            .sql
            .exec(
                "SELECT guest FROM members WHERE workspace_id = ? AND user_id = ?",
                vec![workspace.into(), user_id.into()],
            )?
            .to_array::<GuestRow>()?
            .pop()
            .and_then(|row| row.guest)
            // One that can't be read is still a guest, with the least.
            .map(|guest| serde_json::from_str(&guest).unwrap_or_default()))
    }

    /// Where an invitation as a guest is to, if it's one.
    fn invite_guest(&self, invite: &str) -> Api<Option<GuestInvite>> {
        #[derive(Deserialize)]
        struct GuestRow {
            guest: Option<String>,
        }
        Ok(self
            .sql
            .exec(
                "SELECT guest FROM invites WHERE id = ?",
                vec![invite.into()],
            )?
            .to_array::<GuestRow>()?
            .pop()
            .and_then(|row| row.guest)
            .and_then(|guest| serde_json::from_str(&guest).ok()))
    }

    /// Takes a guest whose time is up out of the workspace, as if removed.
    async fn end_guest(&self, workspace: &str, user_id: &str, name: &str) -> Api<()> {
        self.sql.exec(
            "DELETE FROM members WHERE workspace_id = ? AND user_id = ?",
            vec![workspace.into(), user_id.into()],
        )?;
        let removal = Removal {
            user_id: user_id.to_string(),
            name: name.to_string(),
            removed_at_ms: now_ms(),
        };
        self.tell(workspace, "remove-person", &removal).await;
        Ok(())
    }

    /// Ends every guest's access that's up, then sets the alarm for the
    /// next to end, so they're gone when it ends, not when they come back:
    /// out of People, sent no more email, and free to be invited again.
    async fn end_guests(&self) -> Api<()> {
        #[derive(Deserialize)]
        struct GuestRow {
            workspace_id: String,
            user_id: String,
            name: String,
            guest: String,
        }
        let rows: Vec<GuestRow> = self
            .sql
            .exec(
                "SELECT m.workspace_id, m.user_id, u.name, m.guest FROM members m
                 JOIN users u ON u.id = m.user_id WHERE m.guest IS NOT NULL",
                None,
            )?
            .to_array()?;
        let now = now_ms();
        let mut next: Option<i64> = None;
        for row in rows {
            let access: GuestAccess = serde_json::from_str(&row.guest).unwrap_or_default();
            match access.until_ms {
                Some(until) if until <= now => {
                    self.end_guest(&row.workspace_id, &row.user_id, &row.name)
                        .await?;
                }
                Some(until) => next = Some(next.map_or(until, |next| next.min(until))),
                None => {}
            }
        }
        if let Some(until) = next {
            self.wake_by(until).await?;
        }
        Ok(())
    }

    /// Sets the alarm for `at`, in milliseconds since the Unix epoch, unless
    /// it's set for sooner already.
    async fn wake_by(&self, at: i64) -> Api<()> {
        let storage = self.state.storage();
        let sooner = storage.get_alarm().await?.is_some_and(|alarm| alarm <= at);
        if !sooner {
            storage.set_alarm((at - now_ms()).max(0)).await?;
        }
        Ok(())
    }

    /// Who sent an invitation, by id.
    fn invited_by(&self, invite: &str) -> Api<Option<String>> {
        #[derive(Deserialize)]
        struct ByRow {
            invited_by: String,
        }
        Ok(self
            .sql
            .exec(
                "SELECT invited_by FROM invites WHERE id = ?",
                vec![invite.into()],
            )?
            .to_array::<ByRow>()?
            .pop()
            .map(|row| row.invited_by))
    }

    /// `invites`, each saying where to if it's as a guest.
    fn with_guests(&self, mut invites: Vec<Invite>) -> Api<Vec<Invite>> {
        for invite in &mut invites {
            invite.guest = self.invite_guest(&invite.id)?;
        }
        Ok(invites)
    }

    fn members_can_invite(&self, workspace: &str) -> Api<bool> {
        Ok(self.count(
            "SELECT COALESCE(MAX(members_can_invite), 0) AS n FROM workspaces WHERE id = ?",
            vec![workspace.into()],
        )? != 0)
    }

    /// The workspace as `user_id`, who is in it, sees it.
    fn workspace_for(&self, workspace: &str, user_id: &str) -> Api<Workspace> {
        let row: WorkspaceRow = self
            .sql
            .exec(
                "SELECT w.id, w.name, m.role, w.members_can_invite, m.guest FROM members m
                 JOIN workspaces w ON w.id = m.workspace_id
                 WHERE m.workspace_id = ? AND m.user_id = ?",
                vec![workspace.into(), user_id.into()],
            )?
            .one()?;
        let mut workspace: Workspace = row.into();
        workspace.primary_owner_id = self.primary_owner(&workspace.id)?;
        Ok(workspace)
    }

    /// Tells a workspace's object that someone joined (at `joined_at_ms`),
    /// was renamed or has a new role, so it can list them for direct
    /// messages.
    async fn tell_workspace(
        &self,
        workspace: &str,
        user: &User,
        role: Role,
        joined_at_ms: Option<i64>,
    ) {
        self.tell_workspace_joining(workspace, user, role, joined_at_ms, Vec::new(), None)
            .await;
    }

    /// As [`Self::tell_workspace`], for a guest just joined: with the
    /// channels they were invited into.
    async fn tell_workspace_joining(
        &self,
        workspace: &str,
        user: &User,
        role: Role,
        joined_at_ms: Option<i64>,
        guest_channels: Vec<String>,
        guest_invited_by: Option<String>,
    ) {
        let guest = self.guest_of(workspace, &user.id).unwrap_or(None);
        let news = PersonNews {
            person: Person {
                user_id: user.id.clone(),
                name: user.name.clone(),
                role,
                guest,
                ..Person::default()
            },
            joined_at_ms,
            guest_channels,
            guest_invited_by,
        };
        self.tell(workspace, "person", &news).await;
    }

    /// Tells a workspace's object something through the outbox: now, and
    /// again from the alarm until it answers that it has heard. Anything
    /// already waiting for that workspace goes first, so it hears things in
    /// order.
    async fn tell(&self, workspace: &str, route: &str, body: &impl serde::Serialize) {
        let body = match serde_json::to_string(body) {
            Ok(body) => body,
            Err(error) => {
                console_error!("telling {workspace} {route}: {error}");
                return;
            }
        };
        let queued = self.sql.exec(
            "INSERT INTO outbox (workspace_id, route, body) VALUES (?, ?, ?)",
            vec![workspace.into(), route.into(), body.into()],
        );
        if let Err(error) = queued {
            console_error!("queueing {route} for {workspace}: {error}");
            return;
        }
        if let Err(Failure(_, error)) = self.post_waiting(workspace).await {
            console_error!("telling {workspace} {route}: {error}");
        }
    }

    /// Posts what's waiting for `workspace`, oldest first, stopping at the
    /// first it doesn't take, which the alarm tries again later.
    async fn post_waiting(&self, workspace: &str) -> Api<()> {
        let waiting: Vec<OutboxRow> = self
            .sql
            .exec(
                "SELECT id, workspace_id, route, body, tries FROM outbox
                 WHERE workspace_id = ? ORDER BY id",
                vec![workspace.into()],
            )?
            .to_array()?;
        for item in waiting {
            let heard = match self
                .post_to_workspace(&item.workspace_id, &item.route, &item.body)
                .await
            {
                Ok(response) => (200..300).contains(&response.status_code()),
                Err(error) => {
                    console_error!("posting {} to {}: {error}", item.route, item.workspace_id);
                    false
                }
            };
            if heard || item.tries + 1 >= OUTBOX_TRIES {
                if !heard {
                    console_error!(
                        "giving up telling {} {} after {} tries",
                        item.workspace_id,
                        item.route,
                        OUTBOX_TRIES
                    );
                }
                self.sql
                    .exec("DELETE FROM outbox WHERE id = ?", vec![item.id.into()])?;
                continue;
            }
            self.sql.exec(
                "UPDATE outbox SET tries = tries + 1 WHERE id = ?",
                vec![item.id.into()],
            )?;
            let wait = (OUTBOX_RETRY_MS << item.tries.min(20)).min(OUTBOX_LONGEST_RETRY_MS);
            let storage = self.state.storage();
            // Unless it's set for sooner, for another workspace.
            let sooner = storage
                .get_alarm()
                .await?
                .is_some_and(|at| at <= now_ms() + wait);
            if !sooner {
                storage.set_alarm(wait).await?;
            }
            break;
        }
        Ok(())
    }

    /// Tries everything in the outbox again, workspace by workspace.
    async fn empty_outbox(&self) -> Api<()> {
        let workspaces: Vec<WorkspaceId> = self
            .sql
            .exec("SELECT DISTINCT workspace_id FROM outbox", None)?
            .to_array()?;
        for workspace in workspaces {
            self.post_waiting(&workspace.workspace_id).await?;
        }
        Ok(())
    }

    /// Posts `body`, some JSON, to one of a workspace object's
    /// `/internal/` routes.
    async fn post_to_workspace(
        &self,
        workspace: &str,
        route: &str,
        body: &str,
    ) -> Result<Response> {
        let headers = Headers::new();
        headers.set("Content-Type", "application/json")?;
        let request = Request::new_with_init(
            &format!("https://workspace/internal/{route}"),
            RequestInit::new()
                .with_method(Method::Post)
                .with_headers(headers)
                .with_body(Some(JsValue::from_str(body))),
        )?;
        self.env
            .durable_object("WORKSPACE")?
            .get_by_name(workspace)?
            .fetch_with_request(request)
            .await
    }

    fn add_member(&self, workspace: &str, user_id: &str, role: Role) -> Api<()> {
        let role = role.as_str();
        self.sql.exec(
            "INSERT OR IGNORE INTO members (workspace_id, user_id, role, joined_at_ms)
             VALUES (?, ?, ?, ?)",
            vec![
                workspace.into(),
                user_id.into(),
                role.into(),
                now_ms().into(),
            ],
        )?;
        Ok(())
    }

    fn user_by_email(&self, email: &str) -> Api<Option<User>> {
        Ok(self
            .sql
            .exec(
                "SELECT id, email, name FROM users WHERE email = ?",
                vec![email.into()],
            )?
            .to_array()?
            .pop())
    }

    fn code_for(&self, email: &str) -> Api<Option<CodeRow>> {
        Ok(self
            .sql
            .exec(
                "SELECT code_hash, sent_at_ms, attempts FROM login_codes WHERE email = ?",
                vec![email.into()],
            )?
            .to_array()?
            .pop())
    }

    fn count(&self, query: &str, bindings: Vec<SqlStorageValue>) -> Api<i64> {
        Ok(self.sql.exec(query, bindings)?.one::<Count>()?.n)
    }

    // --- Limits ---

    /// Counts one more `key` in its current window of `window_ms`, and says
    /// whether that's still within `max`. A window starts with the first
    /// count after the last one ended.
    fn allow(&self, key: &str, max: i64, window_ms: i64) -> Api<bool> {
        let now = now_ms();
        let row: CountRow = self
            .sql
            .exec(
                "INSERT INTO limits (key, window_start_ms, count) VALUES (?1, ?2, 1)
                 ON CONFLICT (key) DO UPDATE SET
                     count = CASE WHEN window_start_ms <= ?2 - ?3 THEN 1 ELSE count + 1 END,
                     window_start_ms =
                         CASE WHEN window_start_ms <= ?2 - ?3 THEN ?2 ELSE window_start_ms END
                 RETURNING count",
                vec![key.into(), now.into(), window_ms.into()],
            )?
            .one()?;
        // Forget windows long over, so the table stays small.
        self.sql.exec(
            "DELETE FROM limits WHERE window_start_ms < ?",
            vec![(now - 2 * DAY_MS).into()],
        )?;
        Ok(row.count <= max)
    }

    /// Whether `key` has already reached `max` in its current window, without
    /// counting another.
    fn over(&self, key: &str, max: i64, window_ms: i64) -> Api<bool> {
        let count = self.count(
            "SELECT COALESCE(MAX(count), 0) AS n FROM limits
             WHERE key = ? AND window_start_ms > ?",
            vec![key.into(), (now_ms() - window_ms).into()],
        )?;
        Ok(count >= max)
    }

    /// Sends `email`: into the inbox at `/dev/mail` on a development server,
    /// and otherwise from `EMAIL_FROM`, through Resend with a
    /// `RESEND_API_KEY`, or else Cloudflare's Email Service. `Ok(false)`
    /// when there's nowhere to send it.
    /// A real send finishes after the request is answered, so how long it
    /// takes doesn't tell anyone whether an address has an account.
    fn deliver(&self, email: &mail::Email, req: &Request) -> Result<bool> {
        let origin = req.url().ok().map(|url| url.origin().ascii_serialization());
        self.send(email, self.dev(req), origin)
    }

    /// Sends `email`, to the development inbox when `dev`, saying where to
    /// see it there if `origin` is known.
    fn send(&self, email: &mail::Email, dev: bool, origin: Option<String>) -> Result<bool> {
        if dev {
            let id: IdRow = self
                .sql
                .exec(
                    "INSERT INTO dev_mail (to_address, subject, text_body, html_body, sent_at_ms)
                     VALUES (?, ?, ?, ?, ?) RETURNING id",
                    vec![
                        email.to.clone().into(),
                        email.subject.clone().into(),
                        email.text.clone().into(),
                        email.html.clone().into(),
                        now_ms().into(),
                    ],
                )?
                .one()?;
            self.sql.exec(
                "DELETE FROM dev_mail WHERE id <= ?",
                vec![(id.id - DEV_MAIL_KEPT).into()],
            )?;
            let origin = origin.unwrap_or_else(|| "http://localhost:8787".to_string());
            console_log!(
                "✉ “{}” to {} — see it at {origin}/dev/mail?id={}",
                email.subject,
                email.to,
                id.id
            );
            return Ok(true);
        }
        // Not what it says: an invitation's link signs someone in.
        let Ok(from) = self.env.var("EMAIL_FROM") else {
            console_log!(
                "[email not sent: this server sends none] to {}: {}",
                email.to,
                email.subject
            );
            return Ok(false);
        };
        let from = from.to_string();
        // Through Resend, with the server's own key, whose free plan sends
        // a few thousand a month.
        if let Ok(key) = self.env.secret("RESEND_API_KEY") {
            let body = serde_json::json!({
                "from": format!("yaklet <{from}>"),
                "to": [email.to],
                "subject": email.subject,
                "text": email.text,
                "html": email.html,
            });
            let headers = Headers::new();
            headers.set(
                "Authorization",
                &format!("Bearer {}", key.to_string().trim()),
            )?;
            headers.set("Content-Type", "application/json")?;
            let mut init = RequestInit::new();
            init.with_method(Method::Post)
                .with_headers(headers)
                .with_body(Some(JsValue::from_str(&body.to_string())));
            let request = Request::new_with_init("https://api.resend.com/emails", &init)?;
            let to = email.to.clone();
            self.state.wait_until(async move {
                match Fetch::Request(request).send().await {
                    Ok(response) if response.status_code() < 300 => {}
                    Ok(response) => console_error!(
                        "Resend refused an email to {to}: {}",
                        response.status_code()
                    ),
                    Err(error) => console_error!("sending email to {to} failed: {error}"),
                }
            });
            return Ok(true);
        }
        let message = SendEmailBuilder::new(&from, &email.to, &email.subject);
        // Shown as "yaklet <EMAIL_FROM>" in mail apps.
        message.set_from_with_email_address(&EmailAddress::new("yaklet", &from));
        message.set_text(&email.text);
        message.set_html(&email.html);
        let sender = self.env.send_email("EMAIL")?;
        let to = email.to.clone();
        self.state.wait_until(async move {
            if let Err(error) = sender.send_with_builder(&message).await {
                console_error!("sending email to {to} failed: {error:?}");
            }
        });
        Ok(true)
    }

    /// Where the web app is, for links in emails: `APP_URL`, or the local
    /// one on a development server.
    fn web_app(&self, req: &Request) -> Option<Url> {
        // A development server links to the local web app even when APP_URL
        // is set for production.
        if self.dev(req) {
            return Url::parse("http://localhost:3000").ok();
        }
        Url::parse(&self.env.var("APP_URL").ok()?.to_string()).ok()
    }

    /// What to call this server in emails: the web app's address, or the
    /// one asked, but not "api", the web app's name for the API over its
    /// service binding. `None` when there's nothing better.
    fn site_name(&self, req: &Request) -> Option<String> {
        if let Some(app) = self.web_app(req) {
            return app.host_str().map(str::to_string);
        }
        let url = req.url().ok()?;
        let host = url.host_str()?;
        (host.contains('.') || host == "localhost").then(|| host.to_string())
    }

    // --- The development inbox ---

    fn latest_dev_mail(&self) -> Api<i64> {
        self.count("SELECT COALESCE(MAX(id), 0) AS n FROM dev_mail", vec![])
    }

    /// The newest email's id, once it's newer than `after`, or after 25
    /// seconds either way. The inbox page waits on this instead of asking
    /// every second, which filled the log.
    async fn wait_for_mail(&self, after: Option<i64>) -> Api<i64> {
        let after = after.unwrap_or(-1);
        for _ in 0..50 {
            let latest = self.latest_dev_mail()?;
            if latest != after {
                return Ok(latest);
            }
            Delay::from(std::time::Duration::from_millis(500)).await;
        }
        self.latest_dev_mail()
    }

    /// Every email the server would have sent, newest first, with the one
    /// asked for (`?id=`, or the newest) open beside them.
    fn dev_inbox(&self, req: &Request) -> Api<Response> {
        let query: InboxQuery = req.query().unwrap_or_default();
        let rows: Vec<DevMailRow> = self
            .sql
            .exec(
                "SELECT id, to_address, subject, text_body, html_body, sent_at_ms
                 FROM dev_mail ORDER BY id DESC",
                None,
            )?
            .to_array()?;
        let caught: Vec<mail::Caught> = rows.into_iter().map(Into::into).collect();
        let newest = caught.first().map_or(0, |caught| caught.id);
        let wanted = query.id.or(caught.first().map(|caught| caught.id));
        let now = now_ms();
        let items: Vec<mail::Item> = caught
            .iter()
            .map(|caught| mail::Item {
                title: caught.email.subject.clone(),
                detail: format!("{} · {}", caught.email.to, ago(now - caught.sent_at_ms)),
                href: format!("/dev/mail?id={}", caught.id),
                chosen: Some(caught.id) == wanted,
            })
            .collect();
        let shown = caught.iter().find(|caught| Some(caught.id) == wanted);
        let page = mail::inbox_page(
            "Development inbox",
            ("/dev/mail/previews", "Previews of every email"),
            &items,
            shown.map(|caught| &caught.email),
            query.view.as_deref() == Some("text"),
            &shown.map_or("/dev/mail".to_string(), |caught| {
                format!("/dev/mail?id={}", caught.id)
            }),
            Some(newest),
        );
        Ok(Response::from_html(page)?)
    }

    /// Each kind of email with made-up details, to see how they look.
    fn dev_previews(&self, req: &Request) -> Api<Response> {
        let query: InboxQuery = req.query().unwrap_or_default();
        let previews = mail::previews();
        let wanted = query.name.unwrap_or_else(|| previews[0].0.to_string());
        let items: Vec<mail::Item> = previews
            .iter()
            .map(|(name, email)| mail::Item {
                title: name.replace('-', " "),
                detail: email.subject.clone(),
                href: format!("/dev/mail/previews?name={name}"),
                chosen: *name == wanted,
            })
            .collect();
        let shown = previews.iter().find(|(name, _)| *name == wanted);
        let page = mail::inbox_page(
            "Email previews",
            ("/dev/mail", "Back to the inbox"),
            &items,
            shown.map(|(_, email)| email),
            query.view.as_deref() == Some("text"),
            &format!("/dev/mail/previews?name={wanted}"),
            None,
        );
        Ok(Response::from_html(page)?)
    }
}

fn bearer_token(req: &Request) -> Option<String> {
    let header = req.headers().get("Authorization").ok()??;
    Some(header.strip_prefix("Bearer ")?.trim().to_string())
}

/// Lowercases and sanity-checks an email address. Real validation is the
/// sign-in code arriving.
fn clean_email(email: &str) -> Api<String> {
    let email = email.trim().to_lowercase();
    let valid = email.len() <= 254
        && !email.contains(char::is_whitespace)
        && !email.chars().any(|c| c.is_control() || is_invisible(c))
        && matches!(email.split_once('@'), Some((local, domain))
            if !local.is_empty() && domain.contains('.') && !domain.contains('@'));
    if valid {
        Ok(email)
    } else {
        fail(400, "That does not look like an email address.")
    }
}

fn clean_name(name: &str) -> Api<String> {
    // No hidden characters, as a direction override would turn the text
    // after it around in everyone's lists and in invitation subjects.
    let name = visible(name);
    let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    if name.is_empty() {
        fail(400, "A name is required.")
    } else {
        Ok(name)
    }
}

fn sha256_hex(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// Codes are stored hashed together with their address, so a leaked database
/// does not reveal live codes and a code cannot be replayed for another address.
fn hash_code(email: &str, code: &str) -> String {
    sha256_hex(&format!("{email}:{code}"))
}
