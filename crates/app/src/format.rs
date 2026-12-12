//! Formatting in messages, as people type it in Slack: `*bold*`,
//! `_italic_`, `~struck through~`, `` `code` ``, ```` ```a block of code``` ````,
//! `> a quote` at the start of a line, and `- ` or `* ` starting a line for
//! a list. The marks are hidden when a message is shown: [`format`] gives
//! the text to show, where each style goes in it, and where each byte of
//! the message as typed ended up, so mentions and links found in what was
//! typed, as the server finds them, can be drawn in what's shown.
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
    /// A block of code.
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
    /// Wider styles before narrower ones they hold, so that a quote's soft
    /// color doesn't cover the code in it.
    pub marks: Vec<(Range<usize>, Mark)>,
    /// For each byte offset into the message as typed, and its end, where
    /// that is in `text`. A hidden mark goes where what follows it does.
    /// An empty map means the offsets are unchanged.
    map: Vec<usize>,
}

impl Formatted {
    /// A message shown just as it was typed.
    pub fn plain(body: &str) -> Self {
        Formatted {
            text: body.to_string(),
            marks: Vec::new(),
            map: Vec::new(),
        }
    }

    /// Where `range` of the message as typed is in what's shown, if any of
    /// it is.
    pub fn shown(&self, range: Range<usize>) -> Option<Range<usize>> {
        if self.map.is_empty() {
            return (!range.is_empty() && range.end <= self.text.len()).then_some(range);
        }
        let start = *self.map.get(range.start)?;
        let end = *self.map.get(range.end)?;
        (start < end).then_some(start..end)
    }
}

/// What stands for `>` at the start of a quoted line.
const BAR: &str = "▎ ";
/// What stands for `- ` or `* ` at the start of a line in a list.
const BULLET: &str = "• ";

/// The text to show for a message typed as `body`, and how to style it.
pub fn format(body: &str) -> Formatted {
    if !has_marks(body) {
        return Formatted::plain(body);
    }
    let mut out = Formatted {
        map: vec![usize::MAX; body.len() + 1],
        ..Formatted::default()
    };
    let links = find_links(body);
    let mut rest = 0;
    // Blocks of code first: whatever is between two fences is kept as it
    // is, the line breaks just inside the fences aside.
    while let Some(open) = find_fence(body, rest, &links) {
        let Some(close) = find_fence(body, open + 3, &links) else {
            break;
        };
        lines(body, rest..open, &links, &mut out);
        let mut inside = open + 3..close;
        for newline in ["\r\n", "\n"] {
            if body[inside.clone()].starts_with(newline) {
                inside.start += newline.len();
                break;
            }
        }
        for newline in ["\r\n", "\n"] {
            if body[inside.clone()].ends_with(newline) {
                inside.end -= newline.len();
                break;
            }
        }
        let start = out.text.len();
        hide(&mut out, open..inside.start);
        copy(&mut out, body, inside.clone());
        hide(&mut out, inside.end..close + 3);
        if out.text.len() > start {
            out.marks.push((start..out.text.len(), Mark::Block));
        }
        rest = close + 3;
    }
    lines(body, rest..body.len(), &links, &mut out);
    // Each hidden byte goes where what follows it does.
    let end = out.text.len();
    let mut next = end;
    for slot in out.map.iter_mut().rev() {
        if *slot == usize::MAX {
            *slot = next;
        } else {
            next = *slot;
        }
    }
    out.map[body.len()] = end;
    out
}

/// A message as it's shown: formatted, unless that would leave nothing,
/// as only a pair of fences would, when it's shown as typed.
pub fn shown(body: &str) -> Formatted {
    let formatted = format(body);
    if formatted.text.trim().is_empty() && !body.trim().is_empty() {
        Formatted::plain(body)
    } else {
        formatted
    }
}

/// Whether `body` has anything that might be formatting, to skip the work
/// for most messages.
fn has_marks(body: &str) -> bool {
    body.contains(['*', '_', '~', '`', '>', '-', '\r'])
}

/// Notes that the message's `range` is hidden here, where the shown text
/// has got to.
fn hide(out: &mut Formatted, range: Range<usize>) {
    let at = out.text.len();
    for slot in &mut out.map[range] {
        *slot = at;
    }
}

/// Shows the message's `range` as it is.
fn copy(out: &mut Formatted, body: &str, range: Range<usize>) {
    let at = out.text.len();
    for (index, slot) in out.map[range.clone()].iter_mut().enumerate() {
        *slot = at + index;
    }
    out.text.push_str(&body[range]);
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

/// Formats the message's `range` line by line: quotes, lists, then the
/// marks within each line.
fn lines(body: &str, range: Range<usize>, links: &[Range<usize>], out: &mut Formatted) {
    let mut at = range.start;
    for line in body[range].split_inclusive('\n') {
        let start = at;
        at += line.len();
        // The line break, and a carriage return before it, apart.
        let ending = if line.ends_with("\r\n") {
            2
        } else {
            usize::from(line.ends_with('\n'))
        };
        let line = &line[..line.len() - ending];
        let quoted = line
            .strip_prefix("> ")
            .or_else(|| (line == ">").then_some(""));
        let listed = line.strip_prefix("- ").or_else(|| line.strip_prefix("* "));
        match (quoted, listed) {
            (Some(quote), _) => {
                let skipped = line.len() - quote.len();
                hide(out, start..start + skipped);
                let bar = out.text.len();
                out.text.push_str(BAR);
                out.marks.push((bar..out.text.len(), Mark::Bar));
                // The quote's soft color goes under the marks in it.
                let index = out.marks.len();
                let from = out.text.len();
                within(body, start + skipped..start + line.len(), links, out);
                out.marks.insert(index, (from..out.text.len(), Mark::Quote));
            }
            (None, Some(_)) => {
                hide(out, start..start + 2);
                out.text.push_str(BULLET);
                within(body, start + 2..start + line.len(), links, out);
            }
            (None, None) => within(body, start..start + line.len(), links, out),
        }
        if ending > 0 {
            let newline = start + line.len();
            hide(out, newline..newline + ending - 1);
            out.map[newline + ending - 1] = out.text.len();
            out.text.push('\n');
        }
    }
}

/// Formats one line of the message, its `range`: code first, as nothing
/// inside it is formatted, then bold, italic and struck-through text.
fn within(body: &str, range: Range<usize>, links: &[Range<usize>], out: &mut Formatted) {
    let offset = range.start;
    let line = &body[range];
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
        let mut exhausted = [false; 3];
        let mut from = 0;
        while let Some(open) = find_opening(line, from, mark, &in_code, &in_link) {
            // Doubled, as other apps write them.
            let width = if line[open + 1..].starts_with(mark) {
                2
            } else {
                1
            };
            let inner = open + width;
            // Once a width has no closer, later openings of that width
            // can't have one either. Avoid rescanning the same suffix.
            if exhausted[width] {
                from = inner;
                continue;
            }
            let Some(close) = find_closing(line, inner, mark, width, &in_code, &in_link) else {
                exhausted[width] = true;
                from = inner;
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
        let width = c.len_utf8();
        for inside in 1..width {
            shown_at[index + inside] = out.text.len() - base + inside;
        }
        out.text.push(c);
        index += width;
    }
    shown_at[line.len()] = out.text.len() - base;
    for (index, at) in shown_at.iter().enumerate().take(line.len()) {
        out.map[offset + index] = base + at;
    }
    let shown = |range: Range<usize>| base + shown_at[range.start]..base + shown_at[range.end];
    // Bold, italic and strike before code, so code inside them is still
    // drawn as code.
    for (open, close, style) in pairs {
        let range = shown(open.end..close.start);
        if !range.is_empty() {
            out.marks.push((range, style));
        }
    }
    for (_, inner) in &code {
        out.marks.push((shown(inner.clone()), Mark::Code));
    }
}

/// The next opening `mark` at or after `from`: the first of a run of them,
/// at the start of the line or after a space or punctuation, and before
/// something that isn't a space.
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
        let past = line[found..].trim_start_matches(mark);
        let after = past.chars().next();
        let opens = before.is_none_or(|c| c != mark && (c.is_whitespace() || is_punctuation(c)))
            && after.is_some_and(|c| !c.is_whitespace())
            && !in_code(found)
            && !in_link(found);
        if opens {
            return Some(found);
        }
        // Only the first of a run can open.
        at = line.len() - past.len();
    }
    None
}

/// The `mark` that closes a pair opened just before `from`, as many wide:
/// after something that isn't a space, and at the end of the line or before
/// a space or punctuation, but not more of the same marks.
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
            && after.is_none_or(|c| c != mark && (c.is_whitespace() || is_punctuation(c)))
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
/// takes the marks away again if it's already wrapped. Spaces at either end
/// of what's selected stay outside, as marks can't go round them. The text
/// and the range of what was selected, as it is now.
pub fn toggle(text: &str, range: Range<usize>, mark: &str) -> (String, Range<usize>) {
    let selected = &text[range.clone()];
    let start = range.start + (selected.len() - selected.trim_start().len());
    let end = (range.end - (selected.len() - selected.trim_end().len())).max(start);
    let range = start..end;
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

    proptest::proptest! {
        #[test]
        fn fuzzed_formatting_preserves_character_boundaries(
            parts in proptest::collection::vec(
                "(?s).{0,6}|[*_`~]{1,6}|> |- |\\r?\\n|https://x|@Ana|🎉", 0..45
            ),
            mark in "[*_~`]{1,2}",
            a: usize, b: usize,
        ) {
            let body = parts.concat();
            let formatted = shown(&body);
            for (range, _) in &formatted.marks {
                proptest::prop_assert!(formatted.text.get(range.clone()).is_some());
            }
            let mut previous = 0;
            let boundaries: Vec<_> = body.char_indices().map(|(at, _)| at)
                .chain(std::iter::once(body.len())).collect();
            for &at in &boundaries {
                let pos = formatted.map.get(at).copied().unwrap_or(at);
                proptest::prop_assert!(pos >= previous && formatted.text.is_char_boundary(pos));
                previous = pos;
            }
            let (a, b) = (boundaries[a % boundaries.len()], boundaries[b % boundaries.len()]);
            let range = a.min(b)..a.max(b);
            let (changed, selection) = toggle(&body, range.clone(), &mark);
            proptest::prop_assert_eq!(&changed[selection], body[range].trim());
        }
    }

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
    fn marks_inside_words_stay() {
        assert_eq!(styled("2**3**4").0, "2**3**4");
        assert_eq!(styled("2*3*4").0, "2*3*4");
        assert_eq!(styled("my__init__.py").0, "my__init__.py");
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
        // A link in a block stops at the fence.
        assert_eq!(
            styled("```https://x.com```"),
            (
                "https://x.com".to_string(),
                vec![("https://x.com".to_string(), Mark::Block)]
            )
        );
    }

    #[test]
    fn quotes_and_lists() {
        assert_eq!(
            styled("> Can you cover *Saturday*?\nYes\n- milk\n* eggs"),
            (
                "▎ Can you cover Saturday?\nYes\n• milk\n• eggs".to_string(),
                vec![
                    ("▎ ".to_string(), Mark::Bar),
                    ("Can you cover Saturday?".to_string(), Mark::Quote),
                    ("Saturday".to_string(), Mark::Bold),
                ]
            )
        );
        // Code in a quote is drawn after the quote, so it stays code.
        assert_eq!(
            styled("> run `cargo test`").1,
            vec![
                ("▎ ".to_string(), Mark::Bar),
                ("run cargo test".to_string(), Mark::Quote),
                ("cargo test".to_string(), Mark::Code),
            ]
        );
        // Only at the start of a line.
        assert_eq!(styled("a > b and c - d").1, vec![]);
    }

    #[test]
    fn windows_line_endings() {
        assert_eq!(
            styled("> quoted\r\n*bold*\r\n```\r\ncode\r\n```"),
            (
                "▎ quoted\nbold\ncode".to_string(),
                vec![
                    ("▎ ".to_string(), Mark::Bar),
                    ("quoted".to_string(), Mark::Quote),
                    ("bold".to_string(), Mark::Bold),
                    ("code".to_string(), Mark::Block),
                ]
            )
        );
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
    fn what_was_typed_maps_to_what_is_shown() {
        // A mention and a link found in the message as typed land on the
        // same words shown.
        let body = "@Ana *Lopez* see `code`https://x.com now";
        let formatted = format(body);
        let mention = 0.."@Ana".len();
        assert_eq!(&formatted.text[formatted.shown(mention).unwrap()], "@Ana");
        let link = find_links(body)[0].clone();
        assert_eq!(
            &formatted.text[formatted.shown(link).unwrap()],
            "https://x.com"
        );
        // Hidden marks alone show as nothing.
        assert_eq!(formatted.shown(5..6), None);
        // Through quotes, lists, blocks and characters wider than a byte.
        let body = "> hi @Bob\n- @Cara\n```\n@Dan\n```\n*café* @Éva";
        let formatted = format(body);
        for name in ["@Bob", "@Cara", "@Dan", "@Éva"] {
            let at = body.find(name).unwrap();
            let shown = formatted.shown(at..at + name.len()).unwrap();
            assert_eq!(&formatted.text[shown], name);
        }
    }

    #[test]
    fn marks_go_round_a_selection_and_come_off_again() {
        let (text, range) = toggle("make this bold", 5..9, "*");
        assert_eq!((text.as_str(), range.clone()), ("make *this* bold", 6..10));
        let (text, range) = toggle(&text, range, "*");
        assert_eq!((text.as_str(), range), ("make this bold", 5..9));
        // With nothing selected, a pair to type between.
        assert_eq!(toggle("ab", 1..1, "_"), ("a__b".to_string(), 2..2));
        // A space selected at either end stays outside.
        assert_eq!(toggle("make this bold", 4..10, "*").0, "make *this* bold");
    }
}
