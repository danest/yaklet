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
//! | `GET /workspaces/{id}/members`            |                     | `Vec<`[`Member`]`>` |
//! | `GET /workspaces/{id}/invites`            |                     | `Vec<`[`Invite`]`>` |
//! | `POST /workspaces/{id}/invites`           | [`CreateInvite`]    | [`Invite`]       |
//! | `DELETE /workspaces/{id}/invites/{id}`    |                     | 204              |
//! | `POST /invites/{id}/accept`               |                     | [`Workspace`]    |
//! | `GET /workspaces/{id}/ws`                 | WebSocket upgrade   | chat protocol    |
//! | `POST /workspaces/{id}/channels`          | [`CreateChannel`]   | [`Channel`]      |
//! | `POST /workspaces/{id}/channels/{id}/members` | [`AddToChannel`] | [`Channel`]     |
//! | `POST /workspaces/{id}/dms`               | [`OpenDirect`]      | [`Channel`]      |
//! | `POST /workspaces/{id}/images?…`          | image bytes         | [`ImageInfo`]    |
//! | `GET /workspaces/{id}/images/{id}`        |                     | image bytes      |
//! | `POST /workspaces/{id}/files?…`           | file bytes          | [`FileInfo`]     |
//! | `GET /workspaces/{id}/files/{id}`         |                     | file bytes, as a download |
//! | `POST /workspaces/{id}/profile`           | [`UpdateProfile`]   | [`Person`]       |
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
    /// `false` when no email sender is configured, in which case sign-in
    /// codes are written to the server log instead.
    pub sends_email: bool,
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
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Me {
    pub user: User,
    pub workspaces: Vec<Workspace>,
    /// Invitations waiting for this user to accept.
    pub invites: Vec<Invite>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Can invite people. The person who created the workspace.
    Owner,
    Member,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    /// The signed-in user's role in this workspace.
    pub role: Role,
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateInvite {
    pub email: String,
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
}

/// Creates a channel. The person creating it is its first member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateChannel {
    /// Tidied by [`crate::channel_name`] before it is saved.
    pub name: String,
    /// `true` for a channel only the people added to it can see.
    pub private: bool,
}

/// Adds someone to a private channel. Anyone already in it can do this.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddToChannel {
    pub user_id: String,
}

/// Opens the direct message with someone, starting it if needed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenDirect {
    pub user_id: String,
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
