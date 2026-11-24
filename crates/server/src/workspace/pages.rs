//! Pages: a channel's tabs beside its messages, each a small web page of
//! its own that the workspace keeps (see `docs/pages.md` and
//! `yaklet_protocol::pages`).
//!
//! - **Who:** whoever sees a channel sees its pages; whoever can write in
//!   it, but a guest, makes and changes them, or has an agent of theirs do
//!   it; whoever made one, and owners and admins, remove it.
//! - **Kept:** each version lists its files, whose bytes are in R2 under
//!   the page, named by their hash, so a file that doesn't change between
//!   versions is kept once. The newest [`PAGE_VERSIONS_KEPT`] are kept, to
//!   go back to.
//! - **Seen:** through an address the Worker signs (`lib.rs`), which works
//!   for an hour without signing in, so a frame or a window can load the
//!   page and its files. The Worker serves them sandboxed: a page's code
//!   runs on no site's origin, and can't reach anyone's session.

use base64::Engine;
use serde::Serialize;
use sha2::{Digest, Sha256};
use yaklet_protocol::pages::{
    MAX_PAGE_BYTES, MAX_PAGE_FILE_BYTES, MAX_PAGE_FILES, MAX_PAGE_NOTE_CHARS,
    MAX_PAGES_PER_CHANNEL, NewPage, PAGE_INDEX, PAGE_VERSIONS_KEPT, PageFile, PageFileInfo,
    PageInfo, PageVersion, RestorePage, UpdatePage, page_content_type, page_path_problem,
    page_title_problem,
};

use super::*;

#[derive(Deserialize)]
struct PageRow {
    id: String,
    channel_id: String,
    title: String,
    version: i64,
    created_by: String,
    created_at_ms: i64,
    updated_by: String,
    updated_at_ms: i64,
}

const PAGE_COLUMNS: &str =
    "id, channel_id, title, version, created_by, created_at_ms, updated_by, updated_at_ms";

/// One of a version's files, as it's kept: where its bytes are, by hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Kept {
    path: String,
    hash: String,
    size: u64,
    content_type: String,
}

#[derive(Deserialize)]
struct VersionRow {
    version: i64,
    files: String,
    made_by: String,
    made_at_ms: i64,
    note: Option<String>,
}

/// A file read from a page, for an agent: as text if it is, else base64.
#[derive(Serialize)]
pub(super) struct PageFileRead {
    path: String,
    content_type: String,
    size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    base64: Option<String>,
}

/// What a page's file is read by: its path, and a version, or the latest.
#[derive(Deserialize)]
pub(super) struct ReadPageFile {
    path: String,
    #[serde(default)]
    version: Option<u32>,
}

/// What the Worker asks for, to serve a page's file through a signed
/// address.
#[derive(Deserialize)]
pub(super) struct ServePage {
    page: String,
    version: u32,
    path: String,
}

impl Workspace {
    // --- Reading ---

    /// A channel's pages, with their files, for whoever sees it.
    pub(super) fn list_pages(&self, caller: &Identity, channel_id: &str) -> Api<Vec<PageInfo>> {
        let channel = self.visible_channel(channel_id, &caller.user_id)?;
        let rows: Vec<PageRow> = self
            .sql
            .exec(
                &format!(
                    "SELECT {PAGE_COLUMNS} FROM pages WHERE channel_id = ? ORDER BY created_at_ms"
                ),
                vec![channel.id.into()],
            )?
            .to_array()?;
        rows.into_iter().map(|row| self.page_info(row)).collect()
    }

    /// A page, with its files, for whoever sees its channel.
    pub(super) fn page_for(&self, caller: &Identity, page_id: &str) -> Api<PageInfo> {
        let (row, _) = self.seen_page(caller, page_id)?;
        self.page_info(row)
    }

    /// The versions of a page that are kept, newest first.
    pub(super) fn page_versions(&self, caller: &Identity, page_id: &str) -> Api<Vec<PageVersion>> {
        let (row, _) = self.seen_page(caller, page_id)?;
        let versions: Vec<VersionRow> = self
            .sql
            .exec(
                "SELECT version, files, made_by, made_at_ms, note FROM page_versions
                 WHERE page_id = ? ORDER BY version DESC",
                vec![row.id.into()],
            )?
            .to_array()?;
        Ok(versions
            .into_iter()
            .map(|version| {
                let files: Vec<Kept> = serde_json::from_str(&version.files).unwrap_or_default();
                PageVersion {
                    version: version.version as u32,
                    made_by: version.made_by,
                    made_at_ms: version.made_at_ms,
                    note: version.note.unwrap_or_default(),
                    files: files.len() as u32,
                    bytes: files.iter().map(|file| file.size).sum(),
                }
            })
            .collect())
    }

    /// One of a page's files, for an agent to read and change it.
    pub(super) async fn read_page_file(
        &self,
        caller: &Identity,
        page_id: &str,
        read: ReadPageFile,
    ) -> Api<PageFileRead> {
        let (row, _) = self.seen_page(caller, page_id)?;
        let version = read.version.unwrap_or(row.version as u32);
        let files = self.version_files(&row.id, version)?;
        let Some(file) = files.into_iter().find(|file| file.path == read.path) else {
            return fail(404, "That page has no file there.");
        };
        let bytes = self.page_bytes(&row.id, &file.hash).await?;
        let (text, base64) = match String::from_utf8(bytes) {
            Ok(text)
                if file.content_type.starts_with("text/")
                    || file.content_type.starts_with("application/json")
                    || file.content_type.starts_with("image/svg") =>
            {
                (Some(text), None)
            }
            Ok(text) => (
                None,
                Some(base64::engine::general_purpose::STANDARD.encode(text)),
            ),
            Err(error) => (
                None,
                Some(base64::engine::general_purpose::STANDARD.encode(error.into_bytes())),
            ),
        };
        Ok(PageFileRead {
            path: file.path,
            content_type: file.content_type,
            size: file.size,
            text,
            base64,
        })
    }

    /// That `caller` may see a page now: which version it's at, for the
    /// Worker to sign an address to it.
    pub(super) fn may_open_page(&self, caller: &Identity, page_id: &str) -> Api<u32> {
        let (row, _) = self.seen_page(caller, page_id)?;
        Ok(row.version as u32)
    }

    /// A page's file, for the Worker, which has checked the address's
    /// signature: its bytes and kind. A path that's empty or a folder is
    /// its `index.html`.
    pub(super) async fn serve_page(&self, serve: ServePage) -> Api<Response> {
        let Some(row) = self.page_row(&serve.page)? else {
            return fail(404, "That page is gone.");
        };
        let path = if serve.path.is_empty() || serve.path.ends_with('/') {
            format!("{}{PAGE_INDEX}", serve.path)
        } else {
            serve.path
        };
        if page_path_problem(&path).is_some() {
            return fail(404, "That page has no file there.");
        }
        let files = match self.version_files(&row.id, serve.version) {
            Ok(files) => files,
            Err(_) => return fail(404, "That version of the page is gone."),
        };
        let Some(file) = files.into_iter().find(|file| file.path == path) else {
            return fail(404, "That page has no file there.");
        };
        let object = self
            .env
            .bucket("FILES")?
            .get(self.page_key(&row.id, &file.hash)?)
            .execute()
            .await?;
        let Some(body) = object.as_ref().and_then(Object::body) else {
            return fail(404, "That file is missing.");
        };
        let headers = Headers::new();
        headers.set("Content-Type", &file.content_type)?;
        Ok(Response::from_body(body.response_body()?)?.with_headers(headers))
    }

    // --- Making and changing ---

    /// Makes a page on a channel, as `caller` or an agent of theirs, and
    /// tells everyone in it.
    pub(super) async fn create_page(
        &self,
        caller: &Identity,
        channel_id: &str,
        new: NewPage,
    ) -> Api<PageInfo> {
        let channel = self.writable_channel(channel_id, &caller.user_id)?;
        let author = self.page_author(caller, new.agent_id.as_deref(), &channel)?;
        let title = tidy_title(&new.title)?;
        let note = tidy_note(new.note.as_deref())?;
        let count = self.count(
            "SELECT COUNT(*) AS n FROM pages WHERE channel_id = ?",
            vec![channel.id.clone().into()],
        )?;
        if count >= MAX_PAGES_PER_CHANNEL as i64 {
            return fail(
                409,
                &format!(
                    "A channel can have up to {MAX_PAGES_PER_CHANNEL} pages. Remove one to add \
                     another."
                ),
            );
        }
        let sent = take_files(new.files)?;
        let page_id = random_hex(8)?;
        let files = settle(Vec::new(), &sent, &[])?;
        self.store_files(&page_id, &sent).await?;
        let now = now_ms();
        // After storing, which waited: still room, and the channel still
        // there to have it.
        let count = self.count(
            "SELECT COUNT(*) AS n FROM pages WHERE channel_id = ?",
            vec![channel.id.clone().into()],
        )?;
        if count >= MAX_PAGES_PER_CHANNEL as i64 {
            self.forget_page_files(&page_id, files.iter().map(|file| file.hash.clone()))
                .await;
            return fail(409, "That channel has as many pages as it can have.");
        }
        self.sql.exec(
            &format!("INSERT INTO pages ({PAGE_COLUMNS}) VALUES (?, ?, ?, 1, ?, ?, ?, ?)"),
            vec![
                page_id.clone().into(),
                channel.id.clone().into(),
                title.into(),
                author.clone().into(),
                now.into(),
                author.clone().into(),
                now.into(),
            ],
        )?;
        self.insert_version(&page_id, 1, &files, &author, note.as_deref())?;
        self.pages_changed(&channel.id)?;
        let row = self
            .page_row(&page_id)?
            .map_or_else(|| fail(500, "The page wasn’t kept."), Ok)?;
        self.page_info(row)
    }

    /// Changes a page, making a new version, and tells everyone in its
    /// channel.
    pub(super) async fn update_page(
        &self,
        caller: &Identity,
        page_id: &str,
        update: UpdatePage,
    ) -> Api<PageInfo> {
        let (row, channel) = self.written_page(caller, page_id)?;
        let author = self.page_author(caller, update.agent_id.as_deref(), &channel)?;
        let title = update.title.as_deref().map(tidy_title).transpose()?;
        let note = tidy_note(update.note.as_deref())?;
        for path in &update.remove {
            if let Some(problem) = page_path_problem(path) {
                return fail(400, &format!("{problem} ({path})"));
            }
        }
        let sent = take_files(update.files)?;
        // Checked against the version now, before storing anything.
        let before = self.version_files(&row.id, row.version as u32)?;
        let base = if update.replace_all {
            Vec::new()
        } else {
            before
        };
        settle(base, &sent, &update.remove)?;
        self.store_files(&row.id, &sent).await?;
        // Storing waited: on the version it's at now, which someone else
        // may have changed meanwhile, their changes kept.
        let Some(now_row) = self.page_row(&row.id)? else {
            return fail(404, "That page is gone.");
        };
        let before = self.version_files(&now_row.id, now_row.version as u32)?;
        let base = if update.replace_all {
            Vec::new()
        } else {
            before.clone()
        };
        let files = settle(base, &sent, &update.remove)?;
        let unchanged =
            files == before && title.as_ref().is_none_or(|title| *title == now_row.title);
        if unchanged {
            return self.page_info(now_row);
        }
        let version = now_row.version + 1;
        let now = now_ms();
        self.sql.exec(
            "UPDATE pages SET title = ?, version = ?, updated_by = ?, updated_at_ms = ?
             WHERE id = ?",
            vec![
                title.unwrap_or(now_row.title).into(),
                version.into(),
                author.clone().into(),
                now.into(),
                now_row.id.clone().into(),
            ],
        )?;
        self.insert_version(
            &now_row.id,
            version as u32,
            &files,
            &author,
            note.as_deref(),
        )?;
        self.let_go_of_old_versions(&now_row.id).await?;
        self.pages_changed(&now_row.channel_id)?;
        let row = self
            .page_row(&now_row.id)?
            .map_or_else(|| fail(404, "That page is gone."), Ok)?;
        self.page_info(row)
    }

    /// Makes a page as it was at a version that's kept, as a new version.
    pub(super) async fn restore_page(
        &self,
        caller: &Identity,
        page_id: &str,
        restore: RestorePage,
    ) -> Api<PageInfo> {
        let (row, channel) = self.written_page(caller, page_id)?;
        let author = self.page_author(caller, restore.agent_id.as_deref(), &channel)?;
        let files = match self.version_files(&row.id, restore.version) {
            Ok(files) => files,
            Err(_) => return fail(404, "That version of the page isn’t kept."),
        };
        if restore.version as i64 == row.version {
            return self.page_info(row);
        }
        let version = row.version + 1;
        self.sql.exec(
            "UPDATE pages SET version = ?, updated_by = ?, updated_at_ms = ? WHERE id = ?",
            vec![
                version.into(),
                author.clone().into(),
                now_ms().into(),
                row.id.clone().into(),
            ],
        )?;
        let note = format!("As version {} was", restore.version);
        self.insert_version(&row.id, version as u32, &files, &author, Some(&note))?;
        self.let_go_of_old_versions(&row.id).await?;
        self.pages_changed(&row.channel_id)?;
        let row = self
            .page_row(&row.id)?
            .map_or_else(|| fail(404, "That page is gone."), Ok)?;
        self.page_info(row)
    }

    /// Removes a page: whoever made it, or whose agent did, or an owner
    /// or admin who sees its channel.
    pub(super) async fn remove_page(&self, caller: &Identity, page_id: &str) -> Api<()> {
        let (row, _) = self.seen_page(caller, page_id)?;
        let made_it = row.created_by == caller.user_id
            || self.owner_of(&row.created_by)?.as_deref() == Some(caller.user_id.as_str());
        let manages = !caller.guest && caller.role.unwrap_or_default().manages_people();
        if !made_it && !manages {
            return fail(
                403,
                "Only whoever made a page, and owners and admins, can remove it.",
            );
        }
        let versions: Vec<VersionRow> = self
            .sql
            .exec(
                "SELECT version, files, made_by, made_at_ms, note FROM page_versions
                 WHERE page_id = ?",
                vec![row.id.clone().into()],
            )?
            .to_array()?;
        self.sql.exec(
            "DELETE FROM pages WHERE id = ?",
            vec![row.id.clone().into()],
        )?;
        self.sql.exec(
            "DELETE FROM page_versions WHERE page_id = ?",
            vec![row.id.clone().into()],
        )?;
        self.pages_changed(&row.channel_id)?;
        let hashes: HashSet<String> = versions
            .iter()
            .flat_map(|version| {
                serde_json::from_str::<Vec<Kept>>(&version.files).unwrap_or_default()
            })
            .map(|file| file.hash)
            .collect();
        self.forget_page_files(&row.id, hashes.into_iter()).await;
        Ok(())
    }

    // --- Kept ---

    fn page_row(&self, page_id: &str) -> Api<Option<PageRow>> {
        Ok(self
            .sql
            .exec(
                &format!("SELECT {PAGE_COLUMNS} FROM pages WHERE id = ?"),
                vec![page_id.into()],
            )?
            .to_array()?
            .pop())
    }

    /// A page `caller` sees, and its channel.
    fn seen_page(&self, caller: &Identity, page_id: &str) -> Api<(PageRow, Channel)> {
        let missing = || fail(404, "No such page.");
        let Some(row) = self.page_row(page_id)? else {
            return missing();
        };
        match self.visible_channel(&row.channel_id, &caller.user_id) {
            Ok(channel) => Ok((row, channel)),
            Err(_) => missing(),
        }
    }

    /// A page `caller` may change: one in a channel they can write in.
    fn written_page(&self, caller: &Identity, page_id: &str) -> Api<(PageRow, Channel)> {
        let (row, _) = self.seen_page(caller, page_id)?;
        let channel = self.writable_channel(&row.channel_id, &caller.user_id)?;
        Ok((row, channel))
    }

    /// Who's making or changing a page in `channel`: `caller`, or an agent
    /// of theirs that's still here, can be in the channel, and isn't kept
    /// out of it as agents are out of a shared one. Never a guest.
    fn page_author(
        &self,
        caller: &Identity,
        agent_id: Option<&str>,
        channel: &Channel,
    ) -> Api<String> {
        if caller.guest {
            return fail(403, "Guests can’t make or change pages.");
        }
        let Some(agent_id) = agent_id else {
            return Ok(caller.user_id.clone());
        };
        self.agents_on()?;
        let owned = self.owner_of(agent_id)?.as_deref() == Some(caller.user_id.as_str());
        if !owned || self.person(agent_id)?.is_none_or(|person| person.removed) {
            return fail(403, "That isn’t an agent of yours.");
        }
        if !channel.visible_to(agent_id) {
            return fail(403, "Your agent isn’t in that channel.");
        }
        if self.share_in(&channel.id)?.is_some() {
            return fail(
                403,
                "Agents stay out of channels shared with other organizations.",
            );
        }
        Ok(agent_id.to_string())
    }

    fn page_info(&self, row: PageRow) -> Api<PageInfo> {
        let files = self.version_files(&row.id, row.version as u32)?;
        Ok(PageInfo {
            files: files
                .into_iter()
                .map(|file| PageFileInfo {
                    path: file.path,
                    size: file.size,
                    content_type: file.content_type,
                })
                .collect(),
            id: row.id,
            channel_id: row.channel_id,
            title: row.title,
            version: row.version as u32,
            created_by: row.created_by,
            created_at_ms: row.created_at_ms,
            updated_by: row.updated_by,
            updated_at_ms: row.updated_at_ms,
        })
    }

    fn version_files(&self, page_id: &str, version: u32) -> Api<Vec<Kept>> {
        #[derive(Deserialize)]
        struct FilesRow {
            files: String,
        }
        let row = self
            .sql
            .exec(
                "SELECT files FROM page_versions WHERE page_id = ? AND version = ?",
                vec![page_id.into(), (version as i64).into()],
            )?
            .to_array::<FilesRow>()?
            .pop();
        match row {
            Some(row) => serde_json::from_str(&row.files)
                .map_err(|_| Failure(500, "A page’s files are muddled.".into())),
            None => fail(404, "That version of the page isn’t kept."),
        }
    }

    fn insert_version(
        &self,
        page_id: &str,
        version: u32,
        files: &[Kept],
        made_by: &str,
        note: Option<&str>,
    ) -> Api<()> {
        let files =
            serde_json::to_string(files).map_err(|error| Failure(500, error.to_string()))?;
        self.sql.exec(
            "INSERT INTO page_versions (page_id, version, files, made_by, made_at_ms, note)
             VALUES (?, ?, ?, ?, ?, ?)",
            vec![
                page_id.into(),
                (version as i64).into(),
                files.into(),
                made_by.into(),
                now_ms().into(),
                note.map(str::to_string).into(),
            ],
        )?;
        Ok(())
    }

    /// Lets go of a page's versions past the newest [`PAGE_VERSIONS_KEPT`],
    /// and of the files only they had.
    async fn let_go_of_old_versions(&self, page_id: &str) -> Api<()> {
        let versions: Vec<VersionRow> = self
            .sql
            .exec(
                "SELECT version, files, made_by, made_at_ms, note FROM page_versions
                 WHERE page_id = ? ORDER BY version DESC",
                vec![page_id.into()],
            )?
            .to_array()?;
        if versions.len() <= PAGE_VERSIONS_KEPT {
            return Ok(());
        }
        let (kept, old) = versions.split_at(PAGE_VERSIONS_KEPT);
        let still: HashSet<String> = kept
            .iter()
            .flat_map(|version| {
                serde_json::from_str::<Vec<Kept>>(&version.files).unwrap_or_default()
            })
            .map(|file| file.hash)
            .collect();
        let gone: HashSet<String> = old
            .iter()
            .flat_map(|version| {
                serde_json::from_str::<Vec<Kept>>(&version.files).unwrap_or_default()
            })
            .map(|file| file.hash)
            .filter(|hash| !still.contains(hash))
            .collect();
        let oldest_kept = kept.last().map_or(0, |version| version.version);
        self.sql.exec(
            "DELETE FROM page_versions WHERE page_id = ? AND version < ?",
            vec![page_id.into(), oldest_kept.into()],
        )?;
        self.forget_page_files(page_id, gone.into_iter()).await;
        Ok(())
    }

    /// Where a page's file is kept in R2.
    fn page_key(&self, page_id: &str, hash: &str) -> Api<String> {
        let Some(name) = self.workspace_name()? else {
            return fail(500, "The workspace’s name isn’t known yet.");
        };
        Ok(format!("{name}/pages/{page_id}/{hash}"))
    }

    async fn page_bytes(&self, page_id: &str, hash: &str) -> Api<Vec<u8>> {
        let object = self
            .env
            .bucket("FILES")?
            .get(self.page_key(page_id, hash)?)
            .execute()
            .await?;
        let Some(body) = object.as_ref().and_then(Object::body) else {
            return fail(404, "That file is missing.");
        };
        Ok(body.bytes().await?)
    }

    /// Keeps the files sent in R2, each by its hash.
    async fn store_files(&self, page_id: &str, sent: &[Sent]) -> Api<()> {
        let bucket = self.env.bucket("FILES")?;
        for file in sent {
            bucket
                .put(self.page_key(page_id, &file.hash)?, file.bytes.clone())
                .http_metadata(HttpMetadata {
                    content_type: Some(file.content_type.to_string()),
                    ..Default::default()
                })
                .execute()
                .await?;
        }
        Ok(())
    }

    /// Lets go of files' bytes, as well as it can: a failure leaves them,
    /// unseen, as nothing names them.
    async fn forget_page_files(&self, page_id: &str, hashes: impl Iterator<Item = String>) {
        let keys: Result<Vec<String>, Failure> =
            hashes.map(|hash| self.page_key(page_id, &hash)).collect();
        let (Ok(keys), Ok(bucket)) = (keys, self.env.bucket("FILES")) else {
            return;
        };
        for chunk in keys.chunks(1000) {
            if let Err(error) = bucket.delete_multiple(chunk.to_vec()).await {
                console_error!("letting go of a page's files: {error}");
            }
        }
    }

    /// A channel's pages changed: its people hear, with its tabs as they
    /// are now.
    fn pages_changed(&self, channel_id: &str) -> Api<()> {
        let channel = self.channel(channel_id)?;
        self.send_to_channel(&channel, &ServerMsg::Channel(channel.clone()).to_json());
        Ok(())
    }
}

/// A file sent to make or change a page, read and checked.
struct Sent {
    path: String,
    bytes: Vec<u8>,
    hash: String,
    content_type: &'static str,
}

/// The files sent, read from base64 and checked: plain paths of kinds a
/// page serves, each once, none too big.
fn take_files(files: Vec<PageFile>) -> Api<Vec<Sent>> {
    if files.len() > MAX_PAGE_FILES {
        return fail(
            400,
            &format!("A page can have up to {MAX_PAGE_FILES} files."),
        );
    }
    let mut sent: Vec<Sent> = Vec::with_capacity(files.len());
    for file in files {
        if let Some(problem) = page_path_problem(&file.path) {
            return fail(400, &format!("{problem} ({})", shown_path(&file.path)));
        }
        if sent.iter().any(|other| other.path == file.path) {
            return fail(400, &format!("{} is there twice.", file.path));
        }
        // Base64 of more than the most a file can be is refused unread.
        if file.content.len() > MAX_PAGE_FILE_BYTES / 3 * 4 + 8 {
            return fail(
                413,
                &format!("{} is bigger than a page’s file can be, 2 MB.", file.path),
            );
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(file.content.trim())
            .map_err(|_| Failure(400, format!("{} isn’t in base64.", file.path)))?;
        if bytes.len() > MAX_PAGE_FILE_BYTES {
            return fail(
                413,
                &format!("{} is bigger than a page’s file can be, 2 MB.", file.path),
            );
        }
        let content_type = page_content_type(&file.path).unwrap_or("application/octet-stream");
        sent.push(Sent {
            hash: hex(&Sha256::digest(&bytes)),
            path: file.path,
            bytes,
            content_type,
        });
    }
    Ok(sent)
}

/// A page's files from `base`, those sent replacing any at the same path,
/// and those in `remove` gone; checked for being a page still.
fn settle(base: Vec<Kept>, sent: &[Sent], remove: &[String]) -> Api<Vec<Kept>> {
    let mut files: Vec<Kept> = base
        .into_iter()
        .filter(|file| !remove.contains(&file.path))
        .filter(|file| !sent.iter().any(|new| new.path == file.path))
        .collect();
    files.extend(sent.iter().map(|file| Kept {
        path: file.path.clone(),
        hash: file.hash.clone(),
        size: file.bytes.len() as u64,
        content_type: file.content_type.to_string(),
    }));
    files.sort_by(|a, b| a.path.cmp(&b.path));
    if files.len() > MAX_PAGE_FILES {
        return fail(
            400,
            &format!("A page can have up to {MAX_PAGE_FILES} files."),
        );
    }
    if files.iter().map(|file| file.size).sum::<u64>() > MAX_PAGE_BYTES as u64 {
        return fail(413, "A page’s files can come to 5 MB at most.");
    }
    if !files.iter().any(|file| file.path == PAGE_INDEX) {
        return fail(400, "A page needs an index.html, which it opens with.");
    }
    Ok(files)
}

fn tidy_title(title: &str) -> Api<String> {
    match page_title_problem(title) {
        Some(problem) => fail(400, problem),
        None => Ok(title.trim().to_string()),
    }
}

fn tidy_note(note: Option<&str>) -> Api<Option<String>> {
    let Some(note) = note.map(str::trim).filter(|note| !note.is_empty()) else {
        return Ok(None);
    };
    if note.chars().count() > MAX_PAGE_NOTE_CHARS {
        return fail(400, "A version's note is up to 200 characters.");
    }
    Ok(Some(visible(note)))
}

/// A path as a refusal shows it: tidied and short.
fn shown_path(path: &str) -> String {
    visible(path).chars().take(60).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn file(path: &str, content: &[u8]) -> PageFile {
        PageFile {
            path: path.to_string(),
            content: base64::engine::general_purpose::STANDARD.encode(content),
        }
    }

    #[test]
    fn files_are_read_and_checked() {
        let sent = take_files(vec![
            file("index.html", b"<h1>Hi</h1>"),
            file("a.css", b"x"),
        ])
        .ok()
        .unwrap();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].content_type, "text/html; charset=utf-8");
        assert!(take_files(vec![file("../x.html", b"")]).is_err());
        assert!(take_files(vec![file("a.html", b"1"), file("a.html", b"2")]).is_err());
        assert!(
            take_files(vec![PageFile {
                path: "a.html".into(),
                content: "%%%".into()
            }])
            .is_err()
        );
        let big = vec![b'x'; MAX_PAGE_FILE_BYTES + 1];
        assert!(matches!(
            take_files(vec![file("a.js", &big)]),
            Err(Failure(413, _))
        ));
    }

    #[test]
    fn changes_settle_on_the_version_they_change() {
        let base = settle(
            Vec::new(),
            &take_files(vec![file("index.html", b"1"), file("a.css", b"a")])
                .ok()
                .unwrap(),
            &[],
        )
        .ok()
        .unwrap();
        let next = settle(
            base.clone(),
            &take_files(vec![file("b.js", b"b")]).ok().unwrap(),
            &["a.css".to_string()],
        )
        .ok()
        .unwrap();
        assert_eq!(
            next.iter()
                .map(|file| file.path.as_str())
                .collect::<Vec<_>>(),
            vec!["b.js", "index.html"]
        );
        // It still needs an index.html.
        assert!(settle(base, &[], &["index.html".to_string()]).is_err());
    }

    proptest! {
        // Whatever's sent as a file, reading it never panics, and what's
        // taken is a plain path of bytes no bigger than allowed.
        #[test]
        fn fuzzed_files_are_taken_or_refused(
            path in "\\PC{0,40}",
            content in "[A-Za-z0-9+/=% \\n]{0,200}",
        ) {
            if let Ok(sent) = take_files(vec![PageFile { path: path.clone(), content }]) {
                prop_assert_eq!(sent.len(), 1);
                prop_assert!(page_path_problem(&sent[0].path).is_none());
                prop_assert!(sent[0].bytes.len() <= MAX_PAGE_FILE_BYTES);
            }
        }

        // However changes are made, a settled page has its index, each path
        // once, and stays in its limits.
        #[test]
        fn fuzzed_changes_settle_into_a_page(
            names in proptest::collection::vec("[a-c]{1,2}\\.(html|css)", 0..8),
            remove in proptest::collection::vec("[a-c]{1,2}\\.(html|css)|index\\.html", 0..4),
        ) {
            let mut files = vec![file("index.html", b"i")];
            for name in &names {
                if !files.iter().any(|file| &file.path == name) {
                    files.push(file(name, name.as_bytes()));
                }
            }
            let sent = take_files(files).ok().unwrap();
            if let Ok(settled) = settle(Vec::new(), &sent, &remove) {
                prop_assert!(settled.iter().any(|file| file.path == PAGE_INDEX));
                let mut paths: Vec<&str> = settled.iter().map(|file| file.path.as_str()).collect();
                paths.dedup();
                prop_assert_eq!(paths.len(), settled.len());
            } else {
                prop_assert!(remove.iter().any(|path| path == PAGE_INDEX));
            }
        }
    }
}
