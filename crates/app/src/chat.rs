//! The workspace screen: a sidebar of channels and direct messages, and the
//! open channel's messages with the box to write in.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use chrono::{DateTime, Datelike, Local, TimeZone};
use gpui::{
    AnyElement, Context, Div, ElementId, Entity, EventEmitter, Focusable, FontWeight,
    ListAlignment, ListState, MouseButton, SharedString, Stateful, Window, div, list, prelude::*,
    px, relative, rgb, rgba,
};
use yaklet_protocol::{Channel, ChannelKind, ClientMsg, Message, ServerMsg, channel_name};

use crate::ToggleNetwork;
use crate::api::{self, Api};
use crate::devtools;
use crate::net::{self, NetEvent};
use crate::text_input::{Submitted, TextInput, TextInputColors};
use crate::theme::*;

/// Messages from one person this close together share a single name line.
const GROUP_WINDOW_MS: i64 = 5 * 60 * 1000;

/// Emitted when the person asks to sign out.
pub struct SignOut;

impl EventEmitter<SignOut> for Chat {}

/// What fills the main area beside the sidebar.
#[derive(Clone, Copy, PartialEq)]
enum Pane {
    Messages,
    NewChannel,
    NewDirect,
    AddPeople,
}

pub struct Chat {
    api: Api,
    workspace_id: String,
    workspace_name: String,
    outgoing: async_channel::Sender<ClientMsg>,
    connected: bool,
    /// Who is signed in, from the server's hello. `None` until connected.
    me: Option<String>,
    channels: Vec<Channel>,
    /// Everyone in the workspace: user id to name.
    people: HashMap<String, String>,
    selected: Option<String>,
    /// Loaded channels' messages. A channel is loaded when first opened.
    messages: HashMap<String, Vec<Message>>,
    /// Channels with messages posted since you last looked at them.
    unread: HashSet<String>,
    /// Unsent text per channel, kept while you look at another one.
    drafts: HashMap<String, String>,
    pane: Pane,
    list: ListState,
    composer: Entity<TextInput>,
    channel_name_input: Entity<TextInput>,
    new_channel_private: bool,
    busy: bool,
    problem: Option<String>,
    /// See [`title_bar`].
    moving: Rc<Cell<bool>>,
}

impl Chat {
    pub fn new(
        api: Api,
        url: String,
        token: String,
        workspace_id: String,
        workspace_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let composer = cx.new(|cx| TextInput::new("", input_colors(), cx));
        cx.subscribe_in(&composer, window, Self::send).detach();
        let channel_name_input = cx.new(|cx| TextInput::new("sales", input_colors(), cx));
        cx.subscribe_in(
            &channel_name_input,
            window,
            |chat, _, _: &Submitted, window, cx| chat.create_channel(window, cx),
        )
        .detach();
        // Re-render as the name is typed, to show what it will be saved as.
        cx.observe(&channel_name_input, |_, _, cx| cx.notify())
            .detach();
        window.focus(&composer.focus_handle(cx), cx);

        let connection = net::connect(url, token, api.log().cloned());
        let events = connection.events;
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let handled = this.update_in(cx, |chat, window, cx| chat.handle(event, window, cx));
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            api,
            workspace_id,
            workspace_name,
            outgoing: connection.outgoing,
            connected: false,
            me: None,
            channels: Vec::new(),
            people: HashMap::new(),
            selected: None,
            messages: HashMap::new(),
            unread: HashSet::new(),
            drafts: HashMap::new(),
            pane: Pane::Messages,
            list: ListState::new(0, ListAlignment::Bottom, px(500.)),
            composer,
            channel_name_input,
            new_channel_private: false,
            busy: false,
            problem: None,
            moving: Rc::default(),
        }
    }

    fn handle(&mut self, event: NetEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            NetEvent::Connected => self.connected = true,
            NetEvent::Disconnected => self.connected = false,
            NetEvent::Server(ServerMsg::Hello {
                user_id,
                channels,
                people,
            }) => {
                self.me = Some(user_id);
                self.channels = channels;
                self.people = people
                    .into_iter()
                    .map(|person| (person.user_id, person.name))
                    .collect();
                // Anything could have been said while disconnected: reload.
                self.messages.clear();
                let visible: HashSet<String> = self
                    .channels
                    .iter()
                    .map(|channel| channel.id.clone())
                    .collect();
                self.unread.retain(|id| visible.contains(id));

                let keep = self.selected.clone().filter(|id| visible.contains(id));
                let general = self
                    .channels
                    .iter()
                    .find(|channel| {
                        channel.kind == ChannelKind::Public && channel.name == "general"
                    })
                    .or(self.channels.first())
                    .map(|channel| channel.id.clone());
                if let Some(target) = keep.or(general) {
                    if self.pane == Pane::Messages {
                        self.select(target, window, cx);
                    } else {
                        // Don't pull someone out of a form they're filling in.
                        self.list.reset(0);
                        let _ = self.outgoing.try_send(ClientMsg::LoadHistory {
                            channel_id: target.clone(),
                        });
                        self.selected = Some(target);
                    }
                }
            }
            NetEvent::Server(ServerMsg::History {
                channel_id,
                messages,
            }) => {
                if self.selected.as_deref() == Some(channel_id.as_str()) {
                    self.list.reset(messages.len());
                }
                self.messages.insert(channel_id, messages);
            }
            NetEvent::Server(ServerMsg::Message(message)) => {
                let showing = self.selected.as_deref() == Some(message.channel_id.as_str());
                let mine = self.me.as_deref() == Some(message.author_id.as_str());
                if !showing && !mine {
                    self.unread.insert(message.channel_id.clone());
                }
                if let Some(stored) = self.messages.get_mut(&message.channel_id) {
                    stored.push(message);
                    if showing {
                        let end = stored.len() - 1;
                        self.list.splice(end..end, 1);
                    }
                }
            }
            NetEvent::Server(ServerMsg::Channel(channel)) => self.upsert(channel),
            NetEvent::Server(ServerMsg::Person(person)) => {
                self.people.insert(person.user_id, person.name);
            }
        }
        cx.notify();
    }

    fn upsert(&mut self, channel: Channel) {
        match self
            .channels
            .iter_mut()
            .find(|known| known.id == channel.id)
        {
            Some(known) => *known = channel,
            None => self.channels.push(channel),
        }
    }

    fn select(&mut self, channel_id: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(previous) = self.selected.take() {
            let draft = self.composer.read(cx).text().to_string();
            if draft.is_empty() {
                self.drafts.remove(&previous);
            } else {
                self.drafts.insert(previous, draft);
            }
        }
        self.unread.remove(&channel_id);
        let draft = self.drafts.remove(&channel_id).unwrap_or_default();
        let placeholder = self
            .channel(&channel_id)
            .map(|channel| match channel.kind {
                ChannelKind::Direct => format!("Message {}", self.title(channel)),
                _ => format!("Message #{}", channel.name),
            })
            .unwrap_or_default();
        self.composer.update(cx, |input, cx| {
            input.set_text(draft, window, cx);
            input.set_placeholder(placeholder, cx);
        });

        match self.messages.get(&channel_id) {
            Some(messages) => self.list.reset(messages.len()),
            None => {
                self.list.reset(0);
                let _ = self.outgoing.try_send(ClientMsg::LoadHistory {
                    channel_id: channel_id.clone(),
                });
            }
        }
        self.selected = Some(channel_id);
        self.pane = Pane::Messages;
        self.problem = None;
        window.focus(&self.composer.focus_handle(cx), cx);
        cx.notify();
    }

    fn send(
        &mut self,
        input: &Entity<TextInput>,
        _: &Submitted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Keep the draft while offline rather than dropping it on the floor.
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        if !self.connected || input.read(cx).text().trim().is_empty() {
            return;
        }
        let body = input.update(cx, |input, cx| input.take_text(window, cx));
        let _ = self.outgoing.try_send(ClientMsg::Send { channel_id, body });
    }

    // --- Actions that call the HTTP API ---

    /// Runs a blocking API call off the UI thread, then `done` with its result.
    /// A failure is shown in the open pane.
    fn run<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Api, String) -> api::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.problem = None;
        cx.notify();
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { work(api, workspace) })
                .await;
            this.update_in(cx, |chat, window, cx| {
                chat.busy = false;
                match result {
                    Ok(value) => done(chat, value, window, cx),
                    Err(problem) => chat.problem = Some(problem),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn create_channel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.channel_name_input.read(cx).text().to_string();
        if let Err(problem) = channel_name(&name) {
            self.problem = Some(problem.to_string());
            cx.notify();
            return;
        }
        let private = self.new_channel_private;
        self.run(
            window,
            cx,
            move |api, workspace| api.create_channel(&workspace, &name, private),
            |chat, channel, window, cx| {
                chat.channel_name_input.update(cx, |input, cx| {
                    input.take_text(window, cx);
                });
                let id = channel.id.clone();
                chat.upsert(channel);
                chat.select(id, window, cx);
            },
        );
    }

    fn open_direct(&mut self, user_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            move |api, workspace| api.open_direct(&workspace, &user_id),
            |chat, channel, window, cx| {
                let id = channel.id.clone();
                chat.upsert(channel);
                chat.select(id, window, cx);
            },
        );
    }

    fn add_to_channel(&mut self, user_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        self.run(
            window,
            cx,
            move |api, workspace| api.add_to_channel(&workspace, &channel_id, &user_id),
            |chat, channel, _, _| chat.upsert(channel),
        );
    }

    fn show(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        if pane == Pane::NewChannel {
            window.focus(&self.channel_name_input.focus_handle(cx), cx);
        }
        self.pane = pane;
        self.problem = None;
        cx.notify();
    }

    // --- Looking things up ---

    fn channel(&self, id: &str) -> Option<&Channel> {
        self.channels.iter().find(|channel| channel.id == id)
    }

    fn selected_channel(&self) -> Option<&Channel> {
        self.selected.as_deref().and_then(|id| self.channel(id))
    }

    fn name(&self, user_id: &str) -> String {
        self.people
            .get(user_id)
            .cloned()
            .unwrap_or_else(|| "Someone".to_string())
    }

    /// The other person in a direct message.
    fn other_person(&self, channel: &Channel) -> Option<String> {
        channel
            .member_ids
            .iter()
            .find(|id| Some(id.as_str()) != self.me.as_deref())
            .cloned()
    }

    /// A channel's name, or the other person's name for a direct message.
    fn title(&self, channel: &Channel) -> String {
        match channel.kind {
            ChannelKind::Direct => self
                .other_person(channel)
                .map(|id| self.name(&id))
                .unwrap_or_else(|| "Someone".to_string()),
            _ => channel.name.clone(),
        }
    }

    /// Everyone but you, sorted by name.
    fn others(&self) -> Vec<(String, String)> {
        let mut others: Vec<(String, String)> = self
            .people
            .iter()
            .filter(|(id, _)| Some(id.as_str()) != self.me.as_deref())
            .map(|(id, name)| (id.clone(), name.clone()))
            .collect();
        others.sort_by_key(|(_, name)| name.to_lowercase());
        others
    }

    // --- Drawing ---

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rooms: Vec<&Channel> = self
            .channels
            .iter()
            .filter(|channel| channel.kind != ChannelKind::Direct)
            .collect();
        rooms.sort_by(|a, b| a.name.cmp(&b.name));
        let mut directs: Vec<&Channel> = self
            .channels
            .iter()
            .filter(|channel| channel.kind == ChannelKind::Direct)
            .collect();
        directs.sort_by_key(|channel| self.title(channel).to_lowercase());

        let me = self.me.clone().unwrap_or_default();
        div()
            .w(px(216.))
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(SIDEBAR))
            .border_r_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .id("sidebar-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .pb(px(8.))
                    .child(self.section_heading("Channels", "new-channel", Pane::NewChannel, cx))
                    .children(
                        rooms
                            .into_iter()
                            .map(|channel| self.sidebar_row(channel, cx)),
                    )
                    .child(self.section_heading(
                        "Direct messages",
                        "new-direct",
                        Pane::NewDirect,
                        cx,
                    ))
                    .children(
                        directs
                            .into_iter()
                            .map(|channel| self.sidebar_row(channel, cx)),
                    ),
            )
            .when(!me.is_empty(), |sidebar| {
                sidebar.child(
                    div()
                        .flex_none()
                        .px(px(12.))
                        .py(px(8.))
                        .flex()
                        .items_center()
                        .gap_2()
                        .border_t_1()
                        .border_color(rgb(LINE))
                        .child(avatar(&me, 24.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(self.name(&me)),
                        ),
                )
            })
    }

    fn section_heading(
        &self,
        label: &'static str,
        id: &'static str,
        pane: Pane,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .pl(px(16.))
            .pr(px(8.))
            .pt(px(14.))
            .pb(px(2.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK_SOFT))
                    .child(label),
            )
            .child(
                div()
                    .id(id)
                    .size(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                    .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                    .on_click(cx.listener(move |chat, _, window, cx| {
                        chat.show(pane, window, cx);
                    }))
                    // Icons don't inherit text color, so it is set on the icon itself.
                    .child(icon("plus", 15.).text_color(rgb(INK_SOFT))),
            )
    }

    fn sidebar_row(&self, channel: &Channel, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected =
            self.selected.as_deref() == Some(channel.id.as_str()) && self.pane == Pane::Messages;
        let unread = self.unread.contains(&channel.id);
        let id = channel.id.clone();

        // Icons sit in a box as wide as a DM avatar so every name lines up.
        let mark: AnyElement = match channel.kind {
            ChannelKind::Public | ChannelKind::Private => div()
                .w(px(20.))
                .flex_none()
                .flex()
                .justify_center()
                .child(
                    icon(
                        if channel.kind == ChannelKind::Public {
                            "hash"
                        } else {
                            "lock"
                        },
                        14.,
                    )
                    .text_color(rgb(INK_SOFT)),
                )
                .into_any_element(),
            ChannelKind::Direct => {
                let other = self.other_person(channel).unwrap_or_default();
                avatar(&other, 20.).into_any_element()
            }
        };

        div()
            .id(ElementId::Name(format!("channel-{}", channel.id).into()))
            .mx(px(8.))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .map(|row| {
                if selected {
                    row.bg(rgb(BLUE_WASH))
                        .text_color(rgb(BLUE_DEEP))
                        .font_weight(FontWeight::SEMIBOLD)
                } else if unread {
                    row.text_color(rgb(INK))
                        .font_weight(FontWeight::BOLD)
                        .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                        .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                } else {
                    row.text_color(rgb(INK_SOFT))
                        .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                        .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                }
            })
            .on_click(cx.listener(move |chat, _, window, cx| chat.select(id.clone(), window, cx)))
            .child(mark)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.title(channel)),
            )
            .when(unread && !selected, |row| {
                row.child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(BLUE)))
            })
    }

    fn render_main(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.pane {
            Pane::Messages => self.render_channel(cx),
            Pane::NewChannel => self.render_new_channel(cx),
            Pane::NewDirect => self.render_new_direct(cx),
            Pane::AddPeople => self.render_add_people(cx),
        }
    }

    fn render_channel(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(channel) = self.selected_channel() else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(INK_SOFT))
                .child(if self.me.is_some() {
                    ""
                } else {
                    "Connecting…"
                })
                .into_any_element();
        };

        let header_mark: AnyElement = match channel.kind {
            ChannelKind::Public => icon("hash", 16.)
                .text_color(rgb(INK_SOFT))
                .into_any_element(),
            ChannelKind::Private => icon("lock", 16.)
                .text_color(rgb(INK_SOFT))
                .into_any_element(),
            ChannelKind::Direct => {
                let other = self.other_person(channel).unwrap_or_default();
                avatar(&other, 24.).into_any_element()
            }
        };
        let count = channel.member_ids.len();
        let header = div()
            .h(px(40.))
            .flex_none()
            .px(px(16.))
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(header_mark)
            .child(heading_text(15.).child(self.title(channel)))
            .when(channel.kind == ChannelKind::Private, |header| {
                header
                    .child(div().text_size(px(13.)).text_color(rgb(INK_SOFT)).child(
                        if count == 1 {
                            "· 1 person".to_string()
                        } else {
                            format!("· {count} people")
                        },
                    ))
                    .child(div().flex_1())
                    .child(link_button("add-people", "Add people").on_click(
                        cx.listener(|chat, _, window, cx| chat.show(Pane::AddPeople, window, cx)),
                    ))
            });

        let messages = match self.messages.get(&channel.id) {
            Some(messages) if messages.is_empty() => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(INK_SOFT))
                .child(match channel.kind {
                    ChannelKind::Direct => format!(
                        "This is the start of your conversation with {}.",
                        self.title(channel)
                    ),
                    _ => format!("This is the very start of #{}. Say hello.", channel.name),
                })
                .into_any_element(),
            Some(_) => list(
                self.list.clone(),
                cx.processor(|chat, ix, _, _| chat.render_message(ix)),
            )
            .flex_1()
            .py(px(8.))
            .into_any_element(),
            None => div().flex_1().into_any_element(),
        };

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(header)
            .child(messages)
            .child(
                div().flex_none().px(px(16.)).pt(px(4.)).pb(px(12.)).child(
                    div()
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgb(FIELD))
                        .child(self.composer.clone()),
                ),
            )
            .into_any_element()
    }

    fn render_message(&self, ix: usize) -> AnyElement {
        let Some(messages) = self.selected.as_ref().and_then(|id| self.messages.get(id)) else {
            return div().into_any_element();
        };
        let Some(message) = messages.get(ix) else {
            return div().into_any_element();
        };
        let previous = ix.checked_sub(1).and_then(|ix| messages.get(ix));
        let sent = local(message.sent_at_ms);

        let new_day = previous
            .is_none_or(|previous| local(previous.sent_at_ms).date_naive() != sent.date_naive());
        let grouped = !new_day
            && previous.is_some_and(|previous| {
                previous.author_id == message.author_id
                    && message.sent_at_ms - previous.sent_at_ms < GROUP_WINDOW_MS
            });
        // Today's name, falling back to the one the message was sent under.
        let author = self
            .people
            .get(&message.author_id)
            .cloned()
            .unwrap_or_else(|| message.author.clone());

        let gutter = if grouped {
            div().w(px(32.)).flex_none()
        } else {
            avatar(&message.author_id, 32.)
        };

        let row = div()
            .w_full()
            .px(px(16.))
            .pt(if grouped { px(1.) } else { px(8.) })
            .pb(px(1.))
            .flex()
            .gap(px(10.))
            .hover(|style| style.bg(rgb(BLUE_TINT)))
            .child(gutter)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .when(!grouped, |column| {
                        column.child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap_2()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(author))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_features(tabular_digits())
                                        .text_color(rgb(INK_SOFT))
                                        .child(sent.format("%-I:%M %p").to_string()),
                                ),
                        )
                    })
                    .child(div().child(message.body.clone())),
            );

        div()
            .w_full()
            .flex()
            .flex_col()
            .when(new_day, |column| column.child(day_divider(&sent)))
            .child(row)
            .into_any_element()
    }

    /// The frame every form pane sits in.
    fn pane(&self, title: impl Into<SharedString>) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .px(px(20.))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(heading_text(18.).pb(px(6.)).child(title.into()))
    }

    fn problem_note(&self) -> Option<impl IntoElement> {
        self.problem.clone().map(|problem| {
            div()
                .px(px(12.))
                .py(px(8.))
                .rounded(px(8.))
                .bg(rgb(CORAL_WASH))
                .text_color(rgb(CORAL))
                .child(problem)
        })
    }

    fn render_new_channel(&self, cx: &mut Context<Self>) -> AnyElement {
        let typed = self.channel_name_input.read(cx).text().to_string();
        let preview = match channel_name(&typed) {
            _ if typed.trim().is_empty() => {
                "Lowercase, with hyphens instead of spaces.".to_string()
            }
            Ok(name) => format!("It will be called #{name}."),
            Err(problem) => problem.to_string(),
        };
        let workspace = self.workspace_name.clone();

        self.pane("Create a channel")
            .child(
                div()
                    .w_full()
                    .max_w(px(400.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(label("Name"))
                    .child(field(&self.channel_name_input))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child(preview),
                    )
                    .child(div().h(px(4.)))
                    .child(self.visibility_option(
                        "public",
                        false,
                        "Public",
                        format!("Anyone in {workspace} can see it and join in."),
                        cx,
                    ))
                    .child(self.visibility_option(
                        "private",
                        true,
                        "Private",
                        "Only people you add can see it.".to_string(),
                        cx,
                    ))
                    .child(div().h(px(4.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(
                                primary_button(
                                    "create-channel",
                                    if self.busy {
                                        "One sec…"
                                    } else {
                                        "Create channel"
                                    },
                                )
                                .on_click(cx.listener(
                                    |chat, _, window, cx| chat.create_channel(window, cx),
                                )),
                            )
                            .child(self.cancel_button(cx)),
                    )
                    .children(self.problem_note()),
            )
            .into_any_element()
    }

    fn visibility_option(
        &self,
        id: &'static str,
        private: bool,
        title: &'static str,
        text: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let chosen = self.new_channel_private == private;
        div()
            .id(id)
            .px(px(10.))
            .py(px(8.))
            .flex()
            .gap(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .bg(rgb(if chosen { BLUE_TINT } else { PAPER }))
            .hover(|style| style.bg(rgb(BLUE_TINT)))
            .on_click(cx.listener(move |chat, _, _, cx| {
                chat.new_channel_private = private;
                cx.notify();
            }))
            .child(
                div()
                    .mt(px(2.))
                    .size(px(16.))
                    .flex_none()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(if chosen { BLUE } else { FIELD }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(chosen, |circle| {
                        circle.child(div().size(px(8.)).rounded_full().bg(rgb(BLUE)))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(INK_SOFT))
                            .child(text),
                    ),
            )
    }

    fn render_new_direct(&self, cx: &mut Context<Self>) -> AnyElement {
        let others = self.others();
        let pane = self.pane("Message someone");
        let pane = if others.is_empty() {
            pane.child(
                div()
                    .text_color(rgb(INK_SOFT))
                    .child("Nobody else is here yet. Invite people from the web app."),
            )
        } else {
            pane.child(div().w_full().max_w(px(400.)).flex().flex_col().children(
                others.into_iter().map(|(user_id, name)| {
                    self.person_row(
                        "direct",
                        user_id.clone(),
                        name,
                        cx,
                        move |chat, window, cx| chat.open_direct(user_id.clone(), window, cx),
                    )
                }),
            ))
        };
        pane.child(div().pt(px(6.)).child(self.cancel_button(cx)))
            .children(self.problem_note())
            .into_any_element()
    }

    fn render_add_people(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(channel) = self.selected_channel() else {
            return div().into_any_element();
        };
        let members: Vec<String> = channel.member_ids.clone();
        let mut names: Vec<String> = members.iter().map(|id| self.name(id)).collect();
        names.sort_by_key(|name| name.to_lowercase());
        let addable: Vec<(String, String)> = self
            .others()
            .into_iter()
            .filter(|(id, _)| !members.contains(id))
            .collect();

        let pane = self.pane(format!("Add people to #{}", channel.name)).child(
            div()
                .text_color(rgb(INK_SOFT))
                .child(format!("In this channel: {}.", names.join(", "))),
        );
        let pane = if addable.is_empty() {
            pane.child(div().child("Everyone in the workspace is already here."))
        } else {
            pane.child(div().w_full().max_w(px(400.)).flex().flex_col().children(
                addable.into_iter().map(|(user_id, name)| {
                    self.person_row("add", user_id.clone(), name, cx, move |chat, window, cx| {
                        chat.add_to_channel(user_id.clone(), window, cx)
                    })
                }),
            ))
        };
        pane.child(
            div()
                .pt(px(6.))
                .child(link_button("done", "Done").on_click(
                    cx.listener(|chat, _, window, cx| chat.back_to_messages(window, cx)),
                )),
        )
        .children(self.problem_note())
        .into_any_element()
    }

    fn person_row(
        &self,
        purpose: &'static str,
        user_id: String,
        name: String,
        cx: &mut Context<Self>,
        on_pick: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        div()
            .id(ElementId::Name(format!("{purpose}-{user_id}").into()))
            .h(px(34.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(BLUE_TINT)))
            .active(|style| style.bg(rgb(BLUE_WASH)))
            .on_click(cx.listener(move |chat, _, window, cx| on_pick(chat, window, cx)))
            .child(avatar(&user_id, 28.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
    }

    fn cancel_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        link_button("cancel", "Cancel")
            .on_click(cx.listener(|chat, _, window, cx| chat.back_to_messages(window, cx)))
    }

    fn back_to_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Pane::Messages, window, cx);
        if let Some(id) = self.selected.clone() {
            self.select(id, window, cx);
        }
    }
}

impl Render for Chat {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match (self.connected, self.me.is_some()) {
            (true, _) => "Connected",
            (false, false) => "Connecting…",
            (false, true) => "Reconnecting…",
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(PAPER))
            .text_color(rgb(INK))
            .text_size(px(14.))
            .line_height(relative(LEADING))
            .child(
                title_bar(&self.moving)
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(14.))
                            .child(self.workspace_name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_4()
                            .text_size(px(12.))
                            .when(devtools::ENABLED, |bar| {
                                bar.child(
                                    div()
                                        .id("network")
                                        // A press here is a click, not the
                                        // start of dragging the window.
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .cursor_pointer()
                                        .hover(|style| style.text_color(rgb(ON_BAR_SOFT)))
                                        .on_click(|_, window, cx| {
                                            window.dispatch_action(Box::new(ToggleNetwork), cx)
                                        })
                                        .child("Network"),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .text_color(rgb(ON_BAR_SOFT))
                                    .child(div().size_2().rounded_full().bg(if self.connected {
                                        rgba(0xffffffff)
                                    } else {
                                        rgba(0xffffff66)
                                    }))
                                    .child(status),
                            )
                            .child(
                                div()
                                    .id("sign-out")
                                    // A press here is a click, not the start of
                                    // dragging the window.
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .cursor_pointer()
                                    .hover(|style| style.text_color(rgb(ON_BAR_SOFT)))
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SignOut)))
                                    .child("Sign out"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .child(self.render_sidebar(cx))
                    .child(self.render_main(cx)),
            )
    }
}

pub fn input_colors() -> TextInputColors {
    TextInputColors {
        placeholder: rgb(INK_SOFT).into(),
        cursor: rgb(BLUE).into(),
        selection: rgba(0x1f5fbf33).into(),
    }
}

fn label(text: &'static str) -> impl IntoElement {
    div()
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn field(input: &Entity<TextInput>) -> impl IntoElement {
    div()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(FIELD))
        .bg(rgb(PAPER))
        .child(input.clone())
}

fn local(sent_at_ms: i64) -> DateTime<Local> {
    Local
        .timestamp_millis_opt(sent_at_ms)
        .single()
        .unwrap_or_else(Local::now)
}

/// "Today", "Yesterday", or the date.
fn day_label(day: &DateTime<Local>) -> String {
    let today = Local::now().date_naive();
    let date = day.date_naive();
    if date == today {
        "Today".to_string()
    } else if Some(date) == today.pred_opt() {
        "Yesterday".to_string()
    } else if date.year() == today.year() {
        day.format("%A, %B %-d").to_string()
    } else {
        day.format("%B %-d, %Y").to_string()
    }
}

fn day_divider(day: &DateTime<Local>) -> impl IntoElement {
    let line = || div().flex_1().h(px(1.)).bg(rgb(LINE));
    div()
        .w_full()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(4.))
        .flex()
        .items_center()
        .gap_3()
        .child(line())
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(INK_SOFT))
                .child(day_label(day)),
        )
        .child(line())
}
