//! Sign-in links, for a server that sends no email, or for another device
//! of your own: an invitation's link to send, owners and admins making one
//! for someone signed out, and one for yourself. On one team's own server
//! only, for others (see the server's directory.rs).

use yaklet_protocol::api::{Role, ServerInfo, SignInLink};

use super::*;

/// What's been made, to show and copy.
#[derive(Default)]
pub(super) struct Links {
    /// What the server says of itself: whether it sends email, and makes
    /// links for others.
    pub(super) server: Option<ServerInfo>,
    /// Those made with invitations just sent, by address.
    pub(super) invites: Vec<(String, SignInLink)>,
    /// Those made for people here, by their id.
    members: HashMap<String, SignInLink>,
    /// One for another device of yours.
    own: Option<SignInLink>,
    /// Which was copied last.
    copied: Option<String>,
    /// Making one now, and what went wrong.
    busy: bool,
    problem: Option<String>,
}

impl Chat {
    /// Asks the server what it does, once.
    pub(super) fn load_server_info(&mut self, cx: &mut Context<Self>) {
        if self.links.server.is_some() {
            return;
        }
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let info = cx
                .background_executor()
                .spawn(async move { api.info() })
                .await;
            this.update(cx, |chat, cx| {
                if let Ok(info) = info {
                    chat.links.server = Some(info);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Whether the server sends email; until it says, as if it does.
    pub(super) fn sends_email(&self) -> bool {
        self.links
            .server
            .as_ref()
            .is_none_or(|info| info.sends_email)
    }

    /// Whether you may make a sign-in link for `member`: on a server that
    /// makes them, for someone ranked below you, as it allows.
    fn may_link(&self, member: &Member) -> bool {
        let you = self.me.as_deref() == Some(member.user_id.as_str());
        let rank = |role: Role, primary: bool| match role {
            _ if primary => 3,
            Role::Owner => 2,
            Role::Admin => 1,
            Role::Member => 0,
        };
        self.links.server.as_ref().is_some_and(|info| info.links)
            && !you
            && !self.guest
            && self.role.manages_people()
            && rank(member.role, member.primary) < rank(self.role, self.primary_owner_is_me())
    }

    fn make_link(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(Api, String) -> api::Result<SignInLink> + Send + 'static,
        done: impl FnOnce(&mut Links, SignInLink) + 'static,
    ) {
        if self.links.busy {
            return;
        }
        self.links.busy = true;
        self.links.problem = None;
        cx.notify();
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn(async move |this, cx| {
            let made = cx
                .background_executor()
                .spawn(async move { work(api, workspace) })
                .await;
            this.update(cx, |chat, cx| {
                chat.links.busy = false;
                match made {
                    Ok(link) => done(&mut chat.links, link),
                    Err(problem) => chat.links.problem = Some(problem),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Under someone in the people pane: a sign-in link to make for them,
    /// or the one made, to copy.
    pub(super) fn member_link(
        &self,
        member: &Member,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.may_link(member) {
            return None;
        }
        if let Some(link) = self.links.members.get(&member.user_id) {
            return Some(
                div()
                    .ml(px(38.))
                    .child(self.link_box(
                        &format!("member-{}", member.user_id),
                        &format!(
                            "Send {} this link, and only them: whoever has it signs in as them, once",
                            member.name
                        ),
                        link,
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        let user_id = member.user_id.clone();
        Some(
            div()
                .ml(px(38.))
                .flex()
                .child(
                    link_button(
                        ElementId::Name(format!("sign-in-link-{}", member.user_id).into()),
                        "Sign-in link",
                    )
                    .text_size(px(12.))
                    .on_click(cx.listener(move |chat, _, _, cx| {
                        let (for_whom, user) = (user_id.clone(), user_id.clone());
                        chat.make_link(
                            cx,
                            move |api, workspace| api.member_link(&workspace, &user),
                            move |links, link| {
                                links.members.insert(for_whom, link);
                            },
                        );
                    })),
                )
                .into_any_element(),
        )
    }

    /// In the people pane, after inviting: each invitation's link to send.
    pub(super) fn invite_links(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.links
            .invites
            .iter()
            .map(|(address, link)| {
                self.link_box(
                    &format!("invite-{address}"),
                    &format!(
                        "Send {address} this link, however you like: it signs them in, once, \
                         to join"
                    ),
                    link,
                    cx,
                )
                .into_any_element()
            })
            .collect()
    }

    /// In your profile: a link for another device of yours.
    pub(super) fn own_link(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut section = div()
            .w_full()
            .max_w(px(460.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(section_title("Sign in on another device"))
            .child(div().text_size(px(13.)).text_color(rgb(INK_SOFT)).child(
                "A link that signs you in once, without a code: open it in a browser, \
                         or paste it into the app on another computer.",
            ));
        section = match &self.links.own {
            Some(link) => {
                section.child(self.link_box("own", "Your sign-in link works once", link, cx))
            }
            None => section.child(
                div().flex().child(
                    link_button(
                        "make-own-link",
                        if self.links.busy {
                            "One sec…"
                        } else {
                            "Make a sign-in link"
                        },
                    )
                    .on_click(cx.listener(|chat, _, _, cx| {
                        chat.make_link(
                            cx,
                            |api, _| api.own_link(),
                            |links, link| links.own = Some(link),
                        );
                    })),
                ),
            ),
        };
        section
            .children(self.links.problem.clone().map(|problem| {
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(rgb(CORAL_WASH))
                    .text_color(rgb(CORAL))
                    .child(problem)
            }))
            .into_any_element()
    }

    /// A link to send, with when it runs out, to copy.
    fn link_box(
        &self,
        key: &str,
        what: &str,
        link: &SignInLink,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let until = Local
            .timestamp_millis_opt(link.expires_at_ms)
            .single()
            .map(|when| when.format("%a %-I:%M %p").to_string())
            .unwrap_or_default();
        let copied = self.links.copied.as_deref() == Some(key);
        let key_copied = key.to_string();
        copy_box(
            &format!("copy-link-{key}"),
            format!("{what}, until {until}. Treat it like a password."),
            &link.link,
            copied,
            move |chat| chat.links.copied = Some(key_copied.clone()),
            cx,
        )
    }
}

/// Something to send, such as a link, under what it's for, with a button
/// that copies it and says so once `copied`.
pub(super) fn copy_box(
    id: &str,
    heading: String,
    text: &str,
    copied: bool,
    on_copy: impl Fn(&mut Chat) + 'static,
    cx: &mut Context<Chat>,
) -> Div {
    let to_copy = text.to_string();
    div()
        .px(px(12.))
        .py(px(10.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .rounded(px(8.))
        .bg(rgb(BLUE_WASH))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(heading),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(4.))
                        .bg(rgb(PAPER))
                        .text_size(px(12.))
                        .font_family("Menlo")
                        .child(text.to_string()),
                )
                .child(
                    link_button(
                        ElementId::Name(id.to_string().into()),
                        if copied { "Copied" } else { "Copy" },
                    )
                    .flex_none()
                    .on_click(cx.listener(move |chat, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(to_copy.clone()));
                        on_copy(chat);
                        cx.notify();
                    })),
                ),
        )
}
