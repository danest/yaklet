mod api;
mod assets;
mod chat;
mod net;
mod session;
mod text_input;
mod theme;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, Entity, Focusable, FontWeight, KeyBinding, Window, WindowBounds,
    WindowOptions, actions, div, prelude::*, px, relative, rgb, size,
};
use yaklet_protocol::api::{Me, ServerInfo, Workspace};

use crate::api::Api;
use crate::chat::{Chat, SignOut, input_colors};
use crate::text_input::{Submitted, TextInput};
use crate::theme::*;

actions!(yaklet, [Quit]);

const DEFAULT_SERVER: &str = "http://localhost:8787";

enum Screen {
    /// Checking a saved session.
    Loading,
    Email,
    Code,
    /// Signed in, but not in a workspace yet.
    Setup,
    Chat(Entity<Chat>),
}

/// The window's root: signs the person in, then shows the chat.
struct Shell {
    server: String,
    screen: Screen,
    busy: bool,
    problem: Option<String>,
    email: String,
    token: Option<String>,
    me: Option<Me>,
    info: Option<ServerInfo>,
    email_input: Entity<TextInput>,
    code_input: Entity<TextInput>,
    name_input: Entity<TextInput>,
    /// See [`title_bar`].
    moving: Rc<Cell<bool>>,
}

impl Shell {
    fn new(server: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |placeholder: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| TextInput::new(placeholder, input_colors(), cx))
        };
        let email_input = input("you@company.com", cx);
        let code_input = input("6-digit code", cx);
        let name_input = input("Acme Bakery", cx);
        cx.subscribe_in(
            &email_input,
            window,
            |this, _, _: &Submitted, window, cx| this.send_code(window, cx),
        )
        .detach();
        cx.subscribe_in(&code_input, window, |this, _, _: &Submitted, window, cx| {
            this.check_code(window, cx)
        })
        .detach();
        cx.subscribe_in(&name_input, window, |this, _, _: &Submitted, window, cx| {
            this.create_workspace(window, cx)
        })
        .detach();

        let token = session::load(&server);
        let mut shell = Self {
            server,
            screen: Screen::Email,
            busy: false,
            problem: None,
            moving: Rc::default(),
            email: String::new(),
            token,
            me: None,
            info: None,
            email_input,
            code_input,
            name_input,
        };
        if shell.token.is_some() {
            shell.screen = Screen::Loading;
            shell.load_account(window, cx);
        } else {
            shell.show(Screen::Email, window, cx);
        }
        shell
    }

    fn api(&self) -> Api {
        Api::new(&self.server, self.token.clone())
    }

    /// Runs a blocking API call off the UI thread, then `done` with its result.
    /// A failure is shown as the screen's problem message.
    fn run<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> api::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.problem = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { work() }).await;
            this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(value) => done(this, value, window, cx),
                    Err(problem) => {
                        this.problem = Some(problem);
                        if matches!(this.screen, Screen::Loading) {
                            this.show(Screen::Email, window, cx);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn show(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        let focus = match &screen {
            Screen::Email => Some(&self.email_input),
            Screen::Code => Some(&self.code_input),
            Screen::Setup => Some(&self.name_input),
            Screen::Loading | Screen::Chat(_) => None,
        };
        if let Some(input) = focus {
            window.focus(&input.focus_handle(cx), cx);
        }
        self.screen = screen;
        cx.notify();
    }

    fn send_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let email = self.email_input.read(cx).text().trim().to_string();
        if email.is_empty() {
            return;
        }
        let api = self.api();
        self.email = email.clone();
        self.run(
            window,
            cx,
            move || api.request_code(&email),
            |this, (), window, cx| this.show(Screen::Code, window, cx),
        );
    }

    fn check_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.code_input.read(cx).text().trim().to_string();
        if code.is_empty() {
            return;
        }
        let (api, email, server) = (self.api(), self.email.clone(), self.server.clone());
        self.run(
            window,
            cx,
            move || {
                let token = api.verify_code(&email, &code)?.token;
                let api = Api::new(&server, Some(token.clone()));
                Ok((token, api.me()?, api.info()?))
            },
            |this, (token, me, info), window, cx| {
                session::save(&this.server, &token);
                this.token = Some(token);
                this.code_input.update(cx, |input, cx| {
                    input.take_text(window, cx);
                });
                this.enter(me, info, window, cx);
            },
        );
    }

    fn load_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let api = self.api();
        self.run(
            window,
            cx,
            move || Ok((api.me()?, api.info()?)),
            |this, (me, info), window, cx| this.enter(me, info, window, cx),
        );
    }

    /// Opens the person's workspace, or asks them to join or create one.
    fn enter(&mut self, me: Me, info: ServerInfo, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = me.workspaces.first().cloned();
        self.me = Some(me);
        self.info = Some(info);
        match workspace {
            Some(workspace) => self.open(workspace, window, cx),
            None => self.show(Screen::Setup, window, cx),
        }
    }

    fn open(&mut self, workspace: Workspace, window: &mut Window, cx: &mut Context<Self>) {
        let Some(token) = self.token.clone() else {
            return;
        };
        // http://… becomes ws://… and https://… becomes wss://…
        let url = format!(
            "{}/workspaces/{}/ws",
            self.server.replacen("http", "ws", 1),
            workspace.id
        );
        let api = self.api();
        let chat =
            cx.new(|cx| Chat::new(api, url, token, workspace.id, workspace.name, window, cx));
        cx.subscribe_in(&chat, window, |this, _, _: &SignOut, window, cx| {
            this.sign_out(window, cx)
        })
        .detach();
        self.show(Screen::Chat(chat), window, cx);
    }

    fn create_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name_input.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        let api = self.api();
        self.run(
            window,
            cx,
            move || api.create_workspace(&name),
            |this, workspace, window, cx| this.open(workspace, window, cx),
        );
    }

    fn accept_invite(&mut self, invite_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let api = self.api();
        self.run(
            window,
            cx,
            move || api.accept_invite(&invite_id),
            |this, workspace, window, cx| this.open(workspace, window, cx),
        );
    }

    fn sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let api = self.api();
        // Best effort: the local session is forgotten either way.
        cx.background_executor()
            .spawn(async move {
                let _ = api.logout();
            })
            .detach();
        session::clear();
        self.token = None;
        self.me = None;
        self.problem = None;
        self.show(Screen::Email, window, cx);
    }

    fn field(input: &Entity<TextInput>) -> impl IntoElement {
        div()
            .px_3()
            .py(px(9.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(FIELD))
            .bg(rgb(PAPER))
            .child(input.clone())
    }

    fn label(text: &'static str) -> impl IntoElement {
        div()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text)
    }

    fn busy_label(&self, label: &'static str) -> &'static str {
        if self.busy { "One sec…" } else { label }
    }

    fn email_form(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        vec![
            heading("Sign in to yaklet"),
            note("Enter your email and we’ll send you a 6-digit code.".into()),
            Self::label("Email address").into_any_element(),
            Self::field(&self.email_input).into_any_element(),
            primary_button("send-code", self.busy_label("Send me a code"))
                .on_click(cx.listener(|this, _, window, cx| this.send_code(window, cx)))
                .into_any_element(),
        ]
    }

    fn code_form(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        vec![
            heading("Check your inbox"),
            note(format!(
                "If {} can sign in here, a 6-digit code is on its way. It works for 10 minutes.",
                self.email
            )),
            Self::label("6-digit code").into_any_element(),
            Self::field(&self.code_input).into_any_element(),
            primary_button("sign-in", self.busy_label("Sign in"))
                .on_click(cx.listener(|this, _, window, cx| this.check_code(window, cx)))
                .into_any_element(),
            link_button("other-email", "Use a different email")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.problem = None;
                    this.show(Screen::Email, window, cx);
                }))
                .into_any_element(),
        ]
    }

    fn setup_form(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let invites = self
            .me
            .as_ref()
            .map(|me| me.invites.as_slice())
            .unwrap_or(&[]);
        let may_create = self
            .info
            .as_ref()
            .is_some_and(|info| info.can_create_workspace);
        let mut form = Vec::new();

        if let Some(invite) = invites.first() {
            let invite_id = invite.id.clone();
            form.push(heading("You’re invited"));
            form.push(note(format!(
                "{} invited you to {}.",
                invite.invited_by, invite.workspace_name
            )));
            form.push(
                primary_button("join", self.busy_label("Join the workspace"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.accept_invite(invite_id.clone(), window, cx)
                    }))
                    .into_any_element(),
            );
        } else if may_create {
            form.push(heading("Name your workspace"));
            form.push(note(
                "A workspace is your team’s home. You can invite people from the web app.".into(),
            ));
            form.push(Self::label("Workspace name").into_any_element());
            form.push(Self::field(&self.name_input).into_any_element());
            form.push(
                primary_button("create", self.busy_label("Create workspace"))
                    .on_click(cx.listener(|this, _, window, cx| this.create_workspace(window, cx)))
                    .into_any_element(),
            );
        } else {
            form.push(heading("Nothing here yet"));
            form.push(note(
                "Ask your workspace owner to invite your email address.".into(),
            ));
        }
        form.push(
            link_button("sign-out", "Sign out")
                .on_click(cx.listener(|this, _, window, cx| this.sign_out(window, cx)))
                .into_any_element(),
        );
        form
    }
}

fn heading(text: &'static str) -> gpui::AnyElement {
    heading_text(19.).child(text).into_any_element()
}

fn note(text: String) -> gpui::AnyElement {
    div()
        .text_color(rgb(INK_SOFT))
        .pb(px(6.))
        .child(text)
        .into_any_element()
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = match &self.screen {
            Screen::Chat(chat) => return chat.clone().into_any_element(),
            Screen::Loading => vec![note("Signing you in…".into())],
            Screen::Email => self.email_form(cx),
            Screen::Code => self.code_form(cx),
            Screen::Setup => self.setup_form(cx),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(GROUND))
            .text_color(rgb(INK))
            .text_size(px(14.))
            .line_height(relative(LEADING))
            .child(
                title_bar(&self.moving)
                    .font_weight(FontWeight::BOLD)
                    .child("yaklet"),
            )
            .child(
                div().flex_1().flex().items_center().justify_center().child(
                    div()
                        .w(px(340.))
                        .p(px(20.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .rounded(px(12.))
                        .bg(rgb(PAPER))
                        .shadow_md()
                        .children(form)
                        .when_some(self.problem.clone(), |card, problem| {
                            card.child(
                                div()
                                    .mt_1()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(8.))
                                    .bg(rgb(CORAL_WASH))
                                    .text_color(rgb(CORAL))
                                    .child(problem),
                            )
                        }),
                ),
            )
            .into_any_element()
    }
}

fn main() {
    let server = std::env::var("YAKLET_SERVER").unwrap_or_else(|_| DEFAULT_SERVER.into());
    let server = server.trim_end_matches('/').to_string();

    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            #[cfg(target_os = "macos")]
            set_dock_icon();
            TextInput::bind_keys(cx);
            cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            // Closing the only window ends the app.
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let bounds = Bounds::centered(None, size(px(820.), px(600.)), cx);
            cx.open_window(
                WindowOptions {
                    focus: true,
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(420.), px(360.))),
                    // Our blue bar is the title bar: macOS draws only the
                    // window buttons, on top of it.
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("yaklet".into()),
                        appears_transparent: true,
                        traffic_light_position: Some(traffic_lights()),
                    }),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| Shell::new(server, window, cx)),
            )
            .expect("open window");
            cx.activate(true);
        });
}

/// Shows yaklet's icon in the Dock. A bundled yaklet.app (see
/// `bundle-macos.sh`) gets it from its Info.plist; this covers `cargo run`,
/// which starts a bare binary that would otherwise get a generic icon.
#[cfg(target_os = "macos")]
fn set_dock_icon() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(include_bytes!("../assets/yaklet.icns"));
    let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return;
    };
    // SAFETY: on the main thread, with an image that lives as long as needed.
    unsafe { NSApplication::sharedApplication(main_thread).setApplicationIconImage(Some(&icon)) };
}
