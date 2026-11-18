//! The WebSocket connection to the yaklet server.
//!
//! gpui runs its own executor, so the socket lives on a dedicated thread with
//! a small tokio runtime and talks to the UI over channels.

use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message as Frame;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use yaklet_protocol::{ClientMsg, ServerMsg};

use crate::devtools::Logger;

/// The first wait before reconnecting, doubling each failed try up to the
/// longest, with a little randomness so every app doesn't retry at once.
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LONGEST_RETRY: Duration = Duration::from_secs(30);
/// A connection that lasted this long counts as having worked, so the next
/// drop retries quickly again.
const STEADY: Duration = Duration::from_secs(30);
/// How long connecting may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How often to ping, and how long to go without hearing anything before
/// the link counts as dead. After a laptop sleeps or changes network, the
/// old connection can look open while nothing gets through.
const PING_EVERY: Duration = Duration::from_secs(20);
const SILENCE_LIMIT: Duration = Duration::from_secs(45);

// Events pass through a channel one at a time, so a big one costs nothing.
#[allow(clippy::large_enum_variant)]
pub enum NetEvent {
    Connected,
    Disconnected,
    /// The server turned the session away (401): reconnecting won't help.
    SignedOut,
    /// The server says you aren't in the workspace (404): you were removed
    /// from it.
    Removed,
    Server(ServerMsg),
}

/// Why a connection ended.
enum Ended {
    Closed,
    Failed(Box<dyn std::error::Error>),
    SignedOut,
    Removed,
}

impl<E: std::error::Error + 'static> From<E> for Ended {
    fn from(error: E) -> Self {
        Ended::Failed(Box::new(error))
    }
}

pub struct Connection {
    pub outgoing: Sender<ClientMsg>,
    pub events: Receiver<NetEvent>,
}

/// Connects to `url` in the background, signing in with `token`, and
/// reconnects whenever the link drops. `log` hears about every message.
pub fn connect(url: String, token: String, log: Option<Logger>) -> Connection {
    let (outgoing, outgoing_rx) = async_channel::unbounded();
    let (events_tx, events) = async_channel::unbounded();

    std::thread::Builder::new()
        .name("yaklet-net".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("build tokio runtime");
            runtime.block_on(async move {
                let mut retry = FIRST_RETRY;
                loop {
                    let started = Instant::now();
                    let ended = session(&url, &token, &outgoing_rx, &events_tx, &log).await;
                    if let Some(log) = &log {
                        match &ended {
                            Ended::Closed => log.link("socket closed", true),
                            Ended::Failed(error) => {
                                log.link(format!("socket dropped: {error}"), true)
                            }
                            Ended::SignedOut => log.link("socket refused: signed out", true),
                            Ended::Removed => {
                                log.link("socket refused: not in the workspace", true)
                            }
                        }
                    }
                    match ended {
                        Ended::SignedOut => {
                            let _ = events_tx.send(NetEvent::SignedOut).await;
                            return;
                        }
                        Ended::Removed => {
                            let _ = events_tx.send(NetEvent::Removed).await;
                            return;
                        }
                        Ended::Closed | Ended::Failed(_) => {}
                    }
                    // The UI is gone once nobody listens for events.
                    if events_tx.send(NetEvent::Disconnected).await.is_err() {
                        return;
                    }
                    if started.elapsed() >= STEADY {
                        retry = FIRST_RETRY;
                    }
                    tokio::time::sleep(jittered(retry)).await;
                    retry = (retry * 2).min(LONGEST_RETRY);
                }
            });
        })
        .expect("spawn network thread");

    Connection { outgoing, events }
}

/// `wait`, give or take a fifth, from the clock's low bits.
fn jittered(wait: Duration) -> Duration {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    let spread = (nanos % 400) as f64 / 1000.0 - 0.2;
    wait.mul_f64(1.0 + spread)
}

/// Runs one connection until it fails or closes.
async fn session(
    url: &str,
    token: &str,
    outgoing: &Receiver<ClientMsg>,
    events: &Sender<NetEvent>,
    log: &Option<Logger>,
) -> Ended {
    let mut request = match url.into_client_request() {
        Ok(request) => request,
        Err(error) => return error.into(),
    };
    match format!("Bearer {token}").parse() {
        Ok(value) => {
            request.headers_mut().insert("Authorization", value);
        }
        Err(error) => return error.into(),
    }
    let socket = match tokio::time::timeout(
        CONNECT_TIMEOUT,
        tokio_tungstenite::connect_async(request),
    )
    .await
    {
        Ok(Ok((socket, _))) => socket,
        Ok(Err(tokio_tungstenite::tungstenite::Error::Http(response)))
            if response.status() == 401 =>
        {
            return Ended::SignedOut;
        }
        Ok(Err(tokio_tungstenite::tungstenite::Error::Http(response)))
            if response.status() == 404 =>
        {
            return Ended::Removed;
        }
        Ok(Err(error)) => return error.into(),
        Err(elapsed) => return elapsed.into(),
    };
    let (mut write, mut read) = socket.split();
    if let Some(log) = log {
        log.link(format!("socket connected to {url}"), false);
    }
    if let Err(error) = events.send(NetEvent::Connected).await {
        return error.into();
    }

    let mut heard = Instant::now();
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    loop {
        tokio::select! {
            frame = read.next() => {
                heard = Instant::now();
                match frame {
                    Some(Ok(Frame::Text(text))) => {
                        if let Some(log) = log {
                            log.received(&text);
                        }
                        if let Ok(msg) = serde_json::from_str(&text)
                            && let Err(error) = events.send(NetEvent::Server(msg)).await
                        {
                            return error.into();
                        }
                    }
                    Some(Ok(Frame::Close(_))) | None => return Ended::Closed,
                    Some(Ok(_)) => {}
                    Some(Err(error)) => return error.into(),
                }
            }
            msg = outgoing.recv() => {
                let msg = match msg {
                    Ok(msg) => msg,
                    Err(error) => return error.into(),
                };
                if let Some(log) = log {
                    log.sent(&msg);
                }
                if let Err(error) = write.send(Frame::text(msg.to_json())).await {
                    return error.into();
                }
            }
            _ = ping.tick() => {
                if heard.elapsed() > SILENCE_LIMIT {
                    return Ended::Failed("no answer from the server".into());
                }
                if let Err(error) = write.send(Frame::Ping(Default::default())).await {
                    return error.into();
                }
            }
        }
    }
}
