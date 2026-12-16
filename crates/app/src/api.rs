//! Calls to the yaklet HTTP API. These block, so run them off the UI thread.

use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use yaklet_protocol::api::{
    AddToChannel, AgentSecrets, AiSettings, ApiError, App, AppMade, AppToken, Balance,
    CreateChannel, CreateInvite, CreateWorkspace, DevSignIn, ExportPage, ExportStart, GuestInvite,
    Invite, JoinShared, Me, Member, Models, NewAgent, NewApp, NewWebhook, OpenDirect, PagesRead,
    ReadPages, RequestCode, Role, Secret, ServerInfo, Session, SetAi, SetModels, SetSecret,
    SetStatus, SetWebTools, ShareChannel, ShareInvite, Shared, SignInLink, TransferOwnership,
    UpdateAgent, UpdateApp, UpdateChannel, UpdateMe, UpdateMember, UpdateProfile, UpdateWorkspace,
    UseLink, User, VerifyCode, WebFound, WebSearch, WebTools, Webhook, Workspace,
};
use yaklet_protocol::pages::{
    NewPage, PageAsks, PageChannel, PageDatum, PageFetch, PageFetched, PageInfo, PageOpen,
    PagePublished, PageVersion, SetPageDatum, UpdatePage,
};
use yaklet_protocol::{Channel, FileInfo, ImageInfo, MAX_FILE_BYTES, MAX_IMAGE_BYTES, Person};

use crate::devtools::Logger;
use crate::images::{Upload, human_size};

/// Most requests are small and should answer quickly.
const TIMEOUT: Duration = Duration::from_secs(15);
/// Reading web pages waits for each to load, at most 45 seconds, at
/// TinyFish.
const PAGES_TIMEOUT: Duration = Duration::from_secs(100);
/// Images can take a while on a slow connection.
const IMAGE_TIMEOUT: Duration = Duration::from_secs(300);
/// How long making or changing a page may take: up to 5 MB of its files.
const PAGE_UPLOAD_TIMEOUT: Duration = Duration::from_secs(120);
/// And other files longer: up to 100 MB.
const FILE_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// An error message that is safe to show the person.
pub type Result<T> = std::result::Result<T, String>;

/// The error when the server doesn't answer at all.
pub const UNREACHABLE: &str = "Can’t reach the yaklet server. Check your connection.";
/// The error when the server says the session is over (401): the only one
/// that means signing in again.
pub const SIGNED_OUT: &str = "You’ve been signed out. Sign in again.";

/// A file other than an image to upload, straight from the disk, with an
/// image uploaded just before to show as a picture of it.
pub struct FileUpload<'a> {
    pub path: &'a Path,
    pub name: &'a str,
    pub content_type: &'a str,
    pub preview_id: Option<&'a str>,
}

/// How far an upload has got, and a way to stop it.
#[derive(Clone, Default)]
pub struct Progress {
    sent: Arc<AtomicU64>,
    cancelled: Arc<AtomicBool>,
}

impl Progress {
    /// Bytes handed to the connection so far.
    pub fn sent(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }

    /// Stops the upload at the next chunk, failing it.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// Another upload's progress, stopped along with this one: a file's
    /// picture, which goes just before it.
    pub fn alongside(&self) -> Progress {
        Progress {
            sent: Arc::default(),
            cancelled: self.cancelled.clone(),
        }
    }
}

#[derive(Clone)]
pub struct Api {
    // Clones share idle connections, including between picture downloads.
    // The bearer token belongs to each request, never to the pool.
    client: ureq::Agent,
    base: String,
    token: Option<String>,
    /// Development builds: where each request is reported.
    log: Option<Logger>,
}

impl Api {
    pub fn new(base: &str, token: Option<String>, log: Option<Logger>) -> Self {
        Self {
            // The API has no redirects. Never repeat a signed request at
            // another address, even one the server returns.
            client: ureq::Agent::config_builder()
                .max_redirects(0)
                .http_status_as_error(false)
                .proxy(None)
                .build()
                .into(),
            base: base.trim_end_matches('/').to_string(),
            token,
            log,
        }
    }

    /// The same client, signed in with `token`.
    pub fn with_token(&self, token: String) -> Self {
        Self {
            token: Some(token),
            ..self.clone()
        }
    }

    pub fn log(&self) -> Option<&Logger> {
        self.log.as_ref()
    }

    /// The server's address.
    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn team_emoji(&self, workspace: &str) -> Result<Vec<crate::emoji_picker::TeamEmoji>> {
        json(self.send(
            "POST",
            &format!("/workspaces/{workspace}/emoji"),
            Some(&json!({"action":"list"})),
        )?)
    }

    pub fn read_reply(&self, workspace: &str, channel: &str, id: i64) -> Result<()> {
        self.send(
            "POST",
            &format!("/workspaces/{workspace}/inbox"),
            Some(&serde_json::json!({"action":"seen","channel":channel,"id":id})),
        )?;
        Ok(())
    }

    pub(crate) fn desktop_session(&self) -> Option<&str> {
        self.token.as_deref()
    }

    /// Signs in as one of the made-up people on a development server.
    pub fn dev_sign_in(&self, name: &str) -> Result<Session> {
        let body = DevSignIn {
            name: name.to_string(),
        };
        json(self.send("POST", "/dev/sign-in", Some(&body))?)
    }

    pub fn info(&self) -> Result<ServerInfo> {
        json(self.send("GET", "/info", None::<&()>)?)
    }

    pub fn request_code(&self, email: &str) -> Result<()> {
        let body = RequestCode {
            email: email.to_string(),
        };
        self.send("POST", "/auth/code", Some(&body)).map(drop)
    }

    pub fn verify_code(&self, email: &str, code: &str) -> Result<Session> {
        let body = VerifyCode {
            email: email.to_string(),
            code: code.to_string(),
        };
        json(self.send("POST", "/auth/verify", Some(&body))?)
    }

    /// Signs in with a sign-in link someone made, or the token in one.
    pub fn use_link(&self, link: &str) -> Result<Session> {
        let body = UseLink {
            link: link.to_string(),
        };
        json(self.send("POST", "/auth/link", Some(&body))?)
    }

    /// A sign-in link for yourself, for another device.
    pub fn own_link(&self) -> Result<SignInLink> {
        json(self.send("POST", "/me/sign-in-link", None::<&()>)?)
    }

    /// A sign-in link for someone in the workspace, by an owner or admin.
    pub fn member_link(&self, workspace: &str, user_id: &str) -> Result<SignInLink> {
        let path = format!("/workspaces/{workspace}/members/{user_id}/sign-in-link");
        json(self.send("POST", &path, None::<&()>)?)
    }

    pub fn logout(&self) -> Result<()> {
        self.send("POST", "/auth/logout", None::<&()>).map(drop)
    }

    pub fn me(&self) -> Result<Me> {
        json(self.send("GET", "/me", None::<&()>)?)
    }

    /// Changes your name, in every workspace you're in.
    pub fn rename(&self, name: &str) -> Result<User> {
        let body = UpdateMe {
            name: Some(name.to_string()),
            email_missed: None,
        };
        json(self.send("PATCH", "/me", Some(&body))?)
    }

    /// Whether to be emailed about direct messages and mentions you miss.
    pub fn set_email_missed(&self, on: bool) -> Result<User> {
        let body = UpdateMe {
            name: None,
            email_missed: Some(on),
        };
        json(self.send("PATCH", "/me", Some(&body))?)
    }

    /// Sets your status in a workspace, or with `None` clears it.
    pub fn set_status(
        &self,
        workspace: &str,
        status: Option<yaklet_protocol::Status>,
    ) -> Result<Person> {
        let path = format!("/workspaces/{workspace}/status");
        json(self.send("POST", &path, Some(&SetStatus { status }))?)
    }

    /// Changes what you've written about yourself in `workspace`.
    pub fn update_profile(&self, workspace: &str, bio: &str) -> Result<Person> {
        let body = UpdateProfile {
            bio: bio.to_string(),
        };
        let path = format!("/workspaces/{workspace}/profile");
        json(self.send("POST", &path, Some(&body))?)
    }

    /// Makes `upload` your picture in `workspace`, in place of the last.
    /// Makes `upload` your picture in `workspace`, or with `agent_id` that
    /// of an agent of yours.
    pub fn upload_picture(
        &self,
        workspace: &str,
        upload: &Upload,
        agent_id: Option<&str>,
    ) -> Result<Person> {
        let path = format!("/workspaces/{workspace}/pictures");
        let started = Instant::now();
        let mut request = self
            .post(&path, IMAGE_TIMEOUT)
            .query("width", upload.width.to_string())
            .query("height", upload.height.to_string());
        if let Some(agent_id) = agent_id {
            request = request.query("agent_id", agent_id);
        }
        let result = request
            .header("Content-Type", upload.content_type)
            .header("Content-Length", &upload.bytes.len().to_string())
            .send(upload.bytes.as_slice());
        let note = json!({
            "picture": upload.content_type,
            "size": human_size(upload.bytes.len() as u64),
            "width": upload.width,
            "height": upload.height,
        });
        json(self.finish("POST", &path, started, Some(&note), result)?)
    }

    /// Goes back to the default figure in `workspace`, or for an agent of
    /// yours to its kind's logo.
    pub fn remove_picture(&self, workspace: &str, agent_id: Option<&str>) -> Result<Person> {
        let path = match agent_id {
            Some(agent_id) => format!("/workspaces/{workspace}/pictures?agent_id={agent_id}"),
            None => format!("/workspaces/{workspace}/pictures"),
        };
        json(self.send("DELETE", &path, None::<&()>)?)
    }

    pub fn create_workspace(&self, name: &str) -> Result<Workspace> {
        let body = CreateWorkspace {
            name: name.to_string(),
        };
        json(self.send("POST", "/workspaces", Some(&body))?)
    }

    pub fn members(&self, workspace: &str) -> Result<Vec<Member>> {
        json(self.send(
            "GET",
            &format!("/workspaces/{workspace}/members"),
            None::<&()>,
        )?)
    }

    /// Writes the workspace's export into `to`, named `name`: its people
    /// and public channels, as an [`Export`](yaklet_protocol::api::Export).
    /// It comes a page of messages at a time, so neither the server nor the
    /// app ever holds a big workspace's all at once. Owners only.
    pub fn export(&self, workspace: &str, name: &str, to: &mut impl Write) -> Result<()> {
        let path = format!("/workspaces/{workspace}/export");
        let start: ExportStart = json(self.send("GET", &path, None::<&()>)?)?;
        write_export(
            &start,
            name,
            |channel_id, after| self.export_page(workspace, channel_id, after),
            to,
        )
    }

    /// A page of a public channel's messages after `after`, for its export.
    fn export_page(&self, workspace: &str, channel_id: &str, after: i64) -> Result<ExportPage> {
        let path = format!("/workspaces/{workspace}/export/channels/{channel_id}/{after}");
        let started = Instant::now();
        match self.get(&path, FILE_TIMEOUT).call() {
            Ok(response) if response.status().is_success() => {
                let status = response.status().as_u16();
                // Even a malformed export page has a finite memory budget.
                let text = response
                    .into_body()
                    .with_config()
                    .limit(128 * 1024 * 1024)
                    .read_to_string()
                    .map_err(|_| UNREACHABLE.to_string())?;
                // Its size, not its text, which could be megabytes.
                if let Some(log) = &self.log {
                    let note = format!("({} of export)", human_size(text.len() as u64));
                    log.http("GET", &path, Some(status), started.elapsed(), None, &note);
                }
                json(text)
            }
            failed => self
                .finish("GET", &path, started, None, failed)
                .and_then(json),
        }
    }

    /// Changes someone's role. Owners only.
    pub fn update_member(&self, workspace: &str, user_id: &str, role: Role) -> Result<Member> {
        let path = format!("/workspaces/{workspace}/members/{user_id}");
        json(self.send("PATCH", &path, Some(&UpdateMember { role }))?)
    }

    /// Hands the workspace's primary ownership to someone else in it. Its
    /// primary owner only.
    pub fn transfer_ownership(&self, workspace: &str, user_id: &str) -> Result<Workspace> {
        let path = format!("/workspaces/{workspace}/primary-owner");
        let body = TransferOwnership {
            user_id: user_id.to_string(),
        };
        json(self.send("POST", &path, Some(&body))?)
    }

    /// Removes someone from the workspace. Owners and admins, as
    /// [`Role::may_remove`] says.
    pub fn remove_member(&self, workspace: &str, user_id: &str) -> Result<()> {
        let path = format!("/workspaces/{workspace}/members/{user_id}");
        self.send("DELETE", &path, None::<&()>).map(drop)
    }

    /// Changes who can invite people. Owners and admins only.
    pub fn update_workspace(&self, workspace: &str, members_can_invite: bool) -> Result<Workspace> {
        let body = UpdateWorkspace { members_can_invite };
        json(self.send("PATCH", &format!("/workspaces/{workspace}"), Some(&body))?)
    }

    /// Invitations not accepted yet. Owners and admins only.
    pub fn invites(&self, workspace: &str) -> Result<Vec<Invite>> {
        json(self.send(
            "GET",
            &format!("/workspaces/{workspace}/invites"),
            None::<&()>,
        )?)
    }

    /// Invites `email` to the workspace, which emails them. Owners and
    /// admins, or anyone if the workspace lets every member.
    /// As a guest, with `guest`: owners and admins only.
    pub fn create_invite(
        &self,
        workspace: &str,
        email: &str,
        guest: Option<GuestInvite>,
    ) -> Result<Invite> {
        let body = CreateInvite {
            email: email.to_string(),
            guest,
        };
        json(self.send(
            "POST",
            &format!("/workspaces/{workspace}/invites"),
            Some(&body),
        )?)
    }

    pub fn revoke_invite(&self, workspace: &str, invite_id: &str) -> Result<()> {
        let path = format!("/workspaces/{workspace}/invites/{invite_id}");
        self.send("DELETE", &path, None::<&()>).map(drop)
    }

    pub fn accept_invite(&self, invite_id: &str) -> Result<Workspace> {
        json(self.send("POST", &format!("/invites/{invite_id}/accept"), None::<&()>)?)
    }

    pub fn create_channel(&self, workspace: &str, name: &str, private: bool) -> Result<Channel> {
        let body = CreateChannel {
            name: name.to_string(),
            private,
        };
        json(self.send(
            "POST",
            &format!("/workspaces/{workspace}/channels"),
            Some(&body),
        )?)
    }

    pub fn add_to_channel(&self, workspace: &str, channel: &str, user_id: &str) -> Result<Channel> {
        let body = AddToChannel {
            user_id: user_id.to_string(),
        };
        let path = format!("/workspaces/{workspace}/channels/{channel}/members");
        json(self.send("POST", &path, Some(&body))?)
    }

    /// Changes a channel's name, topic or archiving.
    pub fn update_channel(
        &self,
        workspace: &str,
        channel: &str,
        update: &UpdateChannel,
    ) -> Result<Channel> {
        let path = format!("/workspaces/{workspace}/channels/{channel}");
        json(self.send("PATCH", &path, Some(update))?)
    }

    pub fn support(
        &self,
        workspace: &str,
        request: &serde_json::Value,
    ) -> Result<serde_json::Value> {
        let client = Self {
            log: None,
            ..self.clone()
        };
        json(client.send(
            "POST",
            &format!("/workspaces/{workspace}/support"),
            Some(request),
        )?)
    }

    /// Keep private document contents out of the development network log.
    pub fn knowledge<T: DeserializeOwned>(
        &self,
        workspace: &str,
        request: &yaklet_protocol::knowledge::Request,
    ) -> Result<T> {
        let client = Self {
            log: None,
            ..self.clone()
        };
        json(client.send(
            "POST",
            &format!("/workspaces/{workspace}/knowledge"),
            Some(request),
        )?)
    }

    // --- Pages, a channel's tabs (docs/pages.md) ---

    /// A channel's pages, with their files.
    pub fn list_pages(&self, workspace: &str, channel: &str) -> Result<Vec<PageInfo>> {
        let path = format!("/workspaces/{workspace}/channels/{channel}/pages");
        json(self.send("GET", &path, None::<&()>)?)
    }

    /// Makes a page on a channel.
    pub fn create_page(&self, workspace: &str, channel: &str, page: &NewPage) -> Result<PageInfo> {
        let path = format!("/workspaces/{workspace}/channels/{channel}/pages");
        json(self.send_within("POST", &path, Some(page), PAGE_UPLOAD_TIMEOUT)?)
    }

    /// Changes a page, as a new version.
    pub fn update_page(
        &self,
        workspace: &str,
        page: &str,
        update: &UpdatePage,
    ) -> Result<PageInfo> {
        let path = format!("/workspaces/{workspace}/pages/{page}");
        json(self.send_within("PATCH", &path, Some(update), PAGE_UPLOAD_TIMEOUT)?)
    }

    /// One of a page's files, as the server reads it out: its text, or
    /// its bytes in base64.
    pub fn read_page(&self, workspace: &str, page: &str, file: &str) -> Result<serde_json::Value> {
        let path = format!("/workspaces/{workspace}/pages/{page}/read");
        json(self.send("POST", &path, Some(&json!({ "path": file })))?)
    }

    /// Publishes a page at a public address, for anyone: owners and
    /// admins. Its address.
    pub fn publish_page(&self, workspace: &str, page: &str) -> Result<String> {
        let path = format!("/workspaces/{workspace}/pages/{page}/publish");
        let published: PagePublished = json(self.send("POST", &path, None::<&()>)?)?;
        Ok(match published.url.strip_prefix('/') {
            Some(_) => format!("{}{}", self.base.trim_end_matches('/'), published.url),
            None => published.url,
        })
    }

    /// Takes a page's public address away.
    pub fn unpublish_page(&self, workspace: &str, page: &str) -> Result<()> {
        let path = format!("/workspaces/{workspace}/pages/{page}/publish");
        self.send("DELETE", &path, None::<&()>).map(drop)
    }

    /// What a page asks of the vault, and whether it's allowed.
    pub fn page_asks(&self, workspace: &str, page: &str) -> Result<PageAsks> {
        let path = format!("/workspaces/{workspace}/pages/{page}/requests");
        json(self.send("GET", &path, None::<&()>)?)
    }

    /// Allows what a page asks, at the version it was seen at (owners and
    /// admins; refused if it's changed since), or with `None`, takes it
    /// away.
    pub fn allow_page_asks(&self, workspace: &str, page: &str, version: Option<u32>) -> Result<()> {
        let path = format!("/workspaces/{workspace}/pages/{page}/requests/allow");
        match version {
            Some(version) => self.send("POST", &path, Some(&json!({ "version": version }))),
            None => self.send("DELETE", &path, None::<&()>),
        }
        .map(drop)
    }

    /// A request a page makes with what it was allowed, as you.
    pub fn page_fetch(
        &self,
        workspace: &str,
        page: &str,
        fetch: &PageFetch,
    ) -> Result<PageFetched> {
        let path = format!("/workspaces/{workspace}/pages/{page}/fetch");
        json(self.send_within("POST", &path, Some(fetch), PAGE_UPLOAD_TIMEOUT)?)
    }

    /// A page's values (docs/pages.md, live data).
    pub fn page_data(&self, workspace: &str, page: &str) -> Result<Vec<PageDatum>> {
        let path = format!("/workspaces/{workspace}/pages/{page}/data");
        json(self.send("GET", &path, None::<&()>)?)
    }

    /// Sets one of a page's values, as you or an agent of yours; `null`
    /// removes it.
    pub fn set_page_datum(
        &self,
        workspace: &str,
        page: &str,
        set: &SetPageDatum,
    ) -> Result<PageDatum> {
        let path = format!("/workspaces/{workspace}/pages/{page}/data");
        json(self.send("PUT", &path, Some(set))?)
    }

    /// A page's channel's newest messages, if the page may read them.
    pub fn page_channel(
        &self,
        workspace: &str,
        page: &str,
        limit: Option<usize>,
    ) -> Result<PageChannel> {
        let path = format!("/workspaces/{workspace}/pages/{page}/channel");
        json(self.send("POST", &path, Some(&json!({ "limit": limit })))?)
    }

    /// Where to see a page now: an address on this server, for a while.
    pub fn open_page(&self, workspace: &str, page: &str) -> Result<PageOpen> {
        let path = format!("/workspaces/{workspace}/pages/{page}/open");
        let mut open: PageOpen = json(self.send("GET", &path, None::<&()>)?)?;
        // A path on the server's own address, unless pages have a site of
        // their own (PAGES_URL), whose whole address it is.
        let base = self.base.trim_end_matches('/');
        if open.url.starts_with('/') {
            open.url = format!("{base}{}", open.url);
        }
        if let Some(public) = open.published_url.as_mut()
            && public.starts_with('/')
        {
            *public = format!("{base}{public}");
        }
        Ok(open)
    }

    /// A page's versions that are kept, newest first.
    pub fn page_versions(&self, workspace: &str, page: &str) -> Result<Vec<PageVersion>> {
        let path = format!("/workspaces/{workspace}/pages/{page}/versions");
        json(self.send("GET", &path, None::<&()>)?)
    }

    /// Makes a page as it was at `version`, as a new version.
    pub fn restore_page(&self, workspace: &str, page: &str, version: u32) -> Result<PageInfo> {
        let path = format!("/workspaces/{workspace}/pages/{page}/restore");
        json(self.send("POST", &path, Some(&json!({ "version": version })))?)
    }

    /// Removes a page, for everyone.
    pub fn remove_page(&self, workspace: &str, page: &str) -> Result<()> {
        let path = format!("/workspaces/{workspace}/pages/{page}");
        self.send("DELETE", &path, None::<&()>)?;
        Ok(())
    }

    // --- Channels shared with other organizations (docs/connect.md) ---

    /// Shares a channel with another organization, as `org`: a link to send
    /// them. A channel shared already gets another link.
    pub fn share_channel(&self, workspace: &str, channel: &str, org: &str) -> Result<ShareInvite> {
        let body = ShareChannel {
            org: org.to_string(),
        };
        let path = format!("/workspaces/{workspace}/channels/{channel}/share");
        json(self.send("POST", &path, Some(&body))?)
    }

    /// Another link to a shared channel, for one more organization.
    pub fn new_share_invite(&self, workspace: &str, share: &str) -> Result<ShareInvite> {
        let path = format!("/workspaces/{workspace}/shares/{share}/invites");
        json(self.send("POST", &path, None::<&()>)?)
    }

    /// The channels shared here, for owners and admins.
    pub fn shares(&self, workspace: &str) -> Result<Vec<Shared>> {
        json(self.send(
            "GET",
            &format!("/workspaces/{workspace}/shares"),
            None::<&()>,
        )?)
    }

    /// Joins a channel another organization shared, with the link it sent.
    pub fn join_shared(&self, workspace: &str, link: &str, org: &str) -> Result<Channel> {
        let body = JoinShared {
            link: link.to_string(),
            org: org.to_string(),
        };
        json(self.send(
            "POST",
            &format!("/workspaces/{workspace}/shares/join"),
            Some(&body),
        )?)
    }

    /// Stops sharing a channel here; it stays, as an ordinary channel.
    pub fn stop_sharing(&self, workspace: &str, share: &str) -> Result<()> {
        let path = format!("/workspaces/{workspace}/shares/{share}");
        self.send("DELETE", &path, None::<&()>).map(drop)
    }

    /// Takes someone out of a channel: with your own id, leaves it.
    pub fn take_out_of_channel(&self, workspace: &str, channel: &str, user_id: &str) -> Result<()> {
        let path = format!("/workspaces/{workspace}/channels/{channel}/members/{user_id}");
        self.send("DELETE", &path, None::<&()>).map(drop)
    }

    /// Opens the direct message with these people, starting it if needed.
    pub fn open_direct(&self, workspace: &str, user_ids: &[String]) -> Result<Channel> {
        let body = match user_ids {
            // As one person, which servers from before groups understand.
            [one] => OpenDirect {
                user_id: one.clone(),
                ..OpenDirect::default()
            },
            _ => OpenDirect {
                user_ids: user_ids.to_vec(),
                ..OpenDirect::default()
            },
        };
        json(self.send("POST", &format!("/workspaces/{workspace}/dms"), Some(&body))?)
    }

    /// Adds an agent of yours to `workspace`, to run on this computer.
    pub fn create_agent(&self, workspace: &str, name: &str, runtime: &str) -> Result<Person> {
        let body = NewAgent {
            name: name.to_string(),
            runtime: runtime.to_string(),
        };
        json(self.send(
            "POST",
            &format!("/workspaces/{workspace}/agents"),
            Some(&body),
        )?)
    }

    /// What's deployed in the company's Cloudflare account: what the
    /// server read lately, or with `fresh`, what it reads now.
    pub fn sites(&self, workspace: &str, fresh: bool) -> Result<yaklet_protocol::api::Sites> {
        let path = if fresh {
            format!("/workspaces/{workspace}/sites/fresh")
        } else {
            format!("/workspaces/{workspace}/sites")
        };
        json(self.send("GET", &path, None::<&()>)?)
    }

    /// What's in `workspace`'s vault: never a value.
    pub fn vault(&self, workspace: &str) -> Result<Vec<Secret>> {
        json(self.send(
            "GET",
            &format!("/workspaces/{workspace}/vault"),
            None::<&()>,
        )?)
    }

    /// Adds a secret to the vault or changes one. Owners and admins.
    pub fn set_secret(&self, workspace: &str, name: &str, set: &SetSecret) -> Result<Secret> {
        json(self.send(
            "PUT",
            &format!("/workspaces/{workspace}/vault/{name}"),
            Some(set),
        )?)
    }

    /// Whether `workspace`'s agents search the web, and with whose key.
    pub fn web_tools(&self, workspace: &str) -> Result<WebTools> {
        json(self.send("GET", &format!("/workspaces/{workspace}/web"), None::<&()>)?)
    }

    /// Turns web search on or off for the workspace's agents. Owners and
    /// admins.
    pub fn set_web_tools(&self, workspace: &str, set: &SetWebTools) -> Result<WebTools> {
        json(self.send("PUT", &format!("/workspaces/{workspace}/web"), Some(set))?)
    }

    /// The workspace's apps: bots that post through the API and webhooks.
    pub fn apps(&self, workspace: &str) -> Result<Vec<App>> {
        json(self.send("GET", &format!("/workspaces/{workspace}/apps"), None::<&()>)?)
    }

    /// Adds an app; its token comes back this once. Owners and admins.
    pub fn create_app(&self, workspace: &str, new: &NewApp) -> Result<AppMade> {
        json(self.send("POST", &format!("/workspaces/{workspace}/apps"), Some(new))?)
    }

    pub fn update_app(&self, workspace: &str, app: &str, update: &UpdateApp) -> Result<App> {
        let path = format!("/workspaces/{workspace}/apps/{app}");
        json(self.send("PATCH", &path, Some(update))?)
    }

    pub fn remove_app(&self, workspace: &str, app: &str) -> Result<()> {
        let path = format!("/workspaces/{workspace}/apps/{app}");
        self.send("DELETE", &path, None::<&()>).map(drop)
    }

    /// A new token for an app, this once; the old one stops working.
    pub fn new_app_token(&self, workspace: &str, app: &str) -> Result<AppToken> {
        let path = format!("/workspaces/{workspace}/apps/{app}/token");
        json(self.send("POST", &path, None::<&()>)?)
    }

    /// Adds an incoming webhook; its address's path comes back this once.
    pub fn add_webhook(&self, workspace: &str, app: &str, new: &NewWebhook) -> Result<Webhook> {
        let path = format!("/workspaces/{workspace}/apps/{app}/webhooks");
        json(self.send("POST", &path, Some(new))?)
    }

    pub fn new_webhook_secret(&self, workspace: &str, app: &str, hook: &str) -> Result<Webhook> {
        let path = format!("/workspaces/{workspace}/apps/{app}/webhooks/{hook}/secret");
        json(self.send("POST", &path, None::<&()>)?)
    }

    pub fn remove_webhook(&self, workspace: &str, app: &str, hook: &str) -> Result<()> {
        let path = format!("/workspaces/{workspace}/apps/{app}/webhooks/{hook}");
        self.send("DELETE", &path, None::<&()>).map(drop)
    }

    /// The workspace's AI features, and whether the server has AI off.
    pub fn ai_settings(&self, workspace: &str) -> Result<AiSettings> {
        json(self.send("GET", &format!("/workspaces/{workspace}/ai"), None::<&()>)?)
    }

    /// Turns the workspace's AI features on or off. Owners and admins.
    pub fn set_ai(&self, workspace: &str, set: &SetAi) -> Result<AiSettings> {
        json(self.send("PUT", &format!("/workspaces/{workspace}/ai"), Some(set))?)
    }

    /// What's left to spend at each service the workspace uses with its own
    /// key. Owners and admins; each service is waited for a while.
    pub fn balances(&self, workspace: &str) -> Result<Vec<Balance>> {
        let path = format!("/workspaces/{workspace}/balances");
        json(self.send_within("GET", &path, None::<&()>, TIMEOUT * 2)?)
    }

    /// Where `workspace`'s agents get models, and with whose key.
    pub fn models(&self, workspace: &str) -> Result<Models> {
        json(self.send(
            "GET",
            &format!("/workspaces/{workspace}/models"),
            None::<&()>,
        )?)
    }

    /// Changes where the workspace's agents get models. Owners and admins.
    pub fn set_models(&self, workspace: &str, set: &SetModels) -> Result<Models> {
        json(self.send("PUT", &format!("/workspaces/{workspace}/models"), Some(set))?)
    }

    /// Searches the web, for one of your agents.
    pub fn web_search(&self, workspace: &str, search: &WebSearch) -> Result<WebFound> {
        let path = format!("/workspaces/{workspace}/web/search");
        json(self.send_within("POST", &path, Some(search), TIMEOUT * 2)?)
    }

    /// Reads web pages, for one of your agents.
    pub fn read_pages(&self, workspace: &str, pages: &ReadPages) -> Result<PagesRead> {
        let path = format!("/workspaces/{workspace}/web/pages");
        json(self.send_within("POST", &path, Some(pages), PAGES_TIMEOUT)?)
    }

    /// Takes a secret out of the vault. Owners and admins.
    pub fn remove_secret(&self, workspace: &str, name: &str) -> Result<()> {
        let path = format!("/workspaces/{workspace}/vault/{name}");
        self.send("DELETE", &path, None::<&()>).map(drop)
    }

    /// The secrets an agent of yours may use, with their values.
    pub fn secrets_for(&self, workspace: &str, agent_id: &str) -> Result<AgentSecrets> {
        let path = format!("/workspaces/{workspace}/vault/agents/{agent_id}");
        json(self.send("POST", &path, None::<&()>)?)
    }

    /// Changes an agent of yours: its name, or the model it says it uses.
    pub fn update_agent(
        &self,
        workspace: &str,
        agent_id: &str,
        update: &UpdateAgent,
    ) -> Result<Person> {
        let path = format!("/workspaces/{workspace}/agents/{agent_id}");
        json(self.send("PATCH", &path, Some(update))?)
    }

    /// Removes an agent: yours, or anyone's as an owner or admin.
    pub fn remove_agent(&self, workspace: &str, agent_id: &str) -> Result<()> {
        let path = format!("/workspaces/{workspace}/agents/{agent_id}");
        self.send("DELETE", &path, None::<&()>).map(drop)
    }

    /// Uploads an image to a channel, counting the bytes sent so far into
    /// `sent`. It is shared once a message names it.
    pub fn upload_image(
        &self,
        workspace: &str,
        channel_id: &str,
        upload: &Upload,
        progress: Progress,
    ) -> Result<ImageInfo> {
        let path = format!("/workspaces/{workspace}/images");
        let started = Instant::now();
        let request = self
            .post(&path, IMAGE_TIMEOUT)
            .query("channel_id", channel_id)
            .query("name", &upload.name)
            .query("width", upload.width.to_string())
            .query("height", upload.height.to_string())
            .header("Content-Type", upload.content_type)
            // Without a length ureq would send the body in chunks, and the
            // server needs the length to store it.
            .header("Content-Length", &upload.bytes.len().to_string());
        let result = request.send(ureq::SendBody::from_reader(&mut Counting {
            inner: Cursor::new(&upload.bytes),
            progress,
        }));
        let note = json!({
            "image": upload.name,
            "type": upload.content_type,
            "size": human_size(upload.bytes.len() as u64),
            "width": upload.width,
            "height": upload.height,
        });
        json(self.finish("POST", &path, started, Some(&note), result)?)
    }

    /// Fetches an image's bytes.
    pub fn download_image(&self, workspace: &str, id: &str) -> Result<Vec<u8>> {
        self.download_picture_at(&format!("/workspaces/{workspace}/images/{id}"))
    }

    /// Fetches someone's picture of themselves.
    pub fn download_picture(&self, workspace: &str, id: &str) -> Result<Vec<u8>> {
        self.download_picture_at(&format!("/workspaces/{workspace}/pictures/{id}"))
    }

    fn download_picture_at(&self, path: &str) -> Result<Vec<u8>> {
        let path = path.to_string();
        let started = Instant::now();
        match self.get(&path, IMAGE_TIMEOUT).call() {
            Ok(response) if response.status().is_success() => {
                let status = response.status().as_u16();
                let mut bytes = Vec::new();
                let read = response
                    .into_body()
                    .into_reader()
                    .take(MAX_IMAGE_BYTES + 1)
                    .read_to_end(&mut bytes);
                if let Some(log) = &self.log {
                    let note = format!("({} of image)", human_size(bytes.len() as u64));
                    log.http("GET", &path, Some(status), started.elapsed(), None, &note);
                }
                match read {
                    // More than any image can be: not one.
                    Ok(_) if bytes.len() as u64 > MAX_IMAGE_BYTES => {
                        Err("That image is too big.".to_string())
                    }
                    Ok(_) => Ok(bytes),
                    Err(_) => Err(UNREACHABLE.to_string()),
                }
            }
            failed => self
                .finish("GET", &path, started, None, failed)
                .map(String::into_bytes),
        }
    }

    /// Uploads any other file to a channel, straight from the disk,
    /// counting into `sent` as it goes.
    pub fn upload_file(
        &self,
        workspace: &str,
        channel_id: &str,
        upload: FileUpload,
        progress: Progress,
    ) -> Result<FileInfo> {
        let FileUpload {
            path: file,
            name,
            content_type,
            preview_id,
        } = upload;
        let opened = std::fs::File::open(file).map_err(|_| format!("Couldn’t open {name}."))?;
        let size = opened
            .metadata()
            .map_err(|_| format!("Couldn’t open {name}."))?
            .len();
        let path = format!("/workspaces/{workspace}/files");
        let started = Instant::now();
        let request = self
            .post(&path, FILE_TIMEOUT)
            .query("channel_id", channel_id)
            .query("name", name)
            .header("Content-Type", content_type)
            .header("Content-Length", &size.to_string());
        let request = match preview_id {
            Some(preview_id) => request.query("preview_id", preview_id),
            None => request,
        };
        // Exactly the length announced, even if the file grows meanwhile.
        let result = request.send(ureq::SendBody::from_reader(&mut Counting {
            inner: opened.take(size),
            progress,
        }));
        let note = json!({ "file": name, "type": content_type, "size": human_size(size) });
        json(self.finish("POST", &path, started, Some(&note), result)?)
    }

    /// Fetches any other file into `to`, returning how many bytes came.
    pub fn download_file(&self, workspace: &str, id: &str, to: &mut impl Write) -> Result<u64> {
        let path = format!("/workspaces/{workspace}/files/{id}");
        let started = Instant::now();
        match self.get(&path, FILE_TIMEOUT).call() {
            Ok(response) if response.status().is_success() => {
                let status = response.status().as_u16();
                let copied = std::io::copy(
                    &mut response.into_body().into_reader().take(MAX_FILE_BYTES + 1),
                    to,
                );
                if let Some(log) = &self.log {
                    let size = copied.as_ref().map_or(0, |size| *size);
                    let note = format!("({} of file)", human_size(size));
                    log.http("GET", &path, Some(status), started.elapsed(), None, &note);
                }
                match copied {
                    Ok(size) if size > MAX_FILE_BYTES => Err("That file is too big.".to_string()),
                    Ok(size) => Ok(size),
                    Err(_) => Err(
                        "Couldn’t download it. Check your connection and disk space.".to_string(),
                    ),
                }
            }
            failed => self.finish("GET", &path, started, None, failed).map(|_| 0),
        }
    }

    fn prepare<T>(
        &self,
        request: ureq::RequestBuilder<T>,
        timeout: Duration,
    ) -> ureq::RequestBuilder<T> {
        let request = request.config().timeout_global(Some(timeout)).build();
        match &self.token {
            Some(token) => request.header("Authorization", format!("Bearer {token}")),
            None => request,
        }
    }

    fn get(
        &self,
        path: &str,
        timeout: Duration,
    ) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        self.prepare(self.client.get(format!("{}{path}", self.base)), timeout)
    }

    fn post(
        &self,
        path: &str,
        timeout: Duration,
    ) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
        self.prepare(self.client.post(format!("{}{path}", self.base)), timeout)
    }

    /// Makes a request and returns the response body.
    fn send(&self, method: &str, path: &str, body: Option<&impl Serialize>) -> Result<String> {
        self.send_within(method, path, body, TIMEOUT)
    }

    /// Makes a request, waiting up to `timeout`, and returns the response
    /// body.
    fn send_within(
        &self,
        method: &str,
        path: &str,
        body: Option<&impl Serialize>,
        timeout: Duration,
    ) -> Result<String> {
        let started = Instant::now();
        let body = body
            .map(serde_json::to_value)
            .transpose()
            .map_err(|_| "Couldn't encode the request.".to_string())?;
        let url = || format!("{}{path}", self.base);
        let result = match (method, body.as_ref()) {
            ("GET", None) => self.get(path, timeout).call(),
            ("DELETE", None) => self.prepare(self.client.delete(url()), timeout).call(),
            ("POST", None) => self.post(path, timeout).send_empty(),
            (method, Some(body)) => {
                let request = match method {
                    "POST" => self.post(path, timeout),
                    "PUT" => self.prepare(self.client.put(url()), timeout),
                    "PATCH" => self.prepare(self.client.patch(url()), timeout),
                    _ => return Err("Unexpected request method.".into()),
                };
                request
                    .header("Content-Type", "application/json")
                    .send(body.to_string())
            }
            _ => return Err("Unexpected request method.".into()),
        };
        self.finish(method, path, started, body.as_ref(), result)
    }

    /// Reads a response's body, or turns a failure into something to show,
    /// and reports the request to the network panel.
    fn finish(
        &self,
        method: &str,
        path: &str,
        started: Instant,
        body: Option<&serde_json::Value>,
        result: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<String> {
        let (status, text, outcome) = match result {
            Ok(response) if response.status().is_success() => {
                let status = response.status().as_u16();
                let text = response
                    .into_body()
                    .with_config()
                    .limit(16 * 1024 * 1024)
                    .read_to_string()
                    .map_err(|_| UNREACHABLE.to_string())?;
                if let Some(log) = &self.log {
                    log.http(method, path, Some(status), started.elapsed(), body, &text);
                }
                return Ok(text);
            }
            Ok(response) if response.status().is_redirection() => (
                Some(response.status().as_u16()),
                String::new(),
                Err(UNREACHABLE.to_string()),
            ),
            Ok(response) => {
                let status = response.status().as_u16();
                let text = response
                    .into_body()
                    .with_config()
                    .limit(64 * 1024)
                    .read_to_string()
                    .unwrap_or_default();
                // A wrong sign-in code is a 401 too, but only a request made
                // with a session can find the session over.
                let problem = if status == 401 && self.token.is_some() {
                    SIGNED_OUT.to_string()
                } else {
                    serde_json::from_str::<ApiError>(&text)
                        .map(|body| body.error)
                        .unwrap_or_else(|_| "Something went wrong. Try again.".to_string())
                };
                (Some(status), text, Err(problem))
            }
            Err(error) => (None, error.to_string(), Err(UNREACHABLE.to_string())),
        };
        if let Some(log) = &self.log {
            log.http(method, path, status, started.elapsed(), body, &text);
        }
        outcome
    }
}

/// An upload's body, counting what has been handed to the connection, and
/// failing once it's been cancelled.
struct Counting<R> {
    inner: R,
    progress: Progress,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.progress.cancelled.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        let read = self.inner.read(buf)?;
        self.progress.sent.fetch_add(read as u64, Ordering::Relaxed);
        Ok(read)
    }
}

/// Writes an export into `to` as one [`Export`](yaklet_protocol::api::Export),
/// asking `page` for each channel's messages after the last one written,
/// so only a page of them is ever in memory.
fn write_export(
    start: &ExportStart,
    name: &str,
    mut page: impl FnMut(&str, i64) -> Result<ExportPage>,
    to: &mut impl Write,
) -> Result<()> {
    let full = |_| "Couldn’t save the export. Check there’s room on your disk.".to_string();
    fn text(value: &(impl Serialize + ?Sized)) -> String {
        serde_json::to_string(value).unwrap_or_else(|_| "null".to_string())
    }
    write!(
        to,
        "{{\"workspace\":{},\"name\":{},\"exported_at_ms\":{},\"people\":{},\"channels\":[",
        text(&start.workspace),
        text(name),
        start.exported_at_ms,
        text(&start.people),
    )
    .map_err(full)?;
    for (index, channel) in start.channels.iter().enumerate() {
        let comma = if index > 0 { "," } else { "" };
        // The channel's own fields, then its messages beside them.
        let fields = text(channel);
        let fields = fields.strip_suffix('}').unwrap_or("{");
        let between = if fields.len() > 1 { "," } else { "" };
        write!(to, "{comma}{fields}{between}\"messages\":[").map_err(full)?;
        let (mut after, mut first) = (0, true);
        loop {
            let ExportPage { messages, more } = page(&channel.id, after)?;
            for message in &messages {
                let comma = if first { "" } else { "," };
                first = false;
                write!(to, "{comma}{}", text(message)).map_err(full)?;
            }
            if !more {
                break;
            }
            let Some(last) = messages.last().filter(|last| last.id > after) else {
                return Err("The server sent an incomplete export.".to_string());
            };
            after = last.id;
        }
        write!(to, "]}}").map_err(full)?;
    }
    write!(to, "]}}").map_err(full)?;
    to.flush().map_err(full)
}

fn json<T: DeserializeOwned>(body: String) -> Result<T> {
    serde_json::from_str(&body).map_err(|_| "The server sent something unexpected.".to_string())
}

#[cfg(test)]
mod tests {
    use yaklet_protocol::Channel;
    use yaklet_protocol::api::Export;

    use super::*;

    #[test]
    fn clones_reuse_the_connection_but_not_the_credentials() {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = Api::new(
            &format!("http://{}", listener.local_addr().unwrap()),
            None,
            None,
        );
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(stream);
            for token in [None, Some("one"), Some("two")] {
                let mut auth = None;
                for line in reader.by_ref().lines() {
                    let line = line.unwrap();
                    if line.is_empty() {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case("Authorization")
                    {
                        auth = Some(value.trim().to_owned());
                    }
                }
                assert_eq!(auth, token.map(|t| format!("Bearer {t}")));
                reader
                    .get_mut()
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                    .unwrap();
            }
        });
        for client in [
            api.clone(),
            api.with_token("one".into()),
            api.with_token("two".into()),
        ] {
            assert_eq!(client.send("GET", "/info", None::<&()>).unwrap(), "{}");
        }
        server.join().unwrap();
    }

    #[test]
    fn session_errors_and_redirects_stay_local() {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let signed_out = Api::new(&url, None, None);
        let signed_in = signed_out.with_token("one".into());
        let server = std::thread::spawn(move || {
            for status in [
                "401 Unauthorized",
                "401 Unauthorized",
                "307 Temporary Redirect",
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut input = BufReader::new(&mut stream);
                let mut size = 0;
                for line in input.by_ref().lines() {
                    let line = line.unwrap();
                    if line.is_empty() {
                        break;
                    }
                    if let Some((key, value)) = line.split_once(':')
                        && key.eq_ignore_ascii_case("Content-Length")
                    {
                        size = value.trim().parse::<usize>().unwrap();
                    }
                }
                let mut body = vec![0; size];
                input.read_exact(&mut body).unwrap();
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                    json!({"a":"b"})
                );
                let body = r#"{"error":"Wrong code."}"#;
                write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\nLocation: {url}/elsewhere\r\n\r\n{body}",body.len()).unwrap();
            }
            listener.set_nonblocking(true).unwrap();
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        });
        let post = |api: &Api| {
            api.send_within(
                "POST",
                "/verify",
                Some(&json!({"a":"b"})),
                Duration::from_secs(3),
            )
        };
        assert_eq!(post(&signed_out).unwrap_err(), "Wrong code.");
        assert_eq!(post(&signed_in).unwrap_err(), SIGNED_OUT);
        assert_eq!(post(&signed_in).unwrap_err(), UNREACHABLE);
        server.join().unwrap();
    }

    #[test]
    fn streamed_uploads_keep_the_size_and_filename() {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = Api::new(
            &format!("http://{}", listener.local_addr().unwrap()),
            None,
            None,
        );
        let name = "a + b & c.txt";
        const DATA: &[u8; 12] = b"upload bytes";
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut input = BufReader::new(stream);
            let mut line = String::new();
            input.read_line(&mut line).unwrap();
            let url = url::Url::parse(&format!(
                "http://localhost{}",
                line.split_whitespace().nth(1).unwrap()
            ))
            .unwrap();
            assert!(
                url.query_pairs()
                    .any(|(key, value)| key == "name" && value == name)
            );
            let mut length = None;
            for line in input.by_ref().lines() {
                let line = line.unwrap().to_ascii_lowercase();
                if line.is_empty() {
                    break;
                }
                assert!(!line.starts_with("transfer-encoding:"));
                if let Some(value) = line.strip_prefix("content-length:") {
                    length = Some(value.trim().parse::<usize>().unwrap());
                }
            }
            assert_eq!(length, Some(DATA.len()));
            let mut body = [0; DATA.len()];
            input.read_exact(&mut body).unwrap();
            assert_eq!(&body, DATA);
            let reply =
                json!({"id":"id","name":name,"content_type":"text/plain","size":DATA.len()})
                    .to_string();
            write!(
                input.get_mut(),
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{reply}",
                reply.len()
            )
            .unwrap();
        });
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(DATA).unwrap();
        let progress = Progress::default();
        let upload = FileUpload {
            path: file.path(),
            name,
            content_type: "text/plain",
            preview_id: None,
        };
        let result = api
            .upload_file("team", "room", upload, progress.clone())
            .unwrap();
        assert_eq!(result.name, name);
        assert_eq!(progress.sent(), DATA.len() as u64);
        server.join().unwrap();
    }

    #[test]
    fn an_export_is_written_a_page_at_a_time() {
        let channel = |id: &str| Channel {
            id: id.to_string(),
            name: id.to_string(),
            ..Channel::default()
        };
        let start = ExportStart {
            workspace: "w1".to_string(),
            exported_at_ms: 7,
            people: Vec::new(),
            channels: vec![channel("a"), channel("b")],
        };
        assert!(
            write_export(
                &start,
                "Test",
                |_, _| Ok(ExportPage {
                    messages: Vec::new(),
                    more: true
                }),
                &mut Vec::new()
            )
            .is_err()
        );
        // Channel a has messages 1 to 5, two to a page; b has none.
        let mut asked = Vec::new();
        let mut out = Vec::new();
        write_export(
            &start,
            "Dev \"Team\"",
            |channel_id, after| {
                asked.push((channel_id.to_string(), after));
                let ids: Vec<i64> = match channel_id {
                    "a" => (after + 1..=5).take(2).collect(),
                    _ => Vec::new(),
                };
                let more = ids.last().is_some_and(|last| *last < 5);
                let messages = ids
                    .into_iter()
                    .map(|id| {
                        serde_json::from_value(json!({
                            "id": id, "channel_id": channel_id, "author_id": "u1",
                            "author": "Ana", "body": format!("message {id}"), "sent_at_ms": id,
                        }))
                        .unwrap()
                    })
                    .collect();
                Ok(ExportPage { messages, more })
            },
            &mut out,
        )
        .unwrap();
        let export: Export = serde_json::from_slice(&out).unwrap();
        assert_eq!(export.name, "Dev \"Team\"");
        assert_eq!(export.workspace, "w1");
        assert_eq!(export.channels[0].channel.name, "a");
        let ids: Vec<i64> = export.channels[0].messages.iter().map(|m| m.id).collect();
        assert_eq!(ids, [1, 2, 3, 4, 5]);
        assert!(export.channels[1].messages.is_empty());
        let asked: Vec<(&str, i64)> = asked.iter().map(|(c, a)| (c.as_str(), *a)).collect();
        assert_eq!(asked, [("a", 0), ("a", 2), ("a", 4), ("b", 0)]);
    }
}
