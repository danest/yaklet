//! What an agent's page tools do (see `agent_tools.rs` and `docs/pages.md`):
//! list a channel's pages, make one on its conversation's channel, change
//! one, and read one's files, as its owner's app, which the server checks.
//!
//! - **Where:** a page is made on the conversation's own channel; one is
//!   changed or read only on a channel the conversation can read.
//! - **What:** files from a folder in the agent's own folder, or given as
//!   text; never one with any of the vault's secrets in it, as everyone in
//!   the channel sees a page.

use base64::Engine;
use yaklet_protocol::pages::{NewPage, PageFile, PageInfo, UpdatePage};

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
        // The page `page_id` names, if it's on a channel this conversation
        // can read.
        let readable_page = |page_id: &str| {
            readable.iter().find_map(|channel| {
                channel
                    .pages
                    .iter()
                    .find(|page| page.id == page_id)
                    .map(|_| channel.id.clone())
            })
        };
        match call.tool.as_str() {
            "list_pages" => {
                let channel = match args["channel"]
                    .as_str()
                    .filter(|asked| !asked.trim().is_empty())
                {
                    Some(asked) => match agent_tools::find_channel(readable, asked) {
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
                    let pages = api.list_pages(&workspace, &channel)?;
                    Ok(serde_json::to_string_pretty(&pages).unwrap_or_default())
                });
            }
            "read_page" => {
                let page = args["page_id"].as_str().unwrap_or_default().to_string();
                let path = args["path"].as_str().unwrap_or_default().to_string();
                if readable_page(&page).is_none() {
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
                if !making && readable_page(&page).is_none() {
                    return refuse(
                        "No page you can see from here has that id. list_pages lists them."
                            .to_string(),
                    );
                }
                if making && conversation.archived {
                    return refuse("This conversation's channel is archived.".to_string());
                }
                let title = args["title"].as_str().map(str::to_string);
                if making && title.as_deref().is_none_or(|title| title.trim().is_empty()) {
                    return refuse("A page needs a title, as its tab shows.".to_string());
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
                // Nothing of the vault's goes on a page.
                let host = self.agent_host.clone();
                let channel = conversation.id.clone();
                let hidden_check = move |files: &[(String, Vec<u8>)], cx: &gpui::App| {
                    files.iter().find_map(|(path, bytes)| {
                        let text = String::from_utf8_lossy(bytes);
                        (host.read(cx).redact(&text) != text).then(|| path.clone())
                    })
                };
                // Read from the folder here, quickly, to check before
                // sending.
                let (files, left_out) = match &from_folder {
                    Some(asked) => match agent_tools::page_folder(&folder, asked) {
                        Ok(read) => read,
                        Err(problem) => return refuse(problem),
                    },
                    None => (inline, Vec::new()),
                };
                if let Some(path) = hidden_check(&files, cx) {
                    return refuse(format!(
                        "{path} has one of the vault's secrets in it, and everyone in the \
                         channel sees a page. Leave it out."
                    ));
                }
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
                        "seen": "As a tab on the channel, beside its messages, by everyone there, as it is now.",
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
