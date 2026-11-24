//! Agents, all in one place: every agent in the workspace, yours first,
//! each with its model and other settings to change right there; and the
//! dropdowns those are chosen from, with a search box for a long list such
//! as OpenCode's models.

use crate::acp::Setting;

use super::*;

/// Most of a dropdown's choices shown at once; typing narrows them.
const MOST_SHOWN: usize = 200;
/// A dropdown with more choices than this has a box to find one by name.
const SEARCHED_PAST: usize = 8;

/// A dropdown open for one of an agent's settings.
pub(super) struct OpenDropdown {
    agent_id: String,
    setting_id: String,
    /// Its button's anchor: when that isn't drawn, the dropdown closes.
    pub(super) key: String,
    /// The choice the arrow keys are on, among those shown.
    highlighted: usize,
    /// Where its button is, to open below it.
    opener: Rc<Cell<Bounds<Pixels>>>,
    /// Whether it has a box to find one by name.
    searched: bool,
    /// Its list's scroll, its own, so each opens at the top.
    scroll: ScrollHandle,
    /// What had the keys before it opened, to have them again after.
    return_focus: Option<FocusHandle>,
}

/// One of a dropdown's choices: a value, or `None` for the agent's default.
struct Choice {
    value: Option<String>,
    name: String,
    detail: String,
    /// The group it's listed under, as a provider.
    group: String,
}

/// How a model is paid for, as OpenCode lists them ("provider/model"):
/// what its dropdown lists it under, in this order, as the same model can
/// be in several, and only some cost anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Paid {
    /// OpenCode Go's: covered by its plan.
    Plan,
    /// Free, from whichever provider.
    Free,
    /// OpenCode Zen's: pay as you go, from OpenCode credits.
    Credits,
    /// Another provider's, on the owner's own account with it.
    Account,
}

/// How the model `value` is paid for, and its provider, if it's named as
/// OpenCode names them.
fn paid_for(value: &str) -> Option<(Paid, &str)> {
    let (provider, model) = value.split_once('/')?;
    let paid = if provider == "opencode-go" {
        Paid::Plan
    } else if model.ends_with("-free") || model.ends_with(":free") {
        Paid::Free
    } else if provider == "opencode" {
        Paid::Credits
    } else {
        Paid::Account
    };
    Some((paid, provider))
}

/// A provider's name, as it calls itself.
fn provider_title(provider: &str) -> String {
    match provider {
        "opencode" => "OpenCode Zen",
        "opencode-go" => "OpenCode Go",
        "openrouter" => "OpenRouter",
        "openai" => "OpenAI",
        "anthropic" => "Anthropic",
        "google" => "Google",
        "nvidia" => "NVIDIA",
        "cloudflare-ai-gateway" => "Cloudflare AI Gateway",
        "cloudflare-workers-ai" => "Cloudflare Workers AI",
        "deepseek" => "DeepSeek",
        "github-copilot" => "GitHub Copilot",
        other => other,
    }
    .to_string()
}

/// What models paid for so are listed under.
fn paid_heading(paid: Paid, provider: &str) -> String {
    match paid {
        Paid::Plan => "Covered by your OpenCode Go plan".to_string(),
        Paid::Free => "Free".to_string(),
        Paid::Credits => "OpenCode Zen: pay as you go, from OpenCode credits".to_string(),
        Paid::Account => format!("{}: billed to your own account", provider_title(provider)),
    }
}

/// A model's name on its dropdown's button: without its provider, with
/// how it's paid for, as "DeepSeek V4.1 Flash · Go plan".
fn model_label(value: &str, name: &str) -> String {
    let model = name.split_once('/').map_or(name, |(_, model)| model);
    match paid_for(value) {
        Some((Paid::Plan, _)) => format!("{model} · Go plan"),
        Some((Paid::Free, _)) => format!("{model} · free"),
        Some((Paid::Credits, _)) => format!("{model} · pay as you go"),
        Some((Paid::Account, provider)) => format!("{model} · {}", provider_title(provider)),
        None => name.to_string(),
    }
}

/// Where an agent runs, as its card says.
fn runs_where(chat: &Chat, agent_id: &str) -> &'static str {
    if chat.hosting.iter().any(|id| id == agent_id) {
        "Runs in this window"
    } else if chat.local_agents.contains(agent_id) {
        "Runs in another window on this computer"
    } else if chat.online.contains(agent_id) {
        "Runs on another computer"
    } else {
        "Not running"
    }
}

impl Chat {
    // --- The Agents pane ---

    /// Every agent here: yours, each with its settings to change, then
    /// everyone else's.
    pub(super) fn render_agents(&self, cx: &mut Context<Self>) -> AnyElement {
        let mine = self.my_agents();
        let mut others: Vec<String> = self
            .profiles
            .keys()
            .filter(|id| self.is_agent(id) && !self.is_my_agent(id) && !self.is_removed(id))
            .cloned()
            .collect();
        others.sort_by_key(|id| self.name(id).to_lowercase());
        let list = div()
            .id("agents-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(div().flex_1().min_w_0().text_color(rgb(INK_SOFT)).child(
                        "Agents run on a computer and take part here like anyone. Choose each \
                         one’s model and how it works: it’s used from its next question.",
                    ))
                    .child(
                        primary_button("agents-add", "Add an agent")
                            .flex_none()
                            .on_click(cx.listener(|chat, _, window, cx| {
                                chat.show(Pane::NewAgent, window, cx)
                            })),
                    ),
            )
            .child(section_title("Yours"))
            .when(mine.is_empty(), |list| {
                list.child(
                    div()
                        .text_color(rgb(INK_SOFT))
                        .child("You haven’t added one yet."),
                )
            })
            .children(mine.iter().map(|id| self.my_agent_card(id, cx)))
            .when(!others.is_empty(), |list| {
                list.child(div().h(px(6.)))
                    .child(section_title("Everyone else’s"))
                    .children(others.iter().map(|id| self.others_agent_row(id, cx)))
            })
            .children(self.problem_note());
        self.pane("Agents").child(list).into_any_element()
    }

    /// One of your agents: what it is and where it runs, its settings to
    /// change, and ways to talk to it or change the rest.
    fn my_agent_card(&self, agent_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let kind = self
            .agent_of(agent_id)
            .map_or("its kind", |agent| runtime_label(&agent.runtime));
        let what = self.agent_of(agent_id).map(agent_kind).unwrap_or_default();
        let (talk, edit) = (agent_id.to_string(), agent_id.to_string());
        let here = self.hosting.iter().any(|id| id == agent_id);
        let settings = if here {
            self.inline_settings(agent_id, kind, cx)
        } else {
            div()
                .text_size(px(12.))
                .text_color(rgb(INK_SOFT))
                .child(if self.local_agents.contains(agent_id) {
                    "Choose its model in the window that runs it."
                } else {
                    "Choose its model on the computer that runs it."
                })
                .into_any_element()
        };
        div()
            .id(ElementId::Name(format!("agent-card-{agent_id}").into()))
            .px(px(14.))
            .py(px(12.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(self.avatar_online(agent_id, 36., PAPER))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.name(agent_id)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(rgb(INK_SOFT))
                                    .child(format!("{what} · {}", runs_where(self, agent_id))),
                            ),
                    )
                    .child(
                        link_button(
                            ElementId::Name(format!("agent-talk-{agent_id}").into()),
                            "Message",
                        )
                        .on_click(cx.listener(
                            move |chat, _, window, cx| chat.open_agent(talk.clone(), window, cx),
                        )),
                    )
                    .child(
                        link_button(
                            ElementId::Name(format!("agent-edit-{agent_id}").into()),
                            "Name, picture and folder…",
                        )
                        .on_click(cx.listener(
                            move |chat, _, window, cx| chat.edit_agent(edit.clone(), window, cx),
                        )),
                    ),
            )
            .child(settings)
            .children(
                self.agent_host
                    .read(cx)
                    .last_problem(agent_id)
                    .map(|problem| {
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(CORAL))
                            .child(format!(
                                "Its last answer failed, as it said (shown only here): {problem}"
                            ))
                    }),
            )
            .into_any_element()
    }

    /// Someone else's agent: whose, what it is, and their profile on a
    /// click.
    fn others_agent_row(&self, agent_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let owner = self
            .agent_of(agent_id)
            .map(|agent| self.name(&agent.owner_id))
            .unwrap_or_default();
        let what = self.agent_of(agent_id).map(agent_kind).unwrap_or_default();
        let id = agent_id.to_string();
        div()
            .id(ElementId::Name(format!("agent-other-{agent_id}").into()))
            .px(px(8.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(BLUE_WASH)))
            .on_click(
                cx.listener(move |chat, _, window, cx| chat.show_profile(id.clone(), window, cx)),
            )
            .child(self.avatar_online(agent_id, 28., PAPER))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().truncate().child(self.name(agent_id)))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child(format!("{owner}’s · {what}")),
                    ),
            )
            .into_any_element()
    }

    /// An agent's settings side by side, as dropdowns, on its card.
    fn inline_settings(&self, agent_id: &str, kind: &str, cx: &mut Context<Self>) -> AnyElement {
        let offered = self.offered_settings(agent_id, cx).to_vec();
        if offered.is_empty() {
            return self.settings_unknown(agent_id, kind, cx);
        }
        let mut row = div().flex().flex_wrap().gap(px(12.));
        for setting in offered
            .iter()
            .filter(|setting| setting.is_model())
            .chain(offered.iter().filter(|setting| !setting.is_model()))
        {
            row = row.child(self.setting_field(agent_id, kind, setting, true, cx));
        }
        row.into_any_element()
    }

    /// While an agent hasn't said what it offers: why, and a way to ask.
    pub(super) fn settings_unknown(
        &self,
        agent_id: &str,
        kind: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let host = self.agent_host.read(cx);
        let finding = host.finding_settings(agent_id);
        let problem = host.find_problem(agent_id).map(str::to_string);
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(INK_SOFT))
                    .child(format!(
                        "Whichever model {kind} uses by default, until you choose: it says which \
                 models and modes it offers once it’s started."
                    )),
            )
            .children(
                problem
                    .filter(|_| !finding)
                    .map(|problem| div().text_color(rgb(CORAL)).child(problem)),
            )
            .child(if finding {
                div()
                    .text_color(rgb(INK_SOFT))
                    .child("Finding its models and modes…")
                    .into_any_element()
            } else {
                let id = agent_id.to_string();
                div()
                    .flex()
                    .child(
                        link_button(
                            ElementId::Name(format!("find-settings-{agent_id}").into()),
                            "Find its models and modes",
                        )
                        .on_click(cx.listener(move |chat, _, _, cx| {
                            chat.agent_host
                                .update(cx, |host, cx| host.find_settings(&id, cx));
                        })),
                    )
                    .into_any_element()
            })
            .into_any_element()
    }

    // --- Choosing a setting ---

    /// One of an agent's settings, its name above a dropdown showing what
    /// it's set to, with any warning below. `compact` on a card.
    pub(super) fn setting_field(
        &self,
        agent_id: &str,
        kind: &str,
        setting: &Setting,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chosen = self.chosen_setting(agent_id, &setting.id);
        let offered = chosen.as_ref().is_some_and(|chosen| setting.offers(chosen));
        let gone = chosen.is_some() && !offered;
        let unasking = chosen
            .as_ref()
            .filter(|_| offered)
            .is_some_and(|chosen| skips_asking(chosen));
        let shown = match chosen.as_ref().filter(|_| offered) {
            Some(value) => model_label(value, setting.name_of(value).unwrap_or(value)),
            None => match self.default_name(agent_id, setting, cx) {
                Some(name) => format!("{name} (its default)"),
                None => "Its default".to_string(),
            },
        };
        let key = format!("dropdown-{agent_id}-{}", setting.id);
        let open = self
            .dropdown
            .as_ref()
            .is_some_and(|open| open.agent_id == agent_id && open.setting_id == setting.id);
        let (id, setting_id, anchor) = (agent_id.to_string(), setting.id.clone(), key.clone());
        let button = div()
            .id(ElementId::Name(key.clone().into()))
            .relative()
            .h(px(32.))
            .when(compact, |button| button.w(px(220.)))
            .when(!compact, |button| button.w_full())
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(if open { BLUE } else { FIELD }))
            .bg(rgb(PAPER))
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(BLUE)))
            .child(remember_bounds(&self.anchors, key, self.frame))
            .on_click(cx.listener(move |chat, _, window, cx| {
                chat.open_dropdown(&id, &setting_id, &anchor, window, cx)
            }))
            .child(div().flex_1().min_w_0().truncate().child(shown))
            .child(icon("chevron-down", 14.).text_color(rgb(INK_SOFT)));
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .when(compact, |field| field.w(px(220.)))
            .child(if compact {
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK_SOFT))
                    .child(setting.name.clone())
                    .into_any_element()
            } else {
                label(setting.name.clone()).into_any_element()
            })
            .when(!compact && !setting.description.is_empty(), |field| {
                field.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .child(setting.description.clone()),
                )
            })
            .child(button)
            .when(gone, |field| {
                field.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(CORAL))
                        .child(format!(
                            "{kind} doesn’t offer what was chosen any more, so it uses its \
                             default."
                        )),
                )
            })
            .when(unasking, |field| {
                field.child(div().text_size(px(12.)).text_color(rgb(CORAL)).child(
                    "It won’t ask before running commands or changing files. A message in a \
                     conversation it reads could lead it to do anything you could, such as \
                     sharing a file with the vault’s secrets in it.",
                ))
            })
            .into_any_element()
    }

    /// What a setting is unless chosen, by name, once that's known.
    fn default_name(
        &self,
        agent_id: &str,
        setting: &Setting,
        cx: &Context<Self>,
    ) -> Option<String> {
        let value = self.agent_host.read(cx).default_of(agent_id, &setting.id)?;
        Some(model_label(&value, setting.name_of(&value)?))
    }

    /// Opens the dropdown for one of an agent's settings, below its button,
    /// or closes it if it's open.
    fn open_dropdown(
        &mut self,
        agent_id: &str,
        setting_id: &str,
        anchor: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let again = self
            .dropdown
            .as_ref()
            .is_some_and(|open| open.agent_id == agent_id && open.setting_id == setting_id);
        self.close_dropdown(window, cx);
        if again {
            return;
        }
        let Some((_, bounds)) = self.anchors.borrow().drawn.get(anchor).copied() else {
            return;
        };
        let Some(setting) = self.setting_of(agent_id, setting_id, cx) else {
            return;
        };
        let opener = Rc::new(Cell::new(bounds));
        self.anchors.borrow_mut().followed = Some((anchor.to_string(), opener.clone()));
        let searched = setting.values.len() > SEARCHED_PAST;
        self.model_filter_input.update(cx, |input, cx| {
            input.take_text(window, cx);
            input.set_suggesting(true, cx);
        });
        self.dropdown = Some(OpenDropdown {
            agent_id: agent_id.to_string(),
            setting_id: setting_id.to_string(),
            key: anchor.to_string(),
            highlighted: 0,
            opener,
            searched,
            scroll: ScrollHandle::new(),
            return_focus: window.focused(cx),
        });
        // On what's chosen, which is listed first after its default.
        let chosen = self
            .chosen_setting(agent_id, setting_id)
            .filter(|value| setting.offers(value));
        let highlighted = self
            .dropdown_choices(cx)
            .iter()
            .position(|choice| choice.value == chosen)
            .unwrap_or(0);
        if let Some(open) = self.dropdown.as_mut() {
            open.highlighted = highlighted;
        }
        // The keys go to it: its box, or the list itself.
        if searched {
            window.focus(&self.model_filter_input.focus_handle(cx), cx);
        } else {
            window.focus(&self.dropdown_focus, cx);
        }
        cx.notify();
    }

    pub(super) fn close_dropdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.dropdown.take() else {
            return;
        };
        self.anchors.borrow_mut().followed = None;
        let had_keys = self.model_filter_input.focus_handle(cx).is_focused(window)
            || self.dropdown_focus.is_focused(window);
        self.model_filter_input.update(cx, |input, cx| {
            input.take_text(window, cx);
            input.set_suggesting(false, cx);
        });
        // Back to what had them, as a form's box.
        if had_keys && let Some(focus) = open.return_focus {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// Whether the open dropdown's box has the keys: the arrows, Return and
    /// Escape go to its choices.
    pub(super) fn dropdown_has_keys(&self, window: &Window, cx: &gpui::App) -> bool {
        self.dropdown.is_some() && self.model_filter_input.focus_handle(cx).is_focused(window)
    }

    /// What's typed in the open dropdown's box changed: its choices start
    /// over, at the top.
    pub(super) fn dropdown_typed(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.dropdown.as_mut() {
            open.highlighted = 0;
            open.scroll.scroll_to_item(0);
        }
        cx.notify();
    }

    /// Moves the dropdown's highlight by `by`, round its choices.
    pub(super) fn dropdown_move(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.dropdown_choices(cx).len();
        let Some(open) = self.dropdown.as_mut() else {
            return;
        };
        if count == 0 {
            return;
        }
        open.highlighted = (open.highlighted as isize + by).rem_euclid(count as isize) as usize;
        open.scroll.scroll_to_item(open.highlighted);
        cx.notify();
    }

    /// Chooses the dropdown's highlighted choice.
    pub(super) fn dropdown_pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.dropdown.as_ref() else {
            return;
        };
        let highlighted = open.highlighted;
        let mut choices = self.dropdown_choices(cx);
        if highlighted < choices.len() {
            let value = choices.swap_remove(highlighted).value;
            self.dropdown_choose(value, window, cx);
        }
    }

    /// Chooses `value` for the open dropdown's setting (`None` for its
    /// default), and closes it.
    fn dropdown_choose(
        &mut self,
        value: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = self.dropdown.as_ref() else {
            return;
        };
        let (agent_id, setting_id) = (open.agent_id.clone(), open.setting_id.clone());
        self.close_dropdown(window, cx);
        self.choose(&agent_id, &setting_id, value, cx);
    }

    /// The arrow keys, Return and Escape on a dropdown without a box,
    /// whose list has them.
    fn dropdown_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "up" => self.dropdown_move(-1, cx),
            "down" => self.dropdown_move(1, cx),
            "enter" | "space" => self.dropdown_pick(window, cx),
            "escape" => self.close_dropdown(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The setting `setting_id` an agent of yours offers.
    fn setting_of(&self, agent_id: &str, setting_id: &str, cx: &gpui::App) -> Option<Setting> {
        self.offered_settings(agent_id, cx)
            .iter()
            .find(|setting| setting.id == setting_id)
            .cloned()
    }

    /// The open dropdown's choices, as narrowed by its box: its default
    /// first, then what's offered that matches, so many at once.
    fn dropdown_choices(&self, cx: &gpui::App) -> Vec<Choice> {
        let Some(open) = self.dropdown.as_ref() else {
            return Vec::new();
        };
        let Some(setting) = self.setting_of(&open.agent_id, &open.setting_id, cx) else {
            return Vec::new();
        };
        let wanted = if open.searched {
            self.model_filter_input
                .read(cx)
                .text()
                .trim()
                .to_lowercase()
        } else {
            String::new()
        };
        let words: Vec<&str> = wanted.split_whitespace().collect();
        let matches = |text: String| words.iter().all(|word| text.contains(word));
        let default = self
            .agent_host
            .read(cx)
            .default_of(&open.agent_id, &setting.id)
            .and_then(|value| Some(model_label(&value, setting.name_of(&value)?)));
        let mut choices = Vec::new();
        if words.is_empty()
            || matches(format!("default {}", default.clone().unwrap_or_default()).to_lowercase())
        {
            choices.push(Choice {
                value: None,
                name: "Its default".to_string(),
                detail: default.unwrap_or_else(|| "Whichever it uses unless told".to_string()),
                group: String::new(),
            });
        }
        // With nothing typed, what's chosen comes first, however far down
        // the list it is, so it's always there to keep.
        let chosen = self
            .chosen_setting(&open.agent_id, &open.setting_id)
            .filter(|value| words.is_empty() && setting.offers(value));
        let first = setting
            .values
            .iter()
            .filter(|value| chosen.as_ref() == Some(&value.value));
        let mut rest: Vec<&crate::acp::SettingValue> = setting
            .values
            .iter()
            .filter(|value| chosen.as_ref() != Some(&value.value))
            .filter(|value| {
                let paid = paid_for(&value.value)
                    .map(|(paid, provider)| paid_heading(paid, provider))
                    .unwrap_or_default();
                matches(
                    format!(
                        "{} {} {} {} {paid}",
                        value.name, value.value, value.group, value.description
                    )
                    .to_lowercase(),
                )
            })
            .collect();
        // Those a plan covers first, then free ones, then those that cost,
        // each in the agent's order.
        rest.sort_by_key(|value| paid_for(&value.value).map(|(paid, _)| paid));
        choices.extend(first.chain(rest.into_iter().take(MOST_SHOWN)).map(|value| {
            // "provider/model", as OpenCode names them: under how it's paid
            // for, with a free one's provider beside it.
            let model = value
                .name
                .split_once('/')
                .map_or(value.name.as_str(), |(_, model)| model);
            let (group, name, from) = match paid_for(&value.value) {
                Some((paid, provider)) if value.group.is_empty() => (
                    paid_heading(paid, provider),
                    model.to_string(),
                    (paid == Paid::Free).then(|| format!("From {}", provider_title(provider))),
                ),
                _ => (value.group.clone(), value.name.clone(), None),
            };
            let detail = if skips_asking(&value.value) {
                format!("{} It won’t ask you first.", value.description)
                    .trim()
                    .to_string()
            } else if value.description.is_empty() {
                from.unwrap_or_default()
            } else {
                value.description.clone()
            };
            Choice {
                value: Some(value.value.clone()),
                name,
                detail,
                group,
            }
        }));
        choices
    }

    /// The open dropdown, below its button: a box to find a choice by name
    /// in a long list, and the choices, grouped as the agent groups them.
    pub(super) fn render_dropdown(
        &self,
        viewport: gpui::Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.dropdown.as_ref()?;
        let setting = self.setting_of(&open.agent_id, &open.setting_id, cx)?;
        let chosen = self
            .chosen_setting(&open.agent_id, &open.setting_id)
            .filter(|value| setting.offers(value));
        let choices = self.dropdown_choices(cx);
        let matching = if open.searched {
            let wanted = self
                .model_filter_input
                .read(cx)
                .text()
                .trim()
                .to_lowercase();
            let words: Vec<&str> = wanted.split_whitespace().collect();
            setting
                .values
                .iter()
                .filter(|value| {
                    let text = format!(
                        "{} {} {} {}",
                        value.name, value.value, value.group, value.description
                    )
                    .to_lowercase();
                    words.iter().all(|word| text.contains(word))
                })
                .count()
        } else {
            setting.values.len()
        };
        let mut group = String::new();
        let mut rows = Vec::new();
        for (n, choice) in choices.iter().enumerate() {
            let header = (!choice.group.is_empty() && choice.group != group).then(|| {
                group = choice.group.clone();
                div()
                    .pt(px(8.))
                    .pb(px(2.))
                    .px(px(10.))
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK_SOFT))
                    .child(choice.group.clone())
            });
            let picked = choice.value == chosen;
            rows.push(
                div().flex().flex_col().children(header).child(
                    div()
                        .id(("dropdown-choice", n))
                        .px(px(10.))
                        .py(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(n == open.highlighted, |row| row.bg(rgb(BLUE_TINT)))
                        .hover(|row| row.bg(rgb(BLUE_TINT)))
                        .on_click({
                            let value = choice.value.clone();
                            cx.listener(move |chat, _, window, cx| {
                                chat.dropdown_choose(value.clone(), window, cx)
                            })
                        })
                        .child(div().w(px(14.)).flex_none().when(picked, |mark| {
                            mark.child(icon("check", 14.).text_color(rgb(BLUE)))
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .truncate()
                                        .when(picked, |name| name.font_weight(FontWeight::SEMIBOLD))
                                        .child(choice.name.clone()),
                                )
                                .when(!choice.detail.is_empty(), |text| {
                                    text.child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(rgb(INK_SOFT))
                                            .child(choice.detail.clone()),
                                    )
                                }),
                        ),
                ),
            );
        }
        let width = open.opener.get().size.width.max(px(340.));
        let opener = open.opener.clone();
        let more = matching.saturating_sub(MOST_SHOWN);
        // As tall as fits below its button, or above it, whichever has more
        // room, so it never covers the button.
        let button = open.opener.get();
        let room = (viewport.height - button.bottom()).max(button.top()) - px(16.);
        let around = px(12.)
            + if open.searched { px(60.) } else { px(0.) }
            + if more > 0 { px(26.) } else { px(0.) };
        let list_height = (room - around).clamp(px(120.), px(360.));
        let panel = div()
            .id("setting-dropdown")
            .w(width)
            .p(px(4.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(PAPER))
            .shadow_lg()
            .occlude()
            .track_focus(&self.dropdown_focus)
            .when(!open.searched, |panel| {
                panel.on_key_down(cx.listener(Self::dropdown_key))
            })
            .on_mouse_down_out(
                cx.listener(move |chat, event: &MouseDownEvent, window, cx| {
                    if !opener.get().contains(&event.position) {
                        chat.close_dropdown(window, cx);
                    }
                }),
            )
            .when(open.searched, |panel| {
                panel.child(div().p(px(4.)).child(field(&self.model_filter_input)))
            })
            .child(
                div()
                    .id("dropdown-choices")
                    .max_h(list_height)
                    .overflow_y_scroll()
                    .track_scroll(&open.scroll)
                    .children(rows)
                    .when(choices.is_empty(), |list| {
                        list.child(
                            div()
                                .px(px(10.))
                                .py(px(8.))
                                .text_color(rgb(INK_SOFT))
                                .child("Nothing matches that."),
                        )
                    }),
            )
            .when(more > 0, |panel| {
                panel.child(
                    div()
                        .px(px(10.))
                        .pb(px(4.))
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .child(format!("{more} more: type to narrow them.")),
                )
            });
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .attach(open.opener.get(), Anchor::BottomLeft)
                    .offset(point(px(0.), px(4.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(panel),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    // --- The sidebar ---

    /// "All agents", under Agents: every agent here, and their settings.
    pub(super) fn all_agents_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.pane == Pane::Agents;
        div()
            .id("all-agents")
            .mx(px(8.))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_color(rgb(if chosen { BLUE_DEEP } else { INK_SOFT }))
            .when(chosen, |row| row.bg(rgb(BLUE_WASH)))
            .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
            .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
            .on_click(cx.listener(|chat, _, window, cx| chat.show(Pane::Agents, window, cx)))
            .child(
                div()
                    .w(px(20.))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .child(icon("list", 14.).text_color(rgb(INK_SOFT))),
            )
            .child("All agents")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_say_how_theyre_paid_for() {
        assert_eq!(
            paid_for("opencode-go/deepseek-v4.1-flash"),
            Some((Paid::Plan, "opencode-go"))
        );
        assert_eq!(
            paid_for("opencode/deepseek-v4.1-flash-free"),
            Some((Paid::Free, "opencode"))
        );
        assert_eq!(
            paid_for("openrouter/meta/llama-3:free"),
            Some((Paid::Free, "openrouter"))
        );
        assert_eq!(
            paid_for("opencode/deepseek-v4.1-flash"),
            Some((Paid::Credits, "opencode"))
        );
        assert_eq!(
            paid_for("nvidia/deepseek-ai/deepseek-v4.1-flash"),
            Some((Paid::Account, "nvidia"))
        );
        assert_eq!(paid_for("claude-opus-5-5"), None);
        assert!(Paid::Plan < Paid::Free && Paid::Free < Paid::Credits);
        assert!(Paid::Credits < Paid::Account);
        assert_eq!(
            model_label(
                "opencode-go/deepseek-v4.1-flash",
                "opencode-go/DeepSeek V4.1 Flash"
            ),
            "DeepSeek V4.1 Flash · Go plan"
        );
        assert_eq!(
            model_label(
                "opencode/deepseek-v4.1-flash",
                "opencode/DeepSeek V4.1 Flash"
            ),
            "DeepSeek V4.1 Flash · pay as you go"
        );
        assert_eq!(
            paid_heading(Paid::Account, "openrouter"),
            "OpenRouter: billed to your own account"
        );
        assert_eq!(model_label("opus", "Opus"), "Opus");
    }
}
