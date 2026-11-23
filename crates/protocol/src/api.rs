//! JSON bodies of the HTTP API.
//!
//! Every route except `/info` and the two under `/auth` needs an
//! `Authorization: Bearer <token>` header. Errors are an [`ApiError`] body with
//! a 4xx or 5xx status.
//!
//! | Route                                     | Request             | Response         |
//! | ----------------------------------------- | ------------------- | ---------------- |
//! | `GET /info`                               |                     | [`ServerInfo`]   |
//! | `POST /auth/code`                         | [`RequestCode`]     | 204              |
//! | `POST /auth/verify`                       | [`VerifyCode`]      | [`Session`]      |
//! | `POST /auth/logout`                       |                     | 204              |
//! | `GET /me`                                 |                     | [`Me`]           |
//! | `PATCH /me`                               | [`UpdateMe`]        | [`User`]         |
//! | `POST /workspaces`                        | [`CreateWorkspace`] | [`Workspace`]    |
//! | `PATCH /workspaces/{id}`                  | [`UpdateWorkspace`] | [`Workspace`]    |
//! | `GET /workspaces/{id}/members`            |                     | `Vec<`[`Member`]`>` |
//! | `PATCH /workspaces/{id}/members/{id}`     | [`UpdateMember`]    | [`Member`]       |
//! | `DELETE /workspaces/{id}/members/{id}`    |                     | 204              |
//! | `POST /workspaces/{id}/primary-owner`     | [`TransferOwnership`] | [`Workspace`]  |
//! | `GET /workspaces/{id}/invites`            |                     | `Vec<`[`Invite`]`>` |
//! | `POST /workspaces/{id}/invites`           | [`CreateInvite`]    | [`Invite`]       |
//! | `DELETE /workspaces/{id}/invites/{id}`    |                     | 204              |
//! | `POST /invites/{id}/accept`               |                     | [`Workspace`]    |
//! | `GET /workspaces/{id}/ws`                 | WebSocket upgrade   | chat protocol    |
//! | `GET /workspaces/{id}/export`             |                     | [`ExportStart`]  |
//! | `GET /workspaces/{id}/export/channels/{id}/{after}` |           | [`ExportPage`]   |
//!
//! (An export comes in pages: the start, then each channel's messages after
//! the last one fetched, beginning `after` 0, until a page has no `more`.)
//!
//! | `POST /workspaces/{id}/channels`          | [`CreateChannel`]   | [`Channel`]      |
//! | `PATCH /workspaces/{id}/channels/{id}`    | [`UpdateChannel`]   | [`Channel`]      |
//! | `POST /workspaces/{id}/channels/{id}/members` | [`AddToChannel`] | [`Channel`]     |
//! | `DELETE /workspaces/{id}/channels/{id}/members/{id}` |          | 204              |
//! | `POST /workspaces/{id}/dms`               | [`OpenDirect`]      | [`Channel`]      |
//! | `POST /workspaces/{id}/agents`            | [`NewAgent`]        | [`Person`]       |
//! | `PATCH /workspaces/{id}/agents/{id}`      | [`UpdateAgent`]     | [`Person`]       |
//! | `DELETE /workspaces/{id}/agents/{id}`     |                     | 204              |
//! | `GET /workspaces/{id}/vault`              |                     | `Vec<`[`Secret`]`>` |
//! | `PUT /workspaces/{id}/vault/{name}`       | [`SetSecret`]       | [`Secret`]       |
//! | `DELETE /workspaces/{id}/vault/{name}`    |                     | 204              |
//! | `POST /workspaces/{id}/vault/agents/{id}` |                     | [`AgentSecrets`] |
//! | `GET /workspaces/{id}/sites`              |                     | [`Sites`]        |
//! | `GET /workspaces/{id}/sites/fresh`        |                     | [`Sites`]        |
//! | `POST /workspaces/{id}/images?…`          | image bytes         | [`ImageInfo`]    |
//! | `GET /workspaces/{id}/images/{id}`        |                     | image bytes      |
//! | `POST /workspaces/{id}/files?…`           | file bytes          | [`FileInfo`]     |
//! | `GET /workspaces/{id}/files/{id}`         |                     | file bytes, as a download |
//! | `POST /workspaces/{id}/profile`           | [`UpdateProfile`]   | [`Person`]       |
//! | `POST /workspaces/{id}/status`            | [`SetStatus`]       | [`Person`]       |
//! | `POST /workspaces/{id}/pictures?…`        | image bytes         | [`Person`]       |
//! | `DELETE /workspaces/{id}/pictures`        |                     | [`Person`]       |
//! | `GET /workspaces/{id}/pictures/{id}`      |                     | image bytes      |
//! | `POST /dev/sign-in` (development only)    | [`DevSignIn`]       | [`Session`]      |
//! | `GET /dev/mail` (development only)        |                     | the inbox, HTML  |
//!
//! Sharing an image takes two steps. First upload it to the channel it is
//! for: the body is the image itself, with a `Content-Type` from
//! [`IMAGE_TYPES`] and a `Content-Length` of at most [`MAX_IMAGE_BYTES`], and
//! the query string says `channel_id`, `name`, `width` and `height` (see
//! [`ImageInfo`]). Then send a chat message with the returned id in its
//! `image_ids`. Until then only the uploader can fetch the image; after, anyone
//! who can see the channel can.
//!
//! Any other file goes the same way through `/files`: any `Content-Type`
//! (kept tidied, see [`file_type`]), at most [`MAX_FILE_BYTES`], a query
//! string of `channel_id` and `name`, and its id in the message's
//! `file_ids`. To show a picture of it, such as its first page, upload that
//! as an image first and add its id to the query as `preview_id`; it then
//! goes with the file, and isn't a message's image of its own.
//!
//! Taking someone out of a channel (`DELETE …/members/{id}`) with your own
//! id leaves it: a private channel stops listing you, and a public one
//! goes from your sidebar until you join it again. Whoever may manage a
//! private channel can take others out of it. Nobody leaves #general or a
//! direct message.
//!
//! An agent (see [`crate::Agent`]) is added by the person whose computer
//! will run it, at most [`crate::MAX_AGENTS_EACH`] each, under a name no
//! other agent has. It's removed by them, or by an owner or admin, and
//! when they're removed from the workspace; like a person removed, it
//! stays among the workspace's people, marked removed. Its owner can rename
//! it, and give it a picture as they would themselves, adding `agent_id`
//! to the query of `POST` and `DELETE /workspaces/{id}/pictures`; without
//! one, apps show the logo of its kind.
//!
//! A workspace's vault keeps secrets its agents use, such as an API token
//! for the company's Cloudflare account, encrypted. Everyone in it sees
//! each one's name, note and when it was last used, never its value. Its
//! owners and admins add, replace and remove them; each can be for every
//! agent or only some. An agent's owner's app gets the values it may use
//! (`POST …/vault/agents/{id}`) as it starts the agent, which notes the use.
//!
//! The workspace's sites are what's deployed in the company's Cloudflare
//! account, its Workers and Pages projects, which the server reads with
//! the vault's `CLOUDFLARE_API_TOKEN` (and `CLOUDFLARE_ACCOUNT_ID`, if the
//! token reaches more than one account), at most once a minute unless
//! asked for `fresh`, or the vault changes. An agent's finished answer that
//! links to one is remembered with it, for those who can see that answer.
//!
//! Removing someone from a workspace (see [`Role::may_remove`]) signs them
//! out of it at once: their sockets close, and they're taken out of its
//! private channels. What they said stays, and they're still among its
//! people, marked as removed. Inviting them again brings them back.
//!
//! Your profile in a workspace is your bio, set with [`UpdateProfile`], and
//! your picture, uploaded to `/pictures` like an image but with only
//! `width` and `height` in the query: a PNG or JPEG, at most
//! [`MAX_PICTURE_BYTES`] and [`MAX_PICTURE_SIDE`] pixels each way. It
//! replaces the one before, which is deleted. Anyone in the workspace can
//! fetch it.
//!
//! [`Channel`]: crate::Channel
//! [`Person`]: crate::Person
//! [`MAX_PICTURE_BYTES`]: crate::MAX_PICTURE_BYTES
//! [`MAX_PICTURE_SIDE`]: crate::MAX_PICTURE_SIDE
//! [`ImageInfo`]: crate::ImageInfo
//! [`IMAGE_TYPES`]: crate::IMAGE_TYPES
//! [`MAX_IMAGE_BYTES`]: crate::MAX_IMAGE_BYTES
//! [`FileInfo`]: crate::FileInfo
//! [`file_type`]: crate::file_type
//! [`MAX_FILE_BYTES`]: crate::MAX_FILE_BYTES

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiError {
    pub error: String,
}

/// What kind of server this is, so a client can adjust what it offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    /// `true` for a hosted service where anyone can sign up and create
    /// workspaces; `false` for one team's own server.
    pub hosted: bool,
    /// Whether it sends email: sign-in codes, invitations and missed
    /// messages. Without it, people sign in with links an owner or admin
    /// shares (see `links`).
    pub sends_email: bool,
    /// Whether it makes sign-in links for others: one team's own server,
    /// whose owners and admins send invitations and sign-in links however
    /// they like.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub links: bool,
    /// Whether it's waiting for its first owner to open the setup link,
    /// made from its `SETUP_TOKEN`, as it sends no email.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setup: bool,
    /// `false` on a self-hosted server that already has its one workspace.
    pub can_create_workspace: bool,
    /// `true` only on a development server (`script/dev`), which lets anyone
    /// sign in as one of the [`DEV_PEOPLE`] without a code.
    #[serde(default)]
    pub dev: bool,
    /// On a development server, the page showing every email it would have
    /// sent, such as sign-in codes and invitations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev_inbox: Option<String>,
}

/// The made-up people a development server lets you sign in as. They share
/// a workspace called "Dev Team". Ana and Bob also share a private #managers
/// channel that Cara can't see.
pub const DEV_PEOPLE: [&str; 3] = ["Ana", "Bob", "Cara"];

/// Signs in as one of the [`DEV_PEOPLE`]. Development servers only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevSignIn {
    pub name: String,
}

/// Asks the server to email a sign-in code. Signing in and signing up are the
/// same request: an unknown address becomes a new account once verified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestCode {
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyCode {
    pub email: String,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// Send as `Authorization: Bearer <token>`. Shown only once.
    pub token: String,
    pub user: User,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateMe {
    /// Your name in every workspace you're in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether to email you about direct messages and mentions you miss.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_missed: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Me {
    pub user: User,
    pub workspaces: Vec<Workspace>,
    /// Invitations waiting for this user to accept.
    pub invites: Vec<Invite>,
    /// Whether they're emailed about direct messages and mentions they
    /// miss: when they're still unread a while later, and yaklet is closed.
    #[serde(default = "yes")]
    pub email_missed: bool,
}

fn yes() -> bool {
    true
}

/// What someone may do in a workspace, besides chat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Everything an admin can, and changing admins' and members' roles.
    /// One owner is the workspace's primary owner (see
    /// [`Workspace::primary_owner_id`]), who alone makes and unmakes owners,
    /// removes them, and hands the workspace on.
    Owner,
    /// Invites people, cancels invitations, removes members and changes
    /// who can invite.
    Admin,
    #[default]
    Member,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Admin => "admin",
            Role::Member => "member",
        }
    }

    pub fn is_member(&self) -> bool {
        *self == Role::Member
    }

    /// Owners and admins: they manage invitations and people.
    pub fn manages_people(self) -> bool {
        matches!(self, Role::Owner | Role::Admin)
    }

    /// Whether someone with this role may invite people, given whether the
    /// workspace lets every member.
    pub fn may_invite(self, members_can_invite: bool) -> bool {
        self.manages_people() || members_can_invite
    }

    /// Whether someone with this role may remove someone with `theirs`:
    /// owners anyone else, admins only members.
    /// By role alone: owners are removed only by the primary owner, and the
    /// primary owner by nobody, which the caller checks too.
    pub fn may_remove(self, theirs: Role) -> bool {
        match self {
            Role::Owner => true,
            Role::Admin => theirs == Role::Member,
            Role::Member => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    /// The signed-in user's role in this workspace.
    pub role: Role,
    /// Whether every member may invite people, not only owners and admins.
    #[serde(default)]
    pub members_can_invite: bool,
    /// Its primary owner, by id: the one owner who can make and unmake
    /// owners, and hand the workspace to someone else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_owner_id: Option<String>,
    /// For a guest: what they may reach there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<GuestAccess>,
}

/// Changes someone's role in a workspace. Owners change admins' and
/// members'; only the primary owner makes or unmakes owners, and nobody
/// changes the primary owner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateMember {
    pub role: Role,
}

/// Changes a workspace's settings. Owners and admins only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateWorkspace {
    pub members_can_invite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateWorkspace {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub user_id: String,
    pub email: String,
    pub name: String,
    pub role: Role,
    /// Whether they're the workspace's primary owner (see
    /// [`Workspace::primary_owner_id`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub primary: bool,
    /// For a guest: what they may reach. Giving a guest a role makes them a
    /// full member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<GuestAccess>,
}

/// Hands a workspace's primary ownership to someone else in it, who becomes
/// an owner if they weren't. Its primary owner only; they stay an owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferOwnership {
    pub user_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateInvite {
    pub email: String,
    /// To invite them as a guest, in these channels, rather than as a
    /// member. Owners and admins only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<GuestInvite>,
}

/// Most channels a guest is invited into at once.
pub const MAX_GUEST_CHANNELS: usize = 50;

/// What a guest may reach, as Slack's guests: only the channels they're
/// added to, never the rest of the workspace. A guest is a member with
/// this; apps from before guests see them as members, and the server
/// keeps them to it all the same.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestAccess {
    /// In one channel only, never more.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub single_channel: bool,
    /// When their access ends, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_ms: Option<i64>,
}

impl GuestAccess {
    /// Whether their access has ended by `now_ms`.
    pub fn ended(&self, now_ms: i64) -> bool {
        self.until_ms.is_some_and(|until| until <= now_ms)
    }
}

/// Invites someone as a guest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestInvite {
    /// The channels they're added to as they join: exactly one for a
    /// single-channel guest, up to [`MAX_GUEST_CHANNELS`].
    pub channel_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub single_channel: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_ms: Option<i64>,
}

/// An invitation for one email address to join one workspace. Whoever signs in
/// with that address can accept it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    pub id: String,
    pub email: String,
    pub workspace_id: String,
    pub workspace_name: String,
    /// Display name of the person who sent the invitation.
    pub invited_by: String,
    /// Only in the answer to making an invitation: whether it was emailed.
    /// An address invited several times lately isn't emailed again; they
    /// still see the invitation when they sign in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emailed: Option<bool>,
    /// For an invitation as a guest: where to, and until when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<GuestInvite>,
    /// Only in the answer to making an invitation, on a server that makes
    /// sign-in links: one to send the invitee, which signs them in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<SignInLink>,
}

/// What a sign-in link starts with when the server doesn't know the web
/// app's address; otherwise it's the web app's `/signin?link=…`.
pub const SIGN_IN_SCHEME: &str = "yaklet-sign-in:";

/// A one-time link that signs someone in, for whoever made it to send them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInLink {
    pub link: String,
    pub expires_at_ms: i64,
}

/// Signs in with a sign-in link, or the token in one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UseLink {
    pub link: String,
}

/// Whose account a sign-in link signs in as, for its page to ask first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkPeek {
    pub email: String,
}

/// Signs in with the server's setup link: its first owner, or, later, an
/// owner who can't otherwise.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetUp {
    pub token: String,
    pub email: String,
}

/// The token in a sign-in link: the web app's `…/signin?link=<token>`,
/// `yaklet-sign-in:<token>`, or the token alone.
pub fn sign_in_token(text: &str) -> Option<String> {
    let text = text.trim();
    let token = if let Some(rest) = text.strip_prefix(SIGN_IN_SCHEME) {
        rest
    } else if let Some((_, query)) = text.split_once('?') {
        query
            .split(['&', '#'])
            .find_map(|pair| pair.strip_prefix("link="))?
    } else {
        text
    };
    (!token.is_empty() && token.len() <= 128 && token.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| token.to_ascii_lowercase())
}

/// Creates a channel. The person creating it is its first member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateChannel {
    /// Tidied by [`crate::channel_name`] before it is saved.
    pub name: String,
    /// `true` for a channel only the people added to it can see.
    pub private: bool,
}

/// Adds someone to a private channel; anyone already in it can. With your
/// own id, joins a public channel you'd left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddToChannel {
    pub user_id: String,
}

/// Changes a channel. Anyone who can see it changes its topic; renaming
/// and archiving are for whoever made it and the workspace's owners and
/// admins (see `Channel::may_manage`). What's left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateChannel {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
}

/// Adds an agent, yours, to the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAgent {
    /// What to call it, as a person's name: at most `MAX_NAME_CHARS`.
    pub name: String,
    /// What kind it is: see `crate::is_runtime_id`.
    pub runtime: String,
}

/// Most secrets a workspace's vault holds.
pub const MAX_SECRETS: usize = 100;
/// Longest a secret's value can be, in bytes: with [`MAX_SECRETS`], well
/// within what a process's environment can hold.
pub const MAX_SECRET_BYTES: usize = 4 * 1024;
/// Shortest a secret's value can be, in characters: anything shorter
/// can't be told apart from ordinary words, to hide it in what agents
/// write.
pub const MIN_SECRET_CHARS: usize = 8;
/// Longest a secret's note can be, in characters.
pub const MAX_SECRET_NOTE_CHARS: usize = 200;

/// Environment variables that change how a program, its tools or the
/// agent itself run, or where they connect: never set from the vault, as
/// one could run what an admin likes on the computers running agents, or
/// send their sign-ins elsewhere.
const RESERVED_NAMES: [&str; 40] = [
    "PATH",
    "HOME",
    "SHELL",
    "USER",
    "LOGNAME",
    "PWD",
    "OLDPWD",
    "TMPDIR",
    "TMP",
    "TEMP",
    "TERM",
    "TERMINFO",
    "LANG",
    "TZ",
    "IFS",
    "ENV",
    "BASH_ENV",
    "ZDOTDIR",
    "PROMPT_COMMAND",
    "PS1",
    "PS4",
    "HISTFILE",
    "INPUTRC",
    "EDITOR",
    "VISUAL",
    "PAGER",
    "MANPAGER",
    "LESSOPEN",
    "LESSCLOSE",
    "BROWSER",
    "DISPLAY",
    "HOSTALIASES",
    "LOCALDOMAIN",
    "RES_OPTIONS",
    "SSLKEYLOGFILE",
    "CURL_CA_BUNDLE",
    "REQUESTS_CA_BUNDLE",
    "GOFLAGS",
    "GOPROXY",
    "GOTOOLCHAIN",
];

/// As [`RESERVED_NAMES`], by how they start: runtimes and package
/// managers, the loader, git and ssh, and each agent's own settings.
const RESERVED_PREFIXES: [&str; 33] = [
    "NODE_",
    "NPM_",
    "NPX_",
    "YARN_",
    "PNPM_",
    "BUN_",
    "DENO_",
    "COREPACK_",
    "ELECTRON_",
    "LD_",
    "DYLD_",
    "GIT_",
    "SSH_",
    "GPG",
    "PYTHON",
    "PIP_",
    "UV_",
    "PERL",
    "RUBY",
    "GEM_",
    "BUNDLE_",
    "CARGO_",
    "RUSTUP_",
    "OPENSSL_",
    "SSL_",
    "XDG_",
    "LC_",
    "YAKLET_",
    "ANTHROPIC_",
    "CLAUDE_",
    "OPENAI_",
    "CODEX_",
    "OPENCODE_",
];

/// As [`RESERVED_PREFIXES`], by how they end: proxies, and where APIs are.
const RESERVED_SUFFIXES: [&str; 2] = ["_PROXY", "_BASE_URL"];

/// The other agents' own settings, by how they start.
const RESERVED_AGENT_PREFIXES: [&str; 3] = ["GEMINI_", "GOOSE_", "GOOGLE_GENAI_"];

/// Whether `name` can name a secret: as an environment variable is named,
/// such as `CLOUDFLARE_API_TOKEN`: capitals, digits and underscores,
/// starting with a capital, up to 64; and not one kept for how agents run
/// (see [`secret_name_problem`]).
pub fn is_secret_name(name: &str) -> bool {
    secret_name_problem(name).is_none()
}

/// What's wrong with `name` for a secret, if anything.
pub fn secret_name_problem(name: &str) -> Option<&'static str> {
    let written = name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    if !written {
        return Some(
            "A secret's name is capitals, digits and underscores, as CLOUDFLARE_API_TOKEN.",
        );
    }
    let reserved = RESERVED_NAMES.contains(&name)
        || RESERVED_PREFIXES
            .iter()
            .chain(&RESERVED_AGENT_PREFIXES)
            .any(|prefix| name.starts_with(prefix))
        || RESERVED_SUFFIXES
            .iter()
            .any(|suffix| name.ends_with(suffix));
    reserved.then_some(
        "That name changes how agents or their tools run, so the vault can't set it. \
         Call it something else, such as APP_ and then its name.",
    )
}

/// What's wrong with `value` for a secret, if anything.
pub fn secret_value_problem(value: &str) -> Option<String> {
    if value.chars().count() < MIN_SECRET_CHARS {
        return Some(format!(
            "A secret needs at least {MIN_SECRET_CHARS} characters, so it can be hidden in \
             what agents write."
        ));
    }
    if value.len() > MAX_SECRET_BYTES {
        return Some(format!(
            "A secret can be up to {} KB.",
            MAX_SECRET_BYTES / 1024
        ));
    }
    if value.contains('\0') {
        return Some("A secret can't hold a NUL character.".to_string());
    }
    None
}

/// A secret in a workspace's vault, as everyone in it sees it: never its
/// value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Secret {
    pub name: String,
    /// What it's for. Empty if nothing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The agents that may use it, by id; `None` for the agents of the
    /// workspace's owners and admins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<Vec<String>>,
    /// Who last changed it, and when, in milliseconds since the Unix epoch.
    pub updated_by: String,
    pub updated_at_ms: i64,
    /// When its value last changed: agents using it start again with the
    /// new one.
    #[serde(default)]
    pub value_set_at_ms: i64,
    /// Its value can't be opened, as the server's key has changed: it's
    /// given to no agent until it's set again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub damaged: bool,
    /// The agent last given it, and when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_at_ms: Option<i64>,
}

/// Adds a secret to the vault, or changes one. Owners and admins only.
/// What's left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetSecret {
    /// Its value (see [`secret_value_problem`]); `None` keeps the one it
    /// has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Which agents may use it. A new secret left without is for
    /// [`SecretFor::Admins`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<SecretFor>,
    /// Only adds it: refused (409) if there's one by that name already.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only_new: bool,
}

/// Which agents may use a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecretFor {
    /// Those of the workspace's owners and admins.
    Admins,
    /// Only these, by id, whoever added them.
    Agents(Vec<String>),
}

/// The secrets an agent of yours may use, with their values, to start it
/// with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSecrets {
    pub secrets: Vec<SecretValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretValue {
    pub name: String,
    pub value: String,
    /// As [`Secret::value_set_at_ms`].
    #[serde(default)]
    pub set_at_ms: i64,
}

/// A gateway agents reach AI models through: one key for models from many
/// companies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelGateway {
    /// openrouter.ai.
    OpenRouter,
    /// Vercel's AI Gateway.
    Vercel,
    /// Cloudflare's AI Gateway, which needs an account and a gateway id.
    Cloudflare,
}

impl ModelGateway {
    pub fn name(self) -> &'static str {
        match self {
            ModelGateway::OpenRouter => "OpenRouter",
            ModelGateway::Vercel => "Vercel AI Gateway",
            ModelGateway::Cloudflare => "Cloudflare AI Gateway",
        }
    }
}

/// Where a workspace's agents get AI models.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelSource {
    /// Nowhere: agents bring their own, as Claude Code and Codex do.
    #[default]
    Off,
    /// The account whoever runs this server provides: yaklet's, when we
    /// host it.
    Provided,
    /// The workspace's own gateway key.
    Own,
}

/// A workspace's models, as its people see them. Only owners and admins
/// see who's used how much.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Models {
    pub source: ModelSource,
    /// The gateway in use, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<ModelGateway>,
    /// The gateway this server provides, if it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provided: Option<ModelGateway>,
    /// For the workspace's own Cloudflare gateway: the account and gateway
    /// it's in, which aren't secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway_id: Option<String>,
    /// For the workspace's own key: when it was set, and by whom. Never the
    /// key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_set_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_set_by: Option<String>,
    /// The most tokens the workspace's agents use a month, if it set a
    /// limit of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_tokens: Option<u64>,
    /// The most a workspace uses of the models this server provides, if it
    /// provides them: with those, whichever limit is less applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_monthly_tokens: Option<u64>,
    /// Tokens used this month, since the 1st (UTC).
    #[serde(default)]
    pub used_tokens: u64,
    /// What that cost, in US dollars, where the gateway says.
    #[serde(default)]
    pub used_cost: f64,
    /// Each person's use this month, most first. Owners and admins only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usage: Vec<ModelUse>,
}

/// One person's use of the workspace's models this month, their agents'
/// included.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelUse {
    pub user_id: String,
    pub tokens: u64,
    pub cost: f64,
    pub calls: u64,
}

/// Changes where a workspace's agents get models. Owners and admins.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetModels {
    pub source: ModelSource,
    /// For [`ModelSource::Own`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<ModelGateway>,
    /// The workspace's own key. Left out to keep the one there, when the
    /// gateway hasn't changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// For Cloudflare: the account id and the gateway's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway_id: Option<String>,
    /// The most tokens a month, or none for no limit. With models this
    /// server provides, its own limit applies too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_tokens: Option<u64>,
}

/// Asks for a token an agent's model calls are made with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewModelToken {
    /// The agent of yours it's for, if it's for one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
}

/// A token for model calls through the workspace, and where to make them:
/// an OpenAI-compatible API at `base_path` on the same server,
/// `/chat/completions` and `/models`. It works for nothing else, and runs
/// out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelToken {
    pub token: String,
    pub base_path: String,
    pub expires_at_ms: i64,
}

/// Longest a gateway key can be.
pub const MAX_GATEWAY_KEY_BYTES: usize = 512;

/// Where a workspace's agents search the web and read pages, through
/// TinyFish (tinyfish.ai), with a key that never leaves the server.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebSource {
    /// Not at all: agents have only what they bring.
    #[default]
    Off,
    /// The TinyFish key whoever runs this server provides: yaklet's, when
    /// we host it.
    Provided,
    /// The workspace's own TinyFish key.
    Own,
}

/// A workspace's web search for agents, as its people see it. Only owners
/// and admins see who's used how much.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebTools {
    pub source: WebSource,
    /// Whether agents can search now: on, with a key to do it with. Off if
    /// the server stopped providing the key the workspace chose.
    #[serde(default)]
    pub on: bool,
    /// What owners and admins let agents do with it: search the web, and
    /// read pages. Both, unless they chose otherwise.
    #[serde(default = "yes")]
    pub search: bool,
    #[serde(default = "yes")]
    pub pages: bool,
    /// Whether this server provides a TinyFish key of its own.
    #[serde(default)]
    pub provided: bool,
    /// With the server's key, the most searches and pages a day the
    /// workspace may use of it: it's shared with every workspace here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provided_daily_searches: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provided_daily_pages: Option<u32>,
    /// The whole workspace's searches and pages read today (UTC).
    #[serde(default)]
    pub searches_today: u32,
    #[serde(default)]
    pub pages_today: u32,
    /// For the workspace's own key: when it was set, and by whom. Never the
    /// key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_set_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_set_by: Option<String>,
    /// What each person's agents have used today (UTC).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used_today: Vec<WebUse>,
}

/// What one person's agents have used of web search today.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebUse {
    pub user_id: String,
    pub searches: u32,
    pub pages: u32,
}

/// Turns web search on or off for the workspace's agents, or changes whose
/// key it uses.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetWebTools {
    pub source: WebSource,
    /// The workspace's own TinyFish key, for [`WebSource::Own`]. Left out to
    /// keep the one there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Whether agents may search the web, and read pages. Left out to keep
    /// what's chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<bool>,
}

/// What an app's bot token may do, with what it means, as Slack names them
/// (see `docs/research/slack-platform.md`). A webhook needs none: it posts
/// to its own channel.
pub const APP_SCOPES: [(&str, &str); 5] = [
    ("chat:write", "Post, change and delete its own messages"),
    ("reactions:write", "Add and remove its reactions"),
    (
        "channels:read",
        "See the channels it can see, and who's in them",
    ),
    (
        "channels:history",
        "Read messages in the channels it can see",
    ),
    ("users:read", "See the workspace's people"),
];

/// Whether `scope` is one an app can have.
pub fn is_app_scope(scope: &str) -> bool {
    APP_SCOPES.iter().any(|(known, _)| *known == scope)
}

/// An app: a bot member that posts through yaklet's API with a token, and
/// through incoming webhooks. It belongs to the workspace. Owners and admins
/// add and change apps; everyone sees them among the workspace's people.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    /// Its bot's id, as a person's: `app-…`.
    pub user_id: String,
    pub name: String,
    /// What it's for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// What its token may do (see [`APP_SCOPES`]).
    #[serde(default)]
    pub scopes: Vec<String>,
    pub added_by: String,
    pub added_at_ms: i64,
    /// When its token was made, if it has one. Never the token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_set_at_ms: Option<i64>,
    /// When its token or a webhook last posted or asked something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_at_ms: Option<i64>,
    #[serde(default)]
    pub webhooks: Vec<Webhook>,
}

/// An incoming webhook: a secret address that posts to one channel as its
/// app's bot, taking Slack's incoming-webhook messages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Webhook {
    pub id: String,
    pub channel_id: String,
    pub created_by: String,
    pub created_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_at_ms: Option<i64>,
    /// Its address's path on the server, `/hooks/…`: only as it's made or
    /// made again, never after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Adds an app. Owners and admins.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewApp {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub scopes: Vec<String>,
}

/// Changes an app. What's left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateApp {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scopes: Option<Vec<String>>,
}

/// An app just added, with its bot token, shown this once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppMade {
    pub app: App,
    pub token: String,
}

/// An app's new bot token, shown once: it can't be seen again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppToken {
    pub token: String,
}

/// Adds an incoming webhook to an app, for a channel its bot can post in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewWebhook {
    pub channel_id: String,
}

/// Most apps a workspace can have.
pub const MAX_APPS: usize = 50;
/// Most incoming webhooks an app can have.
pub const MAX_WEBHOOKS_PER_APP: usize = 20;
/// Longest an app's "what it's for" can be, in characters.
pub const MAX_APP_ABOUT_CHARS: usize = 300;

/// Shares a channel with another organization's workspace, wherever it
/// runs (see `docs/connect.md`), as `org`: what this workspace's people are
/// called there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareChannel {
    pub org: String,
}

/// A link that invites another workspace to a shared channel, for an owner
/// or admin to send theirs. It works once, for a week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareInvite {
    pub share_id: String,
    pub link: String,
}

/// Joins a channel another organization shared, with the link it sent, as
/// `org`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinShared {
    pub link: String,
    pub org: String,
}

/// A channel shared with other organizations, as its workspace's owners and
/// admins see it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    pub share_id: String,
    pub channel_id: String,
    /// The hub's address.
    pub hub: String,
    /// The other organizations in it; none yet, until one joins.
    pub orgs: Vec<String>,
    /// Whether this workspace made the share, or joined it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub made_here: bool,
    /// Whether it's live now: connected to the hub.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub live: bool,
    /// What it's waiting to send the hub, which can't be reached.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unsent: u32,
}

/// A workspace's AI features, as its people see them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSettings {
    /// What's on now: what owners and admins chose, unless the server has
    /// AI off.
    pub features: crate::AiFeatures,
    /// Whoever runs this server has turned AI off for every workspace on
    /// it: nothing here can turn it on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub server_off: bool,
}

/// Turns a workspace's AI features on or off. Owners and admins. What's
/// left out stays as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetAi {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<bool>,
}

/// What's left to spend at a service the workspace uses with its own key,
/// as the service says: for owners and admins, on the Integrations page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Balance {
    /// Which integration: "tinyfish" or "models".
    pub integration: String,
    /// What's left, as someone would say it: "$21.44 in TinyFish’s wallet."
    pub said: String,
    /// Whether it needs seeing to: nothing left, or the key turned down.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub low: bool,
}

/// Longest a TinyFish key can be.
pub const MAX_WEB_KEY_BYTES: usize = 512;
/// Longest a web search can be.
pub const MAX_WEB_QUERY_CHARS: usize = 400;
/// Most pages read at once.
pub const MAX_WEB_PAGES: usize = 5;
/// Most text an agent gets from the pages read at once, in characters,
/// shared between them: as much as yaklet's other tools give.
pub const MAX_WEB_PAGES_CHARS: usize = 40_000;

/// A web search, for one of your agents.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebSearch {
    pub query: String,
    /// Which page of results, from 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
}

/// What a web search found, best first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebFound {
    pub results: Vec<WebResult>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebResult {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub snippet: String,
    /// The site's name, as example.com.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub site: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

/// Web pages to read, for one of your agents: at most [`MAX_WEB_PAGES`],
/// each `http` or `https`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadPages {
    pub urls: Vec<String>,
    /// For one page, the character to read on from, where the last read
    /// was cut short.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<u32>,
}

/// The pages read, as Markdown, and those that couldn't be.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagesRead {
    pub pages: Vec<WebPage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<PageFailure>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebPage {
    /// Where it was asked for.
    pub url: String,
    /// Where it ended up, if a redirect took it elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its text from `from`, as much as fits.
    pub text: String,
    /// The character `text` starts at.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub from: u32,
    /// How many characters the page has in all.
    #[serde(default)]
    pub total: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFailure {
    pub url: String,
    /// Why, as someone would say it.
    pub reason: String,
}

/// What's deployed in the company's Cloudflare account, as everyone in the
/// workspace sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sites {
    /// The account's name, once it's been reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Most recently changed first.
    #[serde(default)]
    pub sites: Vec<Site>,
    /// Why they couldn't be listed, such as the vault having no token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A Worker or Pages project in the company's Cloudflare account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Site {
    pub name: String,
    /// "worker" or "pages".
    pub kind: String,
    /// Where it's served: its custom domains, then its workers.dev or
    /// pages.dev address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub urls: Vec<String>,
    /// When it was last deployed, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_ms: Option<i64>,
    /// The agent's answer that last linked to it, if it's one you can see.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<SiteFrom>,
}

/// Where a site came up in the workspace: an agent's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteFrom {
    pub channel_id: String,
    pub message_id: i64,
    /// The thread it's in, if it's a reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<i64>,
    pub agent_id: String,
    pub at_ms: i64,
}

/// Changes an agent of yours. What's left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAgent {
    /// Its name, as in [`NewAgent`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The model it uses, by name, for everyone to see: empty for none
    /// said. Up to [`crate::MAX_MODEL_CHARS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// Opens the direct message with someone, or with several people at once,
/// starting it if needed. The same people always make the same one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenDirect {
    /// One person; empty when `user_ids` says who.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user_id: String,
    /// Several, for a group: at most `MAX_DIRECT_PEOPLE` with you.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_ids: Vec<String>,
}

/// Most messages in one [`ExportPage`].
pub const EXPORT_PAGE: usize = 500;

/// The start of a workspace's export, for its owners: who's in it, and its
/// public channels, archived ones too. Each channel's messages come a page
/// at a time ([`ExportPage`]), so a big workspace is never all in memory
/// at once. Private channels and direct messages aren't included.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportStart {
    /// The workspace's id.
    pub workspace: String,
    /// When the export was started, in milliseconds since the Unix epoch.
    pub exported_at_ms: i64,
    pub people: Vec<crate::Person>,
    pub channels: Vec<crate::Channel>,
}

/// Up to [`EXPORT_PAGE`] of a public channel's messages after the one
/// asked for, oldest first, replies with their `parent_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportPage {
    pub messages: Vec<crate::Message>,
    /// Whether there are more after these.
    pub more: bool,
}

/// The file an export makes: the [`ExportStart`], with the workspace's name
/// and each channel's messages put together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Export {
    pub workspace: String,
    pub name: String,
    pub exported_at_ms: i64,
    pub people: Vec<crate::Person>,
    pub channels: Vec<ExportedChannel>,
}

/// One public channel in an [`Export`], and every message in it, oldest
/// first, replies with their `parent_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportedChannel {
    #[serde(flatten)]
    pub channel: crate::Channel,
    pub messages: Vec<crate::Message>,
}

/// Sets your status in a workspace, or with `None` clears it: shown beside
/// your name to everyone in it, and tidied by
/// [`tidy_status`](crate::tidy_status), ending no more than
/// [`MAX_STATUS_MS`](crate::MAX_STATUS_MS) from now. Answered with your
/// [`Person`](crate::Person), and everyone connected hears of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetStatus {
    #[serde(default)]
    pub status: Option<crate::Status>,
}

/// Changes what you've written about yourself in a workspace. Everyone
/// connected hears of it as a `ServerMsg::Person`.
///
/// Your picture is changed apart from this: `POST
/// /workspaces/{id}/pictures?width=…&height=…` with the image's bytes (one
/// of `PICTURE_TYPES`, up to `MAX_PICTURE_BYTES`) makes it your picture, and
/// `DELETE /workspaces/{id}/pictures` takes it away. Each answers with your
/// [`Person`](crate::Person) as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateProfile {
    /// Up to `MAX_BIO_CHARS`, tidied by `tidy_bio`.
    pub bio: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_links_give_their_token() {
        let token = "0f736a1eecd79ab39ea8396c";
        assert_eq!(
            sign_in_token(&format!("https://chat.example.com/signin?link={token}")).as_deref(),
            Some(token)
        );
        assert_eq!(
            sign_in_token(&format!(" {SIGN_IN_SCHEME}{} ", token.to_uppercase())).as_deref(),
            Some(token)
        );
        assert_eq!(sign_in_token(token).as_deref(), Some(token));
        assert_eq!(
            sign_in_token(&format!("https://x/signin?a=1&link={token}#top")).as_deref(),
            Some(token)
        );
        assert_eq!(sign_in_token("https://x/signin?email=a@b.c"), None);
        assert_eq!(sign_in_token("not a link"), None);
        assert_eq!(sign_in_token(""), None);
    }
}
