//! Colors and the few shared controls. Matches the web app.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Div, FontFeatures, FontWeight, MouseButton, Pixels, Point, SharedString, Stateful, Svg,
    WindowControlArea, div, point, prelude::*, px, relative, rgb, svg,
};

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
pub const ON_BLUE_SOFT: u32 = 0xdbe7f8;
pub const CORAL: u32 = 0xb3261e;
pub const CORAL_WASH: u32 = 0xfdecea;

/// Background and letter colors for avatars, picked per person.
const AVATARS: [(u32, u32); 5] = [
    (0xe4eefc, 0x174a96),
    (0xdff3e8, 0x17603c),
    (0xfdecea, 0x9a2018),
    (0xf3e8fb, 0x5b2a86),
    (0xfdf0d5, 0x7a4b00),
];

/// The same person always gets the same avatar colors.
pub fn avatar_colors(user_id: &str) -> (u32, u32) {
    let sum: usize = user_id.bytes().map(usize::from).sum();
    AVATARS[sum % AVATARS.len()]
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
        .child(label.into())
}

/// A text-only button. The caller adds `on_click`.
pub fn link_button(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .text_color(rgb(BLUE))
        .cursor_pointer()
        .hover(|style| style.text_color(rgb(BLUE_DEEP)))
        .child(label.into())
}

/// A round badge with someone's initial, in their colors.
pub fn avatar(user_id: &str, name: &str, size: f32) -> Div {
    let (background, letter) = avatar_colors(user_id);
    let initial: String = name
        .chars()
        .next()
        .map(|first| first.to_uppercase().collect())
        .unwrap_or_else(|| "?".to_string());
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .bg(rgb(background))
        .text_color(rgb(letter))
        .text_size(px(size * 0.45))
        .font_weight(FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(initial)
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
        .bg(rgb(BLUE))
        .text_color(rgb(PAPER))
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
