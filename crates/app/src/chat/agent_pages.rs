//! What an agent's page tools do (see `agent_tools.rs` and `docs/pages.md`):
//! list a channel's pages, make one on its conversation's channel, change
//! one, and read one's files, as its owner's app, which the server checks.
//!
//! - **Where:** a page is made and changed only on the conversation's own
//!   channel, so what an agent reads elsewhere can't have it put code on
//!   pages everywhere; one is listed or read on a channel the conversation
//!   can read, but not one shared with another organization, which agents
//!   stay out of.
//! - **What:** files from a folder in the agent's own folder (read away
//!   from the window, as a big one is slow), or given as text; never with
//!   any of the vault's secrets in them, nor in its title or note, as
//!   everyone in the channel sees a page.

use base64::Engine;
use yaklet_protocol::pages::{NewPage, PageFile, PageInfo, SetPageDatum, UpdatePage};

use super::*;

impl Chat {
    /// One of the page tools, `call.tool`, for a conversation in
    /// `conversation`, which can read `readable`.
    pub(super) fn page_tool(
        &self,
        call: &mcp::Call,
        conversation: &Channel,
        readable: &[&Channel],
        cx: &mut Context<Self>,
    ) {
        let reply = call.answer.clone();
        let refuse = |problem: String| {
            let _ = reply.send(Err(problem));
        };
        let Some(session) = self.tool_sessions.get(&call.token) else {
            return refuse("That conversation is over.".to_string());
        };
        let (agent_id, folder) = (session.agent_id.clone(), session.folder.clone());
        let args = call.args.clone();
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        // Agents stay out of channels shared with other organizations.
        let readable: Vec<&Channel> = readable
            .iter()
            .copied()
            .filter(|channel| channel.shared_with.is_empty())
            .collect();
        // The page `page_id` names, if it's on a channel this conversation
        // can read.
        let readable_page = |page_id: &str| {
            readable
                .iter()
                .any(|channel| channel.pages.iter().any(|page| page.id == page_id))
        };
        // Or on its own channel, which it may change.
        let own_page = |page_id: &str| conversation.pages.iter().any(|page| page.id == page_id);
        match call.tool.as_str() {
            "list_pages" => {
                let channel = match args["channel"]
                    .as_str()
                    .filter(|asked| !asked.trim().is_empty())
                {
                    Some(asked) => match agent_tools::find_channel(&readable, asked) {
                        Some(channel) => channel.id.clone(),
                        None => {
                            return refuse(
                                "No channel you can read from here is called that. list_channels \
                                 lists them."
                                    .to_string(),
                            );
                        }
                    },
                    None => conversation.id.clone(),
                };
                self.page_work(reply, cx, move || {
                    // The newest first, as people see them, and compact: a
                    // channel can have a hundred.
                    let mut pages = api.list_pages(&workspace, &channel)?;
                    pages.sort_by_key(|page| std::cmp::Reverse(page.updated_at_ms));
                    Ok(serde_json::to_string(&pages).unwrap_or_default())
                });
            }
            "read_page" => {
                let page = args["page_id"].as_str().unwrap_or_default().to_string();
                let path = args["path"].as_str().unwrap_or_default().to_string();
                if !readable_page(&page) {
                    return refuse(
                        "No page you can see from here has that id. list_pages lists them."
                            .to_string(),
                    );
                }
                self.page_work(reply, cx, move || {
                    let read = api.read_page(&workspace, &page, &path)?;
                    let mut said = serde_json::json!({
                        "path": read["path"],
                        "content_type": read["content_type"],
                        "size": read["size"],
                    });
                    match read["text"].as_str() {
                        Some(text) => said["text"] = serde_json::json!(text),
                        None => {
                            said["note"] = serde_json::json!(
                                "Not text: an image, font or the like, by its size."
                            );
                        }
                    }
                    Ok(serde_json::to_string_pretty(&said).unwrap_or_default())
                });
            }
            "make_page" | "update_page" => {
                let making = call.tool == "make_page";
                let page = args["page_id"].as_str().unwrap_or_default().to_string();
                if !making && !own_page(&page) {
                    return refuse(if readable_page(&page) {
                        "That page is on another channel: you change only this conversation's \
                         channel's pages. Ask there."
                            .to_string()
                    } else {
                        "No page on this conversation's channel has that id. list_pages lists \
                         them."
                            .to_string()
                    });
                }
                if making && conversation.archived {
                    return refuse("This conversation's channel is archived.".to_string());
                }
                let title = args["title"].as_str().map(str::to_string);
                if making && title.as_deref().is_none_or(|title| title.trim().is_empty()) {
                    return refuse(
                        "A page needs a title, as the channel's list of sites shows.".to_string(),
                    );
                }
                let note = args["note"].as_str().map(str::to_string);
                let remove: Vec<String> = args["remove"]
                    .as_array()
                    .map(|paths| {
                        paths
                            .iter()
                            .filter_map(|path| path.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                let from_folder = args["folder"]
                    .as_str()
                    .filter(|asked| !asked.trim().is_empty())
                    .map(str::to_string);
                let inline = match agent_tools::inline_page_files(&args) {
                    Ok(files) => files,
                    Err(problem) => return refuse(problem),
                };
                if from_folder.is_some() && !inline.is_empty() {
                    return refuse(
                        "Give a page's files as folder or as files, not both.".to_string(),
                    );
                }
                if making && from_folder.is_none() && inline.is_empty() {
                    return refuse(
                        "A page needs its files: folder, a folder in your folder with an \
                         index.html, or files, each a path and its text."
                            .to_string(),
                    );
                }
                // Nothing of the vault's goes on a page: checked with what's
                // hidden now, away from the window, with the folder read.
                let hidden = self.agent_host.read(cx).hidden();
                let channel = conversation.id.clone();
                let encode = |files: Vec<(String, Vec<u8>)>| -> Vec<PageFile> {
                    files
                        .into_iter()
                        .map(|(path, bytes)| PageFile {
                            path,
                            content: base64::engine::general_purpose::STANDARD.encode(bytes),
                        })
                        .collect()
                };
                let replace_all = from_folder.is_some();
                self.page_work(reply, cx, move || {
                    let (files, left_out) = match &from_folder {
                        Some(asked) => agent_tools::page_folder(&folder, asked)?,
                        None => (inline, Vec::new()),
                    };
                    let secret = |text: &str| hidden.found_in(text);
                    if let Some((path, _)) = files
                        .iter()
                        .find(|(_, bytes)| secret(&String::from_utf8_lossy(bytes)))
                    {
                        return Err(format!(
                            "{path} has one of the vault's secrets in it, and everyone in the \
                             channel sees a page. Leave it out."
                        ));
                    }
                    if title.as_deref().is_some_and(secret) || note.as_deref().is_some_and(secret) {
                        return Err(
                            "The title or note has one of the vault's secrets in it, and \
                             everyone in the channel sees them. Leave it out."
                                .to_string(),
                        );
                    }
                    let page: PageInfo = if making {
                        api.create_page(
                            &workspace,
                            &channel,
                            &NewPage {
                                title: title.unwrap_or_default(),
                                files: encode(files),
                                agent_id: Some(agent_id),
                                note,
                            },
                        )?
                    } else {
                        api.update_page(
                            &workspace,
                            &page,
                            &UpdatePage {
                                title,
                                files: encode(files),
                                remove,
                                replace_all,
                                agent_id: Some(agent_id),
                                note,
                            },
                        )?
                    };
                    let mut said = serde_json::json!({
                        "page_id": page.id,
                        "title": page.title,
                        "version": page.version,
                        "files": page.files.iter().map(|file| &file.path).collect::<Vec<_>>(),
                        "seen": "Under \"Sites\" on the channel, beside its messages, by everyone there, as it is now.",
                    });
                    if !left_out.is_empty() {
                        said["left_out"] = serde_json::json!(left_out);
                        said["left_out_why"] = serde_json::json!(
                            "Not kinds a page serves, or not plain paths."
                        );
                    }
                    Ok(serde_json::to_string_pretty(&said).unwrap_or_default())
                });
            }
            "page_data" => {
                let page = args["page_id"].as_str().unwrap_or_default().to_string();
                if !readable_page(&page) {
                    return refuse(
                        "No page you can see from here has that id. list_pages lists them."
                            .to_string(),
                    );
                }
                self.page_work(reply, cx, move || {
                    let data = api.page_data(&workspace, &page)?;
                    Ok(serde_json::to_string_pretty(&data).unwrap_or_default())
                });
            }
            "set_page_data" => {
                let page = args["page_id"].as_str().unwrap_or_default().to_string();
                if !own_page(&page) {
                    return refuse(
                        "You set only this conversation's channel's pages' values. list_pages \
                         lists them."
                            .to_string(),
                    );
                }
                let key = args["key"].as_str().unwrap_or_default().to_string();
                // Never by leaving it out: null removes one, said.
                let Some(value) = args.get("value").cloned() else {
                    return refuse("Say its value: any JSON, or null to remove it.".to_string());
                };
                // Nothing of the vault's goes on a page.
                let hidden = self.agent_host.read(cx).hidden();
                self.page_work(reply, cx, move || {
                    if hidden.found_in(&key)
                        || json_strings(&value).any(|text| hidden.found_in(text))
                    {
                        return Err(
                            "That has one of the vault's secrets in it, and everyone who sees \
                             the page sees its values. Leave it out."
                                .to_string(),
                        );
                    }
                    let set = api.set_page_datum(
                        &workspace,
                        &page,
                        &SetPageDatum {
                            key,
                            value,
                            agent_id: Some(agent_id),
                        },
                    )?;
                    Ok(serde_json::to_string_pretty(&set).unwrap_or_default())
                });
            }
            _ => refuse(format!("No tool called {}.", call.tool)),
        }
    }

    /// Does a page tool's work away from the window, and answers with it.
    fn page_work(
        &self,
        reply: std::sync::mpsc::Sender<Result<String, String>>,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> api::Result<String> + Send + 'static,
    ) {
        cx.spawn(async move |_, cx| {
            let done = cx.background_executor().spawn(async move { work() }).await;
            let _ = reply.send(done);
        })
        .detach();
    }
}

/// Every string in a JSON value, keys and all, as they are (not as JSON
/// writes them, escaped), to look for a secret in.
fn json_strings(value: &serde_json::Value) -> Box<dyn Iterator<Item = &str> + '_> {
    match value {
        serde_json::Value::String(text) => Box::new(std::iter::once(text.as_str())),
        serde_json::Value::Array(items) => Box::new(items.iter().flat_map(json_strings)),
        serde_json::Value::Object(fields) => Box::new(
            fields
                .iter()
                .flat_map(|(key, value)| std::iter::once(key.as_str()).chain(json_strings(value))),
        ),
        _ => Box::new(std::iter::empty()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_string_in_a_value_is_looked_at_as_it_is() {
        let value =
            serde_json::json!({ "a\"key": ["x", { "deep": "sk-\"quoted\\secret" }], "n": 1 });
        let strings: Vec<&str> = json_strings(&value).collect();
        assert!(strings.contains(&"a\"key"));
        assert!(strings.contains(&"sk-\"quoted\\secret"));
        assert!(strings.contains(&"x"));
        assert_eq!(strings.len(), 5);
    }
}
