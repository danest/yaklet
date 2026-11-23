//! Channels shared with other organizations (see `docs/connect.md`), in the
//! app: a channel's details say who it's shared with, and owners and admins
//! share it, get a link to send, make more, and stop; "Create a channel"
//! joins one with a link another organization sent. People from elsewhere
//! have their organization's name beside theirs.

use yaklet_protocol::api::Shared;
use yaklet_protocol::connect::INVITE_SCHEME;

use super::*;

/// The open channel's sharing, in its details.
#[derive(Default)]
pub(super) struct Sharing {
    /// Its share, once asked for: `Some(None)` when it isn't shared.
    share: Option<Option<Shared>>,
    /// Asking for the organization's name, to share it.
    asking: bool,
    /// Stopping, waiting to be confirmed.
    stopping: bool,
    /// A link just made, to send, and whether it's been copied.
    link: Option<String>,
    copied: bool,
}

impl Chat {
    /// The channel's details opened: its sharing is asked for afresh, and
    /// the organization's name starts as the workspace's.
    pub(super) fn open_sharing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sharing = Sharing::default();
        let name = self.workspace_name.clone();
        self.share_org_input
            .update(cx, |input, cx| input.set_text(name, window, cx));
        self.load_share(cx);
    }

    /// "Create a channel" opened: joining's organization starts as the
    /// workspace's name.
    pub(super) fn open_join_shared(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.join_org_input.read(cx).text().trim().is_empty() {
            let name = self.workspace_name.clone();
            self.join_org_input
                .update(cx, |input, cx| input.set_text(name, window, cx));
        }
    }

    fn may_share(&self) -> bool {
        self.role.manages_people() && !self.guest
    }

    fn load_share(&mut self, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        if !self.may_share() {
            return;
        }
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move { api.shares(&workspace) })
                .await;
            this.update(cx, |chat, cx| {
                if chat.selected.as_deref() != Some(channel_id.as_str()) {
                    return;
                }
                chat.sharing.share = Some(
                    fetched
                        .ok()
                        .and_then(|all| all.into_iter().find(|s| s.channel_id == channel_id)),
                );
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn share_channel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let org = self.share_org_input.read(cx).text().trim().to_string();
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        if org.is_empty() {
            self.problem = Some("Say what your organization’s called, as they’ll see it.".into());
            cx.notify();
            return;
        }
        self.run(
            window,
            cx,
            move |api, workspace| api.share_channel(&workspace, &channel_id, &org),
            |chat, invite, _, cx| {
                chat.sharing.link = Some(invite.link);
                chat.sharing.copied = false;
                chat.sharing.asking = false;
                chat.load_share(cx);
            },
        );
    }

    fn new_share_link(&mut self, share_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            move |api, workspace| api.new_share_invite(&workspace, &share_id),
            |chat, invite, _, _| {
                chat.sharing.link = Some(invite.link);
                chat.sharing.copied = false;
            },
        );
    }

    fn stop_sharing(&mut self, share_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            move |api, workspace| api.stop_sharing(&workspace, &share_id),
            |chat, (), _, _| {
                chat.sharing.stopping = false;
                chat.sharing.link = None;
                chat.sharing.share = Some(None);
            },
        );
    }

    pub(super) fn join_shared(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let link = self.join_link_input.read(cx).text().trim().to_string();
        let org = self.join_org_input.read(cx).text().trim().to_string();
        if !link.starts_with(INVITE_SCHEME) {
            self.problem = Some(format!(
                "That isn’t a link to a shared channel: one starts with {INVITE_SCHEME}"
            ));
            cx.notify();
            return;
        }
        if org.is_empty() {
            self.problem = Some("Say what your organization’s called, as they’ll see it.".into());
            cx.notify();
            return;
        }
        self.run(
            window,
            cx,
            move |api, workspace| api.join_shared(&workspace, &link, &org),
            |chat, channel, window, cx| {
                chat.join_link_input.update(cx, |input, cx| {
                    input.take_text(window, cx);
                });
                let id = channel.id.clone();
                chat.upsert(channel);
                chat.select(id, window, cx);
            },
        );
    }

    /// Someone's organization, if they're from another.
    pub(super) fn org_of(&self, user_id: &str) -> Option<String> {
        self.profiles.get(user_id)?.external.clone()
    }

    /// The open channel's sharing, in its details, for owners and admins.
    pub(super) fn render_sharing(
        &self,
        channel: &Channel,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.may_share()
            || channel.kind == ChannelKind::Direct
            || channel.is_general()
            || channel.archived
        {
            return None;
        }
        let state = &self.sharing;
        let name = channel.name.clone();
        let mut section = div()
            .id("sharing")
            .max_w(px(460.))
            .flex()
            .flex_col()
            .gap(px(8.));
        match &state.share {
            Some(Some(share)) => {
                let said = if share.orgs.is_empty() {
                    "Shared, waiting for someone to join with the link.".to_string()
                } else {
                    format!("Shared with {}.", share.orgs.join(", "))
                };
                section = section.child(format!(
                    "{said} Their people see what’s said here, and say things too. Files stay here."
                ));
                if share.unsent > 0 {
                    section =
                        section.child(div().text_size(px(12.)).text_color(rgb(INK_SOFT)).child(
                            format!(
                                "{} to be sent: the hub can’t be reached just now.",
                                if share.unsent == 1 {
                                    "1 thing waits".to_string()
                                } else {
                                    format!("{} things wait", share.unsent)
                                }
                            ),
                        ));
                }
            }
            Some(None) => {
                section = section.child(div().text_color(rgb(INK_SOFT)).child(format!(
                    "Share #{name} with another company’s workspace, wherever it runs, as Slack \
                     Connect does."
                )));
            }
            None => {}
        }
        if let Some(link) = &state.link {
            let copied = link.clone();
            section = section.child(
                div()
                    .id("share-link")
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
                            .child(
                                "Send this to their owner or admin. It works once, for a week, \
                                 so treat it like a password.",
                            ),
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
                                    .child(link.clone()),
                            )
                            .child(
                                link_button(
                                    "copy-share-link",
                                    if state.copied { "Copied" } else { "Copy" },
                                )
                                .flex_none()
                                .on_click(cx.listener(
                                    move |chat, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copied.clone(),
                                        ));
                                        chat.sharing.copied = true;
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            );
        }
        match &state.share {
            Some(None) if !state.asking => {
                section = section.child(
                    link_button("share-channel", "Share with another organization…").on_click(
                        cx.listener(|chat, _, window, cx| {
                            chat.sharing.asking = true;
                            chat.problem = None;
                            window.focus(&chat.share_org_input.focus_handle(cx), cx);
                            cx.notify();
                        }),
                    ),
                );
            }
            Some(None) => {
                section =
                    section
                        .child(label("Your organization, as they’ll see it"))
                        .child(field(&self.share_org_input))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(16.))
                                .child(
                                    primary_button(
                                        "make-share-link",
                                        if self.busy {
                                            "One sec…"
                                        } else {
                                            "Make a link"
                                        },
                                    )
                                    .on_click(cx.listener(
                                        |chat, _, window, cx| chat.share_channel(window, cx),
                                    )),
                                )
                                .child(link_button("cancel-share", "Cancel").on_click(
                                    cx.listener(|chat, _, _, cx| {
                                        chat.sharing.asking = false;
                                        cx.notify();
                                    }),
                                )),
                        );
            }
            Some(Some(share)) if !state.stopping => {
                let more = share.share_id.clone();
                section = section.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            link_button(
                                "new-share-link",
                                if share.orgs.is_empty() {
                                    "A new link"
                                } else {
                                    "A link for one more organization"
                                },
                            )
                            .on_click(cx.listener(
                                move |chat, _, window, cx| {
                                    chat.new_share_link(more.clone(), window, cx)
                                },
                            )),
                        )
                        .child(
                            div()
                                .id("stop-sharing")
                                .text_color(rgb(CORAL))
                                .cursor_pointer()
                                .hover(|style| style.underline())
                                .on_click(cx.listener(|chat, _, _, cx| {
                                    chat.sharing.stopping = true;
                                    chat.problem = None;
                                    cx.notify();
                                }))
                                .child("Stop sharing"),
                        ),
                );
            }
            Some(Some(share)) => {
                let stop = share.share_id.clone();
                section = section.child(
                    div()
                        .px(px(12.))
                        .py(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .rounded(px(8.))
                        .bg(rgb(CORAL_WASH))
                        .child(format!(
                            "Stop sharing #{name}? Everything said stays here, and theirs stays \
                             with them. With only one organization left, it stops for them too."
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(16.))
                                .child(
                                    div()
                                        .id("confirm-stop-sharing")
                                        .h(px(30.))
                                        .px(px(12.))
                                        .flex()
                                        .items_center()
                                        .rounded(px(8.))
                                        .bg(rgb(CORAL))
                                        .text_color(rgb(PAPER))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |chat, _, window, cx| {
                                            chat.stop_sharing(stop.clone(), window, cx)
                                        }))
                                        .child(if self.busy {
                                            "One sec…"
                                        } else {
                                            "Stop sharing"
                                        }),
                                )
                                .child(link_button("cancel-stop-sharing", "Cancel").on_click(
                                    cx.listener(|chat, _, _, cx| {
                                        chat.sharing.stopping = false;
                                        cx.notify();
                                    }),
                                )),
                        ),
                );
            }
            None => {}
        }
        Some(
            div()
                .flex()
                .flex_col()
                .child(section_title("Other organizations"))
                .child(section)
                .into_any_element(),
        )
    }

    /// Joining a channel another organization shared, in "Create a
    /// channel", for owners and admins.
    pub(super) fn render_join_shared(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.may_share() {
            return None;
        }
        let typed = self.join_link_input.read(cx).text().trim().to_string();
        let looks_right = typed.starts_with(INVITE_SCHEME);
        Some(
            div()
                .id("join-shared")
                .w_full()
                .max_w(px(400.))
                .mt(px(24.))
                .pt(px(16.))
                .border_t_1()
                .border_color(rgb(LINE))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(section_title("Join another organization’s channel"))
                .child(div().text_size(px(13.)).text_color(rgb(INK_SOFT)).child(
                    "Another company shared a channel with you? Paste the link they \
                             sent, which starts with yaklet-connect:. It makes a private channel \
                             here, with you in it, to add whoever else should be.",
                ))
                .child(label("Link"))
                .child(field(&self.join_link_input))
                .when(!typed.is_empty() && !looks_right, |form| {
                    form.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(CORAL))
                            .child("That isn’t a link to a shared channel."),
                    )
                })
                .child(label("Your organization, as they’ll see it"))
                .child(field(&self.join_org_input))
                .child(div().h(px(4.)))
                .child(
                    div().child(
                        primary_button(
                            "join-shared-channel",
                            if self.busy { "Joining…" } else { "Join it" },
                        )
                        .on_click(cx.listener(|chat, _, window, cx| chat.join_shared(window, cx))),
                    ),
                )
                .into_any_element(),
        )
    }
}

/// An organization's name, in a pill beside someone from it.
pub(super) fn org_badge(org: String, size: f32) -> impl IntoElement {
    div()
        .flex_none()
        .max_w(px(160.))
        .truncate()
        .px(px(size * 0.45))
        .rounded(px(4.))
        .bg(rgb(BLUE_WASH))
        .text_size(px(size))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(BLUE_DEEP))
        .child(org)
}
