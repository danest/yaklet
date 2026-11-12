//! Calls to the yaklet HTTP API. These block, so run them off the UI thread.

use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use yaklet_protocol::Channel;
use yaklet_protocol::api::{
    AddToChannel, ApiError, CreateChannel, CreateWorkspace, Me, OpenDirect, RequestCode,
    ServerInfo, Session, VerifyCode, Workspace,
};

/// An error message that is safe to show the person.
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone)]
pub struct Api {
    base: String,
    token: Option<String>,
}

impl Api {
    pub fn new(base: &str, token: Option<String>) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
            token,
        }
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

    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&impl Serialize>,
    ) -> Result<ureq::Response> {
        let mut request =
            ureq::request(method, &format!("{}{path}", self.base)).timeout(Duration::from_secs(15));
        if let Some(token) = &self.token {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        let result = match body {
            Some(body) => request.send_json(body),
            None => request.call(),
        };
        match result {
            Ok(response) => Ok(response),
            Err(ureq::Error::Status(_, response)) => Err(response
                .into_json::<ApiError>()
                .map(|body| body.error)
                .unwrap_or_else(|_| "Something went wrong. Try again.".to_string())),
            Err(_) => Err("Can’t reach the yaklet server. Check your connection.".to_string()),
        }
    }
}

fn json<T: DeserializeOwned>(response: ureq::Response) -> Result<T> {
    response
        .into_json()
        .map_err(|_| "The server sent something unexpected.".to_string())
}
