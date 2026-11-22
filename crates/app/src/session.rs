//! Remembers who is signed in between launches.
//!
//! A release build has one window and keeps its session in `session.json`.
//! A development build can have a window per person (⌘N) and keeps every
//! window's session in `dev-sessions.json`, so the same people come back after
//! each rebuild. Either file is readable only by the current user. Tokens are
//! not in the system keychain yet.

use std::path::PathBuf;

use gpui::{App, Global};
use serde::{Deserialize, Serialize};

use crate::devtools;

#[derive(Serialize, Deserialize)]
struct Saved {
    server: String,
    #[serde(default)]
    tokens: Vec<String>,
    /// How earlier versions stored their one session.
    #[serde(default, skip_serializing)]
    token: Option<String>,
}

/// The session of every open window, in the order the windows were opened.
pub struct Sessions {
    server: String,
    windows: Vec<(u64, Option<String>)>,
    next_window: u64,
}

impl Global for Sessions {}

impl Sessions {
    /// Starts tracking windows for `server` and returns the sessions saved
    /// last time, one per window to reopen.
    pub fn start(server: &str, cx: &mut App) -> Vec<String> {
        cx.set_global(Sessions {
            server: server.to_string(),
            windows: Vec::new(),
            next_window: 0,
        });
        let Some(saved) = path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
        else {
            return Vec::new();
        };
        if saved.server != server {
            return Vec::new();
        }
        let mut tokens = saved.tokens;
        tokens.extend(saved.token);
        tokens
    }

    /// Makes room for a new window and returns the key to its session.
    pub fn add_window(token: Option<String>, cx: &mut App) -> u64 {
        let sessions = cx.global_mut::<Sessions>();
        let key = sessions.next_window;
        sessions.next_window += 1;
        sessions.windows.push((key, token));
        key
    }

    /// Remembers the window's session, or that it signed out (`None`).
    pub fn set(key: u64, token: Option<String>, cx: &mut App) {
        let sessions = cx.global_mut::<Sessions>();
        if let Some(window) = sessions.windows.iter_mut().find(|(k, _)| *k == key) {
            window.1 = token;
        }
        sessions.save();
    }

    /// Whether any open window is still signed in.
    pub fn anyone_signed_in(cx: &App) -> bool {
        cx.global::<Sessions>()
            .windows
            .iter()
            .any(|(_, token)| token.is_some())
    }

    /// Forgets a window that was closed.
    pub fn remove_window(key: u64, cx: &mut App) {
        let sessions = cx.global_mut::<Sessions>();
        sessions.windows.retain(|(k, _)| *k != key);
        sessions.save();
    }

    fn save(&self) {
        let Some(path) = path() else { return };
        let saved = Saved {
            server: self.server.clone(),
            tokens: self
                .windows
                .iter()
                .filter_map(|(_, token)| token.clone())
                .collect(),
            token: None,
        };
        if saved.tokens.is_empty() {
            let _ = std::fs::remove_file(path.with_extension("partial"));
            let _ = std::fs::remove_file(path);
            return;
        }
        let Ok(json) = serde_json::to_vec(&saved) else {
            return;
        };
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = write_privately(&path, &json);
    }
}

/// Writes `bytes` to `path` readable only by this user from the start, and
/// all at once: a file beside it is written and then renamed over it, so a
/// crash midway never leaves half a file.
pub(crate) fn write_privately(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let partial = path.with_extension("partial");
    let written = write_then_rename(&partial, path, bytes);
    if written.is_err() {
        // It holds tokens: don't leave it lying about.
        let _ = std::fs::remove_file(&partial);
    }
    written
}

fn write_then_rename(
    partial: &std::path::Path,
    path: &std::path::Path,
    bytes: &[u8],
) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(partial)?;
    // An older file may have been made with looser permissions.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(partial, path)
}

fn path() -> Option<PathBuf> {
    let file = if devtools::ENABLED {
        "dev-sessions.json"
    } else {
        "session.json"
    };
    Some(dirs::config_dir()?.join("yaklet").join(file))
}
