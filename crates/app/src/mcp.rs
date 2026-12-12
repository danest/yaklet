//! yaklet's tools for the agents this app runs, as an MCP server
//! (modelcontextprotocol.io): reading channels and threads, searching,
//! seeing who's here, getting attached files and sharing files.
//!
//! Every agent can start an MCP server as a program and talk to it over its
//! standard input and output, so that's how yaklet offers them: the agent
//! is told to run this app with `--mcp-bridge` (see [`bridge`]), which
//! passes what it says, line by line, to a socket the running app listens
//! on (see [`register`]). The socket is in the app's own folder, readable
//! only by you, and each conversation gets a token of its own, which says
//! whose conversation it is and so what its tools may see. The window that
//! runs the agent answers each call (see `agent_tools.rs`).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};
use yaklet_protocol::WebToolSet;

/// The MCP versions the app speaks, newest first.
const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// How long a bridge may take to say which conversation it's for.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// A bridge that stops reading must not hold the writer indefinitely.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a tool may take to answer: a file can be big.
const CALL_TIMEOUT: Duration = Duration::from_secs(120);

/// A tool an agent called, for the window that runs it to answer.
pub struct Call {
    /// Its conversation's token.
    pub token: String,
    pub tool: String,
    pub args: Value,
    /// Where the answer goes: its text, or what went wrong.
    pub answer: mpsc::Sender<Result<String, String>>,
}

struct Server {
    socket: PathBuf,
    /// Each conversation's token, and the window it's for.
    routes: Mutex<HashMap<String, Route>>,
}

/// Which web tools a window's conversations are offered, as its workspace
/// says: shared by every conversation the window runs.
#[derive(Default)]
pub struct WebFlags(AtomicU8);

impl WebFlags {
    const SEARCH: u8 = 1;
    const PAGES: u8 = 2;

    pub fn get(&self) -> WebToolSet {
        let bits = self.0.load(Ordering::Relaxed);
        WebToolSet {
            search: bits & Self::SEARCH != 0,
            pages: bits & Self::PAGES != 0,
        }
    }

    /// Sets them, saying whether they changed.
    pub fn set(&self, set: WebToolSet) -> bool {
        let bits =
            if set.search { Self::SEARCH } else { 0 } | if set.pages { Self::PAGES } else { 0 };
        self.0.swap(bits, Ordering::Relaxed) != bits
    }
}

/// Where a conversation's calls go, and what it's offered.
#[derive(Clone)]
struct Route {
    calls: async_channel::Sender<Call>,
    /// Which web tools its workspace lets agents use: its window says, as
    /// that changes, and the tools it's offered follow.
    web: Arc<WebFlags>,
    /// Its agent's bridges connected now, to tell when its tools change.
    bridges: Arc<Mutex<Vec<Arc<Bridge>>>>,
}

/// Keep writes in order, but allow revocation even when a peer stops reading.
struct Bridge {
    socket: UnixStream,
    writing: Mutex<()>,
}

impl Bridge {
    fn send(&self, bytes: &[u8]) {
        let Ok(_guard) = self.writing.lock() else {
            return;
        };
        if (&self.socket).write_all(bytes).is_err() {
            let _ = self.socket.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// Tells the agents of every conversation whose tools follow `web` that
/// their tools changed, as MCP's `notifications/tools/list_changed` does,
/// so they ask for them again: an agent already talking gets the web tools
/// as they're turned on, and loses them as they're turned off.
pub fn tools_changed(web: &Arc<WebFlags>) {
    let Some(Ok(server)) = SERVER.get() else {
        return;
    };
    let Ok(routes) = server.routes.lock() else {
        return;
    };
    let mut line =
        json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" }).to_string();
    line.push('\n');
    let mut targets = Vec::new();
    for route in routes.values().filter(|route| Arc::ptr_eq(&route.web, web)) {
        if let Ok(bridges) = route.bridges.lock() {
            targets.extend(bridges.iter().cloned());
        }
    }
    drop(routes);
    for bridge in targets {
        bridge.send(line.as_bytes());
    }
}

static SERVER: OnceLock<Result<Server, String>> = OnceLock::new();

/// A conversation's way in: a token for it, whose calls go to `calls`, and
/// how an agent starts the server, as ACP's `session/new` takes it. The web
/// tools are offered while `web` says so.
pub fn register(
    calls: async_channel::Sender<Call>,
    web: Arc<WebFlags>,
) -> Result<(String, Value), String> {
    let server = SERVER.get_or_init(start).as_ref().map_err(Clone::clone)?;
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let token = random_token()?;
    {
        let mut routes = server
            .routes
            .lock()
            .map_err(|_| "The tools stopped.".to_string())?;
        if routes.contains_key(&token) {
            return Err("Two conversations drew the same token.".to_string());
        }
        routes.insert(
            token.clone(),
            Route {
                calls,
                web,
                bridges: Arc::default(),
            },
        );
    }
    let entry = json!({
        "name": "yaklet",
        "command": program.to_string_lossy(),
        "args": ["--mcp-bridge"],
        "env": [
            { "name": "YAKLET_MCP_SOCKET", "value": server.socket.to_string_lossy() },
            { "name": "YAKLET_MCP_TOKEN", "value": token },
        ],
    });
    Ok((token, entry))
}

/// Ends a conversation's way in.
pub fn unregister(token: &str) {
    let route = SERVER
        .get()
        .and_then(|s| s.as_ref().ok())
        .and_then(|server| server.routes.lock().ok()?.remove(token));
    if let Some(route) = route
        && let Ok(mut bridges) = route.bridges.lock()
    {
        for bridge in bridges.drain(..) {
            let _ = bridge.socket.shutdown(std::net::Shutdown::Both);
        }
    }
}

fn start() -> Result<Server, String> {
    let folder = dirs::config_dir()
        .ok_or("There's no folder for yaklet’s settings.")?
        .join("yaklet");
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    // Those of apps that have quit: nothing answers on them.
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("tools-")
                && name.ends_with(".sock")
                && UnixStream::connect(&path).is_err()
            {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    let socket = folder.join(format!("tools-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))
            .map_err(|error| error.to_string())?;
    }
    std::thread::Builder::new()
        .name("agent-tools".into())
        .spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let _ = std::thread::Builder::new()
                    .name("agent-tools-call".into())
                    .spawn(move || serve(stream));
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(Server {
        socket,
        routes: Mutex::new(HashMap::new()),
    })
}

/// Talks MCP with one agent's bridge: its token first, then requests,
/// each answered on a thread of its own, so a ping or another call never
/// waits for a slow one.
fn serve(stream: UnixStream) {
    let Ok(writer) = stream.try_clone() else {
        return;
    };
    if writer.set_write_timeout(Some(WRITE_TIMEOUT)).is_err() {
        return;
    }
    let writer = Arc::new(Bridge {
        socket: writer,
        writing: Mutex::new(()),
    });
    let _ = stream.set_read_timeout(Some(HELLO_TIMEOUT));
    let mut lines = BufReader::new(stream);
    let mut hello = String::new();
    // Up to a line's worth: a token is short.
    if std::io::Read::take(&mut lines, 4096)
        .read_line(&mut hello)
        .is_err()
    {
        return;
    }
    let token = serde_json::from_str::<Value>(&hello)
        .ok()
        .and_then(|hello| hello["token"].as_str().map(str::to_string))
        .unwrap_or_default();
    // Register while checking the token. Otherwise unregister could miss
    // a connection that had authenticated but hadn't joined the list yet.
    let route = SERVER
        .get()
        .and_then(|server| server.as_ref().ok())
        .and_then(|server| {
            let routes = server.routes.lock().ok()?;
            let route = routes.get(&token)?;
            route.bridges.lock().ok()?.push(writer.clone());
            Some(route.clone())
        });
    let Some(route) = route else { return };
    let _ = lines.get_ref().set_read_timeout(None);
    for line in lines.lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let (writer, token, route) = (writer.clone(), token.clone(), route.clone());
        let _ = std::thread::Builder::new()
            .name("agent-tools-answer".into())
            .spawn(move || {
                if let Some(answer) = answer(&message, &token, &route) {
                    let mut line = answer.to_string();
                    line.push('\n');
                    writer.send(line.as_bytes());
                }
            });
    }
    // Gone: nothing more to tell it.
    if let Ok(mut bridges) = route.bridges.lock() {
        bridges.retain(|bridge| !Arc::ptr_eq(bridge, &writer));
    }
}

/// The answer to one MCP message, if it wants one: not a notification,
/// nor an answer to something asked of the agent.
fn answer(message: &Value, token: &str, route: &Route) -> Option<Value> {
    // Several at once: the app doesn't take them.
    if message.is_array() {
        return Some(json!({
            "jsonrpc": "2.0",
            "id": null,
            "error": { "code": -32600, "message": "yaklet takes one request at a time." },
        }));
    }
    let id = message.get("id").cloned().filter(|id| !id.is_null())?;
    let method = message.get("method")?.as_str().unwrap_or_default();
    let result = match method {
        "initialize" => json!({
            // The version asked for, if the app speaks it; else its newest.
            "protocolVersion": message["params"]["protocolVersion"]
                .as_str()
                .and_then(|asked| PROTOCOL_VERSIONS.iter().find(|known| **known == asked))
                .unwrap_or(&PROTOCOL_VERSIONS[0]),
            // Its tools change as web search is turned on or off.
            "capabilities": { "tools": { "listChanged": true } },
            "serverInfo": { "name": "yaklet", "version": env!("CARGO_PKG_VERSION") },
            "instructions": crate::agent_tools::instructions(route.web.get()),
        }),
        "ping" => json!({}),
        "tools/list" => {
            json!({ "tools": crate::agent_tools::tools(route.web.get()) })
        }
        "tools/call" => {
            let params = &message["params"];
            let (answer, answered) = mpsc::channel();
            let call = Call {
                token: token.to_string(),
                tool: params["name"].as_str().unwrap_or_default().to_string(),
                args: params["arguments"].clone(),
                answer,
            };
            let outcome = if route.calls.send_blocking(call).is_err() {
                Err("yaklet isn’t running this conversation any more.".to_string())
            } else {
                answered
                    .recv_timeout(CALL_TIMEOUT)
                    .unwrap_or_else(|_| Err("yaklet took too long to answer.".to_string()))
            };
            let (text, failed) = match outcome {
                Ok(text) => (text, false),
                Err(problem) => (problem, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": "yaklet has no such method." },
            }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// A token no one can guess, from the system's randomness, or none.
fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|error| format!("No randomness for a token: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Runs as the MCP server an agent started: passes its standard input to
/// the running app's socket, with the conversation's token first, and what
/// comes back to its standard output, till either side's done.
pub fn bridge() {
    let (Ok(socket), Ok(token)) = (
        std::env::var("YAKLET_MCP_SOCKET"),
        std::env::var("YAKLET_MCP_TOKEN"),
    ) else {
        eprintln!("yaklet --mcp-bridge is started by an agent yaklet runs.");
        std::process::exit(2);
    };
    let Ok(mut stream) = UnixStream::connect(&socket) else {
        eprintln!("yaklet isn't running.");
        std::process::exit(1);
    };
    if writeln!(stream, "{}", json!({ "token": token })).is_err() {
        std::process::exit(1);
    }
    let Ok(from_app) = stream.try_clone() else {
        std::process::exit(1);
    };
    std::thread::spawn(move || {
        let mut out = std::io::stdout().lock();
        for line in BufReader::new(from_app).lines().map_while(Result::ok) {
            if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
                break;
            }
        }
        // The app's gone: so is this.
        std::process::exit(0);
    });
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        if writeln!(stream, "{line}").is_err() {
            break;
        }
    }
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A conversation's calls reach its window, and the answers come back
    /// over the socket as an MCP server's would.
    #[test]
    fn calls_reach_the_window_and_answers_come_back() {
        let (calls, incoming) = async_channel::unbounded();
        let (token, entry) = register(calls, Arc::default()).unwrap();
        assert_eq!(entry["args"][0], "--mcp-bridge");
        // The window: answers one call.
        std::thread::spawn(move || {
            let call: Call = incoming.recv_blocking().unwrap();
            assert_eq!(call.tool, "list_people");
            let _ = call
                .answer
                .send(Ok(format!("asked with {}", call.args["x"])));
        });
        let socket = entry["env"][0]["value"].as_str().unwrap().to_string();
        let mut stream = UnixStream::connect(&socket).unwrap();
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        writeln!(stream, "{}", json!({ "token": token })).unwrap();
        writeln!(stream, r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-03-26"}}}}"#).unwrap();
        let hello: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert_eq!(hello["result"]["protocolVersion"], "2025-03-26");
        // A version it doesn't speak gets its newest.
        writeln!(stream, r#"{{"jsonrpc":"2.0","id":9,"method":"initialize","params":{{"protocolVersion":"1999-01-01"}}}}"#).unwrap();
        let newest: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert_eq!(newest["result"]["protocolVersion"], PROTOCOL_VERSIONS[0]);
        // An answer from the agent's side wants none back.
        writeln!(stream, r#"{{"jsonrpc":"2.0","id":5,"result":{{}}}}"#).unwrap();
        writeln!(
            stream,
            r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
        )
        .unwrap();
        writeln!(
            stream,
            r#"{{"jsonrpc":"2.0","id":"two","method":"tools/list"}}"#
        )
        .unwrap();
        let list: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert_eq!(list["id"], "two");
        assert!(list["result"]["tools"].as_array().unwrap().len() >= 5);
        writeln!(stream, r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"list_people","arguments":{{"x":7}}}}}}"#).unwrap();
        let called: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert_eq!(called["result"]["content"][0]["text"], "asked with 7");
        assert_eq!(called["result"]["isError"], false);
        unregister(&token);
    }

    /// The web tools are offered only while the workspace has web search
    /// on, and as soon as it's turned on, to a conversation already going.
    #[test]
    fn web_tools_are_offered_only_while_web_search_is_on() {
        let (calls, _incoming) = async_channel::unbounded();
        let web = Arc::new(WebFlags::default());
        let (token, entry) = register(calls, web.clone()).unwrap();
        let socket = entry["env"][0]["value"].as_str().unwrap().to_string();
        let mut stream = UnixStream::connect(&socket).unwrap();
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        writeln!(stream, "{}", json!({ "token": token })).unwrap();
        // The tools listed, and whether a notice that they changed came
        // first.
        let mut names = |id: u32| -> (Vec<String>, bool) {
            writeln!(
                stream,
                r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/list"}}"#
            )
            .unwrap();
            let mut told = false;
            loop {
                let line: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
                if line["method"] == "notifications/tools/list_changed" {
                    told = true;
                    continue;
                }
                let names = line["result"]["tools"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|tool| tool["name"].as_str().unwrap().to_string())
                    .collect();
                return (names, told);
            }
        };
        let (off, _) = names(1);
        assert!(
            !off.iter()
                .any(|name| name == "web_search" || name == "read_web_page")
        );
        assert!(web.set(WebToolSet::all(true)));
        tools_changed(&web);
        let (on, told) = names(2);
        assert!(told, "its agent was told its tools changed");
        assert!(on.iter().any(|name| name == "web_search"));
        assert!(on.iter().any(|name| name == "read_web_page"));
        unregister(&token);
    }

    #[test]
    fn ending_a_conversation_disconnects_all_its_bridges() {
        let (calls, _incoming) = async_channel::unbounded();
        let (token, entry) = register(calls, Arc::default()).unwrap();
        let connect = || {
            let mut stream =
                UnixStream::connect(entry["env"][0]["value"].as_str().unwrap()).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            writeln!(stream, "{}", json!({ "token": token })).unwrap();
            writeln!(
                stream,
                "{}",
                json!({"jsonrpc":"2.0","method":"ping","id":1})
            )
            .unwrap();
            let mut stream = BufReader::new(stream);
            let mut reply = String::new();
            stream.read_line(&mut reply).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&reply).unwrap()["id"], 1);
            stream
        };
        let bridges = [connect(), connect()];
        // A writer may be waiting for an agent to read a previous reply.
        // Revocation must still close both sockets without taking that lock.
        let server = SERVER.get().unwrap().as_ref().unwrap();
        let route = server.routes.lock().unwrap()[&token].clone();
        let writer = route.bridges.lock().unwrap()[0].clone();
        assert!(writer.socket.write_timeout().unwrap().is_some());
        let writing = writer.writing.lock().unwrap();
        let revoking = std::thread::spawn(move || unregister(&token));
        for mut bridge in bridges {
            assert_eq!(bridge.read_line(&mut String::new()).unwrap(), 0);
        }
        drop(writing);
        revoking.join().unwrap();
    }

    /// Someone without a conversation's token gets nothing.
    #[test]
    fn a_wrong_token_is_turned_away() {
        let (calls, _incoming) = async_channel::unbounded();
        let (token, entry) = register(calls, Arc::default()).unwrap();
        let socket = entry["env"][0]["value"].as_str().unwrap().to_string();
        let mut stream = UnixStream::connect(&socket).unwrap();
        writeln!(stream, r#"{{"token":"guess"}}"#).unwrap();
        writeln!(
            stream,
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/list"}}"#
        )
        .unwrap();
        let mut answer = String::new();
        let read = BufReader::new(stream).read_line(&mut answer).unwrap();
        assert_eq!(read, 0, "it answered: {answer}");
        unregister(&token);
    }
}
