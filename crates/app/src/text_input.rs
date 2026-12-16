//! A text input: one line, or several for writing messages.
//!
//! Adapted from `crates/gpui/examples/input.rs` in the Zed repository
//! (Copyright Zed Industries, Inc., Apache-2.0). gpui ships no text input
//! widget, so yaklet owns this one. A [multi-line](TextInput::multiline)
//! input wraps its text, takes Shift-Return for a new line, keeps line breaks
//! when pasting, and grows as it fills, up to a height where it scrolls.

use std::ops::Range;
use std::path::PathBuf;

use gpui::{
    App, AvailableSpace, Bounds, ClipboardEntry, ClipboardItem, ContentMask, Context, CursorStyle,
    ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, GlobalElementId, Hsla, KeyBinding, KeyContext, KeyDownEvent, KeyUpEvent, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ScrollEvent, SharedString, Style, TextAlign, TextRun, TruncateFrom, UTF16Selection,
    UnderlineStyle, Window, WrappedLine, actions, div, fill, point, prelude::*, px, relative, size,
};
use unicode_segmentation::*;

const KEY_CONTEXT: &str = "TextInput";

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectAll,
        Home,
        End,
        TextStart,
        TextEnd,
        ShowCharacterPalette,
        Paste,
        Cut,
        Copy,
        Enter,
        Newline,
        /// Escape, in an input [that can be cancelled](TextInput::cancellable):
        /// emits [`Cancelled`].
        Cancel,
        /// While [suggesting](TextInput::set_suggesting): the one above.
        SuggestionUp,
        /// The one below.
        SuggestionDown,
        /// Take the chosen suggestion.
        SuggestionAccept,
        /// Close the suggestions.
        SuggestionDismiss,
        /// Wraps what's selected in `*` for bold, or takes them off.
        Bold,
        /// The same with `_`, for italic.
        Italic,
        /// The same with `~`, struck through.
        Strike,
    ]
);

/// Emitted when the user presses enter.
pub struct Submitted;

impl EventEmitter<Submitted> for TextInput {}

/// Emitted when the user presses Escape in an input that
/// [can be cancelled](TextInput::cancellable).
pub struct Cancelled;

impl EventEmitter<Cancelled> for TextInput {}

/// Emitted when what's typed changes by typing, pasting or deleting, but
/// not when the text is set or taken, as when a draft is put back.
pub struct Typed;

impl EventEmitter<Typed> for TextInput {}

/// Emitted when the user presses Up with nothing typed, where there's no
/// line to move up to.
pub struct UpWhenEmpty;

impl EventEmitter<UpWhenEmpty> for TextInput {}

/// What holding Space in an empty input that [talks](TextInput::talks)
/// does: it starts talking once it's been held a moment, and stops as it's
/// let go. Let go before, it was a space.
pub enum Talk {
    Start,
    Stop,
    /// Escape, while it's held.
    Cancel,
    /// Return, while it's held: what was said goes as a voice message.
    Send,
}

impl EventEmitter<Talk> for TextInput {}

/// How long Space is held, in an empty input that talks, before it starts
/// talking.
const HOLD_TO_TALK: std::time::Duration = std::time::Duration::from_millis(250);

/// Emitted instead of pasting text when the clipboard holds images or files
/// and the input [accepts files](TextInput::accept_files).
pub enum PastedFiles {
    /// Files copied in Finder.
    Paths(Vec<PathBuf>),
    /// Images copied from a screenshot, a browser or another app.
    Images(Vec<gpui::Image>),
}

impl EventEmitter<PastedFiles> for TextInput {}

/// Colors the input cannot inherit from its parent element.
#[derive(Clone, Copy)]
pub struct TextInputColors {
    pub placeholder: Hsla,
    pub cursor: Hsla,
    pub selection: Hsla,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    colors: fn() -> TextInputColors,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<Lines>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    accepts_files: bool,
    /// Most lines shown before the text scrolls. 1 for a single line, which
    /// doesn't wrap.
    max_lines: usize,
    /// How far the text is scrolled up, when it's taller than `max_lines`.
    scroll_top: Pixels,
    /// Set when the cursor moves, so the next frame scrolls to show it.
    reveal_cursor: bool,
    /// Where Up and Down aim across, kept through a run of them so the
    /// cursor doesn't drift left over short lines.
    goal_x: Option<Pixels>,
    /// Whether the view around it is showing suggestions, which take the
    /// arrow keys, Return, Tab and Escape.
    suggesting: bool,
    /// Whether Escape emits [`Cancelled`]. Otherwise it's left to whatever
    /// holds the input, such as the emoji picker, which closes.
    cancellable: bool,
    /// Its hint, when it's empty, wraps rather than ending in "…".
    hint_wraps: bool,
    /// Wraps, but is one line: Shift-Return submits, as Return does, and
    /// what's pasted has its line breaks made spaces.
    one_paragraph: bool,
    /// Whether holding Space with nothing typed emits [`Talk`].
    talks: bool,
    /// Space is down, with nothing typed, and whether it's been held long
    /// enough to be talking.
    space_down: bool,
    talking: bool,
    /// Counts presses of Space, so a press's wait only starts talking for
    /// that press.
    presses: u64,
}

impl TextInput {
    pub fn new(
        placeholder: impl Into<SharedString>,
        colors: fn() -> TextInputColors,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: "".into(),
            placeholder: placeholder.into(),
            colors,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
            accepts_files: false,
            max_lines: 1,
            scroll_top: px(0.),
            reveal_cursor: false,
            goal_x: None,
            suggesting: false,
            cancellable: false,
            hint_wraps: false,
            one_paragraph: false,
            talks: false,
            space_down: false,
            talking: false,
            presses: 0,
        }
    }

    /// Lets go of Space as if it were released, as when the box loses
    /// focus or the window isn't active, where its release never comes:
    /// talking stops.
    pub fn release_space(&mut self, cx: &mut Context<Self>) {
        if !self.space_down && !self.talking {
            return;
        }
        self.space_down = false;
        if self.talking {
            self.talking = false;
            cx.emit(Talk::Stop);
        }
    }

    /// Holding Space with nothing typed emits [`Talk`].
    pub fn talks(mut self) -> Self {
        self.talks = true;
        self
    }

    /// Whether holding Space talks: off, it's a space like any other.
    pub fn set_talks(&mut self, talks: bool, cx: &mut Context<Self>) {
        if self.talks != talks {
            self.release_space(cx);
            self.talks = talks;
        }
    }

    /// Puts `text` where the cursor is, as if it were typed, with a space
    /// before it if it would run into what's there.
    pub fn insert_spaced(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let before = &self.content[..self.clamp(self.selected_range.start)];
        let spaced = if before.is_empty() || before.ends_with(char::is_whitespace) {
            text.to_string()
        } else {
            format!(" {text}")
        };
        self.replace_text_in_range(None, &spaced, window, cx);
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.talks {
            return;
        }
        let space = event.keystroke.key == "space" && !event.keystroke.modifiers.modified();
        // Something else typed before Space is let go: it was a space,
        // which goes first.
        if self.space_down && !self.talking && !space {
            self.space_down = false;
            self.replace_text_in_range(None, " ", window, cx);
        }
        if self.talking {
            if event.keystroke.key == "escape" {
                self.talking = false;
                self.space_down = false;
                cx.emit(Talk::Cancel);
                cx.stop_propagation();
            } else if space && self.space_down {
                cx.stop_propagation();
            }
            return;
        }
        if !space || !self.content.is_empty() || self.marked_range.is_some() {
            return;
        }
        // Not typed yet: a space if it's let go soon, talking if it isn't.
        cx.stop_propagation();
        if event.is_held || self.space_down {
            return;
        }
        self.space_down = true;
        self.presses += 1;
        let press = self.presses;
        cx.spawn_in(window, async move |input, cx| {
            cx.background_executor().timer(HOLD_TO_TALK).await;
            input
                .update_in(cx, |input, window, cx| {
                    // Still this press, held, in an empty box with focus.
                    if input.presses == press
                        && input.space_down
                        && !input.talking
                        && input.content.is_empty()
                        && input.focus_handle.is_focused(window)
                    {
                        input.talking = true;
                        cx.emit(Talk::Start);
                    }
                })
                .ok();
        })
        .detach();
    }

    fn key_up(&mut self, event: &KeyUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.talks || event.keystroke.key != "space" || !self.space_down {
            return;
        }
        self.space_down = false;
        cx.stop_propagation();
        if self.talking {
            self.talking = false;
            cx.emit(Talk::Stop);
        } else {
            self.replace_text_in_range(None, " ", window, cx);
        }
    }

    /// Its hint wraps, when it's empty, rather than ending in "…": for a
    /// hint that's a sentence to read, where the box is tall enough.
    pub fn hint_wraps(mut self) -> Self {
        self.hint_wraps = true;
        self
    }

    /// Wraps its text over lines (see [`Self::multiline`]) but takes no
    /// line breaks: for a channel's topic, which is one line.
    pub fn one_paragraph(mut self) -> Self {
        self.one_paragraph = true;
        self
    }

    /// Whether it takes line breaks, typed or pasted.
    fn takes_line_breaks(&self) -> bool {
        self.is_multiline() && !self.one_paragraph
    }

    /// Escape emits [`Cancelled`], as when editing a message.
    pub fn cancellable(mut self) -> Self {
        self.cancellable = true;
        self
    }

    /// Pasting images or files emits [`PastedFiles`] rather than pasting
    /// their names as text.
    pub fn accept_files(mut self) -> Self {
        self.accepts_files = true;
        self
    }

    /// Wraps the text and takes line breaks, growing to `max_lines` before
    /// scrolling.
    pub fn multiline(mut self, max_lines: usize) -> Self {
        self.max_lines = max_lines.max(1);
        self
    }

    fn is_multiline(&self) -> bool {
        self.max_lines > 1
    }

    /// Registers the editing keys. Call once at startup.
    pub fn bind_keys(cx: &mut App) {
        let context = Some(KEY_CONTEXT);
        cx.bind_keys([
            KeyBinding::new("backspace", Backspace, context),
            KeyBinding::new("delete", Delete, context),
            KeyBinding::new("left", Left, context),
            KeyBinding::new("right", Right, context),
            KeyBinding::new("up", Up, context),
            KeyBinding::new("down", Down, context),
            KeyBinding::new("shift-left", SelectLeft, context),
            KeyBinding::new("shift-right", SelectRight, context),
            KeyBinding::new("shift-up", SelectUp, context),
            KeyBinding::new("shift-down", SelectDown, context),
            KeyBinding::new("cmd-a", SelectAll, context),
            KeyBinding::new("cmd-v", Paste, context),
            KeyBinding::new("cmd-c", Copy, context),
            KeyBinding::new("cmd-x", Cut, context),
            KeyBinding::new("home", Home, context),
            KeyBinding::new("end", End, context),
            KeyBinding::new("cmd-left", Home, context),
            KeyBinding::new("cmd-right", End, context),
            KeyBinding::new("cmd-up", TextStart, context),
            KeyBinding::new("cmd-down", TextEnd, context),
            KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, context),
            KeyBinding::new("enter", Enter, context),
            KeyBinding::new("shift-enter", Newline, context),
            KeyBinding::new("cmd-b", Bold, context),
            KeyBinding::new("cmd-i", Italic, context),
            KeyBinding::new("cmd-shift-x", Strike, context),
            KeyBinding::new("escape", Cancel, Some("TextInput && cancellable")),
        ]);
        // Added after the keys above so they win while suggesting. The
        // input doesn't handle these; the view showing suggestions does.
        let suggesting = Some("TextInput && suggesting");
        cx.bind_keys([
            KeyBinding::new("up", SuggestionUp, suggesting),
            KeyBinding::new("down", SuggestionDown, suggesting),
            KeyBinding::new("enter", SuggestionAccept, suggesting),
            KeyBinding::new("tab", SuggestionAccept, suggesting),
            KeyBinding::new("escape", SuggestionDismiss, suggesting),
        ]);
    }

    /// Hands the arrow keys, Return, Tab and Escape to the view around the
    /// input, as [`SuggestionUp`] and the rest, while it shows suggestions.
    pub fn set_suggesting(&mut self, suggesting: bool, cx: &mut Context<Self>) {
        if self.suggesting != suggesting {
            self.suggesting = suggesting;
            cx.notify();
        }
    }

    /// Where the cursor is, as a byte offset, when nothing is selected.
    pub fn cursor(&self) -> Option<usize> {
        self.selected_range
            .is_empty()
            .then_some(self.selected_range.start)
    }

    /// Types `text` at the cursor, in place of anything selected.
    pub fn insert(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_range(None, text, window, cx);
    }

    /// Replaces the bytes in `range` with `text`, leaving the cursor after it.
    pub fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if range.end > self.content.len()
            || !self.content.is_char_boundary(range.start)
            || !self.content.is_char_boundary(range.end)
        {
            return;
        }
        let range_utf16 = self.range_to_utf16(&range);
        self.replace_text_in_range(Some(range_utf16), text, window, cx);
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    /// Replaces the text and puts the cursor at the end.
    pub fn set_text(
        &mut self,
        text: impl Into<SharedString>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.reset(window, cx);
        self.content = text.into();
        self.last_layout = None;
        let end = self.content.len();
        self.selected_range = end..end;
        self.reveal_cursor = true;
        cx.notify();
    }

    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    /// Wraps what's selected in `mark` on both sides, or takes them off if
    /// it already is, keeping it selected; with nothing selected, puts a
    /// pair to type between. See [`crate::format`].
    fn toggle_mark(&mut self, mark: &str, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selected_range.clone();
        let (changed, selected) = crate::format::toggle(&self.content, range, mark);
        let all = 0..self.content.len();
        self.replace(all, &changed, window, cx);
        self.move_to(selected.start, window, cx);
        self.select_to(selected.end, window, cx);
    }

    /// Drops the selection, leaving the cursor where it was, so Copy goes to
    /// something selected elsewhere.
    pub fn deselect(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            self.move_to(self.cursor_offset(), window, cx);
        }
    }

    /// Selects all of the text, so typing replaces it, as a search box
    /// does when it's gone back to.
    pub fn select_all_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx);
    }

    /// Returns the current text and empties the input.
    pub fn take_text(&mut self, window: &Window, cx: &mut Context<Self>) -> String {
        let text = self.content.to_string();
        self.reset(window, cx);
        text
    }

    fn enter(&mut self, _: &Enter, _: &mut Window, cx: &mut Context<Self>) {
        // Talking, Return sends what's said as it is.
        if self.talking {
            self.talking = false;
            self.space_down = false;
            cx.emit(Talk::Send);
            return;
        }
        cx.emit(Submitted);
    }

    fn cancel(&mut self, _: &Cancel, _: &mut Window, cx: &mut Context<Self>) {
        // Talking, Escape stops that rather than whatever it'd do.
        if self.talking {
            self.talking = false;
            self.space_down = false;
            cx.emit(Talk::Cancel);
            return;
        }
        cx.emit(Cancelled);
    }

    fn newline(&mut self, _: &Newline, window: &mut Window, cx: &mut Context<Self>) {
        if self.takes_line_breaks() {
            self.replace_text_in_range(None, "\n", window, cx);
        } else {
            cx.emit(Submitted);
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        if self.content.is_empty() {
            cx.emit(UpWhenEmpty);
            return;
        }
        let from = if self.selected_range.is_empty() {
            self.cursor_offset()
        } else {
            self.selected_range.start
        };
        let (target, goal) = self.vertical(from, -1);
        self.move_to(target, window, cx);
        self.goal_x = goal;
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        let from = if self.selected_range.is_empty() {
            self.cursor_offset()
        } else {
            self.selected_range.end
        };
        let (target, goal) = self.vertical(from, 1);
        self.move_to(target, window, cx);
        self.goal_x = goal;
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        let (target, goal) = self.vertical(self.cursor_offset(), -1);
        self.select_to(target, window, cx);
        self.goal_x = goal;
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        let (target, goal) = self.vertical(self.cursor_offset(), 1);
        self.select_to(target, window, cx);
        self.goal_x = goal;
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        if self.content.is_empty() {
            // Nothing to select here: let the view around it select its own,
            // such as every message in a channel.
            cx.propagate();
            return;
        }
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    /// To the start of the line on screen.
    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        let start = self.row_edge(self.cursor_offset(), false);
        self.move_to(start, window, cx);
    }

    /// To the end of the line on screen.
    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        let end = self.row_edge(self.cursor_offset(), true);
        self.move_to(end, window, cx);
    }

    fn text_start(&mut self, _: &TextStart, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn text_end(&mut self, _: &TextEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_selecting = true;
        window.request_virtual_keyboard();

        if event.modifiers.shift {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        } else {
            self.move_to(self.index_for_mouse_position(event.position), window, cx)
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }

    /// Scrolls text taller than the input; otherwise leaves the wheel to
    /// whatever is around it.
    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (Some(lines), Some(bounds)) = (&self.last_layout, self.last_bounds) else {
            return;
        };
        let overflow = f32::from(lines.height() - bounds.size.height).max(0.);
        if overflow == 0. {
            return;
        }
        let delta = event.delta.pixel_delta(lines.line_height).y;
        let scroll_top = (f32::from(self.scroll_top) - f32::from(delta)).clamp(0., overflow);
        if scroll_top != f32::from(self.scroll_top) {
            self.scroll_top = px(scroll_top);
            cx.notify();
        }
        cx.stop_propagation();
    }

    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        if self.accepts_files {
            let mut paths = Vec::new();
            let mut images = Vec::new();
            for entry in item.entries() {
                match entry {
                    ClipboardEntry::ExternalPaths(copied) => {
                        paths.extend_from_slice(copied.paths())
                    }
                    ClipboardEntry::Image(image) => images.push(image.clone()),
                    ClipboardEntry::String(_) => {}
                }
            }
            // Finder puts a copied file's icon on the clipboard beside it,
            // so files win over images.
            if !paths.is_empty() {
                cx.emit(PastedFiles::Paths(paths));
                return;
            }
            if !images.is_empty() {
                cx.emit(PastedFiles::Images(images));
                return;
            }
        }
        if let Some(text) = item.text() {
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            let text = if self.takes_line_breaks() {
                text
            } else {
                text.replace('\n', " ")
            };
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            // Nothing selected here: let the view around it copy what's
            // selected there, such as text in a message.
            cx.propagate();
        } else {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    /// `offset`, made safe to slice the text at: no further than its end,
    /// and on a character boundary. Positions come from the last frame's
    /// layout, which can be of older text or the placeholder.
    fn clamp(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.content.len());
        while !self.content.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let offset = self.clamp(offset);
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.reveal_cursor = true;
        self.goal_x = None;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    /// Where Up (`rows` -1) or Down (1) from `index` lands, and the
    /// position across to keep aiming for. Past the first or last line it's
    /// the start or end of the text.
    fn vertical(&self, index: usize, rows: i32) -> (usize, Option<Pixels>) {
        let Some(lines) = self
            .last_layout
            .as_ref()
            .filter(|_| !self.content.is_empty())
        else {
            return (if rows < 0 { 0 } else { self.content.len() }, None);
        };
        let at = lines.position_for_index(index);
        let goal = self.goal_x.unwrap_or(at.x);
        let y = at.y + lines.line_height * (rows as f32 + 0.5);
        if y < px(0.) {
            (0, Some(goal))
        } else if y > lines.height() {
            (self.content.len(), Some(goal))
        } else {
            (lines.index_for_position(point(goal, y)), Some(goal))
        }
    }

    /// The start or end of the line on screen holding `index`.
    fn row_edge(&self, index: usize, end: bool) -> usize {
        let Some(lines) = self
            .last_layout
            .as_ref()
            .filter(|_| !self.content.is_empty())
        else {
            return if end { self.content.len() } else { 0 };
        };
        let at = lines.position_for_index(index);
        let x = if end { px(1_000_000.) } else { px(0.) };
        lines.index_for_position(point(x, at.y + lines.line_height / 2.))
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let (Some(bounds), Some(lines)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        let local = point(
            position.x - bounds.left(),
            position.y - bounds.top() + self.scroll_top,
        );
        if local.y < px(0.) {
            return 0;
        }
        if local.y > lines.height() {
            return self.content.len();
        }
        lines.index_for_position(local)
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let offset = self.clamp(offset);
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.reveal_cursor = true;
        self.goal_x = None;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;

        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }

        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;

        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }

        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    fn reset(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.content = "".into();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.last_layout = None;
        self.last_bounds = None;
        self.is_selecting = false;
        self.scroll_top = px(0.);
        self.goal_x = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    /// What to draw: the text, or the placeholder when there's none, with
    /// text being composed by an input method underlined.
    fn display(&self, window: &Window) -> (SharedString, Vec<TextRun>) {
        let style = window.text_style();
        let (text, color) = if self.content.is_empty() {
            (self.placeholder.clone(), (self.colors)().placeholder)
        } else {
            (self.content.clone(), style.color)
        };
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = match self.marked_range.as_ref() {
            Some(marked) if !self.content.is_empty() => [
                TextRun {
                    len: marked.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked.end - marked.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: text.len() - marked.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect(),
            _ => vec![run],
        };
        (text, runs)
    }

    /// The text's top-left on screen, allowing for scrolling.
    fn text_origin(&self) -> Option<Point<Pixels>> {
        let bounds = self.last_bounds?;
        Some(point(bounds.left(), bounds.top() - self.scroll_top))
    }
}

/// The input's text laid out in lines, wrapped to its width.
struct Lines {
    lines: Vec<WrappedLine>,
    line_height: Pixels,
}

impl Lines {
    fn height(&self) -> Pixels {
        self.lines
            .iter()
            .map(|line| line.size(self.line_height).height)
            .fold(px(0.), |total, height| total + height)
    }

    /// The top-left of the character at byte `index`, from the text's
    /// top-left.
    fn position_for_index(&self, index: usize) -> Point<Pixels> {
        let mut start = 0;
        let mut y = px(0.);
        for line in &self.lines {
            let end = start + line.len();
            if index <= end {
                let at = line
                    .position_for_index(index - start, self.line_height)
                    .unwrap_or_default();
                return point(at.x, y + at.y);
            }
            y += line.size(self.line_height).height;
            // Past the line break.
            start = end + 1;
        }
        point(px(0.), y)
    }

    /// The byte offset nearest `position`, from the text's top-left.
    fn index_for_position(&self, position: Point<Pixels>) -> usize {
        let mut start = 0;
        let mut y = px(0.);
        for line in &self.lines {
            let height = line.size(self.line_height).height;
            if position.y < y + height {
                let within = point(position.x, (position.y - y).max(px(0.)));
                let index = line
                    .closest_index_for_position(within, self.line_height)
                    .unwrap_or_else(|nearest| nearest);
                return start + index;
            }
            y += height;
            start += line.len() + 1;
        }
        start.saturating_sub(1)
    }

    /// Where to highlight `range`: from its start to the right edge, whole
    /// lines between, then up to its end.
    fn selection_rects(&self, range: &Range<usize>, width: Pixels) -> Vec<Bounds<Pixels>> {
        let start = self.position_for_index(range.start);
        let end = self.position_for_index(range.end);
        let line_height = self.line_height;
        if start.y == end.y {
            return vec![Bounds::from_corners(
                start,
                point(end.x, end.y + line_height),
            )];
        }
        let mut rects = vec![Bounds::from_corners(
            start,
            point(width, start.y + line_height),
        )];
        if end.y > start.y + line_height {
            rects.push(Bounds::from_corners(
                point(px(0.), start.y + line_height),
                point(width, end.y),
            ));
        }
        rects.push(Bounds::from_corners(
            point(px(0.), end.y),
            point(end.x, end.y + line_height),
        ));
        rects
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let range = self.clamp(range.start)..self.clamp(range.end.max(range.start));

        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        // Laid out for the old text: positions from it would be wrong.
        self.last_layout = None;
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range.take();
        self.reveal_cursor = true;
        self.goal_x = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(Typed);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let range = self.clamp(range.start)..self.clamp(range.end.max(range.start));

        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        // The old layout stays until the next frame: macOS asks right away
        // where the text being composed is, to put its candidates beside it,
        // and every position taken from it is clamped to the new text.
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        self.reveal_cursor = true;

        window.notify_text_input_changed(&self.focus_handle);
        // Composing with an input method is typing too, before it's done.
        if !new_text.is_empty() {
            cx.emit(Typed);
        }
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let lines = self.last_layout.as_ref()?;
        let origin = self.text_origin()?;
        let range = self.range_from_utf16(&range_utf16);
        let start = lines.position_for_index(range.start);
        let end = lines.position_for_index(range.end);
        // The input method's window goes under the first line of the range.
        let right = if end.y == start.y { end.x } else { start.x };
        Some(Bounds::from_corners(
            origin + start,
            origin + point(right, start.y + lines.line_height),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let lines = self.last_layout.as_ref()?;
        let origin = self.text_origin()?;
        if self.content.is_empty() {
            return Some(0);
        }
        let utf8_index = lines.index_for_position(point - origin);
        Some(self.offset_to_utf16(utf8_index))
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    lines: Option<Lines>,
    origin: Point<Pixels>,
    cursor: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let input = self.input.read(cx);
        let (text, runs) = input.display(window);
        // An empty box is one line tall, its hint cut short to fit.
        let max_lines = if input.content.is_empty() && !input.hint_wraps {
            1
        } else {
            input.max_lines
        };
        let font_size = window.text_style().font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();

        let mut style = Style::default();
        style.size.width = relative(1.).into();
        // As tall as the wrapped text, between one line and `max_lines`.
        let layout_id =
            window.request_measured_layout(style, move |known, available, window, _| {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    _ => None,
                });
                let rows = if max_lines > 1 {
                    window
                        .text_system()
                        .shape_text(text.clone(), font_size, &runs, width, None)
                        .map(|lines| {
                            lines
                                .iter()
                                .map(|line| line.wrap_boundaries().len() + 1)
                                .sum::<usize>()
                        })
                        .unwrap_or(1)
                } else {
                    1
                };
                size(
                    width.unwrap_or_default(),
                    line_height * rows.clamp(1, max_lines) as f32,
                )
            });
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let (text, runs) = input.display(window);
        let font_size = window.text_style().font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();
        // The hint of an empty box stays on one line, ending in "…" where
        // it doesn't fit: "Message" and a long channel's name, or a group's
        // eight names, would otherwise wrap a word at a time.
        let (text, runs, wrap_width) = if input.content.is_empty() && !input.hint_wraps {
            let (text, runs) = window
                .text_system()
                .line_wrapper(window.text_style().font(), font_size)
                .truncate_line(text, bounds.size.width, "…", &runs, TruncateFrom::End);
            (text, runs.into_owned(), None)
        } else {
            (
                text,
                runs,
                input.is_multiline().then_some(bounds.size.width),
            )
        };
        let lines = Lines {
            lines: window
                .text_system()
                .shape_text(text, font_size, &runs, wrap_width, None)
                .map(|lines| lines.into_vec())
                .unwrap_or_default(),
            line_height,
        };

        // Keep the cursor in view when it has moved; otherwise stay where
        // the wheel left it.
        let cursor_at = lines.position_for_index(if input.content.is_empty() {
            0
        } else {
            input.cursor_offset()
        });
        let overflow = f32::from(lines.height() - bounds.size.height).max(0.);
        let mut scroll_top = f32::from(input.scroll_top);
        if input.reveal_cursor {
            let (top, bottom) = (f32::from(cursor_at.y), f32::from(cursor_at.y + line_height));
            let height = f32::from(bounds.size.height);
            if top < scroll_top {
                scroll_top = top;
            } else if bottom > scroll_top + height {
                scroll_top = bottom - height;
            }
        }
        let scroll_top = px(scroll_top.clamp(0., overflow));
        let origin = point(bounds.left(), bounds.top() - scroll_top);

        let selected_range = input.selected_range.clone();
        let colors = (input.colors)();
        let (selection, cursor) = if selected_range.is_empty() {
            let cursor = Bounds::new(origin + cursor_at, size(px(2.), line_height));
            (Vec::new(), Some(fill(cursor, colors.cursor)))
        } else {
            let rects = lines.selection_rects(&selected_range, bounds.size.width);
            let quads = rects
                .into_iter()
                .map(|rect| {
                    fill(
                        Bounds::new(rect.origin + origin, rect.size),
                        colors.selection,
                    )
                })
                .collect();
            (quads, None)
        };

        self.input.update(cx, |input, _| {
            input.scroll_top = scroll_top;
            input.reveal_cursor = false;
        });
        PrepaintState {
            lines: Some(lines),
            origin,
            cursor,
            selection,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let lines = prepaint.lines.take().unwrap_or(Lines {
            lines: Vec::new(),
            line_height: window.line_height(),
        });
        // Text scrolled out of view stays hidden.
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for selection in prepaint.selection.drain(..) {
                window.paint_quad(selection);
            }
            let mut origin = prepaint.origin;
            for line in &lines.lines {
                line.paint(origin, lines.line_height, TextAlign::Left, None, window, cx)
                    .ok();
                origin.y += line.size(lines.line_height).height;
            }
            if focus_handle.is_focused(window)
                && let Some(cursor) = prepaint.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });

        self.input.update(cx, |input, _cx| {
            input.last_layout = Some(lines);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut context = KeyContext::default();
        context.add(KEY_CONTEXT);
        if self.suggesting {
            context.add("suggesting");
        }
        if self.cancellable {
            context.add("cancellable");
        }
        div()
            .flex()
            .key_context(context)
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(
                cx.listener(|input, _: &Bold, window, cx| input.toggle_mark("*", window, cx)),
            )
            .on_action(
                cx.listener(|input, _: &Italic, window, cx| input.toggle_mark("_", window, cx)),
            )
            .on_action(
                cx.listener(|input, _: &Strike, window, cx| input.toggle_mark("~", window, cx)),
            )
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::text_start))
            .on_action(cx.listener(Self::text_end))
            .on_action(cx.listener(Self::show_character_palette))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::cancel))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .w_full()
            .line_height(px(20.))
            .child(TextElement { input: cx.entity() })
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
