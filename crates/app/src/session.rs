//! Remembers the signed-in session between launches.
//!
//! The token is kept in a file only the current user can read. It is not in
//! the system keychain yet.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Saved {
    server: String,
    token: String,
}

fn path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("yaklet").join("session.json"))
}

/// The saved token for `server`, if there is one.
pub fn load(server: &str) -> Option<String> {
    let saved: Saved = serde_json::from_slice(&std::fs::read(path()?).ok()?).ok()?;
    (saved.server == server).then_some(saved.token)
}

pub fn save(server: &str, token: &str) {
    let Some(path) = path() else { return };
    let saved = Saved {
        server: server.to_string(),
        token: token.to_string(),
    };
    let Ok(json) = serde_json::to_vec(&saved) else {
        return;
    };
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if std::fs::write(&path, json).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
    }
}

pub fn clear() {
    if let Some(path) = path() {
        let _ = std::fs::remove_file(path);
    }
}
