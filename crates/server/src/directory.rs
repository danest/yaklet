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
    ApiError, CreateInvite, CreateWorkspace, DEV_PEOPLE, DevSignIn, Invite, Me, Member,
    RequestCode, Role, ServerInfo, Session, UpdateMe, User, VerifyCode, Workspace,
};
use yaklet_protocol::{MAX_NAME_CHARS, Person};

use crate::http::*;
use crate::{DevSeed, Identity, SeedChannel, dev_tools};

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
const SESSION_TTL_MS: i64 = 90 * DAY_MS;

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS users (
        id TEXT PRIMARY KEY,
        email TEXT NOT NULL UNIQUE,
        name TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS login_codes (
        email TEXT PRIMARY KEY,
        code_hash TEXT NOT NULL,
        sent_at_ms INTEGER NOT NULL,
        attempts INTEGER NOT NULL DEFAULT 0
    );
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
";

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
struct WorkspaceId {
    workspace_id: String,
}

#[derive(Deserialize)]
struct RoleRow {
    role: Role,
}

#[durable_object]
pub struct Directory {
    sql: SqlStorage,
    env: Env,
}

impl DurableObject for Directory {
    fn new(state: State, env: Env) -> Self {
        let sql = state.storage().sql();
        sql.exec(SCHEMA, None).expect("create directory tables");
        Self { sql, env }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        match self.route(req).await {
            Ok(response) => Ok(response),
            Err(Failure(status, error)) => {
                Ok(Response::from_json(&ApiError { error })?.with_status(status))
            }
        }
    }
}

impl Directory {
    async fn route(&self, mut req: Request) -> Api<Response> {
        let path = req.path();
        let segments: Vec<&str> = path.trim_matches('/').split('/').collect();

        match (req.method(), segments.as_slice()) {
            (Method::Get, ["info"]) => json(&ServerInfo {
                hosted: self.hosted(),
                sends_email: self.env.var("EMAIL_FROM").is_ok(),
                can_create_workspace: self.may_create_workspace()?,
                dev: self.dev(&req),
            }),
            (Method::Post, ["dev", "sign-in"]) if self.dev(&req) => {
                let body = body(&mut req).await?;
                self.dev_sign_in(body).await
            }
            (Method::Post, ["auth", "code"]) => {
                let body = body(&mut req).await?;
                self.request_code(body, &req).await
            }
            (Method::Post, ["auth", "verify"]) => {
                let body = body(&mut req).await?;
                self.verify_code(body)
            }
            (Method::Post, ["auth", "logout"]) => self.logout(&req),
            (Method::Get, ["me"]) => self.me(&req),
            (Method::Patch, ["me"]) => {
                let body = body(&mut req).await?;
                self.update_me(&req, body).await
            }
            (Method::Post, ["workspaces"]) => {
                let body = body(&mut req).await?;
                self.create_workspace(&req, body).await
            }
            (Method::Get, ["workspaces", workspace, "members"]) => self.members(&req, workspace),
            (Method::Get, ["workspaces", workspace, "invites"]) => self.invites(&req, workspace),
            (Method::Post, ["workspaces", workspace, "invites"]) => {
                let body = body(&mut req).await?;
                self.create_invite(&req, workspace, body).await
            }
            (Method::Delete, ["workspaces", workspace, "invites", invite]) => {
                self.revoke_invite(&req, workspace, invite)
            }
            (Method::Post, ["invites", invite, "accept"]) => self.accept_invite(&req, invite).await,
            (Method::Get, ["internal", "authorize", workspace]) => self.authorize(&req, workspace),
            _ => fail(404, "not found"),
        }
    }

    // --- Signing in ---

    async fn request_code(&self, body: RequestCode, req: &Request) -> Api<Response> {
        let email = clean_email(&body.email)?;
        let now = now_ms();

        // Answer the same way whether or not the address may sign in, so the
        // endpoint cannot be used to find out who has an account.
        if !self.may_sign_in(&email)? {
            return no_content();
        }
        if let Some(code) = self.code_for(&email)?
            && now - code.sent_at_ms < CODE_RESEND_MS
        {
            return fail(
                429,
                "A code was just sent. Wait a minute before asking again.",
            );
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

        let host = req.url()?.host_str().unwrap_or("yaklet").to_string();
        let text = format!(
            "Your yaklet sign-in code is {code}\n\n\
             It works for 10 minutes on {host}. If you did not ask for it, ignore this email."
        );
        if let Err(error) = self
            .send_email(&email, "Your yaklet sign-in code", &text)
            .await
        {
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

    fn verify_code(&self, body: VerifyCode) -> Api<Response> {
        let email = clean_email(&body.email)?;
        let wrong = "That code is wrong or has expired.";
        let Some(code) = self.code_for(&email)? else {
            return fail(401, wrong);
        };
        if now_ms() - code.sent_at_ms > CODE_TTL_MS || code.attempts >= CODE_MAX_ATTEMPTS {
            self.sql.exec(
                "DELETE FROM login_codes WHERE email = ?",
                vec![email.into()],
            )?;
            return fail(401, wrong);
        }
        if hash_code(&email, body.code.trim()) != code.code_hash {
            self.sql.exec(
                "UPDATE login_codes SET attempts = attempts + 1 WHERE email = ?",
                vec![email.into()],
            )?;
            return fail(401, wrong);
        }
        self.sql.exec(
            "DELETE FROM login_codes WHERE email = ?",
            vec![email.clone().into()],
        )?;

        let user = match self.user_by_email(&email)? {
            Some(user) => user,
            None => {
                // New accounts start out named after the mailbox; PATCH /me changes it.
                let name: String = email
                    .split('@')
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(MAX_NAME_CHARS)
                    .collect();
                self.create_user(email, name)?
            }
        };
        let token = self.start_session(&user.id)?;
        json(&Session { token, user })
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

    fn logout(&self, req: &Request) -> Api<Response> {
        if let Some(token) = bearer_token(req) {
            self.sql.exec(
                "DELETE FROM sessions WHERE token_hash = ?",
                vec![sha256_hex(&token).into()],
            )?;
        }
        no_content()
    }

    // --- The signed-in user ---

    fn me(&self, req: &Request) -> Api<Response> {
        let user = self.user(req)?;
        let workspaces = self
            .sql
            .exec(
                "SELECT w.id, w.name, m.role FROM members m
                 JOIN workspaces w ON w.id = m.workspace_id
                 WHERE m.user_id = ? ORDER BY m.joined_at_ms",
                vec![user.id.clone().into()],
            )?
            .to_array()?;
        let invites = self
            .sql
            .exec(
                &format!("{INVITE_COLUMNS} WHERE i.email = ? ORDER BY i.created_at_ms"),
                vec![user.email.clone().into()],
            )?
            .to_array()?;
        json(&Me {
            user,
            workspaces,
            invites,
        })
    }

    async fn update_me(&self, req: &Request, body: UpdateMe) -> Api<Response> {
        let mut user = self.user(req)?;
        user.name = clean_name(&body.name)?;
        self.sql.exec(
            "UPDATE users SET name = ? WHERE id = ?",
            vec![user.name.clone().into(), user.id.clone().into()],
        )?;
        let workspaces: Vec<WorkspaceId> = self
            .sql
            .exec(
                "SELECT workspace_id FROM members WHERE user_id = ?",
                vec![user.id.clone().into()],
            )?
            .to_array()?;
        for workspace in workspaces {
            self.tell_workspace(&workspace.workspace_id, &user).await;
        }
        json(&user)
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
        };
        self.sql.exec(
            "INSERT INTO workspaces (id, name, created_at_ms) VALUES (?, ?, ?)",
            vec![
                workspace.id.clone().into(),
                workspace.name.clone().into(),
                now_ms().into(),
            ],
        )?;
        self.add_member(&workspace.id, &user.id, Role::Owner)?;
        self.tell_workspace(&workspace.id, &user).await;
        json(&workspace)
    }

    fn members(&self, req: &Request, workspace: &str) -> Api<Response> {
        let user = self.user(req)?;
        self.role(workspace, &user.id)?;
        let members: Vec<Member> = self
            .sql
            .exec(
                "SELECT u.id AS user_id, u.email, u.name, m.role FROM members m
                 JOIN users u ON u.id = m.user_id
                 WHERE m.workspace_id = ? ORDER BY m.joined_at_ms",
                vec![workspace.into()],
            )?
            .to_array()?;
        json(&members)
    }

    // --- Invites ---

    fn invites(&self, req: &Request, workspace: &str) -> Api<Response> {
        self.owner(req, workspace)?;
        let invites: Vec<Invite> = self
            .sql
            .exec(
                &format!("{INVITE_COLUMNS} WHERE i.workspace_id = ? ORDER BY i.created_at_ms"),
                vec![workspace.into()],
            )?
            .to_array()?;
        json(&invites)
    }

    async fn create_invite(
        &self,
        req: &Request,
        workspace: &str,
        body: CreateInvite,
    ) -> Api<Response> {
        let inviter = self.owner(req, workspace)?;
        let email = clean_email(&body.email)?;
        let already_member = self.count(
            "SELECT COUNT(*) AS n FROM members m JOIN users u ON u.id = m.user_id
             WHERE m.workspace_id = ? AND u.email = ?",
            vec![workspace.into(), email.clone().into()],
        )?;
        if already_member > 0 {
            return fail(409, "That person is already in this workspace.");
        }

        // Inviting the same address twice keeps the first invitation.
        self.sql.exec(
            "INSERT OR IGNORE INTO invites (id, workspace_id, email, invited_by, created_at_ms)
             VALUES (?, ?, ?, ?, ?)",
            vec![
                random_hex(8)?.into(),
                workspace.into(),
                email.clone().into(),
                inviter.id.into(),
                now_ms().into(),
            ],
        )?;
        let invite: Invite = self
            .sql
            .exec(
                &format!("{INVITE_COLUMNS} WHERE i.workspace_id = ? AND i.email = ?"),
                vec![workspace.into(), email.clone().into()],
            )?
            .one()?;

        let host = req.url()?.host_str().unwrap_or("yaklet").to_string();
        let subject = format!(
            "{} invited you to {} on yaklet",
            invite.invited_by, invite.workspace_name
        );
        let text = format!(
            "{} invited you to join the {} workspace on yaklet.\n\n\
             To accept, sign in to {host} with this email address ({email}).",
            invite.invited_by, invite.workspace_name
        );
        // The invitation stands even if the email fails: the invitee sees it
        // as soon as they sign in.
        if let Err(error) = self.send_email(&email, &subject, &text).await {
            console_error!("sending invite email failed: {error}");
        }
        json(&invite)
    }

    fn revoke_invite(&self, req: &Request, workspace: &str, invite: &str) -> Api<Response> {
        self.owner(req, workspace)?;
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
        self.add_member(&invite.workspace_id, &user.id, Role::Member)?;
        self.sql
            .exec("DELETE FROM invites WHERE id = ?", vec![invite.id.into()])?;
        self.tell_workspace(&invite.workspace_id, &user).await;
        json(&Workspace {
            id: invite.workspace_id,
            name: invite.workspace_name,
            role: Role::Member,
        })
    }

    // --- Development ---

    /// Whether to offer the development shortcuts: the server has
    /// `DEV_TOOLS=true` and is answering on this computer. Both are checked so
    /// a deployed server can't turn them on by mistake.
    fn dev(&self, req: &Request) -> bool {
        let local = req.url().is_ok_and(|url| {
            matches!(
                url.host_str(),
                Some("localhost" | "127.0.0.1" | "[::1]")
            )
        });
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
            for user in &people {
                self.tell_workspace(DEV_WORKSPACE_ID, user).await;
            }
            let seed = DevSeed {
                private_channels: vec![SeedChannel {
                    name: "managers".to_string(),
                    member_ids: vec![people[0].id.clone(), people[1].id.clone()],
                }],
            };
            if let Err(error) = self
                .post_to_workspace(DEV_WORKSPACE_ID, "dev-seed", &seed)
                .await
            {
                console_error!("seeding the dev workspace: {error}");
            }
        }

        let user = people.swap_remove(wanted);
        let token = self.start_session(&user.id)?;
        json(&Session { token, user })
    }

    // --- Called by the Worker ---

    /// Tells the Worker who is opening a WebSocket, if they belong to `workspace`.
    fn authorize(&self, req: &Request, workspace: &str) -> Api<Response> {
        let user = self.user(req)?;
        self.role(workspace, &user.id)?;
        json(&Identity {
            user_id: user.id,
            name: user.name,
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

    /// The user the request's bearer token belongs to.
    fn user(&self, req: &Request) -> Api<User> {
        let Some(token) = bearer_token(req) else {
            return fail(401, "Sign in first.");
        };
        let user = self
            .sql
            .exec(
                "SELECT u.id, u.email, u.name FROM sessions s JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ? AND s.expires_at_ms > ?",
                vec![sha256_hex(&token).into(), now_ms().into()],
            )?
            .to_array::<User>()?
            .pop();
        match user {
            Some(user) => Ok(user),
            None => fail(401, "Your session has ended. Sign in again."),
        }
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

    /// The signed-in user, if they own the workspace.
    fn owner(&self, req: &Request, workspace: &str) -> Api<User> {
        let user = self.user(req)?;
        match self.role(workspace, &user.id)? {
            Role::Owner => Ok(user),
            Role::Member => fail(403, "Only the workspace owner can manage invitations."),
        }
    }

    /// Tells a workspace's object that someone joined or was renamed, so it can
    /// list them for direct messages. A failure is logged, not returned: the
    /// workspace also learns who someone is whenever they connect.
    async fn tell_workspace(&self, workspace: &str, user: &User) {
        let person = Person {
            user_id: user.id.clone(),
            name: user.name.clone(),
        };
        if let Err(error) = self.post_to_workspace(workspace, "person", &person).await {
            console_error!("telling workspace {workspace} about {}: {error}", user.id);
        }
    }

    /// Posts `body` to one of a workspace object's `/internal/` routes.
    async fn post_to_workspace(
        &self,
        workspace: &str,
        route: &str,
        body: &impl serde::Serialize,
    ) -> Result<Response> {
        let headers = Headers::new();
        headers.set("Content-Type", "application/json")?;
        let request = Request::new_with_init(
            &format!("https://workspace/internal/{route}"),
            RequestInit::new()
                .with_method(Method::Post)
                .with_headers(headers)
                .with_body(Some(JsValue::from_str(&serde_json::to_string(body)?))),
        )?;
        self.env
            .durable_object("WORKSPACE")?
            .get_by_name(workspace)?
            .fetch_with_request(request)
            .await
    }

    fn add_member(&self, workspace: &str, user_id: &str, role: Role) -> Api<()> {
        let role = match role {
            Role::Owner => "owner",
            Role::Member => "member",
        };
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

    /// Emails `text` to `to`. Without an `EMAIL_FROM` setting there is no
    /// sender, so the email goes to the server log instead: enough for local
    /// development, or for an owner trying things out with `wrangler tail`.
    async fn send_email(&self, to: &str, subject: &str, text: &str) -> Result<()> {
        let Ok(from) = self.env.var("EMAIL_FROM") else {
            console_log!("[email not sent: EMAIL_FROM is unset] to {to}: {subject}\n{text}");
            return Ok(());
        };
        let message = SendEmailBuilder::new(&from.to_string(), to, subject);
        message.set_text(text);
        self.env
            .send_email("EMAIL")?
            .send_with_builder(&message)
            .await?;
        Ok(())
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
        && matches!(email.split_once('@'), Some((local, domain))
            if !local.is_empty() && domain.contains('.') && !domain.contains('@'));
    if valid {
        Ok(email)
    } else {
        fail(400, "That does not look like an email address.")
    }
}

fn clean_name(name: &str) -> Api<String> {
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
