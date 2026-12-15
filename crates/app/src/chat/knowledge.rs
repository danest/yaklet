//! The desktop library, and the same server operations exposed through MCP.
use super::*;
use serde::de::DeserializeOwned;
use yaklet_protocol::knowledge::{
    self as kb, Access, Document, Draft, Library, Operation, Permission,
};

pub(super) struct State {
    generation: u64,
    scope: String,
    data: Option<Library>,
    open: Option<Document>,
    history: Vec<Document>,
    editing: bool,
    permissions: Option<std::collections::BTreeMap<String, Permission>>,
    collection_name: Entity<TextInput>,
    sources: Vec<String>,
    review_only: bool,
    watch: u64,
    pending: bool,
    search: Entity<TextInput>,
    path: Entity<TextInput>,
    body: Entity<TextInput>,
    note: Entity<TextInput>,
    days: Entity<TextInput>,
    results: Option<kb::Results>,
}

impl State {
    pub(super) fn new(cx: &mut Context<Chat>) -> Self {
        let search = cx.new(|cx| TextInput::new("Search this collection", input_colors(), cx));
        cx.subscribe(&search, |chat, _, _: &Submitted, cx| {
            chat.search_library(0, cx)
        })
        .detach();
        Self {
            generation: 0,
            scope: kb::COMPANY.into(),
            data: None,
            open: None,
            history: vec![],
            editing: false,
            permissions: None,
            collection_name: cx.new(|cx| TextInput::new("Collection name", input_colors(), cx)),
            sources: vec![],
            review_only: false,
            watch: 0,
            pending: false,
            results: None,
            search,
            path: cx.new(|cx| TextInput::new("support/refunds.md", input_colors(), cx)),
            body: cx
                .new(|cx| TextInput::new("Write in Markdown", input_colors(), cx).multiline(14)),
            note: cx.new(|cx| TextInput::new("What changed?", input_colors(), cx)),
            days: cx.new(|cx| TextInput::new("Review interval in days", input_colors(), cx)),
        }
    }

    pub(super) fn clear(&mut self) {
        self.generation += 1;
        self.data = None;
        self.open = None;
        self.history.clear();
        self.editing = false;
        self.permissions = None;
        self.sources.clear();
        self.review_only = false;
        self.watch += 1;
        self.pending = false;
        self.results = None;
    }
}

impl Chat {
    pub(super) fn knowledge_tool(
        &self,
        call: &mcp::Call,
        agent: &str,
        channel: &str,
        cx: &mut Context<Self>,
    ) {
        let reply = call.answer.clone();
        let operation = match agent_tools::knowledge_operation(&call.tool, &call.args) {
            Ok(op) => op,
            Err(err) => {
                let _ = reply.send(Err(err));
                return;
            }
        };
        if let Operation::Propose { draft } = &operation {
            let hidden = self.agent_host.read(cx).hidden();
            if [&draft.path, &draft.note, &draft.body]
                .iter()
                .any(|s| hidden.found_in(s))
            {
                let _ = reply.send(Err("Keep vault secrets out of knowledge.".into()));
                return;
            }
        }
        let request = kb::Request {
            collection: call.args["collection"]
                .as_str()
                .unwrap_or(kb::COMPANY)
                .to_owned(),
            agent: Some(kb::Context {
                agent_id: agent.to_owned(),
                channel_id: channel.to_owned(),
            }),
            operation,
        };
        let api = self.api.clone();
        let workspace = self.workspace_id.clone();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.knowledge::<serde_json::Value>(&workspace, &request)
                        .map(|value| value.to_string())
                })
                .await;
            let _ = reply.send(result);
        })
        .detach();
    }

    fn library_request<T: DeserializeOwned + Send + 'static>(
        &mut self,
        operation: Operation,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Chat, T, &mut Context<Chat>) + 'static,
    ) {
        let api = self.api.clone();
        let workspace = self.workspace_id.clone();
        let request = kb::Request {
            collection: self.library.scope.clone(),
            agent: None,
            operation,
        };
        self.library.generation += 1;
        let generation = self.library.generation;
        self.library.pending = true;
        self.problem = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.knowledge::<T>(&workspace, &request) })
                .await;
            this.update(cx, |chat, cx| {
                if chat.library.generation != generation || chat.pane != Pane::Knowledge {
                    return;
                }
                chat.library.pending = false;
                match result {
                    Ok(value) => done(chat, value, cx),
                    Err(problem) => {
                        if !chat.library.editing && chat.library.permissions.is_none() {
                            chat.library.clear()
                        }
                        chat.problem = Some(problem)
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn fetch_library(&mut self, scope: String, cx: &mut Context<Self>) {
        self.library.clear();
        self.library.scope = scope;
        self.library_request(Operation::List, cx, |chat, data, cx| {
            chat.library.data = Some(data);
            chat.watch_collection(cx);
            cx.notify()
        });
    }

    // Forget a restricted view after revocation, even if no other action is taken.
    fn watch_collection(&self, cx: &mut Context<Self>) {
        let scope = self.library.scope.clone();
        if scope == kb::COMPANY {
            return;
        }
        let watch = self.library.watch;
        let api = self.api.clone();
        let workspace = self.workspace_id.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                if !this
                    .read_with(cx, |chat, _| {
                        chat.library.watch == watch && chat.pane == Pane::Knowledge
                    })
                    .unwrap_or(false)
                {
                    break;
                }
                let (api, workspace, collection) = (api.clone(), workspace.clone(), scope.clone());
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        api.knowledge::<Vec<kb::Collection>>(
                            &workspace,
                            &kb::Request {
                                collection,
                                agent: None,
                                operation: Operation::Collections,
                            },
                        )
                    })
                    .await;
                if result.is_err() {
                    this.update(cx, |chat, cx| {
                        if chat.library.watch == watch {
                            chat.library.clear();
                            chat.problem = Some(
                                "Couldn’t verify collection access. Open the library again.".into(),
                            );
                            cx.notify()
                        }
                    })
                    .ok();
                    break;
                }
            }
        })
        .detach();
    }

    fn search_library(&mut self, offset: usize, cx: &mut Context<Self>) {
        let query = self.library.search.read(cx).text().trim().to_string();
        if query.is_empty() {
            self.library.results = None;
            cx.notify();
            return;
        }
        self.library_request(
            Operation::Search {
                query,
                path: String::new(),
                literal: false,
                offset,
            },
            cx,
            |chat, results, cx| {
                chat.library.results = Some(results);
                cx.notify()
            },
        );
    }

    fn change_library(&mut self, operation: Operation, cx: &mut Context<Self>) {
        if self.library.pending {
            return;
        }
        self.library_request(operation, cx, |chat, _: serde_json::Value, cx| {
            chat.fetch_library(chat.library.scope.clone(), cx)
        });
    }

    fn open_document(&mut self, id: String, version: Option<u32>, cx: &mut Context<Self>) {
        self.library_request(Operation::Read { id, version }, cx, |chat, document, cx| {
            chat.library.open = Some(document);
            cx.notify()
        });
    }

    fn edit_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.library;
        let d = state.open.as_ref();
        for (input, value) in [
            (&state.path, d.map(|d| d.path.clone()).unwrap_or_default()),
            (
                &state.body,
                d.and_then(|d| d.body.clone()).unwrap_or_default(),
            ),
            (&state.days, d.map_or(90, |d| d.review_days).to_string()),
            (&state.note, String::new()),
        ] {
            input.update(cx, |input, cx| input.set_text(value, window, cx));
        }
        state.sources = d
            .map(|d| d.sources.iter().map(|s| s.id.clone()).collect())
            .unwrap_or_default();
        state.editing = true;
        window.focus(&state.path.focus_handle(cx), cx);
        cx.notify()
    }

    fn save_document(&mut self, cx: &mut Context<Self>) {
        let s = &self.library;
        let current = s.open.as_ref();
        let draft = Draft {
            id: current.map(|d| d.id.clone()),
            base: current.map_or(0, |d| d.version),
            body: s.body.read(cx).text().to_string(),
            path: s.path.read(cx).text().trim().into(),
            note: s.note.read(cx).text().trim().into(),
            review_days: s.days.read(cx).text().trim().parse().unwrap_or(0),
            sources: s.sources.clone(),
        };
        self.change_library(Operation::Save { draft }, cx)
    }

    fn edit_collection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = &self.library.data else {
            return;
        };
        let Some(me) = self.me.as_ref() else { return };
        let mut grants = data.grants.clone();
        grants.retain(|id, _| data.candidates.iter().any(|p| &p.id == id));
        grants.insert(me.clone(), Permission::Manage);
        self.library.permissions = Some(grants);
        let name = data
            .collections
            .iter()
            .find(|c| c.id == self.library.scope && c.id != kb::COMPANY)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        self.library
            .collection_name
            .update(cx, |i, cx| i.set_text(name, window, cx));
        window.focus(&self.library.collection_name.focus_handle(cx), cx);
        cx.notify()
    }

    fn permission_form(&self, data: &Library, base: u32, cx: &mut Context<Self>) -> Div {
        let grants = self.library.permissions.as_ref().unwrap();
        let title = if base == 0 {
            "New restricted collection"
        } else {
            "Manage access"
        };
        let help = "Only selected members have access to this collection and its full history. \
                    Managers can change access. Add a second manager for continuity.";
        let mut form = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(heading_text(16.).child(title))
            .child(help)
            .child(field(&self.library.collection_name));
        for (i, p) in data
            .candidates
            .iter()
            .enumerate()
            .filter(|(_, p)| p.agent_owner.is_none())
        {
            let mut row = div()
                .flex()
                .flex_wrap()
                .gap(px(12.))
                .child(div().flex_1().child(p.name.clone()));
            if self.me.as_ref() == Some(&p.id) {
                row = row.child("Manager (you)");
            } else {
                for (j, (role, name)) in [
                    (None, "None"),
                    (Some(Permission::Read), "Read"),
                    (Some(Permission::Edit), "Edit"),
                    (Some(Permission::Manage), "Manage"),
                ]
                .into_iter()
                .enumerate()
                {
                    let id = p.id.clone();
                    row = row.child(
                        link_button(("grant", i * 4 + j), name)
                            .when(grants.get(&id).copied() == role, |b| {
                                b.font_weight(FontWeight::BOLD).text_color(rgb(INK))
                            })
                            .on_click(cx.listener(move |chat, _, _, cx| {
                                if let Some(g) = &mut chat.library.permissions {
                                    if let Some(r) = role {
                                        g.insert(id.clone(), r);
                                    } else {
                                        g.remove(&id);
                                        if let Some(data) = &chat.library.data {
                                            for agent in data
                                                .candidates
                                                .iter()
                                                .filter(|a| a.agent_owner.as_ref() == Some(&id))
                                            {
                                                g.remove(&agent.id);
                                            }
                                        }
                                    }
                                    cx.notify();
                                }
                            })),
                    );
                }
            }
            form = form.child(row);
        }
        let help = "An approved agent can read this collection in a direct chat with its authorized \
                    owner. The agent’s model provider may receive the text.";
        form = form
            .child(heading_text(15.).child("Approved agents"))
            .child(help);
        for (i, p) in data.candidates.iter().enumerate() {
            let Some(owner) = p.agent_owner.as_ref().filter(|id| grants.contains_key(*id)) else {
                continue;
            };
            let id = p.id.clone();
            let name = data
                .candidates
                .iter()
                .find(|p| p.id == *owner)
                .map(|p| p.name.as_str())
                .unwrap_or("");
            let mark = if grants.contains_key(&id) {
                "✓"
            } else {
                "○"
            };
            form = form.child(
                link_button(("grant-agent", i), format!("{mark} {} · {name}", p.name)).on_click(
                    cx.listener(move |chat, _, _, cx| {
                        if let Some(g) = &mut chat.library.permissions {
                            if g.remove(&id).is_none() {
                                g.insert(id.clone(), Permission::Agent);
                            }
                            cx.notify()
                        }
                    }),
                ),
            );
        }
        form.child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(
                    primary_button(
                        "save-grants",
                        if base == 0 {
                            "Create collection"
                        } else {
                            "Save access"
                        },
                    )
                    .on_click(cx.listener(move |chat, _, _, cx| {
                        if chat.library.pending {
                            return;
                        }
                        let name = chat.library.collection_name.read(cx).text().to_string();
                        let Some(grants) = chat.library.permissions.clone() else {
                            return;
                        };
                        chat.library_request(
                            Operation::SetCollection { name, base, grants },
                            cx,
                            |chat, id, cx| chat.fetch_library(id, cx),
                        );
                    })),
                )
                .child(link_button("cancel-grants", "Cancel").on_click(cx.listener(
                    |chat, _, _, cx| {
                        chat.library.permissions = None;
                        cx.notify()
                    },
                ))),
        )
    }

    pub(super) fn knowledge_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("knowledge-row")
            .mx(px(8.))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(6.))
            .cursor_pointer()
            .when(self.pane == Pane::Knowledge, |row| {
                row.bg(rgb(BLUE_WASH)).text_color(rgb(BLUE_DEEP))
            })
            .hover(|row| row.bg(rgb(SIDEBAR_HOVER)))
            .on_click(cx.listener(|chat, _, window, cx| chat.show(Pane::Knowledge, window, cx)))
            .child(
                div()
                    .w(px(18.))
                    .flex()
                    .justify_center()
                    .child(icon("list", 14.)),
            )
            .child("Knowledge")
    }

    pub(super) fn render_knowledge(&self, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.library;
        let mut pane = self.pane("Knowledge", cx).children(self.problem_note());
        if s.pending {
            pane = pane.child("Loading…")
        }
        let Some(data) = &s.data else {
            return pane
                .when(!s.pending, |p| {
                    p.child(link_button("retry-kb", "Open company library").on_click(
                        cx.listener(|chat, _, _, cx| chat.fetch_library(kb::COMPANY.into(), cx)),
                    ))
                })
                .into_any_element();
        };
        let current = data.collections.iter().find(|c| c.id == s.scope).unwrap();
        let editor = current.permission != Permission::Read;
        let mut list = div()
            .id("knowledge-body")
            .flex_1()
            .overflow_y_scroll()
            .pr(px(8.))
            .pb(px(18.));
        let actions = || {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.))
                .py(px(8.))
        };
        let muted = |text: String| {
            div()
                .text_size(px(13.))
                .text_color(rgb(INK_SOFT))
                .child(text)
        };
        if s.permissions.is_some() {
            list = list.child(self.permission_form(data, current.version, cx));
        } else if s.editing {
            let explanation = if s.scope == kb::COMPANY {
                "All full workspace members can read this. Use a restricted collection for sensitive information."
            } else {
                "Restricted collection"
            };
            list = list
                .child(heading_text(16.).child(format!("Save to {}", current.name)))
                .child(muted(explanation.into()))
                .child("Path")
                .child(field(&s.path))
                .child("Markdown")
                .child(field(&s.body))
                .child("Change summary")
                .child(field(&s.note))
                .child("Review every (days)")
                .child(field(&s.days));
            let mut sources = actions();
            for (i, d) in data.documents.iter().enumerate() {
                if s.open.as_ref().is_some_and(|open| open.id == d.id)
                    || (d.archived && !s.sources.contains(&d.id))
                {
                    continue;
                }
                let id = d.id.clone();
                let mark = if s.sources.contains(&id) {
                    "✓"
                } else {
                    "○"
                };
                sources = sources.child(
                    link_button(("track-source", i), format!("{mark} {}", d.path)).on_click(
                        cx.listener(move |chat, _, _, cx| {
                            let tracked = &mut chat.library.sources;
                            if tracked.contains(&id) {
                                tracked.retain(|source| source != &id)
                            } else if tracked.len() < 8 {
                                tracked.push(id.clone())
                            }
                            cx.notify()
                        }),
                    ),
                );
            }
            list = list
                .child("Track changes to these sources (up to 8)")
                .child(sources);
            let save = primary_button("save-doc", "Save revision")
                .on_click(cx.listener(|chat, _, _, cx| chat.save_document(cx)));
            let cancel =
                link_button("cancel-doc", "Cancel").on_click(cx.listener(|chat, _, _, cx| {
                    chat.library.editing = false;
                    cx.notify()
                }));
            list = list.child(actions().child(save).child(cancel));
        } else if let Some(d) = &s.open {
            let id = d.id.clone();
            let version = d.version;
            let latest = data
                .documents
                .iter()
                .find(|doc| doc.id == id)
                .map_or(version, |doc| doc.version);
            let active = !d.archived && latest == version;
            list = list
                .child(
                    link_button("up-kb", format!("← {}", current.name)).on_click(cx.listener(
                        |chat, _, _, cx| {
                            chat.library.open = None;
                            chat.library.history.clear();
                            cx.notify()
                        },
                    )),
                )
                .child(heading_text(18.).child(d.path.clone()))
                .child(muted(format!(
                    "v{} · {} · {} · Review by {}",
                    version,
                    d.author,
                    d.note,
                    local(d.due_ms()).date()
                )))
                .children(
                    d.warnings
                        .iter()
                        .map(|w| div().text_color(rgb(CORAL)).child(w.clone())),
                )
                .child(div().py(px(14.)).child(d.body.clone().unwrap_or_default()))
                .children(
                    d.sources.iter().map(|source| {
                        muted(format!("Source · {} v{}", source.path, source.version))
                    }),
                );
            let history = id.clone();
            list = list.child(
                actions()
                    .child(link_button("doc-history", "History").on_click(cx.listener(
                        move |chat, _, _, cx| {
                            chat.library_request(
                                Operation::History {
                                    id: history.clone(),
                                    before: None,
                                },
                                cx,
                                |chat, h, cx| {
                                    chat.library.history = h;
                                    cx.notify()
                                },
                            )
                        },
                    )))
                    .when(editor && active, |row| {
                        row.child(link_button("edit-doc", "Edit").on_click(
                            cx.listener(|chat, _, window, cx| chat.edit_document(window, cx)),
                        ))
                        .child(
                            link_button("review-doc", "Confirm current").on_click(cx.listener({
                                let id = id.clone();
                                move |chat, _, _, cx| {
                                    chat.change_library(
                                        Operation::Review {
                                            id: id.clone(),
                                            base: version,
                                        },
                                        cx,
                                    )
                                }
                            })),
                        )
                    })
                    .when(editor && !active, |row| {
                        row.child(
                            link_button("restore-doc", "Restore as new revision").on_click(
                                cx.listener(move |chat, _, _, cx| {
                                    chat.change_library(
                                        Operation::Restore {
                                            id: id.clone(),
                                            version,
                                            base: latest,
                                        },
                                        cx,
                                    )
                                }),
                            ),
                        )
                    }),
            );
            for revision in &s.history {
                let (id, v) = (revision.id.clone(), revision.version);
                list = list.child(
                    div().py(px(5.)).child(
                        link_button(
                            ("revision", v as usize),
                            format!("v{v} · {} · {}", revision.author, revision.note),
                        )
                        .on_click(cx.listener(move |chat, _, _, cx| {
                            chat.open_document(id.clone(), Some(v), cx)
                        })),
                    ),
                );
            }
        } else {
            list = list.child(actions().children(data.collections.iter().enumerate().map(
                |(i, c)| {
                    let scope = c.id.clone();
                    link_button(
                        ("collection", i),
                        format!(
                            "{}{}",
                            if scope == kb::COMPANY {
                                ""
                            } else {
                                "Restricted · "
                            },
                            c.name
                        ),
                    )
                    .when(scope == s.scope, |b| {
                        b.font_weight(FontWeight::BOLD).text_color(rgb(INK))
                    })
                    .on_click(cx.listener(move |chat, _, window, cx| {
                        chat.library
                            .search
                            .update(cx, |input, cx| input.set_text("", window, cx));
                        chat.fetch_library(scope.clone(), cx)
                    }))
                },
            )));
            if data.manager {
                let label = if current.id == kb::COMPANY {
                    "+ Restricted collection"
                } else {
                    "Manage access"
                };
                list = list.child(div().py(px(8.)).child(
                    link_button("manage-access", label).on_click(
                        cx.listener(|chat, _, window, cx| chat.edit_collection(window, cx)),
                    ),
                ));
            }
            list = list.child(field(&s.search)).child(
                actions()
                    .child(
                        link_button("find-doc", "Search")
                            .on_click(cx.listener(|chat, _, _, cx| chat.search_library(0, cx))),
                    )
                    .child(link_button("reload-kb", "Refresh").on_click(cx.listener(
                        |chat, _, window, cx| {
                            chat.library
                                .search
                                .update(cx, |input, cx| input.set_text("", window, cx));
                            chat.fetch_library(chat.library.scope.clone(), cx)
                        },
                    )))
                    .child(
                        link_button(
                            "filter-overdue",
                            if s.review_only {
                                "All documents"
                            } else {
                                "Needs review"
                            },
                        )
                        .on_click(cx.listener(|chat, _, _, cx| {
                            chat.library.review_only = !chat.library.review_only;
                            cx.notify()
                        })),
                    )
                    .when(editor, |row| {
                        row.child(primary_button("new-doc", "New document").on_click(
                            cx.listener(|chat, _, window, cx| chat.edit_document(window, cx)),
                        ))
                    }),
            );
            let mut docs: Vec<_> = match &s.results {
                Some(r) => r.hits.iter().map(|h| &h.document).collect(),
                None => data.documents.iter().collect(),
            };
            if s.review_only {
                docs.retain(|d| !d.archived && !d.warnings.is_empty())
            }
            if docs.is_empty() {
                let explanation = if s.review_only || s.results.is_some() {
                    "No matching documents."
                } else {
                    "Use New document to start a guide or policy. A path like support/refunds.md groups related documents."
                };
                list = list.child(muted(explanation.into()))
            }
            for (i, d) in docs.into_iter().enumerate() {
                let id = d.id.clone();
                list = list.child(
                    div()
                        .py(px(9.))
                        .border_b_1()
                        .border_color(rgb(LINE))
                        .child(
                            link_button(("document", i), d.path.clone()).on_click(cx.listener(
                                move |chat, _, _, cx| chat.open_document(id.clone(), None, cx),
                            )),
                        )
                        .child(muted(format!(
                            "v{} · {} · Review by {}",
                            d.version,
                            d.owner,
                            local(d.due_ms()).date()
                        )))
                        .children(
                            d.warnings
                                .iter()
                                .map(|w| div().text_color(rgb(CORAL)).child(w.clone())),
                        ),
                );
            }
            if let Some(next) = s.results.as_ref().and_then(|r| r.next) {
                list = list
                    .child(link_button("more-docs", "Next results").on_click(
                        cx.listener(move |chat, _, _, cx| chat.search_library(next, cx)),
                    ));
            }
            if !data.proposals.is_empty() {
                list = list.child(muted(format!(
                    "{} proposals awaiting review in the web app.",
                    data.proposals.len()
                )));
            }
            if !data.agents.is_empty() {
                let help = "Access applies across the workspace. Restricted collections also require a separate grant and a one-to-one conversation.";
                list = list
                    .child(heading_text(15.).mt(px(18.)).child("Your agents"))
                    .child(muted(help.into()));
                for (i, a) in data.agents.iter().enumerate() {
                    let mut row = actions().child(a.name.clone());
                    for (j, (access, label)) in [
                        (Access::Off, "Off"),
                        (Access::Read, "Read"),
                        (Access::Propose, "Read and propose"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let agent_id = a.id.clone();
                        row = row.child(
                            link_button(("knowledge-access", i * 3 + j), label)
                                .when(a.access == access, |b| {
                                    b.font_weight(FontWeight::BOLD).text_color(rgb(INK))
                                })
                                .on_click(cx.listener(move |chat, _, _, cx| {
                                    chat.change_library(
                                        Operation::Access {
                                            agent_id: agent_id.clone(),
                                            access,
                                        },
                                        cx,
                                    )
                                })),
                        );
                    }
                    list = list.child(row);
                }
            }
        }
        pane.child(list).into_any_element()
    }
}
