mod acp;
mod agent_host;
mod agent_tools;
mod agents;
mod api;
mod assets;
mod chat;
mod devtools;
mod emoji;
mod emoji_picker;
mod files;
mod format;
mod images;
mod mcp;
mod mention;
mod net;
mod notify;
mod opencode;
mod pdf;
mod selectable_text;
mod session;
mod text_input;
mod theme;
mod voice;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, Entity, Focusable, FontWeight, KeyBinding, Menu, MenuItem, OsAction,
    Window, WindowBounds, WindowOptions, actions, div, prelude::*, px, relative, size,
};
use yaklet_protocol::api::{DEV_PEOPLE, Me, ServerInfo, Session, Workspace};

use crate::api::Api;
use crate::chat::{Chat, FocusSearch, LeftWorkspace, SignOut, input_colors};
use crate::devtools::{Logger, NetworkPanel};
use crate::session::Sessions;
use crate::text_input::{Submitted, TextInput};
use crate::theme::*;

actions!(
    yaklet,
    [
        Quit,
        /// Development builds: opens another window, to be someone else in.
        NewWindow,
        /// Development builds: puts the windows side by side.
        TileWindows,
        /// Development builds: shows or hides the window's network panel.
        ToggleNetwork
    ]
);

/// The server to use when `YAKLET_SERVER` isn't set as the app starts: the
/// one it was set to when the app was built, so an app opened from Finder
/// finds its server, or else a local development server.
const DEFAULT_SERVER: &str = match option_env!("YAKLET_SERVER") {
    Some(server) => server,
    None => "http://localhost:8787",
};

enum Screen {
    /// Checking a saved session.
    Loading,
    Email,
    Code,
    /// Pasting a sign-in link someone made.
    Link,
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
    link_input: Entity<TextInput>,
    name_input: Entity<TextInput>,
    /// See [`title_bar`].
    moving: Rc<Cell<bool>>,
    /// Where this window's session is kept in [`Sessions`].
    session_key: u64,
    /// Development builds: hears about every request this window makes.
    log: Option<Logger>,
    /// Development builds: the list of those requests.
    network: Option<Entity<NetworkPanel>>,
    network_open: bool,
    /// The workspace the server said you're no longer in, to say so once
    /// the account has loaded again, if it's gone from it.
    left: Option<Workspace>,
}

impl Shell {
    fn new(
        server: String,
        token: Option<String>,
        session_key: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_window_appearance(window, |_, window, cx| {
            appearance::system(window.appearance());
            cx.refresh_windows();
        })
        .detach();
        let input = |placeholder: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| TextInput::new(placeholder, input_colors, cx))
        };
        let email_input = input("you@company.com", cx);
        let code_input = input("6-digit code", cx);
        let link_input = input("https://…/signin?link=…", cx);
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
        cx.subscribe_in(&link_input, window, |this, _, _: &Submitted, window, cx| {
            this.use_link(window, cx)
        })
        .detach();
        cx.subscribe_in(&name_input, window, |this, _, _: &Submitted, window, cx| {
            this.create_workspace(window, cx)
        })
        .detach();

        // Closing one of several windows forgets its session. The last window
        // keeps its session, the same as quitting.
        window.on_window_should_close(cx, move |_, cx| {
            if cx.windows().len() > 1 {
                Sessions::remove_window(session_key, cx);
            }
            true
        });

        let (log, network) = if devtools::ENABLED {
            let (log, entries) = Logger::new();
            let network = cx.new(|_| NetworkPanel::new());
            let panel = network.downgrade();
            cx.spawn(async move |_, cx| {
                while let Ok(entry) = entries.recv().await {
                    if panel.update(cx, |panel, cx| panel.push(entry, cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
            (Some(log), Some(network))
        } else {
            (None, None)
        };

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
            link_input,
            name_input,
            session_key,
            log,
            network,
            network_open: false,
            left: None,
        };
        if shell.token.is_some() {
            shell.screen = Screen::Loading;
            shell.load_account(window, cx);
        } else {
            shell.show(Screen::Email, window, cx);
            shell.load_info(window, cx);
        }
        shell
    }

    fn api(&self) -> Api {
        Api::new(&self.server, self.token.clone(), self.log.clone())
    }

    /// Asks what kind of server this is, to know whether it offers the
    /// development sign-in. Keeps asking until the server answers, so the app
    /// can be started before the server.
    fn load_info(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let api = self.api();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let api = api.clone();
                let info = cx
                    .background_executor()
                    .spawn(async move { api.info() })
                    .await;
                let waiting = this.update(cx, |this, cx| {
                    // A release build waits until someone tries to sign in
                    // before saying the server is unreachable.
                    let unreachable = devtools::ENABLED.then(|| this.unreachable_note());
                    match info {
                        Ok(info) => {
                            if this.problem.is_some() && this.problem == unreachable {
                                this.problem = None;
                            }
                            this.info = Some(info);
                        }
                        Err(_) if this.problem.is_none() => this.problem = unreachable,
                        Err(_) => {}
                    }
                    cx.notify();
                    this.info.is_none() && this.token.is_none()
                });
                if !matches!(waiting, Ok(true)) {
                    break;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(2))
                    .await;
            }
        })
        .detach();
    }

    fn unreachable_note(&self) -> String {
        if devtools::ENABLED {
            format!(
                "Can’t reach the yaklet server at {}. Start it with script/dev.",
                self.server
            )
        } else {
            api::UNREACHABLE.to_string()
        }
    }

    fn dev_sign_in(&mut self, name: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let api = self.api();
        self.run(
            window,
            cx,
            move || {
                let session = api.dev_sign_in(name)?;
                let api = api.with_token(session.token.clone());
                Ok((session, api.me()?, api.info()?))
            },
            |this, (session, me, info), window, cx| this.signed_in(session, me, info, window, cx),
        );
    }

    fn signed_in(
        &mut self,
        session: Session,
        me: Me,
        info: ServerInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        Sessions::set(self.session_key, Some(session.token.clone()), cx);
        self.token = Some(session.token);
        self.enter(me, info, window, cx);
    }

    fn toggle_network(&mut self, cx: &mut Context<Self>) {
        if self.network.is_some() {
            self.network_open = !self.network_open;
            cx.notify();
        }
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
                    Err(problem) if matches!(this.screen, Screen::Loading) => {
                        // Only a 401 means the session is over. Anything
                        // else (a server error, a Wi-Fi login page) is
                        // waited out, keeping the session.
                        if problem != api::SIGNED_OUT {
                            // Keep the session and try again: the server may
                            // not have started yet.
                            this.problem = Some(if problem == api::UNREACHABLE {
                                this.unreachable_note()
                            } else {
                                problem
                            });
                            cx.spawn_in(window, async move |this, cx| {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_secs(2))
                                    .await;
                                this.update_in(cx, |this, window, cx| {
                                    this.load_account(window, cx)
                                })
                                .ok();
                            })
                            .detach();
                        } else {
                            // The saved session no longer works.
                            this.problem = Some(problem);
                            this.token = None;
                            Sessions::set(this.session_key, None, cx);
                            this.show(Screen::Email, window, cx);
                            this.load_info(window, cx);
                        }
                    }
                    Err(problem) => this.problem = Some(problem),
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
            Screen::Link => Some(&self.link_input),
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
        let (api, email) = (self.api(), self.email.clone());
        self.run(
            window,
            cx,
            move || {
                let session = api.verify_code(&email, &code)?;
                let api = api.with_token(session.token.clone());
                Ok((session, api.me()?, api.info()?))
            },
            |this, (session, me, info), window, cx| {
                this.code_input.update(cx, |input, cx| {
                    input.take_text(window, cx);
                });
                this.signed_in(session, me, info, window, cx);
            },
        );
    }

    /// Signs in with a sign-in link someone made, pasted here.
    fn use_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let link = self.link_input.read(cx).text().trim().to_string();
        if link.is_empty() {
            return;
        }
        if link.contains("setup=") {
            self.problem = Some(
                "That’s the server’s setup link: open it in a browser, then make a sign-in \
                 link for this app there, in Settings."
                    .to_string(),
            );
            cx.notify();
            return;
        }
        let api = self.api();
        self.run(
            window,
            cx,
            move || {
                let session = api.use_link(&link)?;
                let signed_in = api.with_token(session.token.clone());
                // The link is spent: the session is kept even if what
                // follows can't be read just now.
                let account = signed_in.me().and_then(|me| Ok((me, signed_in.info()?)));
                Ok((session, account))
            },
            |this, (session, account), window, cx| {
                this.link_input.update(cx, |input, cx| {
                    input.take_text(window, cx);
                });
                match account {
                    Ok((me, info)) => this.signed_in(session, me, info, window, cx),
                    Err(_) => {
                        Sessions::set(this.session_key, Some(session.token.clone()), cx);
                        this.token = Some(session.token);
                        this.load_account(window, cx);
                    }
                }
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
        if let Some(log) = &self.log {
            log.set_who(&me.user.name);
        }
        // Names the window in the Window menu and Mission Control, which
        // tells windows apart when there are several people signed in.
        window.set_window_title(&format!("yaklet · {}", me.user.name));
        let workspace = me.workspaces.first().cloned();
        let left = self.left.take().filter(|left| {
            !me.workspaces
                .iter()
                .any(|workspace| workspace.id == left.id)
        });
        self.me = Some(me);
        self.info = Some(info);
        match workspace {
            Some(workspace) => self.open(workspace, window, cx),
            None => self.show(Screen::Setup, window, cx),
        }
        if let Some(left) = left {
            let note = format!("You’re no longer in {}.", left.name);
            match &self.screen {
                // In another workspace, it says so there.
                Screen::Chat(chat) => chat.update(cx, |chat, cx| chat.tell(note, cx)),
                _ => self.problem = Some(note),
            }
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
        let dev_inbox = self.info.as_ref().and_then(|info| info.dev_inbox.clone());
        let chat =
            cx.new(|cx| Chat::new(api, url, token, workspace.clone(), dev_inbox, window, cx));
        cx.subscribe_in(&chat, window, |this, _, _: &SignOut, window, cx| {
            this.sign_out(window, cx)
        })
        .detach();
        // Most likely removed from it: the account loads again, to see. A
        // moment later, so that if it was only a hiccup and the workspace
        // opens again, it doesn't keep trying at once.
        cx.subscribe_in(
            &chat,
            window,
            move |this, _, _: &LeftWorkspace, window, cx| {
                this.left = Some(workspace.clone());
                this.show(Screen::Loading, window, cx);
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                    this.update_in(cx, |this, window, cx| this.load_account(window, cx))
                        .ok();
                })
                .detach();
            },
        )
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
        Sessions::set(self.session_key, None, cx);
        // Their images shouldn't stay behind for whoever's next, but another
        // window (in development) may still be signed in and showing them.
        let last_out = !Sessions::anyone_signed_in(cx);
        // Best effort: the local session is forgotten either way.
        cx.background_executor()
            .spawn(async move {
                if last_out {
                    images::clear_cache();
                }
                let _ = api.logout();
            })
            .detach();
        if let Some(log) = &self.log {
            log.set_who("");
        }
        window.set_window_title("yaklet");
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
        let dev = self.info.as_ref().is_some_and(|info| info.dev);
        // No email: a sign-in link, or, for a server still to be set up,
        // its setup link in a browser.
        if let Some(info) = self.info.as_ref().filter(|info| !info.sends_email) {
            let unset = info.can_create_workspace && !info.hosted;
            let mut form = vec![heading("Sign in to yaklet")];
            if info.setup {
                form.push(note(
                    "Setting this server up? Open its setup link in a browser: the web app’s \
                     address with /signin?setup= and the SETUP_TOKEN you gave the server. Then \
                     make a sign-in link for this app there, in Settings."
                        .into(),
                ));
            } else if unset {
                form.push(note(
                    "This server doesn’t send email, so it’s set up with a setup link. Whoever \
                     runs it sets a SETUP_TOKEN secret, then opens the web app’s address with \
                     /signin?setup= and the token in a browser."
                        .into(),
                ));
            } else {
                form.push(note(
                    "This server doesn’t send email. Ask an owner or admin of your workspace \
                     for a sign-in link, and paste it here."
                        .into(),
                ));
            }
            // Set up in a browser, the link made there for this app is
            // pasted here.
            form.extend(self.link_fields(cx));
            if dev {
                form.push(or_divider("or, on this development server").into_any_element());
                form.push(self.dev_people(cx).into_any_element());
            }
            return form;
        }
        let mut form = vec![heading("Sign in to yaklet")];
        if dev {
            form.extend([
                note("This is a development server, so you can be anyone.".into()),
                self.dev_people(cx).into_any_element(),
                or_divider("or use email").into_any_element(),
            ]);
        } else {
            form.push(note(
                "Enter your email and we’ll send you a 6-digit code.".into(),
            ));
        }
        form.extend([
            Self::label("Email address").into_any_element(),
            Self::field(&self.email_input).into_any_element(),
            primary_button("send-code", self.busy_label("Send me a code"))
                .on_click(cx.listener(|this, _, window, cx| this.send_code(window, cx)))
                .into_any_element(),
            // Anyone signed in elsewhere can make one for here.
            link_button("have-link", "Have a sign-in link?")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.problem = None;
                    this.show(Screen::Link, window, cx);
                }))
                .into_any_element(),
        ]);
        form
    }

    /// Where a sign-in link is pasted.
    fn link_fields(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        vec![
            Self::label("Sign-in link").into_any_element(),
            Self::field(&self.link_input).into_any_element(),
            primary_button("use-link", self.busy_label("Sign in with the link"))
                .on_click(cx.listener(|this, _, window, cx| this.use_link(window, cx)))
                .into_any_element(),
        ]
    }

    fn link_form(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let mut form = vec![
            heading("Sign in with a link"),
            note(
                "Paste the sign-in link someone sent you, or one you made on another device."
                    .into(),
            ),
        ];
        form.extend(self.link_fields(cx));
        form.push(
            link_button("use-email", "Use a code by email instead")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.problem = None;
                    this.show(Screen::Email, window, cx);
                }))
                .into_any_element(),
        );
        form
    }

    /// One button per made-up person on a development server.
    fn dev_people(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .pb(px(2.))
            .flex()
            .gap(px(6.))
            .children(DEV_PEOPLE.iter().enumerate().map(|(i, &name)| {
                div()
                    .id(("dev-person", i))
                    .flex_1()
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(7.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(LINE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(SIDEBAR)))
                    .active(|style| style.bg(rgb(SIDEBAR_HOVER)))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.dev_sign_in(name, window, cx)),
                    )
                    .child(avatar(name, 20.))
                    .child(name)
            }))
    }

    fn code_form(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        vec![
            heading("Check your inbox"),
            note(format!(
                "If {} can sign in here, a 6-digit code is on its way. It works for 10 minutes.",
                self.email
            )),
            self.dev_inbox_link(),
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

    /// On a development server, where its emails go instead of being sent.
    fn dev_inbox_link(&self) -> gpui::AnyElement {
        match self.info.as_ref().and_then(|info| info.dev_inbox.clone()) {
            Some(inbox) => link_button("dev-inbox", "Development server: open its inbox")
                .on_click(move |_, _, cx| cx.open_url(&inbox))
                .into_any_element(),
            None => div().into_any_element(),
        }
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
                "A workspace is your team’s home. Once it’s made, invite people from its sidebar."
                    .into(),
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

/// A hairline with a few words in the middle.
fn or_divider(text: &'static str) -> impl IntoElement {
    let line = || div().flex_1().h(px(1.)).bg(rgb(LINE));
    div()
        .py(px(6.))
        .flex()
        .items_center()
        .gap_3()
        .text_size(px(12.))
        .text_color(rgb(INK_SOFT))
        .child(line())
        .child(text)
        .child(line())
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
        let content = match &self.screen {
            Screen::Chat(chat) => chat.clone().into_any_element(),
            _ => self.render_sign_in(cx),
        };
        let network = self.network.clone().filter(|_| self.network_open);

        div()
            .size_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(|this, _: &ToggleNetwork, _, cx| this.toggle_network(cx)))
            .child(div().flex_1().min_h(px(0.)).child(content))
            .children(network)
    }
}

impl Shell {
    fn render_sign_in(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let form = match &self.screen {
            // Retrying while something's wrong, with a way out if it never
            // comes right, such as a server that's gone.
            Screen::Loading if self.problem.is_some() => vec![
                note("Signing you in…".into()),
                link_button("give-up", "Sign out")
                    .on_click(cx.listener(|this, _, window, cx| this.sign_out(window, cx)))
                    .into_any_element(),
            ],
            Screen::Chat(_) | Screen::Loading => vec![note("Signing you in…".into())],
            Screen::Email => self.email_form(cx),
            Screen::Code => self.code_form(cx),
            Screen::Link => self.link_form(cx),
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
    // Started by an agent as its yaklet tools: no window, just the bridge.
    if std::env::args().nth(1).as_deref() == Some("--mcp-bridge") {
        mcp::bridge();
        return;
    }
    let server = std::env::var("YAKLET_SERVER").unwrap_or_else(|_| DEFAULT_SERVER.into());
    let server = server.trim_end_matches('/').to_string();

    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            #[cfg(target_os = "macos")]
            set_dock_icon();
            appearance::initialize(cx);
            std::thread::spawn(images::tidy_cache);
            TextInput::bind_keys(cx);
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                // Searching, as in Slack.
                KeyBinding::new("cmd-f", FocusSearch, None),
                KeyBinding::new("cmd-k", FocusSearch, None),
            ]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.on_app_quit(|_| async { voice::shutdown() }).detach();
            // Closing the only window ends the app.
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let mut menus = vec![
                Menu {
                    name: "yaklet".into(),
                    items: vec![MenuItem::action("Quit yaklet", Quit)],
                    disabled: false,
                },
                Menu {
                    name: "Edit".into(),
                    items: vec![
                        MenuItem::os_action("Cut", text_input::Cut, OsAction::Cut),
                        MenuItem::os_action("Copy", text_input::Copy, OsAction::Copy),
                        MenuItem::os_action("Paste", text_input::Paste, OsAction::Paste),
                        MenuItem::separator(),
                        MenuItem::os_action(
                            "Select All",
                            text_input::SelectAll,
                            OsAction::SelectAll,
                        ),
                    ],
                    disabled: false,
                },
            ];
            if devtools::ENABLED {
                cx.bind_keys([
                    KeyBinding::new("cmd-n", NewWindow, None),
                    KeyBinding::new("cmd-alt-i", ToggleNetwork, None),
                ]);
                let for_new = server.clone();
                cx.on_action(move |_: &NewWindow, cx| {
                    open_windows(&for_new, [None], cx);
                });
                cx.on_action(|_: &TileWindows, cx| tile_windows(cx));
                menus.push(Menu {
                    name: "Developer".into(),
                    items: vec![
                        MenuItem::action("New Window", NewWindow),
                        MenuItem::action("Tile Windows", TileWindows),
                        MenuItem::separator(),
                        MenuItem::action("Network Panel", ToggleNetwork),
                    ],
                    disabled: false,
                });
            }
            cx.set_menus(menus);

            // A clicked notification opens its conversation, in the window
            // of the person it was for.
            let clicks = notify::start();
            cx.spawn(async move |cx| {
                while let Ok(thread) = clicks.recv().await {
                    cx.update(|cx| open_thread(&thread, cx));
                }
            })
            .detach();

            // Reopen everyone who was signed in last time. A release build
            // has one window.
            let mut saved: Vec<Option<String>> =
                Sessions::start(&server, cx).into_iter().map(Some).collect();
            if saved.is_empty() || !devtools::ENABLED {
                saved.truncate(1);
                saved.resize(1, None);
            }
            open_windows(&server, saved, cx);
            // With Reduce Motion on, GIFs show their first frame and stay put.
            #[cfg(target_os = "macos")]
            cx.set_reduce_motion(
                objc2_app_kit::NSWorkspace::sharedWorkspace()
                    .accessibilityDisplayShouldReduceMotion(),
            );
            cx.activate(true);
        });
}

/// Opens a conversation a notification was about, bringing its window to
/// the front.
fn open_thread(thread: &notify::Thread, cx: &mut App) {
    for handle in cx.windows() {
        let Some(shell) = handle.downcast::<Shell>() else {
            continue;
        };
        let opened = shell
            .update(cx, |shell, window, cx| {
                let Screen::Chat(chat) = &shell.screen else {
                    return false;
                };
                let opened = chat.update(cx, |chat, cx| chat.open_thread(thread, window, cx));
                if opened {
                    window.activate_window();
                }
                opened
            })
            .unwrap_or(false);
        if opened {
            return;
        }
    }
}

/// Window creation is asynchronous. Wait for every new window before
/// asking AppKit to tile them, including when restoring multiple sessions.
fn open_windows(server: &str, tokens: impl IntoIterator<Item = Option<String>>, cx: &mut App) {
    let mut opening = Vec::new();
    for token in tokens {
        let server = server.to_string();
        let bounds = Bounds::centered(None, size(px(820.), px(600.)), cx);
        opening.push(cx.open_window(
            WindowOptions {
                focus: true,
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // The sidebar and messages at a width they can be read at.
                window_min_size: Some(size(px(600.), px(400.))),
                // Our blue bar is the title bar: macOS draws only the window
                // buttons, on top of it.
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("yaklet".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(traffic_lights()),
                }),
                // gpui draws a window that isn't the active one at 30 frames a
                // second until input arrives quickly enough, so scrolling a chat
                // you're reading but not typing in starts out choppy and GIFs
                // stutter. Chat apps keep every window smooth; the Low Power
                // Mode and overheating limits still apply.
                inactive_frame_interval: None,
                ..Default::default()
            },
            move |window, cx| {
                let session_key = Sessions::add_window(token.clone(), cx);
                cx.new(|cx| Shell::new(server, token, session_key, window, cx))
            },
        ));
    }
    cx.spawn(async move |cx| {
        for window in opening {
            if let Err(error) = window.await {
                eprintln!("Couldn't open a yaklet window: {error}");
            }
        }
        cx.update(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            } else if devtools::ENABLED && cx.windows().len() > 1 {
                tile_windows(cx);
            }
        });
    })
    .detach();
}

/// Development builds: lays the windows out side by side on the main screen,
/// in the order they were opened, so two or three people can be watched at
/// once. gpui can't move a window, so this asks AppKit directly.
///
/// The move happens in a task, outside any gpui update: AppKit reports the
/// new size to gpui straight away, and gpui can only take it when it isn't
/// busy. Otherwise a window keeps drawing at its old size.
#[cfg(target_os = "macos")]
fn tile_windows(cx: &mut App) {
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSScreen, NSView, NSWindow};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    cx.spawn(async move |cx| {
        let windows: Vec<Retained<NSWindow>> = cx.update(|cx| {
            let mut handles = cx.windows();
            handles.sort_by_key(|handle| handle.window_id().as_u64());
            handles
                .iter()
                .filter_map(|handle| {
                    handle
                        .update(cx, |_, window, _| {
                            let RawWindowHandle::AppKit(appkit) =
                                window.window_handle().ok()?.as_raw()
                            else {
                                return None;
                            };
                            // SAFETY: gpui hands out its window's live NSView.
                            let view: &NSView = unsafe { appkit.ns_view.cast().as_ref() };
                            view.window()
                        })
                        .ok()
                        .flatten()
                })
                .collect()
        });
        let Some(main_thread) = MainThreadMarker::new() else {
            return;
        };
        let Some(screen) = NSScreen::mainScreen(main_thread) else {
            return;
        };
        if windows.len() < 2 {
            return;
        }

        let area = screen.visibleFrame();
        let count = windows.len();
        let columns = if count == 4 { 2 } else { count.min(3) };
        let rows = count.div_ceil(columns);
        let width = area.size.width / columns as f64;
        let height = area.size.height / rows as f64;
        for (i, window) in windows.iter().enumerate() {
            let (column, row) = (i % columns, i / columns);
            // AppKit measures from the bottom left of the screen.
            let origin = NSPoint::new(
                area.origin.x + width * column as f64,
                area.origin.y + area.size.height - height * (row + 1) as f64,
            );
            window.setFrame_display(NSRect::new(origin, NSSize::new(width, height)), true);
        }
    })
    .detach();
}

#[cfg(not(target_os = "macos"))]
fn tile_windows(_: &mut App) {}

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
