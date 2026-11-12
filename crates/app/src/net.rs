//! The WebSocket connection to the yaklet server.
//!
//! gpui runs its own executor, so the socket lives on a dedicated thread with
//! a small tokio runtime and talks to the UI over channels.

use std::time::Duration;

use async_channel::{Receiver, Sender};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message as Frame;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use yaklet_protocol::{ClientMsg, ServerMsg};

use crate::devtools::Logger;

const RECONNECT_DELAY: Duration = Duration::from_secs(2);

pub enum NetEvent {
    Connected,
    Disconnected,
    Server(ServerMsg),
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
                loop {
                    let result = session(&url, &token, &outgoing_rx, &events_tx, &log).await;
                    if let Some(log) = &log {
                        match result {
                            Ok(()) => log.link("socket closed", true),
                            Err(error) => log.link(format!("socket dropped: {error}"), true),
                        }
                    }
                    // The UI is gone once nobody listens for events.
                    if events_tx.send(NetEvent::Disconnected).await.is_err() {
                        return;
                    }
                    tokio::time::sleep(RECONNECT_DELAY).await;
                }
            });
        })
        .expect("spawn network thread");

    Connection { outgoing, events }
}

/// Runs one connection until it fails or closes.
async fn session(
    url: &str,
    token: &str,
    outgoing: &Receiver<ClientMsg>,
    events: &Sender<NetEvent>,
    log: &Option<Logger>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut request = url.into_client_request()?;
    request
        .headers_mut()
        .insert("Authorization", format!("Bearer {token}").parse()?);
    let (socket, _) = tokio_tungstenite::connect_async(request).await?;
    let (mut write, mut read) = socket.split();
    if let Some(log) = log {
        log.link(format!("socket connected to {url}"), false);
    }
    events.send(NetEvent::Connected).await?;

    loop {
        tokio::select! {
            frame = read.next() => match frame {
                Some(Ok(Frame::Text(text))) => {
                    if let Some(log) = log {
                        log.received(&text);
                    }
                    if let Ok(msg) = serde_json::from_str(&text) {
                        events.send(NetEvent::Server(msg)).await?;
                    }
                }
                Some(Ok(Frame::Close(_))) | None => return Ok(()),
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(error.into()),
            },
            msg = outgoing.recv() => {
                let msg = msg?;
                if let Some(log) = log {
                    log.sent(&msg);
                }
                write.send(Frame::text(msg.to_json())).await?;
            }
        }
    }
}
