//! Tools for working on yaklet itself, in development builds only.
//!
//! Every HTTP request and socket message a window makes is printed to the
//! terminal, tagged with who the window is signed in as, and listed in the
//! window's network panel (⌥⌘I).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui::{
    AnyElement, Context, FontWeight, ListAlignment, ListState, SharedString, Window, div, list,
    prelude::*, px, relative, rgb,
};
use jiff::ZonedDateTime;
use serde_json::Value;
use yaklet_protocol::{ClientMsg, LabelChange, Person, ServerMsg};

use crate::ToggleNetwork;
use crate::theme::*;

/// Whether this build has the developer tools.
pub const ENABLED: bool = cfg!(debug_assertions);

/// The most entries a panel keeps. Past this, the oldest fifth is dropped.
const KEEP: usize = 2000;
const PANEL_HEIGHT: f32 = 260.;
const MONO: &str = "Menlo";

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// An HTTP request and its response.
    Http,
    /// A message this window sent over its socket.
    Sent,
    /// A message the server sent this window.
    Received,
    /// The socket connecting or dropping.
    Link,
}

impl Kind {
    fn glyph(self) -> &'static str {
        match self {
            Kind::Http => "→",
            Kind::Sent => "↑",
            Kind::Received => "↓",
            Kind::Link => "•",
        }
    }
}

pub struct Entry {
    at: ZonedDateTime,
    kind: Kind,
    summary: String,
    /// The HTTP status, or "failed" when there was no response.
    status: Option<String>,
    failed: bool,
    took: Option<Duration>,
    request: Option<String>,
    response: Option<String>,
}

/// Where the API client and the socket report what they do. Cheap to clone,
/// and safe to use from any thread.
#[derive(Clone)]
pub struct Logger {
    entries: Sender<Entry>,
    /// Who the window is signed in as, so the terminal can tell windows apart.
    who: Arc<Mutex<String>>,
    /// Everyone's names, from the hello and later changes, for messages
    /// that name people only by id.
    names: Arc<Mutex<HashMap<String, String>>>,
}

impl Logger {
    pub fn new() -> (Self, Receiver<Entry>) {
        let (entries, received) = async_channel::unbounded();
        let logger = Self {
            entries,
            who: Arc::new(Mutex::new("-".to_string())),
            names: Arc::default(),
        };
        (logger, received)
    }

    /// Someone's name, or their id if it isn't known.
    fn name(&self, user_id: &str) -> String {
        self.names
            .lock()
            .ok()
            .and_then(|names| names.get(user_id).cloned())
            .unwrap_or_else(|| user_id.to_string())
    }

    fn learn_names(&self, people: &[Person]) {
        if let Ok(mut names) = self.names.lock() {
            for person in people {
                names.insert(person.user_id.clone(), person.name.clone());
            }
        }
    }

    pub fn set_who(&self, who: &str) {
        if let Ok(mut current) = self.who.lock() {
            *current = if who.is_empty() { "-" } else { who }.to_string();
        }
    }

    pub fn http(
        &self,
        method: &str,
        path: &str,
        status: Option<u16>,
        took: Duration,
        request: Option<&Value>,
        response: &str,
    ) {
        let failed = status.is_none_or(|status| !(200..300).contains(&status));
        // Page requests can carry arbitrary headers, query parameters and
        // bodies. No set of field names can safely redact those.
        let page_fetch = path.contains("/pages/") && path.ends_with("/fetch");
        self.record(Entry {
            at: ZonedDateTime::now(),
            kind: Kind::Http,
            summary: format!("{method} {path}"),
            status: Some(status.map_or("failed".to_string(), |status| status.to_string())),
            failed,
            took: Some(took),
            request: request
                .filter(|_| !page_fetch)
                .map(|body| pretty(body.clone())),
            response: (!page_fetch && !response.is_empty()).then(|| {
                match serde_json::from_str(response) {
                    Ok(body) => pretty(body),
                    // An incomplete JSON response can still contain credentials.
                    Err(_) if response.trim_start().starts_with(['{', '[']) => {
                        "(invalid JSON)".into()
                    }
                    Err(_) => response.to_string(),
                }
            }),
        });
    }

    pub fn sent(&self, msg: &ClientMsg) {
        let summary = match msg {
            ClientMsg::Send {
                agent_id: Some(_),
                body,
                ..
            } => format!("send as an agent {}", quote(body)),
            ClientMsg::Progress {
                message_id, work, ..
            } => format!("agent's progress on message {message_id}: {:?}", work.state),
            ClientMsg::Send {
                body,
                image_ids,
                parent_id: Some(parent_id),
                ..
            } => format!(
                "reply to message {parent_id}: {}{}",
                quote(body),
                images(image_ids.len())
            ),
            ClientMsg::Send {
                body, image_ids, ..
            } => format!("send {}{}", quote(body), images(image_ids.len())),
            ClientMsg::LoadHistory {
                around: Some(id), ..
            } => format!("load history around message {id}"),
            ClientMsg::LoadHistory {
                after: Some(id), ..
            } => format!("load history after message {id}"),
            ClientMsg::LoadHistory {
                before: Some(id), ..
            } => format!("load history before message {id}"),
            ClientMsg::LoadHistory { .. } => "load history".to_string(),
            ClientMsg::Search {
                query,
                before: None,
                ..
            } => format!("search {}", quote(query)),
            ClientMsg::Search {
                query,
                before: Some(id),
                ..
            } => format!("search {} before message {id}", quote(query)),
            ClientMsg::React {
                emoji, on: true, ..
            } => format!("react {emoji}"),
            ClientMsg::React {
                emoji, on: false, ..
            } => format!("take back {emoji}"),
            ClientMsg::Read { message_id, .. } => format!("read up to message {message_id}"),
            ClientMsg::Edit {
                message_id, body, ..
            } => format!("edit message {message_id} to {}", quote(body)),
            ClientMsg::Delete { message_id, .. } => format!("delete message {message_id}"),
            ClientMsg::LoadThread { parent_id, .. } => {
                format!("load thread of message {parent_id}")
            }
            ClientMsg::Typing {
                parent_id: None, ..
            } => "typing".to_string(),
            ClientMsg::Typing {
                parent_id: Some(parent_id),
                ..
            } => format!("typing a reply to message {parent_id}"),
            ClientMsg::Pin {
                message_id,
                pinned: true,
                ..
            } => format!("pin message {message_id}"),
            ClientMsg::Pin { message_id, .. } => format!("unpin message {message_id}"),
            ClientMsg::LoadPins { .. } => "load pins".to_string(),
            ClientMsg::Save {
                message_id,
                saved: true,
                ..
            } => format!("save message {message_id}"),
            ClientMsg::Save { message_id, .. } => format!("unsave message {message_id}"),
            ClientMsg::LoadSaved => "load saved".to_string(),
            ClientMsg::Mute { muted: true, .. } => "mute".to_string(),
            ClientMsg::Mute { muted: false, .. } => "unmute".to_string(),
            ClientMsg::Close { closed: true, .. } => "close".to_string(),
            ClientMsg::Close { closed: false, .. } => "reopen".to_string(),
            ClientMsg::ChangeLabels { change, .. } => match change {
                LabelChange::Create { name, .. } => format!("new label “{name}”"),
                LabelChange::Rename { name, .. } => format!("rename label to “{name}”"),
                LabelChange::Delete { .. } => "delete label".to_string(),
                LabelChange::Move {
                    label_id: Some(_), ..
                } => "move to label".to_string(),
                LabelChange::Move { .. } => "remove from label".to_string(),
                LabelChange::Fold {
                    collapsed: true, ..
                } => "fold label".to_string(),
                LabelChange::Fold { .. } => "unfold label".to_string(),
            },
            ClientMsg::Pause { until_ms: Some(_) } => "pause notifications".to_string(),
            ClientMsg::Pause { until_ms: None } => "resume notifications".to_string(),
            ClientMsg::Host { agent_ids } => format!("run {} agent(s)", agent_ids.len()),
        };
        self.record(Entry {
            at: ZonedDateTime::now(),
            kind: Kind::Sent,
            summary,
            status: None,
            failed: false,
            took: None,
            request: serde_json::to_value(msg).ok().map(pretty),
            response: None,
        });
    }

    pub fn received(&self, text: &str) {
        let summary = match serde_json::from_str::<ServerMsg>(text) {
            Ok(ServerMsg::Hello {
                channels,
                people,
                unread,
                online,
                ..
            }) => {
                self.learn_names(&people);
                format!(
                    "hello · {} channels · {} people · {} unread · {} online",
                    channels.len(),
                    people.len(),
                    unread.len(),
                    online.len()
                )
            }
            Ok(ServerMsg::History {
                messages,
                more,
                newer,
                ..
            }) => format!(
                "history · {} messages{}{}",
                messages.len(),
                if more { " · more before" } else { "" },
                if newer { " · more after" } else { "" }
            ),
            Ok(ServerMsg::Presence { user_id, online }) => format!(
                "{} is {}",
                self.name(&user_id),
                if online { "online" } else { "offline" }
            ),
            Ok(ServerMsg::Typing {
                user_id,
                parent_id: None,
                ..
            }) => format!("{} is typing", self.name(&user_id)),
            Ok(ServerMsg::Typing {
                user_id,
                parent_id: Some(parent_id),
                ..
            }) => format!(
                "{} is typing a reply to message {parent_id}",
                self.name(&user_id)
            ),
            Ok(ServerMsg::Thread {
                parent, replies, ..
            }) => format!(
                "thread of message {} · {} replies",
                parent.id,
                replies.len()
            ),
            Ok(ServerMsg::Replies {
                message_id,
                replies,
                ..
            }) => format!(
                "message {message_id} has {} replies",
                replies.map_or(0, |replies| replies.count)
            ),
            Ok(ServerMsg::SearchResults { messages, more, .. }) => format!(
                "search results · {} messages{}",
                messages.len(),
                if more { " · more" } else { "" }
            ),
            Ok(ServerMsg::Message(message)) => format!(
                "{} from {} {}{}{}",
                if message.parent_id.is_some() {
                    "reply"
                } else {
                    "message"
                },
                message.author,
                quote(&message.body),
                images(message.images.len()) + &files(message.files.len()),
                match message.mentions.len() {
                    0 => String::new(),
                    1 => " · mentions 1".to_string(),
                    count => format!(" · mentions {count}"),
                }
            ),
            Ok(ServerMsg::ChannelGone { channel_id }) => format!("channel gone · {channel_id}"),
            Ok(ServerMsg::PageData { page_id, key, .. }) => {
                format!("page data · {page_id} · {key}")
            }
            Ok(ServerMsg::Channel(channel)) if channel.name.is_empty() => {
                "channel · direct message".to_string()
            }
            Ok(ServerMsg::Channel(channel)) => format!(
                "channel #{}{}",
                channel.name,
                if channel.archived { " · archived" } else { "" }
            ),
            Ok(ServerMsg::Joined { channel_id, joined }) => format!(
                "{} channel {channel_id}",
                if joined { "joined" } else { "left" }
            ),
            Ok(ServerMsg::Person(person)) => {
                self.learn_names(std::slice::from_ref(&person));
                let mut about = Vec::new();
                if !person.bio.is_empty() {
                    about.push("bio");
                }
                if person.picture.is_some() {
                    about.push("picture");
                }
                if !person.role.is_member() {
                    about.push(person.role.as_str());
                }
                if person.removed {
                    about.push("removed");
                }
                if about.is_empty() {
                    format!("person {}", person.name)
                } else {
                    format!("person {} · {}", person.name, about.join(", "))
                }
            }
            Ok(ServerMsg::Reactions { reactions, .. }) => {
                let shown: Vec<String> = reactions
                    .iter()
                    .map(|reaction| format!("{} {}", reaction.emoji, reaction.user_ids.len()))
                    .collect();
                format!("reactions · {}", shown.join(" "))
            }
            Ok(ServerMsg::Error { message, .. }) => format!("refused: {message}"),
            Ok(ServerMsg::Pinned {
                message_id,
                pinned_by: Some(by),
                ..
            }) => format!("{} pinned message {message_id}", self.name(&by)),
            Ok(ServerMsg::Pinned { message_id, .. }) => format!("message {message_id} unpinned"),
            Ok(ServerMsg::Pins { messages, .. }) => format!("pins · {} messages", messages.len()),
            Ok(ServerMsg::Saved {
                message_id, saved, ..
            }) => format!(
                "message {message_id} {}",
                if saved { "saved" } else { "unsaved" }
            ),
            Ok(ServerMsg::SavedMessages { messages }) => {
                format!("saved · {} messages", messages.len())
            }
            Ok(ServerMsg::Muted { channel_id, muted }) => format!(
                "{} channel {channel_id}",
                if muted { "muted" } else { "unmuted" }
            ),
            Ok(ServerMsg::Ai { features }) => format!(
                "AI: agents {}, voice {}",
                if features.agents { "on" } else { "off" },
                if features.voice { "on" } else { "off" }
            ),
            Ok(ServerMsg::WebTools { tools }) => match (tools.search, tools.pages) {
                (false, false) => "web search off".to_string(),
                (search, pages) => format!(
                    "web search on:{}{}",
                    if search { " search" } else { "" },
                    if pages { " pages" } else { "" }
                ),
            },
            Ok(ServerMsg::Closed { channel_id, closed }) => format!(
                "{} channel {channel_id}",
                if closed { "closed" } else { "reopened" }
            ),
            Ok(ServerMsg::Labels { labels, .. }) => format!("labels · {}", labels.len()),
            Ok(ServerMsg::Paused { until_ms }) => match until_ms {
                Some(_) => "notifications paused".to_string(),
                None => "notifications resumed".to_string(),
            },
            Ok(ServerMsg::Vault { secrets }) => format!("vault · {} secret(s)", secrets.len()),
            Ok(ServerMsg::Settings {
                members_can_invite, ..
            }) => format!(
                "settings · {} can invite",
                if members_can_invite {
                    "everyone"
                } else {
                    "owners and admins"
                }
            ),
            Ok(ServerMsg::Read { message_id, .. }) => {
                format!("read up to message {message_id}")
            }
            Ok(ServerMsg::Edited(message)) => {
                format!("edited message {} to {}", message.id, quote(&message.body))
            }
            Ok(ServerMsg::Deleted { message_id, .. }) => format!("deleted message {message_id}"),
            Ok(ServerMsg::Previews { previews, .. }) => match previews.len() {
                1 => "previews · 1 link".to_string(),
                count => format!("previews · {count} links"),
            },
            Err(_) => "a message this app doesn't understand".to_string(),
        };
        self.record(Entry {
            at: ZonedDateTime::now(),
            kind: Kind::Received,
            summary,
            status: None,
            failed: false,
            took: None,
            request: None,
            response: Some(match serde_json::from_str(text) {
                Ok(body) => pretty(body),
                Err(_) => text.to_string(),
            }),
        });
    }

    /// The socket connected, or dropped (`failed`).
    pub fn link(&self, summary: impl Into<String>, failed: bool) {
        self.record(Entry {
            at: ZonedDateTime::now(),
            kind: Kind::Link,
            summary: summary.into(),
            status: None,
            failed,
            took: None,
            request: None,
            response: None,
        });
    }

    fn record(&self, mut entry: Entry) {
        let who = self.who.lock().map(|who| who.clone()).unwrap_or_default();
        // Names and summaries can contain text supplied by another person.
        let who = who.replace(char::is_control, " ");
        entry.summary = entry.summary.replace(char::is_control, " ");
        let status = entry.status.as_deref().unwrap_or("");
        let took = entry.took.map(milliseconds).unwrap_or_default();
        eprintln!(
            "{} {who:<6} {} {:<44} {status:>6} {took:>6}",
            entry.at.strftime("%H:%M:%S%.3f"),
            entry.kind.glyph(),
            entry.summary,
        );
        // The window may be gone; nothing else needs the entry then.
        let _ = self.entries.try_send(entry);
    }
}

/// JSON laid out for reading, with secrets hidden.
fn pretty(mut body: Value) -> String {
    redact(&mut body);
    serde_json::to_string_pretty(&body).unwrap_or_default()
}

/// Hide credentials in structured fields. Messages can still contain
/// private text, so treat the network panel as private.
fn redact(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (key, field) in fields.iter_mut() {
                // A webhook's path and a page's signed URL both grant access.
                let credential = matches!(
                    key.to_ascii_lowercase().as_str(),
                    "token"
                        | "code"
                        | "value"
                        | "key"
                        | "link"
                        | "secret"
                        | "authorization"
                        | "cookie"
                        | "set-cookie"
                        | "x-api-key"
                        | "password"
                        | "access_token"
                        | "refresh_token"
                        | "api_key"
                );
                if credential
                    || (key == "path" && field.as_str().is_some_and(|p| p.starts_with("/hooks/")))
                    || (key == "url" && field.as_str().is_some_and(|url| url.contains("/p/")))
                {
                    *field = Value::String("•••".to_string());
                } else {
                    redact(field);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(redact),
        _ => {}
    }
}

/// `text` in quotes, cut short to fit on one line.
fn quote(text: &str) -> String {
    const LONGEST: usize = 40;
    let line = text.replace('\n', " ");
    if line.chars().count() > LONGEST {
        format!("“{}…”", line.chars().take(LONGEST).collect::<String>())
    } else {
        format!("“{line}”")
    }
}

/// " + 2 images" after a message's text, or nothing.
fn images(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => " + 1 image".to_string(),
        count => format!(" + {count} images"),
    }
}

fn files(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => " + 1 file".to_string(),
        count => format!(" + {count} files"),
    }
}

fn milliseconds(took: Duration) -> String {
    format!("{}ms", took.as_millis())
}

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Http,
    Socket,
}

impl Filter {
    fn allows(self, kind: Kind) -> bool {
        match self {
            Filter::All => true,
            Filter::Http => kind == Kind::Http,
            Filter::Socket => kind != Kind::Http,
        }
    }
}

/// The list of everything one window sent and received, along the bottom of
/// the window. Click an entry to see its full body.
pub struct NetworkPanel {
    entries: Vec<Entry>,
    /// Indexes into `entries` of the ones the filter lets through.
    shown: Vec<usize>,
    filter: Filter,
    /// An index into `entries`.
    selected: Option<usize>,
    list: ListState,
}

impl NetworkPanel {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            shown: Vec::new(),
            filter: Filter::All,
            selected: None,
            list: ListState::new(0, ListAlignment::Bottom, px(400.)),
        }
    }

    pub fn push(&mut self, entry: Entry, cx: &mut Context<Self>) {
        if self.entries.len() >= KEEP {
            let dropped = KEEP / 5;
            self.entries.drain(..dropped);
            self.selected = self.selected.and_then(|ix| ix.checked_sub(dropped));
            self.refilter();
        }
        let allowed = self.filter.allows(entry.kind);
        self.entries.push(entry);
        if allowed {
            let end = self.shown.len();
            self.shown.push(self.entries.len() - 1);
            self.list.splice(end..end, 1);
        }
        cx.notify();
    }

    fn refilter(&mut self) {
        self.shown = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.filter.allows(entry.kind))
            .map(|(ix, _)| ix)
            .collect();
        self.list.reset(self.shown.len());
    }

    fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        if let Some(selected) = self.selected
            && !filter.allows(self.entries[selected].kind)
        {
            self.selected = None;
        }
        self.refilter();
        cx.notify();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.entries.clear();
        self.selected = None;
        self.refilter();
        cx.notify();
    }

    fn filter_button(
        &self,
        id: &'static str,
        label: &'static str,
        filter: Filter,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let on = self.filter == filter;
        div()
            .id(id)
            .px(px(7.))
            .h(px(20.))
            .flex()
            .items_center()
            .rounded(px(5.))
            .cursor_pointer()
            .map(|button| {
                if on {
                    button
                        .bg(rgb(SIDEBAR_PRESSED))
                        .text_color(rgb(INK))
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    button
                        .text_color(rgb(INK_SOFT))
                        .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                }
            })
            .on_click(cx.listener(move |panel, _, _, cx| panel.set_filter(filter, cx)))
            .child(label)
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(&entry_ix) = self.shown.get(ix) else {
            return div().into_any_element();
        };
        let entry = &self.entries[entry_ix];
        let selected = self.selected == Some(entry_ix);
        let soft = |text: String| div().flex_none().text_color(rgb(INK_SOFT)).child(text);

        div()
            .id(("network-row", entry_ix))
            .h(px(22.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .map(|row| {
                if selected {
                    row.bg(rgb(BLUE_WASH))
                } else {
                    row.hover(|style| style.bg(rgb(BLUE_TINT)))
                }
            })
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.selected = (panel.selected != Some(entry_ix)).then_some(entry_ix);
                cx.notify();
            }))
            .child(soft(entry.at.strftime("%H:%M:%S%.3f").to_string()))
            .child(
                div()
                    .w(px(12.))
                    .flex_none()
                    .text_color(if entry.kind == Kind::Http {
                        rgb(INK_SOFT)
                    } else {
                        rgb(BLUE)
                    })
                    .child(entry.kind.glyph()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if entry.failed { rgb(CORAL) } else { rgb(INK) })
                    .child(entry.summary.clone()),
            )
            .when_some(entry.status.clone(), |row, status| {
                row.child(
                    div()
                        .flex_none()
                        .text_color(if entry.failed {
                            rgb(CORAL)
                        } else {
                            rgb(INK_SOFT)
                        })
                        .child(status),
                )
            })
            .when_some(entry.took, |row, took| {
                row.child(soft(milliseconds(took)).w(px(52.)).flex().justify_end())
            })
            .into_any_element()
    }

    fn render_detail(&self, entry: &Entry) -> impl IntoElement {
        let mut facts = vec![entry.at.strftime("%H:%M:%S%.3f").to_string()];
        facts.extend(entry.status.clone());
        facts.extend(entry.took.map(milliseconds));
        let (first, second) = match entry.kind {
            Kind::Http => ("Request", "Response"),
            Kind::Sent | Kind::Received | Kind::Link => ("Message", "Message"),
        };
        let section = |title: &'static str, body: &Option<String>| {
            body.clone().map(|body| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(INK_SOFT))
                            .child(title),
                    )
                    .child(
                        div()
                            .font_family(SharedString::from(MONO))
                            .text_size(px(11.5))
                            .child(body),
                    )
            })
        };

        div()
            .id("network-detail")
            .w(relative(0.45))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .border_l_1()
            .border_color(rgb(LINE))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if entry.failed { rgb(CORAL) } else { rgb(INK) })
                            .child(entry.summary.clone()),
                    )
                    .child(div().text_color(rgb(INK_SOFT)).child(facts.join(" · "))),
            )
            .children(section(first, &entry.request))
            .children(section(second, &entry.response))
    }
}

impl Render for NetworkPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.shown.len();
        let header = div()
            .h(px(30.))
            .flex_none()
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(4.))
            .bg(rgb(SIDEBAR))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .mr(px(8.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(INK))
                    .child("Network"),
            )
            .child(self.filter_button("filter-all", "All", Filter::All, cx))
            .child(self.filter_button("filter-http", "HTTP", Filter::Http, cx))
            .child(self.filter_button("filter-socket", "Socket", Filter::Socket, cx))
            .child(div().flex_1())
            .child(
                div()
                    .mr(px(8.))
                    .text_color(rgb(INK_SOFT))
                    .child(if count == 1 {
                        "1 event".to_string()
                    } else {
                        format!("{count} events")
                    }),
            )
            .child(
                link_button("network-clear", "Clear")
                    .mr(px(8.))
                    .on_click(cx.listener(|panel, _, _, cx| panel.clear(cx))),
            )
            .child(
                link_button("network-close", "Close")
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleNetwork), cx)),
            );

        let rows = if self.shown.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(INK_SOFT))
                .child("Nothing yet. Requests and socket messages show up here.")
                .into_any_element()
        } else {
            list(
                self.list.clone(),
                cx.processor(|panel, ix, _, cx| panel.render_row(ix, cx)),
            )
            .flex_1()
            .h_full()
            .font_family(SharedString::from(MONO))
            .text_size(px(11.5))
            .into_any_element()
        };
        let detail = self
            .selected
            .and_then(|ix| self.entries.get(ix))
            .map(|entry| self.render_detail(entry));

        div()
            .h(px(PANEL_HEIGHT))
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(PAPER))
            .border_t_1()
            .border_color(rgb(FIELD))
            .text_size(px(12.))
            .line_height(relative(1.45))
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .child(rows)
                    .children(detail),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_network_panel_hides_credentials_and_private_page_traffic() {
        let (logger, entries) = Logger::new();
        let body = json!({
            "auth": [{"Authorization":"private", "token":"private", "key":"private"}],
            "path":"/hooks/workspace/app/private",
            "url":"https://pages.example/p/private/index.html",
            "id":"kept"
        });
        let text = pretty(body.clone());
        assert!(text.contains("kept"));
        assert!(!text.contains("private"));

        logger.http(
            "POST",
            "/workspaces/workspace/pages/page/fetch",
            Some(200),
            Duration::ZERO,
            Some(&json!({"body":"private"})),
            r#"{"body":"private"}"#,
        );
        let entry = entries.try_recv().unwrap();
        assert!(entry.request.is_none() && entry.response.is_none());
        logger.http(
            "POST",
            "/auth/verify",
            Some(200),
            Duration::ZERO,
            None,
            r#"{"token":"private"#,
        );
        assert!(
            !entries
                .try_recv()
                .unwrap()
                .response
                .unwrap()
                .contains("private")
        );
        logger.link("one\n\x1b[2Jtwo", false);
        assert!(
            !entries
                .try_recv()
                .unwrap()
                .summary
                .contains(char::is_control)
        );
    }
}
