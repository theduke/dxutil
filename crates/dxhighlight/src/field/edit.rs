//! Changes of a text, without the element that shows it.
use crate::TextEdit;
use std::ops::Range;

const INDENT: &str = "  ";
const TAB: usize = 4;

/// Text to put in, and what is marked then.
#[derive(Debug, PartialEq)]
pub(super) struct Typed {
    pub range: Range<usize>,
    pub text: String,
    pub then: Range<usize>,
}

impl Typed {
    /// With the caret behind the new text.
    pub fn new(range: Range<usize>, text: String) -> Self {
        let end = range.start + text.len();
        Self {
            range,
            text,
            then: end..end,
        }
    }

    pub fn apply(&self, text: &str) -> String {
        let mut text = text.to_owned();
        text.replace_range(self.range.clone(), &self.text);
        text
    }
}

/// The one change that leads from one text to the other.
pub(super) fn change(old: &str, new: &str) -> TextEdit {
    let same = |(a, b): &(u8, u8)| a == b;
    let mut start = old.bytes().zip(new.bytes()).take_while(same).count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let (old_rest, new_rest) = (&old[start..], &new[start..]);
    let ends = old_rest.bytes().rev().zip(new_rest.bytes().rev());
    let mut end = ends.take_while(same).count();
    while !old_rest.is_char_boundary(old_rest.len() - end)
        || !new_rest.is_char_boundary(new_rest.len() - end)
    {
        end -= 1;
    }
    TextEdit {
        range: start..old.len() - end,
        replacement: new_rest[..new_rest.len() - end].to_owned(),
    }
}

fn line_start(text: &str, byte: usize) -> usize {
    text[..byte].rfind('\n').map_or(0, |at| at + 1)
}

/// Tab: spaces at the caret, or all marked lines further in.
pub(super) fn indent(text: &str, marked: Range<usize>) -> Typed {
    if !text[marked.clone()].contains('\n') {
        return Typed::new(marked, INDENT.to_owned());
    }
    shift(text, marked, |line| {
        if line.is_empty() {
            String::new()
        } else {
            format!("{INDENT}{line}")
        }
    })
}

/// Shift+Tab: all marked lines further out. `None` if they are at the edge.
pub(super) fn outdent(text: &str, marked: Range<usize>) -> Option<Typed> {
    let one_line = !text[marked.clone()].contains('\n');
    let out = |line: &str| {
        let line = line
            .strip_prefix('\t')
            .or_else(|| line.strip_prefix(INDENT))
            .or_else(|| line.strip_prefix(' '))
            .unwrap_or(line);
        line.to_owned()
    };
    let mut typed = shift(text, marked.clone(), out);
    let gone = typed.range.len() - typed.text.len();
    if gone == 0 {
        return None;
    }
    if one_line {
        let back = |byte: usize| byte.saturating_sub(gone).max(typed.range.start);
        typed.then = back(marked.start)..back(marked.end);
    }
    Some(typed)
}

fn shift(text: &str, marked: Range<usize>, each: impl Fn(&str) -> String) -> Typed {
    let start = line_start(text, marked.start);
    // A line of which nothing is marked does not belong to it.
    let last = match marked.end > marked.start && text[..marked.end].ends_with('\n') {
        true => marked.end - 1,
        false => marked.end,
    };
    let end = text[last..].find('\n').map_or(text.len(), |at| last + at);
    let lines: Vec<String> = text[start..end].split('\n').map(each).collect();
    let text = lines.join("\n");
    let then = start..start + text.len();
    Typed {
        range: start..end,
        text,
        then,
    }
}

/// Enter in an indented line starts the next one at the same place. `None` where a plain line
/// end does.
pub(super) fn new_line(text: &str, marked: Range<usize>) -> Option<Typed> {
    let line = &text[line_start(text, marked.start)..marked.start];
    let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
    (!indent.is_empty()).then(|| Typed::new(marked, format!("\n{indent}")))
}

/// How many cells of a font with equal widths a text takes, from the start of a line.
pub(super) fn cells(text: &str) -> usize {
    text.chars().fold(0, |cells, char| match char {
        '\t' => (cells / TAB + 1) * TAB,
        // East Asian letters and most signs. Too wide does no harm, too narrow does.
        char if char as u32 >= 0x1100 => cells + 2,
        _ => cells + 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_change_leads_from_text_to_text() {
        for (old, new, range, replacement) in [
            ("abc", "abXc", 2..2, "X"),
            ("aaa", "aa", 2..3, ""),
            ("é", "è", 0..2, "è"),
            ("x€y", "x₭y", 1..4, "₭"),
            ("same", "same", 4..4, ""),
            ("", "new", 0..0, "new"),
        ] {
            let edit = change(old, new);
            assert_eq!(
                (&edit.range, edit.replacement.as_str()),
                (&range, replacement)
            );
            let mut text = old.to_owned();
            text.replace_range(edit.range, &edit.replacement);
            assert_eq!(text, new);
        }
    }

    #[test]
    fn tab_and_enter_keep_the_shape() {
        // The text before and after, with | at the ends of the marked part.
        fn check(before: &str, typed: impl Fn(&str, Range<usize>) -> Option<Typed>, after: &str) {
            let start = before.find('|').unwrap();
            let end = before.rfind('|').unwrap();
            let text = before.replace('|', "");
            let marked = start..if end == start { end } else { end - 1 };
            let typed = typed(&text, marked).unwrap();
            let mut text = typed.apply(&text);
            text.insert(typed.then.end, '|');
            if !typed.then.is_empty() {
                text.insert(typed.then.start, '|');
            }
            assert_eq!(text, after, "{before:?}");
        }
        let tab = |text: &str, marked| Some(indent(text, marked));
        check("a|b", tab, "a  |b");
        check("a|\n\nb|", tab, "|  a\n\n  b|");
        // The last line is not marked.
        check("|a\n|b", tab, "|  a|\nb");
        check("  a|b", outdent, "a|b");
        check(" | a", outdent, "|a");
        check("|\ta\n b|\n c", outdent, "|a\nb|\n c");
        check("x\n  a|b", new_line, "x\n  a\n  |b");
        assert_eq!(outdent("a", 0..1), None);
        assert_eq!(new_line("a", 1..1), None);
    }

    #[test]
    fn cells_count_tabs_and_wide_letters() {
        for (text, expected) in [("ab", 2), ("\ta", 5), ("abc\td", 5), ("日本", 4), ("é", 1)] {
            assert_eq!(cells(text), expected, "{text:?}");
        }
    }
}
