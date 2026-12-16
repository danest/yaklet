//! A channel's pages in the desktop app (see `docs/pages.md`): tabs under
//! its name, and the page open in a WebKit view in the window, where its
//! messages are, as the web app shows it in a frame.
//!
//! - **Sandboxed** as the server serves it: on no site's origin, in a view
//!   that keeps nothing (no cookies, no storage) and that's never signed in.
//! - **Kept to itself:** what it links to, or opens, opens in the browser;
//!   it moves only within pages' addresses.
//! - **Placed** each frame where the page goes, and hidden while something
//!   is open over it (a card, a menu, a picker), which it would otherwise
//!   cover, being the system's own view, drawn above the window.

use std::cell::{Cell, RefCell};

use yaklet_protocol::pages::{PageAsks, PageFetch, PageTab, PageVersion, SetPageDatum};

use super::*;

/// The page a window shows instead of its channel's messages.
pub(super) struct PageShown {
    pub(super) channel_id: String,
    page_id: String,
    /// The version its address is for.
    version: u32,
    /// Its address, once the server's said, and when that runs out.
    url: Option<String>,
    /// The address its view loaded the version it shows by: kept when the
    /// address is renewed, so the page isn't loaded again, losing its
    /// state.
    loaded: Option<(u32, String)>,
    expires_at_ms: i64,
    problem: Option<String>,
    versions: Option<Vec<PageVersion>>,
    busy: bool,
    /// Asked whether to remove it for everyone.
    removing: bool,
    /// Counts its openings: a renewal from an earlier one stops.
    opening: u64,
    /// Its public address, if it's published, and whether publishing it
    /// is being asked about.
    public_url: Option<String>,
    publishing: bool,
    /// The public address's id `public_url` is for.
    public_id: Option<String>,
    /// What it asks of the vault, for the version it's at, once known.
    asks: Option<PageAsks>,
    /// Whether the page hears of its channel's new messages: once it's
    /// asked, and yaklet's said it may read them.
    listening: bool,
    /// Its questions being answered now, and how many it's asked this
    /// second, and since when.
    asking: usize,
    asked: (i64, usize),
}

/// How many of a page's questions the app answers at once, and in a
/// second: a page asking in a loop is told to slow down.
const PAGE_ASKS_AT_ONCE: usize = 4;
const PAGE_ASKS_A_SECOND: usize = 20;
/// The most one of its questions can be.
const PAGE_ASK_MOST: usize = 512 * 1024;
/// How often whether a listening page may still read its channel is asked
/// again, besides whenever the channel changes.
const PAGE_LISTEN_CHECK: Duration = Duration::from_secs(120);
/// With more sites than this in a channel, their list has a box to find
/// one by name.
const SITES_SEARCHED_PAST: usize = 8;

/// Where a page's view was placed: left, top, width, height, and whether
/// it was shown.
type Placed = (f32, f32, f32, f32, bool);

/// The WebKit view, while there is one, with the address it's at, and the
/// frame a page was last shown in: one not shown in this frame goes.
#[derive(Default)]
pub(super) struct PageWeb {
    view: RefCell<Option<(String, wry::WebView)>>,
    shown_in: Cell<u64>,
    mode: Cell<Option<appearance::Appearance>>,
    /// Where it was last placed (left, top, width, height) and whether it
    /// was shown: placed again only when that changes.
    placed: Cell<Option<Placed>>,
    /// What had the window's keyboard focus last frame: when it moves, the
    /// keyboard comes back from the page to the window.
    focus_seen: RefCell<Option<FocusHandle>>,
    /// The window its view is in, whose keys may be the page's.
    window: Cell<Option<gpui::AnyWindowHandle>>,
    /// Where a page's questions go, from its view, each with the address
    /// it was asked from, to be answered on the window's thread.
    asks: RefCell<Option<async_channel::Sender<(String, String)>>>,
}

impl PageWeb {
    /// Takes the keyboard back from the page, if it has it: the window's
    /// own view is AppKit's first responder again, as WebKit keeps it once
    /// clicked, and the window's view doesn't take it back by itself.
    fn keyboard_back(&self) {
        if let Some((_, view)) = self.view.borrow().as_ref() {
            let _ = view.focus_parent();
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn page_key(&self, _: &gpui::KeystrokeEvent, _: &Window, _: &gpui::App) -> bool {
        false
    }

    /// Takes a key pressed while the page has the keyboard to the page,
    /// rather than let the window act on it, and whether it did. AppKit
    /// offers ⌘- and Control-keys to the window's view before the page's
    /// (which is inside it), and the window would act on its own: select
    /// the messages behind the page, paste into the reply box, bold its
    /// draft. Taken are Select All, Copy, Cut and Paste, and any other key
    /// the window has bound for what has its focus, but not the app's own
    /// shortcuts (⌘K, ⌘Q). Keys nothing in the window is bound to (⌘Z, ⌘`)
    /// are left alone: AppKit gives them to the menu, then the page.
    ///
    /// Select All, Copy, Cut and Paste are done in the page as the Edit menu
    /// does them (its scripts hear of copying, cutting and pasting as they
    /// would in a browser). Any other is the page's as a key, as a browser
    /// gives it: its scripts see it, and WebKit does what it's bound to
    /// there (⌘← to the line's start); one nothing takes, WebKit sends
    /// again, and the window drops it.
    #[cfg(target_os = "macos")]
    pub(super) fn page_key(
        &self,
        event: &gpui::KeystrokeEvent,
        window: &Window,
        cx: &gpui::App,
    ) -> bool {
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send, sel};
        // Keys reach only the window in front, so only that one's page,
        // while there is one.
        if self.window.get() != Some(window.window_handle()) || self.view.borrow().is_none() {
            return false;
        }
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        let only_command =
            modifiers.platform && !modifiers.control && !modifiers.alt && !modifiers.function;
        let edit = match (keystroke.key.as_str(), only_command && !modifiers.shift) {
            ("a", true) => Some(sel!(selectAll:)),
            ("c", true) => Some(sel!(copy:)),
            ("x", true) => Some(sel!(cut:)),
            ("v", true) => Some(sel!(paste:)),
            _ => None,
        };
        if edit.is_none() {
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            let input = [keystroke.clone()];
            let bound_here = !keymap
                .bindings_for_input(&input, &event.context_stack)
                .0
                .is_empty();
            let app_wide = !keymap.bindings_for_input(&input, &[]).0.is_empty();
            if !bound_here || app_wide {
                return false;
            }
        }
        let view = self.view.borrow();
        let Some((_, view)) = view.as_ref() else {
            return false;
        };
        use wry::WebViewExtMacOS;
        let webview = view.webview();
        let webview: &AnyObject = &webview;
        unsafe {
            // Only while the page is what AppKit sends keys on to.
            let window: *mut AnyObject = msg_send![webview, window];
            if window.is_null() {
                return false;
            }
            let first: *mut AnyObject = msg_send![window, firstResponder];
            if first.is_null() {
                return false;
            }
            let is_page = std::ptr::eq(first, webview);
            if !is_page
                && !(msg_send![first, isKindOfClass: class!(NSView)]
                    && msg_send![first, isDescendantOf: webview])
            {
                return false;
            }
            if let Some(action) = edit {
                // Sent as the Edit menu sends it, to what has the keys and
                // on up. Taken whether or not anything there does it: the
                // window still mustn't.
                let nothing: *const AnyObject = std::ptr::null();
                let _: bool = msg_send![first, tryToPerform: action, with: nothing];
            } else if is_page
                && let Some(main_thread) = objc2::MainThreadMarker::new()
                && let Some(now) = objc2_app_kit::NSApplication::sharedApplication(main_thread)
                    .currentEvent()
                    .filter(|now| now.r#type() == objc2_app_kit::NSEventType::KeyDown)
            {
                // The key as AppKit has it (not one the app sent itself), as
                // AppKit would have offered it the page. Sent again by
                // WebKit, not taken, it says no, and the key's dropped.
                let _: bool = msg_send![webview, performKeyEquivalent: &*now];
            }
        }
        true
    }
}

impl Drop for PageWeb {
    /// The window closing, or signing out: whatever's next in the window
    /// has the keyboard.
    fn drop(&mut self) {
        if let Some((_, view)) = self.view.get_mut().take() {
            let _ = view.focus_parent();
        }
    }
}

impl Chat {
    /// The page shown for `channel`, if one is, and it's still there.
    pub(super) fn page_for_channel<'a>(&self, channel: &'a Channel) -> Option<&'a PageTab> {
        let shown = self.page_shown.as_ref()?;
        (shown.channel_id == channel.id)
            .then(|| channel.pages.iter().find(|page| page.id == shown.page_id))
            .flatten()
    }

    /// Shows a site of the open channel, or with `None`, its messages.
    pub(super) fn show_page(&mut self, page_id: Option<String>, cx: &mut Context<Self>) {
        let Some(channel) = self.selected_channel() else {
            return;
        };
        let channel_id = channel.id.clone();
        self.page_shown = page_id.and_then(|page_id| {
            let tab = channel.pages.iter().find(|page| page.id == page_id)?;
            Some(PageShown {
                channel_id: channel.id.clone(),
                page_id,
                version: tab.version,
                url: None,
                loaded: None,
                expires_at_ms: 0,
                problem: None,
                versions: None,
                busy: false,
                removing: false,
                opening: 0,
                public_url: None,
                publishing: false,
                public_id: None,
                asks: None,
                listening: false,
                asking: 0,
                asked: (0, 0),
            })
        });
        self.sites_shown = None;
        // Its tab stays, to come back to in one click.
        if let Some(shown) = self.page_shown.as_ref() {
            self.recent_sites.insert(channel_id, shown.page_id.clone());
        }
        if self.page_shown.is_some() {
            self.hear_pages(cx);
            self.open_shown_page(cx);
            self.load_page_asks(cx);
        } else {
            // Back to the messages, which have been seen now.
            self.mark_read();
        }
        cx.notify();
    }

    /// Lists the open channel's sites in place of its messages, newest
    /// first, with the keys in the box to find one by name when there are
    /// many, or else on the list.
    pub(super) fn show_sites(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel) = self.selected_channel() else {
            return;
        };
        let many = channel.pages.len() > SITES_SEARCHED_PAST;
        self.sites_shown = Some(channel.id.clone());
        self.page_shown = None;
        self.sites_scroll.set_offset(point(px(0.), px(0.)));
        self.sites_filter
            .update(cx, |input, cx| input.take_text(window, cx));
        if many {
            window.focus(&self.sites_filter.focus_handle(cx), cx);
        } else {
            window.focus(&self.pane_focus, cx);
        }
        cx.notify();
    }

    /// Back to the open channel's messages, from a site or the list of
    /// them, with the keys in its box if the list had them.
    pub(super) fn show_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list_had_keys = self.sites_filter.focus_handle(cx).is_focused(window)
            || self.pane_focus.is_focused(window);
        self.show_page(None, cx);
        if list_had_keys {
            window.focus(&self.typing_focus(cx), cx);
        }
    }

    /// Whether one of the channel's sites, or the list of them, is shown
    /// in place of its messages.
    pub(super) fn messages_covered(&self, channel_id: &str) -> bool {
        self.channel(channel_id).is_some_and(|channel| {
            self.page_for_channel(channel).is_some()
                || (self.sites_shown.as_deref() == Some(channel_id) && !channel.pages.is_empty())
        })
    }

    /// Whether the open channel's list of sites is what's shown.
    pub(super) fn sites_list_shown(&self) -> bool {
        self.selected_channel().is_some_and(|channel| {
            self.sites_shown.as_deref() == Some(channel.id.as_str())
                && self.page_for_channel(channel).is_none()
                && !channel.pages.is_empty()
        })
    }

    /// The channel's sites the list shows, newest first: those whose name
    /// has every word typed in its box.
    pub(super) fn sites_listed<'a>(
        &self,
        channel: &'a Channel,
        cx: &gpui::App,
    ) -> Vec<&'a PageTab> {
        let wanted = if channel.pages.len() > SITES_SEARCHED_PAST {
            self.sites_filter.read(cx).text().trim().to_lowercase()
        } else {
            String::new()
        };
        sites_in_order(&channel.pages, &wanted)
    }

    /// Answers pages' questions, as they come from their view, for as long
    /// as the window's open: started the first time a page is shown.
    fn hear_pages(&self, cx: &mut Context<Self>) {
        if self.page_web.asks.borrow().is_some() {
            return;
        }
        // Questions past these wait no more: a page asking in a loop loses
        // some.
        let (sender, asks) = async_channel::bounded::<(String, String)>(32);
        *self.page_web.asks.borrow_mut() = Some(sender);
        cx.spawn(async move |this, cx| {
            while let Ok((from, asked)) = asks.recv().await {
                if this
                    .update(cx, |chat, cx| chat.page_asked(&from, &asked, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    /// A question from the page in the view (its `.yaklet/page.js`), asked
    /// from `from`: answered as whoever's looking, which yaklet checks,
    /// about the page shown, if it's the one that asked.
    fn page_asked(&mut self, from: &str, asked: &str, cx: &mut Context<Self>) {
        let Ok(asked) = serde_json::from_str::<serde_json::Value>(asked) else {
            return;
        };
        let (Some(id), Some(op)) = (asked["id"].as_i64(), asked["op"].as_str()) else {
            return;
        };
        if asked["yaklet"] != 1 {
            return;
        }
        let Some(page_id) = page_of_address(from) else {
            return;
        };
        let Some(shown) = self
            .page_shown
            .as_mut()
            .filter(|shown| shown.page_id == page_id)
        else {
            return;
        };
        let now = now_ms();
        if now - shown.asked.0 >= 1000 {
            shown.asked = (now, 0);
        }
        shown.asked.1 += 1;
        if shown.asking >= PAGE_ASKS_AT_ONCE || shown.asked.1 > PAGE_ASKS_A_SECOND {
            self.tell_page(serde_json::json!({
                "id": id,
                "error": "This page is asking too often. Slow down.",
            }));
            return;
        }
        let args = asked["args"].clone();
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        let page = page_id.clone();
        let work: Box<dyn FnOnce() -> api::Result<serde_json::Value> + Send> = match op {
            "data.get" => Box::new(move || to_value(api.page_data(&workspace, &page)?)),
            "data.set" => Box::new(move || {
                let set = SetPageDatum {
                    key: args["key"].as_str().unwrap_or_default().to_string(),
                    value: args.get("value").cloned().unwrap_or_default(),
                    agent_id: None,
                };
                to_value(api.set_page_datum(&workspace, &page, &set)?)
            }),
            "channel.messages" => Box::new(move || {
                let limit = args["limit"].as_u64().map(|limit| limit as usize);
                to_value(api.page_channel(&workspace, &page, limit)?)
            }),
            "channel.listen" => {
                Box::new(move || to_value(api.page_channel(&workspace, &page, Some(1))?))
            }
            "fetch" => Box::new(move || {
                let fetch: PageFetch = serde_json::from_value(args)
                    .map_err(|_| "A request is its url, method, headers and body.".to_string())?;
                to_value(api.page_fetch(&workspace, &page, &fetch)?)
            }),
            _ => {
                self.tell_page(
                    serde_json::json!({ "id": id, "error": "yaklet doesn't know that." }),
                );
                return;
            }
        };
        shown.asking += 1;
        let listen = op == "channel.listen";
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { work() }).await;
            let mut started = false;
            this.update(cx, |chat, _| {
                let Some(shown) = chat
                    .page_shown
                    .as_mut()
                    .filter(|shown| shown.page_id == page_id)
                else {
                    return;
                };
                shown.asking = shown.asking.saturating_sub(1);
                let said = match done {
                    Ok(read) if listen => {
                        let was = shown.listening;
                        shown.listening = read["readable"] == true;
                        started = shown.listening && !was;
                        if shown.listening {
                            serde_json::json!({ "id": id, "result": null })
                        } else {
                            let why = read["why_not"]
                                .as_str()
                                .unwrap_or("This page can't read its channel.");
                            serde_json::json!({ "id": id, "error": why })
                        }
                    }
                    Ok(result) => serde_json::json!({ "id": id, "result": result }),
                    Err(problem) => serde_json::json!({ "id": id, "error": problem }),
                };
                chat.tell_page(said);
            })
            .ok();
            // Listening now: asked again every so often whether it may.
            while started {
                cx.background_executor().timer(PAGE_LISTEN_CHECK).await;
                started = this
                    .update(cx, |chat, cx| {
                        let still = chat
                            .page_shown
                            .as_ref()
                            .is_some_and(|shown| shown.page_id == page_id && shown.listening);
                        if still {
                            chat.check_page_listening(cx);
                        }
                        still
                    })
                    .unwrap_or(false);
            }
        })
        .detach();
    }

    /// A message said in a channel, or with `edited`, edited (an agent's
    /// answer as it's written, say): the page shown of it hears, if it's
    /// listening.
    pub(super) fn page_heard_message(&self, message: &Message, edited: bool) {
        if !self.page_listening(&message.channel_id) || message.parent_id.is_some() {
            return;
        }
        self.tell_page(serde_json::json!({
            "event": "message",
            "change": {
                "id": message.id,
                "author_id": message.author_id,
                "author": message.author,
                "text": message.body,
                "sent_at_ms": message.sent_at_ms,
                "edited": edited,
            },
        }));
    }

    /// A message deleted in a channel: the page shown of it hears, if it's
    /// listening.
    pub(super) fn page_heard_deleted(&self, channel_id: &str, message_id: i64) {
        if self.page_listening(channel_id) {
            self.tell_page(serde_json::json!({
                "event": "message",
                "change": { "id": message_id, "deleted": true },
            }));
        }
    }

    /// Back after the connection dropped: the page shown reads its values
    /// again, as what changed meanwhile wasn't heard.
    pub(super) fn page_reconnected(&self) {
        if self.page_shown.is_some() {
            self.tell_page(serde_json::json!({ "event": "data", "change": { "resync": true } }));
        }
    }

    /// Whether the page shown is of `channel_id`, and hears its messages.
    fn page_listening(&self, channel_id: &str) -> bool {
        self.page_shown
            .as_ref()
            .is_some_and(|shown| shown.listening && shown.channel_id == channel_id)
    }

    /// Whether the page shown may still read its channel, asked again (as
    /// the channel changes, and every so often while it listens): once
    /// whoever wrote it can't see the channel, it hears nothing more.
    fn check_page_listening(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.page_shown.as_ref().filter(|shown| shown.listening) else {
            return;
        };
        let (api, workspace, page) = (
            self.api.clone(),
            self.workspace_id.clone(),
            shown.page_id.clone(),
        );
        cx.spawn(async move |this, cx| {
            let read = {
                let page = page.clone();
                cx.background_executor()
                    .spawn(async move { api.page_channel(&workspace, &page, Some(1)) })
                    .await
            };
            this.update(cx, |chat, _| {
                if let Some(shown) = chat
                    .page_shown
                    .as_mut()
                    .filter(|shown| shown.page_id == page)
                    && let Ok(read) = read
                {
                    shown.listening = shown.listening && read.readable;
                }
            })
            .ok();
        })
        .detach();
    }

    /// A channel changed: the page shown of it, if any, is opened again at
    /// its new version, or goes back to the messages if it's gone.
    pub(super) fn page_channel_changed(
        &mut self,
        channel: &Channel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Someone left it, say: whether the page may still read it.
        if self
            .page_shown
            .as_ref()
            .is_some_and(|shown| shown.channel_id == channel.id)
        {
            self.check_page_listening(cx);
        }
        let Some(shown) = self.page_shown.as_mut() else {
            return;
        };
        if shown.channel_id != channel.id {
            return;
        }
        match channel.pages.iter().find(|page| page.id == shown.page_id) {
            // Removed: back to the list of those left, if any are, found
            // by nothing typed before.
            None => {
                self.page_shown = None;
                if !channel.pages.is_empty() {
                    self.sites_shown = Some(channel.id.clone());
                    self.sites_filter
                        .update(cx, |input, cx| input.take_text(window, cx));
                }
                cx.notify();
            }
            Some(tab) if tab.version != shown.version => {
                shown.version = tab.version;
                shown.versions = None;
                shown.asks = None;
                self.open_shown_page(cx);
                self.load_page_asks(cx);
            }
            // Published or unpublished, here or by someone else, at
            // whichever address: its public address, asked for, or gone.
            Some(tab)
                if tab.published.as_ref().map(|published| &published.id)
                    != shown.public_id.as_ref() =>
            {
                shown.public_url = None;
                shown.public_id = None;
                if tab.published.is_some() {
                    self.open_shown_page(cx);
                }
                cx.notify();
            }
            Some(_) => {}
        }
    }

    /// One of a page's values changed: the page hears, if it's the one
    /// open, to draw again.
    pub(super) fn page_data_changed(
        &self,
        page_id: &str,
        key: String,
        value: serde_json::Value,
        updated_by: String,
        updated_at_ms: i64,
    ) {
        if self
            .page_shown
            .as_ref()
            .is_none_or(|shown| shown.page_id != page_id)
        {
            return;
        }
        self.tell_page(serde_json::json!({
            "event": "data",
            "change": { "key": key, "value": value, "updated_by": updated_by, "updated_at_ms": updated_at_ms },
        }));
    }

    /// Tells the page in the view something, as its `.yaklet/page.js`
    /// hears: an answer, or news.
    fn tell_page(&self, mut said: serde_json::Value) {
        said["yaklet"] = serde_json::json!(1);
        let Some(shown) = self.page_shown.as_ref() else {
            return;
        };
        let view = self.page_web.view.borrow();
        let Some((_, view)) = view.as_ref() else {
            return;
        };
        // Only the page shown, should another's address be in the view.
        if view
            .url()
            .ok()
            .and_then(|at| page_of_address(&at))
            .is_none_or(|at| at != shown.page_id)
        {
            return;
        }
        // As a string, read as JSON there: a value is data, never code.
        let said = serde_json::to_string(&said.to_string()).unwrap_or_default();
        let _ = view.evaluate_script(&format!(
            "window.__yakletHear && window.__yakletHear(JSON.parse({said}))"
        ));
    }

    /// Asks for an address for the page shown, at its version, and asks
    /// again before it runs out, or after a while if it couldn't. Each
    /// opening stops the renewals of those before it.
    fn open_shown_page(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.page_shown.as_mut() else {
            return;
        };
        shown.opening += 1;
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        let (page_id, version, opening) = (shown.page_id.clone(), shown.version, shown.opening);
        let asked = page_id.clone();
        let current = move |chat: &Chat| {
            chat.page_shown.as_ref().is_some_and(|shown| {
                shown.page_id == page_id && shown.version == version && shown.opening == opening
            })
        };
        cx.spawn(async move |this, cx| {
            let opened = cx
                .background_executor()
                .spawn(async move { api.open_page(&workspace, &asked) })
                .await;
            let wait = this
                .update(cx, |chat, cx| {
                    if !current(chat) {
                        return None;
                    }
                    let shown = chat.page_shown.as_mut()?;
                    let wait = match opened {
                        Ok(open) => {
                            if shown.loaded.as_ref().is_none_or(|(at, _)| *at != version) {
                                shown.loaded = Some((version, open.url.clone()));
                            }
                            shown.url = Some(open.url);
                            shown.public_id = open.published_url.as_deref().and_then(publish_id_of);
                            shown.public_url = open.published_url;
                            shown.expires_at_ms = open.expires_at_ms;
                            shown.problem = None;
                            (open.expires_at_ms - now_ms() - 5 * 60_000).max(60_000)
                        }
                        // Tried again in a while: offline, or the server's busy.
                        Err(problem) => {
                            shown.problem = Some(problem);
                            30_000
                        }
                    };
                    cx.notify();
                    Some(Duration::from_millis(wait as u64))
                })
                .ok()
                .flatten();
            let Some(wait) = wait else {
                return;
            };
            cx.background_executor().timer(wait).await;
            this.update(cx, |chat, cx| {
                if current(chat) {
                    chat.open_shown_page(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// What the page shown asks of the vault, for the version it's at.
    fn load_page_asks(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.page_shown.as_ref() else {
            return;
        };
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        let (page, version) = (shown.page_id.clone(), shown.version);
        cx.spawn(async move |this, cx| {
            let asked = {
                let page = page.clone();
                cx.background_executor()
                    .spawn(async move { api.page_asks(&workspace, &page) })
                    .await
            };
            this.update(cx, |chat, cx| {
                if let Some(shown) = chat
                    .page_shown
                    .as_mut()
                    .filter(|shown| shown.page_id == page && shown.version == version)
                    && let Ok(asks) = asked
                {
                    shown.asks = Some(asks);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Allows what the page shown asks of the vault, or takes it away.
    fn allow_shown_page(&mut self, allow: Option<u32>, cx: &mut Context<Self>) {
        let Some(shown) = self.page_shown.as_ref() else {
            return;
        };
        let (api, workspace, page) = (
            self.api.clone(),
            self.workspace_id.clone(),
            shown.page_id.clone(),
        );
        cx.spawn(async move |this, cx| {
            let done = {
                let page = page.clone();
                cx.background_executor()
                    .spawn(async move { api.allow_page_asks(&workspace, &page, allow) })
                    .await
            };
            this.update(cx, |chat, cx| {
                match done {
                    Ok(()) => chat.load_page_asks(cx),
                    Err(problem) => {
                        if let Some(shown) = chat
                            .page_shown
                            .as_mut()
                            .filter(|shown| shown.page_id == page)
                        {
                            shown.problem = Some(problem);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Takes the keyboard back from the page whenever the window's own
    /// focus moves (to the search box, say), as the page would otherwise
    /// go on getting the keys.
    pub(super) fn page_keyboard_follows(&self, window: &Window, cx: &gpui::App) {
        let focused = window.focused(cx);
        if *self.page_web.focus_seen.borrow() != focused {
            *self.page_web.focus_seen.borrow_mut() = focused;
            self.page_web.keyboard_back();
        }
    }

    /// The tabs under a channel's name: its messages, its sites, and the
    /// site last opened there, to go back to in one click. However many
    /// sites a channel has, that's three tabs at most: the rest are in the
    /// list "Sites" opens.
    pub(super) fn render_page_tabs(
        &self,
        channel: &Channel,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if channel.pages.is_empty() {
            return None;
        }
        let open = self.page_for_channel(channel).map(|page| page.id.clone());
        let listing = open.is_none() && self.sites_shown.as_deref() == Some(channel.id.as_str());
        let recent = self
            .recent_sites
            .get(&channel.id)
            .and_then(|id| channel.pages.iter().find(|page| &page.id == id));
        let tab = |id: &'static str, chosen: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(6.))
                .whitespace_nowrap()
                .px(px(12.))
                .py(px(7.))
                .border_b_2()
                .border_color(if chosen { rgb(BLUE) } else { rgba(0x00000000) })
                .text_color(rgb(if chosen { INK } else { INK_SOFT }))
                .when(chosen, |tab| tab.font_weight(FontWeight::SEMIBOLD))
                .cursor_pointer()
                .hover(|style| style.text_color(rgb(INK)))
        };
        let count = channel.pages.len();
        let row = div()
            .flex_none()
            .flex()
            .px(px(12.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                tab("page-tab-messages", open.is_none() && !listing)
                    .flex_none()
                    .on_click(cx.listener(|chat, _, window, cx| chat.show_messages(window, cx)))
                    .child("Messages"),
            )
            .child(
                tab("page-tab-sites", listing)
                    .flex_none()
                    .on_click(cx.listener(|chat, _, window, cx| chat.show_sites(window, cx)))
                    .child("Sites")
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(rgb(INK_SOFT))
                            .child(count.to_string()),
                    ),
            )
            .children(recent.map(|site| {
                let id = site.id.clone();
                // A long name gives way: it's in full in the list.
                tab("page-tab-recent", open.as_deref() == Some(site.id.as_str()))
                    .min_w_0()
                    .max_w(px(280.))
                    .on_click(
                        cx.listener(move |chat, _, _, cx| chat.show_page(Some(id.clone()), cx)),
                    )
                    .child(icon("globe", 14.).text_color(rgb(INK_SOFT)))
                    .child(div().min_w_0().truncate().child(site.title.clone()))
            }));
        Some(row.into_any_element())
    }

    /// The channel's sites, newest first, in place of its messages, while
    /// "Sites" is chosen: each with who changed it last and when, and
    /// whether it's published. With many, a box finds one by name.
    pub(super) fn render_site_list(
        &self,
        channel: &Channel,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.sites_shown.as_deref() != Some(channel.id.as_str()) || channel.pages.is_empty() {
            return None;
        }
        let searched = channel.pages.len() > SITES_SEARCHED_PAST;
        let sites = self.sites_listed(channel, cx);
        let rows: Vec<_> = sites
            .iter()
            .map(|site| {
                let id = site.id.clone();
                let said = format!(
                    "Version {}, by {}, {}",
                    site.version,
                    self.name(&site.updated_by),
                    local(site.updated_at_ms).strftime("%b %-d, %-I:%M %p")
                );
                div()
                    .id(ElementId::Name(format!("site-{}", site.id).into()))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(9.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|row| row.bg(rgb(BLUE_TINT)))
                    .active(|row| row.bg(rgb(BLUE_WASH)))
                    .on_click(
                        cx.listener(move |chat, _, _, cx| chat.show_page(Some(id.clone()), cx)),
                    )
                    .child(
                        div()
                            .size(px(32.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.))
                            .bg(rgb(BLUE_WASH))
                            .child(icon("globe", 16.).text_color(rgb(BLUE))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            // The name in full: it's how one's told from
                            // another.
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(INK))
                                    .child(site.title.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(rgb(INK_SOFT))
                                    .child(said),
                            ),
                    )
                    .when(site.published.is_some(), |row| {
                        row.child(
                            div()
                                .flex_none()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .bg(rgb(BLUE_WASH))
                                .text_size(px(12.))
                                .text_color(rgb(BLUE_DEEP))
                                .child("Published"),
                        )
                    })
            })
            .collect();
        let count = channel.pages.len();
        Some(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .track_focus(&self.pane_focus)
                .child(
                    div()
                        .flex_none()
                        .px(px(16.))
                        .pt(px(12.))
                        .pb(px(6.))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .when(searched, |top| top.child(field(&self.sites_filter)))
                        .child(div().text_size(px(13.)).text_color(rgb(INK_SOFT)).child(
                            if count == 1 {
                                "1 site".to_string()
                            } else {
                                format!("{count} sites, the newest first")
                            },
                        )),
                )
                .child(
                    div()
                        .id("sites-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.sites_scroll)
                        .px(px(8.))
                        .pb(px(12.))
                        .children(rows)
                        .when(sites.is_empty(), |list| {
                            list.child(
                                div()
                                    .px(px(12.))
                                    .py(px(8.))
                                    .text_color(rgb(INK_SOFT))
                                    .child("No site’s name has that in it."),
                            )
                        }),
                )
                // The window's problem, shown in the message box's place
                // otherwise, which the list takes.
                .children(self.problem.clone().map(|problem| {
                    div()
                        .flex_none()
                        .px(px(16.))
                        .py(px(8.))
                        .bg(rgb(CORAL_WASH))
                        .text_color(rgb(CORAL))
                        .child(problem)
                }))
                .into_any_element(),
        )
    }

    /// A page, where the channel's messages go: a bar saying which version
    /// it's at, and the page itself.
    pub(super) fn render_page(
        &self,
        channel: &Channel,
        page: &PageTab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(shown) = self.page_shown.as_ref() else {
            return div().flex_1().into_any_element();
        };
        let who = self.name(&page.updated_by);
        let made_by_me = self.me.as_deref() == Some(page.created_by.as_str())
            || self.is_my_agent(&page.created_by);
        let may_remove =
            !self.guest && !channel.archived && (made_by_me || self.role.manages_people());
        let writable = !channel.archived && !self.guest;
        let page_id = page.id.clone();
        let mut bar = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(16.))
            .py(px(6.))
            .border_b_1()
            .border_color(rgb(LINE))
            .text_size(px(13.))
            .text_color(rgb(INK_SOFT))
            .child(div().flex_1().min_w_0().truncate().child(format!(
                "Version {}, by {who}, {}",
                page.version,
                local(page.updated_at_ms).strftime("%b %-d, %-I:%M %p")
            )));
        if let Some(url) = shown.url.clone() {
            bar = bar.child(
                link_button("page-open-browser", "Open in the browser")
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))),
            );
        }
        if let (Some(public), Some(published)) = (shown.public_url.clone(), page.published.as_ref())
        {
            let label = if published.version == page.version {
                "Public".to_string()
            } else {
                format!("Public: version {}", published.version)
            };
            bar = bar.child(
                link_button("page-public", label)
                    .text_color(rgb(MINT))
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&public))),
            );
        }
        let manages = !self.guest && self.role.manages_people();
        let may_publish = writable && manages;
        // Taking it away only shows it to fewer: whoever can change it, too,
        // and owners and admins even in an archived channel.
        let may_unpublish = manages || writable;
        let newer = page
            .published
            .as_ref()
            .is_none_or(|published| published.version != page.version);
        if may_publish && shown.publishing {
            bar = bar
                .child(div().text_color(rgb(INK)).child(format!(
                    "Anyone with its address sees version {}?",
                    page.version
                )))
                .child(
                    link_button("page-publish-yes", "Publish").on_click(cx.listener({
                        let page_id = page_id.clone();
                        move |chat, _, _, cx| chat.publish_shown_page(&page_id, true, cx)
                    })),
                )
                .child(
                    link_button("page-publish-no", "Not now").on_click(cx.listener(
                        |chat, _, _, cx| {
                            if let Some(shown) = chat.page_shown.as_mut() {
                                shown.publishing = false;
                            }
                            cx.notify();
                        },
                    )),
                );
        } else if may_publish && newer {
            let label = if page.published.is_some() {
                format!("Publish version {}", page.version)
            } else {
                "Publish".to_string()
            };
            bar = bar.child(link_button("page-publish", label).on_click(cx.listener(
                |chat, _, _, cx| {
                    if let Some(shown) = chat.page_shown.as_mut() {
                        shown.publishing = true;
                    }
                    cx.notify();
                },
            )));
        }
        if may_unpublish && page.published.is_some() && !shown.publishing {
            bar = bar.child(
                link_button("page-unpublish", "Unpublish").on_click(cx.listener({
                    let page_id = page_id.clone();
                    move |chat, _, _, cx| chat.publish_shown_page(&page_id, false, cx)
                })),
            );
        }
        bar = bar.child(
            link_button(
                "page-versions",
                if shown.versions.is_some() {
                    "Hide versions"
                } else {
                    "Versions"
                },
            )
            .on_click(cx.listener({
                let page_id = page_id.clone();
                move |chat, _, _, cx| chat.toggle_page_versions(&page_id, cx)
            })),
        );
        if may_remove && shown.removing {
            bar = bar
                .child(
                    div()
                        .text_color(rgb(INK))
                        .child("Remove it for everyone here?"),
                )
                .child(
                    link_button("page-remove-yes", "Remove")
                        .text_color(rgb(CORAL))
                        .on_click(cx.listener({
                            let page_id = page_id.clone();
                            move |chat, _, _, cx| chat.remove_shown_page(&page_id, cx)
                        })),
                )
                .child(
                    link_button("page-remove-no", "Keep it").on_click(cx.listener(
                        |chat, _, _, cx| {
                            if let Some(shown) = chat.page_shown.as_mut() {
                                shown.removing = false;
                            }
                            cx.notify();
                        },
                    )),
                );
        } else if may_remove {
            bar = bar.child(
                link_button("page-remove", "Remove")
                    .text_color(rgb(CORAL))
                    .on_click(cx.listener(|chat, _, _, cx| {
                        if let Some(shown) = chat.page_shown.as_mut() {
                            shown.removing = true;
                        }
                        cx.notify();
                    })),
            );
        }
        let versions = shown.versions.as_ref().map(|versions| {
            let mut list = div()
                .id("page-versions-list")
                .flex_none()
                .max_h(px(220.))
                .overflow_y_scroll()
                .px(px(16.))
                .py(px(4.))
                .border_b_1()
                .border_color(rgb(LINE))
                .text_size(px(13.));
            for kept in versions {
                let row = div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .py(px(3.))
                    .child(
                        div()
                            .w(px(80.))
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Version {}", kept.version)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(INK_SOFT))
                            .child(format!(
                                "{}, {}{}",
                                self.name(&kept.made_by),
                                local(kept.made_at_ms).strftime("%b %-d, %-I:%M %p"),
                                if kept.note.is_empty() {
                                    String::new()
                                } else {
                                    format!(" · {}", kept.note)
                                }
                            )),
                    );
                let row = if kept.version == page.version {
                    row.child(div().text_color(rgb(INK_SOFT)).child("Now"))
                } else if writable {
                    let (page_id, version) = (page_id.clone(), kept.version);
                    row.child(
                        link_button(
                            ElementId::Name(format!("page-restore-{version}").into()),
                            "Go back to this",
                        )
                        .on_click(cx.listener(move |chat, _, _, cx| {
                            chat.restore_shown_page(&page_id, version, cx)
                        })),
                    )
                } else {
                    row
                };
                list = list.child(row);
            }
            list
        });
        // What it asks of the vault: allowed, or for an owner or admin to
        // allow.
        let asks = shown
            .asks
            .as_ref()
            .filter(|asks| !asks.asks.is_empty())
            .map(|asks| {
                let what = asks
                    .asks
                    .iter()
                    .map(|ask| {
                        let host = url::Url::parse(&ask.url)
                            .ok()
                            .and_then(|url| url.host_str().map(str::to_string))
                            .unwrap_or_default();
                        let place = match (&ask.header, &ask.query) {
                            (Some(header), _) => format!("in its {header} header"),
                            (_, Some(query)) => format!("as its {query} parameter"),
                            _ => String::new(),
                        };
                        format!(
                            "{} to {host}: {} ({}), {place}",
                            ask.secret,
                            ask.url,
                            ask.methods.join(", ")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                let said = if asks.allowed {
                    format!(
                        "Uses {what}, allowed by {}.",
                        self.name(asks.allowed_by.as_deref().unwrap_or_default())
                    )
                } else if let Some(version) = asks.allowed_version {
                    format!("Asks to use {what}: allowed for version {version}, and changed since.")
                } else {
                    format!("Asks to use {what}: not allowed yet.")
                };
                let mut line = div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .px(px(16.))
                    .py(px(6.))
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(BLUE_TINT))
                    .text_size(px(13.))
                    .child(
                        div().flex_1().min_w_0().child(said).children(
                            asks.problems
                                .iter()
                                .map(|problem| div().text_color(rgb(CORAL)).child(problem.clone())),
                        ),
                    );
                let manages = !self.guest && self.role.manages_people();
                if manages && writable && !asks.allowed && asks.problems.is_empty() {
                    let version = asks.version;
                    line = line.child(link_button("page-asks-allow", "Allow").on_click(
                        cx.listener(move |chat, _, _, cx| chat.allow_shown_page(Some(version), cx)),
                    ));
                }
                if manages && asks.allowed_by.is_some() {
                    line = line.child(
                        link_button("page-asks-forbid", "Take back")
                            .text_color(rgb(CORAL))
                            .on_click(
                                cx.listener(|chat, _, _, cx| chat.allow_shown_page(None, cx)),
                            ),
                    );
                }
                line
            });
        // The page's problem, or the window's (shown in the message box's
        // place otherwise, which a page takes).
        let problem = shown
            .problem
            .clone()
            .or_else(|| self.problem.clone())
            .map(|problem| {
                div()
                    .flex_none()
                    .px(px(16.))
                    .py(px(8.))
                    .bg(rgb(CORAL_WASH))
                    .text_color(rgb(CORAL))
                    .child(problem)
            });
        let body = match shown.loaded.clone() {
            Some((_, url)) => self.page_surface(url).into_any_element(),
            None if shown.problem.is_none() => div()
                .flex_1()
                .p(px(16.))
                .text_color(rgb(INK_SOFT))
                .child(format!("Opening {}…", page.title))
                .into_any_element(),
            None => div().flex_1().into_any_element(),
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(bar)
            .children(asks)
            .children(versions)
            .children(problem)
            .child(body)
            .into_any_element()
    }

    /// Where the page's view goes: placed there as the window's drawn, or
    /// made the first time, and hidden while something's open over it.
    fn page_surface(&self, url: String) -> impl IntoElement {
        self.surface(url, self.page_web.clone(), None)
    }
    pub(super) fn workspace_surface(&self) -> impl IntoElement {
        self.surface(
            self.desktop_url.clone(),
            self.desktop_web.clone(),
            Some(self.api.clone()),
        )
    }
    fn surface(&self, url: String, web: Rc<PageWeb>, desktop: Option<Api>) -> impl IntoElement {
        if desktop.is_some() {
            let theme = appearance::current();
            if web.mode.replace(Some(theme)) != Some(theme)
                && let Some((_, view)) = web.view.borrow().as_ref()
            {
                let _=view.evaluate_script(&format!("localStorage.setItem('yaklet.appearance', '{}'); window.dispatchEvent(new Event('storage'));",theme.key()));
            }
        }
        let keyboard = web.clone();
        web.shown_in.set(self.frame);
        let asks = web.asks.borrow().clone();
        let covered = self.profile_card.is_some()
            || self.picker.is_some()
            || self.dropdown.is_some()
            || self.sidebar_menu.is_some()
            || self.pause_menu
            || self.people_open
            || self.preview.is_some()
            || self.file_view.is_some();
        // Covered, the keyboard comes back at once, whether or not the
        // window's drawn again soon: a hidden view would keep it, for
        // nothing.
        if covered {
            web.keyboard_back();
        }
        canvas(
            move |bounds, window, _| {
                let rect = wry::Rect {
                    position: wry::dpi::LogicalPosition::new(
                        f64::from(f32::from(bounds.origin.x)),
                        f64::from(f32::from(bounds.origin.y)),
                    )
                    .into(),
                    size: wry::dpi::LogicalSize::new(
                        f64::from(f32::from(bounds.size.width)),
                        f64::from(f32::from(bounds.size.height)),
                    )
                    .into(),
                };
                let placed = (
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                    f32::from(bounds.size.height),
                    !covered,
                );
                let mut view = web.view.borrow_mut();
                match view.as_mut() {
                    Some((shown, webview)) => {
                        if *shown != url {
                            let _ = webview.load_url(&url);
                            *shown = url;
                        }
                        if web.placed.get() != Some(placed) {
                            // Covered, the keyboard comes back first: a
                            // hidden view would keep it, for nothing.
                            if covered {
                                let _ = webview.focus_parent();
                            }
                            let _ = webview.set_bounds(rect);
                            let _ = webview.set_visible(!covered);
                            web.placed.set(Some(placed));
                        }
                    }
                    None => match if let Some(api) = desktop.as_ref() {
                        desktop::window_view(api, &url, rect, !covered, window)
                    } else {
                        page_webview(&url, rect, !covered, window, asks.clone())
                    } {
                        Ok(webview) => {
                            web.placed.set(Some(placed));
                            web.window.set(Some(window.window_handle()));
                            *view = Some((url, webview));
                        }
                        Err(problem) => eprintln!("a page's view: {problem}"),
                    },
                }
            },
            // A press anywhere in the window but on the page (which the
            // window doesn't see) takes the keyboard back from it, whatever
            // it's on.
            move |_, _, window, _| {
                let web = keyboard.clone();
                window.on_mouse_event(move |_: &MouseDownEvent, phase, _, _| {
                    if phase == DispatchPhase::Capture {
                        web.keyboard_back();
                    }
                });
            },
        )
        .flex_1()
        .min_h_0()
        .w_full()
    }

    /// Lets go of the page's view if no page is shown in this frame, as
    /// it's built: one not shown would otherwise stay over the window. The
    /// window has the keyboard back.
    pub(super) fn let_go_of_page_view(&mut self) {
        if self.desktop_web.shown_in.get() != self.frame {
            if let Some((_, view)) = self.desktop_web.view.borrow_mut().take() {
                let _ = view.focus_parent();
                let _ = view.set_visible(false);
            }
            self.desktop_web.placed.set(None);
        }
        if self.page_web.shown_in.get() == self.frame {
            return;
        }
        if let Some((_, view)) = self.page_web.view.borrow_mut().take() {
            let _ = view.focus_parent();
            let _ = view.set_visible(false);
        }
        self.page_web.placed.set(None);
        // Made again later, it loads the page by its newest address: the
        // one it was loaded by may have run out.
        if let Some(shown) = self.page_shown.as_mut()
            && let Some(url) = shown.url.clone()
        {
            shown.loaded = Some((shown.version, url));
        }
    }

    fn toggle_page_versions(&mut self, page_id: &str, cx: &mut Context<Self>) {
        let Some(shown) = self.page_shown.as_mut() else {
            return;
        };
        if shown.versions.take().is_some() {
            cx.notify();
            return;
        }
        let (api, workspace, page_id) = (
            self.api.clone(),
            self.workspace_id.clone(),
            page_id.to_string(),
        );
        cx.spawn(async move |this, cx| {
            let found = {
                let page_id = page_id.clone();
                cx.background_executor()
                    .spawn(async move { api.page_versions(&workspace, &page_id) })
                    .await
            };
            this.update(cx, |chat, cx| {
                if let Some(shown) = chat
                    .page_shown
                    .as_mut()
                    .filter(|shown| shown.page_id == page_id)
                {
                    match found {
                        Ok(versions) => shown.versions = Some(versions),
                        Err(problem) => shown.problem = Some(problem),
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn restore_shown_page(&mut self, page_id: &str, version: u32, cx: &mut Context<Self>) {
        self.page_change(page_id, cx, move |api, workspace, page_id| {
            api.restore_page(workspace, page_id, version).map(|_| ())
        });
    }

    /// Publishes the page shown, or takes its public address away.
    fn publish_shown_page(&mut self, page_id: &str, publish: bool, cx: &mut Context<Self>) {
        let Some(shown) = self.page_shown.as_mut() else {
            return;
        };
        shown.publishing = false;
        let (api, workspace, page) = (
            self.api.clone(),
            self.workspace_id.clone(),
            page_id.to_string(),
        );
        cx.spawn(async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn({
                    let page = page.clone();
                    async move {
                        if publish {
                            api.publish_page(&workspace, &page).map(Some)
                        } else {
                            api.unpublish_page(&workspace, &page).map(|_| None)
                        }
                    }
                })
                .await;
            this.update(cx, |chat, cx| {
                if let Some(shown) = chat
                    .page_shown
                    .as_mut()
                    .filter(|shown| shown.page_id == page)
                {
                    match done {
                        Ok(public) => {
                            shown.public_id = public.as_deref().and_then(publish_id_of);
                            shown.public_url = public;
                        }
                        Err(problem) => shown.problem = Some(problem),
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn remove_shown_page(&mut self, page_id: &str, cx: &mut Context<Self>) {
        self.page_change(page_id, cx, |api, workspace, page_id| {
            api.remove_page(workspace, page_id)
        });
    }

    /// Changes the page shown on the server, which tells everyone, this
    /// window too.
    fn page_change(
        &mut self,
        page_id: &str,
        cx: &mut Context<Self>,
        work: impl FnOnce(&Api, &str, &str) -> api::Result<()> + Send + 'static,
    ) {
        let Some(shown) = self.page_shown.as_mut() else {
            return;
        };
        if shown.busy {
            return;
        }
        shown.busy = true;
        shown.versions = None;
        let (api, workspace, page_id) = (
            self.api.clone(),
            self.workspace_id.clone(),
            page_id.to_string(),
        );
        cx.spawn(async move |this, cx| {
            let done = {
                let page_id = page_id.clone();
                cx.background_executor()
                    .spawn(async move { work(&api, &workspace, &page_id) })
                    .await
            };
            this.update(cx, |chat, cx| {
                if let Some(shown) = chat
                    .page_shown
                    .as_mut()
                    .filter(|shown| shown.page_id == page_id)
                {
                    shown.busy = false;
                    if let Err(problem) = done {
                        shown.problem = Some(problem);
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

/// A WebKit view for a page at `url`, in the window, at `rect`: keeping
/// A channel's sites the list shows: those whose name has every word of
/// `wanted` in it, the newest (the one changed last) first.
fn sites_in_order<'a>(pages: &'a [PageTab], wanted: &str) -> Vec<&'a PageTab> {
    let wanted = wanted.trim().to_lowercase();
    let words: Vec<&str> = wanted.split_whitespace().collect();
    let mut sites: Vec<&PageTab> = pages
        .iter()
        .filter(|site| {
            let title = site.title.to_lowercase();
            words.iter().all(|word| title.contains(word))
        })
        .collect();
    sites.sort_by_key(|site| std::cmp::Reverse(site.updated_at_ms));
    sites
}

/// nothing, never given the camera, microphone or the like, moving only
/// within pages' addresses where it is, and opening in the browser only
/// what a click on a link asks to.
fn page_webview(
    url: &str,
    rect: wry::Rect,
    visible: bool,
    window: &Window,
    asks: Option<async_channel::Sender<(String, String)>>,
) -> Result<wry::WebView, String> {
    use wry::WebViewBuilderExtDarwin;
    let pages = pages_root(url).ok_or_else(|| format!("{url} isn't a page's address"))?;
    let links = links_script(pages.as_str());
    let heard = pages.clone();
    let view = wry::WebViewBuilder::new()
        .with_bounds(rect)
        .with_visible(visible)
        // Made while the app's elsewhere, it doesn't bring it forward.
        .with_focused(false)
        .with_incognito(true)
        // Files dropped on it go nowhere: not to the page.
        .with_drag_drop_handler(|_| true)
        // A link's force-click preview would load it here, past the rules.
        .with_allow_link_preview(false)
        .with_devtools(false)
        .with_accept_first_mouse(true)
        .with_background_color((255, 255, 255, 255))
        .with_permission_handler(|_| wry::PermissionResponse::Deny)
        .with_initialization_script_for_main_only(links, false)
        .with_navigation_handler(move |to| page_may_load(&pages, &to))
        // A page's questions, only from pages' addresses, for the window to
        // answer; past what's waiting, dropped.
        .with_ipc_handler(move |request| {
            let from = request.uri().to_string();
            if page_may_load(&heard, &from)
                && request.body().len() <= PAGE_ASK_MOST
                && let Some(asks) = asks.as_ref()
            {
                let _ = asks.try_send((from, request.into_body()));
            }
        })
        // WebKit asks only for a window a click (or a key press) opens.
        .with_new_window_req_handler(|to, _| {
            if let Some(to) = page_may_open(&to, now_ms(), &LAST_OPENED_MS)
                && let Ok(mut opening) = std::process::Command::new("/usr/bin/open").arg(to).spawn()
            {
                // Waited for, so it doesn't linger.
                std::thread::spawn(move || opening.wait());
            }
            wry::NewWindowResponse::Deny
        })
        .build_as_child(window)
        .map_err(|error| error.to_string())?;
    // WebKit on a Mac lets a page's scripts open windows by themselves
    // unless told not to; told, it asks only for one a click opens. Told
    // before the page loads.
    #[cfg(target_os = "macos")]
    {
        use wry::WebViewExtMacOS;
        // Nor take over the screen, in full screen or picture in picture,
        // where it could look like anything.
        unsafe {
            let preferences = view.webview().configuration().preferences();
            preferences.setJavaScriptCanOpenWindowsAutomatically(false);
            preferences.setElementFullscreenEnabled(false);
            let no: *mut objc2::runtime::AnyObject =
                objc2::msg_send![objc2::class!(NSNumber), numberWithBool: false];
            let key = objc2_foundation::NSString::from_str("allowsPictureInPictureMediaPlayback");
            let _: () = objc2::msg_send![&*preferences, setValue: no, forKey: &*key];
        }
    }
    view.load_url(url).map_err(|error| error.to_string())?;
    Ok(view)
}

/// The page an address of one is for: the page in its token,
/// `/p/{workspace}.{page}.{version}.{expires}.{signature}/…`.
fn page_of_address(address: &str) -> Option<String> {
    let address = url::Url::parse(address).ok()?;
    let mut path = address.path_segments()?;
    if path.next()? != "p" {
        return None;
    }
    let page = path.next()?.split('.').nth(1)?;
    (!page.is_empty()
        && page
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    .then(|| page.to_string())
}

/// The id of a public address, `…/s/{id}/`.
fn publish_id_of(address: &str) -> Option<String> {
    let address = url::Url::parse(address).ok()?;
    let mut path = address.path_segments()?;
    (path.next()? == "s")
        .then(|| path.next().map(str::to_string))
        .flatten()
}

/// An answer, as the page reads it.
fn to_value(answer: impl serde::Serialize) -> api::Result<serde_json::Value> {
    serde_json::to_value(answer).map_err(|error| error.to_string())
}

/// Where pages' addresses start, on the site a page's address is on (the
/// server's, or the pages' own, `PAGES_URL`): `{its origin}/p/`.
fn pages_root(page: &str) -> Option<url::Url> {
    let page = url::Url::parse(page).ok()?;
    if !matches!(page.scheme(), "http" | "https") {
        return None;
    }
    // Up to its `/p/`, under any path the server's address has.
    let at = page.path().find("/p/")?;
    url::Url::parse(&format!(
        "{}{}",
        page.origin().ascii_serialization(),
        &page.path()[..at + 3]
    ))
    .ok()
}

/// Whether a page's view may go to `to`, in it or in a frame in it: one of
/// pages' addresses (under `pages`, as a browser reads it, with `..` and
/// the like resolved), or a blank frame. Nowhere else: what it links to
/// opens in the browser instead, by `links_script`, and nothing it does by
/// itself leaves.
fn page_may_load(pages: &url::Url, to: &str) -> bool {
    if to == "about:blank" || to == "about:srcdoc" {
        return true;
    }
    let Ok(to) = url::Url::parse(to) else {
        return false;
    };
    to.scheme() == pages.scheme()
        && to.host() == pages.host()
        && to.port_or_known_default() == pages.port_or_known_default()
        && to.username().is_empty()
        && to.password().is_none()
        && to.path().starts_with(pages.path())
}

/// When a page last opened something in the browser, so it can't open
/// many at once.
static LAST_OPENED_MS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// What to open in the browser for a window a page asks for at `now`, as a
/// click on a link does: a web address (http or https, as written out
/// again, nothing else a page might name), and no more than one a second
/// since the `last`.
fn page_may_open(to: &str, now: i64, last: &std::sync::atomic::AtomicI64) -> Option<String> {
    let to = url::Url::parse(to).ok()?;
    if !matches!(to.scheme(), "http" | "https") {
        return None;
    }
    let before = last.load(std::sync::atomic::Ordering::Relaxed);
    if now.abs_diff(before) < 1000 {
        return None;
    }
    last.store(now, std::sync::atomic::Ordering::Relaxed);
    Some(to.to_string())
}

/// Run in a page and its frames: a click on a link to another site opens
/// it as a new window, which comes to the app as one (and so opens in the
/// browser), rather than taking the view there, which it may not. A link
/// the page handles itself is left to it.
fn links_script(pages: &str) -> String {
    let pages = serde_json::to_string(pages).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(() => {{
  const pages = {pages};
  // Seen first (so a page stopping the click doesn't stop this), and
  // through shadow roots.
  addEventListener("click", (event) => {{
    if (event.defaultPrevented || event.button !== 0) return;
    const link = event.composedPath().find((at) => at instanceof Element && at.matches("a[href]"));
    if (!link || typeof link.href !== "string") return;
    let to;
    try {{ to = new URL(link.href, location.href); }} catch {{ return; }}
    if ((to.protocol !== "http:" && to.protocol !== "https:") || to.href.startsWith(pages)) return;
    event.preventDefault();
    open(to.href, "_blank", "noopener");
  }}, true);
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn pages() -> url::Url {
        pages_root("http://localhost:8788/p/ws.page.1.2.sig/").unwrap()
    }

    fn site(id: &str, title: &str, updated_at_ms: i64) -> PageTab {
        PageTab {
            id: id.to_string(),
            title: title.to_string(),
            version: 1,
            created_by: "u".to_string(),
            updated_by: "u".to_string(),
            updated_at_ms,
            published: None,
        }
    }

    #[test]
    fn sites_are_listed_newest_first_and_found_by_every_word() {
        let all = [
            site("a", "Q3 revenue dashboard", 10),
            site("b", "Bug triage board", 30),
            site("c", "Lunch poll", 20),
            site("d", "لوحة المبيعات", 40),
        ];
        let ids = |wanted: &str| -> Vec<String> {
            sites_in_order(&all, wanted)
                .iter()
                .map(|site| site.id.clone())
                .collect()
        };
        assert_eq!(ids(""), ["d", "b", "c", "a"]);
        assert_eq!(ids("  "), ["d", "b", "c", "a"]);
        assert_eq!(ids("BOARD"), ["b", "a"]);
        assert_eq!(ids("board q3"), ["a"]);
        assert_eq!(ids("المبيعات"), ["d"]);
        assert!(ids("nothing").is_empty());
    }

    #[test]
    fn questions_are_from_the_page_their_address_names() {
        assert_eq!(
            page_of_address("http://localhost:8788/p/dev-team.0a1b2c.3.1800.sig/").as_deref(),
            Some("0a1b2c")
        );
        assert_eq!(
            page_of_address("https://pages.example/p/w.page_1.1.2.s/docs/a.html").as_deref(),
            Some("page_1")
        );
        assert_eq!(page_of_address("http://localhost:8788/x/w.p.1.2.s/"), None);
        assert_eq!(page_of_address("http://localhost:8788/p/"), None);
        assert_eq!(page_of_address("http://localhost:8788/p/w..1.2.s/"), None);
        assert_eq!(
            page_of_address("http://localhost:8788/p/w.%2e.1.2.s/"),
            None
        );
        assert_eq!(page_of_address("about:blank"), None);
    }

    #[test]
    fn pages_live_where_their_address_is() {
        assert_eq!(pages().as_str(), "http://localhost:8788/p/");
        assert_eq!(
            pages_root("https://pages.example.com/p/ws.page.1.2.sig/css/a.css")
                .unwrap()
                .as_str(),
            "https://pages.example.com/p/"
        );
        assert_eq!(
            pages_root("https://example.com/yaklet/p/w.p.1.2.s/")
                .unwrap()
                .as_str(),
            "https://example.com/yaklet/p/"
        );
        assert!(pages_root("https://example.com/no-pages/").is_none());
        assert!(pages_root("file:///tmp/p/x/").is_none());
        assert!(pages_root("not an address").is_none());
    }

    #[test]
    fn a_page_moves_only_within_pages() {
        let pages = pages();
        for ok in [
            "http://localhost:8788/p/tok/",
            "http://localhost:8788/p/tok/about.html#top",
            "http://LOCALHOST:8788/p/tok/css/site.css?v=2",
            "about:blank",
            "about:srcdoc",
        ] {
            assert!(page_may_load(&pages, ok), "{ok}");
        }
        for refused in [
            "https://example.com/",
            "http://localhost:8788/",
            "http://localhost:8788/workspaces/dev-team/channels",
            "http://localhost:8788/p",
            "http://localhost:8788/pages/x",
            "http://localhost:8788/p/../workspaces",
            "http://localhost:8788/p/%2e%2e/workspaces",
            "http://localhost:8788/p/tok/../../dev/sign-in",
            "https://localhost:8788/p/tok/",
            "http://localhost:8789/p/tok/",
            "http://localhost/p/tok/",
            "http://localhost:8788.evil.com/p/tok/",
            "http://evil.com/p/tok/",
            "http://user:pw@localhost:8788/p/tok/",
            "http://localhost:8788@evil.com/p/tok/",
            "javascript:alert(1)",
            "data:text/html,<h1>hi</h1>",
            "blob:http://localhost:8788/1234",
            "file:///etc/passwd",
            "about:config",
            "",
            "/p/tok/",
        ] {
            assert!(!page_may_load(&pages, refused), "{refused}");
        }
    }

    #[test]
    fn only_web_addresses_open_and_not_many_at_once() {
        let last = std::sync::atomic::AtomicI64::new(0);
        assert_eq!(page_may_open("file:///etc/passwd", 1_000_000, &last), None);
        assert_eq!(page_may_open("javascript:alert(1)", 1_000_000, &last), None);
        assert_eq!(page_may_open("-a Calculator", 1_000_000, &last), None);
        assert_eq!(
            page_may_open("https://example.com/a b", 1_000_000, &last).as_deref(),
            Some("https://example.com/a%20b")
        );
        assert_eq!(
            page_may_open("https://example.com/", 1_000_500, &last),
            None
        );
        assert!(page_may_open("https://example.com/", 1_001_000, &last).is_some());
    }

    #[test]
    fn the_links_script_names_pages_safely() {
        let script = links_script("http://localhost:8788/p/");
        assert!(script.contains(r#"const pages = "http://localhost:8788/p/";"#));
        let odd = links_script("http://x/p/\";alert(1);\"");
        assert!(odd.contains(r#"const pages = "http://x/p/\";alert(1);\"";"#));
    }

    proptest! {
        /// Whatever a page asks to go to, it's let only to pages'
        /// addresses on its own server, or a blank frame.
        #[test]
        fn nothing_leaves_pages(to in ".{0,80}", path in "[a-z0-9./%_-]{0,40}", host in "[a-z0-9.-]{1,20}", port in 1u16..) {
            let pages = pages();
            for to in [
                to.clone(),
                format!("http://localhost:8788/{path}"),
                format!("http://localhost:8788/p/{path}"),
                format!("http://{host}:{port}/p/{path}"),
                format!("https://{host}/p/{path}"),
            ] {
                if page_may_load(&pages, &to) && to != "about:blank" && to != "about:srcdoc" {
                    let read = url::Url::parse(&to).unwrap();
                    prop_assert_eq!(read.origin(), pages.origin());
                    prop_assert!(read.path().starts_with("/p/"), "{}", to);
                }
            }
        }

        /// Only http and https addresses ever open, written out again.
        #[test]
        fn only_web_addresses_open(to in ".{0,80}", scheme in "[a-z]{1,10}", rest in "[ -~]{0,40}") {
            let (mut now, last) = (10_000_000, std::sync::atomic::AtomicI64::new(0));
            for to in [to.clone(), format!("{scheme}:{rest}"), format!("{scheme}://{rest}")] {
                now += 2_000;
                if let Some(opened) = page_may_open(&to, now, &last) {
                    let read = url::Url::parse(&opened).unwrap();
                    prop_assert!(matches!(read.scheme(), "http" | "https"));
                    prop_assert!(!opened.starts_with('-'));
                }
            }
        }
    }
}
