//! Writes the emoji the app offers as JSON, for the chat in the browser
//! (web/src/lib/emoji-data.json), so its picker and `:name:` suggestions
//! offer the same emoji by the same names as the desktop app's:
//!
//! ```sh
//! cargo run -p yaklet --example emoji_data > web/src/lib/emoji-data.json
//! ```
//!
//! Run it again when the `emojis` crate is updated.

use emojis::{Group, UnicodeVersion};
use yaklet_protocol::is_reaction;

fn main() {
    // What most systems draw today, as the app assumes when it can't tell
    // (emoji::newest_emoji_for): a browser could be on any of them.
    let newest = UnicodeVersion::new(15, 1);
    let groups: Vec<serde_json::Value> = Group::iter()
        .map(|group| {
            let (glyph, name) = describe(group);
            serde_json::json!([glyph, name])
        })
        .collect();
    let mut emoji = Vec::new();
    for (index, group) in Group::iter().enumerate() {
        // Only those the server takes as reactions, which is all of them
        // today, so the one list does for the box and for reacting.
        let offered = group
            .emojis()
            .filter(|one| one.unicode_version() <= newest && is_reaction(one.as_str()));
        for one in offered {
            let codes: Vec<&str> = one.shortcodes().collect();
            // Glyph, name, shortcodes and category.
            emoji.push(serde_json::json!([
                one.as_str(),
                one.name(),
                codes.join(" "),
                index
            ]));
        }
    }
    let data = serde_json::json!({ "groups": groups, "emoji": emoji });
    println!("{data}");
}

/// A category's tab emoji and heading, as emoji_picker::describe.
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
