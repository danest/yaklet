//! Colors and the few shared controls. Matches the web app.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyView, App, Context, Div, ElementId, FontFeatures, FontWeight, MouseButton, Pixels, Point,
    SharedString, Stateful, Svg, Window, WindowControlArea, div, point, prelude::*, px, relative,
    rgba, svg,
};

pub mod appearance;
pub use appearance::rgb;

pub const GROUND: u32 = 0xeef2f7;
pub const PAPER: u32 = 0xffffff;
pub const INK: u32 = 0x172b4d;
pub const INK_SOFT: u32 = 0x51607a;
pub const LINE: u32 = 0xe6ebf2;
pub const FIELD: u32 = 0x8492a8;
pub const BLUE: u32 = 0x1f5fbf;
pub const BLUE_DEEP: u32 = 0x174a96;
pub const BLUE_PRESSED: u32 = 0x123c7a;
pub const BLUE_TINT: u32 = 0xf3f7fd;
pub const BLUE_WASH: u32 = 0xe4eefc;
pub const SIDEBAR: u32 = 0xeef2f7;
pub const SIDEBAR_HOVER: u32 = 0xe2e8f1;
pub const SIDEBAR_PRESSED: u32 = 0xd8e0ec;
/// Selected text: blue at 20%, as RGBA for `rgba()`.
pub const SELECTION: u32 = 0x1f5fbf33;

/// Height of the blue bar along the top, which is also the window's title bar.
pub const TITLE_BAR_HEIGHT: f32 = 38.;
/// Where macOS draws the close, minimize and zoom buttons: vertically centred
/// in the title bar (the buttons are 14px tall).
pub fn traffic_lights() -> Point<Pixels> {
    point(px(12.), px((TITLE_BAR_HEIGHT - 14.) / 2.))
}
/// Room to leave on the left of the title bar for those buttons.
const TRAFFIC_LIGHTS_WIDTH: f32 = 84.;

/// Body leading. gpui defaults to 1.618, which is far too loose for UI text.
pub const LEADING: f32 = 1.43;
/// Leading for headings, which want to sit tighter than body text.
pub const LEADING_TIGHT: f32 = 1.2;

/// The bar along the top: yaklet blue, or deep orange in a development build
/// so it is never mistaken for the real app.
pub const BAR: u32 = if cfg!(debug_assertions) {
    0xc2560c
} else {
    BLUE
};
/// Quieter text on the bar.
pub const ON_BAR_SOFT: u32 = if cfg!(debug_assertions) {
    0xfde3cf
} else {
    0xdbe7f8
};
pub const CORAL: u32 = 0xb3261e;
pub const CORAL_WASH: u32 = 0xfdecea;
/// What's public, as the web app's mint: a published page's link.
pub const MINT: u32 = 0x17603c;
/// A message that mentions you: its background, under the mouse, and the
/// bar down its left side.
pub const MENTION_WASH: u32 = 0xfff8e6;
pub const MENTION_WASH_HOVER: u32 = 0xfff1d1;
pub const MENTION_BAR: u32 = 0xe2a112;
/// The dot on the picture of someone who has the app open.
pub const ONLINE: u32 = 0x2e9e52;
/// Code in a message, and behind it.
pub const CODE_INK: u32 = 0xb4235a;
pub const CODE_WASH: u32 = 0xf1f3f7;
/// A message a search result opened at, for a moment.
pub const LIT_WASH: u32 = 0xfdefc0;
/// Your name where a message mentions you.
pub const MENTION_YOU: u32 = 0x6e4300;
pub const MENTION_YOU_WASH: u32 = 0xfde3a7;

/// The colors of default profile pictures, each a strong and a pale shade.
/// A picture is a strong figure on the pale shade, or the other way round,
/// so these make 22 pictures. Keep in step with web/src/components/Avatar.tsx.
const AVATAR_COLORS: [(u32, u32); 11] = [
    (0x1f5fbf, 0xe4eefc), // blue
    (0x2a86c9, 0xe2f1fb), // sky
    (0x12806f, 0xdcf2ee), // teal
    (0x2e8540, 0xe1f3e5), // green
    (0xb77a06, 0xfbf0d4), // amber
    (0xc75a1c, 0xfce9dd), // orange
    (0xc03a32, 0xfbe4e2), // red
    (0xb8366f, 0xfae3ee), // pink
    (0x6d45b8, 0xece6fa), // purple
    (0x4f2d6b, 0xf0e9f5), // plum
    (0x4a5872, 0xe8ecf2), // slate
];

/// Someone's default picture: background and figure colors. Picked from a
/// hash of their user id, so they get the same one everywhere, on the web
/// too.
pub fn avatar_colors(user_id: &str) -> (u32, u32) {
    // 32-bit FNV-1a: tiny, and easy to match in TypeScript.
    let hash = user_id.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    let pick = hash as usize % (AVATAR_COLORS.len() * 2);
    let (strong, pale) = AVATAR_COLORS[pick / 2];
    if pick.is_multiple_of(2) {
        (pale, strong)
    } else {
        (strong, pale)
    }
}

/// A small dark label shown while pointing at something, such as who
/// reacted with an emoji.
pub struct Tip(SharedString);

impl Tip {
    pub fn view(text: SharedString, cx: &mut App) -> AnyView {
        cx.new(|_| Tip(text)).into()
    }
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(280.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(rgba(0x0b1220ee))
            .text_color(gpui::rgb(PAPER))
            .text_size(px(12.))
            .line_height(relative(LEADING_TIGHT))
            .child(self.0.clone())
    }
}

/// A solid blue button. The caller adds `on_click`.
pub fn primary_button(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(34.))
        .px(px(14.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .bg(rgb(BLUE))
        .text_color(rgb(PAPER))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|style| style.bg(rgb(BLUE_DEEP)))
        .active(|style| style.bg(rgb(BLUE_PRESSED)))
        // Cut short, rather than out of the button, where it's given less
        // room than it needs.
        .child(div().min_w_0().truncate().child(label.into()))
}

/// A text-only button. The caller adds `on_click`.
pub fn link_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .text_color(rgb(BLUE))
        .cursor_pointer()
        .hover(|style| style.text_color(rgb(BLUE_DEEP)))
        // Fainter the moment it's pressed, not only once it's let go: in
        // whatever colour it's given (a red Remove stays red).
        .active(|style| style.opacity(0.65))
        .child(label.into())
}

/// Someone's default profile picture: a figure on a rounded square, in their
/// colors.
pub fn avatar(user_id: &str, size: f32) -> Div {
    let (background, figure) = avatar_colors(user_id);
    div()
        .size(px(size))
        .flex_none()
        // Matches the corners the figure is clipped to in person.svg.
        .rounded(px(size * 0.26))
        .bg(rgb(background))
        .child(icon("person", size).text_color(rgb(figure)))
}

/// An agent's default picture: its kind's logo on that kind's color, or
/// for a kind the app doesn't know, a sparkle where a person has a figure,
/// in colors from its id as theirs are.
pub fn agent_avatar(user_id: &str, runtime: &str, size: f32) -> Div {
    let tile = div()
        .size(px(size))
        .flex_none()
        .rounded(px(size * 0.26))
        .flex()
        .items_center()
        .justify_center();
    match agent_logo(runtime) {
        Some((logo, background, mark)) => tile
            .bg(rgb(background))
            .child(icon(logo, size * 0.6).text_color(rgb(mark))),
        None => {
            let (background, figure) = avatar_colors(user_id);
            tile.bg(rgb(background))
                .child(icon("agent", size).text_color(rgb(figure)))
        }
    }
}

/// A kind of agent's logo, in `assets.rs`, and the colors it's drawn in:
/// the tile's, then the mark's.
fn agent_logo(runtime: &str) -> Option<(&'static str, u32, u32)> {
    Some(match runtime {
        "claude-code" => ("logo-claude-code", 0xd97757, 0xffffff),
        "codex" => ("logo-codex", 0x0d0d0d, 0xffffff),
        "opencode" => ("logo-opencode", 0xf1eeea, 0x211e1e),
        "gemini" => ("logo-gemini", 0x3186ff, 0xffffff),
        "goose" => ("logo-goose", 0x101010, 0xffffff),
        _ => return None,
    })
}

/// Fixed-width digits, so times line up and don't shift as they change.
pub fn tabular_digits() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_string(), 1)]))
}

/// A heading: tight leading, so a two-line title doesn't drift apart.
pub fn heading_text(size: f32) -> Div {
    div()
        .text_size(px(size))
        .line_height(relative(LEADING_TIGHT))
        .font_weight(FontWeight::BOLD)
}

/// One of the icons in `assets.rs`, drawn in the current text color.
pub fn icon(name: &'static str, size: f32) -> Svg {
    svg()
        .path(SharedString::from(format!("icons/{name}.svg")))
        .size(px(size))
        .flex_none()
}

/// The blue bar along the top of the window. It stands in for the macOS title
/// bar, so it moves the window when dragged and zooms it on a double-click,
/// and leaves room on the left for the window buttons.
///
/// `moving` remembers a press until the pointer moves, as Zed's title bar
/// does, so that clicks and double-clicks still reach the bar.
pub fn title_bar(moving: &Rc<Cell<bool>>) -> Stateful<Div> {
    let (press, release, outside, drag) = (
        moving.clone(),
        moving.clone(),
        moving.clone(),
        moving.clone(),
    );
    div()
        .id("title-bar")
        .window_control_area(WindowControlArea::Drag)
        .h(px(TITLE_BAR_HEIGHT))
        .flex_none()
        .pl(px(TRAFFIC_LIGHTS_WIDTH))
        .pr(px(16.))
        .flex()
        .items_center()
        .bg(if appearance::resolved() == appearance::Appearance::Light {
            gpui::rgb(BAR)
        } else {
            rgb(GROUND)
        })
        .text_color(gpui::rgb(PAPER))
        .on_mouse_down(MouseButton::Left, move |_, _, _| press.set(true))
        .on_mouse_up(MouseButton::Left, move |_, _, _| release.set(false))
        .on_mouse_down_out(move |_, _, _| outside.set(false))
        .on_mouse_move(move |_, window, _| {
            if drag.replace(false) {
                window.start_window_move();
            }
        })
        .on_click(|event, window, _| {
            if event.click_count() == 2 {
                window.titlebar_double_click();
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The web app must pick the same colors; these are what
    /// web/src/components/Avatar.tsx gives for the same ids.
    #[test]
    fn avatar_colors_match_the_web_app() {
        assert_eq!(avatar_colors("maya"), (0xb8366f, 0xfae3ee));
        assert_eq!(avatar_colors("jon"), (0xfbe4e2, 0xc03a32));
        assert_eq!(avatar_colors("priya"), (0xe2f1fb, 0x2a86c9));
    }
}
