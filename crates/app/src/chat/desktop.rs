//! Trusted first-party workspace. A separate ephemeral WebKit store for each
//! signed-in window. Never share it with channel pages or expose a JS bridge.
use super::*;
use url::Url;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tool {
    Inbox,
    Files,
    Conversation,
    Actions,
    Checklist,
    Call,
    Support,
    Workflows,
    Import,
    Usage,
}
impl Tool {
    fn name(self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Files => "library",
            Self::Conversation => "chat",
            Self::Actions => "actions",
            Self::Checklist => "checklist",
            Self::Call => "call",
            Self::Support => "support",
            Self::Workflows => "workflows",
            Self::Import => "migration",
            Self::Usage => "usage",
        }
    }
}

fn local(url: &Url) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}
fn trusted_origin(server: &str, configured: Option<&str>) -> Option<Url> {
    let api = Url::parse(server).ok()?;
    let local_dev = cfg!(debug_assertions) && local(&api) && api.port() == Some(8787);
    let web =
        Url::parse(configured.or_else(|| local_dev.then_some("http://localhost:3000"))?).ok()?;
    if web.host_str().is_none()
        || web.path() != "/"
        || web.query().is_some()
        || web.fragment().is_some()
        || !web.username().is_empty()
        || web.password().is_some()
    {
        return None;
    }
    if web.scheme() == "https" || (local_dev && local(&web) && web.scheme() == "http") {
        Some(web)
    } else {
        None
    }
}
fn origin(api: &Api) -> Option<Url> {
    let value = std::env::var("YAKLET_WEB_URL").ok();
    trusted_origin(
        api.base(),
        value.as_deref().or(option_env!("YAKLET_WEB_URL")),
    )
}

pub(super) fn window_view(
    api: &Api,
    url: &str,
    rect: wry::Rect,
    visible: bool,
    window: &Window,
) -> Result<wry::WebView, String> {
    use wry::WebViewBuilderExtDarwin;
    let web = origin(api).ok_or("Set YAKLET_WEB_URL to the trusted Yaklet web origin.")?;
    let allowed = web.origin();
    let session = api.desktop_session().ok_or("Sign in first.")?;
    let mut headers = wry::http::HeaderMap::new();
    headers.insert(
        "authorization",
        wry::http::HeaderValue::from_str(&format!("Bearer {session}"))
            .map_err(|_| "Invalid session")?,
    );
    let entry = url.replacen("/w/", "/desktop/w/", 1);
    let mode = appearance::current().key();
    let script =
        format!("window.yakletDesktop=true;localStorage.setItem('yaklet.appearance','{mode}');");
    let view = wry::WebViewBuilder::new()
        .with_bounds(rect)
        .with_visible(visible)
        .with_focused(false)
        .with_incognito(true)
        .with_devtools(false)
        .with_accept_first_mouse(true)
        .with_allow_link_preview(false)
        .with_initialization_script_for_main_only(script, true)
        .with_navigation_handler(move |to| {
            to == "about:blank" || Url::parse(&to).is_ok_and(|u| u.origin() == allowed)
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .build_as_child(window)
        .map_err(|e| e.to_string())?;
    view.load_url_with_headers(&entry, headers)
        .map_err(|e| e.to_string())?;
    Ok(view)
}

impl Chat {
    pub(super) fn open_tool(
        &mut self,
        tool: Tool,
        target: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut web) = origin(&self.api) else {
            self.problem =
                Some("Configure YAKLET_WEB_URL for the trusted workspace web app.".into());
            cx.notify();
            return;
        };
        let mut path = format!("/w/{}", self.workspace_id);
        if matches!(tool, Tool::Workflows | Tool::Support) {
            path.push('/');
            path.push_str(tool.name())
        }
        web.set_path(&path);
        web.query_pairs_mut().append_pair("desktop", tool.name());
        if let Some(id) = self.selected.as_deref() {
            web.query_pairs_mut().append_pair("room", id);
        }
        if let Some(at) = target {
            web.query_pairs_mut().append_pair("at", &at);
        }
        self.desktop_url = web.to_string();
        self.show(Pane::Workspace, window, cx)
    }
    pub(super) fn tool_row(
        &self,
        tool: Tool,
        label: &'static str,
        glyph: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(tool.name())
            .mx(px(8.))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(SIDEBAR_HOVER)))
            .on_click(
                cx.listener(move |chat, _, window, cx| chat.open_tool(tool, None, window, cx)),
            )
            .child(
                div()
                    .w(px(20.))
                    .flex()
                    .justify_center()
                    .child(icon(glyph, 14.).text_color(rgb(INK_SOFT))),
            )
            .child(label)
    }
    pub(super) fn workspace_tools(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .mt(px(8.))
            .child(self.tool_row(Tool::Inbox, "Inbox", "thread", cx))
            .child(self.tool_row(Tool::Files, "Files & search", "search", cx))
            .child(
                div()
                    .id("tools")
                    .mx(px(8.))
                    .h(px(26.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(SIDEBAR_HOVER)))
                    .on_click(cx.listener(|chat, _, _, cx| {
                        chat.tools_open = !chat.tools_open;
                        cx.notify()
                    }))
                    .child(
                        div()
                            .w(px(20.))
                            .flex()
                            .justify_center()
                            .child(icon("list", 14.).text_color(rgb(INK_SOFT))),
                    )
                    .child(if self.tools_open {
                        "Workspace tools  −"
                    } else {
                        "Workspace tools  +"
                    }),
            )
            .when(self.tools_open, |d| {
                d.child(
                    div()
                        .pl(px(12.))
                        .text_size(px(13.))
                        .child(self.tool_row(Tool::Conversation, "Chat & clips", "thread", cx))
                        .when(!self.guest, |d| {
                            d.child(self.tool_row(Tool::Support, "Support", "globe", cx))
                                .child(self.tool_row(Tool::Workflows, "Workflows", "list", cx))
                        })
                        .when(self.role == Role::Owner, |d| {
                            d.child(self.tool_row(Tool::Import, "Import Slack", "globe", cx))
                                .child(self.tool_row(Tool::Usage, "Usage & setup", "info", cx))
                        }),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_origin_is_explicit_for_remote_apis() {
        let api = "https://api.test";
        for s in [
            None,
            Some("http://localhost:3000"),
            Some("file:///"),
            Some("https://q@web.test"),
            Some("https://web.test/path"),
            Some("https://web.test/?url=other"),
        ] {
            assert!(trusted_origin(api, s).is_none());
        }
        assert!(trusted_origin(api, Some("https://web.test")).is_some());
    }
}
