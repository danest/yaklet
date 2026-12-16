//! The workspace screen: a sidebar of channels and direct messages, and the
//! open channel's messages with the box to write in. Images can be added to
//! a message with the button beside the box, by pasting, or by dropping them
//! on the channel; clicking one in a message shows it full size. Text in a
//! message can be selected and copied.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use emojis::Emoji;
use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, Bounds, ClickEvent, ClipboardItem, Context,
    DispatchPhase, Div, ElementId, Entity, EventEmitter, ExternalPaths, FocusHandle, Focusable,
    FontWeight, HighlightStyle, ImageSource, Img, KeyDownEvent, ListAlignment, ListOffset,
    ListState, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit,
    PathPromptOptions, Pixels, Point, PromptButton, PromptLevel, RenderImage, ScrollHandle,
    SharedString, Stateful, StyledImage, StyledText, Subscription, WeakEntity, Window, actions,
    anchored, canvas, deferred, div, ease_out_quint, img, list, point, prelude::*, px, relative,
    rgba,
};
use jiff::{Timestamp, ToSpan, ZonedDateTime, civil::Date, tz::AmbiguousOffset};
use yaklet_protocol::api::{
    GuestAccess, GuestInvite, Invite, Member, ReadPages, Role, Secret, SecretFor, SetSecret,
    SetWebTools, SiteFrom, Sites, UpdateAgent, UpdateChannel, WebSearch, WebSource, WebTools,
    Workspace,
};
use yaklet_protocol::{
    AGENT_RUNTIMES, Agent, AiFeatures, BROADCASTS, Channel, ChannelKind, ClientMsg, FileInfo,
    ImageInfo, Label, LabelChange, LinkPreview, MAX_BIO_CHARS, MAX_BODY_CHARS, MAX_DIRECT_PEOPLE,
    MAX_FILES_PER_MESSAGE, MAX_IMAGES_PER_MESSAGE, MAX_LABELS, MAX_NAME_CHARS, MAX_STATUS_MS,
    MAX_TOPIC_CHARS, MAX_UNREAD_COUNTED, Message, Person, Reaction, Replies, SearchQuery,
    ServerMsg, Status, TYPING_EVERY_MS, TYPING_FOR_MS, Unread, WebToolSet, change_labels,
    channel_name, find_links, find_mentions, is_broadcast, link_url, parse_search, search_matches,
    tidy_bio, tidy_labels, tidy_status, tidy_topic, visible,
};
use yaklet_protocol::{StepStatus, Work, WorkState};

actions!(
    chat,
    [
        /// Puts the cursor in the search box, in the bar along the top.
        FocusSearch
    ]
);

mod desktop;
use desktop::Tool;
mod agent_pages;
mod agents_pane;
mod integrations;
mod knowledge;
mod links;
mod page_view;
mod sharing;

use integrations::Integration;
use sharing::org_badge;

use crate::ToggleNetwork;
use crate::agent_host::{AgentHost, Ask, HeadsUp, SettingsKnown, Setup};
use crate::agent_tools::{self, Attached};
use crate::agents;
use crate::api::{self, Api};
use crate::devtools;
use crate::emoji;
use crate::emoji_picker::{EmojiPicker, PickerEvent};
use crate::files::{self, Tint, Viewable};
use crate::format::shown as format;
use crate::images::{self, human_size};
use crate::mcp;
use crate::mention;
use crate::net::{self, NetEvent};
use crate::notify::{self, Notice, Thread};
use crate::pdf;
use crate::selectable_text::{At, Painted, SelectableText, Spot, TextColors, word_at};
use crate::text_input::{
    Cancelled, Copy, PastedFiles, SelectAll, Submitted, SuggestionAccept, SuggestionDismiss,
    SuggestionDown, SuggestionUp, Talk, TextInput, TextInputColors, Typed, UpWhenEmpty,
};
use crate::theme::*;
use crate::voice;

/// How close to the oldest loaded message scrolling gets before the page
/// before it is loaded, in messages.
const LOAD_OLDER_WITHIN: usize = 20;

/// Messages from one person this close together share a single name line.
const GROUP_WINDOW_MS: i64 = 5 * 60 * 1000;

/// The largest a single image is shown in a message, in points.
const SINGLE_IMAGE: (f32, f32) = (360., 280.);
/// The side of each square when a message has several images.
const IMAGE_TILE: f32 = 150.;
/// Images are decoded at most this many pixels across or down: twice the
/// largest they are shown, for Retina screens.
const LIST_IMAGE_PIXELS: u32 = 720;
/// The same, for the small previews of images about to be sent.
const TRAY_IMAGE_PIXELS: u32 = 112;
/// The same, for showing one image full size.
const PREVIEW_IMAGE_PIXELS: u32 = 4096;
/// What the emoji picker starts with under "Frequently used", before
/// anything has been picked.
const STARTING_EMOJI: [&str; 8] = ["👍", "❤️", "😂", "🎉", "👀", "🙏", "🔥", "✅"];
/// Text and controls on the dark preview.
const ON_DARK_SOFT: u32 = 0xaab6c8;
/// The most a PDF page is shown across, in points: half as many as it's
/// drawn in pixels, for Retina screens.
const MAX_PAGE_WIDTH: f32 = pdf::PIXELS_ACROSS as f32 / 2.;
/// The narrowest window that shows a thread beside its channel: the
/// sidebar, the messages at a readable width, and the thread at its
/// narrowest.
const SIDE_BY_SIDE_FROM: f32 = 900.;
/// A message with more lines or letters than these is folded to its first
/// lines (this tall), with "Show more".
const FOLD_LINES: usize = 30;
const FOLD_CHARS: usize = 3000;
const FOLD_TO: f32 = 320.;
/// How many drawn pages are kept while a PDF is read, letting go of those
/// seen longest ago.
const MAX_DRAWN_PAGES: usize = 8;

/// What's suggested above the box as a `:name` or `@name` is typed.
#[derive(Clone, PartialEq)]
enum Suggestion {
    Emoji(&'static Emoji),
    Person { user_id: String, name: String },
}

/// What you haven't read of a channel.
#[derive(Default, Clone, Copy)]
struct Unseen {
    /// Messages from other people, up to [`MAX_UNREAD_COUNTED`].
    messages: u32,
    /// Those that mention you.
    mentions: u32,
    /// The newest of them.
    newest: i64,
    /// The last message read before them. Mentions after it are new.
    after: i64,
}

impl From<Unread> for Unseen {
    fn from(unread: Unread) -> Self {
        Unseen {
            messages: unread.messages,
            mentions: unread.mentions,
            newest: unread.newest,
            after: unread.after,
        }
    }
}

/// Longest a notification's text gets, in characters.
const NOTICE_CHARS: usize = 300;

/// What a picked emoji goes to.
#[derive(Clone, Copy, PartialEq)]
enum PickerTarget {
    Composer,
    /// The box replies are written in.
    Reply,
    /// A reaction to a message, from its row in the channel or the thread.
    Reaction(i64, Place),
    /// The emoji of the status you're setting.
    Status,
}

/// Where a message is shown: in the channel's list, or in the thread open
/// beside it. A message with replies is in both.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Channel,
    Thread,
}

/// Which box is being written in, for the suggestions above it.
#[derive(Clone, Copy, PartialEq)]
enum Writing {
    Message,
    Reply,
}

/// The thread open beside the channel: a message and its replies.
struct OpenThread {
    channel_id: String,
    parent_id: i64,
    /// The message it's about: from the channel until the thread loads,
    /// if it's loaded there.
    parent: Option<Message>,
    /// Oldest first.
    replies: Vec<Message>,
    last_seen: i64,
    loaded: bool,
    /// A reply to light up once it loads, as when a search found it.
    light: Option<i64>,
}

struct OpenPicker {
    view: Entity<EmojiPicker>,
    target: PickerTarget,
    /// Where the button that opened it is, kept up to date as it moves.
    opener: Rc<Cell<Bounds<Pixels>>>,
    _events: Subscription,
}

/// Where the buttons that open pickers were last drawn, so a picker can
/// open beside one and follow it as the messages move.
#[derive(Default)]
struct Anchors {
    /// By name: the frame each was drawn in, and where.
    drawn: HashMap<String, (u64, Bounds<Pixels>)>,
    /// The open picker's button, and where the picker is told it is.
    followed: Option<(String, Rc<Cell<Bounds<Pixels>>>)>,
}

/// A message sent and not yet heard back about. It goes back in the box if
/// the connection drops first or the server refuses it.
struct Unconfirmed {
    client_id: String,
    channel_id: String,
    body: String,
    attachments: Vec<Attachment>,
    /// For a reply, the message whose thread it's in.
    parent_id: Option<i64>,
}

/// A message put back in the box when its connection dropped. It may have
/// arrived anyway; the channel's history says so once it's reloaded.
struct PutBack {
    client_id: String,
    channel_id: String,
    /// For a reply, the message whose thread it's in.
    parent_id: Option<i64>,
    body: String,
    /// The ids of its images and files.
    attached_ids: Vec<String>,
}

/// How much memory decoded images in the message list may take. Past it,
/// those shown longest ago are let go, to decode again from the disk cache
/// if they come back into view.
const DECODED_IMAGE_BUDGET: usize = 300 * 1024 * 1024;

/// How much of a channel's history is loaded.
#[derive(Default, Clone, Copy)]
struct History {
    /// Older messages are left to load.
    more: bool,
    /// A page of them is on its way.
    loading: bool,
    /// Newer ones are too: what's loaded is around a message a search
    /// found, and stops short of the newest. New messages aren't added
    /// until the newest are loaded.
    newer: bool,
    /// A page of those is on its way.
    loading_newer: bool,
}

/// How close to the newest loaded message scrolling gets, when newer ones
/// are left to load, before the page after it is loaded, in messages.
const LOAD_NEWER_WITHIN: usize = 20;

/// How long a message a search result opened stays lit up.
const LIT_FOR: Duration = Duration::from_millis(2500);

/// How long typing in the search box pauses before it's searched.
const SEARCH_AFTER: Duration = Duration::from_millis(200);

/// Most characters of a message a search result shows; longer ones are cut
/// down to the part around what was found.
const RESULT_CHARS: usize = 280;

/// The last search sent, and what it found.
#[derive(Default)]
struct Search {
    /// As it was typed.
    query: String,
    /// What it looks for, to light up in what it found.
    parsed: SearchQuery,
    /// Newest first.
    results: Vec<Message>,
    /// Older messages match too.
    more: bool,
    /// An answer is on its way.
    loading: bool,
    /// The result chosen with the arrow keys, opened with Return.
    chosen: usize,
    /// A person or channel chosen instead, above the messages (see
    /// [`Shortcut`]): ↑ from the first message goes up to them. Kept as
    /// who or what it is, so the choice doesn't move to another as the
    /// list changes.
    shortcut: Option<Shortcut>,
}

/// What the search box offers above the messages it finds, as Slack's
/// does: someone to message, new or not, or a channel to open.
#[derive(Clone, Debug, PartialEq)]
enum Shortcut {
    Person(String),
    Channel(String),
}

/// Most people, and most channels, offered above a search's messages.
const MOST_SHORTCUTS: usize = 5;

/// An image being added to the message you're writing.
struct Attachment {
    key: usize,
    name: String,
    /// A file other than an image, sent as it is and shown as a card.
    file: bool,
    /// Whether it's known yet whether it's an image or a file: not until
    /// it's been read.
    sorted: bool,
    /// Small, for the tray above the box. `None` until it has been read,
    /// and for a file.
    thumbnail: Option<Arc<RenderImage>>,
    /// Bytes to send. Zero until it has been read.
    size: u64,
    /// How many have gone, and a way to stop.
    progress: api::Progress,
    /// Set once the server has it.
    uploaded: Option<Uploaded>,
}

/// An image or other file the server has, ready to send.
enum Uploaded {
    Image(ImageInfo),
    File(FileInfo),
}

impl Uploaded {
    fn id(&self) -> &str {
        match self {
            Uploaded::Image(image) => &image.id,
            Uploaded::File(file) => &file.id,
        }
    }
}

/// Where an image or file being added comes from.
enum Source {
    Path(PathBuf),
    Pasted(gpui::Image),
}

/// What someone has said about themselves in this workspace.
#[derive(Default, Clone)]
struct Profile {
    bio: String,
    picture: Option<ImageInfo>,
    role: Role,
    /// Removed from the workspace: they can't be messaged or added.
    removed: bool,
    /// What they say they're up to, until it's over.
    status: Option<Status>,
    /// For an agent: whose it is, and what kind.
    agent: Option<Agent>,
    /// For a guest: what they may reach.
    guest: Option<GuestAccess>,
    /// For an app's bot: who added it.
    app: Option<yaklet_protocol::BotOf>,
    /// For someone in another organization's workspace, met in a shared
    /// channel: its name.
    external: Option<String>,
}

/// Who an invitation is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum InviteAs {
    Member,
    /// A guest in the channels picked.
    MultiGuest,
    /// A guest in one channel, ever.
    SingleGuest,
}

impl InviteAs {
    fn id(self) -> &'static str {
        match self {
            InviteAs::Member => "member",
            InviteAs::MultiGuest => "multi-guest",
            InviteAs::SingleGuest => "single-guest",
        }
    }
}

/// When a status you set clears itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClearAfter {
    /// When it was going to, as it was when the form was filled in.
    AsSet(i64),
    Never,
    Hour,
    FourHours,
    Today,
    Week,
}

impl ClearAfter {
    fn label(self) -> &'static str {
        match self {
            ClearAfter::AsSet(_) => "As set",
            ClearAfter::Never => "Don’t clear",
            ClearAfter::Hour => "1 hour",
            ClearAfter::FourHours => "4 hours",
            ClearAfter::Today => "Today",
            ClearAfter::Week => "This week",
        }
    }
}

/// Statuses a click away, as people most often set them.
const STATUS_PRESETS: [(&str, &str, ClearAfter); 5] = [
    ("📅", "In a meeting", ClearAfter::Hour),
    ("🚌", "Commuting", ClearAfter::Hour),
    ("🤒", "Out sick", ClearAfter::Today),
    ("🌴", "On vacation", ClearAfter::Never),
    ("🏠", "Working remotely", ClearAfter::Today),
];

/// Someone's picture, fetched and decoded small for beside their name,
/// where a big one would shimmer as it's shrunk. It's decoded large only
/// to show on its own (see `Chat::large_picture`).
enum Picture {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

/// Pixels across a picture decoded small: sharp up to 40 points on a
/// Retina screen.
const SMALL_PICTURE_PIXELS: u32 = 80;
/// And large: for the profile card's 120 points.
const LARGE_PICTURE_PIXELS: u32 = 240;
/// Biggest a person's picture is shown with its small decoding, in points.
const SMALL_PICTURE_UP_TO: f32 = 40.;

/// A shared image, fetched and decoded for the message list.
enum Loaded {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

/// One image shown full size over the channel.
struct Preview {
    message_id: i64,
    /// The images of the message it came from, in order, so the arrow keys
    /// can step through ones shared together. Other messages' images are
    /// left out.
    images: Vec<ImageInfo>,
    index: usize,
    author_id: String,
    author: String,
    sent_at_ms: i64,
    /// The current image decoded at full size, once ready. Until then its
    /// smaller version from the message list stands in.
    full: Option<(String, Arc<RenderImage>)>,
    /// Confirms Copy or Save for a moment.
    note: Option<&'static str>,
}

/// A file opened in the app, over the channel.
struct FileView {
    /// Tells this opening apart from any other, even of the same file, so
    /// what was fetched for one never lands in another.
    token: u64,
    message_id: i64,
    file: FileInfo,
    author_id: String,
    author: String,
    sent_at_ms: i64,
    /// The downloaded copy, once it's here.
    path: Option<PathBuf>,
    showing: Showing,
    /// A PDF's pages drawn so far, with the frame each was last shown in.
    pages: HashMap<usize, (Arc<RenderImage>, u64)>,
    /// Pages being drawn, or that couldn't be.
    drawing: HashSet<usize>,
    /// A PDF's pages being drawn, one at a time.
    drawer: Option<PdfDrawer>,
    /// A PDF's pages, as a list that only draws those in view.
    list: ListState,
    /// Confirms Save for a moment.
    note: Option<&'static str>,
}

enum Showing {
    Downloading,
    Ready(Viewable),
    Failed(String),
}

/// How many pages asked for are kept waiting to be drawn: those scrolled
/// past before their turn are let go, as the latest asked for are the ones
/// on screen.
const PAGES_WAITING: usize = 6;

/// What came of drawing a PDF page.
enum Drawn {
    Page(Arc<RenderImage>),
    /// Scrolled past before its turn, so not drawn.
    Skipped,
    Failed,
}

/// A thread of its own for drawing a PDF's pages, with the document kept
/// open: the latest page asked for first. It stops when this is dropped.
struct PdfDrawer {
    waiting: Arc<std::sync::Mutex<Vec<usize>>>,
    wake: std::sync::mpsc::Sender<()>,
}

impl PdfDrawer {
    /// Starts drawing the PDF at `path`, sending what comes of each page.
    fn start(path: PathBuf) -> (Self, async_channel::Receiver<(usize, Drawn)>) {
        let waiting = Arc::new(std::sync::Mutex::new(Vec::<usize>::new()));
        let (wake, woken) = std::sync::mpsc::channel::<()>();
        let (send, drawn) = async_channel::unbounded();
        let queue = waiting.clone();
        // If the thread can't start, pages stay blank but the rest works.
        let _ = std::thread::Builder::new()
            .name("yaklet-pdf".into())
            .spawn(move || {
                let Some(document) = pdf::Document::open(&path) else {
                    return;
                };
                while woken.recv().is_ok() {
                    loop {
                        let (next, skipped) = {
                            let mut queue = queue
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            let over = queue.len().saturating_sub(PAGES_WAITING);
                            let skipped: Vec<usize> = queue.drain(..over).collect();
                            (queue.pop(), skipped)
                        };
                        for index in skipped {
                            if send.send_blocking((index, Drawn::Skipped)).is_err() {
                                return;
                            }
                        }
                        let Some(index) = next else {
                            break;
                        };
                        let page = document.draw(index).map_or(Drawn::Failed, Drawn::Page);
                        if send.send_blocking((index, page)).is_err() {
                            return;
                        }
                    }
                }
            });
        (PdfDrawer { waiting, wake }, drawn)
    }

    /// Asks for page `index` to be drawn.
    fn ask(&self, index: usize) {
        self.waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(index);
        let _ = self.wake.send(());
    }
}

/// Text selected in the open channel, to copy. It can run across messages.
struct TextSelection {
    /// Where the selection started and where it ends now. `head` comes
    /// before `anchor` when dragged upwards.
    anchor: Spot,
    head: Spot,
    /// While the mouse button is still down.
    dragging: bool,
    /// In the open thread's messages, rather than the channel's.
    in_thread: bool,
}

impl TextSelection {
    /// The start and end, in reading order.
    fn bounds(&self) -> (Spot, Spot) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    /// What of `message` is selected, if any of it is.
    fn covers(&self, message: &Message) -> Option<Covered> {
        let (start, end) = self.bounds();
        let id = message.id;
        if id < start.message_id || id > end.message_id {
            return None;
        }
        let len = format(&message.body).text.len();
        let offset = |at: At| match at {
            At::Top => 0,
            At::Text(index) => index.min(len),
            At::End => len,
        };
        let from = if start.message_id == id {
            offset(start.at)
        } else {
            0
        };
        let to = if end.message_id == id {
            offset(end.at)
        } else {
            len
        };
        let top = Spot::new(id, At::Top);
        Some(Covered {
            top: start <= top && top < end,
            text: (from < to).then_some(from..to),
            images: (!message.images.is_empty() || !message.files.is_empty())
                && start <= Spot::new(id, At::Text(len))
                && Spot::new(id, At::End) <= end,
        })
    }
}

/// What of one message a selection takes in.
struct Covered {
    /// Its name line and time, and the day above it, when shown.
    top: bool,
    /// Part or all of its text.
    text: Option<Range<usize>>,
    images: bool,
}

/// Emitted when the person asks to sign out.
pub struct SignOut;

impl EventEmitter<SignOut> for Chat {}

/// The server says you aren't in this workspace any more, most likely
/// because you were removed from it.
pub struct LeftWorkspace;

impl EventEmitter<LeftWorkspace> for Chat {}

impl Chat {
    /// Something to tell the person as the chat opens, such as that they're
    /// no longer in the workspace they were in.
    pub fn tell(&mut self, note: String, cx: &mut Context<Self>) {
        self.problem = Some(note);
        cx.notify();
    }
}

/// What fills the main area beside the sidebar.
#[derive(Clone, Copy, PartialEq)]
enum Pane {
    Workspace,
    Messages,
    NewChannel,
    NewDirect,
    AddPeople,
    /// Inviting people to the workspace. Owners only.
    Invite,
    /// Changing your name, picture and bio.
    Profile,
    /// What the search box found.
    Search,
    /// The open channel's topic, name, people, leaving and archiving.
    ChannelDetails,
    /// Every public channel, to join, and archived ones, to read.
    Browse,
    /// The open channel's pinned messages.
    Pins,
    /// The messages you've saved for later, from every channel.
    Saved,
    /// Adding an agent that runs on this computer.
    NewAgent,
    /// Renaming an agent of yours, or changing its picture.
    EditAgent,
    /// Every agent here, yours with their settings to change.
    Agents,
    /// The services the workspace's agents use, set up once for everyone.
    Integrations,
    Knowledge,
    /// The secrets the workspace's agents use: other keys, on Integrations.
    Vault,
    /// What's deployed in the company's Cloudflare account.
    Sites,
}

/// What a message's hover bar offers, from what's true of the message.
#[derive(Clone, Copy)]
struct Marks {
    /// You sent it, so can edit and delete it.
    mine: bool,
    /// One of your agents sent it, so you can delete it.
    my_agents: bool,
    pinned: bool,
    /// You've saved it for later.
    saved: bool,
    /// Its channel is archived, so it can only be saved.
    archived: bool,
    /// It can have a thread: it isn't a reply, nor shown in one.
    threadable: bool,
}

/// Who's in the workspace and who's been invited, for the invite pane.
struct Roster {
    members: Vec<Member>,
    invites: Vec<Invite>,
}

pub struct Chat {
    api: Api,
    workspace_id: String,
    workspace_name: String,
    /// Your role here: owners and admins manage people and invitations.
    role: Role,
    /// Whether everyone may invite people, not only owners and admins.
    members_can_invite: bool,
    /// Whether you're a guest here, who sees only the channels they're in.
    guest: bool,
    /// The invitation being written: for a member, or a guest of either
    /// kind.
    invite_as: InviteAs,
    /// Its guest's channels, by id, and the box searching for them.
    guest_channels: Vec<String>,
    guest_search: Entity<TextInput>,
    /// How many days its guest's access lasts, if it ends.
    guest_days: Option<u32>,
    /// Whose removal from the workspace is waiting to be confirmed.
    removing: Option<String>,
    /// The person primary ownership is being handed to, waiting to be
    /// confirmed.
    handing_over: Option<String>,
    /// Development servers: the page showing the emails they'd have sent.
    dev_inbox: Option<String>,
    invite_input: Entity<TextInput>,
    /// Your name and bio, while you change them.
    name_input: Entity<TextInput>,
    bio_input: Entity<TextInput>,
    /// The words of the status you're setting, its emoji, and when it clears.
    status_input: Entity<TextInput>,
    status_emoji: String,
    status_clear: ClearAfter,
    /// Redraws when the soonest status showing ends, and when that is.
    status_timer: Option<gpui::Task<()>>,
    status_wake: Option<i64>,
    /// Bios and pictures, by person.
    profiles: HashMap<String, Profile>,
    /// People's pictures, by picture id. Kept apart from shared images,
    /// which are let go of once out of view: these are small, and drawn
    /// all over.
    pictures: HashMap<String, Picture>,
    /// The one picture decoded large, by id: that of the profile card
    /// showing, or yours while you change it.
    large_picture: Option<(String, Arc<RenderImage>)>,
    /// Whose profile is showing over the window.
    profile_card: Option<String>,
    profile_focus: FocusHandle,
    /// The open pane's, for Esc, when nothing in it has the cursor.
    pane_focus: FocusHandle,
    /// Whether a new picture of you is on its way to the server.
    picture_busy: bool,
    /// Loaded when the invite pane opens.
    roster: Option<Roster>,
    /// Counts loads of the roster, so only the newest one is shown.
    roster_loads: u64,
    /// Of those just invited, any who weren't emailed.
    not_emailed: Vec<String>,
    /// Addresses just invited, to say so.
    invited: Vec<String>,
    outgoing: async_channel::Sender<ClientMsg>,
    connected: bool,
    /// Who is signed in, from the server's hello. `None` until connected.
    me: Option<String>,
    channels: Vec<Channel>,
    /// Everyone in the workspace: user id to name.
    people: HashMap<String, String>,
    selected: Option<String>,
    /// Loaded channels' messages. A channel is loaded when first opened,
    /// most recent first, and older pages as it's scrolled up.
    messages: HashMap<String, Vec<Message>>,
    /// For each loaded channel, whether older messages are left to load.
    history: HashMap<String, History>,
    /// What you haven't read, by channel. The server says in its hello,
    /// and the app counts from there.
    unread: HashMap<String, Unseen>,
    /// The message each channel was last marked read up to, so it's
    /// marked once.
    read_sent: HashMap<String, i64>,
    /// Whether this window is the one in front, so its open channel is
    /// being read.
    window_active: bool,
    /// This window's count on the Dock icon.
    badge: notify::Badge,
    /// Unsent text per channel, kept while you look at another one.
    drafts: HashMap<String, String>,
    /// Images being added to the message in each channel.
    attachments: HashMap<String, Vec<Attachment>>,
    next_attachment: usize,
    /// Channels whose message was sent while its images were still
    /// uploading; it goes once they are up.
    send_when_uploaded: HashSet<String>,
    /// Whether a task is repainting to show upload progress.
    ticking: bool,
    /// Shared images, by id, once asked for.
    images: HashMap<String, Loaded>,
    /// The frame each decoded image was last drawn in, to let go of those
    /// not seen for longest.
    shown_at: HashMap<String, u64>,
    frame: u64,
    /// Whether the window is wide enough for a thread beside its channel;
    /// in a narrower one, the thread takes the messages' place.
    side_by_side: bool,
    /// The page shown instead of its channel's messages, if one is, and
    /// its WebKit view (`page_view.rs`).
    page_shown: Option<page_view::PageShown>,
    page_web: Rc<page_view::PageWeb>,
    desktop_web: Rc<page_view::PageWeb>,
    desktop_url: String,
    tools_open: bool,
    /// Takes keys to the page while it has the keyboard, before the window
    /// acts on them (Select All, Paste, ⌘B…).
    _page_keys: Subscription,
    /// The channel whose sites are listed in place of its messages, if
    /// one's are.
    sites_shown: Option<String>,
    /// The site last opened in each channel, which keeps a tab of its own
    /// beside "Sites", to go back to in one click.
    recent_sites: HashMap<String, String>,
    /// Finds a site by name, in a long list of them.
    sites_filter: Entity<TextInput>,
    sites_scroll: ScrollHandle,
    /// Long messages opened in full with "Show more".
    unfolded: HashSet<i64>,
    unconfirmed: Vec<Unconfirmed>,
    put_back: Vec<PutBack>,
    /// Counts sends, for making up their ids.
    sends: u64,
    preview: Option<Preview>,
    preview_focus: FocusHandle,
    text_selection: Option<TextSelection>,
    /// Where messages were drawn, to find what's under the mouse.
    painted: Rc<RefCell<Painted>>,
    /// Where the mouse is while selecting.
    drag_pointer: Option<Point<Pixels>>,
    /// Whether a task is scrolling for a drag held past the messages.
    autoscrolling: bool,
    /// The link the mouse is over: its message and where it starts.
    hovered_link: Option<(i64, usize)>,
    /// The message the mouse is over, and where, which shows the reaction
    /// bar.
    hovered_message: Option<(i64, Place)>,
    /// The link a press landed on, opened if it's let go without a drag.
    pressed_link: Option<String>,
    /// Emoji named like what's being typed after a `:`, or people after an
    /// `@`, shown above the box.
    suggestions: Vec<Suggestion>,
    suggestion_index: usize,
    /// Where the `:name` or `@name` being typed is in the box.
    suggestion_range: Range<usize>,
    /// Where a `:name` or `@name` started that Escape closed suggestions
    /// for, or a person was chosen at, so they stay closed while it's
    /// finished.
    dismissed_at: Option<usize>,
    /// The emoji picker, while it's open.
    picker: Option<OpenPicker>,
    /// Whether the list of who's in the open private channel is showing,
    /// under its name.
    people_open: bool,
    people_focus: FocusHandle,
    /// How far you'd read the open channel when you opened it: messages
    /// after this that mention you are highlighted while it's open, so
    /// you can find them, and not once you've been away and back. `None`
    /// until its messages load, if nothing was unread.
    fresh_after: Option<i64>,
    /// Emoji picked lately, most recent first, shown first in the picker.
    recent_emoji: Vec<String>,
    /// Where each button that opens the picker was drawn, to open it there.
    anchors: Rc<RefCell<Anchors>>,
    /// Files being downloaded to open or save, by id, with what to say on
    /// their cards meanwhile.
    fetching_files: HashMap<String, &'static str>,
    /// The file open in the app, if one is.
    file_view: Option<FileView>,
    /// Counts files opened, to tell each opening apart.
    file_views: u64,
    /// The message of yours being changed in the open channel, in place.
    editing: Option<i64>,
    /// The box it's changed in.
    edit_input: Entity<TextInput>,
    pane: Pane,
    list: ListState,
    composer: Entity<TextInput>,
    channel_name_input: Entity<TextInput>,
    new_channel_private: bool,
    /// A channel's sharing with other organizations, in its details, and
    /// joining one in "Create a channel" (see chat/sharing.rs).
    sharing: sharing::Sharing,
    /// Sign-in links made here, and what the server does (chat/links.rs).
    links: links::Links,
    share_org_input: Entity<TextInput>,
    join_link_input: Entity<TextInput>,
    join_org_input: Entity<TextInput>,
    /// Public channels you've left: out of the sidebar, and quiet.
    left: HashSet<String>,
    /// The open channel's topic and name, in its details, while changed.
    topic_input: Entity<TextInput>,
    rename_input: Entity<TextInput>,
    /// The topic and name the details were opened with, so saving sends
    /// only what you changed, not over what someone else changed meanwhile.
    details_from: (String, String),
    /// Whether archiving the open channel is waiting to be confirmed.
    archiving: bool,
    /// Channels and direct messages you've muted: they don't notify.
    muted: HashSet<String>,
    /// Conversations you've closed: out of the sidebar until you open one
    /// again, or something comes in it for you.
    closed: HashSet<String>,
    /// How you sort your sidebar, the same on all your devices: as the
    /// server last said, with the changes made here it hasn't answered yet.
    labels: Vec<Label>,
    /// Your labels as the server last said.
    labels_heard: Vec<Label>,
    /// Changes to your labels sent and not yet answered, each with its
    /// request, in order. Sent again on reconnecting: each is the same done
    /// twice.
    label_changes: Vec<(String, LabelChange)>,
    /// The menu for a sidebar row or label, right-clicked.
    sidebar_menu: Option<SidebarMenu>,
    /// The box a label is named in, in that menu.
    label_input: Entity<TextInput>,
    /// Until when your notifications are paused, in milliseconds since the
    /// Unix epoch.
    paused_until: Option<i64>,
    /// Whether the menu for pausing notifications is open.
    pause_menu: bool,
    /// Whether you're emailed about direct messages and mentions you miss:
    /// asked for when your profile opens.
    email_missed: Option<bool>,
    /// Counts changes to it, so an answer to an older ask doesn't undo one.
    email_missed_changes: u64,
    /// Who's picked so far for a new direct message.
    direct_picks: Vec<String>,
    /// Whether the workspace's export is downloading.
    exporting: bool,
    /// Why the last export didn't save, shown under its button.
    export_problem: Option<String>,
    /// The pinned messages of the channel they're for, once they've come,
    /// the most recently pinned first.
    pins: Option<(String, Vec<Message>)>,
    /// The messages you've saved for later.
    saved: HashSet<i64>,
    /// Those messages, filled in, for the Saved pane, once they've come.
    saved_list: Option<Vec<Message>>,
    busy: bool,
    problem: Option<String>,
    /// What went wrong sending or uploading in channels that aren't open,
    /// shown under the box when they are.
    composer_notes: HashMap<String, String>,
    /// See [`title_bar`].
    moving: Rc<Cell<bool>>,
    /// The search box, in the bar along the top.
    search_input: Entity<TextInput>,
    /// What's in it, as last searched for after a pause in typing.
    search_typed: String,
    /// Counts changes to it, so it's searched once typing pauses.
    search_edits: u64,
    search: Search,
    /// Scrolls the results to keep the chosen one in view.
    search_scroll: ScrollHandle,
    /// The dropdown open for one of an agent's settings, and its list's
    /// scroll.
    dropdown: Option<agents_pane::OpenDropdown>,
    dropdown_focus: FocusHandle,
    /// Whether the server can search: one from before search can't, and
    /// the box isn't shown.
    server_searches: bool,
    /// A message to open its channel at, once the page around it comes.
    jump: Option<(String, i64)>,
    /// The message a search result opened at, lit up for a moment.
    lit: Option<i64>,
    /// Counts messages lit up, so each goes out after its own moment.
    lits: u64,
    /// The thread open beside the channel, if one is.
    thread: Option<OpenThread>,
    /// Its messages, as `list` is the channel's: the one it's about, then
    /// its replies.
    thread_list: ListState,
    /// How tall the thread's replies were when it was last drawn, if known:
    /// its list is no taller, so the box sits under them.
    thread_fit: Rc<Cell<Option<Pixels>>>,
    /// Where they were drawn, to find what's under the mouse.
    thread_painted: Rc<RefCell<Painted>>,
    /// The box replies are written in.
    reply_input: Entity<TextInput>,
    /// Unsent replies, by the message they reply to.
    reply_drafts: HashMap<i64, String>,
    /// What went wrong sending a reply, shown under its box.
    reply_problem: Option<String>,
    /// Which box the suggestions are for.
    suggesting_for: Writing,
    /// The newest message, reply or not, heard of in each channel, so
    /// reading the channel covers replies that came while it was open.
    team_emoji: crate::emoji_picker::Team,
    loading_emoji: bool,
    reply_reads: async_channel::Sender<(String, i64)>,
    newest_heard: HashMap<String, i64>,
    /// Why replies were put back in the box of a thread that wasn't open,
    /// shown when it is.
    reply_notes: HashMap<i64, String>,
    /// Messages deleted since connecting, so a reply to one put back goes
    /// in the channel's box instead.
    gone: HashSet<i64>,
    /// Who has the app open in this workspace.
    online: HashSet<String>,
    /// Who's typing where, by channel and thread (`None` for the channel's
    /// own box), and until when.
    typing: HashMap<(String, Option<i64>), HashMap<String, Instant>>,
    /// When the server was last told you're typing, by the same.
    typing_said: HashMap<(String, Option<i64>), Instant>,
    /// Whether a task is watching for typing that's run out.
    typing_watched: bool,
    /// The name of the agent being added, and its kind.
    agent_name_input: Entity<TextInput>,
    agent_runtime: Option<&'static str>,
    /// Which kinds of agent are installed here, once that's known.
    installed: Option<Vec<(&'static str, bool)>>,
    /// The agents this window runs, as it told the server.
    hosting: Vec<String>,
    /// Those this computer runs in the workspace, as of the last hello.
    local_agents: HashSet<String>,
    /// What this computer keeps of those agents (agents.json), as of when
    /// it last changed here: its folder, model and the models it offers.
    local_hosted: Vec<agents::Hosted>,
    /// The model's name last told for each agent of yours, and those
    /// being told now, so they go one at a time and the latest wins.
    model_said: HashMap<String, String>,
    model_telling: HashSet<String>,
    /// The agent whose removal is waiting to be confirmed, on its card.
    removing_agent: Option<String>,
    /// The agent of yours being renamed, in its own pane.
    editing_agent: Option<String>,
    /// The folder chosen for the agent being added or edited, if one was.
    agent_folder: Option<PathBuf>,
    /// Runs the agents this window runs.
    agent_host: Entity<AgentHost>,
    /// Agents' messages whose steps are showing.
    expanded_work: HashSet<i64>,
    /// Where the agents' tool calls come in, for this window to answer.
    tool_calls: async_channel::Sender<mcp::Call>,
    /// Each conversation's tools, by its token.
    tool_sessions: HashMap<String, ToolSession>,
    /// The token of each agent's conversation: by agent, channel and thread.
    tool_tokens: HashMap<(String, String, Option<i64>), String>,
    /// What the tools have asked the server, by the request's id: for which
    /// conversation, and where the answer goes.
    tool_requests: HashMap<String, (String, std::sync::mpsc::Sender<Result<String, String>>)>,
    tool_requests_sent: u64,
    /// Files shared by agents' tools, by the client id of the message they
    /// went in, until the server says it has it.
    tool_shares: HashMap<String, std::sync::mpsc::Sender<Result<String, String>>>,
    /// What's in the vault, once it's been fetched.
    vault: Option<Vec<Secret>>,
    /// Which AI features the workspace has on: the server says. With agents
    /// off, none runs here and they're out of sight; with voice off, nothing
    /// listens.
    ai: AiFeatures,
    /// The workspace's AI settings, as the Integrations page shows them,
    /// once fetched.
    ai_settings: Option<yaklet_protocol::api::AiSettings>,
    /// Which web tools the workspace's agents have: the server says, and
    /// the tools offered to each conversation follow (see mcp.rs).
    web_tools: Arc<mcp::WebFlags>,
    /// The workspace's web search, as the Integrations page shows it, once
    /// fetched.
    web_settings: Option<WebTools>,
    /// What TinyFish will let agents do once it's set up.
    web_draft: WebToolSet,
    /// Where the workspace's agents get models, once fetched.
    models_settings: Option<yaklet_protocol::api::Models>,
    /// Whether the models form has what's chosen in it yet.
    models_form_filled: bool,
    /// What's left to spend at each service with the workspace's own key:
    /// owners and admins.
    balances: Option<Vec<yaklet_protocol::api::Balance>>,
    balances_loading: bool,
    /// Counts asks for balances, so a slow answer can't replace a newer one.
    balances_asked: u64,
    /// Whether this is the server we host, so what it provides is yaklet's.
    hosted: bool,
    /// The integration open on the Integrations page, if one is.
    integration_open: Option<Integration>,
    library: knowledge::State,
    /// Whether the integrations to add are listed.
    integrations_picking: bool,
    /// Whether removing the open integration is being asked about.
    integration_removing: bool,
    /// The models form: a Cloudflare AI Gateway's account and gateway, and
    /// the most tokens a month.
    gateway_account_input: Entity<TextInput>,
    gateway_id_input: Entity<TextInput>,
    models_limit_input: Entity<TextInput>,
    /// The Cloudflare integration's account, if its token reaches more
    /// than one.
    cloudflare_account_input: Entity<TextInput>,
    /// The workspace's apps, once fetched.
    apps: Option<Vec<yaklet_protocol::api::App>>,
    /// A new app's name and what it's for, and what its token may do.
    app_name_input: Entity<TextInput>,
    app_about_input: Entity<TextInput>,
    app_scopes_draft: Vec<String>,
    /// What's shown once, to copy: an app's id, what it is, and its value.
    app_shown: Option<(String, String, String)>,
    /// The app being asked about removing, or adding a webhook to.
    app_removing: Option<String>,
    webhook_picking: Option<String>,
    /// A new secret's name and note, and the agents it's for, or `None` for
    /// the agents of owners and admins.
    vault_name_input: Entity<TextInput>,
    vault_note_input: Entity<TextInput>,
    /// Narrows a long list of models to those whose names have it.
    model_filter_input: Entity<TextInput>,
    /// Talking instead of typing (see voice.rs): what's being recorded,
    /// for which box, and where that box was writing when it started.
    listening: Option<(Writing, Said, voice::Recording)>,
    /// The box whose words are being written down.
    voice_writing: Option<Writing>,
    /// Asked to download the speech model, for this box.
    voice_asking: Option<Writing>,
    /// How much of the speech model has downloaded, while it does.
    voice_downloading: Option<Arc<AtomicU64>>,
    /// What to say under a box: something wrong, or ready to talk.
    voice_note: Option<(Writing, String)>,
    /// The box whose voice message is being sent.
    voice_sending: Option<Writing>,
    voice_sends: u64,
    /// The sound playing, or paused; sounds fetched to play, by file id,
    /// oldest first; those being fetched or read; and how fast they play.
    playing: Option<voice::Playing>,
    sounds: HashMap<String, Arc<Vec<u8>>>,
    sounds_kept: VecDeque<String>,
    fetching_sounds: HashSet<String>,
    play_speed: f32,
    /// The sound last asked for: one fetched after another's been asked
    /// for since doesn't play.
    wanted_sound: Option<String>,
    /// Sounds that couldn't be read, shown as files instead.
    unplayable: HashSet<String>,
    /// Counts what's shown how far a sound's got, so only the newest does.
    sound_ticks: u64,

    vault_only: Option<HashSet<String>>,
    /// The secret whose removal is waiting to be confirmed.
    vault_removing: Option<String>,
    /// The secret whose new value, from the clipboard, is waiting to be
    /// confirmed.
    vault_replacing: Option<String>,
    /// What's deployed, once it's been fetched, and whether it's being
    /// fetched again.
    sites: Option<Sites>,
    sites_loading: bool,
}

/// One of an agent's conversations, as its tools know it.
struct ToolSession {
    agent_id: String,
    /// Where the conversation is: what its tools can see follows from this.
    channel_id: String,
    thread: Option<i64>,
    folder: PathBuf,
    /// Where its attachments go: a folder of its own, so another
    /// conversation can't share what this one got.
    attachments: PathBuf,
    /// How an agent starts its tools, as ACP's `session/new` takes it.
    entry: serde_json::Value,
    /// The files it's been shown, which it may get, by id.
    files: HashMap<String, Attached>,
    /// The web addresses it's been shown, in messages, search results and
    /// pages read: the only ones read_web_page reads, so it can't be led
    /// to send what it read here to an address of someone's choosing.
    addresses: Arc<std::sync::Mutex<HashSet<String>>>,
}

impl Chat {
    pub fn new(
        api: Api,
        url: String,
        token: String,
        workspace: Workspace,
        dev_inbox: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Workspace {
            id: workspace_id,
            name: workspace_name,
            role,
            members_can_invite,
            guest,
            ..
        } = workspace;
        // Shift-Return starts a new line; the box grows to ten before it
        // scrolls.
        let composer = cx.new(|cx| {
            TextInput::new("", input_colors, cx)
                .accept_files()
                .multiline(10)
                .talks()
        });
        cx.subscribe_in(&composer, window, |chat, _, talk: &Talk, window, cx| {
            chat.talk(Writing::Message, talk, window, cx)
        })
        .detach();
        cx.subscribe_in(&composer, window, Self::send).detach();
        // `:tada:` becomes 🎉, and `:ta` suggests names.
        cx.observe_in(&composer, window, |chat, _, window, cx| {
            chat.box_changed(Writing::Message, window, cx)
        })
        .detach();
        // The others in the channel see you're typing.
        cx.subscribe(&composer, |chat, _, _: &Typed, cx| {
            chat.typed(Writing::Message, cx)
        })
        .detach();
        cx.subscribe_in(
            &composer,
            window,
            |chat, _, pasted: &PastedFiles, window, cx| {
                let sources = match pasted {
                    PastedFiles::Paths(paths) => paths.iter().cloned().map(Source::Path).collect(),
                    PastedFiles::Images(images) => {
                        images.iter().cloned().map(Source::Pasted).collect()
                    }
                };
                chat.attach(sources, window, cx);
            },
        )
        .detach();
        let channel_name_input = cx.new(|cx| TextInput::new("sales", input_colors, cx));
        cx.subscribe_in(
            &channel_name_input,
            window,
            |chat, _, _: &Submitted, window, cx| chat.create_channel(window, cx),
        )
        .detach();
        // Re-render as the name is typed, to show what it will be saved as.
        cx.observe(&channel_name_input, |_, _, cx| cx.notify())
            .detach();
        let share_org_input = cx.new(|cx| TextInput::new("Your organization", input_colors, cx));
        let join_link_input =
            cx.new(|cx| TextInput::new("yaklet-connect:https://…", input_colors, cx));
        let join_org_input = cx.new(|cx| TextInput::new("Your organization", input_colors, cx));
        cx.subscribe_in(
            &share_org_input,
            window,
            |chat, _, _: &Submitted, window, cx| chat.share_channel(window, cx),
        )
        .detach();
        for input in [&join_link_input, &join_org_input] {
            cx.subscribe_in(input, window, |chat, _, _: &Submitted, window, cx| {
                chat.join_shared(window, cx)
            })
            .detach();
        }
        for input in [&share_org_input, &join_link_input, &join_org_input] {
            cx.observe(input, |_, _, cx| cx.notify()).detach();
        }
        // A long topic wraps, all of it in sight as it's changed; Return
        // still saves it.
        let topic_input = cx.new(|cx| {
            TextInput::new("What it’s for", input_colors, cx)
                .multiline(4)
                .one_paragraph()
        });
        let rename_input = cx.new(|cx| TextInput::new("sales", input_colors, cx));
        for input in [&topic_input, &rename_input] {
            cx.subscribe_in(input, window, |chat, _, _: &Submitted, window, cx| {
                chat.save_details(window, cx)
            })
            .detach();
            cx.observe(input, |_, _, cx| cx.notify()).detach();
        }
        let label_input = cx.new(|cx| TextInput::new("Projects", input_colors, cx).cancellable());
        cx.subscribe_in(
            &label_input,
            window,
            |chat, _, _: &Submitted, window, cx| chat.name_label(window, cx),
        )
        .detach();
        cx.subscribe_in(
            &label_input,
            window,
            |chat, _, _: &Cancelled, window, cx| {
                chat.sidebar_menu = None;
                window.focus(&chat.composer.focus_handle(cx), cx);
                cx.notify();
            },
        )
        .detach();
        let invite_input = cx.new(|cx| TextInput::new("name@company.com", input_colors, cx));
        let guest_search = cx.new(|cx| TextInput::new("Search for a channel", input_colors, cx));
        cx.observe(&guest_search, |_, _, cx| cx.notify()).detach();
        // The button says "Send invites" once there are several addresses.
        cx.observe(&invite_input, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(
            &invite_input,
            window,
            |chat, _, _: &Submitted, window, cx| chat.send_invites(window, cx),
        )
        .detach();
        let name_input = cx.new(|cx| TextInput::new("Your name", input_colors, cx));
        cx.subscribe_in(&name_input, window, |chat, _, _: &Submitted, window, cx| {
            chat.save_profile(window, cx)
        })
        .detach();
        let bio_input = cx.new(|cx| {
            TextInput::new(
                "What you do, where you are, how best to reach you",
                input_colors,
                cx,
            )
            .multiline(8)
            .hint_wraps()
        });
        // The count under it changes as it's typed in.
        cx.observe(&bio_input, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&bio_input, window, |chat, _, _: &Submitted, window, cx| {
            chat.save_profile(window, cx)
        })
        .detach();
        let agent_name_input = cx.new(|cx| TextInput::new("Claude", input_colors, cx));
        cx.subscribe_in(
            &agent_name_input,
            window,
            |chat, _, _: &Submitted, window, cx| {
                if chat.pane == Pane::EditAgent {
                    chat.save_agent(window, cx)
                } else {
                    chat.add_agent(window, cx)
                }
            },
        )
        .detach();
        // Another window may run your agents once this one's gone, and
        // this one takes over those another lets go.
        let this_window = cx.entity_id();
        cx.on_release(move |chat, cx| {
            agents::release(this_window, cx);
            // Closed while talking or writing it down: Whisper's let go in
            // a while all the same.
            if chat.listening.is_some()
                || chat.voice_writing.is_some()
                || chat.voice_sending.is_some()
            {
                voice::let_go_after(TRANSCRIBER_KEPT);
            }
            for token in chat.tool_sessions.keys() {
                mcp::unregister(token);
            }
        })
        .detach();
        cx.observe_global::<agents::Claims>(|chat, cx| chat.host_agents(cx))
            .detach();
        let status_input = cx.new(|cx| TextInput::new("What’s your status?", input_colors, cx));
        cx.subscribe_in(
            &status_input,
            window,
            |chat, _, _: &Submitted, window, cx| chat.save_profile(window, cx),
        )
        .detach();
        // Up with nothing typed edits your last message, as in Slack.
        cx.subscribe_in(&composer, window, |chat, _, _: &UpWhenEmpty, window, cx| {
            chat.edit_last(window, cx)
        })
        .detach();
        // Changing a message you sent: Return saves, Escape doesn't.
        let edit_input = cx.new(|cx| {
            TextInput::new("", input_colors, cx)
                .multiline(10)
                .cancellable()
        });
        cx.subscribe_in(&edit_input, window, |chat, _, _: &Submitted, window, cx| {
            chat.save_edit(window, cx)
        })
        .detach();
        cx.subscribe_in(&edit_input, window, |chat, _, _: &Cancelled, window, cx| {
            chat.stop_editing(window, cx)
        })
        .detach();
        // It grows as lines are added, and its message with it.
        cx.observe(&edit_input, |chat, _, cx| chat.remeasure_editing(cx))
            .detach();
        window.focus(&composer.focus_handle(cx), cx);

        // The search box hands the arrow keys, Return and Escape to the
        // results, as the box does to suggestions.
        let search_input = cx.new(|cx| {
            let mut input = TextInput::new(format!("Search {workspace_name}"), search_colors, cx);
            input.set_suggesting(true, cx);
            input
        });
        cx.observe_in(&search_input, window, |chat, _, window, cx| {
            chat.search_changed(window, cx)
        })
        .detach();

        // Replies: Return sends, Shift-Return starts a line, Escape closes
        // the thread, and `:name` and `@name` suggest as in the main box.
        let reply_input = cx.new(|cx| {
            TextInput::new("Reply…", input_colors, cx)
                .multiline(10)
                .cancellable()
                .talks()
        });
        cx.subscribe_in(&reply_input, window, |chat, _, talk: &Talk, window, cx| {
            chat.talk(Writing::Reply, talk, window, cx)
        })
        .detach();
        cx.subscribe_in(
            &reply_input,
            window,
            |chat, _, _: &Submitted, window, cx| chat.send_reply(window, cx),
        )
        .detach();
        cx.subscribe_in(
            &reply_input,
            window,
            |chat, _, _: &Cancelled, window, cx| {
                // Talking into it, Escape stops that rather than the thread.
                if chat
                    .listening
                    .as_ref()
                    .is_some_and(|(into, _, _)| *into == Writing::Reply)
                {
                    chat.cancel_listening(cx);
                } else {
                    chat.close_thread(window, cx)
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &reply_input,
            window,
            |chat, _, _: &UpWhenEmpty, window, cx| chat.edit_last_reply(window, cx),
        )
        .detach();
        cx.observe_in(&reply_input, window, |chat, _, window, cx| {
            chat.box_changed(Writing::Reply, window, cx)
        })
        .detach();
        cx.subscribe(&reply_input, |chat, _, _: &Typed, cx| {
            chat.typed(Writing::Reply, cx)
        })
        .detach();

        // Nearing the top loads the page of messages before, and nearing
        // the bottom the page after, if the newest aren't loaded. The list
        // is mid-scroll when it calls this, so loading mustn't touch it.
        let list = ListState::new(0, ListAlignment::Bottom, px(500.));
        let this = cx.entity().downgrade();
        list.set_scroll_handler(move |event, _, cx| {
            if event.visible_range.start < LOAD_OLDER_WITHIN {
                this.update(cx, |chat, cx| chat.load_older(cx)).ok();
            }
            if event.visible_range.end + LOAD_NEWER_WITHIN >= event.count {
                this.update(cx, |chat, cx| chat.load_newer(cx)).ok();
            }
        });

        // Coming to the front reads the open channel.
        cx.observe_window_activation(window, |chat, window, cx| {
            chat.window_active = window.is_window_active();
            // A key let go of in another app is never heard here.
            if !chat.window_active {
                for input in [chat.composer.clone(), chat.reply_input.clone()] {
                    input.update(cx, |input, cx| input.release_space(cx));
                }
            }
            chat.mark_read();
            cx.notify();
        })
        .detach();
        // Nor one let go of once a box has lost focus.
        for input in [composer.clone(), reply_input.clone()] {
            let handle = input.focus_handle(cx);
            cx.on_blur(&handle, window, move |_, _, cx| {
                input.update(cx, |input, cx| input.release_space(cx));
            })
            .detach();
        }

        let connection = net::connect(url, token, api.log().cloned());
        let agent_host = cx.new(|_| {
            AgentHost::new(
                connection.outgoing.clone(),
                api.clone(),
                workspace_id.clone(),
            )
        });
        let vault_name_input = cx.new(|cx| TextInput::new("GITHUB_TOKEN", input_colors, cx));
        let gateway_account_input =
            cx.new(|cx| TextInput::new("32 letters and digits", input_colors, cx));
        let gateway_id_input = cx.new(|cx| TextInput::new("my-gateway", input_colors, cx));
        let models_limit_input = cx.new(|cx| TextInput::new("No limit", input_colors, cx));
        let cloudflare_account_input =
            cx.new(|cx| TextInput::new("Not needed for one account", input_colors, cx));
        let app_name_input = cx.new(|cx| TextInput::new("Deploy Bot", input_colors, cx));
        let app_about_input = cx.new(|cx| TextInput::new("Says when we deploy", input_colors, cx));
        let vault_note_input =
            cx.new(|cx| TextInput::new("Opens pull requests on our GitHub", input_colors, cx));
        let model_filter_input = cx.new(|cx| TextInput::new("Find a model", input_colors, cx));
        let sites_filter = cx.new(|cx| TextInput::new("Find a site", input_colors, cx));
        // The list narrows as it's typed in, and Return opens the first
        // site it shows.
        cx.subscribe(&sites_filter, |chat, _, _: &Typed, cx| {
            chat.sites_scroll.scroll_to_item(0);
            cx.notify();
        })
        .detach();
        cx.subscribe(&sites_filter, |chat, _, _: &Submitted, cx| {
            let first = chat.selected_channel().and_then(|channel| {
                chat.sites_listed(channel, cx)
                    .first()
                    .map(|site| site.id.clone())
            });
            if first.is_some() {
                chat.show_page(first, cx);
            }
        })
        .detach();
        // Typing in a dropdown's box starts its choices over, at the top.
        cx.subscribe(&model_filter_input, |chat, _, _: &Typed, cx| {
            chat.dropdown_typed(cx)
        })
        .detach();
        // What it's doing shows under its messages.
        cx.observe(&agent_host, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&agent_host, |chat, _, heads_up: &HeadsUp, _| {
            chat.agent_heads_up(heads_up)
        })
        .detach();
        cx.subscribe(&agent_host, |chat, _, known: &SettingsKnown, cx| {
            chat.settings_known(known, cx)
        })
        .detach();
        // Agents' tool calls are answered here.
        let (tool_calls, incoming_calls) = async_channel::unbounded::<mcp::Call>();
        cx.spawn(async move |this, cx| {
            while let Ok(call) = incoming_calls.recv().await {
                if this
                    .update(cx, |chat, cx| chat.answer_tool(call, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let events = connection.events;
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let handled = this.update_in(cx, |chat, window, cx| chat.handle(event, window, cx));
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();

        // Keys pressed in a page are the page's: the window hears them
        // first, as its view holds the page's.
        let (reply_reads, seen) = async_channel::bounded::<(String, i64)>(64);
        let client = api.clone();
        let workspace = workspace_id.clone();
        cx.background_executor()
            .spawn(async move {
                while let Ok((room, id)) = seen.recv().await {
                    let _ = client.read_reply(&workspace, &room, id);
                }
            })
            .detach();
        let page_web: Rc<page_view::PageWeb> = Rc::default();
        let desktop_web: Rc<page_view::PageWeb> = Rc::default();
        let desk = Rc::downgrade(&desktop_web);
        let page = Rc::downgrade(&page_web);
        let page_keys = cx.intercept_keystrokes(move |event, window, cx| {
            if desk
                .upgrade()
                .is_some_and(|d| d.page_key(event, window, cx))
                || page
                    .upgrade()
                    .is_some_and(|page| page.page_key(event, window, cx))
            {
                cx.stop_propagation();
            }
        });

        Self {
            api,
            workspace_id,
            workspace_name,
            role,
            members_can_invite,
            guest: guest.is_some(),
            invite_as: InviteAs::Member,
            guest_channels: Vec::new(),
            guest_search,
            guest_days: None,
            removing: None,
            handing_over: None,
            dev_inbox,
            invite_input,
            name_input,
            bio_input,
            status_input,
            status_emoji: String::new(),
            status_clear: ClearAfter::Never,
            status_timer: None,
            status_wake: None,
            profiles: HashMap::new(),
            pictures: HashMap::new(),
            large_picture: None,
            profile_card: None,
            profile_focus: cx.focus_handle(),
            pane_focus: cx.focus_handle(),
            picture_busy: false,
            roster: None,
            roster_loads: 0,
            not_emailed: Vec::new(),
            invited: Vec::new(),
            outgoing: connection.outgoing,
            connected: false,
            me: None,
            channels: Vec::new(),
            people: HashMap::new(),
            selected: None,
            messages: HashMap::new(),
            history: HashMap::new(),
            unread: HashMap::new(),
            read_sent: HashMap::new(),
            window_active: window.is_window_active(),
            badge: notify::Badge::new(),
            drafts: HashMap::new(),
            attachments: HashMap::new(),
            next_attachment: 0,
            send_when_uploaded: HashSet::new(),
            ticking: false,
            images: HashMap::new(),
            shown_at: HashMap::new(),
            frame: 0,
            side_by_side: true,
            page_shown: None,
            page_web,
            desktop_web,
            desktop_url: String::new(),
            tools_open: false,
            _page_keys: page_keys,
            sites_shown: None,
            recent_sites: HashMap::new(),
            sites_filter,
            sites_scroll: ScrollHandle::new(),
            unfolded: HashSet::new(),
            unconfirmed: Vec::new(),
            put_back: Vec::new(),
            sends: 0,
            preview: None,
            preview_focus: cx.focus_handle(),
            text_selection: None,
            painted: Rc::default(),
            drag_pointer: None,
            autoscrolling: false,
            hovered_link: None,
            hovered_message: None,
            pressed_link: None,
            suggestions: Vec::new(),
            suggestion_index: 0,
            suggestion_range: 0..0,
            dismissed_at: None,
            picker: None,
            people_open: false,
            people_focus: cx.focus_handle(),
            fresh_after: None,
            recent_emoji: STARTING_EMOJI.map(str::to_string).to_vec(),
            anchors: Rc::default(),
            fetching_files: HashMap::new(),
            file_view: None,
            file_views: 0,
            editing: None,
            edit_input,
            pane: Pane::Messages,
            list,
            composer,
            channel_name_input,
            sharing: sharing::Sharing::default(),
            links: links::Links::default(),
            share_org_input,
            join_link_input,
            join_org_input,
            left: HashSet::new(),
            topic_input,
            rename_input,
            details_from: (String::new(), String::new()),
            ai: AiFeatures::default(),
            ai_settings: None,
            web_tools: Arc::default(),
            web_draft: WebToolSet::all(true),
            models_settings: None,
            models_form_filled: false,
            balances: None,
            balances_loading: false,
            balances_asked: 0,
            hosted: false,
            integration_open: None,
            library: knowledge::State::new(cx),
            integrations_picking: false,
            integration_removing: false,
            gateway_account_input,
            gateway_id_input,
            models_limit_input,
            cloudflare_account_input,
            apps: None,
            app_name_input,
            app_about_input,
            app_scopes_draft: vec!["chat:write".to_string()],
            app_shown: None,
            app_removing: None,
            webhook_picking: None,
            web_settings: None,
            archiving: false,
            muted: HashSet::new(),
            closed: HashSet::new(),
            labels: Vec::new(),
            labels_heard: Vec::new(),
            label_changes: Vec::new(),
            sidebar_menu: None,
            label_input,
            paused_until: None,
            pause_menu: false,
            email_missed: None,
            email_missed_changes: 0,
            direct_picks: Vec::new(),
            exporting: false,
            export_problem: None,
            pins: None,
            saved: HashSet::new(),
            saved_list: None,
            new_channel_private: false,
            busy: false,
            problem: None,
            composer_notes: HashMap::new(),
            moving: Rc::default(),
            search_input,
            search_typed: String::new(),
            search_edits: 0,
            search: Search::default(),
            search_scroll: ScrollHandle::new(),
            dropdown: None,
            dropdown_focus: cx.focus_handle(),
            server_searches: false,
            jump: None,
            lit: None,
            lits: 0,
            thread: None,
            // Read from the top, from the message it's about.
            thread_list: ListState::new(0, ListAlignment::Top, px(500.)),
            thread_fit: Rc::default(),
            thread_painted: Rc::default(),
            reply_input,
            reply_drafts: HashMap::new(),
            reply_problem: None,
            suggesting_for: Writing::Message,
            team_emoji: Default::default(),
            loading_emoji: false,
            reply_reads,
            newest_heard: HashMap::new(),
            reply_notes: HashMap::new(),
            gone: HashSet::new(),
            online: HashSet::new(),
            typing: HashMap::new(),
            typing_said: HashMap::new(),
            typing_watched: false,
            agent_name_input,
            agent_runtime: None,
            installed: None,
            hosting: Vec::new(),
            local_agents: HashSet::new(),
            local_hosted: Vec::new(),
            model_said: HashMap::new(),
            model_telling: HashSet::new(),
            removing_agent: None,
            editing_agent: None,
            agent_folder: None,
            agent_host,
            expanded_work: HashSet::new(),
            tool_calls,
            tool_sessions: HashMap::new(),
            tool_tokens: HashMap::new(),
            tool_requests: HashMap::new(),
            tool_requests_sent: 0,
            tool_shares: HashMap::new(),
            vault: None,
            vault_name_input,
            vault_note_input,
            model_filter_input,
            listening: None,
            voice_writing: None,
            voice_asking: None,
            voice_downloading: None,
            voice_note: None,
            voice_sending: None,
            voice_sends: 0,
            playing: None,
            sounds: HashMap::new(),
            sounds_kept: VecDeque::new(),
            fetching_sounds: HashSet::new(),
            play_speed: 1.0,
            wanted_sound: None,
            unplayable: HashSet::new(),
            sound_ticks: 0,
            vault_only: None,
            vault_removing: None,
            vault_replacing: None,
            sites: None,
            sites_loading: false,
        }
    }

    fn handle(&mut self, event: NetEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            NetEvent::Connected => {
                self.connected = true;
                // A message waiting for its images that couldn't go while
                // offline goes now.
                if let Some(channel_id) = self.selected.clone() {
                    self.send_if_uploaded(&channel_id, window, cx);
                }
            }
            NetEvent::Disconnected => {
                self.connected = false;
                self.tools_disconnected();
                // What the agents write waits for the server to hear again
                // what this window runs.
                self.agent_host
                    .update(cx, |host, cx| host.set_online(false, cx));
                // Not known again until the hello.
                self.online.clear();
                self.typing.clear();
                // Each goes ahead of what's in the box, so newest first leaves
                // them in the order they were sent.
                for sent in std::mem::take(&mut self.unconfirmed).into_iter().rev() {
                    self.put_back(
                        sent,
                        "Your message didn’t send: the connection dropped. It’s back in the box.",
                        window,
                        cx,
                    );
                }
            }
            NetEvent::SignedOut => cx.emit(SignOut),
            NetEvent::Removed => cx.emit(LeftWorkspace),
            NetEvent::Server(ServerMsg::Settings {
                members_can_invite,
                primary_owner_id,
            }) => {
                self.members_can_invite = members_can_invite;
                // Handed to someone: the people list says who, now.
                if let Some(primary) = primary_owner_id {
                    if let Some(roster) = &mut self.roster {
                        for member in &mut roster.members {
                            member.primary = member.user_id == primary;
                            if member.primary {
                                member.role = Role::Owner;
                            }
                        }
                    }
                    self.handing_over = None;
                    if self.pane == Pane::Invite {
                        self.load_roster(window, cx);
                    }
                }
                // Someone who may no longer invite isn't left inviting.
                if self.pane == Pane::Invite && !self.can_invite() {
                    self.back_to_messages(window, cx);
                }
            }
            // Refused what a tool asked for: the tool says why.
            NetEvent::Server(ServerMsg::Error {
                client_id: Some(id),
                message,
            }) if id.starts_with("request:") => {
                if let Some((_, reply)) = self.tool_requests.remove(&id["request:".len()..]) {
                    let _ = reply.send(Err(message));
                }
            }
            NetEvent::Server(ServerMsg::Error {
                client_id: Some(id),
                message,
            }) if self.tool_shares.contains_key(&id) => {
                if let Some(reply) = self.tool_shares.remove(&id) {
                    let _ = reply.send(Err(format!("It wasn’t shared: {message}")));
                }
            }
            // An agent's answer refused, or what it's writing: it stops,
            // and says nothing.
            NetEvent::Server(ServerMsg::Error {
                client_id: Some(id),
                ..
            }) if id.starts_with("progress:")
                || self.agent_host.update(cx, |host, cx| host.refused(&id, cx)) =>
            {
                if let Some(message_id) =
                    id.strip_prefix("progress:").and_then(|id| id.parse().ok())
                {
                    self.agent_host
                        .update(cx, |host, cx| host.gone(message_id, cx));
                }
            }
            NetEvent::Server(ServerMsg::Error { client_id, message }) => {
                let refused = client_id.and_then(|id| {
                    let ix = self
                        .unconfirmed
                        .iter()
                        .position(|sent| sent.client_id == id)?;
                    Some(self.unconfirmed.remove(ix))
                });
                match refused {
                    Some(sent) => self.put_back(sent, &message, window, cx),
                    None => self.problem = Some(message),
                }
            }
            NetEvent::Server(ServerMsg::Hello {
                user_id,
                channels,
                people,
                unread,
                search,
                online,
                members_can_invite,
                left,
                muted,
                closed,
                labels,
                web_tools,
                ai,
                paused_until,
                saved,
            }) => {
                self.refresh_emoji(window, cx);
                self.set_ai(ai, cx);
                self.set_web_flag(web_tools, cx);
                self.muted = muted.into_iter().collect();
                self.closed = closed.into_iter().collect();
                // What was changed here and not answered goes again.
                self.labels_heard = labels;
                for (request, change) in &self.label_changes {
                    let _ = self.outgoing.try_send(ClientMsg::ChangeLabels {
                        change: change.clone(),
                        request: Some(request.clone()),
                    });
                }
                self.show_labels();
                self.saved = saved.into_iter().collect();
                // What's saved may have changed while the connection was down.
                if self.pane == Pane::Saved {
                    self.load_saved();
                }
                self.paused_until = paused_until;
                self.watch_pause(cx);
                self.me = Some(user_id);
                self.members_can_invite = members_can_invite;
                self.left = left.into_iter().collect();
                self.channels = channels;
                self.server_searches = search;
                self.online = online.into_iter().collect();
                // A page shown hears nothing of what changed while the
                // connection was down: it reads its values again.
                self.page_reconnected();
                // A page shown, changed or removed while the connection was
                // down: opened again, or back to the messages.
                if let Some(channel) = self
                    .page_shown
                    .as_ref()
                    .and_then(|shown| self.channel(&shown.channel_id))
                    .cloned()
                {
                    self.page_channel_changed(&channel, window, cx);
                }
                // Whoever was typing will say so again.
                self.typing.clear();
                // A search whose answer the connection dropped is asked
                // again.
                if self.search.loading {
                    self.search.loading = false;
                    if search && self.pane == Pane::Search {
                        self.run_search(None, cx);
                    }
                }
                // Pictures nobody has now go, and those that failed may load.
                let pictures: HashSet<String> = people
                    .iter()
                    .filter_map(|person| person.picture.as_ref())
                    .map(|picture| picture.id.clone())
                    .collect();
                self.pictures.retain(|id, picture| {
                    let keep = pictures.contains(id) && !matches!(picture, Picture::Failed);
                    if !keep && let Picture::Ready(small) = picture {
                        let _ = window.drop_image(small.clone());
                    }
                    keep
                });
                // A new connection runs nothing until it's told.
                self.hosting.clear();
                self.people.clear();
                self.profiles.clear();
                self.reload_hosted();
                for person in people {
                    self.know(person, window, cx);
                }
                // Said even if another window runs them all, in case this
                // one's socket was told otherwise before it dropped.
                let anything_here = !self.local_agents.is_empty();
                self.tell_hosting(anything_here, cx);
                self.agent_host
                    .update(cx, |host, cx| host.set_online(true, cx));
                // Anything could have been said while disconnected: reload.
                self.messages.clear();
                self.history.clear();
                // And images that failed to load may load now.
                self.images
                    .retain(|_, loaded| !matches!(loaded, Loaded::Failed));
                let visible: HashSet<String> = self
                    .channels
                    .iter()
                    .map(|channel| channel.id.clone())
                    .collect();
                // The server knows what's been read, here and elsewhere.
                self.unread = unread
                    .into_iter()
                    .map(|unread| (unread.channel_id.clone(), Unseen::from(unread)))
                    .collect();
                self.read_sent.clear();
                self.update_badge();
                notify::ask_permission();
                if let Some(me) = &self.me {
                    notify::tidy(
                        me,
                        &self.workspace_id,
                        self.unread.keys().cloned().collect(),
                    );
                }

                let keep = self.selected.clone().filter(|id| visible.contains(id));
                // #general, unless you've closed it.
                let general = self.landing().or_else(|| {
                    self.channels
                        .iter()
                        .find(|channel| {
                            channel.kind == ChannelKind::Public && channel.name == "general"
                        })
                        .or(self.channels.first())
                        .map(|channel| channel.id.clone())
                });
                // The open thread loads again, if it's still there.
                if let Some(thread) = &self.thread {
                    let _ = self.outgoing.try_send(ClientMsg::LoadThread {
                        channel_id: thread.channel_id.clone(),
                        parent_id: thread.parent_id,
                        request: None,
                    });
                }
                // A search result being opened opens at the newest instead.
                self.jump = None;
                if let Some(target) = keep.or(general) {
                    if self.selected.as_ref() == Some(&target) {
                        // Still there: reload its messages, leaving the box,
                        // the focus and anything open over it alone.
                        self.list.reset(0);
                        self.text_selection = None;
                        self.drag_pointer = None;
                        let _ = self.outgoing.try_send(ClientMsg::LoadHistory {
                            channel_id: target,
                            before: None,
                            after: None,
                            around: None,
                            request: None,
                        });
                    } else {
                        // Gone while offline: open another, taking focus
                        // only if nothing else has it.
                        // The picker closes with it, so the box takes the
                        // focus the picker had.
                        let focus = self.pane == Pane::Messages && self.preview.is_none();
                        // Away from any result the search box was for.
                        if self.pane != Pane::Search {
                            self.clear_search(window, cx);
                        }
                        self.open_channel(target, focus, window, cx);
                    }
                }
            }
            // Answers an agent's tools asked for, not to show.
            NetEvent::Server(ServerMsg::History {
                request: Some(request),
                messages,
                more,
                ..
            }) => self.tool_answered(&request, messages, more, false),
            NetEvent::Server(ServerMsg::Thread {
                request: Some(request),
                parent,
                replies,
                ..
            }) => self.tool_answered(
                &request,
                std::iter::once(parent).chain(replies).collect(),
                false,
                false,
            ),
            NetEvent::Server(ServerMsg::SearchResults {
                request: Some(request),
                messages,
                more,
                ..
            }) => self.tool_answered(&request, messages, more, true),
            NetEvent::Server(ServerMsg::History {
                channel_id,
                messages,
                before,
                after,
                around,
                more,
                newer,
                request: _,
            }) => 'history: {
                let showing = self.selected.as_deref() == Some(channel_id.as_str());
                let jumping_here = self.jump.as_ref().map(|(id, at)| (id == &channel_id, *at));
                match (before, after) {
                    // The newest, or those around a search result: what's
                    // loaded starts again from these.
                    (None, None) => {
                        let wanted = match (around, jumping_here) {
                            (Some(at), Some((true, jump))) => at == jump,
                            // A jump here has been left since.
                            (Some(_), _) => false,
                            // On its way to a search result instead.
                            (None, Some((true, _))) => false,
                            (None, _) => true,
                        };
                        if !wanted {
                            break 'history;
                        }
                        if showing {
                            self.list.reset(messages.len());
                            // Opened before any were loaded: read up to where the
                            // server says, if something came meanwhile, or else
                            // all of these. Around a search result, only what the
                            // server says: until then, whatever comes next.
                            if self.fresh_after.is_none() {
                                let unread = self.unread.get(&channel_id);
                                self.fresh_after = match around {
                                    Some(_) => unread.map(|unseen| unseen.after),
                                    None => {
                                        let newest =
                                            messages.last().map_or(0, |message| message.id);
                                        Some(
                                            unread
                                                .map_or(newest, |unseen| unseen.after.min(newest)),
                                        )
                                    }
                                };
                            }
                        }
                        let found = around.map(|at| {
                            // Or the one after, if it was deleted meanwhile.
                            let ix = messages
                                .iter()
                                .position(|message| message.id >= at)
                                .unwrap_or(messages.len().saturating_sub(1));
                            (ix, at)
                        });
                        self.messages.insert(channel_id.clone(), messages);
                        self.history.insert(
                            channel_id.clone(),
                            History {
                                more,
                                newer,
                                ..History::default()
                            },
                        );
                        // Messages put back in the box arrived if they're among
                        // the newest; around a search result, that can't be told.
                        if around.is_none() {
                            self.settle_put_back(&channel_id, window, cx);
                        }
                        if let Some((ix, at)) = found {
                            self.jump = None;
                            if showing {
                                self.show_lit(ix, at, cx);
                            }
                        }
                        if showing {
                            self.mark_read();
                        }
                    }
                    // Older messages, to go above those loaded, if they still
                    // follow on from them.
                    (Some(before), _) => {
                        let Some(stored) = self.messages.get_mut(&channel_id) else {
                            break 'history;
                        };
                        let history = self.history.entry(channel_id.clone()).or_default();
                        history.loading = false;
                        if stored.first().map(|message| message.id) != Some(before) {
                            // Its first message was deleted meanwhile, say:
                            // ask again from the one that's first now.
                            break 'history;
                        }
                        history.more = more;
                        let count = messages.len();
                        stored.splice(0..0, messages);
                        if showing && count > 0 {
                            // The list keeps what's on screen where it is.
                            self.list.splice(0..0, count);
                        } else if showing && !more {
                            // Nothing older after all: the first message gains
                            // the note that this is the start, so measure it
                            // again.
                            self.list.splice(0..1, 1);
                        }
                    }
                    // Newer messages, to go below those around a search
                    // result, if they still follow on from them.
                    (None, Some(after)) => {
                        let Some(stored) = self.messages.get_mut(&channel_id) else {
                            break 'history;
                        };
                        let history = self.history.entry(channel_id.clone()).or_default();
                        history.loading_newer = false;
                        if stored.last().map(|message| message.id) != Some(after) {
                            break 'history;
                        }
                        history.newer = newer;
                        let start = stored.len();
                        stored.extend(messages);
                        if showing {
                            // Where it was, even if that's the very end, which the
                            // list would otherwise follow to the new end, past
                            // these.
                            let top = self.list.logical_scroll_top();
                            self.list.splice(start..start, stored.len() - start);
                            self.list.scroll_to(if top.item_ix < start {
                                top
                            } else {
                                ListOffset {
                                    item_ix: start.saturating_sub(1),
                                    offset_in_item: px(0.),
                                }
                            });
                            if !newer {
                                // Caught up with the newest: they're read.
                                self.mark_read();
                            }
                        }
                    }
                }
            }
            NetEvent::Server(ServerMsg::Message(message)) if message.parent_id.is_some() => {
                self.stopped_typing(&message);
                self.consider_agents(&message, cx);
                self.reply_arrived(message, window)
            }
            NetEvent::Server(ServerMsg::Message(message)) => {
                self.stopped_typing(&message);
                self.consider_agents(&message, cx);
                self.page_heard_message(&message, false);
                let showing = self.selected.as_deref() == Some(message.channel_id.as_str());
                let mine = self.me.as_deref() == Some(message.author_id.as_str());
                let seen = self.looking_at(&message.channel_id);
                // New since the open channel was opened, before its history
                // came: everything before it was read.
                if showing && self.fresh_after.is_none() {
                    self.fresh_after = Some(message.id - 1);
                }
                if mine {
                    // The server counts it read for whoever sent it.
                    let sent = self
                        .read_sent
                        .entry(message.channel_id.clone())
                        .or_default();
                    *sent = (*sent).max(message.id);
                } else if !seen {
                    self.note_unread(&message);
                }
                match &message.client_id {
                    Some(client_id) => self.confirm(client_id, window),
                    // A server from before ids were echoed.
                    None if mine => self.confirm_by_text(&message, window),
                    None => {}
                }
                // Not after those around a search result, which stop short of
                // the newest: it comes with the rest once they're loaded.
                let short = self.short_of_newest(&message.channel_id);
                if let Some(stored) = self.messages.get_mut(&message.channel_id)
                    && !short
                    // Sent again after a reconnect, and already shown.
                    && !stored.iter().any(|known| known.id == message.id)
                {
                    stored.push(message);
                    if showing {
                        let end = stored.len() - 1;
                        self.list.splice(end..end, 1);
                    }
                }
                if seen && !mine {
                    self.mark_read();
                }
            }
            // Read here or elsewhere: the server says what's still unread,
            // which is exact, as later messages come after this.
            NetEvent::Server(ServerMsg::Read {
                channel_id,
                message_id,
                unread,
            }) => 'read: {
                let sent = self.read_sent.entry(channel_id.clone()).or_default();
                // Behind what this window has marked read, whose own read is
                // on its way: what it says is unread is out of date.
                if *sent > message_id {
                    break 'read;
                }
                *sent = message_id;
                let had = match unread {
                    Some(unread) if !self.hushed(&channel_id) => {
                        self.unread.insert(channel_id.clone(), Unseen::from(unread))
                    }
                    _ => self.unread.remove(&channel_id),
                };
                self.update_badge();
                if had.is_some()
                    && let Some(thread) = self.thread(&channel_id)
                {
                    notify::forget(&thread, message_id);
                }
            }
            NetEvent::Server(ServerMsg::Edited(mut message)) => {
                self.page_heard_message(&message, true);
                if message.work.is_some() {
                    self.agent_host.update(cx, |host, _| host.edited(&message));
                }
                let showing = self.selected.as_deref() == Some(message.channel_id.as_str());
                // The pins and saved messages showing say what it says now.
                let pins = self.pins.as_mut().map(|(_, pins)| pins);
                for list in pins.into_iter().chain(self.saved_list.as_mut()) {
                    if let Some(shown) = list.iter_mut().find(|shown| shown.id == message.id) {
                        *shown = Message {
                            client_id: None,
                            ..message.clone()
                        };
                    }
                }
                self.change_in_thread(message.id, |shown| {
                    *shown = Message {
                        client_id: shown.client_id.take(),
                        ..message.clone()
                    };
                });
                if let Some(found) = self
                    .search
                    .results
                    .iter_mut()
                    .find(|found| found.id == message.id)
                {
                    *found = message.clone();
                }
                if let Some(stored) = self.messages.get_mut(&message.channel_id)
                    && let Some(ix) = stored.iter().position(|known| known.id == message.id)
                {
                    // Kept for telling whether a put-back message arrived.
                    message.client_id = stored[ix].client_id.take();
                    stored[ix] = message;
                    if showing {
                        self.list.remeasure_items(ix..ix + 1);
                    }
                }
            }
            // Its unread counts come separately, with a read.
            NetEvent::Server(ServerMsg::Deleted {
                channel_id,
                message_id,
            }) => {
                self.page_heard_deleted(&channel_id, message_id);
                // Its sound stops.
                let sound = self.playing.as_ref().map(|p| p.file_id.clone());
                if let Some(sound) = sound
                    && self.messages.get(&channel_id).is_some_and(|messages| {
                        messages.iter().any(|m| {
                            m.id == message_id && m.files.iter().any(|file| file.id == sound)
                        })
                    })
                {
                    self.stop_sound();
                }
                // An agent's answer being written stops.
                self.agent_host
                    .update(cx, |host, cx| host.gone(message_id, cx));
                self.remove_message(&channel_id, message_id, window, cx)
            }
            NetEvent::Server(ServerMsg::Previews {
                channel_id,
                message_id,
                previews,
            }) => {
                self.change_in_thread(message_id, |shown| shown.previews = previews.clone());
                let showing = self.selected.as_deref() == Some(channel_id.as_str());
                if let Some(stored) = self.messages.get_mut(&channel_id)
                    && let Some(ix) = stored.iter().position(|m| m.id == message_id)
                {
                    stored[ix].previews = previews.clone();
                    if showing {
                        // It's taller now: measure it again.
                        // Measure it again where it is: a splice would move
                        // the view to its top.
                        self.list.remeasure_items(ix..ix + 1);
                    }
                }
            }
            NetEvent::Server(ServerMsg::Reactions {
                channel_id,
                message_id,
                reactions,
            }) => {
                if reactions
                    .iter()
                    .any(|r| r.emoji.starts_with(':') && !self.team_emoji.contains_key(&r.emoji))
                {
                    self.refresh_emoji(window, cx);
                }
                self.change_in_thread(message_id, |shown| shown.reactions = reactions.clone());
                let showing = self.selected.as_deref() == Some(channel_id.as_str());
                if let Some(stored) = self.messages.get_mut(&channel_id)
                    && let Some(ix) = stored.iter().position(|m| m.id == message_id)
                {
                    stored[ix].reactions = reactions.clone();
                    if showing {
                        // Measure it again where it is: a splice would move
                        // the view to its top.
                        self.list.remeasure_items(ix..ix + 1);
                    }
                }
            }
            NetEvent::Server(ServerMsg::Presence { user_id, online }) => {
                if online {
                    self.online.insert(user_id);
                } else {
                    self.online.remove(&user_id);
                }
            }
            NetEvent::Server(ServerMsg::Typing {
                channel_id,
                parent_id,
                user_id,
            }) => self.someone_typing(channel_id, parent_id, user_id, cx),
            NetEvent::Server(ServerMsg::Thread {
                channel_id,
                parent,
                replies,
                request: _,
            }) => {
                if let Some(thread) = &mut self.thread
                    && thread.parent_id == parent.id
                    && thread.channel_id == channel_id
                {
                    let newest = replies.last().map_or(parent.id, |reply| reply.id);
                    let parent_id = parent.id;
                    let arrived: HashSet<String> = replies
                        .iter()
                        .filter_map(|reply| reply.client_id.clone())
                        .collect();
                    thread.parent = Some(parent);
                    thread.replies = replies;
                    thread.loaded = true;
                    let light = thread.light.take();
                    self.thread_list.reset(1 + thread.replies.len());
                    if let Some(light) = light {
                        self.light_reply(light, cx);
                    }
                    self.heard(&channel_id, newest);
                    self.mark_read();
                    self.settle_reply_put_back(parent_id, &arrived, window, cx);
                }
            }
            NetEvent::Server(ServerMsg::Replies {
                channel_id,
                message_id,
                replies,
            }) => {
                let showing = self.selected.as_deref() == Some(channel_id.as_str());
                if let Some(stored) = self.messages.get_mut(&channel_id)
                    && let Some(ix) = stored.iter().position(|m| m.id == message_id)
                {
                    stored[ix].replies = replies.clone();
                    if showing {
                        self.list.remeasure_items(ix..ix + 1);
                    }
                }
                if let Some(thread) = &mut self.thread
                    && thread.parent_id == message_id
                    && let Some(parent) = &mut thread.parent
                {
                    parent.replies = replies;
                    if self.thread_list.item_count() > 0 {
                        self.thread_list.remeasure_items(0..1);
                    }
                }
            }
            // What a search found, unless it's been changed since.
            NetEvent::Server(ServerMsg::SearchResults {
                query,
                before,
                messages,
                more,
                request: _,
            }) => {
                if query == self.search.query {
                    match before {
                        None => {
                            self.search.results = messages;
                            self.search.chosen = 0;
                            // A person or channel chosen meanwhile stays
                            // chosen, and in view.
                            if self.chosen_shortcut().is_none() {
                                self.search_scroll.scroll_to_item(0);
                            }
                        }
                        Some(before)
                            if self.search.results.last().map(|found| found.id) == Some(before) =>
                        {
                            self.search.results.extend(messages);
                        }
                        Some(_) => {}
                    }
                    self.search.more = more;
                    self.search.loading = false;
                }
            }
            NetEvent::Server(ServerMsg::PageData {
                page_id,
                key,
                value,
                updated_by,
                updated_at_ms,
                ..
            }) => {
                self.page_data_changed(&page_id, key, value, updated_by, updated_at_ms);
            }
            NetEvent::Server(ServerMsg::ChannelGone { channel_id }) => {
                self.channels.retain(|channel| channel.id != channel_id);
                self.let_go_of_channels(window, cx);
            }
            NetEvent::Server(ServerMsg::Channel(channel)) => {
                let open = self.selected.as_ref() == Some(&channel.id);
                let page_changed = self
                    .page_shown
                    .as_ref()
                    .is_some_and(|shown| shown.channel_id == channel.id)
                    .then(|| channel.clone());
                // Someone joined or left its share: its details ask again.
                let shared_changed = open
                    && self
                        .selected_channel()
                        .is_some_and(|known| known.shared_with != channel.shared_with);
                self.upsert(channel);
                if shared_changed {
                    self.sharing_changed(cx);
                }
                if let Some(channel) = page_changed {
                    self.page_channel_changed(&channel, window, cx);
                }
                self.let_go_of_channels(window, cx);
                // Renamed while open: its box says so.
                if open && let Some(channel) = self.selected_channel() {
                    let placeholder = self.box_placeholder(channel);
                    self.composer
                        .update(cx, |input, cx| input.set_placeholder(placeholder, cx));
                }
            }
            NetEvent::Server(ServerMsg::Pinned {
                channel_id,
                message_id,
                pinned_by,
            }) => {
                let showing = self.selected.as_deref() == Some(channel_id.as_str());
                if let Some(message) = self
                    .messages
                    .get_mut(&channel_id)
                    .and_then(|messages| messages.iter_mut().find(|m| m.id == message_id))
                {
                    message.pinned_by = pinned_by.clone();
                }
                self.change_in_thread(message_id, |shown| shown.pinned_by = pinned_by.clone());
                if showing {
                    self.remeasure_message(message_id);
                }
                // The pins showing change with it.
                if self.pane == Pane::Pins && showing {
                    self.load_pins();
                }
            }
            NetEvent::Server(ServerMsg::Pins {
                channel_id,
                messages,
            }) => {
                if self.selected.as_deref() == Some(channel_id.as_str()) {
                    self.pins = Some((channel_id, messages));
                }
            }
            NetEvent::Server(ServerMsg::Saved {
                channel_id: _,
                message_id,
                saved,
            }) => {
                if saved {
                    self.saved.insert(message_id);
                    if self.pane == Pane::Saved {
                        self.load_saved();
                    }
                } else {
                    self.saved.remove(&message_id);
                    if let Some(list) = &mut self.saved_list {
                        list.retain(|message| message.id != message_id);
                    }
                }
                // Its "Saved for later" line comes or goes, wherever it's
                // showing.
                self.remeasure_message(message_id);
            }
            NetEvent::Server(ServerMsg::SavedMessages { messages }) => {
                // The list is what's saved now, where you can still see it:
                // not what was saved in a channel you've since been taken out
                // of. A save after it comes in its own frame, after this.
                let saved: HashSet<i64> = messages.iter().map(|message| message.id).collect();
                for changed in self.saved.symmetric_difference(&saved) {
                    self.remeasure_message(*changed);
                }
                self.saved = saved;
                self.saved_list = Some(messages);
            }
            NetEvent::Server(ServerMsg::Ai { features }) => {
                self.set_ai(features, cx);
                if self.pane == Pane::Integrations {
                    self.load_integrations(cx);
                }
            }
            NetEvent::Server(ServerMsg::WebTools { tools }) => {
                self.set_web_flag(tools, cx);
                // What's left to spend is asked by whoever changed it.
                if self.pane == Pane::Integrations {
                    self.load_web_settings(cx);
                }
            }
            NetEvent::Server(ServerMsg::Closed { channel_id, closed }) => {
                if closed {
                    self.closed.insert(channel_id);
                } else {
                    self.closed.remove(&channel_id);
                }
                cx.notify();
            }
            NetEvent::Server(ServerMsg::Labels { labels, request }) => {
                self.labels_heard = labels;
                // Answered: that change and those before it are in.
                if let Some(at) = request.and_then(|request| {
                    self.label_changes
                        .iter()
                        .position(|(sent, _)| *sent == request)
                }) {
                    self.label_changes.drain(..=at);
                }
                self.show_labels();
                cx.notify();
            }
            NetEvent::Server(ServerMsg::Muted { channel_id, muted }) => {
                if muted {
                    self.muted.insert(channel_id);
                } else {
                    self.muted.remove(&channel_id);
                }
                self.update_badge();
            }
            NetEvent::Server(ServerMsg::Paused { until_ms }) => {
                self.paused_until = until_ms;
                self.watch_pause(cx);
            }
            NetEvent::Server(ServerMsg::Joined { channel_id, joined }) => {
                if joined {
                    self.left.remove(&channel_id);
                } else {
                    // Left elsewhere while open here: off to #general, as
                    // leaving here does.
                    let open = self.selected.as_ref() == Some(&channel_id);
                    self.left.insert(channel_id);
                    self.let_go_of_channels(window, cx);
                    if open {
                        self.open_general(window, cx);
                    }
                }
            }
            NetEvent::Server(ServerMsg::Person(person)) => self.know(person, window, cx),
            NetEvent::Server(ServerMsg::Vault { secrets }) => {
                // Agents whose secrets changed start again with what's in
                // it now.
                let vault = self.agents_vault(&secrets);
                self.vault = Some(secrets);
                self.agent_host
                    .update(cx, |host, _| host.vault_changed(vault));
                // The token may have changed: the server reads them again.
                if matches!(self.pane, Pane::Sites | Pane::Integrations) {
                    self.load_sites(false, cx);
                }
            }
        }
        cx.notify();
    }

    fn upsert(&mut self, channel: Channel) {
        match self
            .channels
            .iter_mut()
            .find(|known| known.id == channel.id)
        {
            Some(known) => *known = channel,
            None => self.channels.push(channel),
        }
    }

    /// Forgets private channels you're no longer in, and what's unread
    /// where you've left or nobody can say anything. If the open channel is
    /// one you're out of, #general opens instead.
    fn let_go_of_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(me) = self.me.clone() else {
            return;
        };
        self.channels.retain(|channel| channel.visible_to(&me));
        // What was saved there isn't yours to see now.
        if let Some(list) = &mut self.saved_list {
            let channels = &self.channels;
            list.retain(|message| channels.iter().any(|c| c.id == message.channel_id));
        }
        let quiet: Vec<String> = self
            .unread
            .keys()
            .filter(|id| self.hushed(id) || self.channel(id).is_none())
            .cloned()
            .collect();
        for id in quiet {
            self.unread.remove(&id);
        }
        self.update_badge();
        // Their notifications go too.
        notify::tidy(
            &me,
            &self.workspace_id,
            self.unread.keys().cloned().collect(),
        );
        let gone = self
            .selected
            .as_ref()
            .is_some_and(|id| self.channel(id).is_none());
        if gone {
            self.open_general(window, cx);
        }
    }

    fn open_general(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(general) = self.general_id() {
            self.go_to(general, window, cx);
        }
    }

    /// Mutes a channel or direct message, or unmutes it: here at once, and
    /// on your other devices once the server hears.
    fn set_muted(&mut self, channel_id: String, muted: bool, cx: &mut Context<Self>) {
        if muted {
            self.muted.insert(channel_id.clone());
        } else {
            self.muted.remove(&channel_id);
        }
        let _ = self
            .outgoing
            .try_send(ClientMsg::Mute { channel_id, muted });
        self.update_badge();
        cx.notify();
    }

    /// Closes a conversation, out of the sidebar, or opens it again: here
    /// at once, and on your other devices once the server hears. Closing
    /// the one on screen goes to #general, or the first not closed.
    fn set_closed(
        &mut self,
        channel_id: String,
        closed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if closed {
            self.closed.insert(channel_id.clone());
        } else {
            self.closed.remove(&channel_id);
        }
        self.sidebar_menu = None;
        let on_screen =
            self.pane == Pane::Messages && self.selected.as_deref() == Some(channel_id.as_str());
        let _ = self.outgoing.try_send(ClientMsg::Close {
            channel_id: channel_id.clone(),
            closed,
        });
        if closed
            && on_screen
            && let Some(next) = self.landing()
        {
            self.go_to(next, window, cx);
        }
        cx.notify();
    }

    /// Where to go when the open conversation goes: #general, unless it's
    /// closed, or else the first channel in the sidebar.
    fn landing(&self) -> Option<String> {
        let shown = |channel: &&Channel| {
            !channel.archived
                && !self.left.contains(&channel.id)
                && !self.closed.contains(&channel.id)
        };
        let mut rooms: Vec<&Channel> = self
            .channels
            .iter()
            .filter(|channel| channel.kind != ChannelKind::Direct)
            .filter(shown)
            .collect();
        rooms.sort_by(|a, b| a.name.cmp(&b.name));
        rooms
            .iter()
            .find(|channel| channel.is_general())
            .or(rooms.first())
            .or(self.channels.iter().find(|channel| shown(channel)).as_ref())
            .map(|channel| channel.id.clone())
    }

    /// Opens again a conversation you'd closed, now you've opened it.
    fn reopen(&mut self, channel_id: &str) {
        if self.closed.remove(channel_id) {
            let _ = self.outgoing.try_send(ClientMsg::Close {
                channel_id: channel_id.to_string(),
                closed: false,
            });
        }
    }

    /// The label `channel_id` is under, if any.
    fn label_of(&self, channel_id: &str) -> Option<&Label> {
        self.labels
            .iter()
            .find(|label| label.channel_ids.iter().any(|id| id == channel_id))
    }

    /// Your labels as the server last said, with the changes made here it
    /// hasn't answered yet.
    fn show_labels(&mut self) {
        self.labels = self
            .label_changes
            .iter()
            .fold(self.labels_heard.clone(), |labels, (_, change)| {
                change_labels(labels, change)
            });
    }

    /// Makes a change to your labels: here at once, and on the server and
    /// your other devices once it's heard.
    fn change_label(&mut self, change: LabelChange, cx: &mut Context<Self>) {
        self.sends += 1;
        let request = format!(
            "label-{:x}-{:x}",
            Timestamp::now().as_nanosecond(),
            self.sends
        );
        let _ = self.outgoing.try_send(ClientMsg::ChangeLabels {
            change: change.clone(),
            request: Some(request.clone()),
        });
        self.label_changes.push((request, change));
        self.show_labels();
        self.sidebar_menu = None;
        cx.notify();
    }

    /// Puts `channel_id` under `label_id`, or under none.
    fn move_to_label(&mut self, channel_id: &str, label_id: Option<&str>, cx: &mut Context<Self>) {
        self.change_label(
            LabelChange::Move {
                channel_id: channel_id.to_string(),
                label_id: label_id.map(str::to_string),
            },
            cx,
        );
    }

    /// Takes a label away, its channels back where they were.
    fn delete_label(&mut self, label_id: &str, cx: &mut Context<Self>) {
        self.change_label(
            LabelChange::Delete {
                label_id: label_id.to_string(),
            },
            cx,
        );
    }

    /// Folds a label's channels away, or shows them again.
    fn toggle_label(&mut self, label_id: &str, cx: &mut Context<Self>) {
        let Some(collapsed) = self
            .labels
            .iter()
            .find(|label| label.id == label_id)
            .map(|label| !label.collapsed)
        else {
            return;
        };
        self.change_label(
            LabelChange::Fold {
                label_id: label_id.to_string(),
                collapsed,
            },
            cx,
        );
    }

    fn open_sidebar_menu(&mut self, target: MenuFor, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.pause_menu = false;
        self.sidebar_menu = Some(SidebarMenu {
            target,
            at,
            naming: None,
            problem: None,
        });
        cx.notify();
    }

    /// Turns the open menu into a box to name a label in: a new one, or
    /// the one it's for.
    fn start_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.sidebar_menu.as_mut() else {
            return;
        };
        let name = match &menu.target {
            MenuFor::Label(id) => self
                .labels
                .iter()
                .find(|label| label.id == *id)
                .map(|label| label.name.clone())
                .unwrap_or_default(),
            MenuFor::Channel(_) => String::new(),
        };
        menu.naming = Some(name.clone());
        menu.problem = None;
        self.label_input.update(cx, |input, cx| {
            input.set_text(name, window, cx);
            input.select_all_text(window, cx);
        });
        window.focus(&self.label_input.focus_handle(cx), cx);
        cx.notify();
    }

    /// Saves the name typed in the menu: a new label, with the channel the
    /// menu is for under it, or a label renamed.
    fn name_label(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self
            .sidebar_menu
            .as_ref()
            .filter(|menu| menu.naming.is_some())
        else {
            return;
        };
        let name = self.label_input.read(cx).text().to_string();
        let change = match menu.target.clone() {
            MenuFor::Label(label_id) => LabelChange::Rename { label_id, name },
            MenuFor::Channel(channel_id) => LabelChange::Create {
                label_id: format!("l{:x}", Timestamp::now().as_nanosecond()),
                name,
                channel_id: Some(channel_id),
            },
        };
        // Checked as the server will, to say what's wrong here.
        match tidy_labels(change_labels(self.labels.clone(), &change)) {
            Ok(_) => {
                window.focus(&self.composer.focus_handle(cx), cx);
                self.change_label(change, cx);
            }
            Err(problem) => {
                if let Some(menu) = self.sidebar_menu.as_mut() {
                    menu.problem = Some(problem);
                }
                cx.notify();
            }
        }
    }

    /// Pauses notifications until then, or resumes them with `None`.
    fn pause_until(&mut self, until: Option<i64>, cx: &mut Context<Self>) {
        self.paused_until = until;
        self.pause_menu = false;
        let _ = self.outgoing.try_send(ClientMsg::Pause { until_ms: until });
        self.watch_pause(cx);
        cx.notify();
    }

    fn paused(&self) -> bool {
        self.paused_until.is_some_and(|until| until > now_ms())
    }

    /// Redraws once the pause is over, so the sidebar stops saying so.
    fn watch_pause(&mut self, cx: &mut Context<Self>) {
        let Some(until) = self.paused_until.filter(|until| *until > now_ms()) else {
            return;
        };
        let wait = std::time::Duration::from_millis((until - now_ms()).max(0) as u64 + 500);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    /// Draws again once the soonest status that's showing is over, with
    /// one timer for them all.
    fn watch_status(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        let soonest = self
            .profiles
            .values()
            .filter_map(|profile| profile.status.as_ref()?.until_ms)
            .filter(|until| *until > now)
            .min();
        let Some(until) = soonest else {
            self.status_timer = None;
            self.status_wake = None;
            return;
        };
        if self.status_wake == Some(until) {
            return;
        }
        self.status_wake = Some(until);
        let wait = std::time::Duration::from_millis((until - now).max(0) as u64 + 500);
        self.status_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |chat, cx| {
                chat.status_wake = None;
                chat.watch_status(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// What someone says they're up to now, if anything.
    fn status_of(&self, user_id: &str) -> Option<&Status> {
        let now = now_ms();
        self.profiles
            .get(user_id)?
            .status
            .as_ref()
            .filter(|status| status.current(now))
    }

    /// Someone's status emoji, beside their name, saying the rest when
    /// pointed at.
    fn status_badge(&self, user_id: &str, id: impl Into<ElementId>) -> Option<Stateful<Div>> {
        let status = self.status_of(user_id)?;
        let tip = status_line(status);
        Some(
            div()
                .id(id)
                .flex_none()
                .child(status.emoji.clone())
                .tooltip(move |_, cx| Tip::view(tip.clone().into(), cx)),
        )
    }

    /// "Paused until 4:30 PM", or "until tomorrow 9:00 AM", while your
    /// notifications are.
    fn pause_note(&self) -> Option<String> {
        let until = self.paused_until.filter(|_| self.paused())?;
        let until = try_local(until)?;
        let today = ZonedDateTime::now().date();
        let when = if until.date() == today {
            until.strftime("%-I:%M %p").to_string()
        } else if Some(until.date()) == today.tomorrow().ok() {
            until.strftime("tomorrow %-I:%M %p").to_string()
        } else {
            until.strftime("%a %-I:%M %p").to_string()
        };
        Some(format!("Paused until {when}"))
    }

    // --- Pins ---

    /// Pins a message to the open channel, for everyone, or unpins it.
    fn set_pinned(&mut self, message_id: i64, pinned: bool, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        let _ = self.outgoing.try_send(ClientMsg::Pin {
            channel_id,
            message_id,
            pinned,
        });
        cx.notify();
    }

    /// Saves a message for later, or stops saving it.
    fn set_saved(
        &mut self,
        channel_id: String,
        message_id: i64,
        saved: bool,
        cx: &mut Context<Self>,
    ) {
        let _ = self.outgoing.try_send(ClientMsg::Save {
            channel_id,
            message_id,
            saved,
        });
        cx.notify();
    }

    /// Asks for the messages you've saved.
    fn load_saved(&mut self) {
        let _ = self.outgoing.try_send(ClientMsg::LoadSaved);
    }

    /// Asks for the open channel's pinned messages.
    fn load_pins(&mut self) {
        if let Some(channel_id) = self.selected.clone() {
            let _ = self.outgoing.try_send(ClientMsg::LoadPins { channel_id });
        }
    }

    /// Opens a pinned message where it was said, lit up: a reply in its
    /// thread, beside what it replies to.
    fn open_pin(&mut self, message: &Message, window: &mut Window, cx: &mut Context<Self>) {
        let (channel_id, id) = (message.channel_id.clone(), message.id);
        // Its channel gone since: nothing to open, and no thread to open
        // over whichever channel is open instead.
        if self.channel(&channel_id).is_none() {
            return;
        }
        self.show(Pane::Messages, window, cx);
        match message.parent_id {
            Some(parent_id) => {
                self.jump_to(channel_id, parent_id, window, cx);
                self.open_thread_panel(parent_id, Some(id), window, cx);
            }
            None => self.jump_to(channel_id, id, window, cx),
        }
    }

    /// What a channel's message box says while empty.
    fn box_placeholder(&self, channel: &Channel) -> String {
        match channel.kind {
            ChannelKind::Direct => format!("Message {}", self.title(channel)),
            _ => format!("Message #{}", channel.name),
        }
    }

    /// Whether a channel stays quiet: you've left it, or it's archived.
    fn hushed(&self, channel_id: &str) -> bool {
        self.left.contains(channel_id) || self.channel(channel_id).is_some_and(|c| c.archived)
    }

    fn general_id(&self) -> Option<String> {
        self.channels
            .iter()
            .find(|channel| channel.is_general())
            .or(self.channels.first())
            .map(|channel| channel.id.clone())
    }

    /// Opens a conversation you chose: from the sidebar, Browse channels,
    /// search, a notification. One you'd closed is back in the sidebar.
    fn select(&mut self, channel_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.reopen(&channel_id);
        self.go_to(channel_id, window, cx);
    }

    /// Opens a conversation, as [`Self::select`], but leaves it closed if
    /// you'd closed it: for where the app goes by itself.
    fn go_to(&mut self, channel_id: String, window: &mut Window, cx: &mut Context<Self>) {
        // At its newest, even if a search result was on its way, and away
        // from the search.
        self.jump = None;
        self.clear_search(window, cx);
        self.show_channel(channel_id, window, cx);
    }

    /// Opens `channel_id` in place of whatever pane was showing, with the
    /// cursor in its box.
    fn show_channel(&mut self, channel_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.pane = Pane::Messages;
        // Even the same channel's, as when its notification is clicked: the
        // box takes the focus, which Esc would need.
        self.people_open = false;
        self.open_channel(channel_id, true, window, cx);
    }

    /// Opens `channel_id`, putting away the open channel's draft and taking
    /// out this one's. `focus` puts the cursor in its box.
    fn open_channel(
        &mut self,
        channel_id: String,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Another channel opens at its messages, not a site or the list of
        // them, as it does on the web; the one open last keeps its tab.
        if self.selected.as_ref() != Some(&channel_id) {
            self.page_shown = None;
            self.sites_shown = None;
        }
        // Opened at a search result, or else at the newest: the messages
        // around an earlier search result go.
        let around = self
            .jump
            .as_ref()
            .filter(|(id, _)| *id == channel_id)
            .map(|(_, at)| *at);
        if around.is_none() {
            self.jump = None;
            if self.short_of_newest(&channel_id) {
                self.messages.remove(&channel_id);
                self.history.remove(&channel_id);
            }
        }
        if self.selected.as_ref() != Some(&channel_id) {
            self.sharing_moved(&channel_id, cx);
            self.close_thread_quietly(window, cx);
            self.close_picker_quietly(cx);
            self.editing = None;
            // Nothing plays that can't be seen.
            self.stop_sound();
            self.people_open = false;
            self.fresh_after = match self.unread.get(&channel_id) {
                Some(unseen) => Some(unseen.after),
                // Everything here is read: everything loaded, even if that's
                // nothing yet, or else all that loads.
                None => self
                    .messages
                    .get(&channel_id)
                    .map(|messages| messages.last().map_or(0, |message| message.id)),
            };
            self.profile_card = None;
        }
        if let Some(previous) = self.selected.take() {
            let draft = self.composer.read(cx).text().to_string();
            if draft.is_empty() {
                self.drafts.remove(&previous);
            } else {
                self.drafts.insert(previous, draft);
            }
        }
        let draft = self.drafts.remove(&channel_id).unwrap_or_default();
        let placeholder = self
            .channel(&channel_id)
            .map(|channel| self.box_placeholder(channel))
            .unwrap_or_default();
        self.composer.update(cx, |input, cx| {
            input.set_text(draft, window, cx);
            input.set_placeholder(placeholder, cx);
        });

        match self.messages.get(&channel_id) {
            Some(messages) => {
                self.list.reset(messages.len());
                // Already loaded: nothing to wait for.
                self.jump = None;
            }
            None => {
                self.list.reset(0);
                let _ = self.outgoing.try_send(ClientMsg::LoadHistory {
                    channel_id: channel_id.clone(),
                    before: None,
                    after: None,
                    around,
                    request: None,
                });
            }
        }
        self.problem = self.composer_notes.remove(&channel_id);
        self.selected = Some(channel_id);
        self.text_selection = None;
        self.drag_pointer = None;
        self.mark_read();
        if focus {
            window.focus(&self.composer.focus_handle(cx), cx);
        }
        cx.notify();
    }

    // --- Reading and notifications ---

    /// Whether you can see `channel_id`'s newest messages: it's open, in the
    /// window in front.
    fn looking_at(&self, channel_id: &str) -> bool {
        self.window_active
            && self.pane == Pane::Messages
            && self.selected.as_deref() == Some(channel_id)
            // Not when it's open at a search result, short of the newest,
            // or on its way there.
            && !self.short_of_newest(channel_id)
            && !self.jump.as_ref().is_some_and(|(id, _)| id == channel_id)
            // Not with one of its sites, or the list of them, in their
            // place.
            && !self.messages_covered(channel_id)
            // Nor with a thread in its place, in a narrow window.
            && (self.side_by_side || self.thread.is_none())
    }

    /// Marks the open channel read up to its newest message, if you're
    /// looking at it, and takes away its notifications.
    fn mark_read(&mut self) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        // A narrow window showing a thread has no channel cursor to advance.
        if self.window_active
            && self.pane == Pane::Messages
            && let Some(t) = self.thread.as_mut()
            && t.channel_id == channel_id
            && t.loaded
            && let Some(reply) = t.replies.last()
            && reply.id > t.last_seen
            && self
                .reply_reads
                .try_send((channel_id.clone(), reply.id))
                .is_ok()
        {
            t.last_seen = reply.id;
        }
        if !self.looking_at(&channel_id) {
            return;
        }
        let loaded = self
            .messages
            .get(&channel_id)
            .and_then(|messages| messages.last())
            .map(|message| message.id);
        let unseen = self.unread.remove(&channel_id).map(|unseen| unseen.newest);
        // Replies come into neither, but reading the channel covers them.
        let heard = self.newest_heard.get(&channel_id).copied();
        let Some(newest) = loaded.max(unseen).max(heard) else {
            return;
        };
        // Only something unread can have notifications to take away.
        if unseen.is_some() {
            self.update_badge();
            if let Some(thread) = self.thread(&channel_id) {
                notify::forget(&thread, newest);
            }
        }
        if self
            .read_sent
            .get(&channel_id)
            .is_some_and(|sent| *sent >= newest)
        {
            return;
        }
        self.read_sent.insert(channel_id.clone(), newest);
        let _ = self.outgoing.try_send(ClientMsg::Read {
            channel_id,
            message_id: newest,
        });
    }

    /// Counts a message you haven't seen, and tells you about it if it's a
    /// direct message or mentions you.
    fn note_unread(&mut self, message: &Message) {
        if self.hushed(&message.channel_id) {
            return;
        }
        let mentions_me = self
            .me
            .as_ref()
            .is_some_and(|me| message.mentions.contains(me));
        let unseen = self
            .unread
            .entry(message.channel_id.clone())
            // The first unread: everything before it was read.
            .or_insert_with(|| Unseen {
                after: message.id - 1,
                ..Unseen::default()
            });
        if message.id <= unseen.newest {
            return;
        }
        unseen.messages = (unseen.messages + 1).min(MAX_UNREAD_COUNTED);
        if mentions_me {
            unseen.mentions = (unseen.mentions + 1).min(MAX_UNREAD_COUNTED);
        }
        unseen.newest = message.id;
        self.update_badge();
        // Counted, but quiet; and an agent's answer is told of when it's
        // written, not as it starts.
        if self.muted.contains(&message.channel_id)
            || self.paused()
            || message
                .work
                .as_ref()
                .is_some_and(|work| work.state == WorkState::Working)
        {
            return;
        }

        let Some(channel) = self.channel(&message.channel_id) else {
            return;
        };
        let author = self.author_of(message);
        let title = match (channel.kind, message.parent_id.is_some()) {
            // Replies reaching here are for you: in your thread, or
            // mentioning you.
            (ChannelKind::Direct, true) if Self::is_group(channel) => {
                format!("{author} replied in {}", self.plain_title(channel))
            }
            (ChannelKind::Direct, true) => format!("{author} replied"),
            (_, true) => format!("{author} replied in #{}", channel.name),
            (ChannelKind::Direct, false) if Self::is_group(channel) => {
                format!("{author} in {}", self.plain_title(channel))
            }
            (ChannelKind::Direct, false) => author,
            _ if mentions_me => format!("{author} in #{}", channel.name),
            _ => return,
        };
        let Some(thread) = self.thread(&message.channel_id) else {
            return;
        };
        notify::show(Notice {
            to: &thread,
            message_id: message.id,
            title,
            body: notice_text(message),
        });
    }

    /// Puts what you haven't read on the Dock icon: every direct message,
    /// and in channels the messages that mention you.
    fn update_badge(&self) {
        let count = self
            .unread
            .iter()
            .map(
                |(id, unseen)| match self.channel(id).map(|channel| channel.kind) {
                    // Muted, only mentions count.
                    _ if self.muted.contains(id) => unseen.mentions,
                    Some(ChannelKind::Direct) => unseen.messages,
                    Some(_) => unseen.mentions,
                    None => 0,
                },
            )
            .sum();
        self.badge.set(count);
    }

    /// A channel as its notifications know it.
    fn thread(&self, channel_id: &str) -> Option<Thread> {
        Some(Thread {
            user_id: self.me.clone()?,
            workspace_id: self.workspace_id.clone(),
            channel_id: channel_id.to_string(),
        })
    }

    /// Opens the conversation a clicked notification was about, if it's in
    /// this window. Says whether it was.
    pub fn open_thread(
        &mut self,
        thread: &Thread,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let here = self.me.as_deref() == Some(thread.user_id.as_str())
            && self.workspace_id == thread.workspace_id
            && self.channel(&thread.channel_id).is_some();
        if here {
            self.close_preview(window, cx);
            self.select(thread.channel_id.clone(), window, cx);
        }
        here
    }

    fn send(
        &mut self,
        _: &Entity<TextInput>,
        _: &Submitted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.submit(window, cx);
    }

    /// Sends what is in the box, with its images.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Talking into the box, however it started: Return sends that.
        if self.listening_into(Writing::Message) {
            self.send_voice_message(window, cx);
            return;
        }
        // Keep the draft while offline rather than dropping it on the floor.
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        let attachments = self
            .attachments
            .get(&channel_id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let no_text = self.composer.read(cx).text().trim().is_empty();
        if !self.connected || (no_text && attachments.is_empty()) {
            return;
        }
        if attachments.iter().any(|a| a.uploaded.is_none()) {
            self.send_when_uploaded.insert(channel_id);
            cx.notify();
            return;
        }
        let attachments = self.attachments.remove(&channel_id).unwrap_or_default();
        let mut image_ids = Vec::new();
        let mut file_ids = Vec::new();
        for uploaded in attachments.iter().filter_map(|a| a.uploaded.as_ref()) {
            match uploaded {
                Uploaded::Image(image) => image_ids.push(image.id.clone()),
                Uploaded::File(file) => file_ids.push(file.id.clone()),
            }
        }
        self.send_when_uploaded.remove(&channel_id);
        let body = self
            .composer
            .update(cx, |input, cx| input.take_text(window, cx));
        // Sending a message put back in the box, unchanged, reuses its id:
        // if it arrived after all, the server sends back the one it has
        // instead of posting it twice.
        let client_id = self.client_id_for(&channel_id, None, &body);
        // Sent, so typing more is said again straight away.
        self.typing_said.remove(&(channel_id.clone(), None));
        // Sent from among the messages around a search result: back to the
        // newest, which it joins. Asked for first, so they come without it
        // and it follows.
        if self.short_of_newest(&channel_id) && self.selected.as_ref() == Some(&channel_id) {
            self.jump_to_present(cx);
        }
        // Kept until the server sends it back, in case it never arrives.
        self.unconfirmed.push(Unconfirmed {
            client_id: client_id.clone(),
            channel_id: channel_id.clone(),
            body: body.clone(),
            attachments,
            parent_id: None,
        });
        let _ = self.outgoing.try_send(ClientMsg::Send {
            channel_id,
            body,
            image_ids,
            file_ids,
            client_id: Some(client_id),
            parent_id: None,
            agent_id: None,
            work: None,
        });
        cx.notify();
    }

    /// The id to send a message with: a new one, or, for one put back in
    /// its box and sent again unchanged, the one it went with before, so
    /// if it arrived after all the server sends back the one it has
    /// instead of posting it twice.
    fn client_id_for(&mut self, channel_id: &str, parent_id: Option<i64>, body: &str) -> String {
        let resent = self
            .put_back
            .iter()
            .position(|put| {
                put.channel_id == channel_id
                    && put.parent_id == parent_id
                    && !put.body.is_empty()
                    && put.body == body
            })
            .map(|ix| self.put_back.remove(ix).client_id);
        resent.unwrap_or_else(|| {
            self.sends += 1;
            format!("{:x}-{:x}", Timestamp::now().as_nanosecond(), self.sends)
        })
    }

    // --- Typing ---

    /// You typed in the channel's box or the thread's: the others are told,
    /// every few seconds while you go on.
    fn typed(&mut self, writing: Writing, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        let parent_id = match writing {
            Writing::Message => None,
            Writing::Reply => match &self.thread {
                Some(thread) => Some(thread.parent_id),
                None => return,
            },
        };
        if !self.connected || self.writing_box(writing).read(cx).text().trim().is_empty() {
            return;
        }
        let key = (channel_id.clone(), parent_id);
        let now = Instant::now();
        if self
            .typing_said
            .get(&key)
            .is_some_and(|said| now.duration_since(*said) < Duration::from_millis(TYPING_EVERY_MS))
        {
            return;
        }
        self.typing_said.insert(key, now);
        let _ = self.outgoing.try_send(ClientMsg::Typing {
            channel_id,
            parent_id,
        });
    }

    /// Someone else is typing: shown under the box until they send it, or
    /// stop for a while.
    fn someone_typing(
        &mut self,
        channel_id: String,
        parent_id: Option<i64>,
        user_id: String,
        cx: &mut Context<Self>,
    ) {
        let until = Instant::now() + Duration::from_millis(TYPING_FOR_MS);
        self.typing
            .entry((channel_id, parent_id))
            .or_default()
            .insert(user_id, until);
        // Each goes once it runs out, unless they've said so again. One
        // task looks, every half second, while anyone is typing.
        if self.typing_watched {
            return;
        }
        self.typing_watched = true;
        cx.spawn(async move |chat, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                let watching = chat.update(cx, |chat, cx| {
                    let now = Instant::now();
                    let before = chat.typing.values().map(HashMap::len).sum::<usize>();
                    chat.typing.retain(|_, people| {
                        people.retain(|_, until| *until > now);
                        !people.is_empty()
                    });
                    if chat.typing.values().map(HashMap::len).sum::<usize>() != before {
                        cx.notify();
                    }
                    chat.typing_watched = !chat.typing.is_empty();
                    chat.typing_watched
                });
                if !matches!(watching, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Whoever sent `message` has stopped typing where it went.
    fn stopped_typing(&mut self, message: &Message) {
        let key = (message.channel_id.clone(), message.parent_id);
        if let Some(people) = self.typing.get_mut(&key) {
            people.remove(&message.author_id);
            if people.is_empty() {
                self.typing.remove(&key);
            }
        }
    }

    /// "Ana is typing…" for the channel's box or a thread's, if anyone is.
    fn who_is_typing(&self, channel_id: &str, parent_id: Option<i64>) -> Option<String> {
        let now = Instant::now();
        let people = self.typing.get(&(channel_id.to_string(), parent_id))?;
        let mut names: Vec<String> = people
            .iter()
            .filter(|(user_id, until)| {
                **until > now && Some(user_id.as_str()) != self.me.as_deref()
            })
            .map(|(user_id, _)| self.name(user_id))
            .collect();
        names.sort();
        match names.as_slice() {
            [] => None,
            [one] => Some(format!("{one} is typing…")),
            [one, two] => Some(format!("{one} and {two} are typing…")),
            _ => Some("Several people are typing…".to_string()),
        }
    }

    /// Under a box: who else is typing in it, in its bottom margin, so the
    /// box doesn't move when it comes and goes.
    fn typing_line(&self, channel_id: &str, parent_id: Option<i64>) -> Option<impl IntoElement> {
        let typing = self.who_is_typing(channel_id, parent_id)?;
        Some(
            div()
                .absolute()
                .left(px(22.))
                .right(px(16.))
                .bottom(px(1.))
                .truncate()
                .text_size(px(11.5))
                .line_height(px(15.))
                .text_color(rgb(INK_SOFT))
                .child(typing),
        )
    }

    // --- Presence ---

    /// Someone's picture with a green dot when they have the app open, on
    /// a ring of `ground`, the color behind it.
    fn avatar_online(&self, user_id: &str, size: f32, ground: u32) -> AnyElement {
        let online = self.online.contains(user_id);
        let dot = (size * 0.42).max(9.);
        div()
            .relative()
            .flex_none()
            .size(px(size))
            .child(self.avatar(user_id, size))
            .when(online, |avatar| {
                avatar.child(
                    div()
                        .absolute()
                        .right(px(-dot * 0.25))
                        .bottom(px(-dot * 0.25))
                        .size(px(dot))
                        .rounded_full()
                        .border_2()
                        .border_color(rgb(ground))
                        .bg(rgb(ONLINE)),
                )
            })
            .into_any_element()
    }

    // --- Threads ---

    /// Replies put back in their box when the connection dropped, which
    /// the thread's history shows arrived after all: out of the box, so
    /// they aren't sent twice.
    fn settle_reply_put_back(
        &mut self,
        parent_id: i64,
        arrived: &HashSet<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (settled, waiting): (Vec<PutBack>, Vec<PutBack>) = std::mem::take(&mut self.put_back)
            .into_iter()
            .partition(|put| put.parent_id == Some(parent_id));
        self.put_back = waiting;
        if settled.is_empty() {
            return;
        }
        let open = self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.parent_id == parent_id);
        let mut left = false;
        for put in settled {
            if !arrived.contains(&put.client_id) {
                left = true;
                continue;
            }
            let typed = if open {
                self.reply_input.read(cx).text().to_string()
            } else {
                self.reply_drafts
                    .get(&parent_id)
                    .cloned()
                    .unwrap_or_default()
            };
            // Only where it still stands as it was put back.
            if let Some(rest) = without_lines(&typed, &put.body) {
                if open {
                    self.reply_input
                        .update(cx, |input, cx| input.set_text(rest, window, cx));
                } else if rest.is_empty() {
                    self.reply_drafts.remove(&parent_id);
                } else {
                    self.reply_drafts.insert(parent_id, rest);
                }
            }
        }
        if !left {
            self.reply_notes.remove(&parent_id);
            if open {
                self.reply_problem = None;
            }
        }
        cx.notify();
    }

    /// Puts `text` in a channel's box, after what's typed there, with a
    /// note under it saying why.
    fn put_in_channel_box(
        &mut self,
        channel_id: &str,
        text: &str,
        note: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if text.trim().is_empty() {
            return;
        }
        let combine = |typed: &str| match typed.is_empty() {
            true => text.to_string(),
            false => format!("{typed}\n{text}"),
        };
        if self.selected.as_deref() == Some(channel_id) {
            let typed = self.composer.read(cx).text().to_string();
            let combined = combine(&typed);
            self.composer
                .update(cx, |input, cx| input.set_text(combined, window, cx));
            self.problem = Some(note.to_string());
        } else {
            let typed = self.drafts.remove(channel_id).unwrap_or_default();
            self.drafts.insert(channel_id.to_string(), combine(&typed));
            self.composer_notes
                .insert(channel_id.to_string(), note.to_string());
        }
        cx.notify();
    }

    /// Changes a message shown in the open thread, if it is, and measures
    /// it again.
    fn change_in_thread(&mut self, message_id: i64, change: impl FnOnce(&mut Message)) {
        let Some(ix) = self.thread_position(message_id) else {
            return;
        };
        let Some(thread) = &mut self.thread else {
            return;
        };
        let shown = match ix {
            0 => thread.parent.as_mut(),
            ix => thread.replies.get_mut(ix - 1),
        };
        if let Some(shown) = shown {
            change(shown);
            self.thread_list.remeasure_items(ix..ix + 1);
        }
    }

    /// Notes the newest message heard of in a channel, so reading it covers
    /// that too, replies and all.
    fn heard(&mut self, channel_id: &str, message_id: i64) {
        let newest = self.newest_heard.entry(channel_id.to_string()).or_default();
        *newest = (*newest).max(message_id);
    }

    /// A reply someone just sent: into its thread if that's open, and
    /// unread, with a notification, if it's for you and you aren't looking.
    fn reply_arrived(&mut self, message: Message, window: &mut Window) {
        let Some(parent_id) = message.parent_id else {
            return;
        };
        let channel_id = message.channel_id.clone();
        let mine = self.sent_by_me(&message);
        match &message.client_id {
            Some(client_id) => self.confirm(client_id, window),
            None if mine => self.confirm_by_text(&message, window),
            None => {}
        }
        self.heard(&channel_id, message.id);
        let looking = self.looking_at(&channel_id);
        // Your own replies are never unread to you, and sending one doesn't
        // count as reading the channel.
        if !mine && !looking {
            // Only for those it mentions, and those in its thread.
            let for_me = self.me.as_ref().is_some_and(|me| {
                message.mentions.contains(me) || message.thread_people.contains(me)
            });
            if for_me {
                self.note_unread(&message);
            }
        }
        if let Some(thread) = &mut self.thread
            && thread.parent_id == parent_id
            && thread.channel_id == channel_id
            && thread.loaded
            && !thread.replies.iter().any(|reply| reply.id == message.id)
        {
            thread.replies.push(message);
            let end = thread.replies.len();
            // Followed into view if it's yours, or the end was in view.
            let at_end = self.thread_list.is_scrolled_to_end().unwrap_or(true);
            self.thread_list.splice(end..end, 1);
            // To the very end: it isn't measured yet, so revealing it would
            // stop just short.
            if mine || at_end {
                self.thread_list.scroll_to_end();
            }
        }
        if !mine && self.selected.as_ref() == Some(&channel_id) {
            self.mark_read();
        }
    }

    /// Opens the thread of `parent_id`, a message in the open channel,
    /// beside it, with the cursor in its box, and lights up the reply
    /// `light` once it loads.
    /// Opens a thread that was clicked on, away from the search, unless
    /// it's the one already open, as a reply found by searching leaves it.
    fn open_thread_clicked(&mut self, parent_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.thread.as_ref().is_some_and(|thread| {
            thread.parent_id == parent_id && self.selected.as_ref() == Some(&thread.channel_id)
        });
        if !open {
            self.clear_search(window, cx);
        }
        self.open_thread_panel(parent_id, None, window, cx);
    }

    fn open_thread_panel(
        &mut self,
        parent_id: i64,
        light: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        let open = self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.parent_id == parent_id && thread.channel_id == channel_id);
        if open {
            if let Some(light) = light {
                self.light_reply(light, cx);
            }
            window.focus(&self.reply_input.focus_handle(cx), cx);
            return;
        }
        self.close_thread_quietly(window, cx);
        let parent = self
            .messages
            .get(&channel_id)
            .and_then(|messages| messages.iter().find(|message| message.id == parent_id))
            .cloned();
        self.thread_list.reset(usize::from(parent.is_some()));
        // A new thread's height isn't the last one's.
        self.thread_fit.set(None);
        self.thread = Some(OpenThread {
            channel_id: channel_id.clone(),
            parent_id,
            parent,
            replies: Vec::new(),
            last_seen: 0,
            loaded: false,
            light,
        });
        let draft = self.reply_drafts.remove(&parent_id).unwrap_or_default();
        self.reply_input
            .update(cx, |input, cx| input.set_text(draft, window, cx));
        self.reply_problem = self.reply_notes.remove(&parent_id);
        let _ = self.outgoing.try_send(ClientMsg::LoadThread {
            channel_id,
            parent_id,
            request: None,
        });
        window.focus(&self.reply_input.focus_handle(cx), cx);
        cx.notify();
    }

    /// Lights up a reply in the open thread, scrolling to it, or once the
    /// thread loads if it hasn't.
    fn light_reply(&mut self, reply_id: i64, cx: &mut Context<Self>) {
        match self.reply_position(reply_id) {
            Some(ix) => {
                self.thread_list.scroll_to(ListOffset {
                    item_ix: ix.saturating_sub(1),
                    offset_in_item: px(0.),
                });
                self.light_up(reply_id, cx);
            }
            None => {
                if let Some(thread) = &mut self.thread {
                    thread.light = Some(reply_id);
                }
            }
        }
    }

    /// Closes the open thread, keeping what's typed in its box for when
    /// it's opened again.
    fn close_thread_quietly(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        // Talking into its box, that stops, and what was said goes in its
        // draft.
        if self
            .listening
            .as_ref()
            .is_some_and(|(into, _, _)| *into == Writing::Reply)
        {
            self.stop_listening(window, cx);
        }
        let draft = self
            .reply_input
            .update(cx, |input, cx| input.take_text(window, cx));
        if draft.is_empty() {
            self.reply_drafts.remove(&thread.parent_id);
        } else {
            self.reply_drafts.insert(thread.parent_id, draft);
        }
        if self
            .editing
            .is_some_and(|id| thread.replies.iter().any(|reply| reply.id == id))
        {
            self.editing = None;
        }
        if self.suggesting_for == Writing::Reply {
            self.close_suggestions(cx);
        }
        if self.picker.as_ref().is_some_and(|open| {
            matches!(
                open.target,
                PickerTarget::Reply | PickerTarget::Reaction(_, Place::Thread)
            )
        }) {
            self.close_picker_quietly(cx);
        }
        if self
            .text_selection
            .as_ref()
            .is_some_and(|selection| selection.in_thread)
        {
            self.text_selection = None;
        }
        if self
            .hovered_message
            .is_some_and(|(_, place)| place == Place::Thread)
        {
            self.hovered_message = None;
        }
        self.thread_list.reset(0);
        self.reply_problem = None;
        // In a narrow window the channel was out of sight under it, and is
        // being seen again.
        self.mark_read();
        cx.notify();
    }

    fn close_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_thread_quietly(window, cx);
        window.focus(&self.composer.focus_handle(cx), cx);
    }

    /// Sends what's in the reply box to the open thread.
    fn send_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.listening_into(Writing::Reply) {
            self.send_voice_message(window, cx);
            return;
        }
        let Some((channel_id, parent_id)) = self
            .thread
            .as_ref()
            .map(|thread| (thread.channel_id.clone(), thread.parent_id))
        else {
            return;
        };
        // Kept while offline rather than dropped.
        if !self.connected || self.reply_input.read(cx).text().trim().is_empty() {
            return;
        }
        let body = self
            .reply_input
            .update(cx, |input, cx| input.take_text(window, cx));
        let client_id = self.client_id_for(&channel_id, Some(parent_id), &body);
        self.typing_said
            .remove(&(channel_id.clone(), Some(parent_id)));
        self.unconfirmed.push(Unconfirmed {
            client_id: client_id.clone(),
            channel_id: channel_id.clone(),
            body: body.clone(),
            attachments: Vec::new(),
            parent_id: Some(parent_id),
        });
        let _ = self.outgoing.try_send(ClientMsg::Send {
            channel_id,
            body,
            image_ids: Vec::new(),
            file_ids: Vec::new(),
            client_id: Some(client_id),
            parent_id: Some(parent_id),
            agent_id: None,
            work: None,
        });
        self.reply_problem = None;
        cx.notify();
    }

    /// Puts a message that didn't send back in its channel's box, ahead of
    /// anything typed since, with its images.
    fn put_back(
        &mut self,
        sent: Unconfirmed,
        note: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Unconfirmed {
            client_id,
            channel_id,
            body,
            mut attachments,
            parent_id,
        } = sent;
        let combine = |typed: &str| match (body.is_empty(), typed.is_empty()) {
            (_, true) => body.clone(),
            (true, false) => typed.to_string(),
            (false, false) => format!("{body}\n{typed}"),
        };
        // A reply goes back in its thread's box, with the note shown there,
        // now or when it's next opened; or in the channel's box, if what it
        // replied to has gone.
        if let Some(parent_id) = parent_id
            && !self.gone.contains(&parent_id)
        {
            let open = self
                .thread
                .as_ref()
                .is_some_and(|thread| thread.parent_id == parent_id);
            if open {
                let typed = self.reply_input.read(cx).text().to_string();
                let text = combine(&typed);
                self.reply_input
                    .update(cx, |input, cx| input.set_text(text, window, cx));
                self.reply_problem = Some(note.to_string());
            } else {
                let typed = self.reply_drafts.remove(&parent_id).unwrap_or_default();
                self.reply_drafts.insert(parent_id, combine(&typed));
                self.reply_notes.insert(parent_id, note.to_string());
            }
            self.put_back.push(PutBack {
                client_id,
                channel_id,
                parent_id: Some(parent_id),
                body,
                attached_ids: Vec::new(),
            });
            cx.notify();
            return;
        }
        let note = match parent_id {
            Some(_) => "What you replied to was deleted, so your reply is back here.",
            None => note,
        };
        let open = self.selected.as_deref() == Some(channel_id.as_str());
        if open {
            let typed = self.composer.read(cx).text().to_string();
            let text = combine(&typed);
            self.composer
                .update(cx, |input, cx| input.set_text(text, window, cx));
            self.problem = Some(note.to_string());
        } else {
            let typed = self.drafts.remove(&channel_id).unwrap_or_default();
            self.drafts.insert(channel_id.clone(), combine(&typed));
            self.composer_notes
                .insert(channel_id.clone(), note.to_string());
        }
        let attached_ids = attachments
            .iter()
            .filter_map(|attachment| attachment.uploaded.as_ref())
            .map(|uploaded| uploaded.id().to_string())
            .collect();
        let waiting = self.attachments.entry(channel_id.clone()).or_default();
        attachments.append(waiting);
        *waiting = attachments;
        // The box now holds something to look over before it goes.
        self.send_when_uploaded.remove(&channel_id);
        self.put_back.push(PutBack {
            client_id,
            channel_id,
            parent_id: None,
            body,
            attached_ids,
        });
        cx.notify();
    }

    /// A message this app sent arrived: it's no longer unconfirmed.
    fn confirm(&mut self, client_id: &str, window: &mut Window) {
        let Some(ix) = self
            .unconfirmed
            .iter()
            .position(|sent| sent.client_id == client_id)
        else {
            return;
        };
        let sent = self.unconfirmed.remove(ix);
        for attachment in sent.attachments {
            if let Some(thumbnail) = attachment.thumbnail {
                let _ = window.drop_image(thumbnail);
            }
        }
    }

    /// A message of ours arrived from a server that doesn't echo ids: the
    /// oldest unconfirmed one in its channel with its text is it.
    fn confirm_by_text(&mut self, message: &Message, window: &mut Window) {
        let found = self.unconfirmed.iter().find(|sent| {
            sent.channel_id == message.channel_id && sent.body.trim() == message.body.trim()
        });
        if let Some(client_id) = found.map(|sent| sent.client_id.clone()) {
            self.confirm(&client_id, window);
        }
    }

    /// After reconnecting, a channel's history shows whether messages put
    /// back in its box arrived after all. Those that did come out of the box
    /// again, unless it's been changed since.
    fn settle_put_back(&mut self, channel_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(messages) = self.messages.get(channel_id) else {
            return;
        };
        let arrived: HashSet<String> = messages
            .iter()
            .filter_map(|message| message.client_id.clone())
            .collect();
        let (settled, waiting): (Vec<PutBack>, Vec<PutBack>) = std::mem::take(&mut self.put_back)
            .into_iter()
            .partition(|put| put.channel_id == channel_id && put.parent_id.is_none());
        self.put_back = waiting;
        if settled.is_empty() {
            return;
        }
        let open = self.selected.as_deref() == Some(channel_id);
        let mut left = false;
        for put in settled {
            if !arrived.contains(&put.client_id) {
                left = true;
                continue;
            }
            let typed = if open {
                self.composer.read(cx).text().to_string()
            } else {
                self.drafts.get(channel_id).cloned().unwrap_or_default()
            };
            // Only where it still stands as it was put back, whole lines of
            // it; text changed since is left for the person to sort out.
            if let Some(rest) = without_lines(&typed, &put.body) {
                if open {
                    self.composer
                        .update(cx, |input, cx| input.set_text(rest, window, cx));
                } else if rest.is_empty() {
                    self.drafts.remove(channel_id);
                } else {
                    self.drafts.insert(channel_id.to_string(), rest);
                }
            }
            if let Some(attachments) = self.attachments.get_mut(channel_id) {
                let (gone, kept): (Vec<Attachment>, Vec<Attachment>) = std::mem::take(attachments)
                    .into_iter()
                    .partition(|attachment| {
                        attachment.uploaded.as_ref().is_some_and(|uploaded| {
                            put.attached_ids.iter().any(|id| id == uploaded.id())
                        })
                    });
                *attachments = kept;
                for thumbnail in gone
                    .into_iter()
                    .filter_map(|attachment| attachment.thumbnail)
                {
                    let _ = window.drop_image(thumbnail);
                }
                if attachments.is_empty() {
                    self.attachments.remove(channel_id);
                }
            }
        }
        // Everything put back arrived after all: no need to say it didn't.
        if !left {
            if open {
                self.problem = None;
            } else {
                self.composer_notes.remove(channel_id);
            }
        }
        cx.notify();
    }

    // --- Adding images to a message ---

    fn pick_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let sources = paths.into_iter().map(Source::Path).collect();
                this.update_in(cx, |chat, window, cx| chat.attach(sources, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Adds images and other files to the message being written in the
    /// open channel, and starts uploading them right away so sending is
    /// quick. Which each is gets found out as it's read, off the UI thread:
    /// reading a file can take a while, as when it's in iCloud and not
    /// downloaded yet.
    fn attach(&mut self, sources: Vec<Source>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        if self.pane != Pane::Messages || sources.is_empty() {
            return;
        }
        let attached = self.attachments.get(&channel_id).map_or(0, Vec::len);
        let room = (MAX_IMAGES_PER_MESSAGE + MAX_FILES_PER_MESSAGE).saturating_sub(attached);
        self.problem = (sources.len() > room).then(|| {
            format!(
                "A message can have up to {MAX_IMAGES_PER_MESSAGE} images and {MAX_FILES_PER_MESSAGE} files."
            )
        });
        for source in sources.into_iter().take(room) {
            let key = self.next_attachment;
            self.next_attachment += 1;
            let (name, sorted) = match &source {
                Source::Path(path) => (
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    false,
                ),
                Source::Pasted(_) => ("Pasted image".to_string(), true),
            };
            let progress = api::Progress::default();
            self.attachments
                .entry(channel_id.clone())
                .or_default()
                .push(Attachment {
                    key,
                    name,
                    file: false,
                    sorted,
                    thumbnail: None,
                    size: 0,
                    progress: progress.clone(),
                    uploaded: None,
                });
            self.upload(key, channel_id.clone(), source, progress, window, cx);
        }
        self.tick(cx);
        window.focus(&self.composer.focus_handle(cx), cx);
        cx.notify();
    }

    /// Reads what was added, off the UI thread, then uploads it as an image
    /// (converted and shrunk as needed) or as a file, as it is.
    fn upload(
        &mut self,
        key: usize,
        channel_id: String,
        source: Source,
        progress: api::Progress,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let prepared = cx
                .background_executor()
                .spawn(async move { prepare(source) })
                .await;
            // Now it's known which it is, and how big.
            let fits = match &prepared {
                Ok(prepared) => this
                    .update(cx, |chat, cx| chat.sorted(key, prepared, cx))
                    .ok()
                    .flatten(),
                Err(problem) => Some(Err(problem.clone())),
            };
            let prepared = match (fits, prepared) {
                (Some(Ok(())), Ok(prepared)) => prepared,
                // Removed while it was being read.
                (None, _) => return,
                (Some(Err(problem)), _) | (_, Err(problem)) => {
                    this.update_in(cx, |chat, window, cx| {
                        chat.finish_upload(key, Err(problem), window, cx)
                    })
                    .ok();
                    return;
                }
            };
            // A file's picture, such as its first page, is made once it's
            // in the box with its name and size, as Quick Look can take a
            // few seconds.
            let preview = match &prepared {
                Prepared::File(file) => {
                    let file = file.clone();
                    let preview = cx
                        .background_executor()
                        .spawn(async move {
                            let upload = files::preview_of(&file)?;
                            let small = images::decode(
                                &upload.bytes,
                                upload.content_type,
                                TRAY_IMAGE_PIXELS,
                            )
                            .ok();
                            Some((upload, small))
                        })
                        .await;
                    if let Some((_, small)) = &preview {
                        this.update(cx, |chat, cx| {
                            if let Some(attachment) = chat.attachment_mut(key) {
                                attachment.thumbnail = small.clone();
                                cx.notify();
                            }
                        })
                        .ok();
                    }
                    preview.map(|(upload, _)| upload)
                }
                Prepared::Image { .. } => None,
            };
            let generation = images::cache_generation();
            let result = cx
                .background_executor()
                .spawn(async move {
                    match prepared {
                        Prepared::Image { upload, .. } => {
                            let image = api
                                .upload_image(&workspace, &channel_id, &upload, progress)
                                .map_err(|problem| {
                                    format!("Couldn’t send {}. {problem}", upload.name)
                                })?;
                            // So the message shows at once, without fetching
                            // it back.
                            images::keep(&image.id, &upload.bytes, generation);
                            Ok(Uploaded::Image(image))
                        }
                        Prepared::File(file) => {
                            // Its picture goes first, as an image, so the
                            // file can name it, and stops if the file is
                            // taken out of the box. Without one, it still
                            // goes.
                            let preview_id = preview.and_then(|upload| {
                                let image = api
                                    .upload_image(
                                        &workspace,
                                        &channel_id,
                                        &upload,
                                        progress.alongside(),
                                    )
                                    .ok()?;
                                images::keep(&image.id, &upload.bytes, generation);
                                Some(image.id)
                            });
                            if progress.is_cancelled() {
                                return Err("cancelled".to_string());
                            }
                            let upload = api::FileUpload {
                                path: &file.path,
                                name: &file.name,
                                content_type: files::content_type(&file.name),
                                preview_id: preview_id.as_deref(),
                            };
                            api.upload_file(&workspace, &channel_id, upload, progress)
                                .map(Uploaded::File)
                                .map_err(|problem| {
                                    format!("Couldn’t send {}. {problem}", file.name)
                                })
                        }
                    }
                })
                .await;
            this.update_in(cx, |chat, window, cx| {
                chat.finish_upload(key, result, window, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Notes what an added image or file turned out to be once read, if
    /// it's still there. Refuses it if the message has as many of that
    /// kind as it can.
    fn sorted(
        &mut self,
        key: usize,
        prepared: &Prepared,
        cx: &mut Context<Self>,
    ) -> Option<Result<(), String>> {
        let (channel_id, _) = self.find_attachment(key)?;
        let attachment = self.attachment_mut(key)?;
        match prepared {
            Prepared::Image { upload, thumbnail } => {
                attachment.name = upload.name.clone();
                attachment.size = upload.bytes.len() as u64;
                attachment.thumbnail = thumbnail.clone();
            }
            Prepared::File(file) => {
                attachment.file = true;
                attachment.name = file.name.clone();
                attachment.size = file.size;
            }
        }
        attachment.sorted = true;
        let file = attachment.file;
        cx.notify();
        let alike = self.attachments.get(&channel_id).map_or(0, |all| {
            all.iter().filter(|a| a.sorted && a.file == file).count()
        });
        Some(match (file, alike) {
            (true, count) if count > MAX_FILES_PER_MESSAGE => Err(format!(
                "A message can have up to {MAX_FILES_PER_MESSAGE} files."
            )),
            (false, count) if count > MAX_IMAGES_PER_MESSAGE => Err(format!(
                "A message can have up to {MAX_IMAGES_PER_MESSAGE} images."
            )),
            _ => Ok(()),
        })
    }

    fn finish_upload(
        &mut self,
        key: usize,
        result: Result<Uploaded, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Gone if it was removed while uploading.
        let Some((channel_id, index)) = self.find_attachment(key) else {
            return;
        };
        let Some(attachments) = self.attachments.get_mut(&channel_id) else {
            return;
        };
        match result {
            Ok(uploaded) => attachments[index].uploaded = Some(uploaded),
            Err(problem) => {
                if let Some(thumbnail) = attachments.remove(index).thumbnail {
                    let _ = window.drop_image(thumbnail);
                }
                if attachments.is_empty() {
                    self.attachments.remove(&channel_id);
                }
                // Don't send the message without it.
                self.send_when_uploaded.remove(&channel_id);
                if self.selected.as_deref() == Some(channel_id.as_str()) {
                    self.problem = Some(problem);
                } else {
                    self.composer_notes.insert(channel_id.clone(), problem);
                }
            }
        }
        self.send_if_uploaded(&channel_id, window, cx);
        cx.notify();
    }

    fn remove_attachment(&mut self, key: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((channel_id, index)) = self.find_attachment(key) else {
            return;
        };
        if let Some(attachments) = self.attachments.get_mut(&channel_id) {
            let removed = attachments.remove(index);
            // A big file shouldn't go on uploading for nothing.
            removed.progress.cancel();
            if let Some(thumbnail) = removed.thumbnail {
                let _ = window.drop_image(thumbnail);
            }
            if attachments.is_empty() {
                self.attachments.remove(&channel_id);
            }
        }
        self.send_if_uploaded(&channel_id, window, cx);
        cx.notify();
    }

    /// Sends the message waiting in `channel_id` once its images are all up.
    fn send_if_uploaded(&mut self, channel_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let uploaded = self
            .attachments
            .get(channel_id)
            .is_none_or(|attachments| attachments.iter().all(|a| a.uploaded.is_some()));
        // Offline, it keeps waiting, and goes once connected again.
        if !uploaded || !self.connected || !self.send_when_uploaded.remove(channel_id) {
            return;
        }
        // Only if it is still the open channel; otherwise its draft is
        // put away, and Enter will send it later.
        if self.selected.as_deref() == Some(channel_id) && self.pane == Pane::Messages {
            self.submit(window, cx);
        }
    }

    fn find_attachment(&self, key: usize) -> Option<(String, usize)> {
        self.attachments
            .iter()
            .find_map(|(channel_id, attachments)| {
                attachments
                    .iter()
                    .position(|attachment| attachment.key == key)
                    .map(|index| (channel_id.clone(), index))
            })
    }

    fn attachment_mut(&mut self, key: usize) -> Option<&mut Attachment> {
        self.attachments
            .values_mut()
            .flatten()
            .find(|attachment| attachment.key == key)
    }

    /// Repaints ten times a second while anything is uploading, to move the
    /// progress bars.
    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let uploading = this.update(cx, |chat, cx| {
                    chat.ticking = chat
                        .attachments
                        .values()
                        .flatten()
                        .any(|attachment| attachment.uploaded.is_none());
                    cx.notify();
                    chat.ticking
                });
                if !matches!(uploading, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    // --- Showing shared images ---

    /// Starts fetching and decoding an image for the message list, unless
    /// that has already started.
    fn load_image(&mut self, image: &ImageInfo, cx: &mut Context<Self>) {
        self.shown_at.insert(image.id.clone(), self.frame);
        if self.images.contains_key(&image.id) {
            return;
        }
        self.images.insert(image.id.clone(), Loaded::Loading);
        let (api, workspace, image) = (self.api.clone(), self.workspace_id.clone(), image.clone());
        cx.spawn(async move |this, cx| {
            let id = image.id.clone();
            let decoded = cx
                .background_executor()
                .spawn(async move { fetch_decoded(&api, &workspace, &image, LIST_IMAGE_PIXELS) })
                .await;
            this.update(cx, |chat, cx| {
                chat.images
                    .insert(id, decoded.map_or(Loaded::Failed, Loaded::Ready));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Lets go of the decoded images shown longest ago once they take more
    /// than [`DECODED_IMAGE_BUDGET`], here and on the graphics card. Those in
    /// view, or in last frame's, stay.
    fn let_go_of_images(&mut self, window: &mut Window) {
        let size = |image: &RenderImage| -> usize {
            (0..image.frame_count())
                .map(|frame| {
                    let size = image.size(frame);
                    size.width.0.max(0) as usize * size.height.0.max(0) as usize * 4
                })
                .sum()
        };
        let mut ready: Vec<(u64, usize, String)> = self
            .images
            .iter()
            .filter_map(|(id, loaded)| match loaded {
                Loaded::Ready(image) => Some((
                    self.shown_at.get(id).copied().unwrap_or_default(),
                    size(image),
                    id.clone(),
                )),
                _ => None,
            })
            .collect();
        let mut total: usize = ready.iter().map(|(_, bytes, _)| bytes).sum();
        if total <= DECODED_IMAGE_BUDGET {
            return;
        }
        ready.sort_unstable();
        for (shown, bytes, id) in ready {
            if total <= DECODED_IMAGE_BUDGET || shown + 2 >= self.frame {
                break;
            }
            if let Some(Loaded::Ready(image)) = self.images.remove(&id) {
                let _ = window.drop_image(image);
            }
            self.shown_at.remove(&id);
            total -= bytes;
        }
    }

    /// Asks for the page of messages before those loaded in the open
    /// channel, unless there are none or a page is already coming.
    fn load_older(&mut self, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        let Some(oldest) = self
            .messages
            .get(&channel_id)
            .and_then(|messages| messages.first())
            .map(|message| message.id)
        else {
            return;
        };
        let history = self.history.entry(channel_id.clone()).or_default();
        if !history.more || history.loading {
            return;
        }
        history.loading = true;
        let _ = self.outgoing.try_send(ClientMsg::LoadHistory {
            channel_id,
            before: Some(oldest),
            after: None,
            around: None,
            request: None,
        });
        cx.notify();
    }

    /// Loads the page after the newest message loaded, when what's loaded
    /// is around one a search found and stops short of the newest.
    fn load_newer(&mut self, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        let Some(newest) = self
            .messages
            .get(&channel_id)
            .and_then(|messages| messages.last())
            .map(|message| message.id)
        else {
            return;
        };
        let history = self.history.entry(channel_id.clone()).or_default();
        if !history.newer || history.loading_newer {
            return;
        }
        history.loading_newer = true;
        let _ = self.outgoing.try_send(ClientMsg::LoadHistory {
            channel_id,
            before: None,
            after: Some(newest),
            around: None,
            request: None,
        });
        cx.notify();
    }

    /// Whether what's loaded of `channel_id` stops short of its newest
    /// messages, as after opening it at a search result.
    fn short_of_newest(&self, channel_id: &str) -> bool {
        self.history
            .get(channel_id)
            .is_some_and(|history| history.newer)
    }

    /// Loads the open channel's newest messages in place of those around a
    /// search result, as "Jump to recent messages" does.
    fn jump_to_present(&mut self, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        self.messages.remove(&channel_id);
        self.history.remove(&channel_id);
        self.jump = None;
        self.lit = None;
        // Worked out again from the newest, once they come.
        self.fresh_after = None;
        self.editing = None;
        self.text_selection = None;
        self.list.reset(0);
        let _ = self.outgoing.try_send(ClientMsg::LoadHistory {
            channel_id,
            before: None,
            after: None,
            around: None,
            request: None,
        });
        cx.notify();
    }

    // --- Search ---

    fn focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        if !self.server_searches {
            return;
        }
        window.focus(&self.search_input.focus_handle(cx), cx);
        self.search_input
            .update(cx, |input, cx| input.select_all_text(window, cx));
        self.search_focused(window, cx);
    }

    fn search_focused_now(&self, window: &Window, cx: &gpui::App) -> bool {
        self.search_input.focus_handle(cx).is_focused(window)
    }

    /// Something was typed in the search box: shows what it finds, once
    /// typing pauses.
    fn search_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.search_input.read(cx).text().to_string();
        if typed == self.search_typed {
            return;
        }
        self.search_typed = typed;
        self.search_edits += 1;
        self.search.shortcut = None;
        // What went wrong opening something from the last search is over.
        if self.pane == Pane::Search {
            self.problem = None;
        }
        if self.search_typed.trim().is_empty() {
            // Nothing to look for: back to the channel.
            self.search = Search::default();
            if self.pane == Pane::Search {
                self.pane = Pane::Messages;
            }
            cx.notify();
            return;
        }
        if self.pane != Pane::Search {
            self.show(Pane::Search, window, cx);
        }
        let edit = self.search_edits;
        cx.spawn_in(window, async move |chat, cx| {
            cx.background_executor().timer(SEARCH_AFTER).await;
            chat.update(cx, |chat, cx| {
                if chat.search_edits == edit {
                    chat.run_search(None, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Back in the search box with something in it, by ⌘F or a click:
    /// shows what it finds now, which may be more than before. Not on the
    /// window coming to the front with the cursor still in the box.
    fn search_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_typed.trim().is_empty() || self.pane == Pane::Search {
            return;
        }
        if self.pane != Pane::Search {
            self.show(Pane::Search, window, cx);
        }
        self.run_search(None, cx);
    }

    /// Empties the search box, as going to a channel, direct message or
    /// another thread does: it holds a search only while that's showing, or
    /// while you're still where one of its results took you. What was found
    /// goes, as does a search still waiting for typing to pause.
    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_typed.is_empty() && self.search_input.read(cx).text().is_empty() {
            return;
        }
        // Known to be empty first, so emptying the box isn't taken for
        // typing.
        self.search_typed.clear();
        self.search_edits += 1;
        self.search = Search::default();
        if self.pane == Pane::Search {
            self.pane = Pane::Messages;
        }
        self.search_input.update(cx, |input, cx| {
            input.take_text(window, cx);
        });
        cx.notify();
    }

    /// Asks the server for what the search box finds: the newest, or those
    /// older than `before` for more of what's showing, whatever's typed
    /// since.
    fn run_search(&mut self, before: Option<i64>, cx: &mut Context<Self>) {
        let query = match before {
            Some(_) => self.search.query.clone(),
            None => self.search_typed.clone(),
        };
        let parsed = parse_search(&query);
        if parsed.is_empty() {
            self.search = Search {
                query,
                parsed,
                ..Search::default()
            };
            cx.notify();
            return;
        }
        // What was found before stays until the answer comes, rather than
        // flashing empty with each letter typed.
        self.search.query = query.clone();
        self.search.parsed = parsed;
        self.search.loading = true;
        let _ = self.outgoing.try_send(ClientMsg::Search {
            query,
            before,
            request: None,
        });
        cx.notify();
    }

    /// Opens a search result in its channel, lit up.
    fn open_result(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(found) = self.search.results.get(index) else {
            return;
        };
        let (channel_id, message_id) = (found.channel_id.clone(), found.id);
        let parent_id = found.parent_id;
        // Its channel gone since, or left: nothing to open, and no thread
        // to open over whichever channel is open instead.
        if self.channel(&channel_id).is_none() {
            return;
        }
        self.search.chosen = index;
        match parent_id {
            // A reply: its thread, open beside what it replies to.
            Some(parent_id) => {
                self.jump_to(channel_id, parent_id, window, cx);
                self.open_thread_panel(parent_id, Some(message_id), window, cx);
            }
            None => self.jump_to(channel_id, message_id, window, cx),
        }
    }

    /// Opens `channel_id` at `message_id`, loading the messages around it
    /// if they aren't, and lights it up for a moment.
    fn jump_to(
        &mut self,
        channel_id: String,
        message_id: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.channel(&channel_id).is_none() {
            return;
        }
        let loaded = self
            .messages
            .get(&channel_id)
            .and_then(|messages| messages.iter().position(|message| message.id == message_id));
        self.editing = None;
        self.lit = None;
        if loaded.is_none() {
            self.messages.remove(&channel_id);
            self.history.remove(&channel_id);
        }
        // The message is shown, not a site or the list over it.
        if self
            .page_shown
            .as_ref()
            .is_some_and(|shown| shown.channel_id == channel_id)
        {
            self.page_shown = None;
        }
        if self.sites_shown.as_ref() == Some(&channel_id) {
            self.sites_shown = None;
        }
        // Keeps what's loaded around an earlier result, if it has this one.
        self.jump = Some((channel_id.clone(), message_id));
        self.reopen(&channel_id);
        self.show_channel(channel_id, window, cx);
        if let Some(ix) = loaded {
            self.show_lit(ix, message_id, cx);
        }
    }

    /// Scrolls to the message at `ix` with a little of what came before it
    /// showing, and lights it up for a moment.
    fn show_lit(&mut self, ix: usize, message_id: i64, cx: &mut Context<Self>) {
        self.list.scroll_to(ListOffset {
            item_ix: ix.saturating_sub(2),
            offset_in_item: px(0.),
        });
        self.light_up(message_id, cx);
    }

    /// Lights a message up for a moment, wherever it's shown.
    fn light_up(&mut self, message_id: i64, cx: &mut Context<Self>) {
        self.lit = Some(message_id);
        self.lits += 1;
        let lits = self.lits;
        cx.spawn(async move |chat, cx| {
            cx.background_executor().timer(LIT_FOR).await;
            chat.update(cx, |chat, cx| {
                if chat.lits == lits {
                    chat.lit = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    // --- Emoji by name ---

    /// The box being written in, the channel's or the thread's.
    fn writing_box(&self, writing: Writing) -> &Entity<TextInput> {
        match writing {
            Writing::Message => &self.composer,
            Writing::Reply => &self.reply_input,
        }
    }

    /// Something changed in a box messages are written in: `:tada:`
    /// becomes 🎉, and a `:name` or `@name` being typed is suggested for.
    fn box_changed(&mut self, writing: Writing, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.writing_box(writing).clone();
        // Only the box being typed in, which takes the suggestions over.
        if writing != self.suggesting_for {
            if !input.focus_handle(cx).is_focused(window) {
                return;
            }
            self.close_suggestions(cx);
            self.suggesting_for = writing;
            self.dismissed_at = None;
        }
        let (text, cursor) = {
            let input = input.read(cx);
            (input.text().to_string(), input.cursor())
        };
        let Some(cursor) = cursor else {
            return self.close_suggestions(cx);
        };
        if let Some((range, emoji)) = emoji::typed_shortcode(&text, cursor) {
            input.update(cx, |input, cx| {
                input.replace(range, emoji.as_str(), window, cx)
            });
            return self.close_suggestions(cx);
        }
        // A `:name` for an emoji, or else an `@name` for a person.
        let (range, found) = if let Some((range, name)) = emoji::typing_name(&text, cursor) {
            let found: Vec<Suggestion> = emoji::suggestions(name)
                .into_iter()
                .map(Suggestion::Emoji)
                .collect();
            (range, found)
        } else if let Some((range, typed)) = mention::typing_mention(&text, cursor) {
            (range, self.people_named(typed))
        } else {
            self.dismissed_at = None;
            return self.close_suggestions(cx);
        };
        if self.dismissed_at == Some(range.start) {
            return self.close_suggestions(cx);
        }
        if found.is_empty() {
            return self.close_suggestions(cx);
        }
        if range.start != self.suggestion_range.start || found != self.suggestions {
            self.suggestion_index = 0;
        }
        self.suggestions = found;
        self.suggestion_range = range;
        input.update(cx, |input, cx| input.set_suggesting(true, cx));
        cx.notify();
    }

    /// The people who can see the open channel, other than you, whose names
    /// fit what's typed after an `@`.
    fn people_named(&self, typed: &str) -> Vec<Suggestion> {
        let Some(channel) = self.selected_channel() else {
            return Vec::new();
        };
        let people: Vec<(&str, &str)> = self
            .people
            .iter()
            .filter(|(id, _)| Some(id.as_str()) != self.me.as_deref())
            .filter(|(id, _)| channel.visible_to(id) && !self.is_removed(id))
            // Someone from elsewhere only where their organization is.
            .filter(|(id, _)| {
                self.org_of(id)
                    .is_none_or(|org| channel.shared_with.contains(&org))
            })
            .map(|(id, name)| (id.as_str(), name.as_str()))
            .collect();
        // Everyone at once, in a channel, after the people.
        let broadcasts = if channel.kind == ChannelKind::Direct {
            Vec::new()
        } else {
            mention::suggestions(typed, &BROADCASTS)
        };
        let mut found = mention::suggestions(typed, &people);
        found.truncate(mention::MAX_SUGGESTIONS.saturating_sub(broadcasts.len()));
        found
            .into_iter()
            .chain(broadcasts)
            .map(|(user_id, name)| Suggestion::Person {
                user_id: user_id.to_string(),
                name: name.to_string(),
            })
            .collect()
    }

    fn close_suggestions(&mut self, cx: &mut Context<Self>) {
        if self.suggestions.is_empty() {
            return;
        }
        self.suggestions.clear();
        self.writing_box(self.suggesting_for)
            .clone()
            .update(cx, |input, cx| input.set_suggesting(false, cx));
        cx.notify();
    }

    // The search box sends these too, always, to choose among results.

    fn suggestion_up(&mut self, _: &SuggestionUp, window: &mut Window, cx: &mut Context<Self>) {
        if self.dropdown_has_keys(window, cx) {
            return self.dropdown_move(-1, cx);
        }
        if self.search_focused_now(window, cx) {
            return self.choose_result(-1, cx);
        }
        let count = self.suggestions.len().max(1);
        self.suggestion_index = (self.suggestion_index + count - 1) % count;
        cx.notify();
    }

    fn suggestion_down(&mut self, _: &SuggestionDown, window: &mut Window, cx: &mut Context<Self>) {
        if self.dropdown_has_keys(window, cx) {
            return self.dropdown_move(1, cx);
        }
        if self.search_focused_now(window, cx) {
            return self.choose_result(1, cx);
        }
        let count = self.suggestions.len().max(1);
        self.suggestion_index = (self.suggestion_index + 1) % count;
        cx.notify();
    }

    fn suggestion_accept(
        &mut self,
        _: &SuggestionAccept,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dropdown_has_keys(window, cx) {
            return self.dropdown_pick(window, cx);
        }
        if self.search_focused_now(window, cx) {
            // A person or channel chosen above the messages opens.
            if self.pane == Pane::Search
                && self.chosen_shortcut().is_some()
                && let Some(shortcut) = self.search.shortcut.clone()
            {
                self.open_shortcut(shortcut, window, cx);
                return;
            }
            // The chosen result, or the search right away if the results
            // aren't for what's typed yet.
            if self.pane == Pane::Search
                && !self.search.loading
                && self.search.query == self.search_typed
                && !self.search.results.is_empty()
            {
                self.open_result(self.search.chosen, window, cx);
            } else if !self.search_typed.trim().is_empty() {
                self.search_edits += 1;
                if self.pane != Pane::Search {
                    self.show(Pane::Search, window, cx);
                }
                self.run_search(None, cx);
            }
            return;
        }
        self.accept_suggestion(self.suggestion_index, window, cx);
    }

    fn suggestion_dismiss(
        &mut self,
        _: &SuggestionDismiss,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dropdown_has_keys(window, cx) {
            return self.close_dropdown(window, cx);
        }
        if self.search_focused_now(window, cx) {
            // Back to the channel as it was left, even at a result, with
            // the search box emptied.
            if self.pane == Pane::Search {
                self.show(Pane::Messages, window, cx);
                self.mark_read();
            }
            self.clear_search(window, cx);
            window.focus(&self.typing_focus(cx), cx);
            return;
        }
        self.dismissed_at = Some(self.suggestion_range.start);
        self.close_suggestions(cx);
    }

    /// Moves the result chosen with the arrow keys `step` up or down.
    /// People and channels first, then the messages: ↑ from the first
    /// message goes up to them, ↓ from the last of them back down.
    fn choose_result(&mut self, step: isize, cx: &mut Context<Self>) {
        let list = self.search_shortcuts();
        let shortcuts = list.len();
        let results = self.search.results.len();
        if self.pane != Pane::Search || shortcuts + results == 0 {
            return;
        }
        let last = (shortcuts + results) as isize - 1;
        let next = match self.chosen_shortcut() {
            Some(at) => (at as isize + step).clamp(0, last) as usize,
            // No messages to have chosen one of: ↓ goes to the first
            // person or channel, ↑ to the last.
            None if results == 0 => {
                if step > 0 {
                    0
                } else {
                    shortcuts - 1
                }
            }
            None => {
                let at = shortcuts + self.search.chosen.min(results - 1);
                (at as isize + step).clamp(0, last) as usize
            }
        };
        if next < shortcuts {
            self.search.shortcut = Some(list[next].clone());
        } else {
            self.search.shortcut = None;
            self.search.chosen = next - shortcuts;
        }
        let row = self.search_row(next, shortcuts);
        self.search_scroll.scroll_to_item(row);
        cx.notify();
    }

    /// Where the person or channel chosen is among those offered now, if
    /// it still is.
    fn chosen_shortcut(&self) -> Option<usize> {
        let chosen = self.search.shortcut.as_ref()?;
        self.search_shortcuts().iter().position(|s| s == chosen)
    }

    /// Where the `at`th thing a search offers is among the rows of its
    /// list: each kind has a heading over it once there are shortcuts.
    fn search_row(&self, at: usize, shortcuts: usize) -> usize {
        if shortcuts == 0 {
            return at;
        }
        let list = self.search_shortcuts();
        let people = list
            .iter()
            .filter(|s| matches!(s, Shortcut::Person(_)))
            .count();
        let channels = shortcuts - people;
        let people_heading = usize::from(people > 0);
        let channels_heading = usize::from(channels > 0);
        if at < people {
            people_heading + at
        } else if at < shortcuts {
            people_heading + people + channels_heading + (at - people)
        } else {
            people_heading + people + channels_heading + channels + 1 + (at - shortcuts)
        }
    }

    /// People and channels whose names fit what's in the search box, up to
    /// [`MOST_SHORTCUTS`] of each: people as an @mention finds them, those
    /// you could message (not someone else's agent); channels whose name,
    /// or a word of it, starts with what's typed, archived ones aside.
    /// None while it narrows a search with `in:`, `from:` or a phrase.
    fn search_shortcuts(&self) -> Vec<Shortcut> {
        let me = self.me.as_deref();
        let people: Vec<(&str, &str)> = self
            .people
            .iter()
            .filter(|(id, _)| Some(id.as_str()) != me && !self.is_removed(id))
            .filter(|(id, _)| !self.is_agent(id) || self.is_my_agent(id))
            // Nobody from elsewhere: there's no direct message with them.
            .filter(|(id, _)| self.org_of(id).is_none())
            .map(|(id, name)| (id.as_str(), name.as_str()))
            .collect();
        let channels: Vec<&Channel> = self.channels.iter().collect();
        find_shortcuts(&self.search_typed, &people, &channels)
    }

    /// Opens what the search offered: a direct message with someone, made
    /// if it's new, or a channel (one you've left shows how to join it).
    fn open_shortcut(&mut self, shortcut: Shortcut, window: &mut Window, cx: &mut Context<Self>) {
        match shortcut {
            Shortcut::Person(user_id) if self.is_my_agent(&user_id) => {
                self.open_agent(user_id, window, cx)
            }
            Shortcut::Person(user_id) => match self.direct_with(&user_id) {
                Some(channel_id) => {
                    self.show(Pane::Messages, window, cx);
                    self.select(channel_id, window, cx);
                }
                None => self.open_direct(vec![user_id], window, cx),
            },
            Shortcut::Channel(channel_id) => {
                self.show(Pane::Messages, window, cx);
                self.select(channel_id, window, cx);
            }
        }
    }

    /// Your direct message with just `user_id`, if there is one.
    fn direct_with(&self, user_id: &str) -> Option<String> {
        let me = self.me.as_deref()?;
        self.channels
            .iter()
            .find(|channel| {
                channel.kind == ChannelKind::Direct
                    && !Self::is_group(channel)
                    && channel.member_ids.iter().any(|id| id == user_id)
                    && channel
                        .member_ids
                        .iter()
                        .all(|id| id == user_id || id == me)
            })
            .map(|channel| channel.id.clone())
    }

    /// Puts the chosen emoji in place of the `:name` typed so far, or the
    /// chosen person's name after the `@`.
    fn accept_suggestion(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chosen) = self.suggestions.get(index) else {
            return;
        };
        let range = self.suggestion_range.clone();
        let replacement = match chosen {
            Suggestion::Emoji(emoji) => format!("{} ", emoji.as_str()),
            Suggestion::Person { name, .. } => {
                // A name can go on to look like the start of a longer one,
                // as "Ana " does "Ana Lopez": it's chosen, so stay closed.
                self.dismissed_at = Some(range.start);
                format!("@{name} ")
            }
        };
        self.close_suggestions(cx);
        let input = self.writing_box(self.suggesting_for).clone();
        input.update(cx, |input, cx| {
            input.replace(range, &replacement, window, cx)
        });
        window.focus(&input.focus_handle(cx), cx);
    }

    // --- The emoji picker ---

    /// Fetch the current workspace's small PNGs without blocking chat.
    fn refresh_emoji(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading_emoji {
            return;
        }
        self.loading_emoji = true;
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.team_emoji(&workspace).map(|items| {
                        items
                            .into_iter()
                            .take(32)
                            .filter_map(crate::emoji_picker::TeamEmoji::decode)
                            .collect()
                    })
                })
                .await;
            let _ = this.update_in(cx, |chat, window, cx| {
                chat.loading_emoji = false;
                if let Ok(team) = result {
                    for (_, old) in std::mem::replace(&mut chat.team_emoji, team) {
                        let _ = window.drop_image(old);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Opens the emoji picker beside the button drawn as `anchor`, or
    /// closes it if that's what opened it.
    fn toggle_picker(
        &mut self,
        target: PickerTarget,
        anchor: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .picker
            .as_ref()
            .is_some_and(|open| open.target == target)
        {
            return self.close_picker(window, cx);
        }
        let Some((_, bounds)) = self.anchors.borrow().drawn.get(anchor).copied() else {
            return;
        };
        let opener = Rc::new(Cell::new(bounds));
        self.anchors.borrow_mut().followed = Some((anchor.to_string(), opener.clone()));
        let recent = self.recent_emoji.clone();
        // A status's emoji is held to the same rule as a reaction.
        let for_reaction = matches!(target, PickerTarget::Reaction(..) | PickerTarget::Status);
        let view = {
            let opener = opener.clone();
            cx.new(|cx| {
                let picker =
                    EmojiPicker::new(recent, opener, for_reaction, input_colors, window, cx);
                if target == PickerTarget::Status {
                    picker
                } else {
                    picker.with_team(self.team_emoji.clone())
                }
            })
        };
        let events = cx.subscribe_in(&view, window, |chat, _, event, window, cx| match event {
            PickerEvent::Picked(emoji) => chat.picked(emoji.clone(), window, cx),
            PickerEvent::Dismissed => chat.close_picker(window, cx),
        });
        self.picker = Some(OpenPicker {
            view,
            target,
            opener,
            _events: events,
        });
        cx.notify();
    }

    fn picked(&mut self, emoji: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.picker.take() else {
            return;
        };
        self.recent_emoji.retain(|used| used != &emoji);
        self.recent_emoji.insert(0, emoji.clone());
        self.recent_emoji.truncate(16);
        let typing = match open.target {
            PickerTarget::Composer => {
                self.composer
                    .update(cx, |input, cx| input.insert(&emoji, window, cx));
                self.composer.clone()
            }
            PickerTarget::Reply => {
                self.reply_input
                    .update(cx, |input, cx| input.insert(&emoji, window, cx));
                self.reply_input.clone()
            }
            // Picking one you've reacted with takes it back, as its pill does.
            PickerTarget::Reaction(message_id, place) => {
                self.toggle_reaction(message_id, &emoji);
                self.box_in(place == Place::Thread).clone()
            }
            PickerTarget::Status => {
                self.status_emoji = emoji;
                self.status_input.clone()
            }
        };
        window.focus(&typing.focus_handle(cx), cx);
        cx.notify();
    }

    fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.picker.take() {
            if open.target == PickerTarget::Status {
                window.focus(&self.status_input.focus_handle(cx), cx);
                cx.notify();
                return;
            }
            let in_thread = matches!(
                open.target,
                PickerTarget::Reply | PickerTarget::Reaction(_, Place::Thread)
            ) && self.thread.is_some();
            window.focus(&self.box_in(in_thread).focus_handle(cx), cx);
            cx.notify();
        }
    }

    /// Closes the picker without moving the focus, as when its channel goes.
    fn close_picker_quietly(&mut self, cx: &mut Context<Self>) {
        if self.picker.take().is_some() {
            cx.notify();
        }
    }

    // --- Editing and deleting ---

    /// Where a message is in the open channel.
    fn position_of(&self, message_id: i64) -> Option<usize> {
        self.selected
            .as_ref()
            .and_then(|id| self.messages.get(id))?
            .iter()
            .position(|message| message.id == message_id)
    }

    fn sent_by_me(&self, message: &Message) -> bool {
        self.me.as_deref() == Some(message.author_id.as_str())
    }

    /// Opens a message of yours for changing, in place: in the open
    /// channel, or a reply in the open thread. One with replies is changed
    /// in the channel.
    fn start_editing(&mut self, message_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(body) = self
            .find_loaded(message_id)
            .filter(|message| self.sent_by_me(message))
            .map(|message| message.body.clone())
        else {
            return;
        };
        if let Some(other) = self.editing {
            self.remeasure_message(other);
        }
        self.close_picker_quietly(cx);
        self.text_selection = None;
        self.editing = Some(message_id);
        self.edit_input
            .update(cx, |input, cx| input.set_text(body, window, cx));
        window.focus(&self.edit_input.focus_handle(cx), cx);
        self.remeasure_message(message_id);
        match self.reply_position(message_id) {
            Some(ix) => self.thread_list.scroll_to_reveal_item(ix),
            None => {
                if let Some(ix) = self.position_of(message_id) {
                    self.list.scroll_to_reveal_item(ix);
                }
            }
        }
        cx.notify();
    }

    /// Where a message is in the open thread's list: 0 for the one it's
    /// about, then its replies.
    fn thread_position(&self, message_id: i64) -> Option<usize> {
        let thread = self.thread.as_ref()?;
        let ix = if thread.parent_id == message_id {
            0
        } else {
            thread
                .replies
                .iter()
                .position(|reply| reply.id == message_id)?
                + 1
        };
        (ix < self.thread_list.item_count()).then_some(ix)
    }

    /// The same, for a reply only.
    fn reply_position(&self, message_id: i64) -> Option<usize> {
        self.thread_position(message_id).filter(|ix| *ix > 0)
    }

    /// Measures a message again wherever it's shown, as when its size
    /// changes.
    fn remeasure_message(&self, message_id: i64) {
        if let Some(ix) = self.position_of(message_id) {
            self.list.remeasure_items(ix..ix + 1);
        }
        if let Some(ix) = self.thread_position(message_id) {
            self.thread_list.remeasure_items(ix..ix + 1);
        }
    }

    /// Up in the reply box with nothing typed: your latest reply in the
    /// thread.
    fn edit_last_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let latest = self.thread.as_ref().and_then(|thread| {
            thread
                .replies
                .iter()
                .rev()
                .find(|reply| self.sent_by_me(reply))
                .map(|reply| reply.id)
        });
        if let Some(message_id) = latest {
            self.start_editing(message_id, window, cx);
        }
    }

    /// Up in an empty box: your latest message in the open channel.
    fn edit_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let latest = self
            .selected
            .as_ref()
            .and_then(|id| self.messages.get(id))
            .and_then(|messages| {
                messages
                    .iter()
                    .rev()
                    .find(|message| self.sent_by_me(message))
            })
            .map(|message| message.id);
        if let Some(message_id) = latest {
            self.start_editing(message_id, window, cx);
        }
    }

    /// Closes the message being changed, keeping it as it was.
    fn stop_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message_id) = self.editing.take() else {
            return;
        };
        self.remeasure_message(message_id);
        let in_thread = self.reply_position(message_id).is_some();
        window.focus(&self.box_in(in_thread).focus_handle(cx), cx);
        cx.notify();
    }

    fn remeasure_editing(&mut self, cx: &mut Context<Self>) {
        if let Some(message_id) = self.editing {
            self.remeasure_message(message_id);
            cx.notify();
        }
    }

    /// Sends the message being changed as it is now. Emptied, it's meant
    /// to go, so that's asked instead.
    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(message_id), Some(channel_id)) = (self.editing, self.selected.clone()) else {
            return;
        };
        let Some((before, has_attachments)) = self.find_loaded(message_id).map(|message| {
            let attached = !message.images.is_empty() || !message.files.is_empty();
            (message.body.clone(), attached)
        }) else {
            return self.stop_editing(window, cx);
        };
        let body = self.edit_input.read(cx).text().trim().to_string();
        if body == before {
            return self.stop_editing(window, cx);
        }
        if body.is_empty() && !has_attachments {
            self.stop_editing(window, cx);
            return self.confirm_delete(message_id, window, cx);
        }
        if !self.connected {
            self.problem = Some(
                "You’re offline, so it can’t be changed yet. Try again once you’re back.".into(),
            );
            cx.notify();
            return;
        }
        let _ = self.outgoing.try_send(ClientMsg::Edit {
            channel_id,
            message_id,
            body,
        });
        self.stop_editing(window, cx);
    }

    /// Asks whether to delete a message of yours, then deletes it for
    /// everyone.
    fn confirm_delete(&mut self, message_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        let replies = self
            .find_loaded(message_id)
            .and_then(|message| message.replies.as_ref())
            .map_or(0, |replies| replies.count);
        let detail = match replies {
            0 => "It’s deleted for everyone, with its images and files. This can’t be undone."
                .to_string(),
            1 => "It’s deleted for everyone, with its images and files and the reply to it. \
                  This can’t be undone."
                .to_string(),
            count => format!(
                "It’s deleted for everyone, with its images and files and all {count} replies \
                 to it. This can’t be undone."
            ),
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            "Delete this message?",
            Some(&detail),
            &[PromptButton::ok("Delete"), PromptButton::cancel("Cancel")],
            cx,
        );
        let outgoing = self.outgoing.clone();
        cx.spawn(async move |_, _| {
            if matches!(answer.await, Ok(0)) {
                let _ = outgoing.try_send(ClientMsg::Delete {
                    channel_id,
                    message_id,
                });
            }
        })
        .detach();
    }

    /// Takes away a message its author deleted, anything open on it, and
    /// its notification.
    fn remove_message(
        &mut self,
        channel_id: &str,
        message_id: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let showing = self.selected.as_deref() == Some(channel_id);
        // A deleted message is unpinned with it, and no longer saved.
        if let Some((_, pins)) = &mut self.pins {
            pins.retain(|pin| pin.id != message_id);
        }
        self.saved.remove(&message_id);
        if let Some(list) = &mut self.saved_list {
            list.retain(|message| message.id != message_id);
        }
        if showing {
            if self.editing == Some(message_id) {
                self.stop_editing(window, cx);
            }
            if self
                .hovered_message
                .is_some_and(|(hovered, _)| hovered == message_id)
            {
                self.hovered_message = None;
            }
            if self.picker.as_ref().is_some_and(
                |open| matches!(open.target, PickerTarget::Reaction(id, _) if id == message_id),
            ) {
                self.close_picker_quietly(cx);
            }
            if self
                .preview
                .as_ref()
                .is_some_and(|preview| preview.message_id == message_id)
            {
                self.close_preview(window, cx);
            }
            if self
                .file_view
                .as_ref()
                .is_some_and(|view| view.message_id == message_id)
            {
                self.close_file_view(window, cx);
            }
            if self.text_selection.as_ref().is_some_and(|selection| {
                let (start, end) = selection.bounds();
                (start.message_id..=end.message_id).contains(&message_id)
            }) {
                self.text_selection = None;
            }
        }
        if self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.channel_id == channel_id && thread.parent_id == message_id)
        {
            self.close_thread_quietly(window, cx);
            if showing {
                window.focus(&self.composer.focus_handle(cx), cx);
            }
        } else if let Some(ix) = self.reply_position(message_id)
            && let Some(thread) = &mut self.thread
        {
            thread.replies.remove(ix - 1);
            self.thread_list.splice(ix..ix + 1, 0);
            // The one after may now start a group.
            if ix < self.thread_list.item_count() {
                self.thread_list.remeasure_items(ix..ix + 1);
            }
        }
        // A reply being written to it goes in the channel's box instead,
        // rather than nowhere.
        self.gone.insert(message_id);
        self.reply_notes.remove(&message_id);
        if let Some(draft) = self.reply_drafts.remove(&message_id) {
            self.put_in_channel_box(
                channel_id,
                &draft,
                "What you were replying to was deleted, so your reply is here.",
                window,
                cx,
            );
        }
        self.search.results.retain(|found| found.id != message_id);
        self.search.chosen = self
            .search
            .chosen
            .min(self.search.results.len().saturating_sub(1));
        if let Some(stored) = self.messages.get_mut(channel_id)
            && let Some(ix) = stored.iter().position(|message| message.id == message_id)
        {
            stored.remove(ix);
            if showing {
                self.list.splice(ix..ix + 1, 0);
                // The one after may now start a group or a day.
                if ix < stored.len() {
                    self.list.remeasure_items(ix..ix + 1);
                }
            }
        }
        if let Some(thread) = self.thread(channel_id) {
            notify::forget_message(&thread, message_id);
        }
    }

    // --- Reactions ---

    /// Adds `emoji` to a message, or takes it back.
    fn react(&mut self, message_id: i64, emoji: &str, on: bool) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        let _ = self.outgoing.try_send(ClientMsg::React {
            channel_id,
            message_id,
            emoji: emoji.to_string(),
            on,
        });
    }

    /// Adds `emoji` unless it's already mine, then takes it back.
    fn toggle_reaction(&mut self, message_id: i64, emoji: &str) {
        let mine = self.find_loaded(message_id).is_some_and(|message| {
            message
                .reactions
                .iter()
                .any(|reaction| reaction.emoji == emoji && self.is_mine(reaction))
        });
        self.react(message_id, emoji, !mine);
    }

    fn is_mine(&self, reaction: &Reaction) -> bool {
        self.me
            .as_ref()
            .is_some_and(|me| reaction.user_ids.contains(me))
    }

    /// "You, Ana and Cara reacted with 🎉".
    fn reacted_with(&self, reaction: &Reaction) -> String {
        let names: Vec<String> = reaction
            .user_ids
            .iter()
            .map(|id| {
                if self.me.as_ref() == Some(id) {
                    "You".to_string()
                } else {
                    self.people
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| "Someone".to_string())
                }
            })
            .collect();
        format!("{} reacted with {}", and_list(&names), reaction.emoji)
    }

    /// The emoji under a message: one pill each, with how many reacted,
    /// marked when one is yours. Clicking adds yours or takes it back.
    fn render_reactions(
        &self,
        message: &Message,
        place: Place,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if message.reactions.is_empty() {
            return None;
        }
        let id = message.id;
        let pills = message.reactions.iter().map(|reaction| {
            let mine = self.is_mine(reaction);
            let emoji = reaction.emoji.clone();
            let tip: SharedString = self.reacted_with(reaction).into();
            div()
                .id(ElementId::Name(format!("reaction-{id}-{emoji}").into()))
                .h(px(24.))
                .px(px(7.))
                .flex()
                .items_center()
                .gap(px(4.))
                .rounded_full()
                .border_1()
                .border_color(rgb(if mine { BLUE } else { LINE }))
                .bg(rgb(if mine { BLUE_WASH } else { PAPER }))
                .cursor_pointer()
                .hover(move |style| style.border_color(rgb(if mine { BLUE_DEEP } else { FIELD })))
                .tooltip(move |_, cx| Tip::view(tip.clone(), cx))
                .on_click(cx.listener(move |chat, _, _, _| chat.toggle_reaction(id, &emoji)))
                .child(match self.team_emoji.get(&reaction.emoji) {
                    Some(image) => img(ImageSource::Render(image.clone()))
                        .size(px(15.))
                        .into_any_element(),
                    None => div()
                        .text_size(px(14.))
                        .child(reaction.emoji.clone())
                        .into_any_element(),
                })
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(tabular_digits())
                        .text_color(rgb(if mine { BLUE } else { INK_SOFT }))
                        .child(reaction.user_ids.len().to_string()),
                )
        });
        let anchor = format!("reaction-{id}-{place:?}-more");
        let more = div()
            .id(ElementId::Name(anchor.clone().into()))
            .relative()
            .h(px(24.))
            .w(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(rgb(LINE))
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(FIELD)))
            .child(icon("smile", 14.).text_color(rgb(INK_SOFT)))
            .child(remember_bounds(&self.anchors, anchor.clone(), self.frame))
            .on_click(cx.listener(move |chat, _, window, cx| {
                chat.toggle_picker(PickerTarget::Reaction(id, place), &anchor, window, cx)
            }));
        Some(
            div()
                .pt(px(4.))
                .flex()
                .flex_wrap()
                .gap(px(4.))
                .children(pills)
                .child(more)
                .into_any_element(),
        )
    }

    /// Buttons at the top right of the message pointed at: to react to it,
    /// and on yours to edit or delete it.
    /// The buttons over the message the mouse is on: change it and delete
    /// it if it's yours, reply in its thread if it's in the channel, and
    /// react.
    fn render_reaction_bar(
        &self,
        message: &Message,
        marks: Marks,
        place: Place,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Marks {
            mine,
            my_agents,
            pinned,
            saved,
            archived,
            threadable,
        } = marks;
        let message_id = message.id;
        let button = |id: &'static str, icon_name: &'static str, tip: &'static str| {
            div()
                .id(ElementId::NamedInteger(id.into(), message_id as u64))
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(BLUE_TINT)))
                .tooltip(move |_, cx| Tip::view(tip.into(), cx))
                .child(icon(icon_name, 16.).text_color(rgb(INK_SOFT)))
        };
        let channel_id = message.channel_id.clone();
        let save_button = button(
            "save-message",
            "bookmark",
            if saved {
                "Remove from saved"
            } else {
                "Save for later"
            },
        )
        .when(saved, |save| save.bg(rgb(BLUE_WASH)))
        .on_click(cx.listener(move |chat, _, _, cx| {
            chat.set_saved(channel_id.clone(), message_id, !saved, cx)
        }));
        let bar = div()
            .absolute()
            .top(px(4.))
            .right(px(16.))
            .p(px(2.))
            .flex()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(PAPER))
            .shadow_sm();
        // Nothing else can be done to a message in an archived channel.
        if archived {
            return bar.child(save_button);
        }
        let anchor = format!("react-{message_id}-{place:?}");
        let target = PickerTarget::Reaction(message_id, place);
        let open = self
            .picker
            .as_ref()
            .is_some_and(|open| open.target == target);
        bar.when(threadable, |bar| {
            bar.child(
                button("reply-in-thread", "thread", "Reply in thread").on_click(cx.listener(
                    move |chat, _, window, cx| chat.open_thread_clicked(message_id, window, cx),
                )),
            )
        })
        .child(
            button(
                "pin-message",
                "pin",
                if pinned {
                    "Unpin from this conversation"
                } else {
                    "Pin to this conversation"
                },
            )
            .when(pinned, |pin| pin.bg(rgb(BLUE_WASH)))
            .on_click(cx.listener(move |chat, _, _, cx| chat.set_pinned(message_id, !pinned, cx))),
        )
        .child(save_button)
        .child({
            let target = format!(
                "{}.{}{}",
                message.channel_id,
                message.id,
                message
                    .parent_id
                    .map(|p| format!(".{p}"))
                    .unwrap_or_default()
            );
            button(
                "more-message",
                "list",
                "Link, forward, follow, mark unread or remind me",
            )
            .on_click(cx.listener(move |chat, _, window, cx| {
                chat.open_tool(Tool::Actions, Some(target.clone()), window, cx)
            }))
        })
        .when(mine, |bar| {
            bar.child(button("edit-message", "pencil", "Edit").on_click(
                cx.listener(move |chat, _, window, cx| chat.start_editing(message_id, window, cx)),
            ))
        })
        .when(mine || my_agents, |bar| {
            bar.child(button("delete-message", "trash", "Delete").on_click(
                cx.listener(move |chat, _, window, cx| chat.confirm_delete(message_id, window, cx)),
            ))
        })
        .child(
            div()
                .id(ElementId::Name(anchor.clone().into()))
                .relative()
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .cursor_pointer()
                .when(open, |button| button.bg(rgb(BLUE_WASH)))
                .hover(|style| style.bg(rgb(BLUE_TINT)))
                .child(icon("smile", 16.).text_color(rgb(INK_SOFT)))
                .child(remember_bounds(&self.anchors, anchor.clone(), self.frame))
                .on_click(cx.listener(move |chat, _, window, cx| {
                    chat.toggle_picker(target, &anchor, window, cx)
                })),
        )
    }

    fn hover_message(
        &mut self,
        message_id: i64,
        place: Place,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        let now = if hovered {
            Some((message_id, place))
        } else if self.hovered_message == Some((message_id, place)) {
            None
        } else {
            return;
        };
        if now != self.hovered_message {
            self.hovered_message = now;
            cx.notify();
        }
    }

    // --- Selecting text in messages ---

    /// A press on a message. A click places the start of a selection, which
    /// a drag then stretches over as many messages as it crosses; a
    /// double-click takes a word, a triple-click a message's text, and
    /// Shift-click extends what's selected.
    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.press_in(false, event, window, cx);
    }

    /// The same, on a message in the open thread.
    fn press_thread(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.press_in(true, event, window, cx);
    }

    fn painted_in(&self, in_thread: bool) -> &Rc<RefCell<Painted>> {
        if in_thread {
            &self.thread_painted
        } else {
            &self.painted
        }
    }

    fn list_in(&self, in_thread: bool) -> &ListState {
        if in_thread {
            &self.thread_list
        } else {
            &self.list
        }
    }

    /// The box that keeps the focus while selecting in the channel's
    /// messages or the thread's.
    fn box_in(&self, in_thread: bool) -> &Entity<TextInput> {
        if in_thread {
            &self.reply_input
        } else {
            &self.composer
        }
    }

    fn press_in(
        &mut self,
        in_thread: bool,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(spot) = self.painted_in(in_thread).borrow().spot_at(event.position) else {
            return;
        };
        let id = spot.message_id;
        // The message being edited: the box in it takes the click.
        if self.editing == Some(id) {
            return;
        }
        let whole = (Spot::new(id, At::Top), Spot::new(id, At::End));
        let (anchor, head) = match (event.click_count, spot.at) {
            (1, _) => match &self.text_selection {
                Some(selection) if event.modifiers.shift && selection.in_thread == in_thread => {
                    (selection.anchor, spot)
                }
                _ => (spot, spot),
            },
            (2, At::Text(index)) => {
                let word = word_at(&self.body_of(id).unwrap_or_default(), index);
                (
                    Spot::new(id, At::Text(word.start)),
                    Spot::new(id, At::Text(word.end)),
                )
            }
            (_, At::Text(_)) => {
                let len = self.body_of(id).map_or(0, |text| text.len());
                (Spot::new(id, At::Text(0)), Spot::new(id, At::Text(len)))
            }
            (_, At::Top) => whole,
            (_, At::End) => (spot, spot),
        };
        self.text_selection = Some(TextSelection {
            anchor,
            head,
            dragging: true,
            in_thread,
        });
        self.drag_pointer = Some(event.position);
        // Opened on release, if the mouse doesn't drag off to select.
        self.pressed_link = (event.click_count == 1 && !event.modifiers.shift)
            .then(|| self.painted_in(in_thread).borrow().link_at(event.position))
            .flatten();
        // The box keeps focus so typing carries on there. With nothing
        // selected in it, Copy reaches this selection.
        let typing = self.box_in(in_thread).clone();
        typing.update(cx, |input, cx| input.deselect(window, cx));
        window.focus(&typing.focus_handle(cx), cx);
        // Don't let the window take it as a press elsewhere, which clears.
        cx.stop_propagation();
        cx.notify();
    }

    /// The mouse moved with the button down, anywhere.
    fn drag(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.text_selection.as_mut().filter(|s| s.dragging) else {
            return;
        };
        self.drag_pointer = Some(position);
        let in_thread = selection.in_thread;
        let painted = if in_thread {
            &self.thread_painted
        } else {
            &self.painted
        };
        if let Some(spot) = painted.borrow().spot_at(position)
            && spot != selection.head
        {
            selection.head = spot;
            cx.notify();
        }
        let viewport = self.list_in(in_thread).viewport_bounds();
        if position.y < viewport.top() || position.y > viewport.bottom() {
            self.autoscroll(window, cx);
        }
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        self.drag_pointer = None;
        let link = self.pressed_link.take();
        if let Some(selection) = &mut self.text_selection {
            selection.dragging = false;
            // Just a click, which opens a link it was on.
            if selection.anchor == selection.head {
                self.text_selection = None;
                if let Some(url) = link {
                    cx.open_url(&url);
                }
            }
        }
        cx.notify();
    }

    /// The mouse moved onto the link starting at byte `start` of a message,
    /// or off one (`None`).
    fn hover_link(&mut self, message_id: i64, start: Option<usize>, cx: &mut Context<Self>) {
        let hovered = start.map(|start| (message_id, start));
        // Leaving this message's text only clears a link of its own.
        let mine = self.hovered_link.is_some_and(|(id, _)| id == message_id);
        if hovered != self.hovered_link && (hovered.is_some() || mine) {
            self.hovered_link = hovered;
            cx.notify();
        }
    }

    /// Scrolls while a drag is held above or below the messages, faster
    /// the further out it is, so a selection can reach messages off screen.
    fn autoscroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.autoscrolling {
            return;
        }
        self.autoscrolling = true;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let going = this.update(cx, |chat, cx| {
                    chat.autoscrolling = chat.scroll_toward_pointer(cx);
                    chat.autoscrolling
                });
                if !matches!(going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// One step of [`Self::autoscroll`]. False once there's nothing to do.
    fn scroll_toward_pointer(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pointer) = self.drag_pointer else {
            return false;
        };
        let in_thread = self
            .text_selection
            .as_ref()
            .is_some_and(|selection| selection.in_thread);
        let list = self.list_in(in_thread).clone();
        let viewport = list.viewport_bounds();
        let beyond = if pointer.y < viewport.top() {
            pointer.y - viewport.top()
        } else if pointer.y > viewport.bottom() {
            pointer.y - viewport.bottom()
        } else {
            return false;
        };
        let before = list.logical_scroll_top();
        list.scroll_by(px((f32::from(beyond) / 3.).clamp(-40., 40.)));
        let after = list.logical_scroll_top();
        // Selecting upward past what's loaded: fetch the page before, as
        // scrolling there would.
        if !in_thread && beyond < px(0.) && after.item_ix < LOAD_OLDER_WITHIN {
            self.load_older(cx);
        }
        if (before.item_ix, before.offset_in_item) != (after.item_ix, after.offset_in_item) {
            // Messages drawn last frame have moved; the next frame moves
            // the end of the selection onto what's now at the pointer.
            let spot = self.painted_in(in_thread).borrow().spot_at(pointer);
            if let Some(selection) = &mut self.text_selection
                && let Some(spot) = spot
            {
                selection.head = spot;
            }
            cx.notify();
        }
        true
    }

    /// Whether the channel's messages are what's in front of you: not
    /// another pane, and no picker open over them.
    fn messages_in_front(&self) -> bool {
        matches!(self.pane, Pane::Messages) && self.picker.is_none()
    }

    /// Select All with nothing typed: every message loaded in the channel,
    /// or in the thread from the box replies are written in.
    fn select_all_messages(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        if !self.messages_in_front() {
            return cx.propagate();
        }
        let in_thread =
            self.thread.is_some() && self.reply_input.focus_handle(cx).is_focused(window);
        // Not the channel's messages while a site, or the list of them, is
        // in their place.
        if !in_thread
            && self
                .selected
                .as_deref()
                .is_some_and(|id| self.messages_covered(id))
        {
            return cx.propagate();
        }
        let messages = self.shown_messages(in_thread);
        let (Some(first), Some(last)) = (messages.first(), messages.last()) else {
            return cx.propagate();
        };
        self.text_selection = Some(TextSelection {
            anchor: Spot::new(first.id, At::Top),
            head: Spot::new(last.id, At::End),
            dragging: false,
            in_thread,
        });
        cx.notify();
    }

    /// The messages shown in the channel, or in the open thread, in order.
    fn shown_messages(&self, in_thread: bool) -> Vec<&Message> {
        if in_thread {
            self.thread
                .iter()
                .flat_map(|thread| thread.parent.iter().chain(&thread.replies))
                .collect()
        } else {
            self.selected
                .as_ref()
                .and_then(|id| self.messages.get(id))
                .map(|messages| messages.iter().collect())
                .unwrap_or_default()
        }
    }

    /// A message loaded in the open channel or its open thread.
    fn find_loaded(&self, message_id: i64) -> Option<&Message> {
        self.shown_messages(false)
            .into_iter()
            .chain(self.shown_messages(true))
            .find(|message| message.id == message_id)
    }

    /// A loaded message's text as shown, formatted, which selections go by.
    fn body_of(&self, message_id: i64) -> Option<String> {
        Some(format(&self.find_loaded(message_id)?.body).text)
    }

    fn copy_text(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.messages_in_front() {
            return cx.propagate();
        }
        match self.selected_text() {
            Some(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            None => cx.propagate(),
        }
    }

    /// The selection as plain text; see [`copied_text`].
    fn selected_text(&self) -> Option<String> {
        let selection = self.text_selection.as_ref()?;
        let messages: Vec<Message> = self
            .shown_messages(selection.in_thread)
            .into_iter()
            .cloned()
            .collect();
        copied_text(selection, &messages, |message| self.author_of(message))
    }

    /// Their name today, falling back to the one the message was sent under.
    fn author_of(&self, message: &Message) -> String {
        self.people
            .get(&message.author_id)
            .cloned()
            .unwrap_or_else(|| message.author.clone())
    }

    fn open_preview(&mut self, image_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let messages = self
            .shown_messages(false)
            .into_iter()
            .chain(self.shown_messages(true));
        let Some((message, images, index)) = messages.into_iter().find_map(|message| {
            let images = shown_images(message);
            let index = images.iter().position(|image| image.id == image_id)?;
            Some((message, images, index))
        }) else {
            return;
        };
        self.preview = Some(Preview {
            message_id: message.id,
            images,
            index,
            author_id: message.author_id.clone(),
            author: message.author.clone(),
            sent_at_ms: message.sent_at_ms,
            full: None,
            note: None,
        });
        window.focus(&self.preview_focus, cx);
        self.load_full_size(window, cx);
        cx.notify();
    }

    fn load_full_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(image) = self.previewed().cloned() else {
            return;
        };
        // Its message-list version stands in until this is ready.
        self.load_image(&image, cx);
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let decoded = cx
                .background_executor()
                .spawn({
                    let image = image.clone();
                    async move { fetch_decoded(&api, &workspace, &image, PREVIEW_IMAGE_PIXELS) }
                })
                .await;
            let Ok(decoded) = decoded else {
                return;
            };
            this.update_in(cx, |chat, window, cx| {
                let current = chat.previewed().is_some_and(|shown| shown.id == image.id);
                match &mut chat.preview {
                    Some(preview) if current => {
                        if let Some((_, old)) = preview.full.replace((image.id, decoded)) {
                            let _ = window.drop_image(old);
                        }
                        cx.notify();
                    }
                    // Closed, or moved on to another image, meanwhile.
                    _ => {
                        let _ = window.drop_image(decoded);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn previewed(&self) -> Option<&ImageInfo> {
        let preview = self.preview.as_ref()?;
        preview.images.get(preview.index)
    }

    fn step_preview(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.preview else {
            return;
        };
        let Some(index) = preview
            .index
            .checked_add_signed(step)
            .filter(|index| *index < preview.images.len())
        else {
            return;
        };
        preview.index = index;
        preview.note = None;
        // Full-size images are big; keep only the one on screen.
        if let Some((_, old)) = preview.full.take() {
            let _ = window.drop_image(old);
        }
        self.load_full_size(window, cx);
        cx.notify();
    }

    fn close_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, full)) = self.preview.take().and_then(|preview| preview.full) {
            let _ = window.drop_image(full);
        }
        window.focus(&self.typing_focus(cx), cx);
        cx.notify();
    }

    fn preview_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        match (keystroke.key.as_str(), keystroke.modifiers.platform) {
            ("escape", _) | ("space", false) => self.close_preview(window, cx),
            ("left", false) => self.step_preview(-1, window, cx),
            ("right", false) => self.step_preview(1, window, cx),
            ("c", true) => self.copy_image(cx),
            ("s", true) => self.save_image(cx),
            ("o", true) => self.open_image(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn copy_image(&mut self, cx: &mut Context<Self>) {
        let Some(image) = self.previewed().cloned() else {
            return;
        };
        let copied = images::cached(&image.id)
            .zip(images::gpui_format(&image.content_type))
            .map(|(bytes, format)| {
                cx.write_to_clipboard(ClipboardItem::new_image(&gpui::Image::from_bytes(
                    format, bytes,
                )));
            });
        self.show_note(
            if copied.is_some() {
                "Copied"
            } else {
                "Still loading…"
            },
            cx,
        );
    }

    fn save_image(&mut self, cx: &mut Context<Self>) {
        let Some(image) = self.previewed().cloned() else {
            return;
        };
        let saved = images::save_to_downloads(&image.id, &image.name, &image.content_type);
        self.show_note(
            if saved.is_some() {
                "Saved to Downloads"
            } else {
                "Couldn’t save it"
            },
            cx,
        );
    }

    fn open_image(&mut self, cx: &mut Context<Self>) {
        let Some(image) = self.previewed().cloned() else {
            return;
        };
        match images::copy_for_opening(&image.id, &image.name, &image.content_type) {
            Some(path) => cx.open_with_system(&path),
            None => self.show_note("Couldn’t open it", cx),
        }
    }

    /// Shows `note` in the preview for two seconds.
    fn show_note(&mut self, note: &'static str, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.preview else {
            return;
        };
        preview.note = Some(note);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |chat, cx| {
                if let Some(preview) = &mut chat.preview
                    && preview.note == Some(note)
                {
                    preview.note = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // --- Actions that call the HTTP API ---

    /// Runs a blocking API call off the UI thread, then `done` with its result.
    /// A failure is shown in the open pane.
    fn run<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Api, String) -> api::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.problem = None;
        cx.notify();
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { work(api, workspace) })
                .await;
            this.update_in(cx, |chat, window, cx| {
                chat.busy = false;
                match result {
                    Ok(value) => done(chat, value, window, cx),
                    Err(problem) => chat.problem = Some(problem),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn create_channel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.channel_name_input.read(cx).text().to_string();
        if let Err(problem) = channel_name(&name) {
            self.problem = Some(problem.to_string());
            cx.notify();
            return;
        }
        let private = self.new_channel_private;
        self.run(
            window,
            cx,
            move |api, workspace| api.create_channel(&workspace, &name, private),
            |chat, channel, window, cx| {
                chat.channel_name_input.update(cx, |input, cx| {
                    input.take_text(window, cx);
                });
                let id = channel.id.clone();
                chat.upsert(channel);
                chat.select(id, window, cx);
            },
        );
    }

    /// Opens the direct message with these people, one or a few.
    fn open_direct(&mut self, user_ids: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            move |api, workspace| api.open_direct(&workspace, &user_ids),
            |chat, channel, window, cx| {
                let id = channel.id.clone();
                chat.upsert(channel);
                chat.select(id, window, cx);
            },
        );
    }

    fn add_to_channel(&mut self, user_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        self.run(
            window,
            cx,
            move |api, workspace| api.add_to_channel(&workspace, &channel_id, &user_id),
            |chat, channel, _, _| chat.upsert(channel),
        );
    }

    // --- Agents ---

    /// Whose agent `user_id` is, and what kind, if it's an agent.
    fn agent_of(&self, user_id: &str) -> Option<&Agent> {
        self.profiles
            .get(user_id)
            .and_then(|profile| profile.agent.as_ref())
    }

    fn is_agent(&self, user_id: &str) -> bool {
        self.agent_of(user_id).is_some()
    }

    /// "Agent" or "App", for someone who's one, as a badge says.
    fn badge_of(&self, user_id: &str) -> Option<&'static str> {
        let profile = self.profiles.get(user_id)?;
        if profile.agent.is_some() {
            Some("Agent")
        } else if profile.app.is_some() {
            Some("App")
        } else {
            None
        }
    }

    /// Whether `user_id` is an agent of yours.
    fn is_my_agent(&self, user_id: &str) -> bool {
        self.agent_of(user_id)
            .is_some_and(|agent| Some(agent.owner_id.as_str()) == self.me.as_deref())
    }

    /// Your agents still in the workspace, by name.
    fn my_agents(&self) -> Vec<String> {
        let mut mine: Vec<String> = self
            .profiles
            .keys()
            .filter(|id| self.is_my_agent(id) && !self.is_removed(id))
            .cloned()
            .collect();
        mine.sort_by_key(|id| self.name(id).to_lowercase());
        mine
    }

    /// Tells the server which agents this window runs, if that's changed:
    /// those of yours this computer runs in the workspace, but not any
    /// another window runs.
    fn host_agents(&mut self, cx: &mut Context<Self>) {
        self.tell_hosting(false, cx);
    }

    /// As [`Self::host_agents`], saying so even if nothing's changed when
    /// `always`.
    fn tell_hosting(&mut self, always: bool, cx: &mut Context<Self>) {
        if !self.connected || self.me.is_none() {
            return;
        }
        // With agents off, none runs here.
        let mine = if self.ai.agents {
            self.my_agents()
        } else {
            Vec::new()
        };
        let here: Vec<String> = self
            .local_agents
            .iter()
            .filter(|id| mine.contains(id))
            .cloned()
            .collect();
        let claimed = agents::claim(&here, cx.entity_id(), cx);
        if claimed == self.hosting && !always {
            return;
        }
        self.hosting = claimed.clone();
        let _ = self
            .outgoing
            .try_send(ClientMsg::Host { agent_ids: claimed });
        self.run_agents(cx);
    }

    /// Has the host run the agents this window runs, as set up here.
    fn run_agents(&mut self, cx: &mut Context<Self>) {
        let local = agents::hosted_in(self.api.base(), &self.workspace_id);
        let setups: HashMap<String, Setup> = self
            .hosting
            .iter()
            .filter_map(|id| {
                let hosted = local.iter().find(|hosted| hosted.agent_id == *id)?;
                let name = self.name(id);
                Some((
                    id.clone(),
                    Setup {
                        folder: hosted.folder_or_default(&name),
                        runtime: hosted.runtime.clone(),
                        chosen: hosted.chosen.clone(),
                        name,
                    },
                ))
            })
            .collect();
        self.agent_host.update(cx, |host, cx| host.run(setups, cx));
    }

    /// The folder an agent this computer runs works in.
    fn folder_of(&self, agent_id: &str) -> PathBuf {
        let name = self.name(agent_id);
        self.hosted(agent_id).map_or_else(
            || agents::default_folder(&self.workspace_id, &name),
            |hosted| hosted.folder_or_default(&name),
        )
    }

    /// What this computer keeps of an agent it runs, if it runs it.
    fn hosted(&self, agent_id: &str) -> Option<&agents::Hosted> {
        self.local_hosted
            .iter()
            .find(|hosted| hosted.agent_id == agent_id)
    }

    /// Reads again what this computer keeps of the agents it runs here,
    /// as it's changed.
    fn reload_hosted(&mut self) {
        self.local_hosted = agents::hosted_in(self.api.base(), &self.workspace_id);
        self.local_agents = self
            .local_hosted
            .iter()
            .map(|hosted| hosted.agent_id.clone())
            .collect();
    }

    /// Hands a message to the agents this window runs that should answer
    /// it: one of yours, in your conversation with it, mentioning it, or in
    /// a thread it's answering in. Someone else mentioning it hears that
    /// only you can ask it things, for now. Its own answers, coming back
    /// from the server, are matched to what it's writing.
    fn consider_agents(&mut self, message: &Message, cx: &mut Context<Self>) {
        if self.hosting.is_empty() {
            return;
        }
        if self.hosting.contains(&message.author_id) {
            // A file its tools shared, now that the server has it.
            if let Some(reply) = message
                .client_id
                .as_ref()
                .and_then(|id| self.tool_shares.remove(id))
            {
                let names: Vec<&str> = message
                    .images
                    .iter()
                    .map(|image| image.name.as_str())
                    .chain(message.files.iter().map(|file| file.name.as_str()))
                    .collect();
                let _ = reply.send(Ok(format!("Shared {} here.", names.join(", "))));
            }
            self.agent_host
                .update(cx, |host, cx| host.heard(message, cx));
            return;
        }
        // Agents don't set each other off.
        if self.is_agent(&message.author_id) {
            return;
        }
        let (Some(me), Some(channel)) =
            (self.me.clone(), self.channel(&message.channel_id).cloned())
        else {
            return;
        };
        // Nor in a channel shared with another organization, whose people
        // didn't ask for their words to go to anyone's agent.
        if channel.archived || !channel.shared_with.is_empty() {
            return;
        }
        // Who it mentions, as the server finds them: by everyone's names,
        // so "@Claude 2" reaches Claude 2 and not Claude too.
        let everyone: Vec<(&str, &str)> = self
            .people
            .iter()
            .map(|(id, name)| (id.as_str(), name.as_str()))
            .collect();
        let mentioned: HashSet<String> = find_mentions(&message.body, &everyone)
            .into_iter()
            .flat_map(|(_, ids)| ids.into_iter().map(str::to_string))
            .collect();
        for agent_id in self.hosting.clone() {
            if !channel.visible_to(&agent_id) {
                continue;
            }
            let direct = channel.kind == ChannelKind::Direct && !Self::is_group(&channel);
            let named = mentioned.contains(&agent_id);
            let thread = message.parent_id.unwrap_or(message.id);
            let following = message.parent_id.is_some_and(|parent| {
                self.agent_host
                    .read(cx)
                    .following(&agent_id, &channel.id, parent)
            });
            if !(direct || named || following) {
                continue;
            }
            if message.author_id != me {
                if named && !direct {
                    let owner = self.name(&me);
                    self.agent_host.update(cx, |host, cx| {
                        host.decline(&agent_id, &channel.id, thread, &owner, cx)
                    });
                }
                continue;
            }
            // In your conversation with it, as you write; elsewhere, in the
            // thread of what you said.
            let conversation = if direct {
                message.parent_id
            } else {
                Some(thread)
            };
            let tools = self.tools_for(&agent_id, &channel, conversation, message);
            let ask = Ask {
                agent_id: agent_id.clone(),
                channel_id: channel.id.clone(),
                thread: conversation,
                intro: self.agent_intro(&agent_id, &channel, conversation, message),
                text: asked(message),
                tools,
            };
            self.agent_host.update(cx, |host, cx| host.ask(ask, cx));
        }
    }

    /// What an agent is told as a conversation starts: who and where it is,
    /// how yaklet shows what it writes, and how the thread began.
    fn agent_intro(
        &self,
        agent_id: &str,
        channel: &Channel,
        thread: Option<i64>,
        asking: &Message,
    ) -> String {
        let owner = self
            .me
            .as_deref()
            .map(|me| self.name(me))
            .unwrap_or_default();
        let agent = self.name(agent_id);
        let workspace = &self.workspace_name;
        let folder = self.folder_of(agent_id);
        let place = match channel.kind {
            ChannelKind::Direct if Self::is_group(channel) => format!(
                "This is a group conversation: {} all see what you write.",
                and_list(
                    &channel
                        .member_ids
                        .iter()
                        .map(|id| self.name(id))
                        .collect::<Vec<_>>()
                )
            ),
            ChannelKind::Direct => {
                format!("This is your direct conversation with {owner}: only they see it.")
            }
            ChannelKind::Public => format!(
                "This is a thread in #{}, a public channel: everyone in {workspace} can read \
                 what you write.",
                channel.name
            ),
            ChannelKind::Private => format!(
                "This is a thread in #{}, a private channel: its {} members can read what you \
                 write.",
                channel.name,
                channel.member_ids.len()
            ),
        };
        let mut intro = format!(
            "You’re {agent}, an AI agent {owner} runs on their computer, taking part in yaklet, \
             their team’s chat app, in the {workspace} workspace. You work in {}. Only {owner} \
             can ask you things for now.\n{place}\nWrite as you would in a chat: briefly, in \
             plain sentences. yaklet shows *bold*, _italic_, `code`, ```code blocks```, > quotes \
             and - lists, but not headings or tables.\nYour yaklet tools read the workspace's \
             channels and threads, search it, list who's here, get attached files, and share \
             files from your folder here. They see only what everyone here can see.",
            folder.display()
        );
        if let Some(start) = thread
            .filter(|root| *root != asking.id)
            .and_then(|root| self.find_loaded(root))
        {
            let said: String = start.body.chars().take(1000).collect();
            intro.push_str(&format!(
                "\nThe thread started with {}: “{said}”",
                self.author_of(start)
            ));
        }
        intro.push_str(&format!("\n\n{owner} says:"));
        intro
    }

    // --- Agents' tools ---

    /// The tools for an agent's conversation, registered the first time
    /// it's asked something there, as `session/new` takes them; the files
    /// attached to `asked` become ones it may get.
    fn tools_for(
        &mut self,
        agent_id: &str,
        channel: &Channel,
        thread: Option<i64>,
        asked: &Message,
    ) -> Vec<serde_json::Value> {
        let key = (agent_id.to_string(), channel.id.clone(), thread);
        let token = match self.tool_tokens.get(&key) {
            Some(token) => token.clone(),
            None => match mcp::register(self.tool_calls.clone(), self.web_tools.clone()) {
                Ok((token, entry)) => {
                    let folder = self.folder_of(agent_id);
                    let conversation = match thread {
                        Some(thread) => format!("{}-{thread}", channel.id),
                        None => channel.id.clone(),
                    };
                    self.tool_sessions.insert(
                        token.clone(),
                        ToolSession {
                            agent_id: agent_id.to_string(),
                            channel_id: channel.id.clone(),
                            thread,
                            attachments: folder.join("attachments").join(conversation),
                            folder,
                            entry,
                            files: HashMap::new(),
                            addresses: Arc::default(),
                        },
                    );
                    self.tool_tokens.insert(key, token.clone());
                    token
                }
                // It can still answer, just without them.
                Err(problem) => {
                    eprintln!("agents' tools didn't start: {problem}");
                    return Vec::new();
                }
            },
        };
        let Some(session) = self.tool_sessions.get_mut(&token) else {
            return Vec::new();
        };
        for file in agent_tools::attached(std::slice::from_ref(asked)) {
            session.files.insert(file.id.clone(), file);
        }
        if let Ok(mut addresses) = session.addresses.lock() {
            addresses.extend(agent_tools::addresses_in([asked.body.as_str()]));
        }
        vec![session.entry.clone()]
    }

    /// Answers a tool an agent called, as its conversation may see: from
    /// what this window knows, or by asking the server.
    fn answer_tool(&mut self, call: mcp::Call, cx: &mut Context<Self>) {
        let reply = call.answer.clone();
        let refuse = |problem: &str| {
            let _ = reply.send(Err(problem.to_string()));
        };
        if !self.ai.agents {
            return refuse("Agents are off in this workspace.");
        }
        let Some(session) = self.tool_sessions.get(&call.token) else {
            return refuse("That conversation is over.");
        };
        let Some(conversation) = self.channel(&session.channel_id).cloned() else {
            return refuse("The channel of this conversation is gone.");
        };
        let readable: Vec<&Channel> = agent_tools::readable(&self.channels, &conversation);
        let args = &call.args;
        match call.tool.as_str() {
            "list_channels" => {
                let listed: Vec<serde_json::Value> = readable
                    .iter()
                    .map(|channel| {
                        let kind = match channel.kind {
                            ChannelKind::Public => "public",
                            ChannelKind::Private => "private",
                            ChannelKind::Direct => "direct",
                        };
                        serde_json::json!({
                            "id": channel.id,
                            "name": if channel.kind == ChannelKind::Direct {
                                format!("direct message with {}", self.others_in(channel)
                                    .iter()
                                    .map(|id| self.name(id))
                                    .collect::<Vec<_>>()
                                    .join(", "))
                            } else {
                                format!("#{}", channel.name)
                            },
                            "kind": kind,
                            "topic": channel.topic,
                            "members": if channel.kind == ChannelKind::Public {
                                self.people.len()
                            } else {
                                channel.member_ids.len()
                            },
                            "archived": channel.archived,
                        })
                    })
                    .collect();
                let _ = reply.send(Ok(serde_json::to_string_pretty(&listed).unwrap_or_default()));
            }
            "list_people" => {
                let mut people: Vec<serde_json::Value> = self
                    .people
                    .iter()
                    .filter(|(id, _)| !self.is_removed(id))
                    .map(|(id, name)| {
                        let profile = self.profiles.get(id);
                        let mut person = serde_json::json!({
                            "name": name,
                            "role": role_name(profile.map_or(Role::Member, |profile| profile.role)),
                            "online": self.online.contains(id),
                        });
                        if let Some(status) = self.status_of(id) {
                            person["status"] = serde_json::json!(status_line(status));
                        }
                        if let Some(agent) = self.agent_of(id) {
                            person["agent_of"] = serde_json::json!(self.name(&agent.owner_id));
                        }
                        person
                    })
                    .collect();
                people.sort_by_key(|person| {
                    person["name"].as_str().unwrap_or_default().to_lowercase()
                });
                let _ = reply.send(Ok(serde_json::to_string_pretty(&people).unwrap_or_default()));
            }
            "read_channel" | "read_thread" => {
                let asked = args["channel"].as_str().unwrap_or_default();
                let Some(channel) = agent_tools::find_channel(&readable, asked) else {
                    return refuse(
                        "No channel you can read from here is called that. list_channels lists them.",
                    );
                };
                let channel_id = channel.id.clone();
                let request = self.tool_request(&call.token, reply.clone(), cx);
                let msg = if call.tool == "read_thread" {
                    let Some(parent_id) = args["message_id"].as_i64() else {
                        self.tool_requests.remove(&request);
                        return refuse("read_thread needs the message_id the thread is under.");
                    };
                    ClientMsg::LoadThread {
                        channel_id,
                        parent_id,
                        request: Some(request),
                    }
                } else {
                    ClientMsg::LoadHistory {
                        channel_id,
                        before: args["before"].as_i64(),
                        after: None,
                        around: None,
                        request: Some(request),
                    }
                };
                let _ = self.outgoing.try_send(msg);
            }
            "search" => {
                let Some(query) = args["query"]
                    .as_str()
                    .filter(|query| !query.trim().is_empty())
                else {
                    return refuse("search needs something to look for.");
                };
                let request = self.tool_request(&call.token, reply.clone(), cx);
                let _ = self.outgoing.try_send(ClientMsg::Search {
                    query: query.to_string(),
                    before: args["before"].as_i64(),
                    request: Some(request),
                });
            }
            "get_file" => self.get_file(
                &call.token,
                args["file_id"].as_str().unwrap_or_default(),
                reply,
                cx,
            ),
            "share_file" => self.share_file(
                &call.token,
                args["path"].as_str().unwrap_or_default(),
                args["message"].as_str().unwrap_or_default(),
                reply,
                cx,
            ),
            "support_customer" | "support_order" | "support_ticket" | "support_report" => {
                let reply = call.answer.clone();
                let request = agent_tools::support_request(
                    &call.tool,
                    &call.args,
                    &session.agent_id,
                    &conversation.id,
                );
                let api = self.api.clone();
                let workspace = self.workspace_id.clone();
                cx.spawn(async move |_, cx| {
                    let answer = cx
                        .background_executor()
                        .spawn(async move {
                            request.and_then(|req| {
                                api.support(&workspace, &req)
                                    .map(|v| v.to_string())
                                    .map_err(|err| err.to_string())
                            })
                        })
                        .await;
                    let _ = reply.send(answer);
                })
                .detach();
            }
            "knowledge_collections"
            | "list_knowledge"
            | "search_knowledge"
            | "grep_knowledge"
            | "read_knowledge"
            | "propose_knowledge" => {
                self.knowledge_tool(&call, &session.agent_id, &conversation.id, cx)
            }
            "list_pages" | "make_page" | "update_page" | "read_page" | "page_data"
            | "set_page_data" => self.page_tool(&call, &conversation, &readable, cx),
            "web_search" | "read_web_page" => {
                let on = self.web_tools.get();
                if !on.any() {
                    return refuse(
                        "Web search is off in this workspace. An owner or admin can turn it on \
                         in Integrations.",
                    );
                }
                if (call.tool == "web_search" && !on.search)
                    || (call.tool == "read_web_page" && !on.pages)
                {
                    return refuse(
                        "This workspace doesn't let agents do that: an owner or admin chose what \
                         they can do with web search, in Integrations.",
                    );
                }
                let addresses = session.addresses.clone();
                let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
                let (tool, args) = (call.tool.clone(), args.clone());
                // Asked for each answer, so a page can't know it.
                let marker = web_marker();
                cx.background_executor()
                    .spawn(async move {
                        let answer = if tool == "web_search" {
                            let query = args["query"].as_str().unwrap_or_default().to_string();
                            let search = WebSearch {
                                query: query.clone(),
                                page: args["page"].as_u64().map(|page| page.min(10) as u32),
                            };
                            api.web_search(&workspace, &search).map(|found| {
                                if let Ok(mut addresses) = addresses.lock() {
                                    addresses.extend(found.results.iter().filter_map(|result| {
                                        agent_tools::web_address(&result.url)
                                    }));
                                }
                                agent_tools::found_text(&query, &found)
                            })
                        } else {
                            // A list, or one address on its own.
                            let urls: Vec<String> = match &args["urls"] {
                                serde_json::Value::Array(urls) => urls
                                    .iter()
                                    .filter_map(|url| url.as_str().map(str::to_string))
                                    .collect(),
                                serde_json::Value::String(url) => vec![url.clone()],
                                _ => Vec::new(),
                            };
                            let unseen: Vec<&String> = {
                                let seen = addresses
                                    .lock()
                                    .map(|seen| seen.clone())
                                    .unwrap_or_default();
                                urls.iter()
                                    .filter(|url| {
                                        !agent_tools::web_address(url)
                                            .is_some_and(|address| seen.contains(&address))
                                    })
                                    .collect()
                            };
                            if unseen.is_empty() {
                                let pages = ReadPages {
                                    urls: urls.clone(),
                                    from: args["from"]
                                        .as_u64()
                                        .map(|from| from.min(u32::MAX as u64) as u32),
                                };
                                api.read_pages(&workspace, &pages).map(|read| {
                                    if let Ok(mut addresses) = addresses.lock() {
                                        addresses.extend(agent_tools::addresses_in(
                                            read.pages.iter().map(|page| page.text.as_str()),
                                        ));
                                        addresses.extend(read.pages.iter().filter_map(|page| {
                                            agent_tools::web_address(page.final_url.as_deref()?)
                                        }));
                                    }
                                    agent_tools::pages_text(&read, &marker)
                                })
                            } else {
                                Err(format!(
                                    "read_web_page reads only addresses from this conversation, \
                                     or that web_search or a page read found, as they were \
                                     written. Not seen here: {}. Search for it first.",
                                    unseen
                                        .iter()
                                        .map(|url| url.as_str())
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                ))
                            }
                        };
                        let answer = answer.map_err(|problem| {
                            if problem == crate::api::UNREACHABLE {
                                "The web search took too long, or yaklet's server couldn't be \
                                 reached. Try again in a moment."
                                    .to_string()
                            } else {
                                problem
                            }
                        });
                        let _ = reply.send(answer);
                    })
                    .detach();
            }
            other => refuse(&format!("yaklet has no tool called {other}.")),
        }
    }

    /// Remembers what a tool asked the server, under a new request id,
    /// giving up on it if the server doesn't answer.
    fn tool_request(
        &mut self,
        token: &str,
        reply: std::sync::mpsc::Sender<Result<String, String>>,
        cx: &mut Context<Self>,
    ) -> String {
        self.tool_requests_sent += 1;
        let request = format!("tool-{}", self.tool_requests_sent);
        self.tool_requests
            .insert(request.clone(), (token.to_string(), reply));
        let waiting = request.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(20))
                .await;
            this.update(cx, |chat, _| {
                if let Some((_, reply)) = chat.tool_requests.remove(&waiting) {
                    let _ = reply.send(Err(
                        "The server didn’t answer: that may not be there, or the connection's down."
                            .to_string(),
                    ));
                }
            })
            .ok();
        })
        .detach();
        request
    }

    /// The server answered a tool: with only what its conversation may see,
    /// whose files it may then get, and where to go on from, as the next
    /// page's `before`, even if none of this one could be shown.
    fn tool_answered(
        &mut self,
        request: &str,
        messages: Vec<Message>,
        more: bool,
        newest_first: bool,
    ) {
        let Some((token, reply)) = self.tool_requests.remove(request) else {
            return;
        };
        let Some(conversation) = self
            .tool_sessions
            .get(&token)
            .and_then(|session| self.channel(&session.channel_id))
        else {
            let _ = reply.send(Err("That conversation is over.".to_string()));
            return;
        };
        // History comes oldest first, search newest first: the next page is
        // before the oldest either way.
        let oldest = if newest_first {
            messages.last()
        } else {
            messages.first()
        }
        .map(|message| message.id);
        let readable: HashSet<String> = agent_tools::readable(&self.channels, conversation)
            .into_iter()
            .map(|channel| channel.id.clone())
            .collect();
        let mut shown: Vec<Message> = messages
            .into_iter()
            .filter(|message| readable.contains(&message.channel_id))
            .collect();
        // Within what an agent takes from a tool: the newest kept.
        let cut = agent_tools::fit(&mut shown, newest_first);
        let described = agent_tools::describe(&shown, &|id| self.name(id), &|id| {
            self.channel(id)
                .map(|channel| {
                    if channel.kind == ChannelKind::Direct {
                        "a direct message".to_string()
                    } else {
                        format!("#{}", channel.name)
                    }
                })
                .unwrap_or_default()
        });
        if let Some(session) = self.tool_sessions.get_mut(&token) {
            for file in agent_tools::attached(&shown) {
                session.files.insert(file.id.clone(), file);
            }
            if let Ok(mut addresses) = session.addresses.lock() {
                addresses.extend(agent_tools::addresses_in(
                    shown.iter().map(|message| message.body.as_str()),
                ));
            }
        }
        let mut answer = serde_json::json!({ "messages": described, "more": more || cut });
        if more && let Some(oldest) = oldest {
            answer["before"] = serde_json::json!(oldest);
        }
        let _ = reply.send(Ok(serde_json::to_string_pretty(&answer).unwrap_or_default()));
    }

    /// Gives up on what the tools are waiting for from the server, as the
    /// connection dropped.
    fn tools_disconnected(&mut self) {
        for (_, (_, reply)) in self.tool_requests.drain() {
            let _ = reply.send(Err(
                "The connection to the server dropped. Try again in a moment.".to_string(),
            ));
        }
        for (_, reply) in self.tool_shares.drain() {
            let _ = reply.send(Err(
                "The connection to the server dropped, so it may not have been shared.".to_string(),
            ));
        }
    }

    /// Saves a file the agent's been shown into its conversation's own
    /// attachments folder, all at once, under a name of its own.
    fn get_file(
        &mut self,
        token: &str,
        file_id: &str,
        reply: std::sync::mpsc::Sender<Result<String, String>>,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.tool_sessions.get(token) else {
            let _ = reply.send(Err("That conversation is over.".to_string()));
            return;
        };
        let Some(file) = session.files.get(file_id).cloned() else {
            let _ = reply.send(Err(
                "That isn't a file you've been shown here. Files' ids are in what read_channel, \
                 read_thread and search give."
                    .to_string(),
            ));
            return;
        };
        let short: String = file.id.chars().take(8).collect();
        let name = format!("{short}-{}", yaklet_protocol::file_name(&file.name));
        let target = session.attachments.join(name);
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.background_executor()
            .spawn(async move {
                let saved = (|| -> Result<String, String> {
                    let folder = target.parent().ok_or("There's no folder for it.")?;
                    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
                    // Written beside it, then put in place, which never
                    // follows a link and never leaves half a file.
                    let partial = target.with_extension("partial");
                    let fetched = if file.image {
                        api.download_image(&workspace, &file.id).and_then(|bytes| {
                            std::fs::write(&partial, bytes).map_err(|error| error.to_string())
                        })
                    } else {
                        std::fs::File::create(&partial)
                            .map_err(|error| error.to_string())
                            .and_then(|mut out| {
                                api.download_file(&workspace, &file.id, &mut out).map(drop)
                            })
                    };
                    if let Err(problem) = fetched {
                        let _ = std::fs::remove_file(&partial);
                        return Err(problem);
                    }
                    std::fs::rename(&partial, &target).map_err(|error| error.to_string())?;
                    Ok(format!("Saved {} to {}", file.name, target.display()))
                })();
                let _ = reply.send(saved);
            })
            .detach();
    }

    /// Shares a file from the agent's folder in its conversation, as a
    /// message of its own, answering once the server has it. Only from its
    /// folder, so nothing else on this computer can be sent, and not what
    /// another of its conversations got.
    fn share_file(
        &mut self,
        token: &str,
        path: &str,
        text: &str,
        reply: std::sync::mpsc::Sender<Result<String, String>>,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.tool_sessions.get(token) else {
            let _ = reply.send(Err("That conversation is over.".to_string()));
            return;
        };
        if !self.connected {
            let _ = reply.send(Err(
                "yaklet isn't connected just now. Try again in a moment.".to_string(),
            ));
            return;
        }
        let folder = session.folder.clone();
        let wanted = std::path::Path::new(path);
        let wanted = if wanted.is_absolute() {
            wanted.to_path_buf()
        } else {
            folder.join(wanted)
        };
        // Followed through any link, it must still be in the folder, and
        // if it's an attachment, this conversation's.
        let attachments = folder.join("attachments");
        let inside = match (
            folder.canonicalize(),
            wanted.canonicalize(),
            attachments.canonicalize(),
            session.attachments.canonicalize(),
        ) {
            (Ok(folder), Ok(real), attachments, own)
                if real.starts_with(&folder)
                    && real.is_file()
                    && (attachments.is_err()
                        || !real.starts_with(attachments.as_ref().unwrap_or(&folder))
                        || own.as_ref().is_ok_and(|own| real.starts_with(own))) =>
            {
                real
            }
            (_, Err(_), _, _) => {
                let _ = reply.send(Err(format!("There’s no file at {}.", wanted.display())));
                return;
            }
            _ => {
                let _ = reply.send(Err(format!(
                    "Only files in your folder, {}, can be shared, and not what another \
                     conversation got.",
                    folder.display()
                )));
                return;
            }
        };
        let (agent_id, channel_id, thread) = (
            session.agent_id.clone(),
            session.channel_id.clone(),
            session.thread,
        );
        // Nothing in the vault is posted.
        let text = self.agent_host.read(cx).redact(text.trim());
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        let upload_channel = channel_id.clone();
        cx.spawn(async move |this, cx| {
            let uploaded = cx
                .background_executor()
                .spawn(async move {
                    // A copy of what's there now, so the file can't be
                    // swapped for another between checking and sending.
                    let copy = agent_tools::copy_to_share(&inside)?;
                    let progress = api::Progress::default();
                    let sent = if files::is_image(&copy.path)
                        && let Ok(upload) = images::from_path(&copy.path)
                    {
                        api.upload_image(&workspace, &upload_channel, &upload, progress)
                            .map(|image| (Some(image.id), None, upload.name))
                    } else {
                        let checked = files::check(&copy.path)?;
                        api.upload_file(
                            &workspace,
                            &upload_channel,
                            api::FileUpload {
                                path: &checked.path,
                                name: &checked.name,
                                content_type: files::content_type(&checked.name),
                                preview_id: None,
                            },
                            progress,
                        )
                        .map(|file| (None, Some(file.id), checked.name))
                    };
                    drop(copy);
                    sent
                })
                .await;
            this.update(cx, |chat, cx| match uploaded {
                Ok((image, file, name)) => {
                    chat.sends += 1;
                    let client_id = format!("agent-share-{}-{}", now_ms(), chat.sends);
                    let _ = chat.outgoing.try_send(ClientMsg::Send {
                        channel_id,
                        body: text,
                        image_ids: image.into_iter().collect(),
                        file_ids: file.into_iter().collect(),
                        client_id: Some(client_id.clone()),
                        parent_id: thread,
                        agent_id: Some(agent_id),
                        work: Some(Work {
                            state: WorkState::Done,
                            steps: Vec::new(),
                            asking: None,
                            note: None,
                        }),
                    });
                    // Answered as the server says it has it, or not.
                    let _ = name;
                    chat.tool_shares.insert(client_id.clone(), reply);
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_secs(30))
                            .await;
                        this.update(cx, |chat, _| {
                            if let Some(reply) = chat.tool_shares.remove(&client_id) {
                                let _ =
                                    reply
                                        .send(Err("The server didn’t say whether it was shared."
                                            .to_string()));
                            }
                        })
                        .ok();
                    })
                    .detach();
                }
                Err(problem) => {
                    let _ = reply.send(Err(format!("It couldn’t be shared: {problem}")));
                }
            })
            .ok();
        })
        .detach();
    }

    /// Tells its owner what one of their agents did, if they aren't
    /// looking at it: finished, or asking permission.
    fn agent_heads_up(&mut self, heads_up: &HeadsUp) {
        if self.looking_at(&heads_up.channel_id) || self.paused() {
            return;
        }
        let Some(thread) = self.thread(&heads_up.channel_id) else {
            return;
        };
        notify::show(Notice {
            to: &thread,
            message_id: heads_up.message_id,
            title: heads_up.title.clone(),
            body: heads_up.body.clone(),
        });
    }

    /// Starts the form for adding an agent afresh, and looks for which
    /// kinds are installed, choosing the first.
    fn start_adding_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.agent_runtime = None;
        self.agent_folder = None;
        self.installed = None;
        self.agent_name_input.update(cx, |input, cx| {
            input.take_text(window, cx);
        });
        window.focus(&self.agent_name_input.focus_handle(cx), cx);
        cx.spawn_in(window, async move |this, cx| {
            let installed = cx
                .background_executor()
                .spawn(async { agents::installed() })
                .await;
            this.update_in(cx, |chat, window, cx| {
                let first = installed.iter().find(|(_, here)| *here).map(|(id, _)| *id);
                chat.installed = Some(installed);
                // Not if the form's gone, as the box is the edit pane's too.
                if chat.pane == Pane::NewAgent
                    && chat.agent_runtime.is_none()
                    && let Some(first) = first
                {
                    chat.choose_runtime(first, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Chooses a kind of agent to add, naming it after that kind unless a
    /// name of your own is typed.
    fn choose_runtime(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.agent_runtime = Some(id);
        let typed = self.agent_name_input.read(cx).text().trim().to_string();
        let defaults: Vec<String> = agents::RUNTIMES
            .iter()
            .flat_map(|runtime| self.agent_names(runtime))
            .collect();
        if typed.is_empty() || defaults.contains(&typed) {
            let name = agents::runtime(id)
                .and_then(|runtime| {
                    self.agent_names(runtime)
                        .into_iter()
                        .find(|name| !self.name_clashes(name))
                })
                .unwrap_or_default();
            self.agent_name_input
                .update(cx, |input, cx| input.set_text(name, window, cx));
        }
        cx.notify();
    }

    /// Names an agent of this kind could have, best first: "Claude", then
    /// "Ana's Claude", then "Claude 2" and on.
    fn agent_names(&self, runtime: &agents::Runtime) -> Vec<String> {
        let short = runtime.short;
        let first_name = self
            .me
            .as_deref()
            .map(|me| self.name(me))
            .and_then(|name| name.split_whitespace().next().map(str::to_string))
            .unwrap_or_default();
        let mut names = vec![short.to_string()];
        if !first_name.is_empty() {
            names.push(format!("{first_name}’s {short}"));
        }
        names.extend((2..=9).map(|n| format!("{short} {n}")));
        names
    }

    /// Whether an agent couldn't be called `name`, as the server says: a
    /// mention of it could reach someone else, even someone removed who
    /// could be invited back, but not a removed agent or app, nor someone
    /// from another organization.
    fn name_clashes(&self, name: &str) -> bool {
        name.chars().count() > MAX_NAME_CHARS
            || self.people.iter().any(|(id, known)| {
                let profile = self.profiles.get(id);
                let bot =
                    profile.is_some_and(|profile| profile.agent.is_some() || profile.app.is_some());
                let external = profile.is_some_and(|profile| profile.external.is_some());
                let mine = self.me.as_deref() == Some(id.as_str());
                !(self.is_removed(id) && bot)
                    && !external
                    && yaklet_protocol::name_mixes_up(name, known, mine, bot)
            })
    }

    /// Adds the agent the form describes, to run on this computer, and
    /// opens a conversation with it.
    fn add_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(runtime) = self.agent_runtime else {
            self.problem = Some("Choose which agent to add.".to_string());
            cx.notify();
            return;
        };
        let name = self.agent_name_input.read(cx).text().trim().to_string();
        if name.is_empty() {
            self.problem = Some("Give it a name, to mention it by.".to_string());
            cx.notify();
            return;
        }
        if name.chars().count() > MAX_NAME_CHARS {
            self.problem = Some(format!("A name can be up to {MAX_NAME_CHARS} characters."));
            cx.notify();
            return;
        }
        self.run(
            window,
            cx,
            move |api, workspace| api.create_agent(&workspace, &name, runtime),
            move |chat, agent, window, cx| {
                let folder = chat
                    .agent_folder
                    .take()
                    .unwrap_or_else(|| agents::default_folder(&chat.workspace_id, &agent.name));
                agents::remember(agents::Hosted {
                    server: chat.api.base().to_string(),
                    workspace: chat.workspace_id.clone(),
                    agent_id: agent.user_id.clone(),
                    runtime: runtime.to_string(),
                    folder: Some(folder),
                    chosen: Default::default(),
                    offered: Vec::new(),
                });
                chat.local_agents.insert(agent.user_id.clone());
                let id = agent.user_id.clone();
                chat.know(agent, window, cx);
                chat.host_agents(cx);
                chat.agent_name_input.update(cx, |input, cx| {
                    input.take_text(window, cx);
                });
                chat.open_agent(id, window, cx);
            },
        );
    }

    /// Opens your conversation with one of your agents.
    fn open_agent(&mut self, agent_id: String, window: &mut Window, cx: &mut Context<Self>) {
        match self.agent_conversation(&agent_id) {
            Some(channel_id) => {
                self.show(Pane::Messages, window, cx);
                self.select(channel_id, window, cx);
            }
            None => self.open_direct(vec![agent_id], window, cx),
        }
    }

    /// Your direct message with an agent of yours, if you've started one.
    fn agent_conversation(&self, agent_id: &str) -> Option<String> {
        let me = self.me.as_deref()?;
        self.channels
            .iter()
            .find(|channel| {
                channel.kind == ChannelKind::Direct
                    && !Self::is_group(channel)
                    && channel.member_ids.iter().any(|id| id == agent_id)
                    && channel.member_ids.iter().any(|id| id == me)
            })
            .map(|channel| channel.id.clone())
    }

    /// Removes an agent: yours, or anyone's as an owner or admin.
    fn remove_agent(&mut self, agent_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            {
                let agent_id = agent_id.clone();
                move |api, workspace| api.remove_agent(&workspace, &agent_id)
            },
            move |chat, (), window, cx| {
                // The server says so to everyone; this computer stops now.
                agents::forget(chat.api.base(), &agent_id);
                chat.local_agents.remove(&agent_id);
                chat.removing_agent = None;
                chat.host_agents(cx);
                chat.close_profile(window, cx);
            },
        );
    }

    /// Opens an agent of yours for renaming and a new picture.
    fn edit_agent(&mut self, agent_id: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ai.agents {
            return;
        }
        self.close_profile(window, cx);
        let name = self.name(&agent_id);
        self.want_large(&agent_id, window, cx);
        self.agent_folder = None;
        self.editing_agent = Some(agent_id);
        self.show(Pane::EditAgent, window, cx);
        self.agent_name_input
            .update(cx, |input, cx| input.set_text(name, window, cx));
        self.model_filter_input.update(cx, |input, cx| {
            input.take_text(window, cx);
        });
        window.focus(&self.agent_name_input.focus_handle(cx), cx);
    }

    /// Saves the new name of the agent being edited, if it has one.
    fn save_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent_id) = self.editing_agent.clone() else {
            return;
        };
        let name = self.agent_name_input.read(cx).text().trim().to_string();
        if name.is_empty() {
            self.problem = Some("Give it a name, to mention it by.".to_string());
            cx.notify();
            return;
        }
        if name.chars().count() > MAX_NAME_CHARS {
            self.problem = Some(format!("A name can be up to {MAX_NAME_CHARS} characters."));
            cx.notify();
            return;
        }
        // A new folder is for its next conversation.
        if let Some(folder) = self.agent_folder.take() {
            agents::set_folder(self.api.base(), &agent_id, folder);
            self.reload_hosted();
            self.run_agents(cx);
        }
        if name == self.name(&agent_id) {
            self.open_agent(agent_id, window, cx);
            return;
        }
        self.run(
            window,
            cx,
            {
                let agent_id = agent_id.clone();
                move |api, workspace| {
                    let update = UpdateAgent {
                        name: Some(name),
                        ..UpdateAgent::default()
                    };
                    api.update_agent(&workspace, &agent_id, &update)
                }
            },
            move |chat, agent, window, cx| {
                chat.know(agent, window, cx);
                chat.open_agent(agent_id, window, cx);
            },
        );
    }

    /// Asks for the folder the agent being added or edited works in.
    fn choose_agent_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(folder) = paths.into_iter().next()
            {
                this.update(cx, |chat, cx| {
                    chat.agent_folder = Some(folder);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Where an agent works, and a way to change it, on the forms.
    fn folder_field(&self, folder: &std::path::Path, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(label("Works in"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_family("Menlo")
                            .text_size(px(13.))
                            .child(agents::shown_path(folder)),
                    )
                    .child(link_button("agent-folder", "Change…").on_click(
                        cx.listener(|chat, _, window, cx| chat.choose_agent_folder(window, cx)),
                    )),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child("The folder it reads and changes files in, on this computer."),
            )
    }

    // --- Sites ---

    /// Fetches what's deployed: what the server read lately, or with
    /// `fresh`, what it reads now.
    fn load_sites(&mut self, fresh: bool, cx: &mut Context<Self>) {
        self.sites_loading = true;
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move { api.sites(&workspace, fresh) })
                .await;
            this.update(cx, |chat, cx| {
                chat.sites_loading = false;
                match fetched {
                    Ok(sites) => chat.sites = Some(sites),
                    Err(problem) => chat.problem = Some(problem),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Opens the agent's answer a site came from.
    fn open_site_from(&mut self, from: SiteFrom, window: &mut Window, cx: &mut Context<Self>) {
        if self.channel(&from.channel_id).is_none() {
            return;
        }
        self.show(Pane::Messages, window, cx);
        match from.parent_id {
            Some(parent_id) => {
                self.jump_to(from.channel_id, parent_id, window, cx);
                self.open_thread_panel(parent_id, Some(from.message_id), window, cx);
            }
            None => self.jump_to(from.channel_id, from.message_id, window, cx),
        }
    }

    /// What's deployed in the company's Cloudflare account, each with where
    /// it's served and the answer it came from.
    fn render_sites(&self, cx: &mut Context<Self>) -> AnyElement {
        let when = |ms: i64| local(ms).strftime("%b %-d, %-I:%M %p").to_string();
        let mut pane = self.pane_in_integrations("Sites", cx).child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .text_color(rgb(INK_SOFT))
                .child(
                    match self.sites.as_ref().and_then(|sites| sites.account.clone()) {
                        Some(account) => {
                            format!(
                                "What’s deployed in your company’s Cloudflare account, {account}."
                            )
                        }
                        None => "What’s deployed in your company’s Cloudflare account.".to_string(),
                    },
                )
                .child(
                    link_button(
                        "refresh-sites",
                        if self.sites_loading {
                            "Looking…"
                        } else {
                            "Look again"
                        },
                    )
                    .on_click(cx.listener(|chat, _, _, cx| {
                        if !chat.sites_loading {
                            chat.load_sites(true, cx);
                            cx.notify();
                        }
                    })),
                ),
        );
        let Some(sites) = &self.sites else {
            return pane
                .child(div().text_color(rgb(INK_SOFT)).child("Asking Cloudflare…"))
                .children(self.problem_note())
                .into_any_element();
        };
        if let Some(problem) = &sites.problem {
            pane = pane.child(
                div()
                    .max_w(px(560.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(8.))
                    .bg(rgb(SIDEBAR))
                    .child(problem.clone()),
            );
        }
        if sites.sites.is_empty() && sites.problem.is_none() {
            pane = pane.child(
                div()
                    .text_color(rgb(INK_SOFT))
                    .child("Nothing’s deployed yet."),
            );
        }
        let rows = sites.sites.iter().enumerate().map(|(n, site)| {
            let kind = if site.kind == "pages" {
                "Pages"
            } else {
                "Worker"
            };
            let links = site.urls.iter().enumerate().map(|(u, url)| {
                let open = url.clone();
                link_button(
                    ElementId::Name(format!("site-{n}-{u}").into()),
                    url.trim_start_matches("https://").to_string(),
                )
                .on_click(move |_, _, cx| cx.open_url(&open))
            });
            // Only where this app can open it.
            let from = site.from.clone().and_then(|from| {
                let place = self.channel(&from.channel_id).map(|channel| {
                    if channel.kind == ChannelKind::Direct {
                        "a direct message".to_string()
                    } else {
                        format!("#{}", channel.name)
                    }
                })?;
                Some(
                    link_button(
                        ElementId::Name(format!("site-from-{n}").into()),
                        format!("from {}’s answer in {place}", self.name(&from.agent_id)),
                    )
                    .on_click(cx.listener(move |chat, _, window, cx| {
                        chat.open_site_from(from.clone(), window, cx)
                    })),
                )
            });
            div()
                .py(px(9.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .border_b_1()
                .border_color(rgb(LINE))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(site.name.clone()),
                        )
                        .child(
                            div()
                                .px(px(6.))
                                .rounded(px(4.))
                                .bg(rgb(SIDEBAR_PRESSED))
                                .text_size(px(11.))
                                .text_color(rgb(INK_SOFT))
                                .child(kind),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(12.))
                        .children(links)
                        .when(site.urls.is_empty(), |row| {
                            row.text_color(rgb(INK_SOFT)).child("No address of its own")
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .children(
                            site.updated_at_ms
                                .map(|at| div().child(format!("Deployed {}", when(at)))),
                        )
                        .when_some(from, |line, from| line.child("·").child(from)),
                )
        });
        pane = pane.child(
            div()
                .w_full()
                .max_w(px(620.))
                .flex()
                .flex_col()
                .children(rows),
        );
        pane.children(self.problem_note())
            .id("sites-pane")
            .min_h_0()
            .overflow_y_scroll()
            .into_any_element()
    }

    // --- Talking instead of typing ---

    /// Where a box is writing just now: the channel, or the thread.
    fn said_in(&self, into: Writing) -> Option<Said> {
        match into {
            Writing::Message => self.selected.clone().map(Said::Channel),
            Writing::Reply => self.thread.as_ref().map(|thread| Said::Thread {
                channel_id: thread.channel_id.clone(),
                parent_id: thread.parent_id,
            }),
        }
    }

    fn talk(&mut self, into: Writing, talk: &Talk, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ai.voice && matches!(talk, Talk::Start) {
            return;
        }
        // Only the box that's listening stops it.
        let mine = self
            .listening
            .as_ref()
            .is_some_and(|(listening, _, _)| *listening == into);
        match talk {
            Talk::Start => self.start_listening(into, window, cx),
            Talk::Stop if mine => self.stop_listening(window, cx),
            Talk::Cancel if mine => self.cancel_listening(cx),
            Talk::Send if mine => self.send_voice_message(window, cx),
            _ => {}
        }
    }

    /// The mic button: talking until it's pressed again. While the other
    /// box is listening, it does nothing.
    fn toggle_listening(&mut self, into: Writing, window: &mut Window, cx: &mut Context<Self>) {
        match &self.listening {
            Some((listening, _, _)) if *listening == into => self.stop_listening(window, cx),
            Some(_) => {}
            None => self.start_listening(into, window, cx),
        }
    }

    /// Whether what's said is being recorded for `into`.
    fn listening_into(&self, into: Writing) -> bool {
        self.listening
            .as_ref()
            .is_some_and(|(listening, _, _)| *listening == into)
    }

    /// Starts recording what's said for `into`, once the speech model's
    /// here; until then, asks to download it.
    fn start_listening(&mut self, into: Writing, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice_sending.is_some() && self.listening.is_none() {
            self.voice_note = Some((
                into,
                "One moment: your voice message is still sending.".to_string(),
            ));
            cx.notify();
            return;
        }
        if self.listening.is_some() || self.voice_writing.is_some() || self.voice_sending.is_some()
        {
            return;
        }
        let Some(said) = self.said_in(into) else {
            return;
        };
        self.voice_note = None;
        if self.voice_downloading.is_some() {
            return;
        }
        if !voice::model_ready() {
            self.voice_asking = Some(into);
            cx.notify();
            return;
        }
        match voice::Recording::start() {
            Ok(recording) => {
                self.listening = Some((into, said, recording));
                // Loaded while it's being talked to, it's ready when it's let go.
                voice::used();
                cx.background_executor()
                    .spawn(async move {
                        voice::preload();
                    })
                    .detach();
                // How loud and how long, as it goes; it stops at the most,
                // or if the microphone stops.
                cx.spawn_in(window, async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(100))
                            .await;
                        let going = this
                            .update_in(cx, |chat, window, cx| {
                                let (seconds, failed) = match &chat.listening {
                                    Some((_, _, recording)) => {
                                        (recording.seconds(), recording.failure())
                                    }
                                    None => return false,
                                };
                                if let Some(failed) = failed {
                                    chat.listening = None;
                                    chat.voice_note = Some((into, failed));
                                    chat.keep_transcriber_a_while(cx);
                                    cx.notify();
                                    return false;
                                }
                                if seconds >= voice::MAX_SECONDS {
                                    chat.stop_listening(window, cx);
                                    return false;
                                }
                                cx.notify();
                                true
                            })
                            .unwrap_or(false);
                        if !going {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(problem) => self.voice_note = Some((into, problem)),
        }
        cx.notify();
    }

    /// Stops recording, and puts what was said where it was said, written
    /// down by Whisper on this computer: in its box if that's still open
    /// there, otherwise in that channel's or thread's draft.
    fn stop_listening(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((into, said, recording)) = self.listening.take() else {
            return;
        };
        let heard = recording.finish();
        self.voice_writing = Some(into);
        cx.spawn_in(window, async move |this, cx| {
            let zeros = voice::all_zeros(&heard);
            let written = cx
                .background_executor()
                .spawn(async move { voice::transcribe(&heard) })
                .await;
            this.update_in(cx, |chat, window, cx| {
                chat.voice_writing = None;
                match written {
                    Ok(text) if text.is_empty() => {
                        chat.voice_note = Some((
                            into,
                            if zeros {
                                "Nothing was heard. If yaklet isn’t allowed to use the \
                                 microphone, allow it in System Settings, under Privacy & \
                                 Security, then Microphone."
                                    .to_string()
                            } else {
                                "Nothing was heard.".to_string()
                            },
                        ));
                    }
                    Ok(text) => chat.put_what_was_said(into, &said, &text, window, cx),
                    Err(problem) => {
                        // Damaged and removed: it's downloaded again.
                        if problem == voice::DAMAGED {
                            chat.voice_asking = Some(into);
                        }
                        chat.voice_note = Some((into, problem));
                    }
                }
                chat.keep_transcriber_a_while(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Puts what was said where it was said.
    fn put_what_was_said(
        &mut self,
        into: Writing,
        said: &Said,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.said_in(into).as_ref() == Some(said) {
            let input = self.writing_box(into).clone();
            input.update(cx, |input, cx| input.insert_spaced(text, window, cx));
            // Back to the box, unless something else has been chosen since.
            if window.focused(cx).is_none() {
                window.focus(&input.focus_handle(cx), cx);
            }
            return;
        }
        let joined = |draft: Option<String>| match draft.filter(|draft| !draft.trim().is_empty()) {
            Some(draft) => format!("{} {text}", draft.trim_end()),
            None => text.to_string(),
        };
        match said {
            Said::Channel(channel_id) => {
                let draft = joined(self.drafts.remove(channel_id));
                self.drafts.insert(channel_id.clone(), draft);
            }
            // Deleted meanwhile: to its channel, as a deleted thread's
            // draft does.
            Said::Thread {
                channel_id,
                parent_id,
            } if self.gone.contains(parent_id) => {
                self.put_in_channel_box(
                    channel_id,
                    text,
                    "What you were replying to was deleted, so what you said is here.",
                    window,
                    cx,
                );
            }
            Said::Thread { parent_id, .. } => {
                let draft = joined(self.reply_drafts.remove(parent_id));
                self.reply_drafts.insert(*parent_id, draft);
            }
        }
    }

    /// Stops recording, and sends it as it is: a voice message, where it was
    /// said, with what Whisper wrote down as its text. If it can't be sent,
    /// what was said goes where it was said, as text, so nothing's lost.
    fn send_voice_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((into, said, recording)) = self.listening.take() else {
            return;
        };
        let heard = recording.finish();
        self.voice_sending = Some(into);
        self.voice_sends += 1;
        let upload_channel = match &said {
            Said::Channel(channel_id) | Said::Thread { channel_id, .. } => channel_id.clone(),
        };
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let sent = cx
                .background_executor()
                .spawn(async move {
                    let text = voice::transcribe(&heard).map_err(|problem| (None, problem))?;
                    if text.is_empty() {
                        return Err((None, "Nothing was heard, so nothing was sent.".to_string()));
                    }
                    let text = within_body(&text);
                    // A name of its own, readable only by you, and gone
                    // when this is, however it ends.
                    let wav = tempfile::Builder::new()
                        .prefix("yaklet-voice-")
                        .suffix(".wav")
                        .tempfile()
                        .map_err(|error| (Some(text.clone()), error.to_string()))?;
                    voice::write_wav(&heard, wav.path())
                        .map_err(|problem| (Some(text.clone()), problem))?;
                    let uploaded = api.upload_file(
                        &workspace,
                        &upload_channel,
                        api::FileUpload {
                            path: wav.path(),
                            name: voice::VOICE_FILE,
                            content_type: "audio/wav",
                            preview_id: None,
                        },
                        api::Progress::default(),
                    );
                    match uploaded {
                        Ok(file) => Ok((text, file)),
                        Err(problem) => Err((Some(text), problem)),
                    }
                })
                .await;
            this.update_in(cx, |chat, window, cx| {
                chat.voice_sending = None;
                match sent {
                    Ok((text, file)) => {
                        chat.post_voice_message(into, &said, text, file, window, cx)
                    }
                    Err((Some(text), problem)) => {
                        chat.put_what_was_said(into, &said, &text, window, cx);
                        chat.voice_note = Some((
                            into,
                            format!(
                                "Your voice message couldn’t be sent, so what you said is \
                                 there as text. {problem}"
                            ),
                        ));
                    }
                    Err((None, problem)) => {
                        // Damaged and removed: it's downloaded again.
                        if problem == voice::DAMAGED {
                            chat.voice_asking = Some(into);
                        }
                        chat.voice_note = Some((into, problem));
                    }
                }
                chat.keep_transcriber_a_while(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Sends a voice message whose file is uploaded, kept as any message is
    /// until the server has it, so that if it's refused or the connection
    /// drops it's put back in its box.
    fn post_voice_message(
        &mut self,
        into: Writing,
        said: &Said,
        text: String,
        file: FileInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (channel_id, parent_id) = match said {
            Said::Channel(channel_id) => (channel_id.clone(), None),
            Said::Thread {
                channel_id,
                parent_id,
            } => (channel_id.clone(), Some(*parent_id)),
        };
        // Deleted while it was written down: what was said goes to its
        // channel's box, as a deleted thread's draft does.
        if parent_id.is_some_and(|parent| self.gone.contains(&parent)) || !self.connected {
            self.put_what_was_said(into, said, &text, window, cx);
            if !self.connected {
                self.voice_note = Some((
                    into,
                    "You’re offline, so what you said is there as text.".to_string(),
                ));
            }
            return;
        }
        // From among the messages around a search result: back to the
        // newest, which it joins.
        if parent_id.is_none()
            && self.short_of_newest(&channel_id)
            && self.selected.as_ref() == Some(&channel_id)
        {
            self.jump_to_present(cx);
        }
        self.sends += 1;
        let client_id = format!("voice-{}-{}", now_ms(), self.sends);
        let key = self.next_attachment;
        self.next_attachment += 1;
        self.unconfirmed.push(Unconfirmed {
            client_id: client_id.clone(),
            channel_id: channel_id.clone(),
            body: text.clone(),
            attachments: vec![Attachment {
                key,
                name: file.name.clone(),
                file: true,
                sorted: true,
                thumbnail: None,
                size: file.size,
                progress: api::Progress::default(),
                uploaded: Some(Uploaded::File(file.clone())),
            }],
            parent_id,
        });
        let _ = self.outgoing.try_send(ClientMsg::Send {
            channel_id,
            body: text,
            image_ids: Vec::new(),
            file_ids: vec![file.id],
            client_id: Some(client_id),
            parent_id,
            agent_id: None,
            work: None,
        });
    }

    // --- Playing sounds ---

    /// Plays a sound file in a message, or pauses it if it's playing:
    /// fetched first, the first time.
    fn toggle_sound(&mut self, file: &FileInfo, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(playing) = &self.playing
            && playing.file_id == file.id
            && !playing.finished()
        {
            playing.toggle();
            // Paused, nothing moves, so nothing's redrawn.
            if !playing.paused() {
                self.tick_sound(window, cx);
            }
            cx.notify();
            return;
        }
        self.playing = None;
        self.wanted_sound = Some(file.id.clone());
        if let Some(bytes) = self.sounds.get(&file.id).cloned() {
            self.play_sound(file.id.clone(), bytes, window, cx);
            return;
        }
        if !self.fetching_sounds.insert(file.id.clone()) {
            return;
        }
        let (api, workspace, id) = (self.api.clone(), self.workspace_id.clone(), file.id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let fetch_id = id.clone();
            let fetched = cx
                .background_executor()
                .spawn(async move {
                    let mut bytes = Vec::new();
                    api.download_file(&workspace, &fetch_id, &mut bytes)
                        .map(|_| bytes)
                })
                .await;
            this.update_in(cx, |chat, window, cx| {
                chat.fetching_sounds.remove(&id);
                match fetched {
                    Ok(bytes) => {
                        let bytes = Arc::new(bytes);
                        chat.keep_sound(&id, bytes.clone());
                        // Unless another's been asked for since.
                        if chat.wanted_sound.as_ref() == Some(&id) {
                            chat.play_sound(id.clone(), bytes, window, cx);
                        }
                    }
                    Err(problem) => chat.problem = Some(problem),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Keeps a fetched sound for playing again: those fetched longest ago
    /// go once together they're more than [`SOUND_BYTES_KEPT`].
    fn keep_sound(&mut self, id: &str, bytes: Arc<Vec<u8>>) {
        if self.sounds.insert(id.to_string(), bytes).is_none() {
            self.sounds_kept.push_back(id.to_string());
        }
        let mut kept: usize = self.sounds.values().map(|bytes| bytes.len()).sum();
        while kept > SOUND_BYTES_KEPT && self.sounds_kept.len() > 1 {
            let Some(oldest) = self.sounds_kept.pop_front() else {
                break;
            };
            kept -= self.sounds.remove(&oldest).map_or(0, |bytes| bytes.len());
        }
    }

    /// Reads a fetched sound, off the main thread, and plays it from the
    /// start, showing how far it's got. One that can't be read shows as a
    /// file from then on.
    fn play_sound(
        &mut self,
        id: String,
        bytes: Arc<Vec<u8>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fetching_sounds.insert(id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { voice::read_sound(bytes) })
                .await;
            this.update_in(cx, |chat, window, cx| {
                chat.fetching_sounds.remove(&id);
                // Another's been asked for meanwhile.
                if chat.wanted_sound.as_ref() != Some(&id) {
                    cx.notify();
                    return;
                }
                let started = read.and_then(|sound| {
                    voice::Playing::start(&id, sound, chat.play_speed).map_err(|problem| {
                        // The sound's fine; the speakers aren't.
                        chat.problem = Some(problem);
                        String::new()
                    })
                });
                match started {
                    Ok(playing) => {
                        chat.playing = Some(playing);
                        chat.tick_sound(window, cx);
                    }
                    Err(problem) if problem.is_empty() => {}
                    Err(problem) => {
                        chat.unplayable.insert(id.clone());
                        chat.problem = Some(problem);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Redraws the sound playing ten times a second, so its card shows how
    /// far it's got, until it's paused, stopped or done.
    fn tick_sound(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sound_ticks += 1;
        let tick = self.sound_ticks;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let going = this
                    .update(cx, |chat, cx| {
                        if chat.sound_ticks != tick {
                            return false;
                        }
                        let Some(playing) = &chat.playing else {
                            return false;
                        };
                        // Played to the end: back to the start, stopped.
                        if playing.finished() {
                            chat.playing = None;
                            cx.notify();
                            return false;
                        }
                        cx.notify();
                        !playing.paused()
                    })
                    .unwrap_or(false);
                if !going {
                    break;
                }
            }
        })
        .detach();
    }

    /// Stops any sound playing, or about to.
    fn stop_sound(&mut self) {
        self.playing = None;
        self.wanted_sound = None;
    }

    /// Plays sounds faster, round from 1× to 1.5× to 2×.
    fn next_speed(&mut self, cx: &mut Context<Self>) {
        self.play_speed = match self.play_speed {
            speed if speed < 1.25 => 1.5,
            speed if speed < 1.75 => 2.0,
            _ => 1.0,
        };
        if let Some(playing) = &self.playing {
            playing.set_speed(self.play_speed);
        }
        cx.notify();
    }

    /// A sound in a message: play or pause, how far it's got, how long it
    /// is, how fast, and saving it.
    fn sound_card(&self, file: &FileInfo, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let playing = self
            .playing
            .as_ref()
            .filter(|playing| playing.file_id == file.id);
        let on = playing.is_some_and(|playing| !playing.paused());
        let fetching = self.fetching_sounds.contains(&file.id);
        let length = playing
            .and_then(voice::Playing::length)
            .or_else(|| voice::voice_length(&file.name, &file.content_type, file.size));
        let at = playing.map(voice::Playing::position).unwrap_or_default();
        let fraction = length
            .filter(|length| !length.is_zero())
            .map(|length| (at.as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0))
            .unwrap_or(0.0);
        let clock = |time: Duration| {
            let seconds = time.as_secs();
            format!("{}:{:02}", seconds / 60, seconds % 60)
        };
        let time = match (playing, length) {
            (Some(_), Some(length)) => format!("{} / {}", clock(at), clock(length)),
            (None, Some(length)) => clock(length),
            (Some(_), None) => clock(at),
            (None, None) => human_size(file.size),
        };
        let voice_message = file.name == voice::VOICE_FILE;
        let (toggle, save) = (file.clone(), file.clone());
        div()
            .id(ElementId::Name(format!("sound-{}", file.id).into()))
            .w(px(320.))
            .max_w_full()
            .px(px(10.))
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(PAPER))
            .when(selected, |card| card.bg(rgba(SELECTION)))
            .child(
                div()
                    .id(ElementId::Name(format!("play-{}", file.id).into()))
                    .size(px(32.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgb(BLUE))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(BLUE_DEEP)))
                    .tooltip(move |_, cx| Tip::view(if on { "Pause" } else { "Play" }.into(), cx))
                    .on_click(cx.listener(move |chat, _, window, cx| {
                        chat.toggle_sound(&toggle, window, cx)
                    }))
                    .child(icon(if on { "pause" } else { "play" }, 14.).text_color(rgb(PAPER))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    // Cut in its middle, as the end tells files apart.
                    .child(
                        div()
                            .truncate()
                            .text_ellipsis_middle()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if voice_message {
                                "Voice message".to_string()
                            } else {
                                file.name.clone()
                            }),
                    )
                    .child(
                        div().h(px(4.)).rounded(px(2.)).bg(rgb(LINE)).child(
                            div()
                                .h_full()
                                .rounded(px(2.))
                                .bg(rgb(BLUE))
                                .w(relative(fraction)),
                        ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child(if fetching {
                                "Getting it ready…".to_string()
                            } else {
                                time
                            }),
                    ),
            )
            .child(
                div()
                    .id(ElementId::Name(format!("speed-{}", file.id).into()))
                    .flex_none()
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(px(6.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK_SOFT))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(BLUE_TINT)))
                    .tooltip(|_, cx| Tip::view("How fast sounds play".into(), cx))
                    .on_click(cx.listener(|chat, _, _, cx| chat.next_speed(cx)))
                    .child(match self.play_speed {
                        speed if speed < 1.25 => "1×",
                        speed if speed < 1.75 => "1.5×",
                        _ => "2×",
                    }),
            )
            .child(
                div()
                    .id(ElementId::Name(format!("save-sound-{}", file.id).into()))
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .hover(|style| style.bg(rgb(BLUE_TINT)))
                    .tooltip(|_, cx| Tip::view("Save to Downloads".into(), cx))
                    .on_click(cx.listener(move |chat, _, _, cx| chat.save_file(&save, cx)))
                    .child(icon("download", 16.).text_color(rgb(INK_SOFT))),
            )
            .into_any_element()
    }

    fn cancel_listening(&mut self, cx: &mut Context<Self>) {
        if self.listening.take().is_some() {
            self.keep_transcriber_a_while(cx);
        }
        cx.notify();
    }

    /// Lets Whisper go, and the memory it holds, once it's gone unused for
    /// a while, here or in any other window.
    fn keep_transcriber_a_while(&mut self, _: &mut Context<Self>) {
        voice::let_go_after(TRANSCRIBER_KEPT);
    }

    /// Downloads the speech model, showing how far it's got.
    fn download_speech_model(
        &mut self,
        into: Writing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.voice_asking = None;
        let got = Arc::new(AtomicU64::new(0));
        self.voice_downloading = Some(got.clone());
        let counted = got.clone();
        let download = cx.background_executor().spawn(async move {
            voice::download_model(|so_far| counted.store(so_far, Ordering::Relaxed))
        });
        cx.spawn_in(window, async move |this, cx| {
            let mut download = std::pin::pin!(download);
            let result = loop {
                let tick = cx.background_executor().timer(Duration::from_millis(250));
                match futures_util::future::select(download.as_mut(), std::pin::pin!(tick)).await {
                    futures_util::future::Either::Left((result, _)) => break result,
                    futures_util::future::Either::Right(_) => {
                        if this.update(cx, |_, cx| cx.notify()).is_err() {
                            return;
                        }
                    }
                }
            };
            this.update(cx, |chat, cx| {
                chat.voice_downloading = None;
                chat.voice_note = Some((
                    into,
                    match result {
                        Ok(()) => "Ready: hold Space in an empty box, or press the mic, and talk."
                            .to_string(),
                        Err(problem) => problem,
                    },
                ));
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The mic button beside a box: on while it's listening.
    fn mic_button(&self, into: Writing, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self
            .listening
            .as_ref()
            .is_some_and(|(listening, _, _)| *listening == into);
        let elsewhere = self.listening.is_some() && !on;
        let id = match into {
            Writing::Message => "talk",
            Writing::Reply => "reply-talk",
        };
        composer_button(id, "mic")
            .when(on, |button| button.bg(rgb(CORAL_WASH)))
            .when(elsewhere, |button| button.opacity(0.4))
            .tooltip(move |_, cx| {
                Tip::view(
                    if on {
                        "Stop, and write down what was said"
                    } else {
                        "Talk instead of typing, or hold Space in an empty box"
                    }
                    .into(),
                    cx,
                )
            })
            .on_click(
                cx.listener(move |chat, _, window, cx| chat.toggle_listening(into, window, cx)),
            )
    }

    /// A box, with what talking into it is doing above it, if anything.
    fn with_voice(&self, into: Writing, composer: Div, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(self.voice_strip(into, cx))
            .child(composer)
            .into_any_element()
    }

    /// What talking into a box is doing: listening, writing it down,
    /// downloading what it needs, or what went wrong.
    fn voice_strip(&self, into: Writing, cx: &mut Context<Self>) -> Option<AnyElement> {
        let strip = || {
            div()
                .px(px(10.))
                .py(px(6.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .text_size(px(13.))
        };
        if let Some((listening, _, recording)) = &self.listening
            && *listening == into
        {
            let seconds = recording.seconds() as u32;
            let level = recording.level().sqrt().clamp(0.05, 1.0);
            return Some(
                strip()
                    .bg(rgb(CORAL_WASH))
                    .child(div().size(px(8.)).rounded_full().bg(rgb(CORAL)))
                    .child(format!("Listening… {}:{:02}", seconds / 60, seconds % 60))
                    .child(
                        div()
                            .w(px(60.))
                            .h(px(4.))
                            .rounded(px(2.))
                            .bg(rgb(LINE))
                            .child(
                                div()
                                    .h_full()
                                    .rounded(px(2.))
                                    .bg(rgb(CORAL))
                                    .w(px(60. * level)),
                            ),
                    )
                    .child(div().flex_1().text_color(rgb(INK_SOFT)).child(
                        "Let go of Space, or press the mic, to write it down; Return, \
                             to send it as a voice message. Esc cancels.",
                    ))
                    .child(link_button("voice-send", "Send as voice message").on_click(
                        cx.listener(|chat, _, window, cx| chat.send_voice_message(window, cx)),
                    ))
                    .child(
                        link_button("voice-cancel", "Cancel")
                            .on_click(cx.listener(|chat, _, _, cx| chat.cancel_listening(cx))),
                    )
                    .into_any_element(),
            );
        }
        if self.voice_sending == Some(into) {
            return Some(
                strip()
                    .bg(rgb(SIDEBAR))
                    .text_color(rgb(INK_SOFT))
                    .child("Sending your voice message…")
                    .into_any_element(),
            );
        }
        if self.voice_writing == Some(into) {
            return Some(
                strip()
                    .bg(rgb(SIDEBAR))
                    .text_color(rgb(INK_SOFT))
                    .child("Writing down what you said, on this computer…")
                    .into_any_element(),
            );
        }
        if let Some(got) = &self.voice_downloading {
            let got = got.load(Ordering::Relaxed);
            let percent = got * 100 / voice::MODEL_BYTES.max(1);
            return Some(
                strip()
                    .bg(rgb(SIDEBAR))
                    .text_color(rgb(INK_SOFT))
                    .child(format!(
                        "Downloading the speech model… {percent}% of {} MB",
                        voice::MODEL_BYTES / 1_000_000
                    ))
                    .into_any_element(),
            );
        }
        if self.voice_asking == Some(into) {
            return Some(
                strip()
                    .bg(rgb(BLUE_WASH))
                    .child(div().flex_1().min_w_0().child(format!(
                        "To write down what you say right here on this computer, yaklet needs \
                         a speech model: {} MB, downloaded once. Nothing you say leaves this \
                         computer, unless you send it as a voice message.",
                        voice::MODEL_BYTES / 1_000_000
                    )))
                    .child(
                        link_button("voice-download", "Download it").on_click(cx.listener(
                            move |chat, _, window, cx| chat.download_speech_model(into, window, cx),
                        )),
                    )
                    .child(
                        link_button("voice-not-now", "Not now").on_click(cx.listener(
                            |chat, _, _, cx| {
                                chat.voice_asking = None;
                                cx.notify();
                            },
                        )),
                    )
                    .into_any_element(),
            );
        }
        if let Some((noted, note)) = &self.voice_note
            && *noted == into
        {
            return Some(
                strip()
                    .bg(rgb(SIDEBAR))
                    .text_color(rgb(INK_SOFT))
                    .child(div().flex_1().min_w_0().child(note.clone()))
                    .child(link_button("voice-note-close", "OK").on_click(cx.listener(
                        |chat, _, _, cx| {
                            chat.voice_note = None;
                            cx.notify();
                        },
                    )))
                    .into_any_element(),
            );
        }
        None
    }

    // --- The vault ---

    /// What each agent of yours may use in the vault: each secret, and when
    /// its value was set, as the server gives them (see `secrets_for`).
    fn agents_vault(&self, secrets: &[Secret]) -> HashMap<String, crate::agent_host::Vault> {
        let manages = self.role.manages_people();
        self.my_agents()
            .into_iter()
            .map(|id| {
                let mut vault: crate::agent_host::Vault = secrets
                    .iter()
                    .filter(|secret| !secret.damaged)
                    .filter(|secret| match &secret.agents {
                        Some(agents) => agents.contains(&id),
                        None => manages,
                    })
                    .map(|secret| (secret.name.clone(), secret.value_set_at_ms))
                    .collect();
                vault.sort();
                (id, vault)
            })
            .collect()
    }

    /// Fetches what's in the vault; changes come as the server tells them.
    fn load_vault(&mut self, cx: &mut Context<Self>) {
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move { api.vault(&workspace) })
                .await;
            this.update(cx, |chat, cx| {
                match fetched {
                    Ok(secrets) => chat.vault = Some(secrets),
                    Err(problem) => chat.problem = Some(problem),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Whether the workspace's agents have web search: tells conversations
    /// already going that their tools changed, if they did.
    /// Which AI features the workspace has on, as the server says: with
    /// agents off, those running here stop; with voice off, listening
    /// stops and holding Space types a space.
    fn set_ai(&mut self, ai: AiFeatures, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.ai, ai);
        if was.agents != ai.agents {
            self.host_agents(cx);
            if !ai.agents && matches!(self.pane, Pane::NewAgent | Pane::EditAgent | Pane::Agents) {
                self.pane = Pane::Messages;
            }
            if !ai.agents && self.integration_open.is_some_and(Self::for_agents) {
                self.integration_open = None;
            }
        }
        if !ai.voice {
            if self.listening.is_some() {
                self.cancel_listening(cx);
            }
            self.voice_asking = None;
            self.voice_note = None;
        }
        for input in [&self.composer, &self.reply_input] {
            input.update(cx, |input, cx| input.set_talks(ai.voice, cx));
        }
        cx.notify();
    }

    fn set_web_flag(&mut self, on: WebToolSet, cx: &mut Context<Self>) {
        if self.web_tools.set(on) {
            // Apply permissions immediately. Notifying a slow bridge can
            // wait for an earlier write, so keep it off the UI thread.
            let web = self.web_tools.clone();
            cx.background_executor()
                .spawn(async move { mcp::tools_changed(&web) })
                .detach();
        }
    }

    /// The clipboard's text, as a secret's value: or what's wrong with it.
    fn clipboard_secret(cx: &gpui::App) -> Result<String, String> {
        let value = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
            .ok_or_else(|| "Copy the secret first: the clipboard has no text.".to_string())?;
        match yaklet_protocol::api::secret_value_problem(&value) {
            Some(problem) => Err(problem),
            None => Ok(value),
        }
    }

    /// Saves the clipboard's text as a secret's value: a new one, named in
    /// the form, or with `replacing`, a new value for that one, whose note
    /// and agents stay as they are. The value is never shown, and once
    /// it's saved, it's off the clipboard.
    fn save_secret(
        &mut self,
        replacing: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.vault_replacing = None;
        let value = match Self::clipboard_secret(cx) {
            Ok(value) => value,
            Err(problem) => {
                self.problem = Some(problem);
                cx.notify();
                return;
            }
        };
        let (name, set) = match replacing {
            Some(name) => (
                name,
                SetSecret {
                    value: Some(value.clone()),
                    ..SetSecret::default()
                },
            ),
            None => {
                let name = self.vault_name_input.read(cx).text().trim().to_string();
                if let Some(problem) = yaklet_protocol::api::secret_name_problem(&name) {
                    self.problem = Some(problem.to_string());
                    cx.notify();
                    return;
                }
                let set = SetSecret {
                    value: Some(value.clone()),
                    note: Some(self.vault_note_input.read(cx).text().to_string()),
                    agents: Some(match &self.vault_only {
                        Some(only) => SecretFor::Agents(only.iter().cloned().collect()),
                        None => SecretFor::Admins,
                    }),
                    // Never over one that's there: that's Replace.
                    only_new: true,
                };
                (name, set)
            }
        };
        let adding = set.only_new;
        self.run(
            window,
            cx,
            move |api, workspace| api.set_secret(&workspace, &name, &set),
            move |chat, _, window, cx| {
                if adding {
                    for input in [&chat.vault_name_input, &chat.vault_note_input] {
                        input.update(cx, |input, cx| {
                            input.take_text(window, cx);
                        });
                    }
                    chat.vault_only = None;
                }
                let still = cx
                    .read_from_clipboard()
                    .and_then(|item| item.text())
                    .is_some_and(|text| text.trim() == value);
                if still {
                    cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                }
            },
        );
    }

    fn remove_secret(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            move |api, workspace| api.remove_secret(&workspace, &name),
            |chat, (), _, _| chat.vault_removing = None,
        );
    }

    /// The vault: what's in it, for everyone, and changing it, for owners
    /// and admins.
    fn render_vault(&self, cx: &mut Context<Self>) -> AnyElement {
        let manager = self.role.manages_people();
        let when = |ms: i64| local(ms).strftime("%b %-d, %-I:%M %p").to_string();
        let mut pane = self.pane_in_integrations("Vault", cx).child(
            div().max_w(px(560.)).text_color(rgb(INK_SOFT)).child(
                "Other keys and tokens your agents’ tools use, given to them as environment \
                     variables by these names: a tool’s docs say which name it looks for, such as \
                     GITHUB_TOKEN for GitHub’s gh. TinyFish, models and Cloudflare are set up in \
                     Integrations, with no names to know. Nobody sees a value here once it’s \
                     saved, and they’re hidden in whatever agents write here. An agent that runs \
                     commands can use them as it likes, so give each token only what it needs.",
            ),
        );
        pane = pane.child(section_title("Secrets"));
        match &self.vault {
            None => {
                pane = pane.child(div().text_color(rgb(INK_SOFT)).child("Opening the vault…"));
            }
            Some(secrets) if secrets.is_empty() => {
                pane = pane.child(
                    div()
                        .pt(px(6.))
                        .text_color(rgb(INK_SOFT))
                        .child("Nothing in it yet."),
                );
            }
            Some(secrets) => {
                pane = pane.child(
                    div()
                        .w_full()
                        .max_w(px(560.))
                        .pt(px(6.))
                        .flex()
                        .flex_col()
                        .children(secrets.iter().map(|secret| {
                            let who = match &secret.agents {
                                None => "Owners’ and admins’ agents".to_string(),
                                Some(agents) if agents.is_empty() => "No agent".to_string(),
                                Some(agents) => agents
                                    .iter()
                                    .map(|id| self.name(id))
                                    .collect::<Vec<_>>()
                                    .join(", "),
                            };
                            let used = match (&secret.used_by, secret.used_at_ms) {
                                (Some(by), Some(at)) => {
                                    format!(" · last given to {}, {}", self.name(by), when(at))
                                }
                                _ => " · not used yet".to_string(),
                            };
                            let (to_replace, to_remove, confirmed) = (
                                secret.name.clone(),
                                secret.name.clone(),
                                secret.name.clone(),
                            );
                            let replaced = secret.name.clone();
                            let removing = self.vault_removing.as_ref() == Some(&secret.name);
                            let replacing = self.vault_replacing.as_ref() == Some(&secret.name);
                            div()
                                .py(px(8.))
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .border_b_1()
                                .border_color(rgb(LINE))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(12.))
                                        .child(
                                            div()
                                                .min_w_0()
                                                .font_family("Menlo")
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(13.))
                                                .child(secret.name.clone()),
                                        )
                                        .when(manager, |line| {
                                            line.child(
                                                div()
                                                    .flex()
                                                    .flex_none()
                                                    .gap(px(14.))
                                                    .child(
                                                        link_button(
                                                            ElementId::Name(
                                                                format!("replace-{}", secret.name)
                                                                    .into(),
                                                            ),
                                                            "Replace from clipboard",
                                                        )
                                                        .on_click(cx.listener(
                                                            move |chat, _, _, cx| {
                                                                chat.vault_removing = None;
                                                                chat.vault_replacing =
                                                                    Some(to_replace.clone());
                                                                cx.notify();
                                                            },
                                                        )),
                                                    )
                                                    .child(
                                                        link_button(
                                                            ElementId::Name(
                                                                format!("remove-{}", secret.name)
                                                                    .into(),
                                                            ),
                                                            "Remove",
                                                        )
                                                        .text_color(rgb(CORAL))
                                                        .on_click(cx.listener(
                                                            move |chat, _, _, cx| {
                                                                chat.vault_replacing = None;
                                                                chat.vault_removing =
                                                                    Some(to_remove.clone());
                                                                cx.notify();
                                                            },
                                                        )),
                                                    ),
                                            )
                                        }),
                                )
                                .when(!secret.note.is_empty(), |row| {
                                    row.child(div().child(secret.note.clone()))
                                })
                                .when(secret.damaged, |row| {
                                    row.child(div().text_color(rgb(CORAL)).child(
                                        "It can’t be opened, as the server’s key changed, so no \
                                         agent gets it. Replace it to use it again.",
                                    ))
                                })
                                .child(div().text_size(px(12.)).text_color(rgb(INK_SOFT)).child(
                                    format!(
                                        "{who} · set by {}, {}{used}",
                                        self.name(&secret.updated_by),
                                        when(secret.updated_at_ms)
                                    ),
                                ))
                                .when(replacing, |row| {
                                    let said = match Self::clipboard_secret(cx) {
                                        Ok(value) => format!(
                                            "Replace {replaced} with the {} characters on your \
                                             clipboard? Agents using it start again with it.",
                                            value.chars().count()
                                        ),
                                        Err(problem) => problem,
                                    };
                                    row.child(
                                        div()
                                            .mt(px(6.))
                                            .px(px(12.))
                                            .py(px(8.))
                                            .flex()
                                            .items_center()
                                            .gap(px(14.))
                                            .rounded(px(8.))
                                            .bg(rgb(BLUE_WASH))
                                            .child(div().flex_1().min_w_0().child(said))
                                            .child(
                                                link_button("confirm-replace-secret", "Replace")
                                                    .on_click(cx.listener(
                                                        move |chat, _, window, cx| {
                                                            let name = chat.vault_replacing.clone();
                                                            chat.save_secret(name, window, cx)
                                                        },
                                                    )),
                                            )
                                            .child(
                                                link_button("cancel-replace-secret", "Cancel")
                                                    .on_click(cx.listener(|chat, _, _, cx| {
                                                        chat.vault_replacing = None;
                                                        cx.notify();
                                                    })),
                                            ),
                                    )
                                })
                                .when(removing, |row| {
                                    row.child(
                                    div()
                                        .mt(px(6.))
                                        .px(px(12.))
                                        .py(px(8.))
                                        .flex()
                                        .items_center()
                                        .gap(px(14.))
                                        .rounded(px(8.))
                                        .bg(rgb(CORAL_WASH))
                                        .child(div().flex_1().min_w_0().child(format!(
                                            "Remove {}? Agents started after this won’t have it.",
                                            secret.name
                                        )))
                                        .child(
                                            link_button("confirm-remove-secret", "Remove")
                                                .text_color(rgb(CORAL))
                                                .on_click(cx.listener(
                                                    move |chat, _, window, cx| {
                                                        chat.remove_secret(
                                                            confirmed.clone(),
                                                            window,
                                                            cx,
                                                        )
                                                    },
                                                )),
                                        )
                                        .child(
                                            link_button("cancel-remove-secret", "Cancel").on_click(
                                                cx.listener(|chat, _, _, cx| {
                                                    chat.vault_removing = None;
                                                    cx.notify();
                                                }),
                                            ),
                                        ),
                                )
                                })
                        })),
                );
            }
        }
        if manager {
            let agents: Vec<String> = {
                let mut agents: Vec<String> = self
                    .profiles
                    .iter()
                    .filter(|(_, profile)| profile.agent.is_some() && !profile.removed)
                    .map(|(id, _)| id.clone())
                    .collect();
                agents.sort_by_key(|id| self.name(id).to_lowercase());
                agents
            };
            let every = self.vault_only.is_none();
            pane =
                pane.child(
                    div()
                        .w_full()
                        .max_w(px(440.))
                        .pt(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(section_title("Add a secret"))
                        .child(label("Name"))
                        .child(field(&self.vault_name_input))
                        .child(label("What it’s for"))
                        .child(field(&self.vault_note_input))
                        .child(label("Which agents can use it"))
                        .child(
                            radio_option(
                                "vault-every",
                                every,
                                "Owners’ and admins’ agents",
                                "Any agent an owner or admin added.".to_string(),
                            )
                            .on_click(cx.listener(|chat, _, _, cx| {
                                chat.vault_only = None;
                                cx.notify();
                            })),
                        )
                        .child(
                            radio_option(
                                "vault-some",
                                !every,
                                "Only some",
                                "Those you choose below, members’ agents too.".to_string(),
                            )
                            .on_click(cx.listener(|chat, _, _, cx| {
                                chat.vault_only.get_or_insert_with(HashSet::new);
                                cx.notify();
                            })),
                        )
                        .when(!every, |form| {
                            form.child(div().pl(px(26.)).flex().flex_col().gap(px(2.)).children(
                                agents.into_iter().map(|id| {
                                    let on = self
                                        .vault_only
                                        .as_ref()
                                        .is_some_and(|only| only.contains(&id));
                                    let toggle = id.clone();
                                    div()
                                        .id(ElementId::Name(format!("vault-agent-{id}").into()))
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .py(px(3.))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |chat, _, _, cx| {
                                            if let Some(only) = &mut chat.vault_only
                                                && !only.remove(&toggle)
                                            {
                                                only.insert(toggle.clone());
                                            }
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .size(px(15.))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .rounded(px(4.))
                                                .border_1()
                                                .border_color(rgb(if on { BLUE } else { FIELD }))
                                                .when(on, |boxed| {
                                                    boxed.bg(rgb(BLUE)).child(
                                                        icon("check", 11.).text_color(rgb(PAPER)),
                                                    )
                                                }),
                                        )
                                        .child(self.avatar(&id, 18.))
                                        .child(self.name(&id))
                                }),
                            ))
                        })
                        .child(div().h(px(4.)))
                        .child(
                            div().flex().items_center().gap(px(16.)).child(
                                primary_button(
                                    "save-secret",
                                    if self.busy {
                                        "One sec…"
                                    } else {
                                        "Save from clipboard"
                                    },
                                )
                                .on_click(cx.listener(
                                    |chat, _, window, cx| chat.save_secret(None, window, cx),
                                )),
                            ),
                        )
                        .child(div().text_size(px(12.)).text_color(rgb(INK_SOFT)).child(
                            "Copy the secret’s value, then press Save: it’s never shown here.",
                        )),
                );
        }
        pane.children(self.problem_note())
            .id("vault-pane")
            .min_h_0()
            .overflow_y_scroll()
            .into_any_element()
    }

    // --- Inviting people ---

    /// Fetches who's in the workspace and who's invited. Not through
    /// [`Self::run`], so sending invites needn't wait for it.
    fn load_roster(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_server_info(cx);
        self.roster_loads += 1;
        let load = self.roster_loads;
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        // Only owners and admins see who's waiting to join.
        let manages = self.role.manages_people();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let members = api.members(&workspace)?;
                    let invites = if manages {
                        api.invites(&workspace)?
                    } else {
                        Vec::new()
                    };
                    api::Result::Ok((members, invites))
                })
                .await;
            this.update_in(cx, |chat, _, cx| {
                // Overtaken by a newer load, which knows more.
                if chat.roster_loads != load {
                    return;
                }
                match result {
                    Ok((members, invites)) => chat.roster = Some(Roster { members, invites }),
                    Err(problem) if chat.pane == Pane::Invite => chat.problem = Some(problem),
                    Err(_) => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Invites every address typed in the box, which can hold several.
    fn send_invites(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.invite_input.read(cx).text().to_string();
        let addresses = addresses_in(&typed);
        if addresses.is_empty() {
            self.problem = Some("Enter an email address.".to_string());
            cx.notify();
            return;
        }
        let guest = if self.invite_as != InviteAs::Member && self.role.manages_people() {
            if self.guest_channels.is_empty() {
                self.problem = Some(
                    if self.invite_as == InviteAs::SingleGuest {
                        "Pick the channel they’ll be in."
                    } else {
                        "Pick the channels they’ll be in."
                    }
                    .to_string(),
                );
                cx.notify();
                return;
            }
            let single = self.invite_as == InviteAs::SingleGuest;
            Some(GuestInvite {
                channel_ids: self.guest_channels.clone(),
                single_channel: single,
                until_ms: self
                    .guest_days
                    .map(|days| now_ms() + i64::from(days) * 24 * 60 * 60 * 1000),
            })
        } else {
            None
        };
        self.run(
            window,
            cx,
            move |api, workspace| {
                let results: Vec<(String, api::Result<Invite>)> = addresses
                    .into_iter()
                    .map(|address| {
                        let result = api.create_invite(&workspace, &address, guest.clone());
                        (address, result)
                    })
                    .collect();
                Ok((results, api.invites(&workspace)))
            },
            move |chat, (results, invites), window, cx| {
                let mut invited = Vec::new();
                let mut not_emailed = Vec::new();
                chat.links.invites.clear();
                let mut left = Vec::new();
                let mut problems = Vec::new();
                for (address, result) in results {
                    match result {
                        Ok(invite) => {
                            if let Some(link) = invite.link {
                                chat.links.invites.push((invite.email.clone(), link));
                            } else if invite.emailed == Some(false) {
                                not_emailed.push(invite.email.clone());
                            }
                            invited.push(invite.email);
                        }
                        Err(problem) => {
                            problems.push(format!("{address}: {problem}"));
                            left.push(address);
                        }
                    }
                }
                chat.invited = invited;
                chat.not_emailed = not_emailed;
                chat.problem = (!problems.is_empty()).then(|| problems.join("\n"));
                // Keep only the addresses that didn't work, to fix and retry,
                // unless more was typed while they were sent.
                if chat.invite_input.read(cx).text() == typed.as_str() {
                    chat.invite_input
                        .update(cx, |input, cx| input.set_text(left.join(", "), window, cx));
                }
                if let (Some(roster), Ok(invites)) = (&mut chat.roster, invites) {
                    roster.invites = invites;
                }
                // Anything loading from before is out of date now.
                chat.load_roster(window, cx);
            },
        );
    }

    fn cancel_invite(&mut self, invite_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            move |api, workspace| {
                api.revoke_invite(&workspace, &invite_id)?;
                api.invites(&workspace)
            },
            |chat, invites, window, cx| {
                chat.invited.clear();
                chat.not_emailed.clear();
                if let Some(roster) = &mut chat.roster {
                    roster.invites = invites;
                }
                chat.load_roster(window, cx);
            },
        );
    }

    /// Downloads the workspace's export into Downloads, and shows it there.
    fn export(&mut self, cx: &mut Context<Self>) {
        if self.exporting {
            return;
        }
        self.exporting = true;
        self.export_problem = None;
        cx.notify();
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        let workspace_name = self.workspace_name.clone();
        // A slash in the workspace's name would otherwise cut the file's.
        let name = format!(
            "{}-export-{}.json",
            workspace_name.replace(['/', '\\'], "-"),
            ZonedDateTime::now().strftime("%Y-%m-%d")
        );
        cx.spawn(async move |this, cx| {
            let saved = cx
                .background_executor()
                .spawn(async move {
                    let mut problem = None;
                    let path = images::save_new(&yaklet_protocol::file_name(&name), |out| {
                        api.export(&workspace, &workspace_name, out)
                            .map_err(|error| {
                                problem = Some(error);
                                std::io::Error::other("export failed")
                            })
                    });
                    path.ok_or_else(|| {
                        problem.unwrap_or_else(|| "Couldn’t save it to Downloads.".to_string())
                    })
                })
                .await;
            this.update(cx, |chat, cx| {
                chat.exporting = false;
                match saved {
                    Ok(path) => cx.reveal_path(&path),
                    Err(problem) => chat.export_problem = Some(problem),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Gives someone another role. Owners only.
    fn change_role(
        &mut self,
        user_id: String,
        role: Role,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run(
            window,
            cx,
            move |api, workspace| api.update_member(&workspace, &user_id, role),
            |chat, member, _, _| {
                if let Some(roster) = &mut chat.roster
                    && let Some(known) = roster
                        .members
                        .iter_mut()
                        .find(|known| known.user_id == member.user_id)
                {
                    *known = member;
                }
            },
        );
    }

    /// Hands the workspace's primary ownership to someone, once confirmed.
    fn transfer_ownership(&mut self, user_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            move |api, workspace| api.transfer_ownership(&workspace, &user_id),
            |chat, workspace, window, cx| {
                chat.handing_over = None;
                chat.role = workspace.role;
                chat.load_roster(window, cx);
            },
        );
    }

    /// Whether you're the workspace's primary owner, as the people list says.
    fn primary_owner_is_me(&self) -> bool {
        self.roster.as_ref().is_some_and(|roster| {
            roster
                .members
                .iter()
                .any(|member| member.primary && self.me.as_deref() == Some(member.user_id.as_str()))
        })
    }

    /// Removes someone from the workspace, once confirmed.
    fn remove_member(&mut self, user_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let removed = user_id.clone();
        self.run(
            window,
            cx,
            move |api, workspace| api.remove_member(&workspace, &user_id),
            move |chat, (), _, _| {
                chat.removing = None;
                if let Some(roster) = &mut chat.roster {
                    roster.members.retain(|member| member.user_id != removed);
                }
            },
        );
    }

    /// Lets everyone invite people, or only owners and admins.
    fn set_members_can_invite(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.members_can_invite == on {
            return;
        }
        self.run(
            window,
            cx,
            move |api, workspace| api.update_workspace(&workspace, on),
            |chat, workspace, _, _| chat.members_can_invite = workspace.members_can_invite,
        );
    }

    // --- Managing channels ---

    /// Whether you may rename and archive `channel`, and take people out.
    fn may_manage(&self, channel: &Channel) -> bool {
        self.me
            .as_ref()
            .is_some_and(|me| channel.may_manage(me, self.role))
    }

    /// Fills the details pane's boxes from the open channel.
    fn fill_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel) = self.selected_channel().cloned() else {
            return;
        };
        self.details_from = (channel.topic.clone(), channel.name.clone());
        self.topic_input
            .update(cx, |input, cx| input.set_text(channel.topic, window, cx));
        self.rename_input
            .update(cx, |input, cx| input.set_text(channel.name, window, cx));
        window.focus(&self.topic_input.focus_handle(cx), cx);
    }

    /// Saves the open channel's topic, and its name if you may change it,
    /// whichever were changed.
    fn save_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel) = self.selected_channel().cloned() else {
            return;
        };
        // Only what was changed here: tidied as the server would, so
        // spaces or capitals alone change nothing.
        let (topic_from, name_from) = self.details_from.clone();
        let topic = self.topic_input.read(cx).text().to_string();
        let name = self.rename_input.read(cx).text().to_string();
        let topic_changed = tidy_topic(&topic).is_none_or(|tidied| tidied != topic_from);
        let name_changed = channel_name(&name).map_or(true, |tidied| tidied != name_from);
        let update = UpdateChannel {
            topic: topic_changed.then_some(topic),
            name: (self.may_manage(&channel) && name_changed).then_some(name),
            archived: None,
        };
        if update.topic.is_none() && update.name.is_none() {
            return self.back_to_messages(window, cx);
        }
        self.run(
            window,
            cx,
            move |api, workspace| api.update_channel(&workspace, &channel.id, &update),
            |chat, channel, window, cx| {
                chat.upsert(channel);
                chat.back_to_messages(window, cx);
            },
        );
    }

    /// Archives the open channel, or brings it back.
    fn set_archived(&mut self, archived: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        let update = UpdateChannel {
            archived: Some(archived),
            ..UpdateChannel::default()
        };
        self.run(
            window,
            cx,
            move |api, workspace| api.update_channel(&workspace, &channel_id, &update),
            |chat, channel, window, cx| {
                chat.archiving = false;
                chat.upsert(channel);
                chat.let_go_of_channels(window, cx);
                chat.back_to_messages(window, cx);
            },
        );
    }

    /// Leaves the open channel, and goes to #general.
    fn leave_channel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(channel), Some(me)) = (self.selected_channel().cloned(), self.me.clone()) else {
            return;
        };
        let channel_id = channel.id.clone();
        self.run(
            window,
            cx,
            move |api, workspace| api.take_out_of_channel(&workspace, &channel_id, &me),
            move |chat, (), window, cx| {
                // The server says so too; this is in case it's slow to.
                if channel.kind == ChannelKind::Public {
                    chat.left.insert(channel.id.clone());
                } else {
                    chat.channels.retain(|known| known.id != channel.id);
                }
                chat.let_go_of_channels(window, cx);
                chat.open_general(window, cx);
            },
        );
    }

    /// Takes someone out of the open private channel.
    fn take_out(&mut self, user_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected.clone() else {
            return;
        };
        self.run(
            window,
            cx,
            move |api, workspace| api.take_out_of_channel(&workspace, &channel_id, &user_id),
            |_, (), _, _| {},
        );
    }

    /// Joins a public channel you'd left, and opens it.
    fn join_channel(&mut self, channel_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let me = self.me.clone().unwrap_or_default();
        self.run(
            window,
            cx,
            move |api, workspace| api.add_to_channel(&workspace, &channel_id, &me),
            |chat, channel, window, cx| {
                chat.left.remove(&channel.id);
                let id = channel.id.clone();
                chat.upsert(channel);
                chat.select(id, window, cx);
            },
        );
    }

    /// Opens a channel from Browse channels, as it is: one you've left
    /// shows a button to join it, and an archived one can only be read.
    fn open_from_browse(
        &mut self,
        channel_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select(channel_id, window, cx);
    }

    fn show(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        self.show_pane(pane, window, cx);
        // Something in the pane hears Esc: the box that had the cursor is
        // out of sight now, and a pane that puts it in a box of its own
        // has done so by here.
        if !matches!(pane, Pane::Messages | Pane::Search) {
            let hidden = [
                self.composer.focus_handle(cx),
                self.reply_input.focus_handle(cx),
                self.edit_input.focus_handle(cx),
            ];
            if window
                .focused(cx)
                .is_none_or(|focused| hidden.contains(&focused))
            {
                window.focus(&self.pane_focus, cx);
            }
        }
    }

    fn show_pane(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane == Pane::Workspace && pane == Pane::Messages {
            self.refresh_emoji(window, cx);
        }
        if pane == Pane::Knowledge {
            self.fetch_library(yaklet_protocol::knowledge::COMPANY.to_string(), cx);
        } else if self.pane == Pane::Knowledge {
            self.library.clear();
        }
        if pane != Pane::Invite {
            self.removing = None;
            self.handing_over = None;
        }
        if pane == Pane::NewDirect && self.pane != Pane::NewDirect {
            self.direct_picks.clear();
        }
        if pane == Pane::Pins {
            self.pins = None;
            self.load_pins();
        }
        if pane == Pane::Saved && self.pane != Pane::Saved {
            self.saved_list = None;
            self.load_saved();
        }
        if pane == Pane::ChannelDetails && self.pane != Pane::ChannelDetails {
            self.archiving = false;
            self.fill_details(window, cx);
            self.open_sharing(window, cx);
        }
        if pane == Pane::Profile && self.pane != Pane::Profile {
            self.fill_profile_form(window, cx);
            self.load_email_setting(cx);
            if let Some(me) = self.me.clone() {
                self.want_large(&me, window, cx);
            }
        }
        if pane == Pane::NewChannel {
            self.open_join_shared(window, cx);
            window.focus(&self.channel_name_input.focus_handle(cx), cx);
        }
        if pane == Pane::NewAgent && self.pane != Pane::NewAgent {
            self.start_adding_agent(window, cx);
        }
        // A token or address shown once goes once the page is left.
        if pane != Pane::Integrations {
            self.app_shown = None;
            self.app_removing = None;
            self.webhook_picking = None;
        }
        if pane == Pane::Integrations && self.pane != Pane::Integrations {
            self.integration_open = None;
            self.integrations_picking = false;
            self.integration_removing = false;
            self.load_integrations(cx);
        }
        if pane == Pane::Vault && self.pane != Pane::Vault {
            self.vault_removing = None;
            self.vault_replacing = None;
            self.load_vault(cx);
        }
        if pane == Pane::Sites && self.pane != Pane::Sites && !self.sites_loading {
            self.load_sites(false, cx);
        }
        if pane == Pane::Invite && self.pane != Pane::Invite {
            window.focus(&self.invite_input.focus_handle(cx), cx);
            self.invited.clear();
            self.not_emailed.clear();
            self.links.invites.clear();
            self.load_roster(window, cx);
        }
        self.close_dropdown(window, cx);
        self.pane = pane;
        self.problem = None;
        self.people_open = false;
        cx.notify();
    }

    // --- Profiles ---

    /// Learns who someone is now: their name, bio and picture, which starts
    /// loading. A picture they've replaced is let go of.
    fn know(&mut self, person: Person, window: &mut Window, cx: &mut Context<Self>) {
        let Person {
            user_id,
            name,
            bio,
            picture,
            role,
            removed,
            status,
            agent,
            guest,
            app,
            external,
        } = person;
        let old = self
            .profiles
            .get(&user_id)
            .and_then(|profile| profile.picture.as_ref())
            .map(|picture| picture.id.clone());
        let changed = old.as_ref() != picture.as_ref().map(|picture| &picture.id);
        if changed && let Some(old) = old {
            if let Some(Picture::Ready(small)) = self.pictures.remove(&old) {
                let _ = window.drop_image(small);
            }
            if self
                .large_picture
                .as_ref()
                .is_some_and(|(id, _)| *id == old)
                && let Some((_, large)) = self.large_picture.take()
            {
                let _ = window.drop_image(large);
            }
        }
        if let Some(picture) = &picture {
            self.load_picture(picture, cx);
        }
        if self.me.as_deref() == Some(user_id.as_str()) {
            // Tells your windows apart, as main.rs names them.
            window.set_window_title(&format!("yaklet · {name}"));
            self.guest = guest.is_some();
            if self.role != role {
                self.role = role;
                // What you can see of the people pane changes with it.
                if self.pane == Pane::Invite {
                    if role.may_invite(self.members_can_invite) {
                        self.load_roster(window, cx);
                    } else {
                        self.back_to_messages(window, cx);
                    }
                }
            }
        }
        // The people pane shows them as they are now, and not once removed.
        if let Some(roster) = &mut self.roster {
            if removed {
                roster.members.retain(|member| member.user_id != user_id);
            } else if let Some(member) = roster
                .members
                .iter_mut()
                .find(|member| member.user_id == user_id)
            {
                member.role = role;
                member.name = name.clone();
            }
        }
        if removed && self.removing.as_ref() == Some(&user_id) {
            self.removing = None;
        }
        // Nobody can start a conversation with them now.
        if removed {
            self.direct_picks.retain(|id| *id != user_id);
        }
        // An agent removed isn't run here any more.
        let retired = agent.is_some() && removed;
        if retired && self.local_agents.remove(&user_id) {
            agents::forget(self.api.base(), &user_id);
        }
        if retired {
            if self.removing_agent.as_ref() == Some(&user_id) {
                self.removing_agent = None;
            }
            if self.pane == Pane::EditAgent && self.editing_agent.as_ref() == Some(&user_id) {
                self.back_to_messages(window, cx);
            }
        }
        self.people.insert(user_id.clone(), name);
        self.profiles.insert(
            user_id.clone(),
            Profile {
                bio,
                picture,
                role,
                removed,
                status,
                agent,
                guest,
                app,
                external,
            },
        );
        if retired && self.hosting.contains(&user_id) {
            self.host_agents(cx);
        }
        self.watch_status(cx);
        // Shown big right now: the card's, or yours as you change it.
        let big = self.profile_card.as_ref() == Some(&user_id)
            || (self.pane == Pane::Profile && self.me.as_ref() == Some(&user_id));
        if changed && big {
            self.want_large(&user_id, window, cx);
        }
    }

    fn load_picture(&mut self, picture: &ImageInfo, cx: &mut Context<Self>) {
        if self.pictures.contains_key(&picture.id) {
            return;
        }
        self.pictures.insert(picture.id.clone(), Picture::Loading);
        let (api, workspace, picture) =
            (self.api.clone(), self.workspace_id.clone(), picture.clone());
        cx.spawn(async move |this, cx| {
            let id = picture.id.clone();
            let decoded = cx
                .background_executor()
                .spawn(
                    async move { fetch_picture(&api, &workspace, &picture, SMALL_PICTURE_PIXELS) },
                )
                .await;
            this.update(cx, |chat, cx| {
                // Replaced meanwhile, it's not wanted.
                if let Some(slot) = chat.pictures.get_mut(&id) {
                    *slot = decoded.map_or(Picture::Failed, Picture::Ready);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Decodes `user_id`'s picture large, to show it on its own: only one
    /// at a time, as only one is ever shown that big.
    fn want_large(&mut self, user_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picture) = self
            .profiles
            .get(user_id)
            .and_then(|profile| profile.picture.clone())
        else {
            return;
        };
        if self
            .large_picture
            .as_ref()
            .is_some_and(|(id, _)| *id == picture.id)
        {
            return;
        }
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let id = picture.id.clone();
            let decoded = cx
                .background_executor()
                .spawn(
                    async move { fetch_picture(&api, &workspace, &picture, LARGE_PICTURE_PIXELS) },
                )
                .await;
            this.update_in(cx, |chat, window, cx| {
                let Ok(decoded) = decoded else {
                    return;
                };
                // Still someone's, and still shown big.
                let wanted = [
                    chat.profile_card.clone(),
                    chat.me.clone().filter(|_| chat.pane == Pane::Profile),
                ]
                .into_iter()
                .flatten()
                .filter_map(|user| chat.profiles.get(&user)?.picture.as_ref())
                .any(|picture| picture.id == id);
                if !wanted {
                    let _ = window.drop_image(decoded);
                    return;
                }
                if let Some((_, old)) = chat.large_picture.replace((id, decoded)) {
                    let _ = window.drop_image(old);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Someone's picture, `size` points square, or the figure in their
    /// colours if they haven't one or it isn't here yet.
    fn avatar(&self, user_id: &str, size: f32) -> AnyElement {
        let decoded = self
            .profiles
            .get(user_id)
            .and_then(|profile| profile.picture.as_ref())
            .and_then(|picture| {
                let large = self
                    .large_picture
                    .as_ref()
                    .filter(|(id, _)| size > SMALL_PICTURE_UP_TO && *id == picture.id);
                match (large, self.pictures.get(&picture.id)) {
                    (Some((_, large)), _) => Some(large.clone()),
                    // Small until the large one's ready.
                    (None, Some(Picture::Ready(small))) => Some(small.clone()),
                    _ => None,
                }
            });
        match decoded {
            Some(picture) => sized(img(ImageSource::Render(picture)), size, size)
                .flex_none()
                // As the figure's corners.
                .rounded(px(size * 0.26))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None if let Some(agent) = self.agent_of(user_id) => {
                crate::theme::agent_avatar(user_id, &agent.runtime, size).into_any_element()
            }
            None => crate::theme::avatar(user_id, size).into_any_element(),
        }
    }

    /// Shows someone's profile over the window.
    fn show_profile(&mut self, user_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.people_open = false;
        self.want_large(&user_id, window, cx);
        self.profile_card = Some(user_id);
        window.focus(&self.profile_focus, cx);
        cx.notify();
    }

    fn close_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.profile_card.take().is_some() {
            window.focus(&self.typing_focus(cx), cx);
            cx.notify();
        }
    }

    /// Puts your name and bio as they are now in the boxes to change them.
    fn fill_profile_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let me = self.me.clone().unwrap_or_default();
        let name = self.name(&me);
        let bio = self
            .profiles
            .get(&me)
            .map(|profile| profile.bio.clone())
            .unwrap_or_default();
        self.name_input
            .update(cx, |input, cx| input.set_text(name, window, cx));
        self.bio_input
            .update(cx, |input, cx| input.set_text(bio, window, cx));
        let status = self.status_of(&me).cloned();
        self.status_emoji = status.as_ref().map(|s| s.emoji.clone()).unwrap_or_default();
        self.status_clear = match status.as_ref().and_then(|status| status.until_ms) {
            Some(until) => ClearAfter::AsSet(until),
            None => ClearAfter::Never,
        };
        let text = status.map(|status| status.text).unwrap_or_default();
        self.status_input
            .update(cx, |input, cx| input.set_text(text, window, cx));
        window.focus(&self.bio_input.focus_handle(cx), cx);
    }

    /// Fills in the status form with one of the presets.
    fn use_preset(
        &mut self,
        (emoji, text, clear): (&str, &str, ClearAfter),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.status_emoji = emoji.to_string();
        self.status_clear = clear;
        self.status_input
            .update(cx, |input, cx| input.set_text(text.to_string(), window, cx));
        window.focus(&self.status_input.focus_handle(cx), cx);
        cx.notify();
    }

    /// Empties the status form, to save no status.
    fn clear_status_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status_emoji.clear();
        self.status_clear = ClearAfter::Never;
        self.status_input
            .update(cx, |input, cx| input.set_text(String::new(), window, cx));
        cx.notify();
    }

    /// When the status in the form would clear itself, as chosen.
    fn status_until(&self) -> Option<i64> {
        let now = ZonedDateTime::now();
        let ms = now.timestamp().as_millisecond();
        match self.status_clear {
            ClearAfter::AsSet(until) => Some(until),
            ClearAfter::Never => None,
            ClearAfter::Hour => Some(ms + 60 * 60 * 1000),
            ClearAfter::FourHours => Some(ms + 4 * 60 * 60 * 1000),
            ClearAfter::Today => end_of_day(&now),
            ClearAfter::Week => end_of_week(&now),
        }
    }

    /// Asks whether you're emailed about what you miss, for your profile.
    fn load_email_setting(&mut self, cx: &mut Context<Self>) {
        self.load_server_info(cx);
        let api = self.api.clone();
        let changes = self.email_missed_changes;
        cx.spawn(async move |this, cx| {
            let me = cx
                .background_executor()
                .spawn(async move { api.me() })
                .await;
            this.update(cx, |chat, cx| {
                if let Ok(me) = me
                    && chat.email_missed_changes == changes
                {
                    chat.email_missed = Some(me.email_missed);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Turns the emails about what you miss on or off, once the server has.
    fn set_email_missed(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            move |api, _| api.set_email_missed(on),
            move |chat, _, _, _| {
                chat.email_missed = Some(on);
                chat.email_missed_changes += 1;
            },
        );
    }

    /// Saves your name and bio, if they've changed, and goes back to the
    /// channel. Everyone hears of it from the server.
    fn save_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane != Pane::Profile {
            return;
        }
        let me = self.me.clone().unwrap_or_default();
        // Tidied as the server will, so an unchanged name stays unchanged.
        let name = visible(self.name_input.read(cx).text()).trim().to_string();
        let problem = if name.is_empty() {
            Some("Enter your name.".to_string())
        } else if name.chars().count() > MAX_NAME_CHARS {
            Some(format!("A name can be up to {MAX_NAME_CHARS} characters."))
        } else {
            None
        };
        let bio = tidy_bio(self.bio_input.read(cx).text());
        let problem = problem.or_else(|| {
            bio.is_none()
                .then(|| format!("A bio can be up to {MAX_BIO_CHARS} characters."))
        });
        if let Some(problem) = problem {
            self.problem = Some(problem);
            cx.notify();
            return;
        }
        let typed = Status {
            emoji: self.status_emoji.clone(),
            text: self.status_input.read(cx).text().to_string(),
            until_ms: self.status_until(),
        };
        let status = match tidy_status(&typed) {
            // Over while the form was open: there's no status to save.
            Ok(Some(status)) if !status.current(now_ms()) => None,
            Ok(status) => status,
            Err(problem) => {
                self.problem = Some(problem);
                cx.notify();
                return;
            }
        };
        let bio = bio.unwrap_or_default();
        let rename = (name != self.name(&me)).then_some(name);
        let old_bio = self.profiles.get(&me).map(|profile| profile.bio.as_str());
        let new_bio = (Some(bio.as_str()) != old_bio).then_some(bio);
        let new_status = (status.as_ref() != self.status_of(&me)).then_some(status);
        if rename.is_none() && new_bio.is_none() && new_status.is_none() {
            return self.back_to_messages(window, cx);
        }
        self.run(
            window,
            cx,
            move |api, workspace| {
                // What changed comes back to every window as the server
                // tells everyone, in the order it happened, so the answers
                // here aren't used: a slow one could undo something newer.
                // The status first: if it's refused, as when the time it
                // ends has passed by the server's clock, nothing else has
                // changed yet.
                if let Some(status) = &new_status {
                    api.set_status(&workspace, status.clone())?;
                }
                if let Some(name) = &rename {
                    api.rename(name)?;
                }
                if let Some(bio) = &new_bio {
                    api.update_profile(&workspace, bio)?;
                }
                Ok(())
            },
            |chat, (), window, cx| chat.back_to_messages(window, cx),
        );
    }

    /// Asks for a picture of you, and sends it.
    /// Asks for a picture for you, or with `agent` an agent of yours.
    fn choose_picture(
        &mut self,
        agent: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picture_busy {
            return;
        }
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update_in(cx, |chat, window, cx| {
                    chat.send_picture(path, agent, window, cx)
                })
                .ok();
            }
        })
        .detach();
    }

    /// Makes the middle square of the image at `path` your picture, or with
    /// `agent` that of an agent of yours.
    fn send_picture(
        &mut self,
        path: PathBuf,
        agent: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.picture_busy = true;
        self.problem = None;
        cx.notify();
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn_in(window, async move |this, cx| {
            // It shows when the server tells everyone, as with any change.
            let sent = cx
                .background_executor()
                .spawn(async move {
                    let upload = images::picture_from_path(&path)?;
                    api.upload_picture(&workspace, &upload, agent.as_deref())
                })
                .await;
            this.update(cx, |chat, cx| {
                chat.picture_busy = false;
                if let Err(problem) = sent {
                    chat.problem = Some(problem);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Goes back to the figure in your colours, or for an agent of yours,
    /// its kind's logo.
    fn remove_picture(
        &mut self,
        agent: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run(
            window,
            cx,
            move |api, workspace| api.remove_picture(&workspace, agent.as_deref()).map(drop),
            |_, (), _, _| {},
        );
    }

    // --- Who's in a private channel ---

    /// Shows or hides the list of who's in the open private channel.
    fn toggle_people(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.people_open {
            return self.close_people(window, cx);
        }
        self.people_open = true;
        // For Escape.
        window.focus(&self.people_focus, cx);
        cx.notify();
    }

    fn close_people(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.people_open {
            return;
        }
        self.people_open = false;
        if self.people_focus.is_focused(window) {
            window.focus(&self.typing_focus(cx), cx);
        }
        cx.notify();
    }

    /// Where the cursor goes back to: the message being changed, if one is,
    /// or else the box for a new one.
    fn typing_focus(&self, cx: &gpui::App) -> FocusHandle {
        // In a pane, the pane, so Esc still leaves it.
        if !matches!(self.pane, Pane::Messages | Pane::Search) {
            return self.pane_focus.clone();
        }
        match self.editing {
            Some(_) => self.edit_input.focus_handle(cx),
            // In a narrow window an open thread hides the channel's box:
            // the reply box is the one in sight.
            None if self.thread.is_some() && !self.side_by_side => {
                self.reply_input.focus_handle(cx)
            }
            None => self.composer.focus_handle(cx),
        }
    }

    // --- Looking things up ---

    fn channel(&self, id: &str) -> Option<&Channel> {
        self.channels.iter().find(|channel| channel.id == id)
    }

    fn selected_channel(&self) -> Option<&Channel> {
        self.selected.as_deref().and_then(|id| self.channel(id))
    }

    fn name(&self, user_id: &str) -> String {
        self.people
            .get(user_id)
            .cloned()
            .unwrap_or_else(|| "Someone".to_string())
    }

    /// "you" for you, or someone's name.
    fn name_or_you(&self, user_id: &str) -> String {
        if self.me.as_deref() == Some(user_id) {
            "you".to_string()
        } else {
            self.name(user_id)
        }
    }

    /// Whether someone was removed from the workspace.
    fn is_removed(&self, user_id: &str) -> bool {
        self.profiles
            .get(user_id)
            .is_some_and(|profile| profile.removed)
    }

    /// Whether you may invite people here.
    /// Whether `user_id` is a guest here.
    fn is_guest(&self, user_id: &str) -> bool {
        self.profiles
            .get(user_id)
            .is_some_and(|profile| profile.guest.is_some() && !profile.removed)
    }

    /// Whether the workspace has guests.
    fn has_guests(&self) -> bool {
        self.profiles
            .values()
            .any(|profile| profile.guest.is_some() && !profile.removed)
    }

    fn can_invite(&self) -> bool {
        self.role.may_invite(self.members_can_invite)
    }

    /// The name of the other person in a direct message, if they've been
    /// removed from the workspace, as nobody can message them then; in a
    /// group, only once everyone else has been.
    fn removed_from(&self, channel: &Channel) -> Option<String> {
        if channel.kind != ChannelKind::Direct {
            return None;
        }
        let others = self.others_in(channel);
        if !others.iter().all(|id| self.is_removed(id)) {
            return None;
        }
        Some(match others.as_slice() {
            [one] => self.name(one),
            // Removed, or taken out of the group as they were.
            _ => "Everyone else".to_string(),
        })
    }

    /// Everyone in a private channel or direct message but you, by name.
    fn others_in(&self, channel: &Channel) -> Vec<String> {
        let mut others: Vec<String> = channel
            .member_ids
            .iter()
            .filter(|id| Some(id.as_str()) != self.me.as_deref())
            .cloned()
            .collect();
        others.sort_by_key(|id| self.name(id).to_lowercase());
        others
    }

    /// A direct message with more than one other person in it.
    fn is_group(channel: &Channel) -> bool {
        channel.kind == ChannelKind::Direct && (channel.group || channel.member_ids.len() > 2)
    }

    /// What stands for a group direct message where a person's picture
    /// would for one with a single person: how many are in it.
    fn group_mark(&self, channel: &Channel, size: f32, behind: u32) -> AnyElement {
        div()
            .size(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(size * 0.26))
            .bg(rgb(if behind == SIDEBAR {
                SIDEBAR_PRESSED
            } else {
                BLUE_WASH
            }))
            .text_size(px(size * 0.55))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(BLUE_DEEP))
            .child(channel.member_ids.len().to_string())
            .into_any_element()
    }

    /// The other person in a direct message.
    fn other_person(&self, channel: &Channel) -> Option<String> {
        channel
            .member_ids
            .iter()
            .find(|id| Some(id.as_str()) != self.me.as_deref())
            .cloned()
    }

    /// A channel's name, or for a direct message the other person's name,
    /// or everyone else's in a group.
    /// [`Self::title`] without the marks that keep each name's direction:
    /// for sorting, as they'd sort a group after everything else, and for
    /// the system's notifications.
    fn plain_title(&self, channel: &Channel) -> String {
        self.title(channel).replace(['\u{2068}', '\u{2069}'], "")
    }

    fn title(&self, channel: &Channel) -> String {
        match channel.kind {
            // Each name kept to its own direction, so the comma after an
            // Arabic name doesn't land on its wrong side.
            ChannelKind::Direct if Self::is_group(channel) => self
                .others_in(channel)
                .iter()
                .map(|id| format!("\u{2068}{}\u{2069}", self.name(id)))
                .collect::<Vec<_>>()
                .join(", "),
            ChannelKind::Direct => self
                .other_person(channel)
                .map(|id| self.name(&id))
                .unwrap_or_else(|| "Someone".to_string()),
            _ => channel.name.clone(),
        }
    }

    /// Everyone but you, sorted by name.
    /// Everyone else still in the workspace, by name.
    fn others(&self) -> Vec<(String, String)> {
        let mut others: Vec<(String, String)> = self
            .people
            .iter()
            .filter(|(id, _)| Some(id.as_str()) != self.me.as_deref())
            .filter(|(id, _)| !self.is_removed(id))
            // Not from another organization: they're only in the channel
            // shared with it.
            .filter(|(id, _)| self.org_of(id).is_none())
            .map(|(id, name)| (id.clone(), name.clone()))
            .collect();
        others.sort_by_key(|(_, name)| name.to_lowercase());
        others
    }

    // --- Drawing ---

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // Under a label, a conversation is there rather than in its own
        // section.
        let labelled: HashSet<&str> = self
            .labels
            .iter()
            .flat_map(|label| label.channel_ids.iter().map(String::as_str))
            .collect();
        let mut rooms: Vec<&Channel> = self
            .channels
            .iter()
            .filter(|channel| channel.kind != ChannelKind::Direct)
            .filter(|channel| self.in_sidebar(channel) && !labelled.contains(channel.id.as_str()))
            .collect();
        rooms.sort_by(|a, b| a.name.cmp(&b.name));
        let agents = self.my_agents();
        let mut directs: Vec<&Channel> = self
            .channels
            .iter()
            .filter(|channel| channel.kind == ChannelKind::Direct)
            .filter(|channel| self.in_sidebar(channel) && !labelled.contains(channel.id.as_str()))
            // Those with your agents are under Agents, while it shows.
            .filter(|channel| {
                !self.ai.agents
                    || Self::is_group(channel)
                    || !self
                        .other_person(channel)
                        .is_some_and(|other| agents.contains(&other))
            })
            .collect();
        directs.sort_by_key(|channel| self.plain_title(channel).to_lowercase());
        // Your agents, but not one whose conversation is under a label.
        let agent_rows: Vec<&String> = agents
            .iter()
            .filter(|agent| {
                !self
                    .agent_conversation(agent)
                    .is_some_and(|id| labelled.contains(id.as_str()))
            })
            .collect();

        let me = self.me.clone().unwrap_or_default();
        div()
            .w(px(216.))
            .flex_none()
            .relative()
            .flex()
            .flex_col()
            .bg(rgb(SIDEBAR))
            .border_r_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .id("sidebar-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .pb(px(8.))
                    .child(self.workspace_tools(cx))
                    .child(self.saved_row(cx))
                    .when(!self.guest, |list| list.child(self.knowledge_row(cx)))
                    .children(
                        self.labels
                            .iter()
                            .map(|label| self.label_section(label, cx)),
                    )
                    .child(self.section_heading("Channels", "new-channel", Pane::NewChannel, cx))
                    .children(
                        rooms
                            .into_iter()
                            .map(|channel| self.sidebar_row(channel, cx)),
                    )
                    .child(self.browse_row(cx))
                    .child(self.section_heading(
                        "Direct messages",
                        "new-direct",
                        Pane::NewDirect,
                        cx,
                    ))
                    .children(
                        directs
                            .into_iter()
                            .map(|channel| self.sidebar_row(channel, cx)),
                    )
                    // A guest has none of these.
                    .when(!self.guest && self.ai.agents, |list| {
                        list.child(self.section_heading("Agents", "new-agent", Pane::NewAgent, cx))
                            .children(agent_rows.iter().map(|agent| self.agent_row(agent, cx)))
                            .when(agents.is_empty(), |list| list.child(self.add_agent_row(cx)))
                            .child(self.all_agents_row(cx))
                    })
                    .when(!self.guest, |list| list.child(self.integrations_row(cx)))
                    .when(self.can_invite() && !self.guest, |list| {
                        list.child(self.invite_row(cx))
                    }),
            )
            .when(!me.is_empty(), |sidebar| {
                sidebar.child(
                    div()
                        .id("me")
                        .flex_none()
                        .px(px(12.))
                        .py(px(8.))
                        .flex()
                        .items_center()
                        .gap_2()
                        .border_t_1()
                        .border_color(rgb(LINE))
                        .cursor_pointer()
                        .when(self.pane == Pane::Profile, |row| {
                            row.bg(rgb(SIDEBAR_PRESSED))
                        })
                        .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                        .on_click(
                            cx.listener(|chat, _, window, cx| chat.show(Pane::Profile, window, cx)),
                        )
                        .child(self.avatar_online(&me, 24., SIDEBAR))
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
                                        .child(self.name(&me)),
                                )
                                .when_some(
                                    self.pause_note().or_else(|| {
                                        self.status_of(&me).map(|status| {
                                            format!("{} {}", status.emoji, status.text)
                                        })
                                    }),
                                    |column, note| {
                                        column.child(
                                            div()
                                                .truncate()
                                                .text_size(px(11.))
                                                .text_color(rgb(INK_SOFT))
                                                .child(note),
                                        )
                                    },
                                ),
                        )
                        .child(
                            div()
                                .id("pause-button")
                                .relative()
                                .size(px(26.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.))
                                .cursor_pointer()
                                .when(self.pause_menu, |button| button.bg(rgb(SIDEBAR_PRESSED)))
                                .hover(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                                .tooltip(|_, cx| Tip::view("Pause notifications".into(), cx))
                                .child(remember_bounds(
                                    &self.anchors,
                                    "pause-button".into(),
                                    self.frame,
                                ))
                                .on_click(cx.listener(|chat, _, _, cx| {
                                    cx.stop_propagation();
                                    chat.pause_menu = !chat.pause_menu;
                                    cx.notify();
                                }))
                                .child(icon("moon", 15.).text_color(rgb(if self.paused() {
                                    BLUE
                                } else {
                                    INK_SOFT
                                }))),
                        ),
                )
            })
            .children(self.render_pause_menu(cx))
            .children(self.render_sidebar_menu(cx))
    }

    /// Whether `channel` has a row in the sidebar: not one you've left,
    /// nor an archived one, as Browse channels has those, nor one you've
    /// closed, unless it's open or has something for you.
    fn in_sidebar(&self, channel: &Channel) -> bool {
        if channel.archived || self.left.contains(&channel.id) {
            return false;
        }
        !self.closed.contains(&channel.id)
            || self.selected.as_deref() == Some(channel.id.as_str())
            || self.sidebar_count(channel) > 0
    }

    /// The number on `channel`'s row: in a direct message, every message
    /// since you last read it; in a channel, or muted, only mentions.
    fn sidebar_count(&self, channel: &Channel) -> u32 {
        let muted = self.muted.contains(&channel.id);
        self.unread
            .get(&channel.id)
            .map(|unseen| match channel.kind {
                _ if muted => unseen.mentions,
                ChannelKind::Direct => unseen.messages,
                _ => unseen.mentions,
            })
            .unwrap_or(0)
    }

    /// A label and the conversations under it. Folded, only those open or
    /// with something new show.
    fn label_section(&self, label: &Label, cx: &mut Context<Self>) -> AnyElement {
        let mut rows: Vec<&Channel> = label
            .channel_ids
            .iter()
            .filter_map(|id| self.channel(id))
            .filter(|channel| self.in_sidebar(channel))
            .filter(|channel| {
                !label.collapsed
                    || self.selected.as_deref() == Some(channel.id.as_str())
                    || self.unread.contains_key(&channel.id) && !self.muted.contains(&channel.id)
                    || self.sidebar_count(channel) > 0
            })
            .collect();
        rows.sort_by_key(|channel| self.plain_title(channel).to_lowercase());
        let toggle_id = label.id.clone();
        let menu_id = label.id.clone();
        div()
            .child(
                div()
                    .id(ElementId::Name(format!("label-{}", label.id).into()))
                    .mx(px(8.))
                    .mt(px(12.))
                    .h(px(24.))
                    .pl(px(8.))
                    .pr(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK_SOFT))
                    .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                    .on_click(cx.listener(move |chat, event: &ClickEvent, _, cx| {
                        if event.modifiers().control {
                            chat.open_sidebar_menu(
                                MenuFor::Label(toggle_id.clone()),
                                event.position(),
                                cx,
                            )
                        } else {
                            chat.toggle_label(&toggle_id, cx)
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |chat, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            chat.open_sidebar_menu(
                                MenuFor::Label(menu_id.clone()),
                                event.position,
                                cx,
                            )
                        }),
                    )
                    .child(
                        icon(
                            if label.collapsed {
                                "chevron-right"
                            } else {
                                "chevron-down"
                            },
                            11.,
                        )
                        .text_color(rgb(INK_SOFT)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(label.name.clone()),
                    ),
            )
            .children(
                rows.into_iter()
                    .map(|channel| self.sidebar_row(channel, cx)),
            )
            .into_any_element()
    }

    /// The menu for a right-clicked sidebar row or label, where it was
    /// clicked.
    fn render_sidebar_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.sidebar_menu.as_ref()?;
        let item = |id: String, label: String| {
            div()
                .id(ElementId::Name(id.into()))
                .h(px(28.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(BLUE_TINT)))
                .child(div().flex_1().min_w_0().truncate().child(label))
        };
        let heading = |text: &str| {
            div()
                .px(px(10.))
                .pt(px(6.))
                .pb(px(2.))
                .text_size(px(12.))
                .text_color(rgb(INK_SOFT))
                .child(text.to_string())
        };
        let separator = || div().my(px(4.)).h(px(1.)).bg(rgb(LINE));
        let mut body = div().flex().flex_col();
        if menu.naming.is_some() {
            let creating = matches!(menu.target, MenuFor::Channel(_));
            body = body
                .child(heading(if creating {
                    "New label"
                } else {
                    "Rename label"
                }))
                .child(div().px(px(6.)).py(px(4.)).child(field(&self.label_input)))
                .when_some(menu.problem.clone(), |body, problem| {
                    body.child(
                        div()
                            .px(px(10.))
                            .pb(px(4.))
                            .text_size(px(12.))
                            .text_color(rgb(CORAL))
                            .child(problem),
                    )
                })
                .child(
                    div()
                        .px(px(10.))
                        .pb(px(4.))
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .child("Return to save, Esc to cancel"),
                );
        } else {
            match &menu.target {
                MenuFor::Channel(channel_id) => {
                    let channel_id = channel_id.clone();
                    let current = self.label_of(&channel_id).map(|label| label.id.clone());
                    let agent_conversation = self
                        .channel(&channel_id)
                        .and_then(|channel| self.other_person(channel))
                        .is_some_and(|other| self.my_agents().contains(&other));
                    if !self.labels.is_empty() {
                        body = body.child(heading("Move to label"));
                    }
                    // However many labels there are, the rest of the menu
                    // stays in reach: past eight, they scroll.
                    let mut choices = div()
                        .id("menu-labels")
                        .max_h(px(8. * 28.))
                        .overflow_y_scroll();
                    for label in &self.labels {
                        let here = current.as_deref() == Some(label.id.as_str());
                        let (channel, label_id) = (channel_id.clone(), label.id.clone());
                        choices = choices.child(
                            item(format!("menu-label-{}", label.id), label.name.clone())
                                .when(here, |row| {
                                    row.child(icon("check", 13.).text_color(rgb(BLUE)))
                                })
                                .on_click(cx.listener(move |chat, _, _, cx| {
                                    chat.move_to_label(&channel, Some(&label_id), cx)
                                })),
                        );
                    }
                    body = body.child(choices);
                    if self.labels.len() < MAX_LABELS {
                        body = body.child(
                            item("menu-new-label".into(), "New label…".into()).on_click(
                                cx.listener(|chat, _, window, cx| chat.start_naming(window, cx)),
                            ),
                        );
                    }
                    if current.is_some() {
                        let channel = channel_id.clone();
                        body = body.child(
                            item("menu-unlabel".into(), "Remove from label".into()).on_click(
                                cx.listener(move |chat, _, _, cx| {
                                    chat.move_to_label(&channel, None, cx)
                                }),
                            ),
                        );
                    }
                    let muted = self.muted.contains(&channel_id);
                    let channel = channel_id.clone();
                    body = body.child(separator()).child(
                        item(
                            "menu-mute".into(),
                            if muted { "Unmute" } else { "Mute" }.into(),
                        )
                        .on_click(cx.listener(move |chat, _, _, cx| {
                            chat.sidebar_menu = None;
                            chat.set_muted(channel.clone(), !muted, cx)
                        })),
                    );
                    // Your agent's conversation stays under Agents.
                    if !agent_conversation {
                        let channel = channel_id.clone();
                        body = body.child(item("menu-close".into(), "Close".into()).on_click(
                            cx.listener(move |chat, _, window, cx| {
                                chat.set_closed(channel.clone(), true, window, cx)
                            }),
                        ));
                    }
                }
                MenuFor::Label(label_id) => {
                    let label_id = label_id.clone();
                    body = body
                        .child(
                            item("menu-rename-label".into(), "Rename label…".into()).on_click(
                                cx.listener(|chat, _, window, cx| chat.start_naming(window, cx)),
                            ),
                        )
                        .child(
                            item("menu-delete-label".into(), "Delete label".into())
                                .text_color(rgb(CORAL))
                                .on_click(cx.listener(move |chat, _, _, cx| {
                                    chat.delete_label(&label_id, cx)
                                })),
                        );
                }
            }
        }
        Some(
            deferred(
                anchored().position(menu.at).snap_to_window().child(
                    div()
                        .id("sidebar-menu")
                        .w(px(220.))
                        .p(px(4.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgb(LINE))
                        .bg(rgb(PAPER))
                        .shadow_md()
                        .occlude()
                        .on_mouse_down_out(cx.listener(|chat, _, _, cx| {
                            chat.sidebar_menu = None;
                            cx.notify();
                        }))
                        .child(body),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// The choices for pausing notifications, over the bottom of the
    /// sidebar.
    fn render_pause_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.pause_menu {
            return None;
        }
        // Worked out when clicked, not when the menu opened.
        let now = ZonedDateTime::now();
        let morning = if now.hour() < 9 {
            "Until 9 this morning"
        } else {
            "Until tomorrow morning"
        };
        let mut choices: Vec<(&'static str, &'static str, PauseFor)> = vec![
            ("pause-30", "For 30 minutes", PauseFor::Minutes(30)),
            ("pause-60", "For 1 hour", PauseFor::Minutes(60)),
            ("pause-120", "For 2 hours", PauseFor::Minutes(120)),
        ];
        // Unless nine o'clock is skipped, as clocks going forward can.
        if next_morning(&now).is_some() {
            choices.push(("pause-morning", morning, PauseFor::Morning));
        }
        if self.paused() {
            choices.push(("pause-resume", "Resume notifications", PauseFor::Resume));
        }
        let rows = choices.into_iter().map(|(id, label, pause)| {
            div()
                .id(id)
                .h(px(30.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(BLUE_TINT)))
                .on_click(cx.listener(move |chat, _, _, cx| {
                    let now = ZonedDateTime::now();
                    let until = match pause {
                        PauseFor::Minutes(minutes) => {
                            Some(now.timestamp().as_millisecond() + minutes * 60_000)
                        }
                        PauseFor::Morning => next_morning(&now),
                        PauseFor::Resume => None,
                    };
                    chat.pause_until(until, cx)
                }))
                .child(label)
        });
        Some(
            div()
                .id("pause-menu")
                .absolute()
                .left(px(8.))
                .right(px(8.))
                .bottom(px(46.))
                .p(px(4.))
                .rounded(px(8.))
                .border_1()
                .border_color(rgb(LINE))
                .bg(rgb(PAPER))
                .shadow_md()
                .occlude()
                .on_mouse_down_out(cx.listener(|chat, event: &MouseDownEvent, _, cx| {
                    // A press on the button is the start of its click,
                    // which closes the menu itself.
                    let on_button = chat
                        .anchors
                        .borrow()
                        .drawn
                        .get("pause-button")
                        .is_some_and(|(_, bounds)| bounds.contains(&event.position));
                    if !on_button {
                        chat.pause_menu = false;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .px(px(10.))
                        .pt(px(4.))
                        .pb(px(2.))
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .child("Pause notifications"),
                )
                .children(rows)
                .into_any_element(),
        )
    }

    fn section_heading(
        &self,
        label: &'static str,
        id: &'static str,
        pane: Pane,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .pl(px(16.))
            .pr(px(8.))
            .pt(px(14.))
            .pb(px(2.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK_SOFT))
                    .child(label),
            )
            .child(
                div()
                    .id(id)
                    .size(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                    .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                    .on_click(cx.listener(move |chat, _, window, cx| {
                        chat.show(pane, window, cx);
                    }))
                    // Icons don't inherit text color, so it is set on the icon itself.
                    .child(icon("plus", 15.).text_color(rgb(INK_SOFT))),
            )
    }

    fn sidebar_row(&self, channel: &Channel, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected =
            self.selected.as_deref() == Some(channel.id.as_str()) && self.pane == Pane::Messages;
        let muted = self.muted.contains(&channel.id);
        // Muted, it's quiet: faded, and only mentions count.
        let unread = self.unread.contains_key(&channel.id) && !muted;
        let count = self.sidebar_count(channel);
        let id = channel.id.clone();
        let menu_id = channel.id.clone();

        // Icons sit in a box as wide as a DM avatar so every name lines up.
        let mark: AnyElement = match channel.kind {
            ChannelKind::Public | ChannelKind::Private => div()
                .w(px(20.))
                .flex_none()
                .flex()
                .justify_center()
                .child(
                    icon(
                        if channel.kind == ChannelKind::Public {
                            "hash"
                        } else {
                            "lock"
                        },
                        14.,
                    )
                    .text_color(rgb(INK_SOFT)),
                )
                .into_any_element(),
            ChannelKind::Direct if Self::is_group(channel) => {
                self.group_mark(channel, 20., if selected { BLUE_WASH } else { SIDEBAR })
            }
            ChannelKind::Direct => {
                let other = self.other_person(channel).unwrap_or_default();
                self.avatar_online(&other, 20., if selected { BLUE_WASH } else { SIDEBAR })
            }
        };

        div()
            .id(ElementId::Name(format!("channel-{}", channel.id).into()))
            .mx(px(8.))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .map(|row| {
                if selected {
                    row.bg(rgb(BLUE_WASH))
                        .text_color(rgb(BLUE_DEEP))
                        .font_weight(FontWeight::SEMIBOLD)
                } else if unread {
                    row.text_color(rgb(INK))
                        .font_weight(FontWeight::BOLD)
                        .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                        .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                } else if muted {
                    row.text_color(rgb(FIELD))
                        .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                        .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                } else {
                    row.text_color(rgb(INK_SOFT))
                        .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                        .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                }
            })
            .on_click(cx.listener(move |chat, event: &ClickEvent, window, cx| {
                // Control-click is a right-click on a Mac.
                if event.modifiers().control {
                    chat.open_sidebar_menu(MenuFor::Channel(id.clone()), event.position(), cx)
                } else {
                    chat.select(id.clone(), window, cx)
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |chat, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    chat.open_sidebar_menu(MenuFor::Channel(menu_id.clone()), event.position, cx)
                }),
            )
            .child(mark)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().min_w_0().truncate().child(self.title(channel)))
                    // The other person's status, in a conversation with one.
                    .children(match self.others_in(channel).as_slice() {
                        [other] if channel.kind == ChannelKind::Direct => self.status_badge(
                            other,
                            ElementId::Name(format!("status-{}", channel.id).into()),
                        ),
                        _ => None,
                    }),
            )
            .when(unread && !selected && count == 0, |row| {
                row.child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(BLUE)))
            })
            .when(!selected && count > 0, |row| {
                row.child(
                    div()
                        .flex_none()
                        .min_w(px(18.))
                        .h(px(16.))
                        .px(px(5.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(BLUE))
                        .text_color(rgb(PAPER))
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .font_features(tabular_digits())
                        .child(if count >= MAX_UNREAD_COUNTED {
                            "99+".to_string()
                        } else {
                            count.to_string()
                        }),
                )
            })
    }

    /// One of your agents, under Agents: its conversation with you, as a
    /// direct message's row, or a row that starts it.
    fn agent_row(&self, agent_id: &str, cx: &mut Context<Self>) -> AnyElement {
        if let Some(channel) = self
            .agent_conversation(agent_id)
            .and_then(|id| self.channel(&id))
        {
            return self.sidebar_row(channel, cx).into_any_element();
        }
        let id = agent_id.to_string();
        div()
            .id(ElementId::Name(format!("agent-{agent_id}").into()))
            .mx(px(8.))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_color(rgb(INK_SOFT))
            .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
            .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
            .on_click(
                cx.listener(move |chat, _, window, cx| chat.open_agent(id.clone(), window, cx)),
            )
            .child(self.avatar_online(agent_id, 20., SIDEBAR))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.name(agent_id)),
            )
            .into_any_element()
    }

    /// "Integrations", under Agents: the services they use, with the vault
    /// and what's deployed, which it leads to.
    fn integrations_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = matches!(self.pane, Pane::Integrations | Pane::Vault | Pane::Sites);
        div()
            .id("integrations-row")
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
            .on_click(cx.listener(|chat, _, window, cx| {
                // Already there, with one open: back to the list.
                if chat.pane == Pane::Integrations {
                    chat.open_integration(None, window, cx)
                } else {
                    chat.show(Pane::Integrations, window, cx)
                }
            }))
            .child(
                div()
                    .w(px(20.))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .child(icon("plug", 14.).text_color(rgb(INK_SOFT))),
            )
            .child("Integrations")
    }

    /// "Add an agent", under Agents while you have none.
    fn add_agent_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.pane == Pane::NewAgent;
        div()
            .id("add-agent")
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
            .on_click(cx.listener(|chat, _, window, cx| chat.show(Pane::NewAgent, window, cx)))
            .child(
                div()
                    .w(px(20.))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .child(icon("agent", 15.).text_color(rgb(INK_SOFT))),
            )
            .child("Add an agent")
    }

    /// "Browse channels", under the channels.
    fn browse_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.pane == Pane::Browse;
        div()
            .id("browse-channels")
            .mx(px(8.))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .map(|row| {
                if chosen {
                    row.bg(rgb(BLUE_WASH))
                        .text_color(rgb(BLUE_DEEP))
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    row.text_color(rgb(INK_SOFT))
                        .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                        .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                }
            })
            .on_click(cx.listener(|chat, _, window, cx| chat.show(Pane::Browse, window, cx)))
            .child(div().w(px(20.)).flex_none().flex().justify_center().child(
                icon("list", 14.).text_color(rgb(if chosen { BLUE_DEEP } else { INK_SOFT })),
            ))
            .child("Browse channels")
    }

    /// "Saved", above the channels: the messages you've saved for later.
    fn saved_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.pane == Pane::Saved;
        div()
            .id("saved-messages")
            .mx(px(8.))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .map(|row| {
                if chosen {
                    row.bg(rgb(BLUE_WASH))
                        .text_color(rgb(BLUE_DEEP))
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    row.hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                        .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                }
            })
            .on_click(cx.listener(|chat, _, window, cx| chat.show(Pane::Saved, window, cx)))
            .child(div().w(px(20.)).flex_none().flex().justify_center().child(
                icon("bookmark", 14.).text_color(rgb(if chosen { BLUE_DEEP } else { INK_SOFT })),
            ))
            .child(div().flex_1().child("Saved"))
            .when(!self.saved.is_empty(), |row| {
                row.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .child(self.saved.len().to_string()),
                )
            })
    }

    /// "Invite people", or "People" for owners and admins, who manage them
    /// there too, under the direct messages.
    fn invite_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.pane == Pane::Invite;
        div()
            .id("invite-people")
            .mx(px(8.))
            .mt(px(10.))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .map(|row| {
                if chosen {
                    row.bg(rgb(BLUE_WASH))
                        .text_color(rgb(BLUE_DEEP))
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    row.text_color(rgb(INK_SOFT))
                        .hover(|style| style.bg(rgb(SIDEBAR_HOVER)))
                        .active(|style| style.bg(rgb(SIDEBAR_PRESSED)))
                }
            })
            .on_click(cx.listener(|chat, _, window, cx| chat.show(Pane::Invite, window, cx)))
            .child(div().w(px(20.)).flex_none().flex().justify_center().child(
                icon("plus", 14.).text_color(rgb(if chosen { BLUE_DEEP } else { INK_SOFT })),
            ))
            .child(if self.role.manages_people() {
                "People"
            } else {
                "Invite people"
            })
    }

    /// Inviting as a member or as a guest, and for a guest, where to and
    /// for how long: as Slack has it, the kind of invitation first, then
    /// the channels, searched for and picked from a list.
    fn guest_choice(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let kinds = [
            (InviteAs::Member, "Member"),
            (InviteAs::MultiGuest, "Multi-channel guest"),
            (InviteAs::SingleGuest, "Single-channel guest"),
        ];
        let part =
            div()
                .pt(px(6.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(label("Invite as"))
                .child(div().flex().child(pills().children(kinds.into_iter().map(
                    |(kind, text)| {
                        let chosen = self.invite_as == kind;
                        pill(
                            ElementId::Name(format!("invite-as-{}", kind.id()).into()),
                            text,
                            chosen,
                        )
                        .when(!chosen, |pill| {
                            pill.on_click(cx.listener(move |chat, _, _, cx| {
                                chat.invite_as = kind;
                                // One channel only: the first picked stays.
                                if kind == InviteAs::SingleGuest {
                                    chat.guest_channels.truncate(1);
                                }
                                cx.notify();
                            }))
                        })
                    },
                ))));
        let single = match self.invite_as {
            InviteAs::Member => return part,
            InviteAs::MultiGuest => false,
            InviteAs::SingleGuest => true,
        };
        let lengths: [(Option<u32>, &str); 4] = [
            (None, "No end"),
            (Some(7), "1 week"),
            (Some(30), "30 days"),
            (Some(90), "90 days"),
        ];
        part.child(
            div()
                .text_size(px(12.))
                .text_color(rgb(INK_SOFT))
                .child(if single {
                    "A single-channel guest is in one channel only, and sees only the people \
                     there. They can’t have agents or invite anyone."
                } else {
                    "A guest sees only the channels they’re in, and the people there. They \
                     can’t have agents or invite anyone."
                }),
        )
        .child(label(if single {
            "Add to a channel"
        } else {
            "Add to channels"
        }))
        .child(self.guest_channel_picker(single, cx))
        .child(label("Their access ends"))
        .child(
            div()
                .flex()
                .child(pills().children(lengths.into_iter().map(|(days, text)| {
                    let chosen = self.guest_days == days;
                    pill(
                        ElementId::Name(format!("guest-days-{}", days.unwrap_or(0)).into()),
                        text,
                        chosen,
                    )
                    .when(!chosen, |pill| {
                        pill.on_click(cx.listener(move |chat, _, _, cx| {
                            chat.guest_days = days;
                            cx.notify();
                        }))
                    })
                }))),
        )
    }

    /// The channels a guest is invited into: those picked, each with an ×,
    /// then a box to search with and the channels it finds, to pick from.
    /// Channels a guest may be in are those you can see, but not #general,
    /// archived ones or direct messages.
    fn guest_channel_picker(&self, single: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let typed = self.guest_search.read(cx).text().trim().to_lowercase();
        let typed = typed.trim_start_matches('#');
        let mut channels: Vec<&Channel> = self
            .channels
            .iter()
            .filter(|channel| channel.kind != ChannelKind::Direct)
            .filter(|channel| !channel.archived && !channel.is_general())
            .collect();
        channels.sort_by(|a, b| a.name.cmp(&b.name));
        let picked: Vec<&Channel> = self
            .guest_channels
            .iter()
            .filter_map(|id| channels.iter().find(|channel| channel.id == *id).copied())
            .collect();
        let found: Vec<&Channel> = channels
            .iter()
            .filter(|channel| typed.is_empty() || channel.name.contains(typed))
            .copied()
            .collect();
        let channel_icon = |channel: &Channel, size: f32| {
            icon(
                if channel.kind == ChannelKind::Private {
                    "lock"
                } else {
                    "hash"
                },
                size,
            )
        };
        let tokens = div()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .children(picked.iter().map(|channel| {
                let id = channel.id.clone();
                div()
                    .id(ElementId::Name(
                        format!("guest-picked-{}", channel.id).into(),
                    ))
                    .pl(px(8.))
                    .pr(px(4.))
                    .py(px(2.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .rounded(px(6.))
                    .bg(rgb(BLUE_WASH))
                    .text_color(rgb(BLUE_DEEP))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(channel_icon(channel, 12.).text_color(rgb(BLUE_DEEP)))
                    .child(channel.name.clone())
                    .child(
                        div()
                            .id(ElementId::Name(
                                format!("guest-unpick-{}", channel.id).into(),
                            ))
                            .size(px(18.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(BLUE_TINT)))
                            .tooltip(|_, cx| Tip::view("Take it off".into(), cx))
                            .on_click(cx.listener(move |chat, _, _, cx| {
                                chat.guest_channels.retain(|picked| *picked != id);
                                cx.notify();
                            }))
                            .child(icon("close", 10.).text_color(rgb(BLUE_DEEP))),
                    )
            }));
        let rows = found.iter().map(|channel| {
            let id = channel.id.clone();
            let chosen = self.guest_channels.contains(&channel.id);
            div()
                .id(ElementId::Name(
                    format!("guest-channel-{}", channel.id).into(),
                ))
                .h(px(32.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(BLUE_TINT)))
                .when(chosen, |row| row.bg(rgb(BLUE_WASH)))
                .on_click(cx.listener(move |chat, _, _, cx| {
                    if single {
                        chat.guest_channels = vec![id.clone()];
                    } else if let Some(at) = chat.guest_channels.iter().position(|c| *c == id) {
                        chat.guest_channels.remove(at);
                    } else {
                        chat.guest_channels.push(id.clone());
                    }
                    cx.notify();
                }))
                .child(channel_icon(channel, 14.).text_color(rgb(INK_SOFT)))
                .child(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(channel.name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .child(channel.topic.clone()),
                )
                .when(chosen, |row| {
                    row.child(icon("check", 14.).text_color(rgb(BLUE_DEEP)))
                })
        });
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .when(!picked.is_empty(), |picker| picker.child(tokens))
            .child(field(&self.guest_search))
            .child(
                div()
                    .id("guest-channel-list")
                    .max_h(px(200.))
                    .overflow_y_scroll()
                    .py(px(4.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(PAPER))
                    .children(rows)
                    .when(found.is_empty(), |list| {
                        list.child(
                            div()
                                .px(px(10.))
                                .py(px(6.))
                                .text_color(rgb(INK_SOFT))
                                .child(if channels.is_empty() {
                                    "There are no channels to invite a guest into yet."
                                } else {
                                    "No channel by that name."
                                }),
                        )
                    }),
            )
    }

    fn render_invite(&self, cx: &mut Context<Self>) -> AnyElement {
        let workspace = self.workspace_name.clone();
        let several = addresses_in(self.invite_input.read(cx).text()).len() > 1;
        let button = match (self.busy, several) {
            (true, _) => "One sec…",
            (false, true) => "Send invites",
            (false, false) => "Send invite",
        };
        let title = if self.role.manages_people() {
            format!("People in {workspace}")
        } else {
            format!("Invite people to {workspace}")
        };
        let mut pane =
            self.pane(title, cx)
                .child(div().max_w(px(460.)).text_color(rgb(INK_SOFT)).child(
                    if self.sends_email() {
                        format!(
                            "They’ll get an email. Once they sign in with that address, they \
                             can join {workspace}."
                        )
                    } else {
                        format!(
                            "You’ll get a link to send each of them, which signs them in, to \
                             join {workspace}."
                        )
                    },
                ))
                .child(
                    div()
                        .w_full()
                        .max_w(px(460.))
                        .pt(px(6.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(label("Email addresses"))
                        .child(field(&self.invite_input))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(INK_SOFT))
                                .child("Separate several with commas or spaces."),
                        )
                        .when(self.role.manages_people(), |form| {
                            form.child(self.guest_choice(cx))
                        })
                        .child(
                            div()
                                .pt(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(16.))
                                .child(primary_button("send-invites", button).on_click(
                                    cx.listener(|chat, _, window, cx| {
                                        chat.send_invites(window, cx)
                                    }),
                                ))
                                .child(link_button("invite-done", "Done").on_click(cx.listener(
                                    |chat, _, window, cx| chat.back_to_messages(window, cx),
                                ))),
                        )
                        .children(self.invite_links(cx))
                        .when(!self.invited.is_empty(), |form| {
                            form.child(
                                div()
                                    .px(px(12.))
                                    .py(px(8.))
                                    .rounded(px(8.))
                                    .bg(rgb(BLUE_WASH))
                                    .text_color(rgb(BLUE_DEEP))
                                    .child(format!("Invited {}.", and_list(&self.invited)))
                                    .when(!self.not_emailed.is_empty(), |note| {
                                        let one = self.not_emailed.len() == 1;
                                        note.child(if self.sends_email() {
                                            format!(
                                                " {} {} emailed this time; they’ll see the \
                                                 invitation when they sign in with that address.",
                                                and_list(&self.not_emailed),
                                                if one { "wasn’t" } else { "weren’t" },
                                            )
                                        } else {
                                            format!(
                                                " {} {} in a workspace here already, so there’s \
                                                 no link: they’ll see the invitation when they \
                                                 sign in as before.",
                                                and_list(&self.not_emailed),
                                                if one { "is" } else { "are" },
                                            )
                                        })
                                    }),
                            )
                        })
                        .children(self.problem_note()),
                );
        if let Some(inbox) = self.dev_inbox.clone() {
            pane = pane.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .flex()
                    .gap(px(4.))
                    .child("Development server: emails go to")
                    .child(
                        link_button("open-inbox", "its inbox")
                            .on_click(move |_, _, cx| cx.open_url(&inbox)),
                    ),
            );
        }
        let Some(roster) = &self.roster else {
            return pane.into_any_element();
        };
        if !roster.invites.is_empty() {
            pane = pane.child(section_title("Waiting to join")).child(
                div().w_full().max_w(px(460.)).flex().flex_col().children(
                    roster.invites.iter().map(|invite| {
                        let id = invite.id.clone();
                        div()
                            .h(px(34.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .border_b_1()
                            .border_color(rgb(LINE))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(invite.email.clone()),
                            )
                            .child(
                                link_button(
                                    ElementId::Name(format!("cancel-invite-{}", invite.id).into()),
                                    "Cancel invite",
                                )
                                .on_click(cx.listener(
                                    move |chat, _, window, cx| {
                                        chat.cancel_invite(id.clone(), window, cx)
                                    },
                                )),
                            )
                    }),
                ),
            );
        }
        if self.role.manages_people() {
            pane = pane.child(section_title("Who can invite people")).child(
                div()
                    .w_full()
                    .max_w(px(460.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        radio_option(
                            "invite-managers",
                            !self.members_can_invite,
                            "Owners and admins",
                            "Only they can invite people.".to_string(),
                        )
                        .on_click(cx.listener(|chat, _, window, cx| {
                            chat.set_members_can_invite(false, window, cx)
                        })),
                    )
                    .child(
                        radio_option(
                            "invite-everyone",
                            self.members_can_invite,
                            "Everyone",
                            format!("Anyone in {workspace} can invite people."),
                        )
                        .on_click(cx.listener(|chat, _, window, cx| {
                            chat.set_members_can_invite(true, window, cx)
                        })),
                    ),
            );
        }
        if self.role == Role::Owner {
            pane = pane.child(section_title("Export")).child(
                div()
                    .w_full()
                    .max_w(px(460.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().text_color(rgb(INK_SOFT)).child(format!(
                        "Everything said in {workspace}’s public channels, archived ones \
                         too, and who’s in it, as a JSON file in your Downloads. Private \
                         channels and direct messages aren’t included."
                    )))
                    .child(
                        link_button(
                            "export-workspace",
                            if self.exporting {
                                "Exporting…"
                            } else {
                                "Export public channels"
                            },
                        )
                        .on_click(cx.listener(|chat, _, _, cx| chat.export(cx))),
                    )
                    .children(
                        self.export_problem
                            .clone()
                            .map(|problem| div().text_color(rgb(CORAL)).child(problem)),
                    ),
            );
        }
        let mut members: Vec<&Member> = roster.members.iter().collect();
        members.sort_by_key(|member| member.name.to_lowercase());
        pane.child(section_title(format!("In {workspace} · {}", members.len())))
            .child(
                div()
                    .w_full()
                    .max_w(px(560.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(members.into_iter().map(|member| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(self.member_row(member, cx))
                            .children(self.member_link(member, cx))
                    })),
            )
            .into_any_element()
    }

    /// Someone in the people pane: their name, address and role, with what
    /// you may change about them.
    fn member_row(&self, member: &Member, cx: &mut Context<Self>) -> AnyElement {
        let you = self.me.as_deref() == Some(member.user_id.as_str());
        let owner = self.role == Role::Owner;
        let primary = self.primary_owner_is_me();
        // Nobody removes the primary owner, and only they remove owners.
        let removable = !you
            && !member.primary
            && self.role.may_remove(member.role)
            && (member.role != Role::Owner || primary);
        // Owners change admins' and members' roles; the primary owner,
        // owners' too; nobody, the primary owner's.
        let changeable = owner && !member.primary && (member.role != Role::Owner || primary);
        let user_id = member.user_id.clone();
        let row = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(self.avatar(&member.user_id, 28.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex_none()
                                    .max_w(px(220.))
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(if you {
                                        format!("{} (you)", member.name)
                                    } else {
                                        member.name.clone()
                                    }),
                            )
                            .children(self.status_of(&member.user_id).map(|status| {
                                let line = status_line(status);
                                let tip = line.clone();
                                div()
                                    .id(SharedString::from(format!(
                                        "member-status-{}",
                                        member.user_id
                                    )))
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(rgb(INK_SOFT))
                                    .tooltip(move |_, cx| Tip::view(tip.clone().into(), cx))
                                    .child(line)
                            })),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child(member.email.clone()),
                    ),
            )
            // Who may change their role picks it; everyone else sees it.
            // A guest's says so, and owners and admins can make them a
            // member.
            .map(|row| {
                if let Some(access) = &member.guest {
                    let user_id = member.user_id.clone();
                    row.child(guest_badge(access))
                        .when(self.role.manages_people(), |row| {
                            row.child(
                                link_button(
                                    ElementId::Name(
                                        format!("make-member-{}", member.user_id).into(),
                                    ),
                                    "Make member",
                                )
                                .text_size(px(12.))
                                .on_click(cx.listener(
                                    move |chat, _, window, cx| {
                                        chat.change_role(user_id.clone(), Role::Member, window, cx)
                                    },
                                )),
                            )
                        })
                } else if member.primary {
                    row.child(primary_badge())
                } else if changeable {
                    row.child(self.role_picker(member, primary, cx))
                } else if member.role.is_member() {
                    row
                } else {
                    row.child(role_badge(member.role))
                }
            })
            // A column of its own, so the roles line up whether or not
            // someone can be removed.
            .when(self.role.manages_people(), |row| {
                let user_id = user_id.clone();
                row.child(div().w(px(64.)).flex_none().flex().justify_end().when(
                    removable,
                    |slot| {
                        slot.child(
                            div()
                                .id(ElementId::Name(format!("remove-{}", member.user_id).into()))
                                .text_color(rgb(CORAL))
                                .cursor_pointer()
                                .hover(|style| style.underline())
                                .on_click(cx.listener(move |chat, _, _, cx| {
                                    chat.removing = Some(user_id.clone());
                                    chat.handing_over = None;
                                    chat.problem = None;
                                    cx.notify();
                                }))
                                .child("Remove"),
                        )
                    },
                ))
            });
        // The primary owner can hand the workspace to anyone else but a
        // guest.
        let row = if primary && !you && member.guest.is_none() {
            let handing = member.user_id.clone();
            div().flex().flex_col().gap(px(2.)).child(row).child(
                // Only as wide as its words.
                div().ml(px(38.)).flex().child(
                    link_button(
                        ElementId::Name(format!("hand-over-{}", member.user_id).into()),
                        "Make primary owner…",
                    )
                    .text_size(px(12.))
                    .on_click(cx.listener(move |chat, _, _, cx| {
                        chat.handing_over = Some(handing.clone());
                        chat.removing = None;
                        chat.problem = None;
                        cx.notify();
                    })),
                ),
            )
        } else {
            div().child(row)
        };
        if primary && self.handing_over.as_ref() == Some(&member.user_id) {
            let to = member.user_id.clone();
            return div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(row)
                .child(
                    div()
                        .ml(px(38.))
                        .px(px(12.))
                        .py(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .rounded(px(8.))
                        .bg(rgb(BLUE_WASH))
                        .child(format!(
                            "Make {} the primary owner of {}? They become an owner if they \
                             aren’t, and only they can then make or unmake owners or hand \
                             it on. You stay an owner.",
                            member.name, self.workspace_name
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(16.))
                                .child(
                                    primary_button(
                                        "confirm-hand-over",
                                        if self.busy {
                                            "One sec…".to_string()
                                        } else {
                                            format!("Make {} primary owner", member.name)
                                        },
                                    )
                                    .on_click(cx.listener(
                                        move |chat, _, window, cx| {
                                            chat.transfer_ownership(to.clone(), window, cx)
                                        },
                                    )),
                                )
                                .child(link_button("cancel-hand-over", "Cancel").on_click(
                                    cx.listener(|chat, _, _, cx| {
                                        chat.handing_over = None;
                                        cx.notify();
                                    }),
                                )),
                        ),
                )
                .into_any_element();
        }
        if self.removing.as_ref() != Some(&member.user_id) {
            return row.into_any_element();
        }
        let workspace = self.workspace_name.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(row)
            .child(
                div()
                    .ml(px(38.))
                    .px(px(12.))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .rounded(px(8.))
                    .bg(rgb(CORAL_WASH))
                    .child(format!(
                        "Remove {} from {workspace}? They’re signed out of it right away \
                         and can’t come back unless they’re invited again. What they’ve \
                         said stays.",
                        member.name
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(
                                div()
                                    .id("confirm-remove")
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
                                        chat.remove_member(user_id.clone(), window, cx)
                                    }))
                                    .child(if self.busy {
                                        "One sec…".to_string()
                                    } else {
                                        format!("Remove {}", member.name)
                                    }),
                            )
                            .child(link_button("cancel-remove", "Cancel").on_click(cx.listener(
                                |chat, _, _, cx| {
                                    chat.removing = None;
                                    cx.notify();
                                },
                            ))),
                    ),
            )
            .into_any_element()
    }

    /// Member, Admin and Owner side by side, the one someone has chosen:
    /// clicking another gives it to them. Owner only for the primary owner
    /// to give.
    fn role_picker(
        &self,
        member: &Member,
        primary: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let roles: &[Role] = if primary {
            &[Role::Member, Role::Admin, Role::Owner]
        } else {
            &[Role::Member, Role::Admin]
        };
        div()
            .flex_none()
            .flex()
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(8.))
            .bg(rgb(SIDEBAR))
            .children(roles.iter().map(|&role| {
                let chosen = member.role == role;
                let user_id = member.user_id.clone();
                div()
                    .id(ElementId::Name(
                        format!("role-{}-{}", member.user_id, role.as_str()).into(),
                    ))
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(px(6.))
                    .text_size(px(12.))
                    .map(|pill| {
                        if chosen {
                            pill.bg(rgb(PAPER))
                                .text_color(rgb(BLUE_DEEP))
                                .font_weight(FontWeight::SEMIBOLD)
                                .shadow_sm()
                        } else {
                            pill.text_color(rgb(INK_SOFT))
                                .cursor_pointer()
                                .hover(|style| style.text_color(rgb(INK)))
                                .on_click(cx.listener(move |chat, _, window, cx| {
                                    chat.change_role(user_id.clone(), role, window, cx)
                                }))
                        }
                    })
                    .child(role_name(role))
            }))
    }

    fn render_main(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.pane {
            // With its open thread beside it, or in a narrow window, in
            // its place.
            Pane::Messages => match self.render_thread(cx) {
                Some(thread) if self.side_by_side => div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .child(self.render_channel(cx))
                    .child(thread)
                    .into_any_element(),
                Some(thread) => thread,
                None => self.render_channel(cx),
            },
            Pane::NewChannel => self.render_new_channel(cx),
            Pane::NewDirect => self.render_new_direct(cx),
            Pane::AddPeople => self.render_add_people(cx),
            Pane::Invite => self.render_invite(cx),
            Pane::Profile => self.render_profile(cx),
            Pane::Search => self.render_search(cx),
            Pane::ChannelDetails => self.render_channel_details(cx),
            Pane::Browse => self.render_browse(cx),
            Pane::Pins => self.render_pins(cx),
            Pane::Workspace => self.workspace_surface().into_any_element(),
            Pane::Saved => self.render_saved(cx),
            Pane::NewAgent => self.render_new_agent(cx),
            Pane::EditAgent => self.render_edit_agent(cx),
            Pane::Agents => self.render_agents(cx),
            Pane::Integrations => self.render_integrations(cx),
            Pane::Knowledge => self.render_knowledge(cx),
            Pane::Vault => self.render_vault(cx),
            Pane::Sites => self.render_sites(cx),
        }
    }

    /// The search box in the bar along the top.
    fn render_search_box(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.search_focused_now(window, cx);
        div()
            .id("search-box")
            // A press here is for the box, not the start of dragging the
            // window, and shows what it found again.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|chat, _, window, cx| {
                    cx.stop_propagation();
                    window.focus(&chat.search_input.focus_handle(cx), cx);
                    chat.search_focused(window, cx);
                }),
            )
            .w(px(292.))
            .min_w(px(110.))
            .flex_shrink(1.)
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(7.))
            .border_1()
            .map(|field| {
                if focused {
                    field.bg(rgba(0xffffff40)).border_color(rgba(0xffffff99))
                } else {
                    field
                        .bg(rgba(0xffffff26))
                        .border_color(rgba(0x00000000))
                        .hover(|style| style.bg(rgba(0xffffff33)))
                }
            })
            .cursor_text()
            .child(icon("search", 13.).text_color(rgb(ON_BAR_SOFT)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.))
                    .child(self.search_input.clone()),
            )
    }

    /// What the search box found, newest first. Each opens its channel at
    /// it.
    fn render_search(&self, cx: &mut Context<Self>) -> AnyElement {
        let search = &self.search;
        let header = div()
            .h(px(40.))
            .flex_none()
            .px(px(16.))
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(icon("search", 15.).text_color(rgb(INK_SOFT)))
            .child(heading_text(15.).child("Search"))
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child("Narrow it with in:#channel, from:name, or \"exact words\""),
            );
        let note = |text: String| {
            div()
                .px(px(16.))
                .py(px(24.))
                .text_color(rgb(INK_SOFT))
                .child(text)
                .into_any_element()
        };
        let shortcuts = self.search_shortcuts();
        let shortcut_chosen = search
            .shortcut
            .as_ref()
            .is_some_and(|chosen| shortcuts.contains(chosen));
        // The messages found, or what's to say about them.
        let messages_note = if search.parsed.is_empty() {
            Some("Type a word to look for, or in:#channel or from:name.".to_string())
        } else if search.results.is_empty() && (search.loading || !self.connected) {
            Some(if self.connected {
                "Searching…".to_string()
            } else {
                "You’re offline. It searches once you’re back.".to_string()
            })
        } else if search.results.is_empty() {
            Some(format!(
                "Nothing found for “{}”. Check the spelling, or try fewer words.",
                search.query.trim()
            ))
        } else {
            None
        };
        let body = if shortcuts.is_empty()
            && let Some(text) = messages_note.clone()
        {
            note(text)
        } else {
            let heading = |text: &'static str| {
                div()
                    .px(px(16.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK_SOFT))
                    .child(text)
                    .into_any_element()
            };
            let people = shortcuts
                .iter()
                .filter(|s| matches!(s, Shortcut::Person(_)))
                .count();
            let mut rows: Vec<AnyElement> = Vec::new();
            for (ix, shortcut) in shortcuts.iter().enumerate() {
                if ix == 0 && people > 0 {
                    rows.push(heading("People"));
                }
                if ix == people {
                    rows.push(heading("Channels"));
                }
                rows.push(self.render_shortcut(ix, shortcut, cx));
            }
            if !shortcuts.is_empty() {
                rows.push(heading("Messages"));
            }
            div()
                .id("search-results")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.search_scroll)
                .py(px(6.))
                .children(rows)
                .children(messages_note.map(|text| {
                    div()
                        .px(px(16.))
                        .py(px(8.))
                        .text_color(rgb(INK_SOFT))
                        .child(text)
                }))
                .children(search.results.iter().enumerate().map(|(ix, found)| {
                    let chosen = !shortcut_chosen && ix == search.chosen;
                    self.render_result(ix, found, chosen, cx)
                }))
                .when(search.more, |results| {
                    results.child(
                        div().px(px(16.)).py(px(10.)).child(
                            link_button(
                                "more-results",
                                if search.loading {
                                    "Loading…"
                                } else {
                                    "Show older results"
                                },
                            )
                            .on_click(cx.listener(|chat, _, _, cx| {
                                if !chat.search.loading {
                                    let oldest = chat.search.results.last().map(|found| found.id);
                                    chat.run_search(oldest, cx);
                                }
                            })),
                        ),
                    )
                })
                .into_any_element()
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(header)
            // Why someone couldn't be messaged, say.
            .children(
                self.problem_note()
                    .map(|note| div().px(px(16.)).pt(px(10.)).child(note)),
            )
            .child(body)
            .into_any_element()
    }

    /// Someone to message, or a channel to open, above what a search found.
    fn render_shortcut(
        &self,
        ix: usize,
        shortcut: &Shortcut,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chosen = self.search.shortcut.as_ref() == Some(shortcut);
        let open = shortcut.clone();
        let row =
            div()
                .id(ElementId::NamedInteger("shortcut".into(), ix as u64))
                .mx(px(8.))
                .px(px(8.))
                .h(px(36.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap(px(10.))
                .cursor_pointer()
                .map(|row| {
                    if chosen {
                        row.bg(rgb(BLUE_WASH))
                    } else {
                        row.hover(|style| style.bg(rgb(BLUE_TINT)))
                    }
                })
                .on_click(cx.listener(move |chat, _, window, cx| {
                    chat.open_shortcut(open.clone(), window, cx)
                }));
        let hint = |text: &'static str| {
            div()
                .flex_none()
                .text_size(px(12.))
                .text_color(rgb(if chosen { BLUE_DEEP } else { INK_SOFT }))
                .child(text)
        };
        match shortcut {
            Shortcut::Person(user_id) => row
                .child(self.avatar_online(user_id, 24., if chosen { BLUE_WASH } else { PAPER }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(self.name(user_id)),
                        )
                        .children(self.status_badge(
                            user_id,
                            ElementId::Name(format!("shortcut-status-{user_id}").into()),
                        ))
                        .children(self.badge_of(user_id).map(|what| member_badge(what, 11.)))
                        .children(self.org_of(user_id).map(|org| org_badge(org, 11.))),
                )
                .child(hint(if self.direct_with(user_id).is_some() {
                    "Direct message"
                } else {
                    "Message"
                }))
                .into_any_element(),
            Shortcut::Channel(channel_id) => {
                let Some(channel) = self.channel(channel_id) else {
                    return row.into_any_element();
                };
                let left = self.left.contains(&channel.id);
                row.child(
                    div().w(px(24.)).flex_none().flex().justify_center().child(
                        icon(
                            if channel.kind == ChannelKind::Private {
                                "lock"
                            } else {
                                "hash"
                            },
                            15.,
                        )
                        .text_color(rgb(INK_SOFT)),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_baseline()
                        .gap(px(8.))
                        // A long name is cut short rather than run over the
                        // hint; the topic gives way first.
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(channel.name.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(rgb(INK_SOFT))
                                .child(channel.topic.clone()),
                        ),
                )
                .child(hint(if left { "Not in it · Join" } else { "Channel" }))
                .into_any_element()
            }
        }
    }

    /// One message a search found: where and when, who, and its text and
    /// files with what was looked for lit up.
    fn render_result(
        &self,
        ix: usize,
        found: &Message,
        chosen: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let channel = self.channel(&found.channel_id);
        let place = match channel {
            Some(channel) if channel.kind == ChannelKind::Direct => {
                format!("Direct message with {}", self.title(channel))
            }
            Some(channel) => format!("#{}", channel.name),
            None => String::new(),
        };
        let place = match found.parent_id {
            Some(_) => format!("Reply in {place}"),
            None => place,
        };
        let sent = local(found.sent_at_ms);
        let lit = HighlightStyle {
            background_color: Some(rgb(MENTION_YOU_WASH).into()),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        let (text, found_at) = snippet(
            &found.body,
            &search_matches(&found.body, &self.search.parsed),
        );
        let images = found.images.len();
        div()
            .id(ElementId::NamedInteger("result".into(), ix as u64))
            .mx(px(8.))
            .px(px(8.))
            .py(px(8.))
            .rounded(px(8.))
            .flex()
            .gap(px(10.))
            .cursor_pointer()
            .map(|card| {
                if chosen {
                    card.bg(rgb(BLUE_WASH))
                } else {
                    card.hover(|style| style.bg(rgb(BLUE_TINT)))
                }
            })
            .on_click(cx.listener(move |chat, _, window, cx| chat.open_result(ix, window, cx)))
            .child(self.avatar(&found.author_id, 32.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.author_of(found)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(rgb(INK_SOFT))
                                    .font_features(tabular_digits())
                                    .child(format!(
                                        "{place} · {} at {}",
                                        day_label(&sent),
                                        sent.strftime("%-I:%M %p")
                                    )),
                            ),
                    )
                    .when(!text.is_empty(), |column| {
                        column.child(
                            div().line_clamp(4).child(
                                StyledText::new(text).with_highlights(
                                    found_at.into_iter().map(|range| (range, lit)),
                                ),
                            ),
                        )
                    })
                    .children(found.files.iter().map(|file| {
                        let found_at = search_matches(&file.name, &self.search.parsed);
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(13.))
                            .text_color(rgb(INK_SOFT))
                            .child(icon("paperclip", 13.).text_color(rgb(INK_SOFT)))
                            .child(div().min_w_0().truncate().child(
                                StyledText::new(file.name.clone()).with_highlights(
                                    found_at.into_iter().map(|range| (range, lit)),
                                ),
                            ))
                    }))
                    .when(images > 0, |column| {
                        column.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .text_size(px(13.))
                                .text_color(rgb(INK_SOFT))
                                .child(icon("image", 13.).text_color(rgb(INK_SOFT)))
                                .child(if images == 1 {
                                    "1 image".to_string()
                                } else {
                                    format!("{images} images")
                                }),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_channel(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(channel) = self.selected_channel() else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(INK_SOFT))
                .child(if self.me.is_some() {
                    ""
                } else {
                    "Connecting…"
                })
                .into_any_element();
        };

        let header_mark: AnyElement = match channel.kind {
            ChannelKind::Public => icon("hash", 16.)
                .text_color(rgb(INK_SOFT))
                .into_any_element(),
            ChannelKind::Private => icon("lock", 16.)
                .text_color(rgb(INK_SOFT))
                .into_any_element(),
            ChannelKind::Direct if Self::is_group(channel) => self.group_mark(channel, 24., PAPER),
            ChannelKind::Direct => {
                let other = self.other_person(channel).unwrap_or_default();
                self.avatar_online(&other, 24., PAPER)
            }
        };
        let group = Self::is_group(channel);
        // A private channel's or group's name opens the list of who's in it.
        let listed = channel.kind == ChannelKind::Private || group;
        let private = channel.kind == ChannelKind::Private;
        let other = (channel.kind == ChannelKind::Direct && !group)
            .then(|| self.other_person(channel))
            .flatten();
        let count = channel.member_ids.len();
        // A private channel's name opens the list of who's in it.
        let title = div()
            .id("channel-title")
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .child(header_mark)
            // A group's long list of names gives way to the buttons.
            .child(
                heading_text(15.)
                    .min_w_0()
                    .truncate()
                    .child(self.title(channel)),
            )
            .when(listed, |title| {
                title
                    .relative()
                    .ml(px(-6.))
                    .px(px(6.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(self.people_open, |title| title.bg(rgb(BLUE_WASH)))
                    .hover(|style| style.bg(rgb(BLUE_WASH)))
                    .child(remember_bounds(
                        &self.anchors,
                        "channel-title".into(),
                        self.frame,
                    ))
                    .child(div().text_size(px(13.)).text_color(rgb(INK_SOFT)).child(
                        if count == 1 {
                            "· 1 person".to_string()
                        } else {
                            format!("· {count} people")
                        },
                    ))
                    .child(icon("chevron-down", 12.).text_color(rgb(INK_SOFT)))
                    .on_click(cx.listener(|chat, _, window, cx| chat.toggle_people(window, cx)))
            })
            .when_some(other.clone(), |title, other| {
                title
                    .ml(px(-6.))
                    .px(px(6.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(BLUE_WASH)))
                    .on_click(cx.listener(move |chat, _, window, cx| {
                        chat.show_profile(other.clone(), window, cx)
                    }))
            });
        let header = div()
            .h(px(40.))
            .flex_none()
            .px(px(16.))
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(title)
            .when(channel.archived, |header| {
                header.child(
                    div()
                        .flex_none()
                        .px(px(8.))
                        .py(px(1.))
                        .rounded_full()
                        .bg(rgb(SIDEBAR))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(INK_SOFT))
                        .child("Archived"),
                )
            })
            .when(!channel.shared_with.is_empty(), |header| {
                header.child(
                    div()
                        .id("shared-with")
                        .flex_shrink(4.)
                        .min_w(px(60.))
                        .max_w(px(200.))
                        .truncate()
                        .px(px(8.))
                        .py(px(1.))
                        .rounded_full()
                        .bg(rgb(BLUE_WASH))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(BLUE_DEEP))
                        .child(format!("Shared with {}", channel.shared_with.join(", "))),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(rgb(INK_SOFT))
                    .child(channel.topic.clone()),
            )
            .when(private && !channel.archived && !self.guest, |header| {
                header.child(link_button("add-people", "Add people").on_click(
                    cx.listener(|chat, _, window, cx| chat.show(Pane::AddPeople, window, cx)),
                ))
            })
            // Owners and admins add guests to a public channel.
            .when(
                channel.kind == ChannelKind::Public
                    && !channel.archived
                    && !channel.is_general()
                    && self.role.manages_people()
                    && self.has_guests(),
                |header| {
                    header.child(link_button("add-guests", "Add guests").on_click(
                        cx.listener(|chat, _, window, cx| chat.show(Pane::AddPeople, window, cx)),
                    ))
                },
            )
            .when(
                !self.guest
                    && !channel.archived
                    && channel.shared_with.is_empty()
                    && (!group
                        && (channel.kind != ChannelKind::Direct
                            || channel.member_ids.len() == 2
                                && other
                                    .as_ref()
                                    .is_some_and(|id| !self.my_agents().contains(id)))),
                |header| {
                    let (name, tool) = if channel.kind == ChannelKind::Direct {
                        ("Call", Tool::Call)
                    } else {
                        ("Checklist", Tool::Checklist)
                    };
                    header.child(link_button("channel-tool", name).on_click(cx.listener(
                        move |chat, _, window, cx| chat.open_tool(tool, None, window, cx),
                    )))
                },
            )
            .child(
                div()
                    .id("channel-pins")
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(BLUE_TINT)))
                    .tooltip(|_, cx| Tip::view("Pinned messages".into(), cx))
                    .on_click(cx.listener(|chat, _, window, cx| chat.show(Pane::Pins, window, cx)))
                    .child(icon("pin", 16.).text_color(rgb(INK_SOFT))),
            )
            .child({
                let muted = self.muted.contains(&channel.id);
                let id = channel.id.clone();
                div()
                    .id("mute-channel")
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(BLUE_TINT)))
                    .tooltip(move |_, cx| {
                        Tip::view(
                            if muted {
                                "Muted · click to be notified again".into()
                            } else {
                                "Mute: no notifications from here".into()
                            },
                            cx,
                        )
                    })
                    .on_click(
                        cx.listener(move |chat, _, _, cx| chat.set_muted(id.clone(), !muted, cx)),
                    )
                    .child(
                        icon(if muted { "bell-off" } else { "bell" }, 16.)
                            .text_color(rgb(INK_SOFT)),
                    )
            })
            .when(channel.kind != ChannelKind::Direct, |header| {
                header.child(
                    div()
                        .id("channel-details")
                        .size(px(28.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(BLUE_TINT)))
                        .tooltip(|_, cx| Tip::view("Topic, name and more".into(), cx))
                        .on_click(cx.listener(|chat, _, window, cx| {
                            chat.show(Pane::ChannelDetails, window, cx)
                        }))
                        .child(icon("info", 16.).text_color(rgb(INK_SOFT))),
                )
            });
        let people = (listed && self.people_open).then(|| self.render_people(channel, cx));
        // A site, or the list of them, shown instead of the messages and
        // their box.
        let page = match self.page_for_channel(channel) {
            Some(page) => Some(self.render_page(channel, page, cx)),
            None => self.render_site_list(channel, cx),
        };
        let showing_page = page.is_some();

        let messages = match self.messages.get(&channel.id) {
            Some(messages) if messages.is_empty() => div()
                .flex_1()
                .px(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .text_center()
                .text_color(rgb(INK_SOFT))
                // Wrapping, for a group's many names.
                .child(div().min_w_0().max_w(px(520.)).child(match channel.kind {
                    ChannelKind::Direct => format!(
                        "This is the start of your conversation with {}.",
                        self.title(channel)
                    ),
                    _ => format!("This is the very start of #{}. Say hello.", channel.name),
                }))
                .into_any_element(),
            Some(_) => {
                let history = self.history.get(&channel.id).copied().unwrap_or_default();
                let loading = history.loading;
                // Open at a search result, short of the newest.
                let jump_back = history.newer.then(|| {
                    div()
                        .absolute()
                        .bottom(px(12.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .id("jump-to-present")
                                .px(px(12.))
                                .py(px(5.))
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .rounded_full()
                                .bg(rgb(BLUE))
                                .text_color(rgb(PAPER))
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .shadow_md()
                                .cursor_pointer()
                                .hover(|style| style.bg(rgb(BLUE_DEEP)))
                                .on_click(cx.listener(|chat, _, _, cx| chat.jump_to_present(cx)))
                                .child(if history.loading_newer {
                                    "Loading newer messages…"
                                } else {
                                    "Jump to recent messages"
                                })
                                .child(icon("chevron-down", 12.).text_color(rgb(PAPER))),
                        )
                });
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        list(
                            self.list.clone(),
                            cx.processor(|chat, ix, _, cx| chat.render_message(ix, cx)),
                        )
                        .flex_1()
                        .py(px(8.)),
                    )
                    // Over the messages, so they don't move when it goes.
                    .when(loading, |area| {
                        area.child(
                            div()
                                .absolute()
                                .top(px(8.))
                                .left_0()
                                .right_0()
                                .flex()
                                .justify_center()
                                .child(
                                    div()
                                        .px(px(10.))
                                        .py(px(4.))
                                        .rounded_full()
                                        .bg(rgb(PAPER))
                                        .border_1()
                                        .border_color(rgb(LINE))
                                        .shadow_sm()
                                        .text_size(px(12.))
                                        .text_color(rgb(INK_SOFT))
                                        .child("Loading earlier messages…"),
                                ),
                        )
                    })
                    .children(jump_back)
                    .into_any_element()
            }
            None => div().flex_1().into_any_element(),
        };

        let attachments = self
            .attachments
            .get(&channel.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let waiting = self.send_when_uploaded.contains(&channel.id);
        let composer = div()
            .px(px(6.))
            .py(px(5.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(FIELD))
            .flex()
            .flex_col()
            .gap(px(6.))
            .when(!attachments.is_empty(), |composer| {
                composer.child(
                    div()
                        .pt(px(6.))
                        .px(px(4.))
                        .flex()
                        .flex_wrap()
                        .gap(px(10.))
                        .children(attachments.iter().map(|a| self.attachment_tile(a, cx))),
                )
            })
            .child(
                div()
                    .flex()
                    // The button stays by the last line as the box grows.
                    .items_end()
                    .gap(px(4.))
                    .child(
                        composer_button("chat-tools", "list")
                            .tooltip(|_, cx| {
                                Tip::view("Schedule, record a clip or use team emoji".into(), cx)
                            })
                            .on_click(cx.listener(|chat, _, window, cx| {
                                chat.open_tool(Tool::Conversation, None, window, cx)
                            })),
                    )
                    .child(
                        composer_button("attach", "paperclip").on_click(
                            cx.listener(|chat, _, window, cx| chat.pick_images(window, cx)),
                        ),
                    )
                    // Padded to the buttons' height, so one line sits level
                    // with them.
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .py(px(4.))
                            .child(self.composer.clone()),
                    )
                    .when(self.ai.voice, |row| {
                        row.child(self.mic_button(Writing::Message, cx))
                    })
                    .child(
                        composer_button("emoji", "smile")
                            .relative()
                            .child(remember_bounds(
                                &self.anchors,
                                "composer-emoji".into(),
                                self.frame,
                            ))
                            .on_click(cx.listener(|chat, _, window, cx| {
                                chat.toggle_picker(
                                    PickerTarget::Composer,
                                    "composer-emoji",
                                    window,
                                    cx,
                                )
                            })),
                    ),
            );

        div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            // Images dropped anywhere on the channel are added to the message.
            .on_drop(cx.listener(|chat, dropped: &ExternalPaths, window, cx| {
                chat.close_people(window, cx);
                let sources = dropped.paths().iter().cloned().map(Source::Path).collect();
                chat.attach(sources, window, cx);
            }))
            .drag_over::<ExternalPaths>(|style, _, _, _| style.bg(rgb(BLUE_TINT)))
            .when(
                self.text_selection
                    .as_ref()
                    .is_some_and(|selection| selection.dragging),
                |column| column.child(drag_tracker(cx.entity().downgrade())),
            )
            .child(header)
            .children(self.render_page_tabs(channel, cx))
            .when_some(page, |column, page| column.child(page))
            .when(!showing_page, |column| column.child(messages))
            .when(!showing_page, |column| column.child(
                div()
                    .flex_none()
                    .relative()
                    .px(px(16.))
                    .pt(px(4.))
                    .pb(px(16.))
                    .children(
                        (self.suggesting_for == Writing::Message)
                            .then(|| self.render_suggestions(false, cx))
                            .flatten(),
                    )
                    // Nobody can message someone removed from the workspace,
                    // nor say anything in an archived channel, and a channel
                    // you've left is joined first.
                    .child(match self.removed_from(channel) {
                        Some(gone) => instead_of_box(format!(
                            "{gone} is no longer in {}, so you can’t message them.",
                            self.workspace_name
                        ))
                        .into_any_element(),
                        None if channel.archived => {
                            let manage = self.may_manage(channel);
                            instead_of_box(format!(
                                "#{} is archived: you can read it, but nobody can say anything in it.",
                                channel.name
                            ))
                            .when(manage, |note| {
                                note.child(link_button("unarchive", "Unarchive it").on_click(
                                    cx.listener(|chat, _, window, cx| {
                                        chat.set_archived(false, window, cx)
                                    }),
                                ))
                            })
                            .into_any_element()
                        }
                        None if self.left.contains(&channel.id) => {
                            let id = channel.id.clone();
                            instead_of_box(format!("You left #{}.", channel.name))
                                .child(
                                    link_button("join-channel", format!("Join #{}", channel.name))
                                        .on_click(cx.listener(move |chat, _, window, cx| {
                                            chat.join_channel(id.clone(), window, cx)
                                        })),
                                )
                                .into_any_element()
                        }
                        None => self.with_voice(Writing::Message, composer, cx),
                    })
                    .children(self.typing_line(&channel.id, None))
                    .when(waiting, |area| {
                        area.child(
                            div()
                                .pt(px(4.))
                                .text_size(px(12.))
                                .text_color(rgb(INK_SOFT))
                                .child("Sending as soon as the images finish uploading…"),
                        )
                    })
                    .children(self.problem.clone().map(|problem| {
                        div()
                            .pt(px(4.))
                            .text_size(px(12.))
                            .text_color(rgb(CORAL))
                            .child(problem)
                    })),
            ))
            .children(people)
            .into_any_element()
    }

    /// Under a message with replies: who replied, how many, and when the
    /// last was. A dot says there are new ones in a thread you're in.
    /// Opens the thread.
    fn render_replies_link(
        &self,
        message: &Message,
        replies: &Replies,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let me = self.me.as_deref().unwrap_or_default();
        let parent_id = message.id;
        let open = self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.parent_id == parent_id);
        let yours = message.author_id == me || replies.user_ids.iter().any(|id| id == me);
        let new = yours
            && replies.user_ids.first().is_some_and(|last| last != me)
            && self
                .fresh_after
                .is_some_and(|after| replies.newest_id > after);
        let last = local(replies.newest_at_ms);
        let day = day_label(&last);
        let day = match day.as_str() {
            "Today" | "Yesterday" => day.to_lowercase(),
            _ => day,
        };
        div()
            .id(ElementId::NamedInteger("replies".into(), parent_id as u64))
            .mt(px(4.))
            .ml(px(-4.))
            .px(px(4.))
            .py(px(3.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .map(|link| {
                if open {
                    link.bg(rgb(BLUE_WASH)).border_color(rgb(BLUE_WASH))
                } else {
                    link.border_color(rgba(0x00000000))
                        .hover(|style| style.bg(rgb(PAPER)).border_color(rgb(LINE)))
                }
            })
            .on_click(cx.listener(move |chat, _, window, cx| {
                chat.open_thread_clicked(parent_id, window, cx)
            }))
            .child(
                div().flex().gap(px(3.)).children(
                    replies
                        .user_ids
                        .iter()
                        .take(3)
                        .map(|id| self.avatar(id, 20.)),
                ),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(BLUE))
                    .child(if replies.count == 1 {
                        "1 reply".to_string()
                    } else {
                        format!("{} replies", replies.count)
                    }),
            )
            .when(new, |link| {
                link.child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(BLUE)))
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child(format!(
                        "Last reply {day} at {}",
                        last.strftime("%-I:%M %p")
                    )),
            )
    }

    /// The open thread, beside the channel: the message it's about, its
    /// replies, and the box to reply in.
    fn render_thread(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let thread = self.thread.as_ref()?;
        let channel = self.channel(&thread.channel_id)?;
        let place = match channel.kind {
            ChannelKind::Direct => self.title(channel),
            _ => format!("#{}", channel.name),
        };
        let header = div()
            .h(px(40.))
            .flex_none()
            .pl(px(16.))
            .pr(px(8.))
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(heading_text(15.).child("Thread"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(rgb(INK_SOFT))
                    .child(place),
            )
            .child(
                div()
                    .id("close-thread")
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(BLUE_TINT)))
                    .tooltip(|_, cx| Tip::view("Close (Esc)".into(), cx))
                    .on_click(cx.listener(|chat, _, window, cx| chat.close_thread(window, cx)))
                    .child(icon("close", 14.).text_color(rgb(INK_SOFT))),
            );
        // As tall as the replies, as last laid out at the panel's width, so
        // the box sits just under the last one; with more than fit, they
        // fill the panel and scroll, and the box stays at the bottom.
        // A reply not measured yet keeps the last height for a frame,
        // rather than the box dropping to the bottom and back.
        let fit = thread_height(&self.thread_list).or(self.thread_fit.get());
        self.thread_fit.set(fit);
        let messages = if thread.parent.is_none() {
            div()
                .px(px(16.))
                .py(px(24.))
                .text_color(rgb(INK_SOFT))
                .child("Loading…")
                .into_any_element()
        } else {
            list(
                self.thread_list.clone(),
                cx.processor(|chat, ix, _, cx| chat.render_thread_item(ix, cx)),
            )
            .flex_1()
            .min_h_0()
            .when_some(fit, |list, fit| list.max_h(fit))
            .py(px(THREAD_PADDING))
            .into_any_element()
        };
        let composer = div()
            .px(px(6.))
            .py(px(5.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(FIELD))
            .flex()
            .items_end()
            .gap(px(4.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .py(px(4.))
                    .pl(px(6.))
                    .child(self.reply_input.clone()),
            )
            .when(self.ai.voice, |row| {
                row.child(self.mic_button(Writing::Reply, cx))
            })
            .child(
                composer_button("reply-emoji", "smile")
                    .relative()
                    .child(remember_bounds(
                        &self.anchors,
                        "reply-emoji".into(),
                        self.frame,
                    ))
                    .on_click(cx.listener(|chat, _, window, cx| {
                        chat.toggle_picker(PickerTarget::Reply, "reply-emoji", window, cx)
                    })),
            );
        Some(
            div()
                // Its messages' ids differ from the same message's in the
                // channel, as the one it's about is shown in both.
                .id("thread-panel")
                .map(|panel| {
                    if self.side_by_side {
                        panel
                            .w(relative(0.42))
                            .min_w(px(300.))
                            .max_w(px(460.))
                            .flex_none()
                    } else {
                        panel.flex_1().min_w_0()
                    }
                })
                .flex()
                .flex_col()
                .when(self.side_by_side, |panel| panel.border_l_1())
                .border_color(rgb(LINE))
                .bg(rgb(PAPER))
                .child(header)
                .child(messages)
                .child(
                    div()
                        .flex_none()
                        .relative()
                        .px(px(16.))
                        .pt(px(4.))
                        .pb(px(16.))
                        .children(
                            (self.suggesting_for == Writing::Reply)
                                .then(|| {
                                    self.render_suggestions(
                                        self.thread_fit
                                            .get()
                                            .is_some_and(|fit| fit < px(SUGGESTIONS_ROOM)),
                                        cx,
                                    )
                                })
                                .flatten(),
                        )
                        .child(match self.channel(&thread.channel_id) {
                            Some(channel) if channel.archived => instead_of_box(format!(
                                "#{} is archived, so nobody can reply.",
                                channel.name
                            ))
                            .into_any_element(),
                            Some(channel) => match self.removed_from(channel) {
                                Some(gone) => instead_of_box(format!(
                                    "{gone} is no longer in {}, so you can’t reply.",
                                    self.workspace_name
                                ))
                                .into_any_element(),
                                None => self.with_voice(Writing::Reply, composer, cx),
                            },
                            None => self.with_voice(Writing::Reply, composer, cx),
                        })
                        .children(self.typing_line(&thread.channel_id, Some(thread.parent_id)))
                        .children(self.reply_problem.clone().map(|problem| {
                            div()
                                .pt(px(4.))
                                .text_size(px(12.))
                                .text_color(rgb(CORAL))
                                .child(problem)
                        })),
                )
                // Once the replies are laid out, a new height for them
                // draws the panel again, to fit.
                .child({
                    let (list, fitted) = (self.thread_list.clone(), self.thread_fit.clone());
                    canvas(
                        move |_, window, _| {
                            let now = thread_height(&list);
                            let changed = match (now, fitted.get()) {
                                (Some(now), Some(was)) => (now - was).abs() > px(0.5),
                                (now, was) => now.is_some() != was.is_some(),
                            };
                            if changed {
                                window.request_animation_frame();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_0()
                })
                .into_any_element(),
        )
    }

    /// The open thread's message at `ix`: the one it's about, with how
    /// many replies it has under it, then each reply.
    fn render_thread_item(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(thread) = &self.thread else {
            return div().into_any_element();
        };
        let (message, previous) = match ix {
            0 => (thread.parent.clone(), None),
            ix => (
                thread.replies.get(ix - 1).cloned(),
                ix.checked_sub(2)
                    .and_then(|ix| thread.replies.get(ix))
                    .cloned(),
            ),
        };
        let Some(message) = message else {
            return div().into_any_element();
        };
        let count = thread.replies.len();
        let loaded = thread.loaded;
        let (row, _) = self.message_row(&message, previous.as_ref(), Place::Thread, cx);
        let painted = self.thread_painted.clone();
        let id = message.id;
        let outline = canvas(
            move |bounds, _, _| painted.borrow_mut().add_row(id, bounds),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .w_full()
            .relative()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_thread))
            .child(row)
            .child(outline)
            .when(ix == 0, |column| {
                column.child(
                    div()
                        .px(px(16.))
                        .pt(px(10.))
                        .pb(px(4.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(12.))
                                .text_color(rgb(INK_SOFT))
                                .child(match (loaded, count) {
                                    (false, _) => "Loading replies…".to_string(),
                                    (true, 0) => "No replies yet".to_string(),
                                    (true, 1) => "1 reply".to_string(),
                                    (true, count) => format!("{count} replies"),
                                }),
                        )
                        .child(div().flex_1().h(px(1.)).bg(rgb(LINE))),
                )
            })
            .into_any_element()
    }

    /// Who's in a private channel, under its name: each opens a direct
    /// message with them, and more can be added.
    fn render_people(&self, channel: &Channel, cx: &mut Context<Self>) -> AnyElement {
        let me = self.me.clone().unwrap_or_default();
        let mut people: Vec<(String, String)> = channel
            .member_ids
            .iter()
            .map(|id| (id.clone(), self.name(id)))
            .collect();
        people.sort_by_key(|(_, name)| name.to_lowercase());
        let count = people.len();

        let rows = people.into_iter().map(|(user_id, name)| {
            let you = user_id == me;
            let group = SharedString::from(format!("member-{user_id}"));
            div()
                .id(ElementId::Name(group.clone()))
                .group(group.clone())
                .h(px(34.))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(6.))
                .child(self.avatar_online(&user_id, 24., PAPER))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
                .children(self.org_of(&user_id).map(|org| org_badge(org, 11.)))
                .child(div().flex_1())
                .map(|row| {
                    if you {
                        row.child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(INK_SOFT))
                                .child("you"),
                        )
                    } else {
                        row.cursor_pointer()
                            .hover(|style| style.bg(rgb(BLUE_TINT)))
                            .active(|style| style.bg(rgb(BLUE_WASH)))
                            .on_click(cx.listener(move |chat, _, window, cx| {
                                chat.show_profile(user_id.clone(), window, cx)
                            }))
                    }
                })
        });

        div()
            .id("channel-people")
            .absolute()
            .top(px(38.))
            .left(px(10.))
            .w(px(280.))
            // In a small window, inside the messages, the list scrolling.
            .max_w(relative(0.9))
            .max_h(relative(0.85))
            // Nothing under it can be clicked or scrolled.
            .occlude()
            .track_focus(&self.people_focus)
            .on_key_down(cx.listener(|chat, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    chat.close_people(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down_out(cx.listener(|chat, event: &MouseDownEvent, window, cx| {
                // A press on the name is the start of its click, which
                // closes the list itself.
                let on_title = chat
                    .anchors
                    .borrow()
                    .drawn
                    .get("channel-title")
                    .is_some_and(|(_, bounds)| bounds.contains(&event.position));
                if !on_title {
                    chat.close_people(window, cx);
                }
            }))
            .py(px(6.))
            .flex()
            .flex_col()
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(PAPER))
            .shadow_lg()
            .child(
                div()
                    .px(px(12.))
                    .pt(px(4.))
                    .flex_none()
                    .pb(px(6.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(INK_SOFT))
                    .child(match (count, channel.kind) {
                        (_, ChannelKind::Direct) => format!("{count} people in this conversation"),
                        (1, _) => format!("1 person in #{}", channel.name),
                        _ => format!("{count} people in #{}", channel.name),
                    }),
            )
            .child(
                div()
                    .id("channel-people-list")
                    .max_h(px(320.))
                    .min_h_0()
                    .flex_shrink(1.)
                    .overflow_y_scroll()
                    .px(px(6.))
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            // A group direct message is always the same people: another
            // group is a new one.
            .when(channel.kind != ChannelKind::Direct && !self.guest, |list| {
                list.child(
                    div()
                        .flex_none()
                        .mx(px(12.))
                        .my(px(6.))
                        .h(px(1.))
                        .bg(rgb(LINE)),
                )
                .child(
                    div()
                        .id("people-add")
                        .flex_none()
                        .mx(px(6.))
                        .h(px(34.))
                        .px(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(BLUE_TINT)))
                        .active(|style| style.bg(rgb(BLUE_WASH)))
                        .on_click(
                            cx.listener(|chat, _, window, cx| {
                                chat.show(Pane::AddPeople, window, cx)
                            }),
                        )
                        .child(
                            div()
                                .size(px(24.))
                                .flex_none()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(rgb(LINE))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("plus", 14.).text_color(rgb(BLUE))),
                        )
                        .child(div().text_color(rgb(BLUE)).child("Add people")),
                )
            })
            .into_any_element()
    }

    /// An image waiting to be sent, above the box.
    fn attachment_tile(&self, attachment: &Attachment, cx: &mut Context<Self>) -> Stateful<Div> {
        let key = attachment.key;
        let progress = match (&attachment.uploaded, attachment.size) {
            (Some(_), _) => None,
            (None, 0) => Some(0.),
            (None, size) => Some((attachment.progress.sent() as f32 / size as f32).min(1.)),
        };
        div()
            .id(("attachment", key))
            .relative()
            .h(px(56.))
            .flex_none()
            .rounded(px(8.))
            .bg(rgb(GROUND))
            // A file is a small card with its name; an image, a square.
            .map(|tile| {
                if attachment.file {
                    tile.w(px(200.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .bg(rgb(PAPER))
                        .child(match attachment.thumbnail.clone() {
                            Some(thumbnail) => sized(img(ImageSource::Render(thumbnail)), 36., 36.)
                                .flex_none()
                                .rounded(px(6.))
                                .object_fit(ObjectFit::Cover)
                                .into_any_element(),
                            None => file_badge(&attachment.name).into_any_element(),
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .text_size(px(12.))
                                .child(
                                    div()
                                        .truncate()
                                        .text_ellipsis_middle()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(attachment.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_color(rgb(INK_SOFT))
                                        .child(human_size(attachment.size)),
                                ),
                        )
                } else {
                    tile.w(px(56.))
                }
            })
            .children(
                attachment
                    .thumbnail
                    .clone()
                    .filter(|_| !attachment.file)
                    .map(|thumbnail| {
                        sized(img(ImageSource::Render(thumbnail)), 56., 56.)
                            .rounded(px(8.))
                            .object_fit(ObjectFit::Cover)
                    }),
            )
            .child(hairline())
            .when_some(progress, |tile, progress| {
                // Washed out, with a bar, until the server has it.
                tile.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(8.))
                        .bg(rgba(0xffffff8c)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(7.))
                        .right(px(7.))
                        .bottom(px(7.))
                        .h(px(4.))
                        .rounded_full()
                        .bg(rgba(0x172b4d2e))
                        .child(
                            div()
                                .h_full()
                                .w(relative(progress))
                                .rounded_full()
                                .bg(rgb(BLUE)),
                        ),
                )
            })
            .child(
                div()
                    .id(("remove-attachment", key))
                    .absolute()
                    .top(px(-6.))
                    .right(px(-6.))
                    .size(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgb(INK))
                    .border_2()
                    .border_color(rgb(PAPER))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(INK_SOFT)))
                    .on_click(cx.listener(move |chat, _, window, cx| {
                        chat.remove_attachment(key, window, cx)
                    }))
                    .child(icon("close", 10.).text_color(gpui::rgb(PAPER))),
            )
    }

    /// Emoji named like the `:name` being typed, in a list over the
    /// messages just above the box.
    /// `below` opens them under the box, for one high in its panel, as a
    /// short thread's is, where there isn't room above.
    fn render_suggestions(&self, below: bool, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.suggestions.is_empty() {
            return None;
        }
        let people = matches!(self.suggestions.first(), Some(Suggestion::Person { .. }));
        let rows = self.suggestions.iter().enumerate().map(|(ix, suggestion)| {
            let chosen = ix == self.suggestion_index;
            let row = div()
                .id(ElementId::NamedInteger("suggestion".into(), ix as u64))
                .h(px(32.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(chosen, |row| row.bg(rgb(BLUE_WASH)))
                .when(!chosen, |row| row.hover(|style| style.bg(rgb(BLUE_TINT))))
                .on_click(
                    cx.listener(move |chat, _, window, cx| chat.accept_suggestion(ix, window, cx)),
                );
            match suggestion {
                Suggestion::Emoji(emoji) => row
                    .child(div().text_size(px(18.)).child(emoji.as_str()))
                    .child(format!(":{}:", emoji.shortcode().unwrap_or_default())),
                Suggestion::Person { user_id, name } if is_broadcast(user_id) => row
                    .child(
                        div()
                            .size(px(20.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("bell", 14.).text_color(rgb(INK_SOFT))),
                    )
                    .child(div().flex_none().child(format!("@{name}")))
                    .child(div().min_w_0().truncate().text_color(rgb(INK_SOFT)).child(
                        if user_id == "!here" {
                            "Notifies everyone here with yaklet open"
                        } else {
                            "Notifies everyone in this channel"
                        },
                    )),
                Suggestion::Person { user_id, name } => row
                    .child(self.avatar(user_id, 20.))
                    .child(div().min_w_0().truncate().child(name.clone())),
            }
        });
        Some(
            div()
                .absolute()
                .left(px(16.))
                .right(px(16.))
                .map(|list| {
                    if below {
                        list.top(relative(1.))
                    } else {
                        list.bottom(relative(1.))
                    }
                })
                .p(px(4.))
                .rounded(px(8.))
                .border_1()
                .border_color(rgb(LINE))
                .bg(rgb(PAPER))
                .shadow_md()
                .occlude()
                .child(
                    div()
                        .px(px(10.))
                        .pt(px(4.))
                        .pb(px(2.))
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .child(if people {
                            "People · ↑↓ to choose, Return or Tab to mention, Esc to close"
                        } else {
                            "Emoji · ↑↓ to choose, Return or Tab to add, Esc to close"
                        }),
                )
                .children(rows),
        )
    }

    /// What a link in a message points to: the picture or GIF itself, or a
    /// card with the page's site, title, description and picture.
    fn render_link_preview(&self, preview: &LinkPreview, cx: &mut Context<Self>) -> AnyElement {
        if preview.is_media()
            && let Some(image) = &preview.image
        {
            let (width, height) = fitted(image.width, image.height, SINGLE_IMAGE.0, SINGLE_IMAGE.1);
            return div()
                .pt(px(4.))
                .child(self.image_tile(image, width, height, false, cx))
                .into_any_element();
        }
        let url = preview.url.clone();
        let picture = preview.image.as_ref().map(|image| {
            let (width, height) = fitted(image.width, image.height, 360., 200.);
            let shown = match self.images.get(&image.id) {
                Some(Loaded::Ready(decoded)) => Some(
                    sized(img(ImageSource::Render(decoded.clone())), width, height)
                        .id(ElementId::Name(format!("link-picture-{}", image.id).into()))
                        .rounded(px(6.))
                        .object_fit(ObjectFit::Cover),
                ),
                _ => None,
            };
            div()
                .mt(px(6.))
                .relative()
                .w(px(width))
                .h(px(height))
                .overflow_hidden()
                .rounded(px(6.))
                .bg(rgb(GROUND))
                .children(shown)
                .child(hairline())
        });
        div()
            .id(ElementId::Name(format!("link-{}", preview.url).into()))
            .mt(px(6.))
            .max_w(px(520.))
            .pl(px(12.))
            .border_l_4()
            .border_color(rgb(SIDEBAR_PRESSED))
            .flex()
            .flex_col()
            .gap(px(2.))
            .cursor_pointer()
            .on_click(move |_, _, cx| cx.open_url(&url))
            .when_some(preview.site.clone(), |card, site| {
                card.child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(INK_SOFT))
                        .child(site),
                )
            })
            .when_some(preview.title.clone(), |card, title| {
                card.child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(BLUE))
                        .hover(|style| style.underline())
                        .child(title),
                )
            })
            .when_some(preview.description.clone(), |card, description| {
                card.child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(INK_SOFT))
                        .line_clamp(3)
                        .child(description),
                )
            })
            .children(picture)
            .into_any_element()
    }

    /// A message's other files, as cards: click one to open it, or the
    /// arrow beside it to save it to Downloads.
    fn render_files(&self, message: &Message, selected: bool, cx: &mut Context<Self>) -> Div {
        let message_id = message.id;
        div()
            .pt(px(4.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .children(message.files.iter().map(|file| {
                if voice::playable(&file.content_type) && !self.unplayable.contains(&file.id) {
                    return self.sound_card(file, selected, cx);
                }
                let busy = self.fetching_files.get(&file.id).copied();
                let detail = busy.map(str::to_string).unwrap_or_else(|| {
                    format!("{} · {}", files::kind(&file.name), human_size(file.size))
                });
                let open = file.clone();
                let save = file.clone();
                // A picture of it, such as its first page, above its name.
                let picture = file.preview.as_ref().map(|preview| {
                    let (width, height) = fitted(preview.width, preview.height, 302., 200.);
                    let shown = match self.images.get(&preview.id) {
                        Some(Loaded::Ready(decoded)) => Some(
                            sized(img(ImageSource::Render(decoded.clone())), width, height)
                                .object_fit(ObjectFit::Contain),
                        ),
                        _ => None,
                    };
                    div()
                        .h(px(200.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .rounded(px(6.))
                        .bg(rgb(GROUND))
                        .children(shown)
                });
                div()
                    .id(ElementId::Name(format!("file-{}", file.id).into()))
                    .w(px(320.))
                    .max_w_full()
                    .p(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(PAPER))
                    .when(selected, |card| card.bg(rgba(SELECTION)))
                    .cursor_pointer()
                    .hover(|style| style.border_color(rgb(FIELD)))
                    .on_click(cx.listener(move |chat, _, window, cx| {
                        chat.view_file(&open, message_id, window, cx)
                    }))
                    .children(picture)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(file_badge(&file.name))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        // Cut in its middle: the end (the
                                        // version, the date, the extension)
                                        // tells files apart.
                                        div()
                                            .truncate()
                                            .text_ellipsis_middle()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(file.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(rgb(INK_SOFT))
                                            .child(detail),
                                    ),
                            )
                            .child(
                                div()
                                    .id(ElementId::Name(format!("save-file-{}", file.id).into()))
                                    .size(px(28.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.))
                                    .hover(|style| style.bg(rgb(BLUE_TINT)))
                                    .tooltip(|_, cx| Tip::view("Save to Downloads".into(), cx))
                                    .on_click(cx.listener(move |chat, _, _, cx| {
                                        // The card would open it too.
                                        cx.stop_propagation();
                                        chat.save_file(&save, cx)
                                    }))
                                    .child(icon("download", 16.).text_color(rgb(INK_SOFT))),
                            ),
                    )
                    .into_any_element()
            }))
    }

    // --- A file open in the app ---

    /// Opens a file in the app, over the channel: a PDF's pages, a text
    /// file's text, or Quick Look's picture of anything else. It's
    /// downloaded first, and kept for opening again.
    fn view_file(
        &mut self,
        file: &FileInfo,
        message_id: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(message) = self.find_loaded(message_id) else {
            return;
        };
        let (author_id, author, sent_at_ms) = (
            message.author_id.clone(),
            self.author_of(message),
            message.sent_at_ms,
        );
        self.close_file_view(window, cx);
        self.file_views += 1;
        let token = self.file_views;
        self.file_view = Some(FileView {
            token,
            message_id,
            file: file.clone(),
            author_id,
            author,
            sent_at_ms,
            path: None,
            showing: Showing::Downloading,
            pages: HashMap::new(),
            drawing: HashSet::new(),
            drawer: None,
            list: ListState::new(0, ListAlignment::Top, px(1200.)),
            note: None,
        });
        window.focus(&self.preview_focus, cx);
        let (api, workspace, file) = (self.api.clone(), self.workspace_id.clone(), file.clone());
        cx.spawn_in(window, async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move {
                    let path = files::copy_for_opening(&api, &workspace, &file)?;
                    let viewable = files::viewable(&path, &file.name);
                    Ok::<_, String>((path, viewable))
                })
                .await;
            this.update_in(cx, |chat, window, cx| {
                chat.file_fetched(token, fetched, window, cx)
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Shows a file once it's downloaded, if it's still the one open. A
    /// PDF gets a thread of its own to draw its pages.
    fn file_fetched(
        &mut self,
        token: u64,
        fetched: Result<(PathBuf, Viewable), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.file_view.as_mut().filter(|view| view.token == token) else {
            // Closed meanwhile: its picture was never shown.
            return;
        };
        match fetched {
            Ok((path, viewable)) => {
                if let Viewable::Pdf(pages, total) = &viewable {
                    // A note after the last page shown, if there are more.
                    let note = usize::from(*total > pages.len());
                    view.list.reset(pages.len() + note);
                    let (drawer, drawn) = PdfDrawer::start(path.clone());
                    view.drawer = Some(drawer);
                    cx.spawn_in(window, async move |this, cx| {
                        while let Ok((index, page)) = drawn.recv().await {
                            let shown = this.update_in(cx, |chat, window, cx| {
                                chat.page_drawn(token, index, page, window, cx)
                            });
                            if shown.is_err() {
                                break;
                            }
                        }
                    })
                    .detach();
                }
                view.path = Some(path);
                view.showing = Showing::Ready(viewable);
            }
            Err(problem) => view.showing = Showing::Failed(problem),
        }
        cx.notify();
    }

    fn close_file_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Dropping it stops its PDF's thread.
        let Some(view) = self.file_view.take() else {
            return;
        };
        for (page, _) in view.pages.into_values() {
            let _ = window.drop_image(page);
        }
        if let Showing::Ready(Viewable::Picture(picture)) = view.showing {
            let _ = window.drop_image(picture);
        }
        window.focus(&self.typing_focus(cx), cx);
        cx.notify();
    }

    fn file_view_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        match (keystroke.key.as_str(), keystroke.modifiers.platform) {
            ("escape", _) => self.close_file_view(window, cx),
            ("s", true) => self.save_viewed_file(cx),
            ("o", true) => self.open_viewed_file(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Opens the file being viewed in the app the Mac picks for it.
    fn open_viewed_file(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.file_view.as_ref().and_then(|view| view.path.clone()) {
            cx.open_with_system(&path);
        }
    }

    /// Copies the file being viewed into Downloads, off the UI thread: it
    /// can be 100 MB.
    fn save_viewed_file(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.file_view.as_mut() else {
            return;
        };
        let Some(path) = view.path.clone() else {
            return;
        };
        if view.note == Some("Saving…") {
            return;
        }
        view.note = Some("Saving…");
        let (token, name) = (view.token, view.file.name.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let saved = cx
                .background_executor()
                .spawn(async move { files::save_copy(&path, &name) })
                .await;
            let note = if saved.is_some() {
                "Saved to Downloads"
            } else {
                "Couldn’t save it"
            };
            let shown = this.update(cx, |chat, cx| {
                let view = chat.file_view.as_mut().filter(|view| view.token == token)?;
                view.note = Some(note);
                cx.notify();
                Some(())
            });
            if !matches!(shown, Ok(Some(()))) {
                return;
            }
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |chat, cx| {
                if let Some(view) = chat.file_view.as_mut()
                    && view.token == token
                    && view.note == Some(note)
                {
                    view.note = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// One page of the PDF being viewed, asked for when it first comes into
    /// view and blank until drawn. After the last page shown, a note if
    /// there are more.
    fn render_pdf_page(
        &mut self,
        index: usize,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> AnyElement {
        let frame = self.frame;
        let Some(view) = self.file_view.as_mut() else {
            return div().into_any_element();
        };
        let Showing::Ready(Viewable::Pdf(pages, total)) = &view.showing else {
            return div().into_any_element();
        };
        let Some(page) = pages.get(index).copied() else {
            return div()
                .w_full()
                .py(px(16.))
                .flex()
                .justify_center()
                .text_size(px(12.))
                .text_color(rgb(ON_DARK_SOFT))
                .child(format!(
                    "That’s the first {} of its {total} pages. Open it to see the rest.",
                    pages.len()
                ))
                .into_any_element();
        };
        let available = f32::from(window.viewport_size().width) - 96.;
        let width = available.clamp(200., MAX_PAGE_WIDTH);
        let height = page.shown_height(width);
        let drawn = view.pages.get_mut(&index).map(|(image, seen)| {
            *seen = frame;
            image.clone()
        });
        if drawn.is_none()
            && !view.drawing.contains(&index)
            && let Some(drawer) = &view.drawer
        {
            view.drawing.insert(index);
            drawer.ask(index);
        }
        div()
            .w_full()
            .py(px(8.))
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(width))
                    .h(px(height))
                    .bg(rgb(PAPER))
                    .shadow_md()
                    .overflow_hidden()
                    .children(drawn.map(|image| {
                        sized(img(ImageSource::Render(image)), width, height)
                            .object_fit(ObjectFit::Fill)
                    })),
            )
            .into_any_element()
    }

    /// Keeps a page just drawn, letting go of those seen longest ago past
    /// [`MAX_DRAWN_PAGES`]. One scrolled past before it was drawn can be
    /// asked for again; one that couldn't be drawn stays blank.
    fn page_drawn(
        &mut self,
        token: u64,
        index: usize,
        page: Drawn,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let frame = self.frame;
        let Some(view) = self.file_view.as_mut().filter(|view| view.token == token) else {
            return;
        };
        let image = match page {
            Drawn::Page(image) => image,
            Drawn::Skipped => {
                view.drawing.remove(&index);
                cx.notify();
                return;
            }
            Drawn::Failed => return,
        };
        view.drawing.remove(&index);
        view.pages.insert(index, (image, frame));
        while view.pages.len() > MAX_DRAWN_PAGES {
            // Not one on screen now, or it would be drawn again at once.
            let oldest = view
                .pages
                .iter()
                .filter(|(_, (_, seen))| seen + 1 < frame)
                .min_by_key(|(_, (_, seen))| *seen)
                .map(|(index, _)| *index);
            let Some(oldest) = oldest else {
                break;
            };
            if let Some((page, _)) = view.pages.remove(&oldest) {
                let _ = window.drop_image(page);
            }
        }
        cx.notify();
    }

    /// The file open in the app, over the channel, with who shared it and
    /// buttons to save it or open it in another app.
    fn render_file_view(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.file_view.as_ref()?;
        let sent = local(view.sent_at_ms);
        let author = self
            .people
            .get(&view.author_id)
            .cloned()
            .unwrap_or_else(|| view.author.clone());
        let pages = match &view.showing {
            Showing::Ready(Viewable::Pdf(pages, total)) => Some((pages.len(), *total)),
            _ => None,
        };
        let ready = view.path.is_some();
        let header = div()
            .h(px(52.))
            .flex_none()
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(self.avatar(&view.author_id, 28.))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(author))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(ON_DARK_SOFT))
                                    .child(format!(
                                        "{} at {}",
                                        day_label(&sent),
                                        sent.strftime("%-I:%M %p")
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(ON_DARK_SOFT))
                            .truncate()
                            .child(format!(
                                "{} · {}",
                                view.file.name,
                                human_size(view.file.size)
                            )),
                    ),
            )
            .child(div().flex_1())
            .when_some(view.note, |header, note| {
                header.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(ON_DARK_SOFT))
                        .child(note),
                )
            })
            .when_some(pages, |header, pages| {
                header.child(
                    div()
                        .px(px(6.))
                        .text_size(px(12.))
                        .text_color(rgb(ON_DARK_SOFT))
                        .child(match pages {
                            (_, 1) => "1 page".to_string(),
                            (shown, total) if shown < total => {
                                format!("{shown} of {total} pages")
                            }
                            (_, total) => format!("{total} pages"),
                        }),
                )
            })
            .when(ready, |header| {
                header
                    .child(
                        dark_button("file-view-save", "Save")
                            .on_click(cx.listener(|chat, _, _, cx| chat.save_viewed_file(cx))),
                    )
                    .child(
                        dark_button("file-view-open", "Open")
                            .on_click(cx.listener(|chat, _, _, cx| chat.open_viewed_file(cx))),
                    )
            })
            .child(
                div()
                    .id("file-view-close")
                    .size(px(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgba(0xffffff1f)))
                    .active(|style| style.bg(rgba(0xffffff2e)))
                    .on_click(cx.listener(|chat, _, window, cx| chat.close_file_view(window, cx)))
                    .child(icon("close", 16.).text_color(gpui::rgb(PAPER))),
            );

        let viewport = window.viewport_size();
        let message = |text: String| {
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .text_color(rgb(ON_DARK_SOFT))
                .child(text)
                .into_any_element()
        };
        let body = match &view.showing {
            Showing::Downloading => message(format!("Downloading {}…", human_size(view.file.size))),
            Showing::Failed(problem) => message(problem.clone()),
            Showing::Ready(Viewable::Pdf(..)) => list(
                view.list.clone(),
                cx.processor(|chat, index, window, cx| chat.render_pdf_page(index, window, cx)),
            )
            .size_full()
            .into_any_element(),
            Showing::Ready(Viewable::Text(text, more)) => div()
                .id("file-view-text")
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .my(px(16.))
                        .w(px(
                            (f32::from(viewport.width) - 96.).clamp(200., MAX_PAGE_WIDTH)
                        ))
                        .p(px(24.))
                        .rounded(px(4.))
                        .bg(rgb(PAPER))
                        .text_color(rgb(INK))
                        .font_family("Menlo")
                        .text_size(px(12.5))
                        .child(text.clone()),
                )
                .when(*more, |column| {
                    column.child(
                        div()
                            .pb(px(24.))
                            .text_size(px(12.))
                            .text_color(rgb(ON_DARK_SOFT))
                            .child("That’s the start of it. Open it to see the rest."),
                    )
                })
                .into_any_element(),
            Showing::Ready(Viewable::Picture(picture)) => {
                let size = picture.size(0);
                let (width, height) = fitted(
                    size.width.0.max(1) as u32,
                    size.height.0.max(1) as u32,
                    f32::from(viewport.width) - 96.,
                    f32::from(viewport.height) - TITLE_BAR_HEIGHT - 52. - 72.,
                );
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(12.))
                    .child(
                        sized(img(ImageSource::Render(picture.clone())), width, height)
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(ON_DARK_SOFT))
                            .child("A picture of how it starts. Open it to see all of it."),
                    )
                    .into_any_element()
            }
            Showing::Ready(Viewable::Nothing) => div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .text_color(rgb(ON_DARK_SOFT))
                .child(file_badge(&view.file.name))
                .child("There’s no preview of this kind of file. Open it to see it.")
                .into_any_element(),
        };

        let overlay = div()
            .id("file-view")
            .absolute()
            .top(px(TITLE_BAR_HEIGHT))
            .left_0()
            .right_0()
            .bottom_0()
            // Nothing behind it can be clicked or scrolled while it is open.
            .occlude()
            .track_focus(&self.preview_focus)
            .on_key_down(cx.listener(Self::file_view_key))
            .bg(rgba(0x0b1220f2))
            .text_color(gpui::rgb(PAPER))
            .flex()
            .flex_col()
            .child(header)
            .child(div().flex_1().min_h(px(0.)).child(body));
        Some(
            overlay
                .with_animation(
                    "file-view-in",
                    Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
                    |overlay, shown| overlay.opacity(shown),
                )
                .into_any_element(),
        )
    }

    /// Downloads a file into the Downloads folder off the UI thread,
    /// saying so on its card, then shows it in Finder.
    fn save_file(&mut self, file: &FileInfo, cx: &mut Context<Self>) {
        if self.fetching_files.contains_key(&file.id) {
            return;
        }
        self.fetching_files.insert(file.id.clone(), "Saving…");
        cx.notify();
        let (api, workspace, file) = (self.api.clone(), self.workspace_id.clone(), file.clone());
        cx.spawn(async move |this, cx| {
            let id = file.id.clone();
            let saved = cx
                .background_executor()
                .spawn(async move { files::save_to_downloads(&api, &workspace, &file) })
                .await;
            this.update(cx, |chat, cx| {
                chat.fetching_files.remove(&id);
                match saved {
                    Ok(path) => cx.reveal_path(&path),
                    Err(problem) => chat.problem = Some(problem),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A message's images: one shown at its own shape, or several as
    /// squares.
    fn render_images(
        &self,
        message: &Message,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let [image] = message.images.as_slice() {
            let (width, height) = fitted(image.width, image.height, SINGLE_IMAGE.0, SINGLE_IMAGE.1);
            return div()
                .pt(px(4.))
                .child(self.image_tile(image, width, height, selected, cx))
                .into_any_element();
        }
        div()
            .pt(px(4.))
            .max_w(px(IMAGE_TILE * 3. + 12.))
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .children(
                message
                    .images
                    .iter()
                    .map(|image| self.image_tile(image, IMAGE_TILE, IMAGE_TILE, selected, cx)),
            )
            .into_any_element()
    }

    fn image_tile(
        &self,
        image: &ImageInfo,
        width: f32,
        height: f32,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let content = match self.images.get(&image.id) {
            Some(Loaded::Ready(decoded)) => Some(
                sized(img(ImageSource::Render(decoded.clone())), width, height)
                    // An id lets an animated GIF remember which frame it is on.
                    .id(ElementId::Name(format!("picture-{}", image.id).into()))
                    .rounded(px(8.))
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
            ),
            Some(Loaded::Failed) => Some(
                div()
                    .size_full()
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child("Can’t show this image")
                    .into_any_element(),
            ),
            Some(Loaded::Loading) | None => None,
        };
        let id = image.id.clone();
        div()
            .id(ElementId::Name(format!("image-{}", image.id).into()))
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            // Nothing drawn past it, whatever's in it.
            .overflow_hidden()
            .rounded(px(8.))
            .bg(rgb(GROUND))
            .cursor_pointer()
            .hover(|style| style.opacity(0.92))
            .on_click(cx.listener(move |chat, _, window, cx| chat.open_preview(&id, window, cx)))
            .children(content)
            .child(hairline())
            // Part of a text selection: tinted, and copied as its name.
            .when(selected, |tile| {
                tile.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(8.))
                        .bg(rgba(SELECTION)),
                )
            })
            .when(image.content_type == "image/gif", |tile| {
                tile.child(
                    div()
                        .absolute()
                        .left(px(6.))
                        .bottom(px(6.))
                        .px(px(4.))
                        .rounded(px(4.))
                        .bg(rgba(0x0b1220b3))
                        .text_color(gpui::rgb(PAPER))
                        .text_size(px(10.))
                        .line_height(px(15.))
                        .font_weight(FontWeight::BOLD)
                        .child("GIF"),
                )
            })
    }

    fn render_message(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(messages) = self.selected.as_ref().and_then(|id| self.messages.get(id)) else {
            return div().into_any_element();
        };
        let Some(message) = messages.get(ix).cloned() else {
            return div().into_any_element();
        };
        let previous = ix.checked_sub(1).and_then(|ix| messages.get(ix)).cloned();
        let sent = local(message.sent_at_ms);
        let (new_day, _) = starts(previous.as_ref(), &message);
        // Above the very first message once there's nothing older to load.
        let start_note = (ix == 0)
            .then_some(self.selected.as_ref())
            .flatten()
            .filter(|id| self.history.get(*id).is_some_and(|history| !history.more))
            .and_then(|id| self.channel(id))
            .map(|channel| match channel.kind {
                ChannelKind::Direct => format!(
                    "This is the start of your conversation with {}.",
                    self.title(channel)
                ),
                _ => format!("This is the very start of #{}.", channel.name),
            });
        let (row, top_selected) = self.message_row(&message, previous.as_ref(), Place::Channel, cx);

        // Notes where the whole row went, day and all, for selecting.
        let painted = self.painted.clone();
        let id = message.id;
        let outline = canvas(
            move |bounds, _, _| painted.borrow_mut().add_row(id, bounds),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        div()
            .w_full()
            .relative()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .when_some(start_note, |column, note| {
                column.child(
                    div()
                        .px(px(16.))
                        .pt(px(16.))
                        .pb(px(4.))
                        .text_size(px(13.))
                        .text_color(rgb(INK_SOFT))
                        .child(note),
                )
            })
            .when(new_day, |column| {
                column.child(day_divider(&sent, top_selected))
            })
            .child(row)
            .child(outline)
            .into_any_element()
    }

    /// One message's row, in the channel or the open thread: who sent it
    /// and when, unless it follows on from `previous`, and all it has. Says
    /// too whether its name line is selected, for the day above it.
    fn message_row(
        &mut self,
        message: &Message,
        previous: Option<&Message>,
        place: Place,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, bool) {
        for image in message
            .images
            .iter()
            .chain(
                message
                    .previews
                    .iter()
                    .filter_map(|preview| preview.image.as_ref()),
            )
            .chain(
                message
                    .files
                    .iter()
                    .filter_map(|file| file.preview.as_ref()),
            )
        {
            self.load_image(image, cx);
        }
        let sent = local(message.sent_at_ms);
        let (_, grouped) = starts(previous, message);
        let author = self.author_of(message);
        let in_thread = place == Place::Thread;
        let covered = self
            .text_selection
            .as_ref()
            .filter(|selection| selection.in_thread == in_thread)
            .and_then(|selection| selection.covers(message));
        let top_selected = covered.as_ref().is_some_and(|covered| covered.top);
        let images_selected = covered.as_ref().is_some_and(|covered| covered.images);
        let text_selected = covered.and_then(|covered| covered.text);

        let gutter = if grouped {
            div().w(px(32.)).flex_none().into_any_element()
        } else {
            let author_id = message.author_id.clone();
            div()
                .id(ElementId::NamedInteger("avatar".into(), message.id as u64))
                .flex_none()
                .cursor_pointer()
                .on_click(cx.listener(move |chat, _, window, cx| {
                    chat.show_profile(author_id.clone(), window, cx)
                }))
                .child(self.avatar(&message.author_id, 32.))
                .into_any_element()
        };
        let author_id = message.author_id.clone();

        // As shown: formatted, its marks hidden.
        let shown = format(&message.body);
        // Names mentioned, as the server found them when it was sent.
        let me = self.me.as_deref().unwrap_or_default();
        let mentions_me = message.mentions.iter().any(|id| id == me);
        // New to you since you last read the channel, and someone else's.
        let fresh_mention = mentions_me
            && message.author_id != me
            && self.fresh_after.is_some_and(|after| message.id > after);
        let mentions: Vec<(Range<usize>, bool)> = if !message.body.contains('@') {
            Vec::new()
        } else {
            let mut named: Vec<(&str, &str)> = self
                .people
                .iter()
                .map(|(id, name)| (id.as_str(), name.as_str()))
                .collect();
            named.extend(BROADCASTS);
            // Found as the server found them, in what was typed, and drawn
            // where they are in what's shown.
            find_mentions(&message.body, &named)
                .into_iter()
                .filter_map(|(range, ids)| Some((shown.shown(range)?, ids)))
                .filter(|(_, ids)| {
                    ids.iter()
                        .any(|id| is_broadcast(id) || message.mentions.iter().any(|m| m == id))
                })
                // @channel and @here are to you if they reached you.
                .map(|(range, ids)| {
                    let yours =
                        ids.contains(&me) || (mentions_me && ids.iter().any(|id| is_broadcast(id)));
                    (range, yours)
                })
                .collect()
        };

        let id = message.id;
        // A message with replies is changed in the channel, and a reply in
        // the thread.
        let here = in_thread == message.parent_id.is_some();
        let editing = self.editing == Some(id) && here;
        let mine = self.sent_by_me(message) && here;
        let saved = self.saved.contains(&id);
        // A few emoji on their own are shown big.
        let big = emoji::only_emoji(&message.body).is_some_and(|count| count <= 8);
        let row = div()
            .id(ElementId::NamedInteger("message".into(), id as u64))
            .on_hover(cx.listener(move |chat, hovered: &bool, _, cx| {
                chat.hover_message(id, place, *hovered, cx)
            }))
            .relative()
            .w_full()
            .px(px(16.))
            .pt(if grouped { px(1.) } else { px(8.) })
            .pb(px(1.))
            .flex()
            .gap(px(10.))
            .map(|row| {
                if fresh_mention {
                    row.bg(rgb(MENTION_WASH))
                        .hover(|style| style.bg(rgb(MENTION_WASH_HOVER)))
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .bottom_0()
                                .w(px(3.))
                                .bg(rgb(MENTION_BAR)),
                        )
                } else {
                    row.hover(|style| style.bg(rgb(BLUE_TINT)))
                }
            })
            // Under everything else in the row, fading after a moment.
            .when(self.lit == Some(id), |row| {
                row.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .bg(rgb(LIT_WASH))
                        .with_animation(
                            ElementId::NamedInteger("lit".into(), self.lits),
                            Animation::new(LIT_FOR)
                                .with_easing(|done| ((done - 0.5) * 2.).clamp(0., 1.)),
                            |wash, faded| wash.opacity(1. - faded),
                        ),
                )
            })
            .child(gutter)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .when(!grouped, |column| {
                        column.child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap_2()
                                .child(
                                    // A long name gives way, with "…"; the
                                    // time beside it never does.
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .when(top_selected, selected)
                                        .id(ElementId::NamedInteger("author".into(), id as u64))
                                        .cursor_pointer()
                                        .hover(|style| style.underline())
                                        .on_click(cx.listener(move |chat, _, window, cx| {
                                            chat.show_profile(author_id.clone(), window, cx)
                                        }))
                                        .child(author),
                                )
                                .children(
                                    self.badge_of(&message.author_id)
                                        .map(|what| member_badge(what, 10.5)),
                                )
                                .children(
                                    self.org_of(&message.author_id)
                                        .map(|org| org_badge(org, 10.5)),
                                )
                                .children(self.status_badge(
                                    &message.author_id,
                                    ElementId::NamedInteger("author-status".into(), id as u64),
                                ))
                                .child(
                                    div()
                                        .flex_none()
                                        .text_size(px(11.5))
                                        .font_features(tabular_digits())
                                        .text_color(rgb(INK_SOFT))
                                        .when(top_selected, selected)
                                        .child(sent.strftime("%-I:%M %p").to_string()),
                                ),
                        )
                    })
                    .when(message.pinned_by.is_some() || saved, |column| {
                        column.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_size(px(12.))
                                .text_color(rgb(INK_SOFT))
                                .when_some(message.pinned_by.clone(), |line, by| {
                                    line.child(icon("pin", 12.).text_color(rgb(INK_SOFT)))
                                        .child(format!("Pinned by {}", self.name_or_you(&by)))
                                })
                                .when(message.pinned_by.is_some() && saved, |line| line.child("·"))
                                .when(saved, |line| {
                                    line.child(icon("bookmark", 12.).text_color(rgb(BLUE)))
                                        .child("Saved for later")
                                }),
                        )
                    })
                    .when(editing, |column| column.child(self.render_editor(cx)))
                    .when(!editing && !message.body.is_empty(), |column| {
                        let links = find_links(&message.body)
                            .into_iter()
                            .filter_map(|range| {
                                let url = link_url(&message.body[range.clone()]);
                                Some((shown.shown(range)?, url))
                            })
                            .collect();
                        let id = message.id;
                        let chat = cx.entity().downgrade();
                        // A long one (a pasted log, an export) folded to its
                        // first lines, so it doesn't push the conversation
                        // off the screen.
                        // An agent's answer isn't: it's what was asked for,
                        // and it's written as it's read.
                        let foldable = !big
                            && message.work.is_none()
                            && (shown.text.lines().count() > FOLD_LINES
                                || shown.text.chars().count() > FOLD_CHARS);
                        let folded = foldable && !self.unfolded.contains(&id);
                        column
                            .child(
                                div()
                                    .when(big, |text| text.text_size(px(32.)).line_height(px(42.)))
                                    .when(folded, |text| text.max_h(px(FOLD_TO)).overflow_hidden())
                                    .child(SelectableText::new(
                                        shown.text.clone(),
                                        &shown.marks,
                                        message.edited_at_ms.filter(|_| !big).map(|_| " (edited)"),
                                        text_selected,
                                        links,
                                        mentions,
                                        self.hovered_link
                                            .filter(|(message_id, _)| *message_id == id)
                                            .map(|(_, start)| start),
                                        TextColors {
                                            selection: rgba(SELECTION).into(),
                                            link: rgb(BLUE).into(),
                                            mention: rgb(BLUE_DEEP).into(),
                                            mention_wash: rgb(BLUE_WASH).into(),
                                            you: rgb(MENTION_YOU).into(),
                                            you_wash: rgb(MENTION_YOU_WASH).into(),
                                            soft: rgb(INK_SOFT).into(),
                                            code: rgb(CODE_INK).into(),
                                            code_wash: rgb(CODE_WASH).into(),
                                            bar: rgb(FIELD).into(),
                                        },
                                        id,
                                        self.painted_in(in_thread).clone(),
                                        move |start, _, cx| {
                                            chat.update(cx, |chat, cx| {
                                                chat.hover_link(id, start, cx)
                                            })
                                            .ok();
                                        },
                                    )),
                            )
                            .when(foldable, |column| {
                                column.child(
                                    div()
                                        .id(ElementId::NamedInteger("fold".into(), id as u64))
                                        .pt(px(2.))
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(BLUE))
                                        .cursor_pointer()
                                        .hover(|style| style.underline())
                                        .on_click(cx.listener(move |chat, _, _, cx| {
                                            if !chat.unfolded.remove(&id) {
                                                chat.unfolded.insert(id);
                                            }
                                            // Its height changed, in the channel and
                                            // the thread both: it grows and shrinks
                                            // below where it is, rather than its
                                            // list keeping to its end.
                                            let top = chat.list.logical_scroll_top();
                                            let thread_top = chat.thread_list.logical_scroll_top();
                                            chat.remeasure_message(id);
                                            chat.list.scroll_to(top);
                                            chat.thread_list.scroll_to(thread_top);
                                            cx.notify();
                                        }))
                                        .child(if folded { "Show more" } else { "Show less" }),
                                )
                            })
                    })
                    // "(edited)" goes after the text, unless there's none or
                    // it's big emoji, when it goes under.
                    .when(
                        !editing
                            && message.edited_at_ms.is_some()
                            && (big || message.body.is_empty()),
                        |column| {
                            column.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(INK_SOFT))
                                    .child("(edited)"),
                            )
                        },
                    )
                    .when_some(message.work.as_ref(), |column, work| {
                        column.child(self.render_work(message, work, cx))
                    })
                    .when(!message.images.is_empty(), |column| {
                        column.child(self.render_images(message, images_selected, cx))
                    })
                    .when(!message.files.is_empty(), |column| {
                        column.child(self.render_files(message, images_selected, cx))
                    })
                    .children(
                        message
                            .previews
                            .iter()
                            .map(|preview| self.render_link_preview(preview, cx)),
                    )
                    .children(self.render_reactions(message, place, cx))
                    .when_some(
                        message.replies.clone().filter(|_| !in_thread),
                        |column, replies| {
                            column.child(self.render_replies_link(message, &replies, cx))
                        },
                    ),
            )
            // Only on the message pointed at: one bar, not one per message.
            // In an archived channel, a message can only be saved.
            .when(
                !editing
                    && (self.hovered_message == Some((id, place))
                        || self
                            .picker
                            .as_ref()
                            .is_some_and(|open| open.target == PickerTarget::Reaction(id, place))),
                |row| {
                    let archived = self
                        .channel(&message.channel_id)
                        .is_some_and(|c| c.archived);
                    let threadable = !in_thread && message.parent_id.is_none();
                    let marks = Marks {
                        mine,
                        my_agents: here && self.is_my_agent(&message.author_id),
                        pinned: message.pinned_by.is_some(),
                        saved,
                        archived,
                        threadable,
                    };
                    row.child(self.render_reaction_bar(message, marks, place, cx))
                },
            );
        (row, top_selected)
    }

    /// How an agent's work on a message is going, under its text: what
    /// it's doing, the steps it took, what it's asking permission for, and
    /// how it ended if not well. Where it's being written, its owner can
    /// stop it and answer what it asks.
    fn render_work(&self, message: &Message, work: &Work, cx: &mut Context<Self>) -> AnyElement {
        let id = message.id;
        let host = self.agent_host.read(cx);
        let here = host.working_on(id);
        let choices = host.asking(id).map(|asking| asking.choices.clone());
        let agent = self.name(&message.author_id);
        let owner = self.agent_of(&message.author_id).map_or_else(
            || "its owner".to_string(),
            |agent| self.name_or_you(&agent.owner_id),
        );
        let expanded = self.expanded_work.contains(&id);
        let mut column = div().flex().flex_col().gap(px(4.)).pt(px(2.));
        if work.state == WorkState::Working {
            let doing = work
                .steps
                .iter()
                .rev()
                .find(|step| step.status == StepStatus::Running)
                .map(|step| step.title.clone())
                .unwrap_or_else(|| {
                    if message.body.is_empty() {
                        "Thinking…".to_string()
                    } else {
                        "Writing…".to_string()
                    }
                });
            column = column.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .text_color(rgb(INK_SOFT))
                    .child(
                        div()
                            .size(px(7.))
                            .flex_none()
                            .rounded_full()
                            .bg(rgb(BLUE))
                            .with_animation(
                                ElementId::NamedInteger("working".into(), id as u64),
                                Animation::new(Duration::from_millis(1200)).repeat(),
                                |dot, t| dot.opacity(0.3 + 0.7 * (1. - (2. * t - 1.).abs())),
                            ),
                    )
                    .child(div().min_w_0().truncate().child(doing))
                    .when(here, |line| {
                        line.child(
                            link_button(
                                ElementId::NamedInteger("stop-agent".into(), id as u64),
                                "Stop",
                            )
                            .on_click(cx.listener(
                                move |chat, _, _, cx| {
                                    chat.agent_host.update(cx, |host, cx| host.stop(id, cx))
                                },
                            )),
                        )
                    }),
            );
        }
        if !work.steps.is_empty() {
            let count = work.steps.len();
            column = column.child(
                div()
                    .id(ElementId::NamedInteger("steps".into(), id as u64))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .cursor_pointer()
                    .hover(|style| style.text_color(rgb(INK)))
                    .on_click(cx.listener(move |chat, _, _, cx| {
                        if !chat.expanded_work.remove(&id) {
                            chat.expanded_work.insert(id);
                        }
                        chat.remeasure_message(id);
                        cx.notify();
                    }))
                    .child(if expanded { "▾" } else { "▸" })
                    .child(format!("{count} step{}", if count == 1 { "" } else { "s" })),
            );
            if expanded {
                column = column.child(div().pl(px(14.)).flex().flex_col().gap(px(2.)).children(
                    work.steps.iter().map(|step| {
                        let (mark, color) = match step.status {
                            StepStatus::Running => ("…", INK_SOFT),
                            StepStatus::Done => ("✓", ONLINE),
                            StepStatus::Failed => ("✗", CORAL),
                        };
                        div()
                            .flex()
                            .gap(px(6.))
                            .text_size(px(12.5))
                            .child(
                                div()
                                    .w(px(12.))
                                    .flex_none()
                                    .text_color(rgb(color))
                                    .child(mark),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .text_color(rgb(INK_SOFT))
                                    .child(step.title.clone()),
                            )
                    }),
                ));
            }
        }
        if let Some(question) = &work.asking {
            let answer: AnyElement = match choices {
                Some(choices) => div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(choices.into_iter().enumerate().map(|(n, choice)| {
                        let allows = choice.allows();
                        div()
                            .id(ElementId::Name(format!("choice-{id}-{n}").into()))
                            .h(px(28.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .rounded(px(7.))
                            .cursor_pointer()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(13.))
                            .map(|button| {
                                if allows {
                                    button
                                        .bg(rgb(BLUE))
                                        .text_color(rgb(PAPER))
                                        .hover(|style| style.bg(rgb(BLUE_DEEP)))
                                } else {
                                    button
                                        .border_1()
                                        .border_color(rgb(FIELD))
                                        .bg(rgb(PAPER))
                                        .hover(|style| style.bg(rgb(SIDEBAR)))
                                }
                            })
                            .on_click(cx.listener(move |chat, _, _, cx| {
                                let choice = choice.id.clone();
                                chat.agent_host
                                    .update(cx, |host, cx| host.choose(id, &choice, cx))
                            }))
                            .child(choice.name.clone())
                    }))
                    .into_any_element(),
                None => div()
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child(format!(
                        "Waiting for {owner} to answer, on the computer that runs it."
                    ))
                    .into_any_element(),
            };
            column = column.child(
                div()
                    .mt(px(2.))
                    .px(px(12.))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(BLUE_WASH))
                    .bg(rgb(BLUE_TINT))
                    .child(format!("{agent} asks to: {question}"))
                    .child(answer),
            );
        }
        let ending = match (work.state, &work.note) {
            (WorkState::Failed, note) => Some((
                note.clone()
                    .unwrap_or_else(|| "Something went wrong.".to_string()),
                CORAL,
            )),
            (WorkState::Stopped, Some(note)) => Some((format!("Stopped. {note}"), INK_SOFT)),
            (WorkState::Stopped, None) => Some(("Stopped.".to_string(), INK_SOFT)),
            (WorkState::Done, Some(note)) => Some((note.clone(), INK_SOFT)),
            (WorkState::Done, None) if message.body.is_empty() && work.steps.is_empty() => {
                Some(("It had nothing to say.".to_string(), INK_SOFT))
            }
            _ => None,
        };
        if let Some((text, color)) = ending {
            column = column.child(div().text_size(px(13.)).text_color(rgb(color)).child(text));
        }
        column.into_any_element()
    }

    /// The box a message of yours is changed in, in place of its text.
    fn render_editor(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let action = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .text_color(rgb(BLUE))
                .cursor_pointer()
                .hover(|style| style.underline())
                .child(label)
        };
        div()
            .pt(px(2.))
            .pb(px(2.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .px_3()
                    .py(px(7.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(BLUE))
                    .bg(rgb(PAPER))
                    .child(self.edit_input.clone()),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child("Escape to")
                    .child(
                        action("cancel-edit", "cancel").on_click(
                            cx.listener(|chat, _, window, cx| chat.stop_editing(window, cx)),
                        ),
                    )
                    .child("· Return to")
                    .child(
                        action("save-edit", "save").on_click(
                            cx.listener(|chat, _, window, cx| chat.save_edit(window, cx)),
                        ),
                    ),
            )
    }

    /// The frame every form pane sits in, with a way back to the open
    /// conversation beside its title, as the web app's panes have: where
    /// you are, and how to get out.
    fn pane(&self, title: impl Into<SharedString>, cx: &mut Context<Self>) -> Div {
        div()
            .track_focus(&self.pane_focus)
            .flex_1()
            .min_w_0()
            .px(px(20.))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .pb(px(6.))
                    // With no conversation open, there's nowhere to go back
                    // to.
                    .when(self.selected.is_some(), |heading| {
                        heading.ml(px(-6.)).child(
                            div()
                                .id("pane-back")
                                .size(px(26.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.))
                                .cursor_pointer()
                                .hover(|style| style.bg(rgb(BLUE_TINT)))
                                .active(|style| style.bg(rgb(BLUE_WASH)))
                                .tooltip(|_, cx| {
                                    Tip::view("Back to the conversation (Esc)".into(), cx)
                                })
                                .on_click(cx.listener(|chat, _, window, cx| {
                                    chat.back_to_messages(window, cx)
                                }))
                                .child(icon("chevron-left", 16.).text_color(rgb(INK_SOFT))),
                        )
                    })
                    .child(heading_text(18.).min_w_0().truncate().child(title.into())),
            )
    }

    fn problem_note(&self) -> Option<impl IntoElement> {
        self.problem.clone().map(|problem| {
            div()
                .px(px(12.))
                .py(px(8.))
                .rounded(px(8.))
                .bg(rgb(CORAL_WASH))
                .text_color(rgb(CORAL))
                .child(problem)
        })
    }

    /// The open channel's details: its topic and name to change, who's in
    /// it, if it's private, and leaving and archiving it.
    fn render_channel_details(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(channel) = self.selected_channel() else {
            return div().into_any_element();
        };
        let manage = self.may_manage(channel);
        let me = self.me.clone().unwrap_or_default();
        let name = channel.name.clone();
        let typed = self.rename_input.read(cx).text().to_string();
        let renamed = match channel_name(&typed) {
            _ if typed.trim().is_empty() => None,
            Ok(name) if name == channel.name => None,
            Ok(name) => Some(format!("It will be called #{name}.")),
            Err(problem) => Some(problem.to_string()),
        };
        let typed_topic = self.topic_input.read(cx).text().to_string();
        let topic_count =
            tidy_topic(&typed_topic).map_or(MAX_TOPIC_CHARS + 1, |topic| topic.chars().count());

        let mut form = div().w_full().max_w(px(460.)).flex().flex_col().gap(px(6.));
        if channel.archived {
            form = form.child(div().text_color(rgb(INK_SOFT)).child(format!(
                "#{name} is archived: nothing in it can change until it’s unarchived."
            )));
        } else {
            form = form
                .child(label("Topic"))
                .child(field(&self.topic_input))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(if topic_count > MAX_TOPIC_CHARS {
                            CORAL
                        } else {
                            INK_SOFT
                        }))
                        .child(format!(
                            "Shown beside its name, to everyone. {topic_count} of {MAX_TOPIC_CHARS} characters."
                        )),
                )
                .when(manage, |form| {
                    form.child(div().h(px(4.)))
                        .child(label("Name"))
                        .child(field(&self.rename_input))
                        .children(renamed.map(|note| {
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(INK_SOFT))
                                .child(note)
                        }))
                })
                .child(div().h(px(4.)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            primary_button("details-save", if self.busy { "One sec…" } else { "Save" })
                                .on_click(cx.listener(|chat, _, window, cx| {
                                    chat.save_details(window, cx)
                                })),
                        )
                        .child(self.cancel_button(cx)),
                );
        }
        let mut pane = self
            .pane(format!("#{name}"), cx)
            .child(form)
            .children(self.problem_note());

        // Who's in a private channel, or the guests in a public one, and
        // taking them out.
        let public_guests = channel.kind == ChannelKind::Public && !channel.member_ids.is_empty();
        if channel.kind == ChannelKind::Private || public_guests {
            let mut people: Vec<String> = channel.member_ids.clone();
            people.sort_by_key(|id| self.name(id).to_lowercase());
            let heading = if public_guests {
                format!("Guests in #{name} · {}", people.len())
            } else {
                format!("In #{name} · {}", people.len())
            };
            pane = pane
                .child(section_title(heading))
                .child(
                    div()
                        .w_full()
                        .max_w(px(460.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .children(people.into_iter().map(|user_id| {
                            let you = user_id == me;
                            let out = user_id.clone();
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(self.avatar_online(&user_id, 24., PAPER))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(if you {
                                            format!("{} (you)", self.name(&user_id))
                                        } else {
                                            self.name(&user_id)
                                        }),
                                )
                                .children(self.org_of(&user_id).map(|org| org_badge(org, 11.)))
                                .child(div().flex_1())
                                // Your agent you can take out as you can leave.
                                .when(
                                    !you && ((manage && !channel.archived)
                                        || self.is_my_agent(&user_id)),
                                    |row| {
                                        row.child(
                                            div()
                                                .id(ElementId::Name(
                                                    format!("take-out-{user_id}").into(),
                                                ))
                                                .text_color(rgb(CORAL))
                                                .cursor_pointer()
                                                .hover(|style| style.underline())
                                                .on_click(cx.listener(
                                                    move |chat, _, window, cx| {
                                                        chat.take_out(out.clone(), window, cx)
                                                    },
                                                ))
                                                .child("Take out"),
                                        )
                                    },
                                )
                        })),
                )
                .when(
                    !channel.archived
                        && !self.guest
                        && (!public_guests || self.role.manages_people()),
                    |pane| {
                        pane.child(
                            link_button(
                                "details-add-people",
                                if public_guests {
                                    "Add guests"
                                } else {
                                    "Add people"
                                },
                            )
                            .on_click(cx.listener(
                                |chat, _, window, cx| chat.show(Pane::AddPeople, window, cx),
                            )),
                        )
                    },
                );
        }

        if let Some(sharing) = self.render_sharing(channel, cx) {
            pane = pane.child(sharing);
        }

        // Leaving, and archiving.
        let leavable = !channel.is_general() && !self.left.contains(&channel.id);
        let mut actions = div().flex().flex_col().gap(px(10.)).max_w(px(460.));
        if leavable {
            actions = actions.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        link_button("leave-channel", format!("Leave #{name}")).on_click(
                            cx.listener(|chat, _, window, cx| chat.leave_channel(window, cx)),
                        ),
                    )
                    .child(div().text_size(px(12.)).text_color(rgb(INK_SOFT)).child(
                        if channel.kind == ChannelKind::Private {
                            "Someone in it would have to add you back."
                        } else {
                            "It leaves your sidebar. Browse channels to join it again."
                        },
                    )),
            );
        }
        if manage {
            actions =
                actions.child(if channel.archived {
                    link_button("unarchive-channel", format!("Unarchive #{name}"))
                        .on_click(
                            cx.listener(|chat, _, window, cx| chat.set_archived(false, window, cx)),
                        )
                        .into_any_element()
                } else if self.archiving {
                    div()
                        .px(px(12.))
                        .py(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .rounded(px(8.))
                        .bg(rgb(CORAL_WASH))
                        .child(format!(
                            "Archive #{name}? It leaves everyone’s sidebar, and nobody can say \
                         anything in it. Everything in it stays, to read and search, and it \
                         can be unarchived."
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(16.))
                                .child(
                                    div()
                                        .id("confirm-archive")
                                        .h(px(30.))
                                        .px(px(12.))
                                        .flex()
                                        .items_center()
                                        .rounded(px(8.))
                                        .bg(rgb(CORAL))
                                        .text_color(rgb(PAPER))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|chat, _, window, cx| {
                                            chat.set_archived(true, window, cx)
                                        }))
                                        .child(if self.busy {
                                            "One sec…".to_string()
                                        } else {
                                            format!("Archive #{name}")
                                        }),
                                )
                                .child(link_button("cancel-archive", "Cancel").on_click(
                                    cx.listener(|chat, _, _, cx| {
                                        chat.archiving = false;
                                        cx.notify();
                                    }),
                                )),
                        )
                        .into_any_element()
                } else {
                    div()
                        .id("archive-channel")
                        .text_color(rgb(CORAL))
                        .cursor_pointer()
                        .hover(|style| style.underline())
                        .on_click(cx.listener(|chat, _, _, cx| {
                            chat.archiving = true;
                            chat.problem = None;
                            cx.notify();
                        }))
                        .child(format!("Archive #{name}"))
                        .into_any_element()
                });
        }
        if leavable || manage {
            pane = pane
                .child(section_title("Leaving and archiving"))
                .child(actions);
        }
        pane.into_any_element()
    }

    /// The open channel's pinned messages, the most recently pinned first,
    /// each opening where it was said.
    fn render_pins(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(channel) = self.selected_channel() else {
            return div().into_any_element();
        };
        let place = match channel.kind {
            ChannelKind::Direct => "this conversation".to_string(),
            _ => format!("#{}", channel.name),
        };
        let pane = self.pane(format!("Pinned in {place}"), cx);
        let Some((_, pins)) = self.pins.as_ref().filter(|(id, _)| *id == channel.id) else {
            return pane
                .child(div().text_color(rgb(INK_SOFT)).child("Loading…"))
                .into_any_element();
        };
        let archived = channel.archived;
        let rows: Vec<Stateful<Div>> = pins
            .iter()
            .map(|message| {
                let id = message.id;
                // Nothing changes in an archived channel.
                let unpin = (!archived).then(|| {
                    link_button(ElementId::NamedInteger("unpin".into(), id as u64), "Unpin")
                        .on_click(cx.listener(move |chat, _, _, cx| {
                            cx.stop_propagation();
                            chat.set_pinned(id, false, cx)
                        }))
                });
                self.summary_row("pin", message, None, unpin, cx)
            })
            .collect();
        self.summary_list(
            pane,
            "pins",
            pins.is_empty(),
            "Nothing's pinned here yet. Point at a message and click the pin to keep it here \
             for everyone.",
            rows,
            cx,
        )
    }

    /// The messages you've saved for later, from every channel you can
    /// see, the most recently saved first, each opening where it was said.
    fn render_saved(&self, cx: &mut Context<Self>) -> AnyElement {
        let pane = self.pane("Saved for later", cx);
        let Some(saved) = self.saved_list.as_ref() else {
            return pane
                .child(div().text_color(rgb(INK_SOFT)).child("Loading…"))
                .into_any_element();
        };
        let rows: Vec<Stateful<Div>> = saved
            .iter()
            .map(|message| {
                let (id, channel_id) = (message.id, message.channel_id.clone());
                let place = match self.channel(&message.channel_id) {
                    Some(channel) if channel.kind == ChannelKind::Direct => self.title(channel),
                    Some(channel) => format!("#{}", channel.name),
                    None => String::new(),
                };
                let remove = link_button(
                    ElementId::NamedInteger("unsave".into(), id as u64),
                    "Remove",
                )
                .on_click(cx.listener(move |chat, _, _, cx| {
                    cx.stop_propagation();
                    chat.set_saved(channel_id.clone(), id, false, cx)
                }));
                self.summary_row("saved", message, Some(place), Some(remove), cx)
            })
            .collect();
        self.summary_list(
            pane,
            "saved",
            saved.is_empty(),
            "Nothing's saved yet. Point at a message and click the bookmark to keep it here, \
             just for you.",
            rows,
            cx,
        )
    }

    /// A pane's list of messages, scrolling once it's longer than the pane,
    /// or what to say when there are none, and Back.
    fn summary_list(
        &self,
        pane: Div,
        name: &'static str,
        empty: bool,
        nothing: &'static str,
        rows: Vec<Stateful<Div>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list = if empty {
            div().text_color(rgb(INK_SOFT)).child(nothing)
        } else {
            div()
                .w_full()
                .max_w(px(560.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .children(rows)
        };
        pane.child(
            div()
                .id(SharedString::from(format!("{name}-list")))
                // Its own height, until that's more than the pane has.
                .min_h_0()
                .overflow_y_scroll()
                .child(list),
        )
        .child(
            div().pt(px(6.)).child(
                link_button(SharedString::from(format!("{name}-back")), "Back")
                    .on_click(cx.listener(|chat, _, window, cx| chat.back_to_messages(window, cx))),
            ),
        )
        .into_any_element()
    }

    /// A message in a list of them: who said it, where if `place` says,
    /// when, and its first few lines. A click opens it where it was said.
    fn summary_row(
        &self,
        kind: &'static str,
        message: &Message,
        place: Option<String>,
        action: Option<Stateful<Div>>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let opened = message.clone();
        // Its first few lines, as shown.
        let formatted = format(&message.body).text;
        let body = formatted.trim();
        let mut shown: String = body.lines().take(3).collect::<Vec<_>>().join("\n");
        if body.lines().count() > 3 {
            shown.push('…');
        }
        let sent = local(message.sent_at_ms)
            .strftime("%b %-d, %-I:%M %p")
            .to_string();
        let when = match place {
            Some(place) if !place.is_empty() => format!("{place} · {sent}"),
            _ => sent,
        };
        div()
            .id(ElementId::NamedInteger(kind.into(), message.id as u64))
            .px(px(10.))
            .py(px(8.))
            .flex()
            .gap(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(BLUE_TINT)))
            .on_click(cx.listener(move |chat, _, window, cx| chat.open_pin(&opened, window, cx)))
            .child(self.avatar(&message.author_id, 28.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.author_of(message)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(rgb(INK_SOFT))
                                    .child(when),
                            ),
                    )
                    .child(div().line_clamp(3).child(if shown.is_empty() {
                        notice_text(message)
                    } else {
                        shown
                    })),
            )
            .children(action)
    }

    /// Every public channel, joined or not, and the archived channels you
    /// can see, to open.
    fn render_browse(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut open: Vec<&Channel> = self
            .channels
            .iter()
            .filter(|channel| channel.kind == ChannelKind::Public && !channel.archived)
            .collect();
        open.sort_by(|a, b| a.name.cmp(&b.name));
        let mut archived: Vec<&Channel> = self
            .channels
            .iter()
            .filter(|channel| channel.kind != ChannelKind::Direct && channel.archived)
            .collect();
        archived.sort_by(|a, b| a.name.cmp(&b.name));

        let row = |channel: &Channel, cx: &mut Context<Self>| {
            let joined = !self.left.contains(&channel.id) && !channel.archived;
            let id = channel.id.clone();
            let open_id = channel.id.clone();
            div()
                .id(ElementId::Name(format!("browse-{}", channel.id).into()))
                .px(px(8.))
                .py(px(6.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(BLUE_TINT)))
                .on_click(cx.listener(move |chat, _, window, cx| {
                    chat.open_from_browse(open_id.clone(), window, cx)
                }))
                .child(
                    icon(
                        if channel.kind == ChannelKind::Private {
                            "lock"
                        } else {
                            "hash"
                        },
                        14.,
                    )
                    .text_color(rgb(INK_SOFT)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(channel.name.clone()),
                        )
                        .when(!channel.topic.is_empty(), |text| {
                            text.child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(rgb(INK_SOFT))
                                    .child(channel.topic.clone()),
                            )
                        }),
                )
                .map(|row| {
                    if joined {
                        row.child(div().text_size(px(12.)).text_color(rgb(INK_SOFT)).child(
                            if self.closed.contains(&channel.id) {
                                "Closed"
                            } else {
                                "Joined"
                            },
                        ))
                    } else if channel.archived {
                        row
                    } else {
                        row.child(
                            link_button(
                                ElementId::Name(format!("join-{}", channel.id).into()),
                                "Join",
                            )
                            .on_click(cx.listener(
                                move |chat, _, window, cx| {
                                    cx.stop_propagation();
                                    chat.join_channel(id.clone(), window, cx)
                                },
                            )),
                        )
                    }
                })
        };

        let mut pane = self
            .pane("Browse channels", cx)
            .child(div().text_color(rgb(INK_SOFT)).child(
                "Every public channel. Open one to read it, or join it to keep it in your sidebar.",
            ))
            .child(
                div()
                    .w_full()
                    .max_w(px(520.))
                    .flex()
                    .flex_col()
                    .children(open.into_iter().map(|channel| row(channel, cx))),
            );
        // Closed private channels and conversations, to find again; closed
        // public ones are among those above.
        let mut closed: Vec<&Channel> = self
            .channels
            .iter()
            .filter(|channel| {
                channel.kind != ChannelKind::Public
                    && !channel.archived
                    && self.closed.contains(&channel.id)
            })
            .collect();
        closed.sort_by_key(|channel| self.plain_title(channel).to_lowercase());
        if !closed.is_empty() {
            pane =
                pane.child(section_title("Closed")).child(
                    div().w_full().max_w(px(520.)).flex().flex_col().children(
                        closed.into_iter().map(|channel| {
                            let id = channel.id.clone();
                            let mark: AnyElement = match channel.kind {
                                ChannelKind::Direct if Self::is_group(channel) => {
                                    self.group_mark(channel, 20., PAPER)
                                }
                                ChannelKind::Direct => self.avatar_online(
                                    &self.other_person(channel).unwrap_or_default(),
                                    20.,
                                    PAPER,
                                ),
                                _ => icon("lock", 14.)
                                    .text_color(rgb(INK_SOFT))
                                    .into_any_element(),
                            };
                            div()
                                .id(ElementId::Name(
                                    format!("browse-closed-{}", channel.id).into(),
                                ))
                                .px(px(8.))
                                .py(px(6.))
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .rounded(px(8.))
                                .cursor_pointer()
                                .hover(|style| style.bg(rgb(BLUE_TINT)))
                                .on_click(cx.listener(move |chat, _, window, cx| {
                                    chat.select(id.clone(), window, cx)
                                }))
                                .child(
                                    div()
                                        .w(px(20.))
                                        .flex_none()
                                        .flex()
                                        .justify_center()
                                        .child(mark),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(self.title(channel)),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(INK_SOFT))
                                        .child("Open"),
                                )
                        }),
                    ),
                );
        }
        if !archived.is_empty() {
            pane = pane.child(section_title("Archived")).child(
                div()
                    .w_full()
                    .max_w(px(520.))
                    .flex()
                    .flex_col()
                    .children(archived.into_iter().map(|channel| row(channel, cx))),
            );
        }
        pane.child(
            div()
                .pt(px(6.))
                .flex()
                .gap(px(16.))
                .child(
                    link_button("browse-new-channel", "Create a channel").on_click(
                        cx.listener(|chat, _, window, cx| chat.show(Pane::NewChannel, window, cx)),
                    ),
                )
                .child(self.cancel_button(cx)),
        )
        .children(self.problem_note())
        .into_any_element()
    }

    fn render_new_channel(&self, cx: &mut Context<Self>) -> AnyElement {
        let typed = self.channel_name_input.read(cx).text().to_string();
        let preview = match channel_name(&typed) {
            _ if typed.trim().is_empty() => {
                "Lowercase, with hyphens instead of spaces.".to_string()
            }
            Ok(name) => format!("It will be called #{name}."),
            Err(problem) => problem.to_string(),
        };
        let workspace = self.workspace_name.clone();

        self.pane("Create a channel", cx)
            .child(
                div()
                    .w_full()
                    .max_w(px(400.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(label("Name"))
                    .child(field(&self.channel_name_input))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child(preview),
                    )
                    .child(div().h(px(4.)))
                    .child(self.visibility_option(
                        "public",
                        false,
                        "Public",
                        format!("Anyone in {workspace} can see it and join in."),
                        cx,
                    ))
                    .child(self.visibility_option(
                        "private",
                        true,
                        "Private",
                        "Only people you add can see it.".to_string(),
                        cx,
                    ))
                    .child(div().h(px(4.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(
                                primary_button(
                                    "create-channel",
                                    if self.busy {
                                        "One sec…"
                                    } else {
                                        "Create channel"
                                    },
                                )
                                .on_click(cx.listener(
                                    |chat, _, window, cx| chat.create_channel(window, cx),
                                )),
                            )
                            .child(self.cancel_button(cx)),
                    )
                    .children(self.problem_note()),
            )
            .children(self.render_join_shared(cx))
            .into_any_element()
    }

    fn visibility_option(
        &self,
        id: &'static str,
        private: bool,
        title: &'static str,
        text: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let chosen = self.new_channel_private == private;
        radio_option(id, chosen, title, text).on_click(cx.listener(move |chat, _, _, cx| {
            chat.new_channel_private = private;
            cx.notify();
        }))
    }

    /// Adding an agent: which kind, of those installed here, and its name.
    fn render_new_agent(&self, cx: &mut Context<Self>) -> AnyElement {
        let workspace = self.workspace_name.clone();
        let kinds: AnyElement = match &self.installed {
            None => div()
                .text_color(rgb(INK_SOFT))
                .child("Looking for agents on this computer…")
                .into_any_element(),
            Some(installed) if !installed.iter().any(|(_, here)| *here) => div()
                .px(px(12.))
                .py(px(10.))
                .rounded(px(8.))
                .bg(rgb(SIDEBAR))
                .child(format!(
                    "None is installed on this computer. Install one, such as Claude Code \
                     from {} or Codex from {}, then come back.",
                    agents::RUNTIMES[0].install,
                    agents::RUNTIMES[1].install
                ))
                .into_any_element(),
            Some(installed) => div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .children(installed.iter().map(|&(id, here)| {
                    let chosen = self.agent_runtime == Some(id);
                    let install = agents::runtime(id).map_or("", |runtime| runtime.install);
                    if here {
                        radio_option(id, chosen, runtime_label(id), "Installed".to_string())
                            .on_click(cx.listener(move |chat, _, window, cx| {
                                chat.choose_runtime(id, window, cx)
                            }))
                    } else {
                        unavailable_option(
                            id,
                            runtime_label(id),
                            format!("Not installed. It’s at {install}."),
                        )
                    }
                }))
                .into_any_element(),
        };
        self.pane("Add an agent", cx)
            .child(
                div()
                    .w_full()
                    .max_w(px(440.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().text_color(rgb(INK_SOFT)).child(format!(
                        "An agent is an AI assistant, such as Claude Code or Codex, that runs \
                         on this computer and joins {workspace} as a member. Message it, or \
                         mention it in a channel; everyone there sees what it says. It works \
                         while yaklet is open here, signed in to the agent as you are."
                    )))
                    .child(div().h(px(6.)))
                    .child(label("Agent"))
                    .child(kinds)
                    .child(div().h(px(6.)))
                    .child(label("Name"))
                    .child(field(&self.agent_name_input))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child("What people mention it by."),
                    )
                    .child(div().h(px(6.)))
                    .child(self.folder_field(
                        &self.agent_folder.clone().unwrap_or_else(|| {
                            agents::default_folder(
                                &self.workspace_id,
                                self.agent_name_input.read(cx).text(),
                            )
                        }),
                        cx,
                    ))
                    .child(div().h(px(4.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(
                                primary_button(
                                    "add-agent-button",
                                    if self.busy { "One sec…" } else { "Add agent" },
                                )
                                .on_click(
                                    cx.listener(|chat, _, window, cx| chat.add_agent(window, cx)),
                                ),
                            )
                            .child(self.cancel_button(cx)),
                    )
                    .children(self.problem_note()),
            )
            .into_any_element()
    }

    /// An agent of yours to rename, or give a picture of its own.
    fn render_edit_agent(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(agent_id) = self.editing_agent.clone() else {
            return div().into_any_element();
        };
        let has_picture = self
            .profiles
            .get(&agent_id)
            .is_some_and(|profile| profile.picture.is_some());
        let kind = self
            .agent_of(&agent_id)
            .map_or("its kind", |agent| runtime_label(&agent.runtime));
        let (to_choose, to_reset) = (agent_id.clone(), agent_id.clone());
        let picture = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .pb(px(8.))
            .child(self.avatar(&agent_id, 88.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(if self.picture_busy {
                        div()
                            .text_color(rgb(INK_SOFT))
                            .child("Sending its picture…")
                            .into_any_element()
                    } else {
                        link_button("agent-picture-choose", "Choose a picture…")
                            .on_click(cx.listener(move |chat, _, window, cx| {
                                chat.choose_picture(Some(to_choose.clone()), window, cx)
                            }))
                            .into_any_element()
                    })
                    .when(has_picture && !self.picture_busy, |links| {
                        links.child(
                            link_button("agent-picture-remove", format!("Use the {kind} logo"))
                                .on_click(cx.listener(move |chat, _, window, cx| {
                                    chat.remove_picture(Some(to_reset.clone()), window, cx)
                                })),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child("A photo or a logo: its middle square is used."),
                    ),
            );
        self.pane(format!("Edit {}", self.name(&agent_id)), cx)
            .child(
                div()
                    .w_full()
                    .max_w(px(440.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(picture)
                    .child(label("Name"))
                    .child(field(&self.agent_name_input))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child("What people mention it by. Its messages show the new name."),
                    )
                    .child(div().h(px(6.)))
                    .child(
                        self.folder_field(
                            &self
                                .agent_folder
                                .clone()
                                .unwrap_or_else(|| self.folder_of(&agent_id)),
                            cx,
                        ),
                    )
                    .child(div().h(px(6.)))
                    .child(self.settings_picker(&agent_id, kind, cx))
                    .child(div().h(px(4.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(
                                primary_button(
                                    "save-agent",
                                    if self.busy { "One sec…" } else { "Save" },
                                )
                                .on_click(
                                    cx.listener(|chat, _, window, cx| chat.save_agent(window, cx)),
                                ),
                            )
                            .child(self.cancel_button(cx)),
                    )
                    .children(self.problem_note()),
            )
            .into_any_element()
    }

    /// The settings an agent offers (its model, mode, effort…): as it said
    /// in this window, or as this computer kept them.
    fn offered_settings<'a>(
        &'a self,
        agent_id: &str,
        cx: &'a gpui::App,
    ) -> &'a [crate::acp::Setting] {
        match self.agent_host.read(cx).settings(agent_id) {
            Some(settings) => &settings.0,
            None => self
                .hosted(agent_id)
                .map_or(&[][..], |hosted| hosted.offered.as_slice()),
        }
    }

    /// Choosing an agent's settings, from those it offers on this computer:
    /// its model first, then the rest (its mode, effort…) in the agent's
    /// order, each a dropdown. Each is chosen at once, and used from its
    /// next question.
    fn settings_picker(&self, agent_id: &str, kind: &str, cx: &mut Context<Self>) -> AnyElement {
        // Only the window running it can change it.
        if !self.hosting.iter().any(|id| id == agent_id) || !self.is_my_agent(agent_id) {
            let elsewhere = if self.local_agents.contains(agent_id) {
                "Choose its model and modes in the window that runs it."
            } else {
                "Choose its model and modes on the computer that runs it."
            };
            return div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(label("Model"))
                .child(div().text_color(rgb(INK_SOFT)).child(elsewhere))
                .into_any_element();
        }
        let offered = self.offered_settings(agent_id, cx).to_vec();
        if offered.is_empty() {
            return div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(label("Model"))
                .child(self.settings_unknown(agent_id, kind, cx))
                .into_any_element();
        }
        let mut pane = div().flex().flex_col().gap(px(12.));
        for setting in offered
            .iter()
            .filter(|setting| setting.is_model())
            .chain(offered.iter().filter(|setting| !setting.is_model()))
        {
            pane = pane.child(self.setting_field(agent_id, kind, setting, false, cx));
        }
        pane.child(
            div()
                .text_size(px(12.))
                .text_color(rgb(INK_SOFT))
                .child(format!(
                    "Chosen at once, from what {kind} offers on this computer. Each applies \
                     from its next question, in conversations already going too, and everyone \
                     sees which model it uses."
                )),
        )
        .into_any_element()
    }

    /// What's chosen for one of an agent's settings, if anything.
    fn chosen_setting(&self, agent_id: &str, setting: &str) -> Option<String> {
        self.hosted(agent_id)?.chosen.get(setting).cloned()
    }

    /// Chooses one of an agent of yours's settings (`None` for its
    /// default): kept on this computer, used from its next question, and,
    /// for its model, its name told to everyone.
    fn choose(
        &mut self,
        agent_id: &str,
        setting: &str,
        value: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_my_agent(agent_id) {
            return;
        }
        agents::choose(self.api.base(), agent_id, setting, value);
        self.reload_hosted();
        self.run_agents(cx);
        self.tell_model(agent_id, cx);
        cx.notify();
    }

    /// The settings an agent offers are known: kept, to choose from, and the
    /// model it uses told to everyone if that's changed.
    fn settings_known(&mut self, known: &SettingsKnown, cx: &mut Context<Self>) {
        // Saved only when what's offered has changed.
        let offered = known.settings.offered();
        let kept = self
            .hosted(&known.agent_id)
            .is_some_and(|hosted| hosted.offered == offered);
        if !kept {
            agents::keep_offered(self.api.base(), &known.agent_id, offered);
            self.reload_hosted();
        }
        self.tell_model(&known.agent_id, cx);
        cx.notify();
    }

    /// Tells everyone which model an agent of yours uses, by name, if the
    /// server says otherwise: the one it last answered with, or else the
    /// one chosen if it's offered, or else its default. One at a time, so
    /// the latest is what stays.
    fn tell_model(&mut self, agent_id: &str, cx: &mut Context<Self>) {
        if !self.is_my_agent(agent_id) || !self.hosting.iter().any(|id| id == agent_id) {
            return;
        }
        let Some(model) = self
            .offered_settings(agent_id, cx)
            .iter()
            .find(|setting| setting.is_model())
            .cloned()
        else {
            return;
        };
        let host = self.agent_host.read(cx);
        let name_of = |value: &str| model.name_of(value).map(str::to_string);
        let name = host
            .in_use(agent_id, &model.id)
            .and_then(|value| name_of(&value))
            .or_else(|| {
                self.chosen_setting(agent_id, &model.id)
                    .and_then(|value| name_of(&value))
            })
            .or_else(|| {
                host.default_of(agent_id, &model.id)
                    .and_then(|value| name_of(&value))
            })
            .map(|name| shown_model(&name))
            .unwrap_or_default();
        let said = self.model_said.get(agent_id).cloned().unwrap_or_else(|| {
            self.agent_of(agent_id)
                .and_then(|agent| agent.model.clone())
                .unwrap_or_default()
        });
        if name == said {
            return;
        }
        if !self.model_telling.insert(agent_id.to_string()) {
            // Told again once that's done, with whatever's latest then.
            return;
        }
        let (api, workspace, id) = (
            self.api.clone(),
            self.workspace_id.clone(),
            agent_id.to_string(),
        );
        cx.spawn(async move |this, cx| {
            let told = name.clone();
            let id_sent = id.clone();
            let sent = cx
                .background_executor()
                .spawn(async move {
                    let update = UpdateAgent {
                        model: Some(told),
                        ..UpdateAgent::default()
                    };
                    api.update_agent(&workspace, &id_sent, &update)
                })
                .await;
            this.update(cx, |chat, cx| {
                chat.model_telling.remove(&id);
                match sent {
                    Ok(_) => {
                        chat.model_said.insert(id.clone(), name);
                        // Anything newer meanwhile goes now.
                        chat.tell_model(&id, cx);
                    }
                    Err(problem) => eprintln!("telling everyone {id}'s model: {problem}"),
                }
            })
            .ok();
        })
        .detach();
    }

    /// Picking whom to message: one person, or several for a group.
    fn render_new_direct(&self, cx: &mut Context<Self>) -> AnyElement {
        // Agents aren't for groups; yours are under Agents.
        let others: Vec<(String, String)> = self
            .others()
            .into_iter()
            .filter(|(id, _)| !self.is_agent(id) && self.org_of(id).is_none())
            .collect();
        let pane = self.pane("Message someone", cx);
        if others.is_empty() {
            return pane
                .child(
                    div()
                        .flex()
                        .gap(px(4.))
                        .text_color(rgb(INK_SOFT))
                        .child("Nobody else is here yet.")
                        .when(self.can_invite(), |note| {
                            note.child(link_button("invite-from-direct", "Invite people").on_click(
                                cx.listener(|chat, _, window, cx| {
                                    chat.show(Pane::Invite, window, cx)
                                }),
                            ))
                        }),
                )
                .child(div().pt(px(6.)).child(self.cancel_button(cx)))
                .into_any_element();
        }
        let picked: Vec<String> = self.direct_picks.iter().map(|id| self.name(id)).collect();
        let full = self.direct_picks.len() + 1 >= MAX_DIRECT_PEOPLE;
        let button = match picked.as_slice() {
            [] => "Message".to_string(),
            [one] => format!("Message {one}"),
            names => format!("Message {}", and_list(names)),
        };
        pane.child(div().text_color(rgb(INK_SOFT)).child(format!(
            "Pick one person, or up to {} for a group.",
            MAX_DIRECT_PEOPLE - 1
        )))
        .child(
            div()
                .w_full()
                .max_w(px(400.))
                .flex()
                .flex_col()
                .children(others.into_iter().map(|(user_id, name)| {
                    let chosen = self.direct_picks.contains(&user_id);
                    let toggled = user_id.clone();
                    self.person_row("direct", user_id, name, cx, move |chat, _, cx| {
                        if let Some(ix) = chat.direct_picks.iter().position(|id| *id == toggled) {
                            chat.direct_picks.remove(ix);
                        } else if chat.direct_picks.len() + 1 < MAX_DIRECT_PEOPLE {
                            chat.direct_picks.push(toggled.clone());
                        }
                        cx.notify();
                    })
                    .when(chosen, |row| row.bg(rgb(BLUE_WASH)))
                    .when(!chosen && full, |row| row.opacity(0.5))
                    .child(div().flex_1())
                    .child(
                        div()
                            .size(px(18.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(if chosen { BLUE } else { FIELD }))
                            .when(chosen, |circle| {
                                circle
                                    .bg(rgb(BLUE))
                                    .child(icon("check", 12.).text_color(rgb(PAPER)))
                            }),
                    )
                })),
        )
        .child(
            div()
                .pt(px(6.))
                .flex()
                .items_center()
                .gap(px(16.))
                .child(
                    primary_button(
                        "start-direct",
                        if self.busy {
                            "One sec…".to_string()
                        } else {
                            button
                        },
                    )
                    .when(self.direct_picks.is_empty(), |button| button.opacity(0.5))
                    .on_click(cx.listener(|chat, _, window, cx| {
                        if !chat.direct_picks.is_empty() {
                            let picks = chat.direct_picks.clone();
                            chat.open_direct(picks, window, cx);
                        }
                    })),
                )
                .child(self.cancel_button(cx)),
        )
        .children(self.problem_note())
        .into_any_element()
    }

    /// Someone's profile, over the window: their picture, name and bio, and
    /// a button to message them, or to change it if it's yours.
    fn render_profile_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let user_id = self.profile_card.clone()?;
        let you = self.me.as_deref() == Some(user_id.as_str());
        let online = self.online.contains(&user_id);
        let bio = self
            .profiles
            .get(&user_id)
            .map(|profile| profile.bio.clone())
            .unwrap_or_default();
        let name = self.name(&user_id);
        let (role, removed) = self
            .profiles
            .get(&user_id)
            .map_or((Role::Member, false), |profile| {
                (profile.role, profile.removed)
            });
        let guest = self
            .profiles
            .get(&user_id)
            .and_then(|profile| profile.guest.clone());
        let agent = self.agent_of(&user_id).cloned();
        let mine = self.is_my_agent(&user_id);
        let external = self.org_of(&user_id);
        let button = if removed {
            div()
                .id("profile-removed")
                .text_color(rgb(INK_SOFT))
                .child(format!("No longer in {}.", self.workspace_name))
        } else if let Some(org) = &external {
            div()
                .id("profile-external")
                .text_size(px(13.))
                .text_color(rgb(INK_SOFT))
                .text_center()
                .child(format!(
                    "In {org}’s own workspace, met in a channel shared with it. There’s no \
                     direct message with {name}."
                ))
        } else if agent.is_some() && !self.ai.agents {
            div()
                .id("profile-agents-off")
                .text_size(px(13.))
                .text_color(rgb(INK_SOFT))
                .child("Agents are off in this workspace.")
        } else if let Some(agent) = &agent
            && !mine
        {
            div()
                .id("profile-agent-owner")
                .text_size(px(13.))
                .text_color(rgb(INK_SOFT))
                .child(format!(
                    "Only {} can message {name} for now.",
                    self.name(&agent.owner_id)
                ))
        } else if mine {
            let (to_message, to_edit) = (user_id.clone(), user_id.clone());
            div()
                .id("profile-agent-actions")
                .max_w_full()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(
                    primary_button("profile-message", format!("Message {name}"))
                        .min_w_0()
                        .on_click(cx.listener(move |chat, _, window, cx| {
                            chat.close_profile(window, cx);
                            chat.open_agent(to_message.clone(), window, cx);
                        })),
                )
                .child(
                    link_button("profile-edit-agent", "Edit")
                        .flex_none()
                        .on_click(cx.listener(move |chat, _, window, cx| {
                            chat.edit_agent(to_edit.clone(), window, cx)
                        })),
                )
        } else if you {
            primary_button("profile-edit", "Edit profile").on_click(cx.listener(
                |chat, _, window, cx| {
                    chat.close_profile(window, cx);
                    chat.show(Pane::Profile, window, cx);
                },
            ))
        } else {
            let other = user_id.clone();
            primary_button("profile-message", format!("Message {name}"))
                .max_w_full()
                .on_click(cx.listener(move |chat, _, window, cx| {
                    chat.close_profile(window, cx);
                    chat.open_direct(vec![other.clone()], window, cx);
                }))
        };
        let card = div()
            .id("profile-card")
            .w(px(340.))
            .px(px(24.))
            .pt(px(28.))
            .pb(px(20.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .rounded(px(14.))
            .bg(rgb(PAPER))
            .shadow_lg()
            // A press on the card isn't one outside it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.avatar(&user_id, 120.))
            .child(
                // As wide as the card, and no wider: a long name, model
                // or status wraps inside it.
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        // A badge too wide to sit beside the name goes
                        // under it.
                        div()
                            .max_w_full()
                            .flex()
                            .flex_wrap()
                            .justify_center()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                heading_text(20.)
                                    .min_w_0()
                                    .text_center()
                                    .child(name.clone()),
                            )
                            .children(self.badge_of(&user_id).map(|what| member_badge(what, 12.)))
                            .children(self.org_of(&user_id).map(|org| org_badge(org, 12.)))
                            .when(
                                !role.is_member() && !removed && self.badge_of(&user_id).is_none(),
                                |line| line.child(role_badge(role)),
                            )
                            .when_some(guest.filter(|_| !removed), |line, access| {
                                line.child(guest_badge(&access))
                            }),
                    )
                    .when(self.org_of(&user_id).is_none(), |card| {
                        card.child(
                            // Wrapped, the dot stays by the first line, as a
                            // bullet.
                            div()
                                .max_w_full()
                                .flex()
                                .items_start()
                                .gap(px(6.))
                                .text_size(px(12.))
                                .text_color(rgb(INK_SOFT))
                                .child(
                                    div()
                                        .flex_none()
                                        .mt(px(4.5))
                                        .size(px(8.))
                                        .rounded_full()
                                        .map(|dot| {
                                            if online {
                                                dot.bg(rgb(ONLINE))
                                            } else {
                                                dot.border_1().border_color(rgb(FIELD))
                                            }
                                        }),
                                )
                                .child(div().min_w_0().child(match (&agent, online, you) {
                                    (Some(agent), true, _) if agents::runs_here(&user_id, cx) => {
                                        format!("{} · running on this computer", agent_kind(agent))
                                    }
                                    (Some(agent), true, _) => format!(
                                        "{} · running on {}’s computer",
                                        agent_kind(agent),
                                        self.name(&agent.owner_id)
                                    ),
                                    (Some(agent), false, _) => {
                                        format!("{} · not running", agent_kind(agent))
                                    }
                                    (None, true, true) => "Online · you".to_string(),
                                    (None, true, false) => "Online now".to_string(),
                                    (None, false, true) => "Offline · you".to_string(),
                                    (None, false, false) => "Offline".to_string(),
                                })),
                        )
                    })
                    .children(self.status_of(&user_id).map(|status| {
                        div()
                            .max_w_full()
                            .pt(px(4.))
                            .text_center()
                            .child(status_line(status))
                    })),
            )
            .child(match &agent {
                Some(agent) => div()
                    .w_full()
                    .text_center()
                    .text_size(px(13.))
                    .text_color(rgb(INK_SOFT))
                    .child(if mine {
                        "An AI assistant of yours. It works while yaklet is open on the \
                             computer that runs it."
                            .to_string()
                    } else {
                        format!(
                            "An AI assistant of {}’s. It works while yaklet is open on \
                                 their computer.",
                            self.name(&agent.owner_id)
                        )
                    }),
                None if bio.is_empty() => {
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(INK_SOFT))
                        .child(if you {
                            "You haven’t written anything about yourself yet."
                        } else {
                            "Nothing written here yet."
                        })
                }
                None => div().w_full().text_center().child(bio),
            })
            .child(div().max_w_full().pt(px(4.)).child(button))
            .children(self.remove_agent_control(&user_id, &name, removed, cx));
        Some(
            div()
                .id("profile-backdrop")
                .absolute()
                .top(px(TITLE_BAR_HEIGHT))
                .left_0()
                .right_0()
                .bottom_0()
                // Nothing behind it can be clicked or scrolled while it's open.
                .occlude()
                .track_focus(&self.profile_focus)
                .on_key_down(cx.listener(|chat, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        chat.close_profile(window, cx);
                        cx.stop_propagation();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|chat, _, window, cx| chat.close_profile(window, cx)),
                )
                .bg(rgba(0x0b122066))
                .flex()
                .items_center()
                .justify_center()
                .child(card)
                .into_any_element(),
        )
    }

    /// On an agent's card: removing it, for its owner and for owners and
    /// admins, once confirmed.
    fn remove_agent_control(
        &self,
        user_id: &str,
        name: &str,
        removed: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mine = self.is_my_agent(user_id);
        if removed || !self.is_agent(user_id) || !(mine || self.role.manages_people()) {
            return None;
        }
        let agent_id = user_id.to_string();
        if self.removing_agent.as_deref() != Some(user_id) {
            return Some(
                link_button("remove-agent", "Remove agent")
                    .text_color(rgb(CORAL))
                    .on_click(cx.listener(move |chat, _, _, cx| {
                        chat.removing_agent = Some(agent_id.clone());
                        chat.problem = None;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        Some(
            div()
                .w_full()
                .px(px(12.))
                .py(px(10.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .rounded(px(8.))
                .bg(rgb(CORAL_WASH))
                .child(format!(
                    "Remove {name}? It stops working for good. What it’s said stays."
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            div()
                                .id("confirm-remove-agent")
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
                                    chat.remove_agent(agent_id.clone(), window, cx)
                                }))
                                .child(if self.busy {
                                    "One sec…".to_string()
                                } else {
                                    format!("Remove {name}")
                                }),
                        )
                        .child(
                            link_button("cancel-remove-agent", "Cancel").on_click(cx.listener(
                                |chat, _, _, cx| {
                                    chat.removing_agent = None;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .children(self.problem_note())
                .into_any_element(),
        )
    }

    /// Setting your status: an emoji and a few words, a preset to start
    /// from, and when it clears itself. Saved with the rest of the profile.
    fn render_status_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let workspace = self.workspace_name.clone();
        // The time the status was set to end, while that's still chosen.
        let set_until = match self.status_clear {
            ClearAfter::AsSet(until) => Some(until),
            _ => None,
        };
        let anything =
            !self.status_emoji.is_empty() || !self.status_input.read(cx).text().trim().is_empty();
        let emoji_button = div()
            .id("status-emoji")
            .relative()
            .size(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(FIELD))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(BLUE_TINT)))
            .tooltip(|_, cx| Tip::view("Choose an emoji".into(), cx))
            .child(if self.status_emoji.is_empty() {
                icon("smile", 18.)
                    .text_color(rgb(INK_SOFT))
                    .into_any_element()
            } else {
                div()
                    .text_size(px(18.))
                    .child(self.status_emoji.clone())
                    .into_any_element()
            })
            .child(remember_bounds(
                &self.anchors,
                "status-emoji".into(),
                self.frame,
            ))
            .on_click(cx.listener(|chat, _, window, cx| {
                chat.toggle_picker(PickerTarget::Status, "status-emoji", window, cx)
            }));
        let presets =
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .children(STATUS_PRESETS.iter().enumerate().map(|(ix, &preset)| {
                    let (emoji, text, _) = preset;
                    div()
                        .id(ElementId::NamedInteger("status-preset".into(), ix as u64))
                        .px(px(10.))
                        .py(px(3.))
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(LINE))
                        .text_size(px(13.))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(BLUE_TINT)))
                        .child(format!("{emoji} {text}"))
                        .on_click(cx.listener(move |chat, _, window, cx| {
                            chat.use_preset(preset, window, cx)
                        }))
                }));
        let mut choices = Vec::new();
        if let Some(until) = set_until {
            choices.push(ClearAfter::AsSet(until));
        }
        choices.extend([
            ClearAfter::Never,
            ClearAfter::Hour,
            ClearAfter::FourHours,
            ClearAfter::Today,
            ClearAfter::Week,
        ]);
        let clear = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .children(choices.into_iter().map(|choice| {
                let chosen = self.status_clear == choice;
                let text = match (choice, set_until.and_then(until_note)) {
                    (ClearAfter::AsSet(_), Some(note)) => capitalized(&note),
                    _ => choice.label().to_string(),
                };
                div()
                    .id(SharedString::from(format!(
                        "status-clear-{}",
                        choice.label()
                    )))
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(px(6.))
                    .text_size(px(12.))
                    .cursor_pointer()
                    .map(|pill| {
                        if chosen {
                            pill.bg(rgb(BLUE_WASH))
                                .text_color(rgb(BLUE_DEEP))
                                .font_weight(FontWeight::SEMIBOLD)
                        } else {
                            pill.text_color(rgb(INK_SOFT))
                                .hover(|style| style.bg(rgb(BLUE_TINT)))
                        }
                    })
                    .child(text)
                    .on_click(cx.listener(move |chat, _, _, cx| {
                        chat.status_clear = choice;
                        cx.notify();
                    }))
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(label("Status"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(emoji_button)
                    .child(div().flex_1().min_w_0().child(field(&self.status_input))),
            )
            .child(presets)
            .child(
                div()
                    .pt(px(2.))
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child("Clear after"),
            )
            .child(clear)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child(format!("Shown beside your name in {workspace}.")),
                    )
                    .when(anything, |line| {
                        line.child(link_button("status-clear", "Clear status").on_click(
                            cx.listener(|chat, _, window, cx| chat.clear_status_form(window, cx)),
                        ))
                    }),
            )
    }

    /// Your profile, to change: your picture, name and bio.
    fn render_profile(&self, cx: &mut Context<Self>) -> AnyElement {
        let me = self.me.clone().unwrap_or_default();
        let has_picture = self
            .profiles
            .get(&me)
            .is_some_and(|profile| profile.picture.is_some());
        let typed = self.bio_input.read(cx).text().trim().chars().count();
        let workspace = self.workspace_name.clone();

        let picture = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .pb(px(8.))
            .child(self.avatar(&me, 88.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(if self.picture_busy {
                        div()
                            .text_color(rgb(INK_SOFT))
                            .child("Sending your picture…")
                            .into_any_element()
                    } else {
                        link_button("picture-choose", "Choose a picture…")
                            .on_click(cx.listener(|chat, _, window, cx| {
                                chat.choose_picture(None, window, cx)
                            }))
                            .into_any_element()
                    })
                    .when(has_picture && !self.picture_busy, |links| {
                        links.child(link_button("picture-remove", "Remove picture").on_click(
                            cx.listener(|chat, _, window, cx| {
                                chat.remove_picture(None, window, cx)
                            }),
                        ))
                    })
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child("A photo or a logo: its middle square is used."),
                    ),
            );

        self.pane("Your profile", cx)
            .child(
                div()
                    .w_full()
                    .max_w(px(400.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(picture)
                    .child(label("Name"))
                    .child(field(&self.name_input))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child("Your name in every workspace you’re in."),
                    )
                    .child(div().h(px(4.)))
                    .child(label("About you"))
                    .child(field(&self.bio_input))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(if typed > MAX_BIO_CHARS {
                                CORAL
                            } else {
                                INK_SOFT
                            }))
                            .child(format!(
                                "Shown to everyone in {workspace}. {typed} of {MAX_BIO_CHARS} characters."
                            )),
                    )
                    .child(div().h(px(4.)))
                    .child(self.render_status_form(cx))
                    .child(div().h(px(4.)))
                    // Only where the server sends email.
                    .when_some(self.email_missed.filter(|_| self.sends_email()), |form, on| {
                        form.child(
                            div()
                                .id("email-missed")
                                .flex()
                                .gap(px(10.))
                                .py(px(4.))
                                .cursor_pointer()
                                .on_click(cx.listener(move |chat, _, window, cx| {
                                    chat.set_email_missed(!on, window, cx)
                                }))
                                .child(
                                    div()
                                        .mt(px(2.))
                                        .size(px(16.))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(rgb(if on { BLUE } else { FIELD }))
                                        .when(on, |box_| {
                                            box_.bg(rgb(BLUE))
                                                .child(icon("check", 12.).text_color(rgb(PAPER)))
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child("Email me about what I miss")
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(rgb(INK_SOFT))
                                                .child(
                                                    "Direct messages and mentions by name still \
                                                     unread 10 minutes later, while yaklet isn’t \
                                                     open here. At most one email an hour.",
                                                ),
                                        ),
                                ),
                        )
                    })
                    .child(div().h(px(4.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(
                                primary_button(
                                    "profile-save",
                                    if self.busy { "One sec…" } else { "Save" },
                                )
                                .on_click(cx.listener(
                                    |chat, _, window, cx| chat.save_profile(window, cx),
                                )),
                            )
                            .child(self.cancel_button(cx)),
                    ),
            )
            .children(self.problem_note())
            .child(div().h(px(12.)))
            .child(self.own_link(cx))
            .into_any_element()
    }

    fn render_add_people(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(channel) = self.selected_channel() else {
            return div().into_any_element();
        };
        let members: Vec<String> = channel.member_ids.clone();
        let mut names: Vec<String> = members.iter().map(|id| self.name(id)).collect();
        names.sort_by_key(|name| name.to_lowercase());
        // Every member is in a public channel already: only guests are
        // added to one.
        let public = channel.kind == ChannelKind::Public;
        // Agents only by their owners.
        let addable: Vec<(String, String)> = self
            .others()
            .into_iter()
            .filter(|(id, _)| !members.contains(id))
            .filter(|(id, _)| !self.is_agent(id) || self.is_my_agent(id))
            .filter(|(id, _)| !public || self.is_guest(id))
            // Only owners and admins add guests.
            .filter(|(id, _)| self.role.manages_people() || !self.is_guest(id))
            .collect();

        let (title, intro, nobody) = if public {
            (
                format!("Add guests to #{}", channel.name),
                if names.is_empty() {
                    "Every member is in this channel. No guests yet.".to_string()
                } else {
                    format!(
                        "Every member is in this channel, and these guests: {}.",
                        names.join(", ")
                    )
                },
                "Every guest is already here.",
            )
        } else {
            (
                format!("Add people to #{}", channel.name),
                format!("In this channel: {}.", names.join(", ")),
                "Everyone in the workspace is already here.",
            )
        };
        let pane = self
            .pane(title, cx)
            .child(div().text_color(rgb(INK_SOFT)).child(intro));
        let pane = if addable.is_empty() {
            pane.child(div().child(nobody))
        } else {
            pane.child(div().w_full().max_w(px(400.)).flex().flex_col().children(
                addable.into_iter().map(|(user_id, name)| {
                    self.person_row("add", user_id.clone(), name, cx, move |chat, window, cx| {
                        chat.add_to_channel(user_id.clone(), window, cx)
                    })
                }),
            ))
        };
        pane.child(
            div()
                .pt(px(6.))
                .child(link_button("done", "Done").on_click(
                    cx.listener(|chat, _, window, cx| chat.back_to_messages(window, cx)),
                )),
        )
        .children(self.problem_note())
        .into_any_element()
    }

    fn person_row(
        &self,
        purpose: &'static str,
        user_id: String,
        name: String,
        cx: &mut Context<Self>,
        on_pick: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        div()
            .id(ElementId::Name(format!("{purpose}-{user_id}").into()))
            .h(px(34.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(BLUE_TINT)))
            .active(|style| style.bg(rgb(BLUE_WASH)))
            .on_click(cx.listener(move |chat, _, window, cx| on_pick(chat, window, cx)))
            .child(self.avatar_online(&user_id, 28., PAPER))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
    }

    fn cancel_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        link_button("cancel", "Cancel")
            .on_click(cx.listener(|chat, _, window, cx| chat.back_to_messages(window, cx)))
    }

    /// Puts away a question a pane is asking (archive this channel? remove
    /// them? which integration to add?), if one is: whether one was.
    fn close_question(&mut self) -> bool {
        let asking = self.archiving
            || self.removing.is_some()
            || self.handing_over.is_some()
            || self.removing_agent.is_some()
            || self.integrations_picking
            || self.integration_removing
            || self.app_removing.is_some()
            || self.webhook_picking.is_some()
            || self.vault_removing.is_some();
        self.archiving = false;
        self.removing = None;
        self.handing_over = None;
        self.removing_agent = None;
        self.integrations_picking = false;
        self.integration_removing = false;
        self.app_removing = None;
        self.webhook_picking = None;
        self.vault_removing = None;
        asking
    }

    fn back_to_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Pane::Messages, window, cx);
        if let Some(id) = self.selected.clone() {
            self.go_to(id, window, cx);
        }
    }

    /// One image full size over the channel, with who sent it and what can
    /// be done with it.
    fn render_preview(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let preview = self.preview.as_ref()?;
        let image = preview.images.get(preview.index)?;
        let count = preview.images.len();

        let shown = preview
            .full
            .as_ref()
            .filter(|(id, _)| id == &image.id)
            .map(|(_, decoded)| decoded.clone())
            .or_else(|| match self.images.get(&image.id) {
                Some(Loaded::Ready(decoded)) => Some(decoded.clone()),
                _ => None,
            });
        // As big as fits, leaving room for the arrows, but no bigger than the
        // image. Sized here rather than by the image itself so the
        // stand-in and the full-size version take the same space.
        let viewport = window.viewport_size();
        let (width, height) = fitted(
            image.width,
            image.height,
            f32::from(viewport.width) - 2. * 72.,
            f32::from(viewport.height) - TITLE_BAR_HEIGHT - 52. - 40.,
        );
        let picture = match shown {
            Some(decoded) => sized(img(ImageSource::Render(decoded)), width, height)
                .id(ElementId::Name(format!("preview-{}", image.id).into()))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .w(px(width))
                .h(px(height))
                .rounded(px(4.))
                .bg(rgba(0xffffff14))
                .into_any_element(),
        };

        let sent = local(preview.sent_at_ms);
        let author = self
            .people
            .get(&preview.author_id)
            .cloned()
            .unwrap_or_else(|| preview.author.clone());
        let header = div()
            .h(px(52.))
            .flex_none()
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(self.avatar(&preview.author_id, 28.))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(author))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(ON_DARK_SOFT))
                                    .child(format!(
                                        "{} at {}",
                                        day_label(&sent),
                                        sent.strftime("%-I:%M %p")
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(ON_DARK_SOFT))
                            .truncate()
                            .child(format!("{} · {}", image.name, human_size(image.size))),
                    ),
            )
            .child(div().flex_1())
            .when_some(preview.note, |header, note| {
                header.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(ON_DARK_SOFT))
                        .child(note),
                )
            })
            .when(count > 1, |header| {
                header.child(
                    div()
                        .px(px(6.))
                        .text_size(px(12.))
                        .font_features(tabular_digits())
                        .text_color(rgb(ON_DARK_SOFT))
                        .child(format!("{} of {count}", preview.index + 1)),
                )
            })
            .child(
                dark_button("preview-copy", "Copy")
                    .on_click(cx.listener(|chat, _, _, cx| chat.copy_image(cx))),
            )
            .child(
                dark_button("preview-save", "Save")
                    .on_click(cx.listener(|chat, _, _, cx| chat.save_image(cx))),
            )
            .child(
                dark_button("preview-open", "Open")
                    .on_click(cx.listener(|chat, _, _, cx| chat.open_image(cx))),
            )
            .child(
                div()
                    .id("preview-close")
                    .size(px(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgba(0xffffff1f)))
                    .active(|style| style.bg(rgba(0xffffff2e)))
                    .on_click(cx.listener(|chat, _, window, cx| chat.close_preview(window, cx)))
                    .child(icon("close", 16.).text_color(gpui::rgb(PAPER))),
            );

        let arrow = |id: &'static str, icon_name: &'static str, step: isize| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(72.))
                .flex()
                .items_center()
                .justify_center()
                .map(|side| {
                    if step < 0 {
                        side.left_0()
                    } else {
                        side.right_0()
                    }
                })
                .child(
                    div()
                        .id(id)
                        .size(px(40.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(rgba(0xffffff1a))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgba(0xffffff33)))
                        .active(|style| style.bg(rgba(0xffffff47)))
                        .on_click(cx.listener(move |chat, _, window, cx| {
                            chat.step_preview(step, window, cx)
                        }))
                        .child(icon(icon_name, 20.).text_color(gpui::rgb(PAPER))),
                )
        };

        let overlay = div()
            .id("preview")
            .absolute()
            .top(px(TITLE_BAR_HEIGHT))
            .left_0()
            .right_0()
            .bottom_0()
            // Nothing behind it can be clicked or scrolled while it is open.
            .occlude()
            .track_focus(&self.preview_focus)
            .on_key_down(cx.listener(Self::preview_key))
            .bg(rgba(0x0b1220f2))
            .text_color(gpui::rgb(PAPER))
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .pb(px(40.))
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(picture)
                    .when(preview.index > 0, |stage| {
                        stage.child(arrow("preview-previous", "chevron-left", -1))
                    })
                    .when(preview.index + 1 < count, |stage| {
                        stage.child(arrow("preview-next", "chevron-right", 1))
                    }),
            );
        Some(
            overlay
                .with_animation(
                    "preview-in",
                    Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
                    |overlay, shown| overlay.opacity(shown),
                )
                .into_any_element(),
        )
    }
}

/// An image's bytes: kept from before, or fetched now and kept.
/// An image decoded to at most `max` pixels across, from the disk cache or
/// the server. Only bytes that decode are cached, and a cached copy that
/// doesn't is forgotten, so it's fetched again next time.
fn fetch_decoded(
    api: &Api,
    workspace: &str,
    image: &ImageInfo,
    max: u32,
) -> Result<Arc<RenderImage>, String> {
    let generation = images::cache_generation();
    if let Some(bytes) = images::cached(&image.id) {
        match images::decode(&bytes, &image.content_type, max) {
            Ok(decoded) => return Ok(decoded),
            Err(_) => images::forget(&image.id),
        }
    }
    let bytes = api.download_image(workspace, &image.id)?;
    let decoded = images::decode(&bytes, &image.content_type, max)?;
    images::keep(&image.id, &bytes, generation);
    Ok(decoded)
}

/// Someone's picture decoded `max` pixels across: from the disk if it's
/// there and decodes, or else fetched, and kept once it decodes. Ids are
/// never reused, so what's kept never goes stale.
fn fetch_picture(
    api: &Api,
    workspace: &str,
    picture: &ImageInfo,
    max: u32,
) -> Result<Arc<RenderImage>, String> {
    let generation = images::cache_generation();
    if let Some(bytes) = images::cached(&picture.id) {
        match images::decode_picture(&bytes, max) {
            Ok(decoded) => return Ok(decoded),
            Err(_) => images::forget(&picture.id),
        }
    }
    let bytes = api.download_picture(workspace, &picture.id)?;
    let decoded = images::decode_picture(&bytes, max)?;
    images::keep(&picture.id, &bytes, generation);
    Ok(decoded)
}

/// The size to show an image at, in points: within `max_width` ×
/// `max_height`, never bigger than it is, and never too small to click.
fn fitted(width: u32, height: u32, max_width: f32, max_height: f32) -> (f32, f32) {
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let scale = (max_width / width).min(max_height / height).min(1.);
    ((width * scale).max(32.), (height * scale).max(32.))
}

/// A marker no web page can know: made up for each answer, from the
/// system's randomness.
fn web_marker() -> String {
    let mut random = [0u8; 8];
    if getrandom::fill(&mut random).is_err() {
        random = (Timestamp::now().as_nanosecond() as i64).to_le_bytes();
    }
    let hex: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("web-{hex}")
}

/// A picture made exactly `width` × `height`. Its size alone isn't enough:
/// gpui gives a picture its own shape, and in a box that isn't a flex row
/// or column taffy then stretches it taller than it's told (in taffy
/// 0.15's `compute/leaf.rs`, the height becomes at least the width over
/// the shape, after any minimum and maximum), so a picture taller than its
/// box ran out of it, over the next message. Given the box's shape as
/// well, it stays in, as gpui's own test
/// `explicit_aspect_ratio_is_not_overridden_by_intrinsic_ratio` has it.
fn sized(picture: Img, width: f32, height: f32) -> Img {
    picture
        .w(px(width))
        .h(px(height))
        .aspect_ratio(width / height)
}

/// A faint edge over an image, so a white screenshot doesn't melt into the
/// white page.
fn hairline() -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded(px(8.))
        .border_1()
        .border_color(rgba(0x172b4d1f))
}

/// A text button on the dark image preview.
fn dark_button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(30.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(rgba(0xffffff1f)))
        .active(|style| style.bg(rgba(0xffffff2e)))
        .child(label)
}

impl Render for Chat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Messages note where they're drawn as this frame is painted.
        self.painted.borrow_mut().clear();
        self.thread_painted.borrow_mut().clear();
        self.frame += 1;
        self.side_by_side = window.viewport_size().width >= px(SIDE_BY_SIDE_FROM);
        // A channel with no sites left (or gone) shows its messages: one
        // made later doesn't bring the list back over them.
        if self.sites_shown.as_ref().is_some_and(|id| {
            self.channel(id)
                .is_none_or(|channel| channel.pages.is_empty())
        }) {
            self.sites_shown = None;
        }
        self.let_go_of_images(window);
        // An agent setting's dropdown whose button wasn't drawn last frame
        // closes: its page left, or its agent's gone.
        let lost = self.dropdown.as_ref().is_some_and(|open| {
            self.anchors
                .borrow()
                .drawn
                .get(&open.key)
                .is_none_or(|(drawn_in, _)| *drawn_in + 1 < self.frame)
        });
        if lost {
            self.close_dropdown(window, cx);
        }
        {
            // Forget buttons not drawn last frame, but the open picker's or
            // dropdown's: scrolled away, it stays where it was last seen.
            let mut anchors = self.anchors.borrow_mut();
            if self.picker.is_none() && self.dropdown.is_none() {
                anchors.followed = None;
            }
            let frame = self.frame;
            let Anchors { drawn, followed } = &mut *anchors;
            drawn.retain(|key, (drawn_in, _)| {
                *drawn_in + 1 >= frame || followed.as_ref().is_some_and(|(open, _)| open == key)
            });
        }
        let preview = self.render_preview(window, cx);
        let file_view = self.render_file_view(window, cx);
        let profile_card = self.render_profile_card(cx);
        // Only worth saying when something's wrong.
        let status = match (self.connected, self.me.is_some()) {
            (true, _) => None,
            (false, false) => Some("Connecting…"),
            (false, true) => Some("Reconnecting…"),
        };

        let shown = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            // Copy with nothing selected in the box copies what's selected
            // in the messages, and Select All with nothing typed selects
            // them all. A press anywhere but on a message lets go of it.
            .on_action(cx.listener(Self::copy_text))
            .on_action(cx.listener(Self::select_all_messages))
            .on_action(cx.listener(Self::suggestion_up))
            .on_action(cx.listener(Self::suggestion_down))
            .on_action(cx.listener(Self::suggestion_accept))
            .on_action(cx.listener(Self::suggestion_dismiss))
            .on_action(cx.listener(Self::focus_search))
            // Escape closes a sidebar row's menu, wherever the focus is.
            .capture_key_down(cx.listener(|chat, event: &KeyDownEvent, window, cx| {
                // And an agent's settings dropdown.
                if event.keystroke.key == "escape" && chat.dropdown.is_some() {
                    chat.close_dropdown(window, cx);
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.key == "escape" && chat.sidebar_menu.is_some() {
                    chat.sidebar_menu = None;
                    window.focus(&chat.typing_focus(cx), cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            // Escape stops talking, however it started, wherever the focus is.
            .on_key_down(cx.listener(|chat, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "escape" {
                    return;
                }
                if chat.listening.is_some() {
                    chat.cancel_listening(cx);
                    cx.stop_propagation();
                    return;
                }
                // What's open in a pane closes first: the pause menu, or a
                // question (archive this? remove them?) waiting for an
                // answer.
                if chat.pause_menu {
                    chat.pause_menu = false;
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if chat.pane != Pane::Messages && chat.close_question() {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                // A token or secret shown only once, to copy, isn't thrown
                // away by a key.
                if chat.app_shown.is_some() {
                    return;
                }
                // Otherwise it leaves a pane, as its back button does: an
                // integration (or the vault, or sites) for the list of them,
                // anything else for the conversation, if one's open.
                match chat.pane {
                    // The list of a channel's sites, for its messages, while
                    // it's in sight (not with a thread in its place).
                    Pane::Messages
                        if chat.sites_list_shown()
                            && (chat.side_by_side || chat.thread.is_none()) =>
                    {
                        chat.show_messages(window, cx);
                        cx.stop_propagation();
                    }
                    Pane::Messages | Pane::Search => {}
                    Pane::Integrations if chat.integration_open.is_some() => {
                        chat.open_integration(None, window, cx);
                        cx.stop_propagation();
                    }
                    Pane::Vault | Pane::Sites => {
                        chat.show(Pane::Integrations, window, cx);
                        cx.stop_propagation();
                    }
                    _ if chat.selected.is_some() => {
                        chat.back_to_messages(window, cx);
                        cx.stop_propagation();
                    }
                    _ => {}
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|chat, _, _, cx| {
                    if chat.text_selection.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .bg(rgb(PAPER))
            .text_color(rgb(INK))
            .text_size(px(14.))
            .line_height(relative(LEADING))
            .child(
                title_bar(&self.moving)
                    .gap_4()
                    // The search box between the workspace's name and the
                    // links, about in the middle.
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(14.))
                            .child(self.workspace_name.clone()),
                    )
                    .when(self.pane == Pane::Workspace, |bar| {
                        bar.child(
                            div()
                                .id("return-to-chat")
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(|chat, _, window, cx| {
                                    chat.show(Pane::Messages, window, cx)
                                }))
                                .child("‹ Back to chat"),
                        )
                    })
                    .when(
                        self.server_searches && self.pane != Pane::Workspace,
                        |bar| bar.child(self.render_search_box(window, cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .justify_end()
                            .items_center()
                            .gap_4()
                            .text_size(px(12.))
                            .child(appearance::picker())
                            .when(devtools::ENABLED, |bar| {
                                bar.child(
                                    div()
                                        .id("network")
                                        // A press here is a click, not the
                                        // start of dragging the window.
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .cursor_pointer()
                                        .hover(|style| style.text_color(rgb(ON_BAR_SOFT)))
                                        .on_click(|_, window, cx| {
                                            window.dispatch_action(Box::new(ToggleNetwork), cx)
                                        })
                                        .child("Network"),
                                )
                            })
                            .when_some(self.dev_inbox.clone(), |bar, inbox| {
                                bar.child(
                                    div()
                                        .id("mail")
                                        // A press here is a click, not the
                                        // start of dragging the window.
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .cursor_pointer()
                                        .hover(|style| style.text_color(rgb(ON_BAR_SOFT)))
                                        .on_click(move |_, _, cx| cx.open_url(&inbox))
                                        .child("Mail"),
                                )
                            })
                            .children(status.map(|status| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .text_color(rgb(ON_BAR_SOFT))
                                    .child(div().size_2().rounded_full().bg(rgba(0xffffff66)))
                                    .child(status)
                            }))
                            .child(
                                div()
                                    .id("sign-out")
                                    // A press here is a click, not the start of
                                    // dragging the window.
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .cursor_pointer()
                                    .hover(|style| style.text_color(rgb(ON_BAR_SOFT)))
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SignOut)))
                                    .child("Sign out"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .when(self.pane != Pane::Workspace, |d| {
                        d.child(self.render_sidebar(cx))
                    })
                    .child(self.render_main(cx)),
            )
            // Beside the button that opened it: above the message box's,
            // below a message's, whichever way it fits.
            .children(self.picker.as_ref().map(|open| {
                let (anchor, corner, gap) = match open.target {
                    PickerTarget::Composer | PickerTarget::Reply => {
                        (Anchor::BottomRight, Anchor::TopRight, px(-6.))
                    }
                    PickerTarget::Reaction(..) => (Anchor::TopRight, Anchor::BottomRight, px(6.)),
                    PickerTarget::Status => (Anchor::TopLeft, Anchor::BottomLeft, px(6.)),
                };
                deferred(
                    anchored()
                        .anchor(anchor)
                        .attach(open.opener.get(), corner)
                        .offset(point(px(0.), gap))
                        .child(open.view.clone()),
                )
                .with_priority(1)
            }))
            .children(self.render_dropdown(window.viewport_size(), cx))
            .children(preview)
            .children(file_view)
            .children(profile_card);
        // Built with everything else: a page not shown now lets go of its
        // view, which would otherwise stay over the window; and the window's
        // focus moving takes the keyboard back from a page.
        self.let_go_of_page_view();
        self.page_keyboard_follows(window, cx);
        shown
    }
}

pub fn input_colors() -> TextInputColors {
    TextInputColors {
        placeholder: rgb(INK_SOFT).into(),
        cursor: rgb(BLUE).into(),
        selection: rgba(SELECTION).into(),
    }
}

/// The email addresses in what was typed: split at commas, semicolons and
/// spaces, each once, in order.
fn addresses_in(typed: &str) -> Vec<String> {
    let mut addresses: Vec<String> = Vec::new();
    for address in typed.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let address = address.trim().to_lowercase();
        if !address.is_empty() && !addresses.contains(&address) {
            addresses.push(address);
        }
    }
    addresses
}

/// `text` without `block` where it stands as whole lines: at the start or
/// after a line break, and at the end or before one, with the line break
/// that separated it. `None` if it isn't there, or `block` is empty.
fn without_lines(text: &str, block: &str) -> Option<String> {
    let first = block.chars().next()?;
    let mut from = 0;
    while let Some(found) = text[from..].find(block) {
        let start = from + found;
        let end = start + block.len();
        let starts_line = start == 0 || text[..start].ends_with('\n');
        let ends_line = end == text.len() || text[end..].starts_with('\n');
        if starts_line && ends_line {
            let (cut_start, cut_end) = if end < text.len() {
                (start, end + 1)
            } else if start > 0 {
                (start - 1, end)
            } else {
                (start, end)
            };
            return Some(format!("{}{}", &text[..cut_start], &text[cut_end..]));
        }
        from = start + first.len_utf8();
    }
    None
}

/// An image or file added to the box, read and ready to upload.
enum Prepared {
    Image {
        upload: images::Upload,
        thumbnail: Option<Arc<RenderImage>>,
    },
    File(files::Checked),
}

/// Reads what was added: a picture is converted and shrunk as needed, and
/// anything else, or a picture too big or odd to show, goes as it is.
fn prepare(source: Source) -> Result<Prepared, String> {
    let image = |upload: images::Upload| {
        let thumbnail = images::decode(&upload.bytes, upload.content_type, TRAY_IMAGE_PIXELS).ok();
        Prepared::Image { upload, thumbnail }
    };
    match source {
        Source::Pasted(pasted) => images::from_clipboard(&pasted).map(image),
        Source::Path(path) => match files::is_image(&path).then(|| images::from_path(&path)) {
            Some(Ok(upload)) => Ok(image(upload)),
            _ => files::check(&path).map(Prepared::File),
        },
    }
}

/// What a notification says of a message: its text, shortened, or what it
/// shared.
fn notice_text(message: &Message) -> String {
    let shown = format(&message.body).text;
    let body = shown.trim();
    if body.is_empty() {
        let images = match message.images.len() {
            1 => "an image".to_string(),
            count => format!("{count} images"),
        };
        return match (message.images.len(), message.files.as_slice()) {
            (0, [file]) => format!("Shared {}", file.name),
            (0, files) => format!("Shared {} files", files.len()),
            (_, []) => format!("Shared {images}"),
            (_, [_]) => format!("Shared {images} and a file"),
            (_, files) => format!("Shared {images} and {} files", files.len()),
        };
    }
    let mut text: String = body.chars().take(NOTICE_CHARS).collect();
    if body.chars().count() > NOTICE_CHARS {
        text.push('…');
    }
    text
}

/// A file's badge: its extension, such as "PDF", in a color for its kind.
/// What's asked of an agent in a message: its text, and what's attached,
/// by name.
fn asked(message: &Message) -> String {
    let mut text = message.body.clone();
    let attached: Vec<&str> = message
        .images
        .iter()
        .map(|image| image.name.as_str())
        .chain(message.files.iter().map(|file| file.name.as_str()))
        .collect();
    if !attached.is_empty() {
        let files: Vec<String> = agent_tools::attached(std::slice::from_ref(message))
            .into_iter()
            .map(|file| format!("{} (file id {})", file.name, file.id))
            .collect();
        text.push_str(&format!(
            "\n\n(Attached: {}. get_file saves them in your folder.)",
            files.join(", ")
        ));
    }
    text
}

fn file_badge(name: &str) -> impl IntoElement {
    let (label, tint) = files::badge(name);
    let (strong, pale) = match tint {
        Tint::Red => (0xc03a32, 0xfbe4e2),
        Tint::Blue => (0x1f5fbf, 0xe4eefc),
        Tint::Green => (0x2e8540, 0xe1f3e5),
        Tint::Orange => (0xc75a1c, 0xfce9dd),
        Tint::Slate => (0x4a5872, 0xe8ecf2),
    };
    div()
        .size(px(36.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .bg(rgb(pale))
        .text_color(rgb(strong))
        .text_size(px(10.))
        .font_weight(FontWeight::BOLD)
        .child(label)
}

/// "a", "a and b", "a, b and c".
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Above and below a thread's replies.
const THREAD_PADDING: f32 = 8.;
/// How much room above the box the suggestions need, or they open under it:
/// eight of them, and the line saying how to choose.
const SUGGESTIONS_ROOM: f32 = 290.;

/// How tall a thread's replies are, padding and all, as last laid out at
/// the list's width. A short thread's are all measured, as the list
/// measures what's on screen and a little more; a long one's needn't be,
/// as then they only have to be taller than the panel. `None` until it's
/// drawn, or while the first or last isn't measured.
fn thread_height(list: &ListState) -> Option<Pixels> {
    let count = list.item_count();
    let viewport = list.viewport_bounds();
    if count == 0 || viewport.size.height <= px(0.) {
        return None;
    }
    // Taller than the list: by how much it can scroll.
    let more = list.max_offset_for_scrollbar().y;
    let replies = if more > px(0.) {
        viewport.size.height + more
    } else {
        let first = list.bounds_for_item(0)?;
        let last = list.bounds_for_item(count - 1)?;
        last.bottom() - first.top()
    };
    Some(replies + px(2. * THREAD_PADDING))
}

/// Milliseconds since the Unix epoch, as the server counts time.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

/// The menu for a sidebar row or label, right-clicked, where it was.
struct SidebarMenu {
    target: MenuFor,
    at: Point<Pixels>,
    /// While a label is named in it, what it was called.
    naming: Option<String>,
    /// Why the name typed can't be saved.
    problem: Option<String>,
}

/// What a sidebar menu is for.
#[derive(Clone, PartialEq)]
enum MenuFor {
    Channel(String),
    Label(String),
}

/// How long notifications are paused for, from the menu.
#[derive(Clone, Copy)]
enum PauseFor {
    Minutes(i64),
    /// Until nine in the morning.
    Morning,
    Resume,
}

/// A status in a line: "📅 In a meeting · until 3:00 PM".
fn status_line(status: &Status) -> String {
    let mut line = status.emoji.clone();
    if !status.text.is_empty() {
        line.push(' ');
        line.push_str(&status.text);
    }
    if let Some(note) = status.until_ms.and_then(until_note) {
        line.push_str(" · ");
        line.push_str(&note);
    }
    line
}

/// When a status clears itself, in words: "until 3:00 PM", "until
/// tomorrow 9:00 AM", and for one that lasts to the end of a day, "today"
/// or "until Sunday", not "until 12:00 AM".
fn until_note(until_ms: i64) -> Option<String> {
    // Ignore times further ahead than the server allows.
    if until_ms > now_ms() + 2 * MAX_STATUS_MS {
        return None;
    }
    let until = try_local(until_ms)?;
    let today = ZonedDateTime::now().date();
    if until.time() == jiff::civil::Time::MIN {
        let day = until.date().yesterday().ok()?;
        return Some(if day == today {
            "today".to_string()
        } else if day < today + 7.days() {
            format!("until {}", day.strftime("%A"))
        } else {
            format!("until {}", day.strftime("%b %-d"))
        });
    }
    let day = until.date();
    Some(if day == today {
        until.strftime("until %-I:%M %p").to_string()
    } else if Some(day) == today.tomorrow().ok() {
        until.strftime("until tomorrow %-I:%M %p").to_string()
    } else if day < today + 7.days() {
        until.strftime("until %a %-I:%M %p").to_string()
    } else {
        until.strftime("until %b %-d").to_string()
    })
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The end of `now`'s day: midnight, local time.
fn end_of_day(now: &ZonedDateTime) -> Option<i64> {
    local_hour(now, now.date().tomorrow().ok()?, 0)
}

/// The end of `now`'s week at midnight going into Monday, local time.
fn end_of_week(now: &ZonedDateTime) -> Option<i64> {
    let left = 7 - now.weekday().to_monday_zero_offset();
    local_hour(now, now.date().checked_add(left.days()).ok()?, 0)
}

/// Choose the first occurrence of a repeated hour. A skipped hour cannot
/// be selected, so the menu leaves it out.
fn local_hour(now: &ZonedDateTime, day: Date, hour: i8) -> Option<i64> {
    let time = now
        .time_zone()
        .to_ambiguous_timestamp(day.at(hour, 0, 0, 0));
    if matches!(time.offset(), AmbiguousOffset::Gap { .. }) {
        return None;
    }
    Some(time.earlier().ok()?.as_millisecond())
}

/// The next nine in the morning, here. Use today if it's still to come.
fn next_morning(now: &ZonedDateTime) -> Option<i64> {
    let day = if now.hour() < 9 {
        now.date()
    } else {
        now.date().tomorrow().ok()?
    };
    local_hour(now, day, 9)
}

/// What shows in place of a message box where nothing can be said, with
/// room after it for a button to do something about it.
fn instead_of_box(text: String) -> Div {
    div()
        .px(px(12.))
        .py(px(10.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(8.))
        .bg(rgb(SIDEBAR))
        .text_color(rgb(INK_SOFT))
        .child(div().flex_1().min_w_0().child(text))
}

/// One of several choices, with a round button that's filled when it's the
/// one chosen. The caller adds `on_click`.
fn radio_option(
    id: impl Into<ElementId>,
    chosen: bool,
    title: impl Into<SharedString>,
    text: String,
) -> Stateful<Div> {
    radio_row(id, chosen, title, text)
        .cursor_pointer()
        .hover(|style| style.bg(rgb(BLUE_TINT)))
}

/// A choice that can't be made now, faded, as [`radio_option`] draws one.
fn unavailable_option(id: &'static str, title: &'static str, text: String) -> Stateful<Div> {
    radio_row(id, false, title, text).opacity(0.55)
}

fn radio_row(
    id: impl Into<ElementId>,
    chosen: bool,
    title: impl Into<SharedString>,
    text: String,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(10.))
        .py(px(8.))
        .flex()
        .gap(px(10.))
        .rounded(px(8.))
        .bg(rgb(if chosen { BLUE_TINT } else { PAPER }))
        .child(
            div()
                .mt(px(2.))
                .size(px(16.))
                .flex_none()
                .rounded_full()
                .border_1()
                .border_color(rgb(if chosen { BLUE } else { FIELD }))
                .flex()
                .items_center()
                .justify_center()
                .when(chosen, |circle| {
                    circle.child(div().size(px(8.)).rounded_full().bg(rgb(BLUE)))
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title.into()))
                .when(!text.is_empty(), |lines| {
                    lines.child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(INK_SOFT))
                            .child(text),
                    )
                }),
        )
}

/// A model's name as everyone's told it: on one line, without control
/// characters, cut to fit [`yaklet_protocol::MAX_MODEL_CHARS`], as the
/// server keeps it.
fn shown_model(name: &str) -> String {
    let tidy = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if tidy.chars().count() <= yaklet_protocol::MAX_MODEL_CHARS {
        return tidy;
    }
    let cut: String = tidy
        .chars()
        .take(yaklet_protocol::MAX_MODEL_CHARS - 1)
        .collect();
    format!("{}…", cut.trim_end())
}

/// Whether a mode runs everything without asking first, as Claude Code's
/// "bypass permissions" and "don't ask".
#[cfg(test)]
#[test]
fn modes_that_dont_ask_are_known() {
    for unasking in ["bypassPermissions", "dontAsk", "dont_ask", "yolo"] {
        assert!(skips_asking(unasking), "{unasking}");
    }
    for asking in ["default", "auto", "plan", "acceptEdits", "build"] {
        assert!(!skips_asking(asking), "{asking}");
    }
}

fn skips_asking(value: &str) -> bool {
    let value = value.to_lowercase().replace(['-', '_', ' '], "");
    ["bypass", "dontask", "yolo", "neverask"]
        .iter()
        .any(|word| value.contains(word))
}

/// Most fetched sounds kept for playing again.
/// `text`, cut to what a message can hold, at a word, with "…" if it was
/// longer.
fn within_body(text: &str) -> String {
    if text.chars().count() <= MAX_BODY_CHARS {
        return text.to_string();
    }
    let cut: String = text.chars().take(MAX_BODY_CHARS - 1).collect();
    let at_word = cut.rfind(char::is_whitespace).unwrap_or(cut.len());
    format!("{}…", cut[..at_word].trim_end())
}

/// How many bytes of fetched sounds are kept, for playing again.
const SOUND_BYTES_KEPT: usize = 64 * 1024 * 1024;

/// How long Whisper stays loaded after it was last used: loading it takes
/// a few seconds, and it holds most of a gigabyte while it's loaded.
const TRANSCRIBER_KEPT: Duration = Duration::from_secs(10 * 60);

/// Where something was said: a channel's box, or a thread's.
#[derive(Clone, PartialEq)]
enum Said {
    Channel(String),
    Thread { channel_id: String, parent_id: i64 },
}

/// What kind of agent it is, and the model it uses if it says: "Claude
/// Code · Opus".
fn agent_kind(agent: &yaklet_protocol::Agent) -> String {
    match &agent.model {
        Some(model) => format!("{} · {model}", runtime_label(&agent.runtime)),
        None => runtime_label(&agent.runtime).to_string(),
    }
}

/// What a kind of agent is called, as in `AGENT_RUNTIMES`.
fn runtime_label(id: &str) -> &'static str {
    AGENT_RUNTIMES
        .iter()
        .find(|(known, _)| *known == id)
        .map_or("An agent", |(_, name)| name)
}

/// "Agent" or "App", in a pill beside an agent's or app's name.
fn member_badge(what: &'static str, size: f32) -> impl IntoElement {
    div()
        .flex_none()
        .px(px(size * 0.45))
        .rounded(px(4.))
        .bg(rgb(SIDEBAR_PRESSED))
        .text_size(px(size))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(INK_SOFT))
        .child(what)
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Owner => "Owner",
        Role::Admin => "Admin",
        Role::Member => "Member",
    }
}

/// "Primary owner", in a pill beside a name.
fn primary_badge() -> impl IntoElement {
    div()
        .flex_none()
        .px(px(8.))
        .py(px(2.))
        .rounded_full()
        .bg(rgb(BLUE_WASH))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(BLUE_DEEP))
        .child("Primary owner")
}

/// "Guest", or "Single-channel guest", in a pill beside a name, with when
/// their access ends.
fn guest_badge(access: &GuestAccess) -> impl IntoElement {
    let kind = if access.single_channel {
        "Single-channel guest"
    } else {
        "Guest"
    };
    let until = access.until_ms.and_then(|until| {
        try_local(until).map(|day| format!(" · until {}", day.strftime("%b %-d")))
    });
    div()
        .flex_none()
        .px(px(8.))
        .py(px(2.))
        .rounded_full()
        .bg(rgb(SIDEBAR))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(INK_SOFT))
        .child(format!("{kind}{}", until.unwrap_or_default()))
}

/// One choice of several side by side, as the role picker shows them.
fn pill(id: impl Into<ElementId>, text: impl Into<SharedString>, chosen: bool) -> Stateful<Div> {
    div()
        .id(id.into())
        .px(px(8.))
        .py(px(2.))
        .rounded(px(6.))
        .text_size(px(12.))
        .map(|pill| {
            if chosen {
                pill.bg(rgb(PAPER))
                    .text_color(rgb(BLUE_DEEP))
                    .font_weight(FontWeight::SEMIBOLD)
                    .shadow_sm()
            } else {
                pill.text_color(rgb(INK_SOFT))
                    .cursor_pointer()
                    .hover(|style| style.text_color(rgb(INK)))
            }
        })
        .child(text.into())
}

/// Where [`pill`]s go.
fn pills() -> Div {
    div()
        .flex_none()
        .flex()
        .flex_wrap()
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(8.))
        .bg(rgb(SIDEBAR))
}

/// "Owner" or "Admin", in a pill beside a name.
fn role_badge(role: Role) -> impl IntoElement {
    div()
        .flex_none()
        .px(px(8.))
        .py(px(2.))
        .rounded_full()
        .bg(rgb(BLUE_WASH))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(BLUE_DEEP))
        .child(role_name(role))
}

fn section_title(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .pt(px(18.))
        .pb(px(4.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(INK_SOFT))
        .child(text.into())
}

fn label(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

fn field(input: &Entity<TextInput>) -> impl IntoElement {
    div()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(FIELD))
        .bg(rgb(PAPER))
        .child(input.clone())
}

fn try_local(ms: i64) -> Option<ZonedDateTime> {
    Some(
        Timestamp::from_millisecond(ms)
            .ok()?
            .to_zoned_datetime(jiff::tz::TimeZone::system()),
    )
}

fn local(sent_at_ms: i64) -> ZonedDateTime {
    try_local(sent_at_ms).unwrap_or_else(ZonedDateTime::now)
}

/// What the search box offers above the messages for what's typed (see
/// `Chat::search_shortcuts`): `people` (id, name) as an @mention finds
/// them, then channels whose name, or a word of it, starts with what's
/// typed, those it starts first; archived ones and direct messages aside.
/// Up to [`MOST_SHORTCUTS`] of each, and none while the search is narrowed
/// with `in:`, `from:` or a phrase.
fn find_shortcuts(typed: &str, people: &[(&str, &str)], channels: &[&Channel]) -> Vec<Shortcut> {
    let typed = typed.trim();
    if typed.is_empty() || typed.contains(':') || typed.contains('"') {
        return Vec::new();
    }
    let mut found: Vec<Shortcut> = mention::suggestions(typed.trim_start_matches('@'), people)
        .into_iter()
        .take(MOST_SHORTCUTS)
        .map(|(id, _)| Shortcut::Person(id.to_string()))
        .collect();
    let wanted = typed
        .trim_start_matches('#')
        .to_lowercase()
        .replace(' ', "-");
    if wanted.is_empty() {
        return found;
    }
    let mut fitting: Vec<(bool, &Channel)> = channels
        .iter()
        .filter(|channel| channel.kind != ChannelKind::Direct && !channel.archived)
        .filter_map(|channel| {
            if channel.name.starts_with(&wanted) {
                Some((true, *channel))
            } else if channel
                .name
                .split('-')
                .skip(1)
                .any(|word| word.starts_with(&wanted))
            {
                Some((false, *channel))
            } else {
                None
            }
        })
        .collect();
    fitting.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    found.extend(
        fitting
            .into_iter()
            .take(MOST_SHORTCUTS)
            .map(|(_, channel)| Shortcut::Channel(channel.id.clone())),
    );
    found
}

/// `body`, cut down to about [`RESULT_CHARS`] from a little before the
/// first of `found` if it's longer, with "…" where it was cut, and where
/// `found` falls in what's left.
fn snippet(body: &str, found: &[Range<usize>]) -> (String, Vec<Range<usize>>) {
    if body.chars().count() <= RESULT_CHARS {
        return (body.to_string(), found.to_vec());
    }
    // Some sixty characters before the first match, from the start of a
    // word.
    let first = found.first().map_or(0, |range| range.start);
    let lead = body[..first]
        .char_indices()
        .rev()
        .nth(60)
        .map_or(0, |(at, _)| at);
    let start = match lead {
        0 => 0,
        // After the space, which may be more than a byte, as a no-break
        // space is.
        lead => body[lead..first]
            .char_indices()
            .find(|(_, c)| c.is_whitespace())
            .map_or(lead, |(at, space)| lead + at + space.len_utf8()),
    };
    let end = body[start..]
        .char_indices()
        .nth(RESULT_CHARS)
        .map_or(body.len(), |(at, _)| start + at);
    let before = if start > 0 { "…" } else { "" };
    let after = if end < body.len() { "…" } else { "" };
    let text = format!("{before}{}{after}", body[start..end].trim_end());
    let shown = start..start + body[start..end].trim_end().len();
    let ranges = found
        .iter()
        .filter(|range| range.start >= shown.start && range.end <= shown.end)
        .map(|range| range.start - start + before.len()..range.end - start + before.len())
        .collect();
    (text, ranges)
}

/// The search box's colors, on the bar.
fn search_colors() -> TextInputColors {
    TextInputColors {
        placeholder: rgb(ON_BAR_SOFT).into(),
        cursor: gpui::rgb(PAPER).into(),
        selection: rgba(0xffffff4d).into(),
    }
}

/// "Today", "Yesterday", or the date.
fn day_label(day: &ZonedDateTime) -> String {
    let today = ZonedDateTime::now().date();
    let date = day.date();
    if date == today {
        "Today".to_string()
    } else if Some(date) == today.yesterday().ok() {
        "Yesterday".to_string()
    } else if date.year() == today.year() {
        day.strftime("%A, %B %-d").to_string()
    } else {
        day.strftime("%B %-d, %Y").to_string()
    }
}

/// The selection as plain text. Within one message it's just the text.
/// Across messages, each name line taken in comes first, as on screen:
///
/// ```text
/// Ana  12:41 PM
/// Are we still on for lunch?
/// [menu.jpg]
///
/// Cara  12:43 PM
/// Yes!
/// ```
fn copied_text(
    selection: &TextSelection,
    messages: &[Message],
    author_of: impl Fn(&Message) -> String,
) -> Option<String> {
    // Groups of lines under one name, or a day.
    let mut blocks: Vec<Vec<String>> = Vec::new();
    for (ix, message) in messages.iter().enumerate() {
        let Some(covered) = selection.covers(message) else {
            continue;
        };
        let previous = ix.checked_sub(1).and_then(|ix| messages.get(ix));
        let (new_day, grouped) = starts(previous, message);
        if covered.top && new_day {
            blocks.push(vec![day_label(&local(message.sent_at_ms))]);
        }
        if (covered.top && !grouped) || blocks.is_empty() {
            blocks.push(Vec::new());
        }
        let lines = blocks.last_mut()?;
        if covered.top && !grouped {
            lines.push(format!(
                "{}  {}",
                author_of(message),
                local(message.sent_at_ms).strftime("%-I:%M %p")
            ));
        }
        let shown = format(&message.body).text;
        if let Some(text) = covered.text.and_then(|range| shown.get(range)) {
            lines.push(text.to_string());
        }
        if covered.images {
            lines.extend(
                message
                    .images
                    .iter()
                    .map(|image| format!("[{}]", image.name))
                    .chain(message.files.iter().map(|file| format!("[{}]", file.name))),
            );
        }
    }
    let text = blocks
        .iter()
        .filter(|lines| !lines.is_empty())
        .map(|lines| lines.join("\n"))
        .collect::<Vec<_>>()
        .join("\n\n");
    (!text.is_empty()).then_some(text)
}

/// Whether `message` starts a new day, and whether it's grouped under the
/// name line of the one before (same person, a few minutes apart).
fn starts(previous: Option<&Message>, message: &Message) -> (bool, bool) {
    let sent = local(message.sent_at_ms).date();
    let new_day = previous.is_none_or(|previous| local(previous.sent_at_ms).date() != sent);
    let grouped = !new_day
        && previous.is_some_and(|previous| {
            previous.author_id == message.author_id
                && message.sent_at_ms - previous.sent_at_ms < GROUP_WINDOW_MS
        });
    (new_day, grouped)
}

/// The pictures a message shows full size when clicked: those shared with
/// it, then any linked straight to.
fn shown_images(message: &Message) -> Vec<ImageInfo> {
    message
        .images
        .iter()
        .chain(
            message
                .previews
                .iter()
                .filter(|preview| preview.is_media())
                .filter_map(|preview| preview.image.as_ref()),
        )
        .cloned()
        .collect()
}

/// Notes where the element it's in was drawn, under `key`, so a picker can
/// open beside it. If the open picker's button has moved, as when a message
/// arrives below it, draws again so the picker follows.
fn remember_bounds(anchors: &Rc<RefCell<Anchors>>, key: String, frame: u64) -> impl IntoElement {
    let anchors = anchors.clone();
    canvas(
        move |bounds, window, _| {
            let mut anchors = anchors.borrow_mut();
            if let Some((followed, opener)) = &anchors.followed
                && *followed == key
                && opener.get() != bounds
            {
                opener.set(bounds);
                // Too late to redraw this frame.
                window.on_next_frame(|window, _| window.refresh());
            }
            anchors.drawn.insert(key, (frame, bounds));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// One of the square buttons beside the message box. The caller adds
/// `on_click`.
fn composer_button(id: &'static str, icon_name: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(BLUE_TINT)))
        .active(|style| style.bg(rgb(BLUE_WASH)))
        .child(icon(icon_name, 18.).text_color(rgb(INK_SOFT)))
}

/// Shows text as part of a selection.
fn selected(text: Div) -> Div {
    text.bg(rgba(SELECTION))
}

/// While text is being selected, follows the mouse anywhere, even outside
/// the window, until the button is let go.
fn drag_tracker(chat: WeakEntity<Chat>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let moved = chat.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && event.pressed_button == Some(MouseButton::Left)
                {
                    moved
                        .update(cx, |chat, cx| chat.drag(event.position, window, cx))
                        .ok();
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    chat.update(cx, |chat, cx| chat.release(cx)).ok();
                }
            });
        },
    )
    .absolute()
    .size_0()
}

fn day_divider(day: &ZonedDateTime, selected_day: bool) -> impl IntoElement {
    let line = || div().flex_1().h(px(1.)).bg(rgb(LINE));
    div()
        .w_full()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(4.))
        .flex()
        .items_center()
        .gap_3()
        .child(line())
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(INK_SOFT))
                .when(selected_day, selected)
                .child(day_label(day)),
        )
        .child(line())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_transcript_is_cut_at_a_word() {
        use super::within_body;
        assert_eq!(within_body("short and sweet"), "short and sweet");
        let long = "word ".repeat(super::MAX_BODY_CHARS);
        let cut = within_body(&long);
        assert!(
            cut.chars().count() <= super::MAX_BODY_CHARS,
            "{}",
            cut.len()
        );
        assert!(cut.ends_with("word…"), "{}", &cut[cut.len() - 12..]);
    }

    use super::*;

    #[test]
    fn statuses_clear_at_the_end_of_a_day_or_week() {
        use jiff::civil::{Weekday, date};
        let tz = jiff::tz::TimeZone::system();
        let now = date(2026, 11, 18)
            .at(15, 30, 0, 0)
            .to_zoned_datetime(tz.clone())
            .unwrap();
        let day = local(end_of_day(&now).unwrap());
        assert_eq!((day.day(), day.hour(), day.minute()), (19, 0, 0));
        let week = local(end_of_week(&now).unwrap());
        assert_eq!(
            (week.weekday(), week.day(), week.hour()),
            (Weekday::Monday, 23, 0)
        );
        let monday = date(2026, 11, 23)
            .at(8, 0, 0, 0)
            .to_zoned_datetime(tz)
            .unwrap();
        assert_eq!(local(end_of_week(&monday).unwrap()).day(), 30);
    }

    #[test]
    fn pauses_follow_the_local_clock_across_daylight_saving() {
        for (date, hours) in [("2026-03-07", 22), ("2026-10-31", 24)] {
            let start: ZonedDateTime = format!("{date}T10:00[America/New_York]").parse().unwrap();
            assert_eq!(
                next_morning(&start).unwrap() - start.timestamp().as_millisecond(),
                hours * 3_600_000
            );
        }
        let start: ZonedDateTime = "2026-03-08T00:00[America/New_York]".parse().unwrap();
        assert!(local_hour(&start, start.date(), 2).is_none());
        let fall: ZonedDateTime = "2026-11-01T00:00[America/New_York]".parse().unwrap();
        assert_eq!(
            local_hour(&fall, fall.date(), 1).unwrap(),
            fall.timestamp().as_millisecond() + 3_600_000
        );
    }

    #[test]
    fn a_status_in_a_line() {
        let status = |text: &str, until_ms| Status {
            emoji: "📅".into(),
            text: text.into(),
            until_ms,
        };
        assert_eq!(
            status_line(&status("In a meeting", None)),
            "📅 In a meeting"
        );
        assert_eq!(status_line(&status("", None)), "📅");
        let tonight = end_of_day(&ZonedDateTime::now()).unwrap();
        assert_eq!(
            status_line(&status("Out sick", Some(tonight))),
            "📅 Out sick · today"
        );
        assert_eq!(capitalized("today"), "Today");
        // Ignore out-of-range timestamps from the server.
        assert_eq!(until_note(8_210_266_876_799_999), None);
        assert_eq!(status_line(&status("Away", Some(i64::MAX))), "📅 Away");
    }

    #[test]
    fn put_back_text_comes_out_only_as_whole_lines() {
        let out = |text: &str, block: &str| without_lines(text, block);
        assert_eq!(
            out("M1\nM2\nM3\ntyped", "M2").as_deref(),
            Some("M1\nM3\ntyped")
        );
        assert_eq!(out("M1\nM2", "M2").as_deref(), Some("M1"));
        assert_eq!(out("M1", "M1").as_deref(), Some(""));
        assert_eq!(
            out("line one\nline two\nmore", "line one\nline two").as_deref(),
            Some("more")
        );
        // Changed since it was put back: left alone.
        assert_eq!(out("okay thanks", "ok"), None);
        assert_eq!(out("ok, thanks\nok", "ok").as_deref(), Some("ok, thanks"));
        // An image-only message has no text to take out.
        assert_eq!(out("typed", ""), None);
        assert_eq!(out("été\nété", "été").as_deref(), Some("été"));
    }

    const NOON: i64 = 1_763_035_200_000;

    fn message(id: i64, author: &str, minutes: i64, body: &str, images: &[&str]) -> Message {
        Message {
            id,
            channel_id: "c1".into(),
            author_id: author.to_lowercase(),
            author: author.into(),
            body: body.into(),
            sent_at_ms: NOON + minutes * 60_000,
            images: images
                .iter()
                .map(|name| ImageInfo {
                    id: format!("i{id}"),
                    name: name.to_string(),
                    content_type: "image/jpeg".into(),
                    size: 1,
                    width: 1,
                    height: 1,
                })
                .collect(),
            files: vec![],
            previews: vec![],
            reactions: vec![],
            client_id: None,
            mentions: vec![],
            edited_at_ms: None,
            parent_id: None,
            replies: None,
            thread_people: vec![],
            pinned_by: None,
            work: None,
        }
    }

    fn lunch() -> Vec<Message> {
        vec![
            message(1, "Ana", 0, "Are we still on for lunch?", &["menu.jpg"]),
            message(2, "Ana", 1, "Noon?", &[]),
            message(3, "Cara", 2, "Yes!", &[]),
        ]
    }

    fn copy(messages: &[Message], anchor: Spot, head: Spot) -> Option<String> {
        let selection = TextSelection {
            anchor,
            head,
            dragging: false,
            in_thread: false,
        };
        copied_text(&selection, messages, |message| message.author.clone())
    }

    fn time(minutes: i64) -> String {
        local(NOON + minutes * 60_000)
            .strftime("%-I:%M %p")
            .to_string()
    }

    #[test]
    fn several_addresses_can_be_invited_at_once() {
        assert_eq!(
            addresses_in("dana@example.com, Eli@Example.com;fay@example.com\n dana@example.com"),
            ["dana@example.com", "eli@example.com", "fay@example.com"]
        );
        assert!(addresses_in(" , ; ").is_empty());
        assert_eq!(and_list(&["a".into()]), "a");
        assert_eq!(
            and_list(&["a".into(), "b".into(), "c".into()]),
            "a, b and c"
        );
    }

    #[test]
    fn the_search_offers_people_then_channels() {
        let channel = |id: &str, name: &str, kind: ChannelKind, archived: bool| Channel {
            id: id.into(),
            kind,
            name: name.into(),
            member_ids: Vec::new(),
            topic: String::new(),
            archived,
            created_by: String::new(),
            group: false,
            shared_with: Vec::new(),
            pages: Vec::new(),
        };
        let plans = channel("c1", "plans", ChannelKind::Public, false);
        let team_plans = channel("c2", "team-plans", ChannelKind::Private, false);
        let old = channel("c3", "plans-2024", ChannelKind::Public, true);
        let direct = channel("c4", "plans", ChannelKind::Direct, false);
        let channels = [&plans, &team_plans, &old, &direct];
        let people = [("u1", "Ana Lopez"), ("u2", "Bob"), ("u3", "Planner Pat")];
        let found = find_shortcuts("pla", &people, &channels);
        assert_eq!(
            found,
            vec![
                Shortcut::Person("u3".into()),
                Shortcut::Channel("c1".into()),
                Shortcut::Channel("c2".into()),
            ]
        );
        assert_eq!(
            find_shortcuts("@lop", &people, &channels),
            vec![Shortcut::Person("u1".into())]
        );
        assert_eq!(
            find_shortcuts("#team pl", &people, &channels),
            vec![Shortcut::Channel("c2".into())]
        );
        assert!(find_shortcuts("from:ana", &people, &channels).is_empty());
        assert!(find_shortcuts("\"plans\"", &people, &channels).is_empty());
        assert!(find_shortcuts("  ", &people, &channels).is_empty());
    }

    #[test]
    fn long_results_show_what_was_found() {
        let query = parse_search("invoice");
        // Short: all of it.
        let body = "The invoice is attached.";
        let (text, found) = snippet(body, &search_matches(body, &query));
        assert_eq!(text, body);
        assert_eq!(
            found.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(),
            ["invoice"]
        );

        // Long, with it far in: from a word a little before it, cut short.
        let body = format!(
            "{} Here is the invoice for March. {}",
            "Lorem ipsum dolor sit amet. ".repeat(20),
            "Más texto después. ".repeat(30)
        );
        let (text, found) = snippet(&body, &search_matches(&body, &query));
        assert!(text.starts_with('…') && text.ends_with('…'), "{text}");
        assert!(text.chars().count() <= RESULT_CHARS + 2);
        assert!(!text[3..].starts_with(' '));
        assert_eq!(
            found.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(),
            ["invoice"]
        );

        // Spaces of more than a byte before it, as pasted times and CJK
        // text have.
        for space in ['\u{a0}', '\u{202f}', '\u{3000}'] {
            let body = format!(
                "{}invoice{}",
                format!("word{space}").repeat(40),
                " more".repeat(80)
            );
            let (text, found) = snippet(&body, &search_matches(&body, &query));
            assert_eq!(
                found.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(),
                ["invoice"]
            );
        }

        // Found only in a file's name: the start of the text.
        let body = "é".repeat(400);
        let (text, found) = snippet(&body, &[]);
        assert!(text.starts_with('é') && text.ends_with('…'));
        assert!(found.is_empty());
    }

    #[test]
    fn copying_within_a_message_is_just_the_text() {
        let messages = lunch();
        let copied = copy(
            &messages,
            Spot::new(1, At::Text(4)),
            Spot::new(1, At::Text(6)),
        );
        assert_eq!(copied.as_deref(), Some("we"));
    }

    #[test]
    fn copying_across_messages_keeps_who_said_what() {
        let messages = lunch();
        // Dragged upwards, from the middle of Cara's reply into Ana's text.
        let copied = copy(
            &messages,
            Spot::new(3, At::Text(2)),
            Spot::new(1, At::Text(4)),
        );
        assert_eq!(
            copied.unwrap(),
            format!(
                "we still on for lunch?\n[menu.jpg]\nNoon?\n\nCara  {}\nYe",
                time(2)
            )
        );
    }

    #[test]
    fn copying_everything_includes_the_day() {
        let messages = lunch();
        let copied = copy(&messages, Spot::new(1, At::Top), Spot::new(3, At::End));
        assert_eq!(
            copied.unwrap(),
            format!(
                "{}\n\nAna  {}\nAre we still on for lunch?\n[menu.jpg]\nNoon?\n\nCara  {}\nYes!",
                day_label(&local(NOON)),
                time(0),
                time(2)
            )
        );
    }

    #[test]
    fn images_are_taken_in_once_the_selection_passes_them() {
        let messages = lunch();
        let selection = |head| TextSelection {
            anchor: Spot::new(1, At::Text(0)),
            head,
            dragging: true,
            in_thread: false,
        };
        // Still on the text: the picture below it isn't selected yet.
        let covered = selection(Spot::new(1, At::Text(10))).covers(&messages[0]);
        assert!(!covered.unwrap().images);
        // Over the picture, or past it.
        assert!(
            selection(Spot::new(1, At::End))
                .covers(&messages[0])
                .unwrap()
                .images
        );
        assert!(
            selection(Spot::new(2, At::Top))
                .covers(&messages[0])
                .unwrap()
                .images
        );
        // Messages outside the selection aren't touched.
        assert!(
            selection(Spot::new(1, At::End))
                .covers(&messages[2])
                .is_none()
        );
        // A press and no drag selects nothing.
        assert!(copy(&messages, Spot::new(2, At::Top), Spot::new(2, At::Top)).is_none());
    }
}
