//! Pages: a channel's sites beside its messages, each a small web page of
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
//!   page and its files. The Worker serves them sandboxed, from R2, by each
//!   version's manifest (its list of files, kept beside them), without
//!   waking this object: a page's code runs on no site's origin, and can't
//!   reach anyone's session.
//! - **One change at a time** in a workspace ([`PageWriting`]): a change
//!   waits for R2, and two never interleave there, so one can't let go of
//!   a file another is about to name, and this object holds one page's
//!   files in memory at most.

use base64::Engine;
use serde::Serialize;
use sha2::{Digest, Sha256};
use yaklet_protocol::pages::{
    MAX_PAGE_BYTES, MAX_PAGE_DATA_BYTES, MAX_PAGE_DATA_KEYS, MAX_PAGE_DATA_VALUE_BYTES,
    MAX_PAGE_FILE_BYTES, MAX_PAGE_FILES, MAX_PAGE_MESSAGES, MAX_PAGE_NOTE_CHARS,
    MAX_PAGES_PER_CHANNEL, NewPage, PAGE_INDEX, PAGE_VERSIONS_KEPT, PageChannel, PageDatum,
    PageFile, PageFileInfo, PageInfo, PageMessage, PagePublishedAt, PageVersion, RestorePage,
    SetPageDatum, UpdatePage, page_content_type, page_data_key_problem, page_path_problem,
    page_title_problem,
};

use super::*;

mod requests;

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
/// A version's list of them is its manifest, kept in R2 too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub(crate) path: String,
    pub(crate) hash: String,
    pub(crate) size: u64,
    pub(crate) content_type: String,
}

/// Where a page's file is kept in R2, by its hash, under its workspace.
pub(crate) fn page_file_key(workspace: &str, page_id: &str, hash: &str) -> String {
    format!("{workspace}/pages/{page_id}/{hash}")
}

/// What a public address shows, kept in R2 for the Worker: the
/// workspace, page and version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PublishedPointer {
    pub(crate) workspace: String,
    pub(crate) page: String,
    pub(crate) version: u32,
}

/// Where what a public address shows is kept in R2: apart from every
/// workspace's files, as no workspace's name starts with a dot.
pub(crate) fn published_key(publish_id: &str) -> String {
    format!(".published/{publish_id}.json")
}

/// Where a version's manifest is kept in R2: beside its files, never named
/// as one (a hash has no dot).
pub(crate) fn page_manifest_key(workspace: &str, page_id: &str, version: u32) -> String {
    format!("{workspace}/pages/{page_id}/v{version}.json")
}

/// What a page asks of its channel: up to how many of its newest messages.
#[derive(Deserialize)]
pub(super) struct ReadPageChannel {
    #[serde(default)]
    limit: Option<usize>,
}

/// How many times someone may set a page's values in ten seconds: plenty
/// for a person clicking, or a page saving as they type, and no flood. Its
/// viewers together, three times that.
const PAGE_DATA_SETS_PER_10S: u32 = 40;
/// How many times someone's page may read its values or channel in ten
/// seconds, and its viewers together, ten times that.
const PAGE_READS_PER_10S: u32 = 100;

/// How long a page's change waits for another's in the workspace to finish.
const PAGE_WRITE_WAIT_MS: i64 = 90_000;

/// A page's change under way: while it's held, no other starts in this
/// workspace. Let go of when dropped, however the change ends.
pub(super) struct PageWriting<'a>(&'a Cell<bool>);

impl Drop for PageWriting<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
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

impl Workspace {
    /// Waits for any other page's change in this workspace to finish, then
    /// holds the turn until what it gives back is dropped.
    pub(super) async fn page_writing(&self) -> Api<PageWriting<'_>> {
        let started = now_ms();
        while self.page_writing.replace(true) {
            if now_ms() - started > PAGE_WRITE_WAIT_MS {
                return fail(
                    503,
                    "Another page is being saved in this workspace. Try again in a moment.",
                );
            }
            Delay::from(std::time::Duration::from_millis(150)).await;
        }
        Ok(PageWriting(&self.page_writing))
    }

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
    /// Worker to sign an address to it, and its public address's id, if
    /// it's published.
    pub(super) fn may_open_page(
        &self,
        caller: &Identity,
        page_id: &str,
    ) -> Api<(u32, Option<String>)> {
        let (row, _) = self.seen_page(caller, page_id)?;
        Ok((row.version as u32, self.publish_id(&row.id)?))
    }

    // --- Published ---

    /// Publishes a page at a public address (its id, which the Worker makes
    /// an address of), showing its version as it is now, until it's
    /// unpublished or this is asked again for a newer one: owners and
    /// admins, who see it, outside an archived channel, on a server with a
    /// site of pages' own (`PAGES_URL`), so a page anyone can see is never
    /// on yaklet's own.
    pub(super) async fn publish_page(&self, caller: &Identity, page_id: &str) -> Api<String> {
        let (row, channel) = self.seen_page(caller, page_id)?;
        if caller.guest || !caller.role.unwrap_or_default().manages_people() {
            return fail(
                403,
                "Only owners and admins publish pages, for anyone to see.",
            );
        }
        if channel.archived {
            return fail(
                403,
                &format!(
                    "#{} is archived: unarchive it to change its pages.",
                    channel.name
                ),
            );
        }
        if crate::pages_origin(&self.env).is_none() && !crate::dev_tools(&self.env) {
            return fail(
                409,
                "Publishing needs a site of pages' own, apart from yaklet's: set PAGES_URL (see \
                 the README).",
            );
        }
        let version = row.version as u32;
        if let Some(published) = self.published_at(&row.id)? {
            if published.version != version {
                // The pointer first: failing, it still shows what the row
                // says it does.
                self.keep_published_pointer(&published.id, &row.id, version)
                    .await?;
                self.sql.exec(
                    "UPDATE published_pages SET version = ?, published_by = ?, published_at_ms = ?
                     WHERE page_id = ?",
                    vec![
                        (version as i64).into(),
                        caller.user_id.clone().into(),
                        now_ms().into(),
                        row.id.clone().into(),
                    ],
                )?;
                self.pages_changed(&row.channel_id)?;
            }
            return Ok(published.id);
        }
        // The row first, so there's never a public address nothing names
        // (and nobody could take away).
        let publish_id = random_hex(16)?;
        self.sql.exec(
            "INSERT INTO published_pages (page_id, publish_id, published_by, published_at_ms, version)
             VALUES (?, ?, ?, ?, ?)",
            vec![
                row.id.clone().into(),
                publish_id.clone().into(),
                caller.user_id.clone().into(),
                now_ms().into(),
                (version as i64).into(),
            ],
        )?;
        if let Err(failure) = self
            .keep_published_pointer(&publish_id, &row.id, version)
            .await
        {
            let _ = self.sql.exec(
                "DELETE FROM published_pages WHERE page_id = ?",
                vec![row.id.clone().into()],
            );
            return Err(failure);
        }
        self.pages_changed(&row.channel_id)?;
        Ok(publish_id)
    }

    /// Takes a page's public address away: owners and admins who see it,
    /// or anyone who can change it, as that only shows it to fewer.
    pub(super) async fn unpublish_page(&self, caller: &Identity, page_id: &str) -> Api<()> {
        let (row, _) = self.seen_page(caller, page_id)?;
        let manages = !caller.guest && caller.role.unwrap_or_default().manages_people();
        if !manages && self.written_page(caller, page_id).is_err() {
            return fail(
                403,
                "Only owners and admins, and whoever can change it, unpublish a page.",
            );
        }
        let Some(published) = self.published_at(&row.id)? else {
            return Ok(());
        };
        // Its address goes first, and if it can't, it's said, and kept to
        // try again: never said to be gone while it's there.
        if self
            .env
            .bucket("FILES")?
            .delete(published_key(&published.id))
            .await
            .is_err()
        {
            return fail(
                503,
                "Its public address couldn't be taken away just now. Try again in a moment.",
            );
        }
        self.sql.exec(
            "DELETE FROM published_pages WHERE page_id = ?",
            vec![row.id.clone().into()],
        )?;
        self.pages_changed(&row.channel_id)?;
        Ok(())
    }

    /// Where and which version a page is published at, if it is.
    fn published_at(&self, page_id: &str) -> Api<Option<PagePublishedAt>> {
        #[derive(Deserialize)]
        struct PublishedRow {
            publish_id: String,
            version: Option<i64>,
        }
        Ok(self
            .sql
            .exec(
                "SELECT publish_id, version FROM published_pages WHERE page_id = ?",
                vec![page_id.into()],
            )?
            .to_array::<PublishedRow>()?
            .pop()
            .map(|row| PagePublishedAt {
                id: row.publish_id,
                version: row.version.unwrap_or(1) as u32,
            }))
    }

    /// A page's public address's id, if it's published.
    fn publish_id(&self, page_id: &str) -> Api<Option<String>> {
        Ok(self.published_at(page_id)?.map(|published| published.id))
    }

    /// Where the Worker finds what a public address shows: the workspace,
    /// page and version, kept in R2, so it never wakes the workspace.
    async fn keep_published_pointer(
        &self,
        publish_id: &str,
        page_id: &str,
        version: u32,
    ) -> Api<()> {
        let pointer = PublishedPointer {
            workspace: self.page_prefix()?,
            page: page_id.to_string(),
            version,
        };
        let pointer =
            serde_json::to_vec(&pointer).map_err(|error| Failure(500, error.to_string()))?;
        self.env
            .bucket("FILES")?
            .put(published_key(publish_id), pointer)
            .execute()
            .await?;
        Ok(())
    }

    /// Takes a page's public address away, if it has one.
    async fn let_go_of_published(&self, page_id: &str) {
        let Ok(Some(publish_id)) = self.publish_id(page_id) else {
            return;
        };
        let _ = self.sql.exec(
            "DELETE FROM published_pages WHERE page_id = ?",
            vec![page_id.into()],
        );
        if let Ok(bucket) = self.env.bucket("FILES")
            && let Err(error) = bucket.delete(published_key(&publish_id)).await
        {
            console_error!("unpublishing a page: {error}");
        }
    }

    // --- Live data ---

    /// A page's values, by key, for whoever sees it.
    pub(super) fn page_data(&self, caller: &Identity, page_id: &str) -> Api<Vec<PageDatum>> {
        let (row, _) = self.seen_page(caller, page_id)?;
        self.page_data_allowance(&caller.user_id, &row.id, true)?;
        #[derive(Deserialize)]
        struct DatumRow {
            key: String,
            value: String,
            updated_by: String,
            updated_at_ms: i64,
        }
        let rows: Vec<DatumRow> = self
            .sql
            .exec(
                "SELECT key, value, updated_by, updated_at_ms FROM page_data
                 WHERE page_id = ? ORDER BY key",
                vec![row.id.into()],
            )?
            .to_array()?;
        Ok(rows
            .into_iter()
            .map(|row| PageDatum {
                value: serde_json::from_str(&row.value).unwrap_or_default(),
                key: row.key,
                updated_by: row.updated_by,
                updated_at_ms: row.updated_at_ms,
            })
            .collect())
    }

    /// Sets one of a page's values (or with `null`, removes it), as whoever
    /// can say something in its channel (through the page they're looking
    /// at), or an agent of theirs in it, and tells everyone there.
    pub(super) fn set_page_datum(
        &self,
        caller: &Identity,
        page_id: &str,
        set: SetPageDatum,
    ) -> Api<PageDatum> {
        let (row, channel) = self.seen_page(caller, page_id)?;
        let channel = self.writable_channel(&channel.id, &caller.user_id)?;
        let who = match set.agent_id.as_deref() {
            Some(agent_id) => self.page_author(caller, Some(agent_id), &channel)?,
            None => caller.user_id.clone(),
        };
        if let Some(problem) = page_data_key_problem(&set.key) {
            return fail(400, problem);
        }
        let value =
            serde_json::to_string(&set.value).map_err(|error| Failure(400, error.to_string()))?;
        if value.len() > MAX_PAGE_DATA_VALUE_BYTES {
            return fail(413, "A value is up to 16 KB, written as JSON.");
        }
        self.page_data_allowance(&who, &row.id, false)?;
        let now = now_ms();
        if set.value.is_null() {
            self.sql.exec(
                "DELETE FROM page_data WHERE page_id = ? AND key = ?",
                vec![row.id.clone().into(), set.key.clone().into()],
            )?;
        } else {
            #[derive(Deserialize)]
            struct Room {
                keys: i64,
                bytes: Option<i64>,
                had: Option<i64>,
            }
            let room: Room = self
                .sql
                .exec(
                    "SELECT COUNT(*) AS keys, SUM(LENGTH(CAST(value AS BLOB))) AS bytes,
                        SUM(CASE WHEN key = ? THEN LENGTH(CAST(value AS BLOB)) END) AS had
                     FROM page_data WHERE page_id = ?",
                    vec![set.key.clone().into(), row.id.clone().into()],
                )?
                .one()?;
            let new_key = room.had.is_none();
            if new_key && room.keys >= MAX_PAGE_DATA_KEYS as i64 {
                return fail(
                    409,
                    &format!("A page has up to {MAX_PAGE_DATA_KEYS} values. Remove one first."),
                );
            }
            let bytes = room.bytes.unwrap_or(0) - room.had.unwrap_or(0) + value.len() as i64;
            if bytes > MAX_PAGE_DATA_BYTES as i64 {
                return fail(413, "A page's values come to 1 MB at most.");
            }
            self.sql.exec(
                "INSERT INTO page_data (page_id, key, value, updated_by, updated_at_ms)
                 VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT (page_id, key) DO UPDATE SET value = excluded.value,
                    updated_by = excluded.updated_by, updated_at_ms = excluded.updated_at_ms",
                vec![
                    row.id.clone().into(),
                    set.key.clone().into(),
                    value.into(),
                    who.clone().into(),
                    now.into(),
                ],
            )?;
        }
        self.send_to_channel(
            &channel,
            &ServerMsg::PageData {
                channel_id: channel.id.clone(),
                page_id: row.id.clone(),
                key: set.key.clone(),
                value: set.value.clone(),
                updated_by: who.clone(),
                updated_at_ms: now,
            }
            .to_json(),
        );
        Ok(PageDatum {
            key: set.key,
            value: set.value,
            updated_by: who,
            updated_at_ms: now,
        })
    }

    /// That `who` hasn't set this page's values (or read them, or its
    /// channel) too often lately, nor everyone looking at it together, as
    /// its code runs for each of them.
    pub(super) fn page_data_allowance(&self, who: &str, page_id: &str, reading: bool) -> Api<()> {
        let now = now_ms();
        let mut passed = self.page_data_passed.borrow_mut();
        if passed.len() > 2000 {
            passed.retain(|_, (began, _)| now - *began < 60_000);
        }
        let mut within = |key: String, most: u32| {
            let (began, count) = passed.entry(key).or_insert((now, 0));
            if now - *began >= 10_000 {
                *began = now;
                *count = 0;
            }
            *count += 1;
            *count <= most
        };
        let (mine, everyone) = if reading {
            (
                within(format!("read:{who}:{page_id}"), PAGE_READS_PER_10S),
                within(format!("read:{page_id}"), PAGE_READS_PER_10S * 10),
            )
        } else {
            (
                within(format!("{who}:{page_id}"), PAGE_DATA_SETS_PER_10S),
                within(format!("set:{page_id}"), PAGE_DATA_SETS_PER_10S * 3),
            )
        };
        if !mine || !everyone {
            return fail(429, "That page is asking too often. Slow down.");
        }
        Ok(())
    }

    /// What a page reads of its channel: its newest messages (up to
    /// [`MAX_PAGE_MESSAGES`]), for whoever sees it, while whoever made its
    /// current version can see the channel still.
    pub(super) fn page_channel(
        &self,
        caller: &Identity,
        page_id: &str,
        read: ReadPageChannel,
    ) -> Api<PageChannel> {
        let (row, channel) = self.seen_page(caller, page_id)?;
        self.page_data_allowance(&caller.user_id, &row.id, true)?;
        if let Some(why_not) = self.page_reading_problem(&row, &channel)? {
            return Ok(PageChannel {
                readable: false,
                why_not: Some(why_not),
                messages: Vec::new(),
            });
        }
        let limit = read.limit.unwrap_or(50).clamp(1, MAX_PAGE_MESSAGES);
        let messages = self
            .messages_before(&channel.id, i64::MAX, limit as i64)?
            .into_iter()
            .map(|message| PageMessage {
                id: message.id,
                author_id: message.author_id,
                author: message.author,
                text: message.body,
                sent_at_ms: message.sent_at_ms,
            })
            .collect();
        Ok(PageChannel {
            readable: true,
            why_not: None,
            messages,
        })
    }

    /// Why a page may not read its channel, if it may not: whoever wrote its
    /// current files (or the owner of the agent that did) is gone, or can't
    /// see the channel any more. Renaming it, or going back to a version,
    /// doesn't make the files anyone else's.
    fn page_reading_problem(&self, row: &PageRow, channel: &Channel) -> Api<Option<String>> {
        let made_by = self.files_by(&row.id, row.version as u32)?;
        let person = self.owner_of(&made_by)?.unwrap_or(made_by);
        let gone = self.person(&person)?.is_none_or(|person| person.removed);
        if gone || self.visible_channel(&channel.id, &person).is_err() {
            return Ok(Some(
                "Whoever wrote this page's files can't see this channel any more, so it doesn't \
                 read the channel until someone here changes them."
                    .to_string(),
            ));
        }
        Ok(None)
    }

    // --- Making and changing ---

    /// Makes a page on a channel, as `caller` or an agent of theirs, and
    /// tells everyone in it. With the workspace's turn to change a page.
    pub(super) async fn create_page(
        &self,
        caller: &Identity,
        channel_id: &str,
        new: NewPage,
    ) -> Api<PageInfo> {
        let agent_id = new.agent_id.clone();
        let may = || -> Api<(Channel, String)> {
            let channel = self.writable_channel(channel_id, &caller.user_id)?;
            let author = self.page_author(caller, agent_id.as_deref(), &channel)?;
            self.room_for_page(&channel.id)?;
            Ok((channel, author))
        };
        may()?;
        let title = tidy_title(&new.title)?;
        let note = tidy_note(new.note.as_deref())?;
        let sent = take_files(new.files)?;
        let page_id = random_hex(8)?;
        let files = settle(Vec::new(), &sent, &[])?;
        let stored = self.store_version(&page_id, 1, sent, &files).await?;
        // Storing waited: whoever's making it still may, and there's still
        // room.
        let (channel, author) = match may() {
            Ok(may) => may,
            Err(failure) => {
                self.let_go_of_stored(&page_id, 1, stored).await;
                return Err(failure);
            }
        };
        let now = now_ms();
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
        self.insert_version(&page_id, 1, &files, &author, &author, note.as_deref())?;
        self.pages_changed(&channel.id)?;
        let row = self
            .page_row(&page_id)?
            .map_or_else(|| fail(500, "The page wasn’t kept."), Ok)?;
        self.page_info(row)
    }

    /// That a channel has room for another page.
    fn room_for_page(&self, channel_id: &str) -> Api<()> {
        let count = self.count(
            "SELECT COUNT(*) AS n FROM pages WHERE channel_id = ?",
            vec![channel_id.into()],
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
        Ok(())
    }

    /// Changes a page, making a new version, and tells everyone in its
    /// channel. With the workspace's turn to change a page, so the version
    /// it changes is still the newest when it's done.
    pub(super) async fn update_page(
        &self,
        caller: &Identity,
        page_id: &str,
        update: UpdatePage,
    ) -> Api<PageInfo> {
        let agent_id = update.agent_id.clone();
        let may = || -> Api<(PageRow, Channel, String)> {
            let (row, channel) = self.written_page(caller, page_id)?;
            let author = self.page_author(caller, agent_id.as_deref(), &channel)?;
            Ok((row, channel, author))
        };
        let (row, _, _) = may()?;
        let title = update.title.as_deref().map(tidy_title).transpose()?;
        let note = tidy_note(update.note.as_deref())?;
        for path in &update.remove {
            if let Some(problem) = page_path_problem(path) {
                return fail(400, &format!("{problem} ({})", shown_path(path)));
            }
        }
        let sent = take_files(update.files)?;
        let before = self.version_files(&row.id, row.version as u32)?;
        let base = if update.replace_all {
            Vec::new()
        } else {
            before.clone()
        };
        let files = settle(base, &sent, &update.remove)?;
        if files == before && title.as_ref().is_none_or(|title| *title == row.title) {
            return self.page_info(row);
        }
        let version = row.version as u32 + 1;
        let stored = self.store_version(&row.id, version, sent, &files).await?;
        // Storing waited: whoever's changing it still may, and it's still
        // there.
        let (row, _, author) = match may() {
            Ok(may) => may,
            Err(failure) => {
                self.let_go_of_stored(&row.id, version, stored).await;
                return Err(failure);
            }
        };
        self.sql.exec(
            "UPDATE pages SET title = ?, version = ?, updated_by = ?, updated_at_ms = ?
             WHERE id = ?",
            vec![
                title.unwrap_or(row.title).into(),
                (version as i64).into(),
                author.clone().into(),
                now_ms().into(),
                row.id.clone().into(),
            ],
        )?;
        // Renamed only, its files are still whoever wrote them before's.
        let files_by = if files == before {
            self.files_by(&row.id, row.version as u32)?
        } else {
            author.clone()
        };
        self.insert_version(
            &row.id,
            version,
            &files,
            &author,
            &files_by,
            note.as_deref(),
        )?;
        self.let_go_of_old_versions(&row.id).await?;
        self.pages_changed(&row.channel_id)?;
        let row = self
            .page_row(&row.id)?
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
        let may = || -> Api<(PageRow, String)> {
            let (row, channel) = self.written_page(caller, page_id)?;
            let author = self.page_author(caller, restore.agent_id.as_deref(), &channel)?;
            Ok((row, author))
        };
        let (row, _) = may()?;
        let files = match self.version_files(&row.id, restore.version) {
            Ok(files) => files,
            Err(_) => return fail(404, "That version of the page isn’t kept."),
        };
        if restore.version as i64 == row.version {
            return self.page_info(row);
        }
        let version = row.version + 1;
        self.keep_manifest(&row.id, version as u32, &files).await?;
        // Keeping it waited: whoever's changing it still may.
        let (row, author) = match may() {
            Ok(may) => may,
            Err(failure) => {
                self.let_go_of_stored(&row.id, version as u32, Vec::new())
                    .await;
                return Err(failure);
            }
        };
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
        let files_by = self.files_by(&row.id, restore.version)?;
        self.insert_version(
            &row.id,
            version as u32,
            &files,
            &author,
            &files_by,
            Some(&note),
        )?;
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
        let (row, channel) = self.seen_page(caller, page_id)?;
        if channel.archived {
            return fail(
                403,
                &format!(
                    "#{} is archived: unarchive it to change its pages.",
                    channel.name
                ),
            );
        }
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
        self.sql.exec(
            "DELETE FROM page_data WHERE page_id = ?",
            vec![row.id.clone().into()],
        )?;
        self.let_go_of_published(&row.id).await;
        self.sql.exec(
            "DELETE FROM page_approvals WHERE page_id = ?",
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
        let manifests: Vec<u32> = versions
            .iter()
            .map(|version| version.version as u32)
            .collect();
        self.forget_page_files(&row.id, hashes, &manifests).await;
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
        files_by: &str,
        note: Option<&str>,
    ) -> Api<()> {
        let files =
            serde_json::to_string(files).map_err(|error| Failure(500, error.to_string()))?;
        self.sql.exec(
            "INSERT INTO page_versions (page_id, version, files, made_by, made_at_ms, note, files_by)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            vec![
                page_id.into(),
                (version as i64).into(),
                files.into(),
                made_by.into(),
                now_ms().into(),
                note.map(str::to_string).into(),
                files_by.into(),
            ],
        )?;
        Ok(())
    }

    /// Who wrote a version's files (a person, or an agent): whoever made
    /// it, unless it only renamed the page, or went back to an earlier
    /// version, whose files someone else wrote.
    fn files_by(&self, page_id: &str, version: u32) -> Api<String> {
        Ok(self
            .sql
            .exec(
                "SELECT COALESCE(files_by, made_by) AS value FROM page_versions
                 WHERE page_id = ? AND version = ?",
                vec![page_id.into(), (version as i64).into()],
            )?
            .to_array::<ValueRow>()?
            .pop()
            .map(|row| row.value)
            .unwrap_or_default())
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
        // The version published is kept too, however old: its public
        // address shows it.
        let published = self
            .published_at(page_id)?
            .map(|published| published.version as i64);
        let (newest, older) = versions.split_at(PAGE_VERSIONS_KEPT);
        let (also, old): (Vec<&VersionRow>, Vec<&VersionRow>) = older
            .iter()
            .partition(|version| Some(version.version) == published);
        let still: HashSet<String> = newest
            .iter()
            .chain(also)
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
        for version in &old {
            self.sql.exec(
                "DELETE FROM page_versions WHERE page_id = ? AND version = ?",
                vec![page_id.into(), version.version.into()],
            )?;
        }
        let manifests: Vec<u32> = old.iter().map(|version| version.version as u32).collect();
        self.forget_page_files(page_id, gone, &manifests).await;
        Ok(())
    }

    /// Where a page's file is kept in R2.
    fn page_key(&self, page_id: &str, hash: &str) -> Api<String> {
        Ok(page_file_key(&self.page_prefix()?, page_id, hash))
    }

    /// The workspace's name, which its pages are kept under in R2, as the
    /// Worker finds them by an address's workspace.
    fn page_prefix(&self) -> Api<String> {
        match self.workspace_name()? {
            Some(name) => Ok(name),
            None => fail(500, "The workspace’s name isn’t known yet."),
        }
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

    /// Every file a page's kept versions name, by hash.
    fn page_hashes(&self, page_id: &str) -> Api<HashSet<String>> {
        let versions: Vec<VersionRow> = self
            .sql
            .exec(
                "SELECT version, files, made_by, made_at_ms, note FROM page_versions
                 WHERE page_id = ?",
                vec![page_id.into()],
            )?
            .to_array()?;
        Ok(versions
            .iter()
            .flat_map(|version| {
                serde_json::from_str::<Vec<Kept>>(&version.files).unwrap_or_default()
            })
            .map(|file| file.hash)
            .collect())
    }

    /// Keeps a new version's files in R2, each by its hash (but those its
    /// page has already), then its manifest. What it stored, by hash.
    async fn store_version(
        &self,
        page_id: &str,
        version: u32,
        sent: Vec<Sent>,
        files: &[Kept],
    ) -> Api<Vec<String>> {
        let bucket = self.env.bucket("FILES")?;
        let had = self.page_hashes(page_id)?;
        let mut stored = Vec::new();
        for file in sent {
            if had.contains(&file.hash) || stored.contains(&file.hash) {
                continue;
            }
            let put = bucket
                .put(self.page_key(page_id, &file.hash)?, file.bytes)
                .http_metadata(HttpMetadata {
                    content_type: Some(file.content_type.to_string()),
                    ..Default::default()
                })
                .execute()
                .await;
            stored.push(file.hash);
            if let Err(error) = put {
                self.let_go_of_stored(page_id, version, stored).await;
                return Err(error.into());
            }
        }
        if let Err(failure) = self.keep_manifest(page_id, version, files).await {
            self.let_go_of_stored(page_id, version, stored).await;
            return Err(failure);
        }
        Ok(stored)
    }

    /// Keeps a version's manifest in R2, for the Worker to serve it by.
    async fn keep_manifest(&self, page_id: &str, version: u32, files: &[Kept]) -> Api<()> {
        let manifest =
            serde_json::to_vec(files).map_err(|error| Failure(500, error.to_string()))?;
        self.env
            .bucket("FILES")?
            .put(
                page_manifest_key(&self.page_prefix()?, page_id, version),
                manifest,
            )
            .execute()
            .await?;
        Ok(())
    }

    /// A version that wasn't made after all: lets go of its manifest, and
    /// of the files it stored that no kept version names.
    async fn let_go_of_stored(&self, page_id: &str, version: u32, stored: Vec<String>) {
        // Not knowing which are named, it leaves them all.
        let Ok(named) = self.page_hashes(page_id) else {
            return;
        };
        let gone: HashSet<String> = stored
            .into_iter()
            .filter(|hash| !named.contains(hash))
            .collect();
        self.forget_page_files(page_id, gone, &[version]).await;
    }

    /// Lets go of files' bytes, and versions' manifests, as well as it can:
    /// a failure leaves them, unseen, as nothing names them.
    async fn forget_page_files(&self, page_id: &str, hashes: HashSet<String>, manifests: &[u32]) {
        let Ok(prefix) = self.page_prefix() else {
            return;
        };
        let keys: Vec<String> = hashes
            .iter()
            .map(|hash| page_file_key(&prefix, page_id, hash))
            .chain(
                manifests
                    .iter()
                    .map(|version| page_manifest_key(&prefix, page_id, *version)),
            )
            .collect();
        let Ok(bucket) = self.env.bucket("FILES") else {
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

/// A title as it's kept: checked, without what isn't seen (invisible and
/// direction-changing characters), as a topic is.
fn tidy_title(title: &str) -> Api<String> {
    if let Some(problem) = page_title_problem(title) {
        return fail(400, problem);
    }
    let title = visible(title).trim().to_string();
    match page_title_problem(&title) {
        Some(problem) => fail(400, problem),
        None => Ok(title),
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
    fn titles_are_one_line_of_what_s_seen() {
        assert_eq!(
            tidy_title("  Pipe\u{200b}line\u{202e} ").ok().as_deref(),
            Some("Pipeline")
        );
        assert!(tidy_title("a\nb").is_err());
        assert!(tidy_title("\u{200b}\u{202e}").is_err());
        assert!(tidy_title("").is_err());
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
