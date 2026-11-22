//! Agents: AI assistants such as Claude Code or Codex that run on this
//! computer and take part in a workspace as members.
//!
//! The server knows each agent as one of the workspace's people, with an
//! owner (see `yaklet_protocol::Agent`). This computer knows which of them
//! it runs: `agents.json`, in the config folder, lists them by server and
//! workspace. While a window signed in as an agent's owner is connected, it
//! tells the server it runs the agent (`ClientMsg::Host`), and the agent
//! shows as online.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{App, EntityId, Global};
use serde::{Deserialize, Serialize};

/// A kind of agent this app can run.
pub struct Runtime {
    /// As in `yaklet_protocol::AGENT_RUNTIMES`, which also has its name.
    pub id: &'static str,
    /// What to call one by default, as "Claude".
    pub short: &'static str,
    /// The program that has to be installed for it to run, which is also
    /// what it's signed in with.
    pub program: &'static str,
    /// Where to get that program.
    pub install: &'static str,
}

pub const RUNTIMES: [Runtime; 5] = [
    Runtime {
        id: "claude-code",
        short: "Claude",
        program: "claude",
        install: "claude.com/claude-code",
    },
    Runtime {
        id: "codex",
        short: "Codex",
        program: "codex",
        install: "developers.openai.com/codex",
    },
    Runtime {
        id: "opencode",
        short: "OpenCode",
        program: "opencode",
        install: "opencode.ai",
    },
    Runtime {
        id: "gemini",
        short: "Gemini",
        program: "gemini",
        install: "github.com/google-gemini/gemini-cli",
    },
    Runtime {
        id: "goose",
        short: "Goose",
        program: "goose",
        install: "block.github.io/goose",
    },
];

pub fn runtime(id: &str) -> Option<&'static Runtime> {
    RUNTIMES.iter().find(|runtime| runtime.id == id)
}

/// Which kinds of agent are installed here, in the order of [`RUNTIMES`].
/// Slow the first time, as it asks the login shell where programs are.
pub fn installed() -> Vec<(&'static str, bool)> {
    RUNTIMES
        .iter()
        .map(|runtime| (runtime.id, find(runtime.program).is_some()))
        .collect()
}

/// Where `program` is installed, if it is: the first folder on
/// [`search_path`] with an executable file by that name.
pub fn find(program: &str) -> Option<PathBuf> {
    search_path().iter().find_map(|folder| {
        let path = folder.join(program);
        is_executable(&path).then_some(path)
    })
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        metadata.is_file()
    }
}

/// The folders programs are looked for in: the login shell's `PATH`, as a
/// terminal would have it, which an app opened from the Finder isn't given,
/// then this app's own, then where agents' installers usually put them.
pub fn search_path() -> &'static [PathBuf] {
    static FOLDERS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    FOLDERS.get_or_init(|| {
        let home = dirs::home_dir().unwrap_or_default();
        let mut folders: Vec<PathBuf> = Vec::new();
        let shell = login_shell_path().unwrap_or_default();
        let own = std::env::var("PATH").unwrap_or_default();
        for folder in std::env::split_paths(&shell).chain(std::env::split_paths(&own)) {
            if folder.is_absolute() && !folders.contains(&folder) {
                folders.push(folder);
            }
        }
        let usual = [
            home.join(".local/bin"),
            home.join(".opencode/bin"),
            home.join(".bun/bin"),
            home.join(".npm-global/bin"),
            home.join(".volta/bin"),
            home.join(".cargo/bin"),
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ];
        for folder in usual {
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
        folders
    })
}

/// How long the login shell may take to say what its `PATH` is.
const SHELL_TIMEOUT: Duration = Duration::from_secs(5);

/// The `PATH` an interactive login shell sets up, which reads the files
/// people set it in: the profile, and for zsh `.zshrc`.
fn login_shell_path() -> Option<String> {
    const MARK: &str = "__YAKLET_PATH__";
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|shell| shell.starts_with('/'))
        .unwrap_or_else(|| "/bin/zsh".to_string());
    // fish keeps PATH as a list, which "$PATH" would join with spaces.
    let script = if shell.ends_with("/fish") {
        format!("printf '\\n{MARK}%s\\n' (string join : $PATH)")
    } else {
        format!("printf '\\n{MARK}%s\\n' \"$PATH\"")
    };
    let mut child = Command::new(&shell)
        .args(["-l", "-i", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // A shell that waits for something mustn't hold the app up.
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < SHELL_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut output = String::new();
    child.stdout.take()?.read_to_string(&mut output).ok()?;
    marked_path(&output, MARK)
}

/// The text after `mark` on its line, in what a shell printed, which may
/// have whatever its startup files print before it.
fn marked_path(output: &str, mark: &str) -> Option<String> {
    output
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix(mark))
        .map(str::to_string)
        .filter(|path| !path.is_empty())
}

// --- What this computer runs ---

/// An agent this computer runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hosted {
    /// The server's address, as the app connects to it.
    pub server: String,
    pub workspace: String,
    pub agent_id: String,
    pub runtime: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    agents: Vec<Hosted>,
}

fn saved_path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("yaklet").join("agents.json"))
}

fn load() -> Saved {
    saved_path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save(saved: &Saved) {
    let Some(path) = saved_path() else { return };
    let Ok(json) = serde_json::to_vec_pretty(saved) else {
        return;
    };
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let _ = crate::session::write_privately(&path, &json);
}

/// The agents this computer runs in `workspace` on `server`.
pub fn hosted_in(server: &str, workspace: &str) -> Vec<Hosted> {
    load()
        .agents
        .into_iter()
        .filter(|hosted| hosted.server == server && hosted.workspace == workspace)
        .collect()
}

/// Remembers that this computer runs an agent.
pub fn remember(hosted: Hosted) {
    let mut saved = load();
    saved
        .agents
        .retain(|known| !(known.server == hosted.server && known.agent_id == hosted.agent_id));
    saved.agents.push(hosted);
    save(&saved);
}

/// Forgets an agent this computer ran, as it's been removed.
pub fn forget(server: &str, agent_id: &str) {
    let mut saved = load();
    let before = saved.agents.len();
    saved
        .agents
        .retain(|known| !(known.server == server && known.agent_id == agent_id));
    if saved.agents.len() != before {
        save(&saved);
    }
}

// --- Which window runs each ---

/// Which window runs each agent, so two windows signed in as its owner
/// don't both run it.
#[derive(Default)]
struct Claims(HashMap<String, EntityId>);

impl Global for Claims {}

/// Of `agent_ids`, those `by` runs from now on: all but any another window
/// runs already. Others it ran are let go.
pub fn claim(agent_ids: &[String], by: EntityId, cx: &mut App) -> Vec<String> {
    let claims = cx.default_global::<Claims>();
    claims
        .0
        .retain(|agent, holder| *holder != by || agent_ids.contains(agent));
    agent_ids
        .iter()
        .filter(|agent| *claims.0.entry((*agent).clone()).or_insert(by) == by)
        .cloned()
        .collect()
}

/// Lets go of every agent `by` ran, as its window closed.
pub fn release(by: EntityId, cx: &mut App) {
    if cx.has_global::<Claims>() {
        cx.global_mut::<Claims>()
            .0
            .retain(|_, holder| *holder != by);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_found_after_whatever_the_shell_printed() {
        let output = "Welcome back!\n\n__YAKLET_PATH__/opt/homebrew/bin:/usr/bin\n";
        assert_eq!(
            marked_path(output, "__YAKLET_PATH__").as_deref(),
            Some("/opt/homebrew/bin:/usr/bin")
        );
        assert_eq!(marked_path("no path here\n", "__YAKLET_PATH__"), None);
        assert_eq!(marked_path("__YAKLET_PATH__\n", "__YAKLET_PATH__"), None);
    }

    #[test]
    fn every_runtime_has_a_name() {
        for runtime in &RUNTIMES {
            assert_ne!(
                yaklet_protocol::runtime_name(runtime.id),
                runtime.id,
                "{} isn't in AGENT_RUNTIMES",
                runtime.id
            );
            assert!(yaklet_protocol::is_runtime_id(runtime.id));
        }
    }
}
