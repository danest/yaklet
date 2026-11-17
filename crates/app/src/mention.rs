//! People by name: typing `@an` suggests Ana, and choosing her puts `@Ana `
//! in the box. The server finds mentions by name (see
//! [`yaklet_protocol::find_mentions`]), so the text is all a message needs.

use std::ops::Range;

use yaklet_protocol::MAX_NAME_CHARS;

/// Most people suggested at once.
pub const MAX_SUGGESTIONS: usize = 8;

/// A name being typed just before `cursor`, from an `@` at the start of a
/// word. The range covers the `@` and what follows it, which may be
/// nothing yet, and may have spaces, as names do.
pub fn typing_mention(text: &str, cursor: usize) -> Option<(Range<usize>, &str)> {
    let before = text.get(..cursor)?;
    let at = before.rfind('@')?;
    let typed = &before[at + 1..];
    let starts_word = before[..at]
        .chars()
        .next_back()
        .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
    let plausible = typed.chars().count() <= MAX_NAME_CHARS
        && !typed.starts_with(char::is_whitespace)
        && !typed.contains(['\n', '\r', '\t']);
    (starts_word && plausible).then_some((at..cursor, typed))
}

/// Of `people`, as (user id, name), those whose name starts with `typed`,
/// then those with a later word that does, ignoring case. Each lot is in
/// order of name.
pub fn suggestions<'a>(typed: &str, people: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let typed = typed.to_lowercase();
    let mut found: Vec<(bool, String, &'a str, &'a str)> = people
        .iter()
        .filter_map(|&(id, name)| {
            let lower = name.to_lowercase();
            if lower.starts_with(&typed) {
                Some((true, lower, id, name))
            } else if lower
                .split_whitespace()
                .skip(1)
                .any(|word| word.starts_with(&typed))
            {
                Some((false, lower, id, name))
            } else {
                None
            }
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.truncate(MAX_SUGGESTIONS);
    found
        .into_iter()
        .map(|(_, _, id, name)| (id, name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_recognised_as_they_are_typed() {
        assert_eq!(typing_mention("hi @an", 6), Some((3..6, "an")));
        assert_eq!(typing_mention("@", 1), Some((0..1, "")));
        assert_eq!(typing_mention("(@ana lo", 8), Some((1..8, "ana lo")));
        // Mid-word, in an email address, or after a space.
        assert_eq!(typing_mention("ana@bob", 7), None);
        assert_eq!(typing_mention("hi @ ana", 8), None);
        assert_eq!(typing_mention("hi @ana\nok", 10), None);
        assert_eq!(typing_mention("no at sign", 10), None);
        let long = format!("@{}", "a".repeat(MAX_NAME_CHARS + 1));
        assert_eq!(typing_mention(&long, long.len()), None);
    }

    #[test]
    fn suggestions_put_names_that_start_with_it_first() {
        let people = [
            ("u1", "Cara"),
            ("u2", "Ana Lopez"),
            ("u3", "Bob Anders"),
            ("u4", "ana"),
        ];
        assert_eq!(
            suggestions("an", &people),
            [("u4", "ana"), ("u2", "Ana Lopez"), ("u3", "Bob Anders")]
        );
        assert_eq!(suggestions("ANA L", &people), [("u2", "Ana Lopez")]);
        assert_eq!(suggestions("lop", &people), [("u2", "Ana Lopez")]);
        assert!(suggestions("ana x", &people).is_empty());
        // Nothing typed yet: everyone, by name.
        assert_eq!(suggestions("", &people).len(), 4);
        assert_eq!(suggestions("", &people)[0], ("u4", "ana"));
    }
}
