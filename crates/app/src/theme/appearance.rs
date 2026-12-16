use super::*;
use gpui::WindowAppearance;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
    Tokyo,
}
impl Appearance {
    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            "tokyo" => Self::Tokyo,
            _ => Self::System,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Tokyo => "tokyo",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::Tokyo => "Tokyo Night",
        }
    }
    fn resolve(self, dark: bool) -> Self {
        match self {
            Self::System if dark => Self::Dark,
            Self::System => Self::Light,
            x => x,
        }
    }
    fn next(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::Tokyo,
            Self::Tokyo => Self::System,
        }
    }
}
// GPUI builds the element tree on the UI thread. Share a single preference
// between windows, including sign-in, search and off-screen inputs.
thread_local! {
 static CHOICE:Cell<Appearance>=const {Cell::new(Appearance::System)};
 static DARK:Cell<bool>=const {Cell::new(false)};
}
fn path() -> Option<std::path::PathBuf> {
    Some(
        dirs::config_dir()?
            .join("yaklet")
            .join(if cfg!(debug_assertions) {
                "dev-appearance"
            } else {
                "appearance"
            }),
    )
}
pub fn initialize(cx: &App) {
    CHOICE.set(
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|s| Appearance::parse(&s))
            .unwrap_or_default(),
    );
    system(cx.window_appearance());
}
pub fn system(mode: WindowAppearance) {
    DARK.set(matches!(
        mode,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    ))
}
pub fn current() -> Appearance {
    CHOICE.get()
}
pub fn change(value: Appearance, cx: &mut App) {
    CHOICE.set(value);
    if let Some(p) = path() {
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        let _ = std::fs::write(p, value.key());
    }
    cx.refresh_windows();
}
pub fn picker() -> Stateful<Div> {
    div()
        .id("appearance")
        .flex()
        .items_center()
        .gap_1()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| change(current().next(), cx))
        .tooltip(|_, cx| Tip::view("Appearance · click to cycle".into(), cx))
        .child("◐")
        .child(current().label())
}
pub fn resolved() -> Appearance {
    current().resolve(DARK.get())
}
fn color(value: u32, mode: Appearance) -> u32 {
    let night = mode == Appearance::Tokyo;
    if mode == Appearance::Light {
        return match value {
            GROUND => 0xf7f7f9,
            INK => 0x242529,
            INK_SOFT => 0x5c606b,
            LINE => 0xe6e7ea,
            BLUE => 0x4756bc,
            BLUE_DEEP => 0x3848a8,
            SIDEBAR_HOVER => 0xededf1,
            SIDEBAR_PRESSED | BLUE_WASH => 0xe6e7ed,
            _ => value,
        };
    }
    match value {
        GROUND => {
            if night {
                0x16161e
            } else {
                0x18191c
            }
        }
        PAPER => {
            if night {
                0x1a1b26
            } else {
                0x202125
            }
        }
        INK => {
            if night {
                0xc0caf5
            } else {
                0xf1f1f4
            }
        }
        INK_SOFT => {
            if night {
                0xa9b1d6
            } else {
                0xb3b4be
            }
        }
        LINE => {
            if night {
                0x292e42
            } else {
                0x34353b
            }
        }
        FIELD => 0x939bc3,
        BLUE => {
            if night {
                0x7aa2f7
            } else {
                0xa9b5ff
            }
        }
        BLUE_DEEP | BLUE_PRESSED => {
            if night {
                0xbb9af7
            } else {
                0xcbd3ff
            }
        }
        SIDEBAR_HOVER | BLUE_TINT | CODE_WASH => {
            if night {
                0x24283b
            } else {
                0x2b2d39
            }
        }
        SIDEBAR_PRESSED | BLUE_WASH => {
            if night {
                0x283457
            } else {
                0x323751
            }
        }
        CORAL | CODE_INK => 0xf7768e,
        CORAL_WASH => 0x492731,
        MINT | ONLINE => 0x9ece6a,
        MENTION_WASH | LIT_WASH => 0x403420,
        MENTION_WASH_HOVER | MENTION_YOU_WASH => 0x503d24,
        MENTION_YOU | MENTION_BAR => 0xffd685,
        _ => value,
    }
}
pub fn rgb(value: u32) -> gpui::Rgba {
    gpui::rgb(color(value, resolved()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_palette() {
        for mode in [
            Appearance::Light,
            Appearance::Dark,
            Appearance::Tokyo,
            Appearance::System,
        ] {
            assert_eq!(Appearance::parse(mode.key()), mode);
            assert_eq!(mode.next().next().next().next(), mode);
        }
        assert_eq!(Appearance::System.resolve(true), Appearance::Dark);
        assert_eq!(Appearance::parse("bogus").resolve(false), Appearance::Light);
        assert_eq!(color(PAPER, Appearance::Tokyo), 0x1a1b26);
        assert_eq!(color(INK, Appearance::Dark), 0xf1f1f4);
    }
}
