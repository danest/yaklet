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
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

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

/// The adapters that let Claude Code and Codex speak the Agent Client
/// Protocol, from npm, run with npx unless they're installed. Their
/// versions are pinned, so an update reaches people with the app's.
const CLAUDE_ADAPTER: (&str, &str) = (
    "claude-agent-acp",
    "@agentclientprotocol/claude-agent-acp@0.109.1",
);
const CODEX_ADAPTER: (&str, &str) = ("codex-acp", "@agentclientprotocol/codex-acp@2.9.0");

/// How to start a kind of agent speaking the Agent Client Protocol: the
/// program, and what to give it. Or why it can't be.
pub fn command(runtime_id: &str) -> Result<(PathBuf, Vec<String>), String> {
    let Some(runtime) = runtime(runtime_id) else {
        return Err(format!("yaklet doesn’t know how to run {runtime_id}."));
    };
    if find(runtime.program).is_none() {
        return Err(format!(
            "{} isn’t installed on this computer. It’s at {}.",
            yaklet_protocol::runtime_name(runtime.id),
            runtime.install
        ));
    }
    let own = |program: &str, args: &[&str]| -> Result<(PathBuf, Vec<String>), String> {
        let path = find(program).ok_or_else(|| format!("{program} isn’t installed."))?;
        Ok((path, args.iter().map(|arg| arg.to_string()).collect()))
    };
    let adapter = |(program, package): (&str, &str)| match find(program) {
        Some(path) => Ok((path, Vec::new())),
        None => match find("npx") {
            Some(npx) => Ok((npx, vec!["-y".to_string(), package.to_string()])),
            None => Err(format!(
                "{} runs through Node.js, which isn’t installed: get it at nodejs.org.",
                yaklet_protocol::runtime_name(runtime.id)
            )),
        },
    };
    match runtime.id {
        "claude-code" => adapter(CLAUDE_ADAPTER),
        "codex" => adapter(CODEX_ADAPTER),
        "opencode" => own("opencode", &["acp"]),
        "gemini" => own("gemini", &["--acp"]),
        "goose" => own("goose", &["acp"]),
        other => Err(format!("yaklet doesn’t know how to run {other}.")),
    }
}

/// [`search_path`] as a `PATH`, for an agent to find what it runs.
pub fn path_variable() -> std::ffi::OsString {
    std::env::join_paths(search_path()).unwrap_or_default()
}

/// Where a new agent called `name` works unless told otherwise: a folder
/// of its own under `~/yaklet-agents`, in one for its workspace, so agents
/// of the same name in two workspaces don't share one.
pub fn default_folder(workspace: &str, name: &str) -> PathBuf {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let slug = slug
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() {
        "agent".to_string()
    } else {
        slug
    };
    dirs::home_dir()
        .unwrap_or_default()
        .join("yaklet-agents")
        .join(workspace)
        .join(slug)
}

/// `path` with the home folder as `~`, to show.
pub fn shown_path(path: &Path) -> String {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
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
    let mut command = Command::new(&shell);
    command
        .args(["-l", "-i", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // A group of its own, so whatever its startup files start can be
    // stopped with it.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().ok()?;
    let stdout = child.stdout.take()?;
    // Read as it's printed, so a lot of it can't stall the shell, and
    // only up to the mark, as something the startup files left running
    // may keep the pipe open long after.
    let (found, path) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("login-path".into())
        .spawn(move || {
            let lines = BufReader::new(stdout).lines().map_while(Result::ok);
            let _ = found.send(marked_path(lines, MARK));
        })
        .ok()?;
    // A shell that waits for something mustn't hold the app up.
    let answer = path.recv_timeout(SHELL_TIMEOUT).ok().flatten();
    match child.try_wait() {
        Ok(Some(_)) => {}
        _ => {
            #[cfg(unix)]
            let _ = Command::new("kill")
                .args(["-KILL", &format!("-{}", child.id())])
                .stderr(Stdio::null())
                .status();
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    answer
}

/// The text after `mark` on its line, in what a shell printed, which may
/// have whatever its startup files print before it.
fn marked_path(lines: impl Iterator<Item = String>, mark: &str) -> Option<String> {
    lines
        .filter_map(|line| line.strip_prefix(mark).map(str::to_string))
        .find(|path| !path.is_empty())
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
    /// The folder it works in. Agents from before folders have none, and
    /// work in [`default_folder`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// What's chosen for its settings (its model, mode, effort…), by each
    /// setting's id: one left out is its own default.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub chosen: crate::agent_host::Values,
    /// The settings it offered last, to choose from before it's next
    /// started.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offered: Vec<crate::acp::Setting>,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    agents: Vec<Hosted>,
}

fn saved_path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("yaklet").join("agents.json"))
}

/// What's saved, nothing if there's no file, or `None` if it can't be
/// read, so it isn't written over.
fn load() -> Option<Saved> {
    let path = saved_path()?;
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(Saved::default()),
        Err(_) => None,
    }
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
        .unwrap_or_default()
        .agents
        .into_iter()
        .filter(|hosted| hosted.server == server && hosted.workspace == workspace)
        .collect()
}

/// Remembers that this computer runs an agent.
pub fn remember(hosted: Hosted) {
    let Some(mut saved) = load() else { return };
    saved
        .agents
        .retain(|known| !(known.server == hosted.server && known.agent_id == hosted.agent_id));
    saved.agents.push(hosted);
    save(&saved);
}

/// Changes the folder an agent this computer runs works in.
pub fn set_folder(server: &str, agent_id: &str, folder: PathBuf) {
    change(server, agent_id, |hosted| hosted.folder = Some(folder));
}

/// Chooses one of the settings of an agent this computer runs, as its
/// model: `None` for its default.
pub fn choose(server: &str, agent_id: &str, setting: &str, value: Option<String>) {
    change(server, agent_id, |hosted| match value {
        Some(value) => {
            hosted.chosen.insert(setting.to_string(), value);
        }
        None => {
            hosted.chosen.remove(setting);
        }
    });
}

/// Keeps the settings an agent offers, to choose from later.
pub fn keep_offered(server: &str, agent_id: &str, offered: Vec<crate::acp::Setting>) {
    change(server, agent_id, |hosted| hosted.offered = offered);
}

/// Changes what's saved of an agent this computer runs.
fn change(server: &str, agent_id: &str, how: impl FnOnce(&mut Hosted)) {
    let Some(mut saved) = load() else { return };
    let Some(hosted) = saved
        .agents
        .iter_mut()
        .find(|known| known.server == server && known.agent_id == agent_id)
    else {
        return;
    };
    how(hosted);
    save(&saved);
}

impl Hosted {
    /// The folder it works in.
    pub fn folder_or_default(&self, name: &str) -> PathBuf {
        self.folder
            .clone()
            .unwrap_or_else(|| default_folder(&self.workspace, name))
    }
}

/// Forgets an agent this computer ran, as it's been removed.
pub fn forget(server: &str, agent_id: &str) {
    let Some(mut saved) = load() else { return };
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
/// don't both run it. Windows watch it, to take over one that's let go.
#[derive(Default, Clone, PartialEq)]
pub struct Claims(HashMap<String, EntityId>);

impl Global for Claims {}

/// Of `agent_ids`, those `by` runs from now on: all but any another window
/// runs already. Others it ran are let go. Changes the claims, which the
/// windows watch, only if they change.
pub fn claim(agent_ids: &[String], by: EntityId, cx: &mut App) -> Vec<String> {
    let now = cx.try_global::<Claims>().cloned().unwrap_or_default();
    let mut then = now.clone();
    then.0
        .retain(|agent, holder| *holder != by || agent_ids.contains(agent));
    for agent in agent_ids {
        then.0.entry(agent.clone()).or_insert(by);
    }
    let mine = agent_ids
        .iter()
        .filter(|agent| then.0.get(*agent) == Some(&by))
        .cloned()
        .collect();
    if then != now {
        cx.set_global(then);
    }
    mine
}

/// Lets go of every agent `by` ran, as its window closed.
pub fn release(by: EntityId, cx: &mut App) {
    let Some(now) = cx.try_global::<Claims>() else {
        return;
    };
    if now.0.values().any(|holder| *holder == by) {
        let mut then = now.clone();
        then.0.retain(|_, holder| *holder != by);
        cx.set_global(then);
    }
}

/// Whether a window on this computer runs `agent_id`.
pub fn runs_here(agent_id: &str, cx: &App) -> bool {
    cx.try_global::<Claims>()
        .is_some_and(|claims| claims.0.contains_key(agent_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> impl Iterator<Item = String> + '_ {
        text.lines().map(str::to_string)
    }

    #[test]
    fn the_path_is_found_after_whatever_the_shell_printed() {
        let output = "Welcome back!\n\n__YAKLET_PATH__/opt/homebrew/bin:/usr/bin\n";
        assert_eq!(
            marked_path(lines(output), "__YAKLET_PATH__").as_deref(),
            Some("/opt/homebrew/bin:/usr/bin")
        );
        assert_eq!(
            marked_path(lines("no path here\n"), "__YAKLET_PATH__"),
            None
        );
        assert_eq!(
            marked_path(lines("__YAKLET_PATH__\n"), "__YAKLET_PATH__"),
            None
        );
    }

    /// Something left running that holds on to the shell's output doesn't
    /// hold up finding the path, which stops reading at the mark.
    #[test]
    fn the_path_is_read_up_to_the_mark() {
        let endless = lines("__YAKLET_PATH__/bin\n")
            .chain(std::iter::repeat_with(|| panic!("read past the mark")));
        assert_eq!(
            marked_path(endless, "__YAKLET_PATH__").as_deref(),
            Some("/bin")
        );
    }

    #[test]
    fn folders_are_named_after_their_agents() {
        let home = dirs::home_dir().unwrap_or_default();
        assert_eq!(
            default_folder("dev-team", "Ana’s Claude!"),
            home.join("yaklet-agents/dev-team/ana-s-claude")
        );
        assert_eq!(
            default_folder("dev-team", "✨"),
            home.join("yaklet-agents/dev-team/agent")
        );
        assert_eq!(
            shown_path(&home.join("yaklet-agents/x")),
            "~/yaklet-agents/x"
        );
        assert_eq!(shown_path(Path::new("/tmp/x")), "/tmp/x");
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
