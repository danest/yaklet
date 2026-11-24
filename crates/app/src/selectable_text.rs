//! Selecting text across messages with the mouse, for copying.
//!
//! gpui's text elements can't be selected. [`SelectableText`] draws a
//! message's text with the selected part highlighted and notes in
//! [`Painted`] where it went, as each message row does for itself, so a
//! press or drag anywhere over the messages can be turned into a [`Spot`].
//! The chat view keeps the selection, as two spots.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, CursorStyle, DispatchPhase, Element, ElementId, FontStyle, FontWeight,
    GlobalElementId, HighlightStyle, Hitbox, HitboxBehavior, Hsla, InspectorElementId, LayoutId,
    MouseMoveEvent, Pixels, Point, SharedString, StrikethroughStyle, StyledText, TextLayout,
    TextRun, TextStyle, UnderlineStyle, Window, px,
};

use crate::format::Mark;

/// The font code is shown in.
const MONOSPACE: &str = "Menlo";
use unicode_segmentation::UnicodeSegmentation;

/// A place in a channel's messages, between two characters. Spots sort in
/// reading order, since message ids grow down the channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    pub message_id: i64,
    pub at: At,
}

/// Where in a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum At {
    /// Before its name line (and the day above it, if any).
    Top,
    /// A byte offset into its text.
    Text(usize),
    /// After its text and images.
    End,
}

impl Spot {
    pub fn new(message_id: i64, at: At) -> Self {
        Self { message_id, at }
    }
}

/// Where each message on screen was drawn, refilled every frame.
#[derive(Default)]
pub struct Painted {
    rows: Vec<(i64, Bounds<Pixels>)>,
    texts: HashMap<i64, PaintedText>,
}

struct PaintedText {
    layout: TextLayout,
    /// The part of it in sight: a folded message's text runs on, unseen,
    /// under its fold, and nothing there can be clicked.
    visible: Bounds<Pixels>,
    /// Each link's place in the text and the address it opens.
    links: Rc<Vec<(Range<usize>, String)>>,
}

impl Painted {
    pub fn clear(&mut self) {
        self.rows.clear();
        self.texts.clear();
    }

    pub fn add_row(&mut self, message_id: i64, bounds: Bounds<Pixels>) {
        self.rows.push((message_id, bounds));
    }

    /// The spot nearest `position`: above every message is the top of the
    /// first, below them all the end of the last.
    pub fn spot_at(&self, position: Point<Pixels>) -> Option<Spot> {
        let mut rows = self.rows.clone();
        rows.sort_by(|a, b| a.1.top().partial_cmp(&b.1.top()).unwrap_or(Ordering::Equal));
        let &(first, first_bounds) = rows.first()?;
        if position.y < first_bounds.top() {
            return Some(Spot::new(first, At::Top));
        }
        for &(message_id, bounds) in &rows {
            if position.y < bounds.bottom() {
                return Some(Spot::new(message_id, self.at(message_id, bounds, position)));
            }
        }
        let &(last, _) = rows.last()?;
        Some(Spot::new(last, At::End))
    }

    /// The address of the link right under `position`, if there is one.
    pub fn link_at(&self, position: Point<Pixels>) -> Option<String> {
        self.texts.values().find_map(|text| {
            if !text.visible.contains(&position) {
                return None;
            }
            link_under(&text.layout, &text.links, position).map(|(_, url)| url.clone())
        })
    }

    fn at(&self, message_id: i64, row: Bounds<Pixels>, position: Point<Pixels>) -> At {
        let Some(text) = self.texts.get(&message_id) else {
            // Only images: the name line is the top half, near enough.
            return if position.y < row.center().y {
                At::Top
            } else {
                At::End
            };
        };
        let bounds = text.layout.bounds();
        if position.y < bounds.top() {
            At::Top
        } else if position.y > bounds.bottom().min(text.visible.bottom()) {
            At::End
        } else {
            At::Text(
                text.layout
                    .index_for_position(position)
                    .unwrap_or_else(|nearest| nearest),
            )
        }
    }
}

/// The link whose characters are under `position`: not just near it, so
/// the space after a link doesn't open it.
fn link_under<'a>(
    layout: &TextLayout,
    links: &'a [(Range<usize>, String)],
    position: Point<Pixels>,
) -> Option<&'a (Range<usize>, String)> {
    let index = layout.index_for_position(position).ok()?;
    links.iter().find(|(range, _)| range.contains(&index))
}

/// Colors for a message's text.
#[derive(Clone, Copy)]
pub struct TextColors {
    pub selection: Hsla,
    pub link: Hsla,
    /// Someone's name where they're mentioned, and behind it.
    pub mention: Hsla,
    pub mention_wash: Hsla,
    /// Yours.
    pub you: Hsla,
    pub you_wash: Hsla,
    /// A note after the text, such as "(edited)", and quoted lines.
    pub soft: Hsla,
    /// Code, and behind it.
    pub code: Hsla,
    pub code_wash: Hsla,
    /// The bar a quoted line starts with.
    pub bar: Hsla,
}

type HoverListener = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;

/// A message's text, with links, mentions and the `selected` part
/// highlighted.
pub struct SelectableText {
    text: SharedString,
    /// How formatting styles it: these may overlap, unlike `highlights`.
    marks: Vec<(Range<usize>, HighlightStyle)>,
    /// What's code, in a monospace font.
    code: Vec<Range<usize>>,
    /// Links, mentions and the selection, over the formatting.
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    /// Laid out with all of those, once the text style is known.
    styled: StyledText,
    message_id: i64,
    links: Rc<Vec<(Range<usize>, String)>>,
    /// The start of the link drawn underlined, as the mouse is over it.
    hovered_link: Option<usize>,
    on_hover: HoverListener,
    painted: Rc<RefCell<Painted>>,
}

impl SelectableText {
    /// `suffix` follows the text in a quieter color, and can't be
    /// selected. `links` are byte ranges of the text with the address each
    /// opens. `mentions` are byte ranges of names mentioned, each with
    /// whether it's you. `on_hover` hears the start of the link the mouse
    /// moves onto, or `None` as it leaves one, to underline it.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        text: impl Into<SharedString>,
        marks: &[(Range<usize>, Mark)],
        suffix: Option<&str>,
        selected: Option<Range<usize>>,
        links: Vec<(Range<usize>, String)>,
        mentions: Vec<(Range<usize>, bool)>,
        hovered_link: Option<usize>,
        colors: TextColors,
        message_id: i64,
        painted: Rc<RefCell<Painted>>,
        on_hover: impl Fn(Option<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        let text = text.into();
        let usable = |range: &Range<usize>| {
            !range.is_empty()
                && range.end <= text.len()
                && text.is_char_boundary(range.start)
                && text.is_char_boundary(range.end)
        };
        let selected = selected.filter(usable);
        let links: Vec<_> = links
            .into_iter()
            .filter(|(range, _)| usable(range))
            .collect();
        let mentions: Vec<_> = mentions
            .into_iter()
            .filter(|(range, _)| usable(range))
            .collect();

        // Cut the text wherever a link, a mention or the selection starts
        // or ends, and style each piece for whichever it's in.
        let mut cuts: Vec<usize> = links
            .iter()
            .flat_map(|(range, _)| [range.start, range.end])
            .chain(
                mentions
                    .iter()
                    .flat_map(|(range, _)| [range.start, range.end]),
            )
            .chain(selected.iter().flat_map(|range| [range.start, range.end]))
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        let highlights = cuts.windows(2).filter_map(|cut| {
            let piece = cut[0]..cut[1];
            let link = links
                .iter()
                .find(|(range, _)| range.start <= piece.start && piece.end <= range.end);
            let mention = mentions
                .iter()
                .find(|(range, _)| range.start <= piece.start && piece.end <= range.end)
                .map(|(_, you)| *you);
            let in_selection = selected
                .as_ref()
                .is_some_and(|range| range.start <= piece.start && piece.end <= range.end);
            if link.is_none() && mention.is_none() && !in_selection {
                return None;
            }
            let underlined = link.is_some_and(|(range, _)| Some(range.start) == hovered_link);
            let (mention_color, mention_wash) = match mention {
                Some(true) => (Some(colors.you), Some(colors.you_wash)),
                Some(false) => (Some(colors.mention), Some(colors.mention_wash)),
                None => (None, None),
            };
            Some((
                piece,
                HighlightStyle {
                    color: link.map(|_| colors.link).or(mention_color),
                    font_weight: mention.map(|_| FontWeight::SEMIBOLD),
                    underline: underlined.then(|| UnderlineStyle {
                        color: Some(colors.link),
                        thickness: px(1.),
                        wavy: false,
                    }),
                    background_color: if in_selection {
                        Some(colors.selection)
                    } else {
                        mention_wash
                    },
                    ..Default::default()
                },
            ))
        });
        let mut highlights: Vec<_> = highlights.collect();
        let code: Vec<Range<usize>> = marks
            .iter()
            .filter(|(range, mark)| matches!(mark, Mark::Code | Mark::Block) && usable(range))
            .map(|(range, _)| range.clone())
            .collect();
        let marks: Vec<(Range<usize>, HighlightStyle)> = marks
            .iter()
            .filter(|(range, _)| usable(range))
            .map(|(range, mark)| {
                let style = match mark {
                    Mark::Bold => HighlightStyle {
                        font_weight: Some(FontWeight::BOLD),
                        ..Default::default()
                    },
                    Mark::Italic => HighlightStyle {
                        font_style: Some(FontStyle::Italic),
                        ..Default::default()
                    },
                    Mark::Strike => HighlightStyle {
                        strikethrough: Some(StrikethroughStyle {
                            thickness: px(1.),
                            color: None,
                        }),
                        ..Default::default()
                    },
                    Mark::Code => HighlightStyle {
                        color: Some(colors.code),
                        background_color: Some(colors.code_wash),
                        ..Default::default()
                    },
                    Mark::Block => HighlightStyle {
                        background_color: Some(colors.code_wash),
                        ..Default::default()
                    },
                    Mark::Quote => HighlightStyle {
                        color: Some(colors.soft),
                        ..Default::default()
                    },
                    Mark::Bar => HighlightStyle {
                        color: Some(colors.bar),
                        font_weight: Some(FontWeight::BOLD),
                        ..Default::default()
                    },
                };
                (range.clone(), style)
            })
            .collect();
        // Selecting stops where the text does (see `TextSelection::covers`),
        // so the suffix is never copied.
        let text = match suffix {
            Some(suffix) => {
                highlights.push((
                    text.len()..text.len() + suffix.len(),
                    HighlightStyle {
                        color: Some(colors.soft),
                        ..Default::default()
                    },
                ));
                SharedString::from(format!("{text}{suffix}"))
            }
            None => text,
        };
        Self {
            styled: StyledText::new(text.clone()),
            text,
            marks,
            code,
            highlights,
            message_id,
            links: Rc::new(links),
            hovered_link,
            on_hover: Rc::new(on_hover),
            painted,
        }
    }
}

impl Element for SelectableText {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let runs = runs(
            &self.text,
            &window.text_style(),
            &self.marks,
            &self.code,
            &self.highlights,
        );
        self.styled = StyledText::new(self.text.clone()).with_runs(runs);
        self.styled.request_layout(id, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.styled
            .prepaint(id, inspector_id, bounds, request_layout, window, cx);
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.styled.paint(
            id,
            inspector_id,
            bounds,
            request_layout,
            &mut (),
            window,
            cx,
        );
        // Laid out and placed by now, so it can map points to offsets.
        let layout = self.styled.layout().clone();
        let over_link = hitbox.is_hovered(window)
            && link_under(&layout, &self.links, window.mouse_position()).is_some();
        window.set_cursor_style(
            if over_link {
                CursorStyle::PointingHand
            } else {
                CursorStyle::IBeam
            },
            hitbox,
        );

        // Tell the view as the mouse moves onto or off a link, so it's
        // underlined while pointed at.
        if !self.links.is_empty() {
            let hitbox = hitbox.clone();
            let links = self.links.clone();
            let layout = layout.clone();
            let shown = self.hovered_link;
            let on_hover = self.on_hover.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let now = hitbox
                    .is_hovered(window)
                    .then(|| link_under(&layout, &links, event.position))
                    .flatten()
                    .map(|(range, _)| range.start);
                if now != shown {
                    on_hover(now, window, cx);
                }
            });
        }

        self.painted.borrow_mut().texts.insert(
            self.message_id,
            PaintedText {
                layout,
                visible: window.content_mask().bounds.intersect(&bounds),
                links: self.links.clone(),
            },
        );
    }
}

/// How each piece of `text` is drawn: in `base`, with the formatting's
/// `marks`, code in a monospace font, and `highlights` over them all.
fn runs(
    text: &str,
    base: &TextStyle,
    marks: &[(Range<usize>, HighlightStyle)],
    code: &[Range<usize>],
    highlights: &[(Range<usize>, HighlightStyle)],
) -> Vec<TextRun> {
    let mut cuts: Vec<usize> = marks
        .iter()
        .chain(highlights)
        .map(|(range, _)| range)
        .chain(code)
        .flat_map(|range| [range.start, range.end])
        .chain([0, text.len()])
        .filter(|cut| *cut <= text.len() && text.is_char_boundary(*cut))
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let covers = |range: &Range<usize>, piece: &Range<usize>| {
        range.start <= piece.start && piece.end <= range.end
    };
    cuts.windows(2)
        .map(|cut| {
            let piece = cut[0]..cut[1];
            let mut style = base.clone();
            if code.iter().any(|range| covers(range, &piece)) {
                style.font_family = MONOSPACE.into();
            }
            for (_, highlight) in marks
                .iter()
                .chain(highlights)
                .filter(|(range, _)| covers(range, &piece))
            {
                style = style.highlight(*highlight);
            }
            style.to_run(piece.len())
        })
        .collect()
}

/// The word around byte offset `index`, as a double-click selects it. Between
/// words it is the run of spaces or the punctuation there.
pub fn word_at(text: &str, index: usize) -> Range<usize> {
    let mut last = 0..0;
    for (start, word) in text.split_word_bound_indices() {
        let range = start..start + word.len();
        if range.contains(&index) {
            return range;
        }
        last = range;
    }
    // At the very end: the last word.
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_picks_the_word() {
        let text = "Call Ana at 555-0100, ok?";
        assert_eq!(&text[word_at(text, 0)], "Call");
        assert_eq!(&text[word_at(text, 6)], "Ana");
        assert_eq!(&text[word_at(text, 4)], " ");
        assert_eq!(&text[word_at(text, text.len())], "?");
        let accented = "café crème";
        assert_eq!(&accented[word_at(accented, 2)], "café");
        assert_eq!(word_at("", 0), 0..0);
    }

    #[test]
    fn spots_sort_in_reading_order() {
        let mut spots = vec![
            Spot::new(2, At::Text(0)),
            Spot::new(1, At::End),
            Spot::new(2, At::Top),
            Spot::new(1, At::Text(5)),
            Spot::new(1, At::Top),
        ];
        spots.sort();
        assert_eq!(
            spots,
            [
                Spot::new(1, At::Top),
                Spot::new(1, At::Text(5)),
                Spot::new(1, At::End),
                Spot::new(2, At::Top),
                Spot::new(2, At::Text(0)),
            ]
        );
    }
}
