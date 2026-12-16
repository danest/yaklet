//! The emoji picker: a search field, the emoji you use most, then every
//! emoji by category, with tabs to jump between them and the name of the
//! one pointed at along the bottom. Opens beside the button that asked for
//! it, for a reaction or for the message box.

use std::cell::Cell;
use std::rc::Rc;

use emojis::{Emoji, Group};
use gpui::{
    App, Bounds, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    KeyDownEvent, MouseDownEvent, Pixels, ScrollStrategy, SharedString, UniformListScrollHandle,
    Window, div, prelude::*, px, uniform_list,
};

use yaklet_protocol::is_reaction;

use crate::emoji::{drawable, search};
use crate::text_input::{Submitted, TextInput, TextInputColors};
use crate::theme::*;

/// Emoji per row.
const COLUMNS: usize = 8;
/// Each emoji's square, in points.
const CELL: f32 = 36.;
/// The picker's size, in points.
pub const WIDTH: f32 = CELL * COLUMNS as f32 + 16.;
const GRID_HEIGHT: f32 = CELL * 7.;

/// What the picker tells the view that opened it.
pub enum PickerEvent {
    Picked(String),
    /// Closed without picking: Escape, or a click elsewhere.
    Dismissed,
}

impl EventEmitter<PickerEvent> for EmojiPicker {}

#[derive(serde::Deserialize)]
pub struct TeamEmoji {
    code: String,
    png: String,
}
pub type Team = std::collections::BTreeMap<String, std::sync::Arc<gpui::RenderImage>>;

impl TeamEmoji {
    pub fn decode(self) -> Option<(String, std::sync::Arc<gpui::RenderImage>)> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        if self.png.len() > 21848 {
            return None;
        }
        let bytes = STANDARD.decode(self.png).ok()?;
        let (w, h) =
            image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png)
                .into_dimensions()
                .ok()?;
        if !(1..=64).contains(&w) || !(1..=64).contains(&h) {
            return None;
        }
        Some((
            self.code,
            crate::images::decode(&bytes, "image/png", 64).ok()?,
        ))
    }
}

enum Row {
    Team(Vec<String>),
    Heading(SharedString),
    Emoji(Vec<&'static Emoji>),
}

/// A tab: where its section starts in the rows, the emoji standing for it,
/// and its name.
struct Section {
    row: usize,
    glyph: &'static str,
    name: &'static str,
}

pub struct EmojiPicker {
    search: Entity<TextInput>,
    /// What the rows were arranged for, so moving the caret in the search
    /// field doesn't arrange them again.
    query: String,
    rows: Vec<Row>,
    sections: Vec<Section>,
    /// What Return picks: the first emoji shown.
    first: Option<String>,
    team: Team,
    hovered: Option<&'static Emoji>,
    recent: Vec<String>,
    scroll: UniformListScrollHandle,
    /// Where the button it opened from is now. A press there is left to the
    /// button, which closes it, rather than closing and reopening it.
    opener: Rc<Cell<Bounds<Pixels>>>,
    /// Offers only emoji the server takes as reactions.
    for_reaction: bool,
}

impl EmojiPicker {
    /// `for_reaction` offers only emoji the server takes as reactions.
    pub fn new(
        recent: Vec<String>,
        opener: Rc<Cell<Bounds<Pixels>>>,
        for_reaction: bool,
        colors: fn() -> TextInputColors,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextInput::new("Search emoji", colors, cx));
        cx.observe(&search, |picker, _, cx| picker.rebuild(cx))
            .detach();
        cx.subscribe(&search, |picker, _, _: &Submitted, cx| {
            if let Some(emoji) = &picker.first {
                cx.emit(PickerEvent::Picked(emoji.clone()));
            }
        })
        .detach();
        window.focus(&search.focus_handle(cx), cx);
        let mut picker = Self {
            search,
            query: String::new(),
            rows: Vec::new(),
            sections: Vec::new(),
            first: None,
            team: Team::new(),
            hovered: None,
            recent,
            scroll: UniformListScrollHandle::new(),
            opener,
            for_reaction,
        };
        picker.build("");
        picker
    }

    pub fn with_team(mut self, team: Team) -> Self {
        self.team = team;
        self.build("");
        self
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).text().trim().to_lowercase();
        if query == self.query {
            return;
        }
        self.build(&query);
        self.query = query;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn build(&mut self, query: &str) {
        (self.rows, self.sections) = arrange(query, &self.recent, self.for_reaction);
        let codes: Vec<_> = self
            .team
            .keys()
            .filter(|code| code.contains(query))
            .cloned()
            .collect();
        if !codes.is_empty() {
            let mut rows = vec![Row::Heading("Team emoji".into())];
            rows.extend(codes.chunks(COLUMNS).map(|chunk| Row::Team(chunk.to_vec())));
            for section in &mut self.sections {
                section.row += rows.len();
            }
            self.rows.splice(..0, rows);
        }
        self.first = self.rows.iter().find_map(|row| match row {
            Row::Emoji(emoji) => emoji.first().map(|e| e.as_str().to_owned()),
            Row::Team(codes) => codes.first().cloned(),
            Row::Heading(_) => None,
        });
    }

    /// The section scrolled to: the last one starting at or above the top.
    fn current_section(&self) -> Option<usize> {
        let top = {
            let state = self.scroll.0.borrow();
            match &state.deferred_scroll_to_item {
                Some(deferred) => deferred.item_index,
                // Every row is a cell tall, so the scroll offset says which
                // is at the top. A hair's leeway for rounding.
                None => {
                    let scrolled = -f32::from(state.base_handle.offset().y);
                    ((scrolled + 1.) / CELL).max(0.) as usize
                }
            }
        };
        self.sections.iter().rposition(|section| section.row <= top)
    }

    fn render_rows(
        &mut self,
        range: std::ops::Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        range
            .filter_map(|ix| {
                let row = self.rows.get(ix)?;
                Some(match row {
                    Row::Team(codes) => div()
                        .h(px(CELL))
                        .flex()
                        .children(codes.iter().map(|code| {
                            let image = self.team[code].clone();
                            let value = code.clone();
                            let tip: SharedString = code.clone().into();
                            div()
                                .id(ElementId::Name(code.clone().into()))
                                .size(px(CELL))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(BLUE_TINT)))
                                .tooltip(move |_, cx| Tip::view(tip.clone(), cx))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(PickerEvent::Picked(value.clone()))
                                }))
                                .child(gpui::img(gpui::ImageSource::Render(image)).size(px(22.)))
                        }))
                        .into_any_element(),
                    Row::Heading(name) => div()
                        .h(px(CELL))
                        .px(px(6.))
                        .pt(px(12.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(INK_SOFT))
                        .child(name.clone())
                        .into_any_element(),
                    Row::Emoji(emoji) => div()
                        .h(px(CELL))
                        .flex()
                        .children(emoji.iter().enumerate().map(|(column, &emoji)| {
                            // By place, not by emoji: one used often is shown
                            // twice, at the top and in its category.
                            let cell = ix * COLUMNS + column;
                            div()
                                .id(ElementId::NamedInteger("emoji".into(), cell as u64))
                                .size(px(CELL))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.))
                                .text_size(px(22.))
                                .cursor_pointer()
                                .hover(|style| style.bg(rgb(BLUE_TINT)))
                                .active(|style| style.bg(rgb(BLUE_WASH)))
                                .on_hover(cx.listener(move |picker, hovered: &bool, _, cx| {
                                    if *hovered && picker.hovered != Some(emoji) {
                                        picker.hovered = Some(emoji);
                                        cx.notify();
                                    }
                                }))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(PickerEvent::Picked(emoji.as_str().to_string()))
                                }))
                                .child(emoji.as_str())
                        }))
                        .into_any_element(),
                })
            })
            .collect()
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.current_section();
        div()
            .px(px(8.))
            .pb(px(4.))
            .flex()
            .justify_between()
            .border_b_1()
            .border_color(rgb(LINE))
            .children(self.sections.iter().enumerate().map(|(ix, section)| {
                let (row, name) = (section.row, section.name);
                let chosen = current == Some(ix);
                div()
                    .id(ElementId::NamedInteger("emoji-tab".into(), ix as u64))
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .text_size(px(16.))
                    .cursor_pointer()
                    .opacity(if chosen { 1. } else { 0.55 })
                    .when(chosen, |tab| tab.bg(rgb(BLUE_WASH)))
                    .hover(|style| style.opacity(1.))
                    .tooltip(move |_, cx| Tip::view(name.into(), cx))
                    .on_click(cx.listener(move |picker, _, _, cx| {
                        picker.scroll.scroll_to_item(row, ScrollStrategy::Top);
                        cx.notify();
                    }))
                    .child(section.glyph)
            }))
    }

    fn render_footer(&self) -> impl IntoElement {
        let footer = div()
            .h(px(40.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(10.))
            .border_t_1()
            .border_color(rgb(LINE));
        match self.hovered {
            Some(emoji) => footer
                .child(div().text_size(px(22.)).child(emoji.as_str()))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(capitalized(emoji.name())),
                        )
                        .when_some(emoji.shortcode(), |text, code| {
                            text.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(INK_SOFT))
                                    .child(format!(":{code}:")),
                            )
                        }),
                ),
            None => footer.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child("Pick an emoji"),
            ),
        }
    }
}

impl Render for EmojiPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let opener = self.opener.clone();
        let grid = if self.rows.is_empty() {
            div()
                .h(px(GRID_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .text_color(rgb(INK_SOFT))
                .child("No emoji match that")
                .into_any_element()
        } else {
            uniform_list(
                "emoji-grid",
                self.rows.len(),
                cx.processor(Self::render_rows),
            )
            .track_scroll(&self.scroll)
            .h(px(GRID_HEIGHT))
            .px(px(8.))
            .into_any_element()
        };
        div()
            .id("emoji-picker")
            .occlude()
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(PAPER))
            .shadow_lg()
            .text_color(rgb(INK))
            .text_size(px(14.))
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.emit(PickerEvent::Dismissed);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down_out(cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                if !opener.get().contains(&event.position) {
                    cx.emit(PickerEvent::Dismissed);
                }
            }))
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(
                div().p(px(8.)).child(
                    div()
                        .h(px(32.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgb(FIELD))
                        .child(self.search.clone()),
                ),
            )
            .when(self.search.read(cx).text().is_empty(), |picker| {
                picker.child(self.render_tabs(cx))
            })
            .child(grid)
            .child(self.render_footer())
    }
}

impl Focusable for EmojiPicker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}

/// The rows to show for `query`: with none, the emoji used most and then
/// every category under a heading, each with a tab; otherwise the emoji
/// whose names start with it, then those that contain it.
fn arrange(query: &str, recent: &[String], for_reaction: bool) -> (Vec<Row>, Vec<Section>) {
    let offered =
        |emoji: &&'static Emoji| drawable(emoji) && (!for_reaction || is_reaction(emoji.as_str()));
    let mut rows = Vec::new();
    let mut sections = Vec::new();
    let mut add = |glyph, name: &'static str, emoji: Vec<&'static Emoji>| {
        sections.push(Section {
            row: rows.len(),
            glyph,
            name,
        });
        rows.push(Row::Heading(name.into()));
        for chunk in emoji.chunks(COLUMNS) {
            rows.push(Row::Emoji(chunk.to_vec()));
        }
    };
    if query.trim().is_empty() {
        let used: Vec<&'static Emoji> = recent
            .iter()
            .filter_map(|emoji| emojis::get(emoji))
            .filter(offered)
            .collect();
        if !used.is_empty() {
            add("🕘", "Frequently used", used);
        }
        for group in Group::iter() {
            let (glyph, name) = describe(group);
            add(glyph, name, group.emojis().filter(offered).collect());
        }
        return (rows, sections);
    }
    let found: Vec<&'static Emoji> = search(query).into_iter().filter(offered).collect();
    for chunk in found.chunks(COLUMNS) {
        rows.push(Row::Emoji(chunk.to_vec()));
    }
    (rows, sections)
}

/// A category's tab emoji and heading.
fn describe(group: Group) -> (&'static str, &'static str) {
    match group {
        Group::SmileysAndEmotion => ("😀", "Smileys & emotion"),
        Group::PeopleAndBody => ("👋", "People"),
        Group::AnimalsAndNature => ("🐻", "Animals & nature"),
        Group::FoodAndDrink => ("🍔", "Food & drink"),
        Group::TravelAndPlaces => ("🚗", "Travel & places"),
        Group::Activities => ("⚽", "Activities"),
        Group::Objects => ("💡", "Objects"),
        Group::Symbols => ("❤️", "Symbols"),
        Group::Flags => ("🏁", "Flags"),
    }
}

fn capitalized(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team_png_is_bounded_and_decoded() {
        let decode = |png: &str| {
            TeamEmoji {
                code: ":yak:".into(),
                png: png.into(),
            }
            .decode()
        };
        assert!(decode("bad").is_none());
        assert!(decode(&"A".repeat(22000)).is_none());
        let (code, _) = decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
        assert_eq!(code, ":yak:");
    }

    fn shown(rows: &[Row]) -> Vec<&'static str> {
        rows.iter()
            .flat_map(|row| match row {
                Row::Emoji(emoji) => emoji.iter().map(|emoji| emoji.as_str()).collect(),
                Row::Heading(_) | Row::Team(_) => Vec::new(),
            })
            .collect()
    }

    #[test]
    fn the_emoji_used_most_come_first_then_every_category() {
        let recent = vec![
            "🎉".to_string(),
            "👍".to_string(),
            "not an emoji".to_string(),
        ];
        let (rows, sections) = arrange("", &recent, false);
        let all = shown(&rows);
        assert_eq!(&all[..3], ["🎉", "👍", "😀"]);
        assert_eq!(sections.len(), 10);
        assert_eq!(sections[0].name, "Frequently used");
        assert!(matches!(rows[sections[1].row], Row::Heading(_)));
        assert!(all.len() > 1800);
        assert!(!all.contains(&"🫫"));
    }

    #[test]
    fn reactions_offer_only_what_the_server_takes() {
        let (rows, _) = arrange("", &[], true);
        let offered = shown(&rows);
        assert!(offered.iter().all(|emoji| is_reaction(emoji)));
        // Keycaps and boxed letters are emoji the server takes now.
        assert!(offered.contains(&"1️⃣") && offered.contains(&"ℹ️"));
        assert!(offered.len() > 1800);
    }

    #[test]
    fn searching_puts_names_that_start_with_it_first() {
        let (rows, sections) = arrange("pizz", &[], false);
        assert!(sections.is_empty());
        assert_eq!(shown(&rows).first(), Some(&"🍕"));
        let (rows, _) = arrange("thumbs up", &[], false);
        assert!(shown(&rows).contains(&"👍"));
        assert!(arrange("zzzzqqq", &[], false).0.is_empty());
    }
}
