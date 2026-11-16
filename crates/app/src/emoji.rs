//! Emoji by name: `:tada:` becomes 🎉 as it's typed, and suggestions show
//! while a name is part-way typed. Names are GitHub's, as Slack and most
//! chat apps use.

use std::ops::Range;

use emojis::Emoji;
use unicode_segmentation::UnicodeSegmentation;

/// Most suggestions shown at once.
pub const MAX_SUGGESTIONS: usize = 8;

/// Whether the Mac can draw `emoji`. Newer ones come out as a box with a
/// question mark until the system's emoji font catches up; Unicode 15.1's
/// are in macOS 14.4 and later.
pub fn drawable(emoji: &Emoji) -> bool {
    emoji.unicode_version() <= emojis::UnicodeVersion::new(15, 1)
}

/// A name being typed just before `cursor`: from a `:` at the start of a
/// word, at least two letters long. The range covers the `:` and the name.
pub fn typing_name(text: &str, cursor: usize) -> Option<(Range<usize>, &str)> {
    let before = text.get(..cursor)?;
    let colon = before.rfind(':')?;
    let name = &before[colon + 1..];
    let starts_word = before[..colon]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace);
    let plausible = name.len() >= 2
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'));
    (starts_word && plausible).then_some((colon..cursor, name))
}

/// A complete `:name:` just before `cursor` that names an emoji, with the
/// range it covers.
pub fn typed_shortcode(text: &str, cursor: usize) -> Option<(Range<usize>, &'static Emoji)> {
    let before = text.get(..cursor)?;
    let without_last = before.strip_suffix(':')?;
    let (range, name) = typing_name(without_last, without_last.len())?;
    let emoji = emojis::get_by_shortcode(&name.to_ascii_lowercase())?;
    Some((range.start..cursor, emoji))
}

/// Every emoji the Mac can draw whose shortcode or name starts with `query`,
/// then those that contain it, ignoring case. "thumbs up", "thumbsup" and
/// "+1" all find 👍; "germany" finds 🇩🇪.
pub fn search(query: &str) -> Vec<&'static Emoji> {
    let query = query.trim().to_lowercase().replace(' ', "_");
    if query.is_empty() {
        return Vec::new();
    }
    let mut starting = Vec::new();
    let mut containing = Vec::new();
    for emoji in emojis::iter().filter(|emoji| drawable(emoji)) {
        let name = emoji.name().to_lowercase().replace(' ', "_");
        if emoji.shortcodes().any(|code| code.starts_with(&query)) || name.starts_with(&query) {
            starting.push(emoji);
        } else if emoji.shortcodes().any(|code| code.contains(&query)) || name.contains(&query) {
            containing.push(emoji);
        }
    }
    starting.extend(containing);
    starting
}

/// The first few of [`search`], for suggestions while a `:name` is typed.
pub fn suggestions(query: &str) -> Vec<&'static Emoji> {
    let mut found = search(query);
    found.truncate(MAX_SUGGESTIONS);
    found
}

/// How many emoji `text` is, when it's nothing but a few of them, to show
/// them big. `None` for anything with other text in it.
pub fn only_emoji(text: &str) -> Option<usize> {
    let mut count = 0;
    for grapheme in text.graphemes(true) {
        if grapheme.trim().is_empty() {
            continue;
        }
        // Plain digits and symbols like # are emoji only with a keycap.
        if grapheme.is_ascii() || emojis::get(grapheme).is_none() {
            return None;
        }
        count += 1;
    }
    (count > 0).then_some(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_recognised_as_they_are_typed() {
        assert_eq!(typing_name("hi :ta", 6), Some((3..6, "ta")));
        assert_eq!(typing_name(":thumbsup", 9), Some((0..9, "thumbsup")));
        // Too short, mid-word, or not a name.
        assert_eq!(typing_name("hi :t", 5), None);
        assert_eq!(typing_name("at 10:30", 8), None);
        assert_eq!(typing_name("see https://x", 13), None);
        assert_eq!(typing_name("hi :ta da", 9), None);
    }

    #[test]
    fn a_finished_name_becomes_its_emoji() {
        let (range, emoji) = typed_shortcode("party :tada:", 12).unwrap();
        assert_eq!(range, 6..12);
        assert_eq!(emoji.as_str(), "🎉");
        assert!(typed_shortcode("party :nonsense:", 16).is_none());
        assert!(typed_shortcode("10:30:", 6).is_none());
    }

    #[test]
    fn suggestions_put_names_that_start_with_it_first() {
        let found = suggestions("thumbs");
        assert!(found.iter().any(|emoji| emoji.as_str() == "👍"));
        assert!(found.len() <= MAX_SUGGESTIONS);
        let pizza = suggestions("pizz");
        assert_eq!(pizza.first().map(|emoji| emoji.as_str()), Some("🍕"));
    }

    #[test]
    fn search_ignores_case_and_spaces() {
        assert!(search("germany").iter().any(|emoji| emoji.as_str() == "🇩🇪"));
        assert!(
            search("Thumbs Up")
                .iter()
                .any(|emoji| emoji.as_str() == "👍")
        );
        assert!(search("   ").is_empty());
    }

    #[test]
    fn emoji_too_new_for_the_mac_are_left_out() {
        assert!(drawable(emojis::get("🫠").unwrap()));
        assert!(!drawable(emojis::get("🫫").unwrap()));
        assert!(suggestions("cracking").is_empty());
    }

    #[test]
    fn messages_of_just_emoji_are_counted() {
        assert_eq!(only_emoji("🎉"), Some(1));
        assert_eq!(only_emoji(" 👍🏽 ❤️ "), Some(2));
        assert_eq!(only_emoji("🎉 yay"), None);
        assert_eq!(only_emoji("1"), None);
        assert_eq!(only_emoji(""), None);
    }
}
