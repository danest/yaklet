//! Talking to an agent this app runs, in the Agent Client Protocol
//! (agentclientprotocol.com): JSON-RPC 2.0, one message to a line, over
//! the agent's standard input and output.
//!
//! The app is the client. It starts the agent, opens a session for each
//! conversation, sends each request as a prompt, and hears back as the
//! agent writes and works (`session/update`) and when it wants permission
//! to do something (`session/request_permission`). It offers the agent no
//! files or terminal of its own: an agent uses its own, in its folder.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use yaklet_protocol::StepStatus;

/// The version of the protocol the app speaks.
const PROTOCOL_VERSION: u64 = 1;
/// How much of what the agent prints on its standard error is kept, to
/// say why it stopped.
const STDERR_KEPT: usize = 2000;

/// What the agent says unasked.
pub enum Event {
    /// Something about one of its sessions: `session/update`.
    Update { session: String, update: Value },
    /// It asks permission to do something, and waits for
    /// [`Agent::answer`].
    Permission {
        id: Value,
        session: String,
        asking: Asking,
    },
    /// It stopped, saying this last on its standard error, if anything.
    Exited(String),
    /// Everything it said before this has been heard: answered when it is
    /// (see [`Agent::heard_all`]).
    Heard(Sender<()>),
}

/// What an agent asks permission for, and the answers it offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Asking {
    pub title: String,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub id: String,
    pub name: String,
    /// "allow_once", "allow_always", "reject_once" or "reject_always".
    pub kind: String,
}

impl Choice {
    pub fn allows(&self) -> bool {
        self.kind.starts_with("allow")
    }
}

/// An error the agent answered with, or that the app met talking to it.
#[derive(Clone, Debug)]
pub struct Failure {
    pub code: i64,
    pub message: String,
}

/// The code an agent answers with until it's signed in.
pub const AUTH_REQUIRED: i64 = -32000;
/// For a failure of the app's own, not the agent's.
const LOCAL: i64 = 0;

impl Failure {
    /// Whether it's the app's, such as the agent having stopped, rather
    /// than an error the agent answered with.
    pub fn is_local(&self) -> bool {
        self.code == LOCAL
    }

    pub fn local(message: impl Into<String>) -> Self {
        Failure {
            code: LOCAL,
            message: message.into(),
        }
    }
}

type Pending = Arc<Mutex<HashMap<u64, Sender<Result<Value, Failure>>>>>;

/// An agent running, and the way to talk to it.
pub struct Agent {
    child: Mutex<Child>,
    /// Lines for its standard input, which a thread of its own writes, so
    /// an agent that stops reading never holds up the app.
    stdin: mpsc::Sender<String>,
    pending: Pending,
    /// Set once it's stopped, before what it was asked is let go.
    stopped: Arc<AtomicBool>,
    /// Set once it's been killed.
    killed: AtomicBool,
    next_id: AtomicU64,
    pub events: Receiver<Event>,
    /// For [`Event::Heard`], which goes after whatever it's said.
    events_in: Arc<Mutex<Option<Sender<Event>>>>,
}

impl Agent {
    /// Starts `program` with `args` in `folder`, finding what it runs on
    /// `path`. Doesn't wait for it: [`Agent::initialize`] does.
    pub fn start(
        program: &Path,
        args: &[String],
        folder: &Path,
        path: &OsStr,
        env: &[(String, String)],
    ) -> Result<Agent, String> {
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(folder)
            .env("PATH", path)
            // Never what changes how it or its tools run, whatever the
            // server says.
            .envs(
                env.iter()
                    .filter(|(name, value)| {
                        yaklet_protocol::api::is_secret_name(name) && !value.contains('\0')
                    })
                    .map(|(name, value)| (name, value)),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Its own process group, so stopping it stops what it started.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            return Err("it has no standard input and output".to_string());
        };
        let (to_stdin, lines_out) = mpsc::channel::<String>();
        std::thread::Builder::new()
            .name("agent-stdin".into())
            .spawn(move || {
                let mut stdin = stdin;
                for line in lines_out {
                    if stdin
                        .write_all(line.as_bytes())
                        .and_then(|()| stdin.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(|error| error.to_string())?;
        let stdin = to_stdin;
        let pending: Pending = Arc::default();
        let (events_tx, events) = async_channel::unbounded();
        let events_in = Arc::new(Mutex::new(Some(events_tx.clone())));
        let last_event = events_in.clone();

        let said = Arc::new(Mutex::new(String::new()));
        let kept = said.clone();
        let (heard_all, all_heard) = std::sync::mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("agent-stderr".into())
            .spawn(move || {
                keep_tail(stderr, &kept);
                let _ = heard_all.send(());
            })
            .map_err(|error| error.to_string())?;

        let stopped = Arc::new(AtomicBool::new(false));
        let (writer, waiting, ended) = (stdin.clone(), pending.clone(), stopped.clone());
        std::thread::Builder::new()
            .name("agent-stdout".into())
            .spawn(move || {
                let mut stdout = BufReader::new(stdout);
                let mut line = Vec::new();
                loop {
                    line.clear();
                    // A line that isn't UTF-8 is skipped, not the end.
                    match stdout.read_until(b'\n', &mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let Ok(message) = serde_json::from_slice::<Value>(&line) else {
                        continue;
                    };
                    read(message, &writer, &waiting, &events_tx);
                }
                // Gone: whatever it was asked won't be answered.
                ended.store(true, Ordering::SeqCst);
                for (_, answer) in waiting.lock().expect("pending").drain() {
                    let _ = answer.try_send(Err(Failure::local("The agent stopped.")));
                }
                // Its last words, unless something it started holds on to
                // its standard error.
                let _ = all_heard.recv_timeout(Duration::from_millis(500));
                let said = said.lock().map(|said| said.clone()).unwrap_or_default();
                // The host stops listening at Exited. Don't queue a Heard
                // behind it, where no one could acknowledge it.
                last_event.lock().expect("events").take();
                let _ = events_tx.try_send(Event::Exited(last_line(&said)));
            })
            .map_err(|error| error.to_string())?;

        Ok(Agent {
            child: Mutex::new(child),
            stdin,
            pending,
            stopped,
            killed: AtomicBool::new(false),
            next_id: AtomicU64::new(0),
            events,
            events_in,
        })
    }

    /// Answers once everything the agent has said so far has been heard:
    /// its answers come one way, what it writes another, so what it wrote
    /// before saying it's done is heard before that's acted on.
    pub fn heard_all(&self) -> Receiver<()> {
        let (heard, all) = async_channel::bounded(1);
        if let Some(events) = self.events_in.lock().expect("events").as_ref() {
            let _ = events.try_send(Event::Heard(heard));
        }
        all
    }

    /// Asks the agent `method`, waiting for its answer.
    pub async fn request(&self, method: &str, params: Value) -> Result<Value, Failure> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = async_channel::bounded(1);
        self.pending.lock().expect("pending").insert(id, answer);
        // Stopped already, it'll never answer.
        if self.stopped.load(Ordering::SeqCst) {
            self.pending.lock().expect("pending").remove(&id);
            return Err(Failure::local("The agent stopped."));
        }
        let sent = write(
            &self.stdin,
            &json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
        );
        if sent.is_err() {
            self.pending.lock().expect("pending").remove(&id);
            return Err(Failure::local("The agent stopped."));
        }
        answered
            .recv()
            .await
            .unwrap_or_else(|_| Err(Failure::local("The agent stopped.")))
    }

    fn notify(&self, method: &str, params: Value) {
        let _ = write(
            &self.stdin,
            &json!({ "jsonrpc": "2.0", "method": method, "params": params }),
        );
    }

    /// Answers a [`Event::Permission`]: with one of its choices, or with
    /// `None` that the turn it was asked in was stopped.
    pub fn answer(&self, id: Value, choice: Option<&str>) {
        let outcome = match choice {
            Some(choice) => json!({ "outcome": "selected", "optionId": choice }),
            None => json!({ "outcome": "cancelled" }),
        };
        let _ = write(
            &self.stdin,
            &json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": outcome } }),
        );
    }

    /// Says hello, as the protocol starts.
    pub async fn initialize(&self) -> Result<Value, Failure> {
        self.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "clientCapabilities": {
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false,
                },
                "clientInfo": { "name": "yaklet", "version": env!("CARGO_PKG_VERSION") },
            }),
        )
        .await
    }

    /// Opens a session working in `folder`, with these MCP servers: its
    /// id, and the settings it has (its model, mode and so on), if it says.
    pub async fn new_session(
        &self,
        folder: &Path,
        mcp: Vec<Value>,
    ) -> Result<(String, Option<Settings>), Failure> {
        let answer = self
            .request(
                "session/new",
                json!({ "cwd": folder.to_string_lossy(), "mcpServers": mcp }),
            )
            .await?;
        let session = answer["sessionId"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| Failure::local("The agent didn’t start a session."))?;
        Ok((session, read_settings(&answer)))
    }

    /// Sets one of a session's settings to `value`, one it offers: the
    /// settings as they are now, if it says.
    pub async fn set_setting(
        &self,
        session: &str,
        setting: &Setting,
        value: &str,
    ) -> Result<Option<Settings>, Failure> {
        if setting.legacy {
            self.request(
                "session/set_model",
                json!({ "sessionId": session, "modelId": value }),
            )
            .await?;
            return Ok(None);
        }
        let answer = self
            .request(
                "session/set_config_option",
                json!({ "sessionId": session, "configId": setting.id, "value": value }),
            )
            .await?;
        Ok(read_settings(&answer))
    }

    /// Sends `text` to a session, waiting till the agent's done with it.
    /// Answers why it stopped: "end_turn", "cancelled", "refusal" and so on.
    pub async fn prompt(&self, session: &str, text: &str) -> Result<String, Failure> {
        let answer = self
            .request(
                "session/prompt",
                json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] }),
            )
            .await?;
        Ok(answer["stopReason"]
            .as_str()
            .unwrap_or("end_turn")
            .to_string())
    }

    /// Whether it's stopped, as its output has ended.
    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Asks it to stop what it's doing in a session.
    pub fn cancel(&self, session: &str) {
        self.notify("session/cancel", json!({ "sessionId": session }));
    }

    /// Closes a session it's done with, not waiting to hear it has: only
    /// for an agent that said, as it started, that it can.
    pub fn close(&self, session: &str) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let _ = write(
            &self.stdin,
            &json!({ "jsonrpc": "2.0", "id": id, "method": "session/close",
                     "params": { "sessionId": session } }),
        );
    }
}

impl Agent {
    /// Stops it, and whatever it started, now: what it was asked fails.
    pub fn kill(&self) {
        // Once: after that its group's id could be someone else's.
        if self.killed.swap(true, Ordering::SeqCst) {
            return;
        }
        let Ok(mut child) = self.child.lock() else {
            return;
        };
        #[cfg(unix)]
        {
            // The whole group: an agent started through npx runs in a child.
            let _ = Command::new("kill")
                .args(["-TERM", &format!("-{}", child.id())])
                .stderr(Stdio::null())
                .status();
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Handles one message from the agent: an answer, a request or news.
fn read(message: Value, writer: &mpsc::Sender<String>, pending: &Pending, events: &Sender<Event>) {
    let method = message["method"].as_str();
    let id = message.get("id").cloned().filter(|id| !id.is_null());
    match (method, id) {
        // An answer to something asked.
        (None, Some(id)) => {
            let Some(answer) = id
                .as_u64()
                .and_then(|id| pending.lock().expect("pending").remove(&id))
            else {
                return;
            };
            let result = match message.get("error") {
                Some(error) => Err(Failure {
                    code: error["code"].as_i64().unwrap_or(LOCAL),
                    message: error["message"]
                        .as_str()
                        .unwrap_or("The agent ran into a problem.")
                        .to_string(),
                }),
                None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
            };
            let _ = answer.try_send(result);
        }
        (Some("session/request_permission"), Some(id)) => {
            let params = &message["params"];
            let asking = asking(params);
            let session = params["sessionId"].as_str().unwrap_or_default().to_string();
            if events
                .try_send(Event::Permission {
                    id: id.clone(),
                    session,
                    asking,
                })
                .is_err()
            {
                let _ = write(
                    writer,
                    &json!({ "jsonrpc": "2.0", "id": id,
                             "result": { "outcome": { "outcome": "cancelled" } } }),
                );
            }
        }
        // Files and terminals weren't offered, so nothing else is answered.
        (Some(_), Some(id)) => {
            let _ = write(
                writer,
                &json!({ "jsonrpc": "2.0", "id": id,
                         "error": { "code": -32601, "message": "Not offered by yaklet." } }),
            );
        }
        (Some("session/update"), None) => {
            let params = &message["params"];
            let _ = events.try_send(Event::Update {
                session: params["sessionId"].as_str().unwrap_or_default().to_string(),
                update: params["update"].clone(),
            });
        }
        _ => {}
    }
}

/// A permission request's question and choices.
fn asking(params: &Value) -> Asking {
    let tool = &params["toolCall"];
    let title = tool["title"]
        .as_str()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or("do something")
        .to_string();
    let choices = params["options"]
        .as_array()
        .map(|options| {
            options
                .iter()
                .filter_map(|option| {
                    Some(Choice {
                        id: option["optionId"].as_str()?.to_string(),
                        name: option["name"].as_str().unwrap_or("Allow").to_string(),
                        kind: option["kind"].as_str().unwrap_or_default().to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Asking { title, choices }
}

/// Queues `message` for the agent's standard input: an error once it's
/// stopped reading.
fn write(stdin: &mpsc::Sender<String>, message: &Value) -> Result<(), ()> {
    let mut line = message.to_string();
    line.push('\n');
    stdin.send(line).map_err(drop)
}

/// Reads all of `from`, keeping the last [`STDERR_KEPT`] bytes in `kept`.
fn keep_tail(mut from: impl Read, kept: &Mutex<String>) {
    let mut buffer = [0u8; 4096];
    while let Ok(read) = from.read(&mut buffer) {
        if read == 0 {
            break;
        }
        let Ok(mut kept) = kept.lock() else { break };
        kept.push_str(&String::from_utf8_lossy(&buffer[..read]));
        if kept.len() > STDERR_KEPT * 2 {
            let mut cut = kept.len() - STDERR_KEPT;
            while !kept.is_char_boundary(cut) {
                cut += 1;
            }
            kept.drain(..cut);
        }
    }
}

/// The last line with something on it.
fn last_line(text: &str) -> String {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// Most values listed for one of an agent's settings: OpenCode lists every
/// provider's models.
const MAX_SETTING_VALUES: usize = 2000;

/// One of the values a choice offers, as one model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingValue {
    /// What the agent calls it, to choose it.
    pub value: String,
    /// What to show.
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The group it's listed in, as a provider, if any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

/// A setting an agent's sessions have, as its model, its mode
/// or how hard it thinks: one of ACP's session config options that's a
/// `select`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setting {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// What it's for, as ACP says: "model", "mode", "thought_level",
    /// "model_config", or none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    #[serde(default)]
    pub current: String,
    #[serde(default)]
    pub values: Vec<SettingValue>,
    /// Set with the older `session/set_model`, by an agent from before
    /// config options.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legacy: bool,
}

impl Setting {
    pub fn offers(&self, value: &str) -> bool {
        self.values.iter().any(|offered| offered.value == value)
    }

    pub fn name_of(&self, value: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|offered| offered.value == value)
            .map(|offered| offered.name.as_str())
    }

    pub fn is_model(&self) -> bool {
        self.category == "model"
    }
}

/// The choices a session has, in the order the agent gives them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings(pub Vec<Setting>);

impl Settings {
    /// These, with the model of `before` if it was set the older way and
    /// these say nothing of it: an agent from before config options says
    /// its models only as a session starts.
    pub fn keeping_older_model(mut self, before: Option<&Settings>) -> Settings {
        if !self.0.iter().any(Setting::is_model)
            && let Some(older) = before
                .into_iter()
                .flat_map(|before| before.0.iter())
                .find(|setting| setting.is_model() && setting.legacy)
        {
            self.0.insert(0, older.clone());
        }
        self
    }

    /// The same, but saying nothing of what each is set to: what's offered.
    pub fn offered(&self) -> Vec<Setting> {
        self.0
            .iter()
            .map(|setting| Setting {
                current: String::new(),
                ..setting.clone()
            })
            .collect()
    }

    /// The one that chooses its model.
    #[cfg(test)]
    pub fn model(&self) -> Option<&Setting> {
        self.0.iter().find(|choice| choice.is_model())
    }

    #[cfg(test)]
    pub fn get(&self, id: &str) -> Option<&Setting> {
        self.0.iter().find(|choice| choice.id == id)
    }

    /// What each is set to, by its id.
    pub fn current(&self) -> BTreeMap<String, String> {
        self.0
            .iter()
            .map(|choice| (choice.id.clone(), choice.current.clone()))
            .collect()
    }
}

/// The choices a session's setup (or a change to it) says it has: its
/// config options that are a `select`, and, from an agent before config
/// options, its `models`. `None` if it says none.
pub fn read_settings(answer: &Value) -> Option<Settings> {
    let mut choices: Vec<Setting> = Vec::new();
    for option in answer["configOptions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|option| option["type"] == "select")
    {
        let Some(id) = option["id"].as_str() else {
            continue;
        };
        let mut values: Vec<SettingValue> = Vec::new();
        let mut add = |offered: &Value, group: &str| {
            if let Some(value) = offered["value"].as_str() {
                values.push(SettingValue {
                    value: value.to_string(),
                    name: offered["name"].as_str().unwrap_or(value).to_string(),
                    description: offered["description"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    group: group.to_string(),
                });
            }
        };
        for item in option["options"].as_array().into_iter().flatten() {
            match item["options"].as_array() {
                // A group of them.
                Some(grouped) => {
                    let group = item["name"].as_str().unwrap_or_default();
                    grouped.iter().for_each(|offered| add(offered, group));
                }
                None => add(item, ""),
            }
        }
        values.truncate(MAX_SETTING_VALUES);
        choices.push(Setting {
            id: id.to_string(),
            name: option["name"].as_str().unwrap_or(id).to_string(),
            description: option["description"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            category: option["category"].as_str().unwrap_or_default().to_string(),
            current: option["currentValue"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            values,
            legacy: false,
        });
    }
    // A chooser called "model" with no category is the model's.
    if !choices.iter().any(Setting::is_model)
        && let Some(named) = choices
            .iter_mut()
            .find(|choice| choice.id == "model" && choice.category.is_empty())
    {
        named.category = "model".to_string();
    }
    if !choices.iter().any(Setting::is_model)
        && let Some(older) = older_models(answer)
    {
        choices.insert(0, older);
    }
    (!choices.is_empty()).then_some(Settings(choices))
}

/// The models of an agent from before config options, as a choice.
fn older_models(answer: &Value) -> Option<Setting> {
    let models = &answer["models"];
    let mut values: Vec<SettingValue> = models["availableModels"]
        .as_array()?
        .iter()
        .filter_map(|model| {
            let value = model["modelId"].as_str()?;
            Some(SettingValue {
                value: value.to_string(),
                name: model["name"].as_str().unwrap_or(value).to_string(),
                description: model["description"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                group: String::new(),
            })
        })
        .collect();
    values.truncate(MAX_SETTING_VALUES);
    Some(Setting {
        id: "model".to_string(),
        name: "Model".to_string(),
        description: String::new(),
        category: "model".to_string(),
        current: models["currentModelId"].as_str()?.to_string(),
        values,
        legacy: true,
    })
}

/// What a `session/update` says, as far as the app shows it.
#[derive(Debug, PartialEq)]
pub enum Update {
    /// More of its answer.
    Text(String),
    /// A tool it called, new or changed: what's known of it.
    Tool {
        id: String,
        title: Option<String>,
        status: Option<StepStatus>,
    },
    /// Anything else, such as its thinking, its plan or its usage.
    Other,
}

pub fn read_update(update: &Value) -> Update {
    match update["sessionUpdate"].as_str() {
        Some("agent_message_chunk") if update["content"]["type"] == "text" => Update::Text(
            update["content"]["text"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
        ),
        Some("tool_call" | "tool_call_update") => {
            let Some(id) = update["toolCallId"].as_str() else {
                return Update::Other;
            };
            let status = match update["status"].as_str() {
                Some("pending" | "in_progress") => Some(StepStatus::Running),
                Some("completed") => Some(StepStatus::Done),
                Some("failed") => Some(StepStatus::Failed),
                _ => None,
            };
            Update::Tool {
                id: id.to_string(),
                title: step_title(update),
                status,
            }
        }
        _ => Update::Other,
    }
}

/// What to call a tool call: its title, and when that's only the tool's
/// name, as "write", the file it's about too, or the tools it ran, as
/// OpenCode's "execute" runs code calling them.
fn step_title(update: &Value) -> Option<String> {
    let title = update["title"]
        .as_str()
        .map(str::trim)
        .filter(|title| !title.is_empty())?;
    let ran = tools_run(update);
    if !title.contains(' ') && !ran.is_empty() {
        return Some(ran.join(", "));
    }
    // OpenCode looks for the right tool by running code that searches.
    let code = update["rawInput"]["code"].as_str().unwrap_or_default();
    if title == "execute" && code.contains("search(") {
        return Some("Looking for a tool".to_string());
    }
    let file = update["locations"][0]["path"]
        .as_str()
        .and_then(|path| Path::new(path).file_name())
        .map(|name| name.to_string_lossy().to_string());
    Some(match file {
        Some(file) if !title.contains(' ') && !title.contains(&file) => format!("{title} {file}"),
        _ => title.to_string(),
    })
}

/// The tools a tool call ran, as "yaklet: read channel", from the code it
/// ran (`tools.yaklet.read_channel(…)`).
fn tools_run(update: &Value) -> Vec<String> {
    let code = update["rawInput"]["code"].as_str().unwrap_or_default();
    let mut ran: Vec<String> = Vec::new();
    for (at, _) in code.match_indices("tools.") {
        let rest = &code[at + "tools.".len()..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
            .collect();
        let Some((server, tool)) = name.split_once('.') else {
            continue;
        };
        let shown = format!("{server}: {}", tool.replace('_', " "));
        if !ran.contains(&shown) {
            ran.push(shown);
        }
    }
    ran
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_an_agent_offers_are_read() {
        let setup = json!({ "sessionId": "s1", "configOptions": [
            { "id": "mode", "name": "Mode", "category": "mode", "type": "select",
              "currentValue": "auto",
              "options": [{ "value": "auto", "name": "Auto" },
                          { "value": "plan", "name": "Plan", "description": "Plans first" }] },
            { "id": "model", "name": "Model", "category": "model", "type": "select",
              "currentValue": "sonnet",
              "options": [
                { "group": "anthropic", "name": "Anthropic", "options": [
                    { "value": "sonnet", "name": "Sonnet" },
                    { "value": "opus", "name": "Opus", "description": "Most capable" }] },
                { "group": "openai", "name": "OpenAI", "options": [
                    { "value": "gpt", "name": "GPT" }] } ] },
            { "id": "brave", "name": "Brave", "type": "boolean", "currentValue": false } ] });
        let choices = read_settings(&setup).unwrap();
        assert_eq!(
            choices
                .0
                .iter()
                .map(|choice| choice.id.as_str())
                .collect::<Vec<_>>(),
            ["mode", "model"],
            "in the agent's order, and only selects"
        );
        let model = choices.model().unwrap();
        assert_eq!(model.current, "sonnet");
        assert_eq!(
            model
                .values
                .iter()
                .map(|value| (value.value.as_str(), value.group.as_str()))
                .collect::<Vec<_>>(),
            [
                ("sonnet", "Anthropic"),
                ("opus", "Anthropic"),
                ("gpt", "OpenAI")
            ]
        );
        assert_eq!(model.name_of("opus"), Some("Opus"));
        assert!(!model.offers("haiku"));
        assert_eq!(
            choices.get("mode").unwrap().values[1].description,
            "Plans first"
        );
        assert_eq!(
            choices.current().get("mode").map(String::as_str),
            Some("auto")
        );
        // From before config options.
        let older = json!({ "sessionId": "s1", "models": { "currentModelId": "m1",
            "availableModels": [{ "modelId": "m1", "name": "Model One" }, { "modelId": "m2" }] } });
        let model = read_settings(&older).unwrap().model().cloned().unwrap();
        assert!(model.legacy);
        assert_eq!(model.name_of("m2"), Some("m2"));
        // A chooser called "model", without a category, is the model's.
        let plain = json!({ "configOptions": [{ "id": "model", "type": "select",
            "currentValue": "a", "options": [{ "value": "a", "name": "A" }] }] });
        assert!(read_settings(&plain).unwrap().model().is_some());
        // One called "model" but for something else isn't the model's.
        let other = json!({ "configOptions": [{ "id": "model", "category": "_flavour",
            "type": "select", "currentValue": "a", "options": [{ "value": "a", "name": "A" }] }] });
        assert!(read_settings(&other).unwrap().model().is_none());
        // None said.
        assert_eq!(read_settings(&json!({ "sessionId": "s1" })), None);
    }

    #[test]
    fn an_older_model_is_kept_when_other_settings_change() {
        let setup = json!({ "configOptions": [{ "id": "mode", "category": "mode",
                "type": "select", "currentValue": "ask",
                "options": [{ "value": "ask", "name": "Ask" }, { "value": "code", "name": "Code" }] }],
            "models": { "currentModelId": "m2",
                "availableModels": [{ "modelId": "m1" }, { "modelId": "m2" }] } });
        let before = read_settings(&setup).unwrap();
        // Setting its mode answers with config options alone.
        let reply = json!({ "configOptions": [{ "id": "mode", "category": "mode",
            "type": "select", "currentValue": "code",
            "options": [{ "value": "ask", "name": "Ask" }, { "value": "code", "name": "Code" }] }] });
        let after = read_settings(&reply)
            .unwrap()
            .keeping_older_model(Some(&before));
        assert_eq!(
            after.model().map(|model| model.current.as_str()),
            Some("m2")
        );
        assert_eq!(
            after.current().get("mode").map(String::as_str),
            Some("code")
        );
        // What's offered says nothing of what each is set to.
        assert!(
            after
                .offered()
                .iter()
                .all(|setting| setting.current.is_empty())
        );
    }

    #[test]
    fn looking_for_a_tool_says_so() {
        let update = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1",
                             "title": "execute",
                             "rawInput": { "code": "return await search({ query: \"people\" });" } });
        assert!(matches!(read_update(&update),
            Update::Tool { title: Some(title), .. } if title == "Looking for a tool"));
    }

    #[test]
    fn the_tools_code_ran_name_its_step() {
        let update = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1",
                             "title": "execute", "status": "in_progress",
                             "rawInput": { "code": "const a = await tools.yaklet.list_channels(); return await tools.yaklet.read_channel({channel: 'general'}); tools.yaklet.list_channels()" } });
        assert_eq!(
            read_update(&update),
            Update::Tool {
                id: "t1".into(),
                title: Some("yaklet: list channels, yaklet: read channel".into()),
                status: Some(StepStatus::Running)
            }
        );
    }

    #[test]
    fn updates_are_read() {
        let text = json!({ "sessionUpdate": "agent_message_chunk",
                           "content": { "type": "text", "text": "hi" } });
        assert_eq!(read_update(&text), Update::Text("hi".into()));
        let tool = json!({ "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "write",
                           "status": "pending",
                           "locations": [{ "path": "/tmp/work/hello.txt" }] });
        assert_eq!(
            read_update(&tool),
            Update::Tool {
                id: "t1".into(),
                title: Some("write hello.txt".into()),
                status: Some(StepStatus::Running)
            }
        );
        let done = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1",
                           "status": "completed" });
        assert_eq!(
            read_update(&done),
            Update::Tool {
                id: "t1".into(),
                title: None,
                status: Some(StepStatus::Done)
            }
        );
        let titled = json!({ "sessionUpdate": "tool_call", "toolCallId": "t2",
                             "title": "Read src/main.rs",
                             "locations": [{ "path": "/x/src/main.rs" }] });
        assert!(matches!(read_update(&titled),
            Update::Tool { title: Some(title), .. } if title == "Read src/main.rs"));
        let thought = json!({ "sessionUpdate": "agent_thought_chunk",
                              "content": { "type": "text", "text": "hmm" } });
        assert_eq!(read_update(&thought), Update::Other);
    }

    #[test]
    fn permission_requests_are_read() {
        let params = json!({
            "sessionId": "s1",
            "toolCall": { "toolCallId": "t1", "title": "`npm test`" },
            "options": [
                { "optionId": "allow", "name": "Allow", "kind": "allow_once" },
                { "optionId": "no", "name": "Reject", "kind": "reject_once" },
                { "name": "no id" }
            ]
        });
        let asking = asking(&params);
        assert_eq!(asking.title, "`npm test`");
        assert_eq!(asking.choices.len(), 2);
        assert!(asking.choices[0].allows() && !asking.choices[1].allows());
    }

    #[test]
    fn the_last_thing_said_is_kept() {
        assert_eq!(last_line("one\ntwo\n\n  \n"), "two");
        assert_eq!(last_line(""), "");
    }

    /// A pretend agent: a shell script answering as one would.
    #[cfg(unix)]
    #[test]
    fn an_agent_is_asked_and_answers() {
        let script = r#"
            read init
            echo '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":1}}'
            read session
            echo '{"jsonrpc":"2.0","id":1,"result":{"sessionId":"s1"}}'
            read prompt
            echo '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"hello"}}}}'
            echo '{"jsonrpc":"2.0","id":2,"result":{"stopReason":"end_turn"}}'
            read close
            echo 'bye' >&2
        "#;
        let folder = std::env::temp_dir();
        let agent = Agent::start(
            Path::new("/bin/sh"),
            &["-c".to_string(), script.to_string()],
            &folder,
            OsStr::new("/usr/bin:/bin"),
            &[],
        )
        .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            agent.initialize().await.unwrap();
            let (session, settings) = agent.new_session(&folder, Vec::new()).await.unwrap();
            assert_eq!(session, "s1");
            assert_eq!(settings, None);
            let stop = agent.prompt(&session, "hi").await.unwrap();
            assert_eq!(stop, "end_turn");
            // Asked once it's said it's done: after what it wrote before.
            let all = agent.heard_all();
            let Ok(Event::Update { session, update }) = agent.events.recv().await else {
                panic!("no update");
            };
            assert_eq!(session, "s1");
            assert_eq!(read_update(&update), Update::Text("hello".into()));
            let Ok(Event::Heard(heard)) = agent.events.recv().await else {
                panic!("not heard after what it wrote");
            };
            heard.try_send(()).unwrap();
            all.recv().await.unwrap();
            agent.close("s1");
            let Ok(Event::Exited(said)) = agent.events.recv().await else {
                panic!("didn't hear it stop");
            };
            assert_eq!(said, "bye");
            // Asked after it stopped, it doesn't hang.
            assert_eq!(
                agent.heard_all().try_recv(),
                Err(async_channel::TryRecvError::Closed)
            );
            assert!(agent.prompt("s1", "again").await.is_err());
        });
    }
}
