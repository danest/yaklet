//! Calls to the yaklet HTTP API. These block, so run them off the UI thread.

use std::time::{Duration, Instant};

use serde::Serialize;
use serde::de::DeserializeOwned;
use yaklet_protocol::Channel;
use yaklet_protocol::api::{
    AddToChannel, ApiError, CreateChannel, CreateWorkspace, DevSignIn, Me, OpenDirect,
    RequestCode, ServerInfo, Session, VerifyCode, Workspace,
};

use crate::devtools::Logger;

/// An error message that is safe to show the person.
pub type Result<T> = std::result::Result<T, String>;

/// The error when the server doesn't answer at all.
pub const UNREACHABLE: &str = "Can’t reach the yaklet server. Check your connection.";

#[derive(Clone)]
pub struct Api {
    base: String,
    token: Option<String>,
    /// Development builds: where each request is reported.
    log: Option<Logger>,
}

impl Api {
    pub fn new(base: &str, token: Option<String>, log: Option<Logger>) -> Self {
        Self {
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

    pub fn logout(&self) -> Result<()> {
        self.send("POST", "/auth/logout", None::<&()>).map(drop)
    }

    pub fn me(&self) -> Result<Me> {
        json(self.send("GET", "/me", None::<&()>)?)
    }

    pub fn create_workspace(&self, name: &str) -> Result<Workspace> {
        let body = CreateWorkspace {
            name: name.to_string(),
        };
        json(self.send("POST", "/workspaces", Some(&body))?)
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

    pub fn open_direct(&self, workspace: &str, user_id: &str) -> Result<Channel> {
        let body = OpenDirect {
            user_id: user_id.to_string(),
        };
        json(self.send("POST", &format!("/workspaces/{workspace}/dms"), Some(&body))?)
    }

    /// Makes a request and returns the response body.
    fn send(&self, method: &str, path: &str, body: Option<&impl Serialize>) -> Result<String> {
        let started = Instant::now();
        let body = body.and_then(|body| serde_json::to_value(body).ok());
        let mut request =
            ureq::request(method, &format!("{}{path}", self.base)).timeout(Duration::from_secs(15));
        if let Some(token) = &self.token {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        let result = match &body {
            Some(body) => request.send_json(body),
            None => request.call(),
        };

        let (status, text, outcome) = match result {
            Ok(response) => {
                let status = response.status();
                let text = response.into_string().unwrap_or_default();
                (Some(status), text.clone(), Ok(text))
            }
            Err(ureq::Error::Status(status, response)) => {
                let text = response.into_string().unwrap_or_default();
                let problem = serde_json::from_str::<ApiError>(&text)
                    .map(|body| body.error)
                    .unwrap_or_else(|_| "Something went wrong. Try again.".to_string());
                (Some(status), text, Err(problem))
            }
            Err(error) => (None, error.to_string(), Err(UNREACHABLE.to_string())),
        };
        if let Some(log) = &self.log {
            log.http(method, path, status, started.elapsed(), body.as_ref(), &text);
        }
        outcome
    }
}

fn json<T: DeserializeOwned>(body: String) -> Result<T> {
    serde_json::from_str(&body).map_err(|_| "The server sent something unexpected.".to_string())
}
