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

use yaklet_protocol::pages::{PageTab, PageVersion};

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
}

/// The WebKit view, while there is one, with the address it's at, and the
/// frame a page was last shown in: one not shown in this frame goes.
#[derive(Default)]
pub(super) struct PageWeb {
    view: RefCell<Option<(String, wry::WebView)>>,
    shown_in: Cell<u64>,
}

impl Chat {
    /// The page shown for `channel`, if one is, and it's still there.
    pub(super) fn page_for_channel<'a>(&self, channel: &'a Channel) -> Option<&'a PageTab> {
        let shown = self.page_shown.as_ref()?;
        (shown.channel_id == channel.id)
            .then(|| channel.pages.iter().find(|page| page.id == shown.page_id))
            .flatten()
    }

    /// Shows a page of the open channel, or with `None`, its messages.
    pub(super) fn show_page(&mut self, page_id: Option<String>, cx: &mut Context<Self>) {
        let Some(channel) = self.selected_channel() else {
            return;
        };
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
            })
        });
        if self.page_shown.is_some() {
            self.open_shown_page(cx);
        }
        cx.notify();
    }

    /// A channel changed: the page shown of it, if any, is opened again at
    /// its new version, or goes back to the messages if it's gone.
    pub(super) fn page_channel_changed(&mut self, channel: &Channel, cx: &mut Context<Self>) {
        let Some(shown) = self.page_shown.as_mut() else {
            return;
        };
        if shown.channel_id != channel.id {
            return;
        }
        match channel.pages.iter().find(|page| page.id == shown.page_id) {
            None => {
                self.page_shown = None;
                cx.notify();
            }
            Some(tab) if tab.version != shown.version => {
                shown.version = tab.version;
                shown.versions = None;
                self.open_shown_page(cx);
            }
            Some(_) => {}
        }
    }

    /// Asks for an address for the page shown, at its version, and asks
    /// again before it runs out.
    fn open_shown_page(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.page_shown.as_ref() else {
            return;
        };
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        let (page_id, version) = (shown.page_id.clone(), shown.version);
        cx.spawn(async move |this, cx| {
            let opened = {
                let page_id = page_id.clone();
                cx.background_executor()
                    .spawn(async move { api.open_page(&workspace, &page_id) })
                    .await
            };
            let renew_in = this
                .update(cx, |chat, cx| {
                    let shown = chat
                        .page_shown
                        .as_mut()
                        .filter(|shown| shown.page_id == page_id && shown.version == version)?;
                    let renew = match opened {
                        Ok(open) => {
                            if shown.loaded.as_ref().is_none_or(|(at, _)| *at != version) {
                                shown.loaded = Some((version, open.url.clone()));
                            }
                            shown.url = Some(open.url);
                            shown.expires_at_ms = open.expires_at_ms;
                            shown.problem = None;
                            Some(Duration::from_millis(
                                (open.expires_at_ms - now_ms() - 5 * 60_000).max(60_000) as u64,
                            ))
                        }
                        Err(problem) => {
                            shown.problem = Some(problem);
                            None
                        }
                    };
                    cx.notify();
                    renew
                })
                .ok()
                .flatten();
            let Some(wait) = renew_in else {
                return;
            };
            cx.background_executor().timer(wait).await;
            this.update(cx, |chat, cx| {
                if chat
                    .page_shown
                    .as_ref()
                    .is_some_and(|shown| shown.page_id == page_id && shown.version == version)
                {
                    chat.open_shown_page(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The tabs under a channel's name: its messages, then each page.
    pub(super) fn render_page_tabs(
        &self,
        channel: &Channel,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if channel.pages.is_empty() {
            return None;
        }
        let open = self.page_for_channel(channel).map(|page| page.id.clone());
        let tab = |id: ElementId, label: String, chosen: bool| {
            div()
                .id(id)
                .px(px(12.))
                .py(px(7.))
                .border_b_2()
                .border_color(if chosen { rgb(BLUE) } else { rgba(0x00000000) })
                .text_color(rgb(if chosen { INK } else { INK_SOFT }))
                .when(chosen, |tab| tab.font_weight(FontWeight::SEMIBOLD))
                .cursor_pointer()
                .hover(|style| style.text_color(rgb(INK)))
                .child(label)
        };
        let mut row = div()
            .flex_none()
            .flex()
            .px(px(12.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                tab(
                    "page-tab-messages".into(),
                    "Messages".to_string(),
                    open.is_none(),
                )
                .on_click(cx.listener(|chat, _, _, cx| chat.show_page(None, cx))),
            );
        for page in &channel.pages {
            let id = page.id.clone();
            row = row.child(
                tab(
                    ElementId::Name(format!("page-tab-{}", page.id).into()),
                    page.title.clone(),
                    open.as_deref() == Some(page.id.as_str()),
                )
                .on_click(cx.listener(move |chat, _, _, cx| chat.show_page(Some(id.clone()), cx))),
            );
        }
        Some(row.into_any_element())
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
        let may_remove = !self.guest && (made_by_me || self.role.manages_people());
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
                local(page.updated_at_ms).format("%b %-d, %-I:%M %p")
            )));
        if let Some(url) = shown.url.clone() {
            bar = bar.child(
                link_button("page-open-browser", "Open in the browser")
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))),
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
                                local(kept.made_at_ms).format("%b %-d, %-I:%M %p"),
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
        let problem = shown.problem.clone().map(|problem| {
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
            .children(versions)
            .children(problem)
            .child(body)
            .into_any_element()
    }

    /// Where the page's view goes: placed there as the window's drawn, or
    /// made the first time, and hidden while something's open over it.
    fn page_surface(&self, url: String) -> impl IntoElement {
        let web = self.page_web.clone();
        web.shown_in.set(self.frame);
        let covered = self.profile_card.is_some()
            || self.picker.is_some()
            || self.dropdown.is_some()
            || self.sidebar_menu.is_some()
            || self.pause_menu
            || self.people_open
            || self.preview.is_some()
            || self.file_view.is_some();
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
                let mut view = web.view.borrow_mut();
                match view.as_mut() {
                    Some((shown, webview)) => {
                        if *shown != url {
                            let _ = webview.load_url(&url);
                            *shown = url;
                        }
                        let _ = webview.set_bounds(rect);
                        let _ = webview.set_visible(!covered);
                    }
                    None => match page_webview(&url, rect, window) {
                        Ok(webview) => {
                            let _ = webview.set_visible(!covered);
                            *view = Some((url, webview));
                        }
                        Err(problem) => eprintln!("a page's view: {problem}"),
                    },
                }
            },
            |_, _, _, _| {},
        )
        .flex_1()
        .min_h_0()
        .w_full()
    }

    /// Lets go of the page's view if no page is shown in this frame, as
    /// it's built: one not shown would otherwise stay over the window. The
    /// window has the keyboard back.
    pub(super) fn let_go_of_page_view(&self) {
        if self.page_web.shown_in.get() != self.frame
            && let Some((_, view)) = self.page_web.view.borrow_mut().take()
        {
            let _ = view.set_visible(false);
            let _ = view.focus_parent();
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
/// nothing, never given the camera, microphone or the like, moving only
/// within pages' addresses where it is, and opening in the browser only
/// what a click on a link asks to.
fn page_webview(url: &str, rect: wry::Rect, window: &Window) -> Result<wry::WebView, String> {
    let pages = pages_root(url).ok_or_else(|| format!("{url} isn't a page's address"))?;
    let links = links_script(pages.as_str());
    let view = wry::WebViewBuilder::new()
        .with_bounds(rect)
        .with_incognito(true)
        .with_devtools(false)
        .with_accept_first_mouse(true)
        .with_background_color((255, 255, 255, 255))
        .with_permission_handler(|_| wry::PermissionResponse::Deny)
        .with_initialization_script_for_main_only(links, false)
        .with_navigation_handler(move |to| page_may_load(&pages, &to))
        // WebKit asks only for a window a click opens.
        .with_new_window_req_handler(|to, _| {
            if let Some(to) = page_may_open(&to, now_ms(), &LAST_OPENED_MS) {
                let _ = std::process::Command::new("/usr/bin/open").arg(to).spawn();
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
        unsafe {
            view.webview()
                .configuration()
                .preferences()
                .setJavaScriptCanOpenWindowsAutomatically(false);
        }
    }
    view.load_url(url).map_err(|error| error.to_string())?;
    Ok(view)
}

/// Where pages' addresses start, on the site a page's address is on (the
/// server's, or the pages' own, `PAGES_URL`): `{its origin}/p/`.
fn pages_root(page: &str) -> Option<url::Url> {
    let page = url::Url::parse(page).ok()?;
    if !matches!(page.scheme(), "http" | "https") {
        return None;
    }
    url::Url::parse(&format!("{}/p/", page.origin().ascii_serialization())).ok()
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
  addEventListener("click", (event) => {{
    if (event.defaultPrevented || event.button !== 0) return;
    const link = event.target instanceof Element ? event.target.closest("a[href]") : null;
    if (!link || typeof link.href !== "string") return;
    let to;
    try {{ to = new URL(link.href, location.href); }} catch {{ return; }}
    if ((to.protocol !== "http:" && to.protocol !== "https:") || to.href.startsWith(pages)) return;
    event.preventDefault();
    open(to.href, "_blank", "noopener");
  }});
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

    #[test]
    fn pages_live_where_their_address_is() {
        assert_eq!(pages().as_str(), "http://localhost:8788/p/");
        assert_eq!(
            pages_root("https://pages.example.com/p/ws.page.1.2.sig/css/a.css")
                .unwrap()
                .as_str(),
            "https://pages.example.com/p/"
        );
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
