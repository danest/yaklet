//! Formatting in messages, as people type it in Slack: `*bold*`,
//! `_italic_`, `~struck through~`, `` `code` ``, ```` ```a block of code``` ````,
//! `> a quote` at the start of a line, and `- ` or `* ` starting a line for
//! a list. The marks are hidden when a message is shown: [`format`] gives
//! the text to show and where each style goes in it.
//!
//! Nothing is formatted inside code, or inside a link, so an address with
//! underscores in it stays as it is.

use std::ops::Range;

use yaklet_protocol::find_links;

/// How a stretch of shown text is styled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Strike,
    /// Code within a line.
    Code,
    /// A block of code, on lines of its own.
    Block,
    /// A quoted line, after its bar.
    Quote,
    /// The bar a quoted line starts with.
    Bar,
}

/// A message as shown: its text without the formatting marks, and where
/// each style goes in it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Formatted {
    pub text: String,
    pub marks: Vec<(Range<usize>, Mark)>,
}

/// What stands for `>` at the start of a quoted line.
const BAR: &str = "▎ ";
/// What stands for `- ` or `* ` at the start of a line in a list.
const BULLET: &str = "• ";

/// The text to show for a message typed as `body`, and how to style it.
pub fn format(body: &str) -> Formatted {
    let mut out = Formatted::default();
    if !has_marks(body) {
        out.text = body.to_string();
        return out;
    }
    let links = find_links(body);
    let mut rest = 0;
    // Blocks of code first: whatever is between two fences is kept as it
    // is, the line breaks just inside the fences aside.
    while let Some(open) = find_fence(body, rest, &links) {
        let Some(close) = find_fence(body, open + 3, &links) else {
            break;
        };
        lines(&body[rest..open], rest, &links, &mut out);
        let inside = &body[open + 3..close];
        let inside = inside.strip_prefix('\n').unwrap_or(inside);
        let inside = inside.strip_suffix('\n').unwrap_or(inside);
        if !inside.is_empty() {
            let start = out.text.len();
            out.text.push_str(inside);
            out.marks.push((start..out.text.len(), Mark::Block));
        }
        rest = close + 3;
    }
    lines(&body[rest..], rest, &links, &mut out);
    out
}

/// Whether `body` has anything that might be formatting, to skip the work
/// for most messages.
fn has_marks(body: &str) -> bool {
    body.contains(['*', '_', '~', '`', '>', '-'])
}

/// Where the next ``` at or after `from` is, outside links.
fn find_fence(body: &str, from: usize, links: &[Range<usize>]) -> Option<usize> {
    let mut at = from;
    while let Some(offset) = body.get(at..)?.find("```") {
        let found = at + offset;
        if !links.iter().any(|link| link.contains(&found)) {
            return Some(found);
        }
        at = found + 3;
    }
    None
}

/// Formats `text`, which starts `offset` bytes into the message, line by
/// line: quotes, lists, then the marks within each line.
fn lines(text: &str, offset: usize, links: &[Range<usize>], out: &mut Formatted) {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let at = offset + start;
        start += line.len();
        let (line, newline) = match line.strip_suffix('\n') {
            Some(line) => (line, true),
            None => (line, false),
        };
        let quoted = line
            .strip_prefix("> ")
            .or_else(|| (line == ">").then_some(""));
        let listed = line.strip_prefix("- ").or_else(|| line.strip_prefix("* "));
        match (quoted, listed) {
            (Some(quote), _) => {
                let bar = out.text.len();
                out.text.push_str(BAR);
                out.marks.push((bar..out.text.len(), Mark::Bar));
                let from = out.text.len();
                let skipped = line.len() - quote.len();
                within(quote, at + skipped, links, out);
                out.marks.push((from..out.text.len(), Mark::Quote));
            }
            (None, Some(item)) => {
                out.text.push_str(BULLET);
                within(item, at + 2, links, out);
            }
            (None, None) => within(line, at, links, out),
        }
        if newline {
            out.text.push('\n');
        }
    }
}

/// Formats one line: code first, as nothing inside it is formatted, then
/// bold, italic and struck-through text around it.
fn within(line: &str, offset: usize, links: &[Range<usize>], out: &mut Formatted) {
    // Byte ranges, in the line, of each piece of code and its backticks.
    let mut code: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let mut from = 0;
    while let Some(open) = line[from..].find('`').map(|found| from + found) {
        let Some(close) = line[open + 1..].find('`').map(|found| open + 1 + found) else {
            break;
        };
        let linked = links.iter().any(|link| link.contains(&(offset + open)));
        if close > open + 1 && !linked {
            code.push((open..close + 1, open + 1..close));
        }
        from = close + 1;
    }
    let in_code = |at: usize| code.iter().any(|(whole, _)| whole.contains(&at));
    let in_link = |at: usize| links.iter().any(|link| link.contains(&(offset + at)));

    // Each pair of marks: where they are in the line and what they make.
    let mut pairs: Vec<(Range<usize>, Range<usize>, Mark)> = Vec::new();
    for (mark, style) in [('*', Mark::Bold), ('_', Mark::Italic), ('~', Mark::Strike)] {
        let mut from = 0;
        while let Some(open) = find_opening(line, from, mark, &in_code, &in_link) {
            // Doubled, as other apps write them.
            let width = if line[open + 1..].starts_with(mark) {
                2
            } else {
                1
            };
            let inner = open + width;
            let Some(close) = find_closing(line, inner, mark, width, &in_code, &in_link) else {
                from = open + width;
                continue;
            };
            pairs.push((open..inner, close..close + width, style));
            from = close + width;
        }
    }

    // What's hidden: backticks around code, and the marks of each pair.
    let mut hidden: Vec<Range<usize>> = code
        .iter()
        .flat_map(|(whole, inner)| [whole.start..inner.start, inner.end..whole.end])
        .chain(
            pairs
                .iter()
                .flat_map(|(open, close, _)| [open.clone(), close.clone()]),
        )
        .collect();
    hidden.sort_by_key(|range| range.start);

    // Copy what's shown, noting where each byte of the line lands.
    let base = out.text.len();
    let mut shown_at = vec![0; line.len() + 1];
    let mut next = hidden.iter().peekable();
    let mut index = 0;
    while index < line.len() {
        shown_at[index] = out.text.len() - base;
        if let Some(range) = next.peek()
            && range.start == index
        {
            for skipped in (*range).clone() {
                shown_at[skipped] = out.text.len() - base;
            }
            index = range.end;
            next.next();
            continue;
        }
        let c = line[index..].chars().next().unwrap_or_default();
        out.text.push(c);
        index += c.len_utf8();
    }
    shown_at[line.len()] = out.text.len() - base;
    let shown = |range: Range<usize>| base + shown_at[range.start]..base + shown_at[range.end];
    for (_, inner) in &code {
        out.marks.push((shown(inner.clone()), Mark::Code));
    }
    for (open, close, style) in pairs {
        let range = shown(open.end..close.start);
        if !range.is_empty() {
            out.marks.push((range, style));
        }
    }
}

/// The next opening `mark` at or after `from`: at the start of the line or
/// after a space or punctuation, and before something that isn't a space.
fn find_opening(
    line: &str,
    from: usize,
    mark: char,
    in_code: &impl Fn(usize) -> bool,
    in_link: &impl Fn(usize) -> bool,
) -> Option<usize> {
    let mut at = from;
    while let Some(found) = line.get(at..)?.find(mark).map(|offset| at + offset) {
        let before = line[..found].chars().next_back();
        let after = line[found..].trim_start_matches(mark).chars().next();
        let opens = before.is_none_or(|c| c.is_whitespace() || is_punctuation(c))
            && after.is_some_and(|c| !c.is_whitespace())
            && !in_code(found)
            && !in_link(found);
        if opens {
            return Some(found);
        }
        at = found + mark.len_utf8();
    }
    None
}

/// The `mark` that closes a pair opened just before `from`, as many wide:
/// after something that isn't a space, and at the end of the line or before
/// a space or punctuation.
fn find_closing(
    line: &str,
    from: usize,
    mark: char,
    width: usize,
    in_code: &impl Fn(usize) -> bool,
    in_link: &impl Fn(usize) -> bool,
) -> Option<usize> {
    let marks: String = std::iter::repeat_n(mark, width).collect();
    let mut at = from;
    while let Some(found) = line.get(at..)?.find(&marks).map(|offset| at + offset) {
        let before = line[..found].chars().next_back();
        let after = line[found + width..].chars().next();
        let closes = found > from
            && before.is_some_and(|c| !c.is_whitespace())
            && after.is_none_or(|c| c.is_whitespace() || is_punctuation(c))
            && !in_code(found)
            && !in_link(found);
        if closes {
            return Some(found);
        }
        at = found + width;
    }
    None
}

fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation() || matches!(c, '“' | '”' | '‘' | '’' | '…' | '—' | '–')
}

/// Wraps `range` of `text` in `mark` on both sides, as ⌘B does for `*`, or
/// takes the marks away again if it's already wrapped. The text and the
/// range of what was selected, as it is now.
pub fn toggle(text: &str, range: Range<usize>, mark: &str) -> (String, Range<usize>) {
    let before = &text[..range.start];
    let after = &text[range.end..];
    if before.ends_with(mark) && after.starts_with(mark) {
        let start = range.start - mark.len();
        let changed = format!(
            "{}{}{}",
            &before[..start],
            &text[range.clone()],
            &after[mark.len()..]
        );
        return (changed, start..range.end - mark.len());
    }
    let changed = format!("{before}{mark}{}{mark}{after}", &text[range.clone()]);
    (changed, range.start + mark.len()..range.end + mark.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styled(body: &str) -> (String, Vec<(String, Mark)>) {
        let formatted = format(body);
        let marks = formatted
            .marks
            .iter()
            .map(|(range, mark)| (formatted.text[range.clone()].to_string(), *mark))
            .collect();
        (formatted.text, marks)
    }

    #[test]
    fn plain_text_is_left_alone() {
        assert_eq!(styled("hello there"), ("hello there".to_string(), vec![]));
        assert_eq!(
            styled("2*3 = 6, snake_case_name, a - b"),
            ("2*3 = 6, snake_case_name, a - b".to_string(), vec![])
        );
    }

    #[test]
    fn bold_italic_and_struck_through() {
        assert_eq!(
            styled("This is *really* _very_ ~not~ fine."),
            (
                "This is really very not fine.".to_string(),
                vec![
                    ("really".to_string(), Mark::Bold),
                    ("very".to_string(), Mark::Italic),
                    ("not".to_string(), Mark::Strike),
                ]
            )
        );
        // Doubled, as other apps write them, and nested.
        assert_eq!(
            styled("**big** ~~gone~~ *very _much_ so*"),
            (
                "big gone very much so".to_string(),
                vec![
                    ("big".to_string(), Mark::Bold),
                    ("very much so".to_string(), Mark::Bold),
                    ("much".to_string(), Mark::Italic),
                    ("gone".to_string(), Mark::Strike),
                ]
            )
        );
        // Marks need something next to them, and don't span lines.
        assert_eq!(styled("a * b * c").1, vec![]);
        assert_eq!(styled("*not\nbold*").1, vec![]);
        assert_eq!(styled("**").1, vec![]);
    }

    #[test]
    fn code_is_kept_as_it_is() {
        assert_eq!(
            styled("Run `cargo test --all` and `*not bold*`."),
            (
                "Run cargo test --all and *not bold*.".to_string(),
                vec![
                    ("cargo test --all".to_string(), Mark::Code),
                    ("*not bold*".to_string(), Mark::Code),
                ]
            )
        );
        assert_eq!(
            styled("Here:\n```\nfn main() {\n    *x = 1;\n}\n```\nDone"),
            (
                "Here:\nfn main() {\n    *x = 1;\n}\nDone".to_string(),
                vec![("fn main() {\n    *x = 1;\n}".to_string(), Mark::Block)]
            )
        );
        // A fence left open is only text.
        assert_eq!(styled("```just this").0, "```just this");
    }

    #[test]
    fn quotes_and_lists() {
        assert_eq!(
            styled("> Can you cover *Saturday*?\nYes\n- milk\n* eggs"),
            (
                "▎ Can you cover Saturday?\nYes\n• milk\n• eggs".to_string(),
                vec![
                    ("▎ ".to_string(), Mark::Bar),
                    ("Saturday".to_string(), Mark::Bold),
                    ("Can you cover Saturday?".to_string(), Mark::Quote),
                ]
            )
        );
        // Only at the start of a line.
        assert_eq!(styled("a > b and c - d").1, vec![]);
    }

    #[test]
    fn links_keep_their_underscores() {
        let body = "See https://example.com/a_b_c/*x* and _this_";
        assert_eq!(
            styled(body),
            (
                "See https://example.com/a_b_c/*x* and this".to_string(),
                vec![("this".to_string(), Mark::Italic)]
            )
        );
    }

    #[test]
    fn marks_go_round_a_selection_and_come_off_again() {
        let (text, range) = toggle("make this bold", 5..9, "*");
        assert_eq!((text.as_str(), range.clone()), ("make *this* bold", 6..10));
        let (text, range) = toggle(&text, range, "*");
        assert_eq!((text.as_str(), range), ("make this bold", 5..9));
        // With nothing selected, a pair to type between.
        assert_eq!(toggle("ab", 1..1, "_"), ("a__b".to_string(), 2..2));
    }
}
