//! What a list of choices shows for a text, free of drawing.
use dioxus::prelude::Key;

use crate::parts::{Hue, Icon};

/// One thing to choose.
#[derive(Clone, Debug, PartialEq)]
pub struct PickOption<T> {
    pub value: T,
    pub label: String,
    /// A second line.
    pub detail: Option<String>,
    pub icon: Option<Icon>,
    /// A dot of this colour, or the colour of the icon.
    pub hue: Option<Hue>,
    /// Short text at the end of the row, such as a count or a shortcut.
    pub end: Option<String>,
    /// The heading above it. Groups come in the order in which they first appear.
    pub group: Option<String>,
    /// The id of its [`PickSection`].
    pub section: Option<String>,
    /// More words that find it.
    pub words: String,
    /// Why it cannot be chosen. It takes the place of the second line.
    pub reason: Option<String>,
}

impl<T> PickOption<T> {
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            detail: None,
            icon: None,
            hue: None,
            end: None,
            group: None,
            section: None,
            words: String::new(),
            reason: None,
        }
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    #[must_use]
    pub fn hue(mut self, hue: Hue) -> Self {
        self.hue = Some(hue);
        self
    }

    #[must_use]
    pub fn end(mut self, end: impl Into<String>) -> Self {
        self.end = Some(end.into());
        self
    }

    #[must_use]
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    #[must_use]
    pub fn section(mut self, section: impl Into<String>) -> Self {
        self.section = Some(section.into());
        self
    }

    #[must_use]
    pub fn words(mut self, words: impl Into<String>) -> Self {
        self.words = words.into();
        self
    }

    #[must_use]
    pub fn blocked(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

/// A part of the options, as an entry of the rail beside them. The Tab key goes through them.
#[derive(Clone, Debug, PartialEq)]
pub struct PickSection {
    pub id: String,
    pub label: String,
    pub icon: Icon,
}

impl PickSection {
    pub fn new(id: impl Into<String>, label: impl Into<String>, icon: Icon) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon,
        }
    }
}

/// A line of the open list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Heading(String),
    /// The index of an option.
    Option(usize),
    /// Makes a new thing out of the text.
    Create,
}

impl Line {
    pub(super) fn can_be_active(&self) -> bool {
        !matches!(self, Self::Heading(_))
    }
}

/// What decides which lines there are.
pub(super) struct Wanted<'a> {
    pub(super) query: &'a str,
    pub(super) section: Option<&'a str>,
    /// Off if the owner has searched already.
    pub(super) filter: bool,
    pub(super) create: bool,
}

pub(super) fn lines<T>(options: &[PickOption<T>], wanted: &Wanted<'_>) -> Vec<Line> {
    let query = wanted.query.trim().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut groups: Vec<Option<&str>> = vec![None];
    let mut found = Vec::new();
    for (index, option) in options.iter().enumerate() {
        if wanted.section.is_some() && option.section.as_deref() != wanted.section {
            continue;
        }
        let rank = if wanted.filter && !words.is_empty() {
            match rank(option, &query, &words) {
                Some(rank) => rank,
                None => continue,
            }
        } else {
            0
        };
        let group = option.group.as_deref();
        let group = groups
            .iter()
            .position(|known| *known == group)
            .unwrap_or_else(|| {
                groups.push(group);
                groups.len() - 1
            });
        found.push((group, rank, index));
    }
    found.sort();
    let mut lines = Vec::with_capacity(found.len() + groups.len());
    let mut last = 0;
    for (group, _, index) in found {
        if group != last {
            last = group;
            lines.push(Line::Heading(groups[group].unwrap_or_default().into()));
        }
        lines.push(Line::Option(index));
    }
    let known = || {
        options
            .iter()
            .any(|option| option.label.to_lowercase() == query)
    };
    if wanted.create && !query.is_empty() && !known() {
        lines.push(Line::Create);
    }
    lines
}

/// How well an option fits, 0 is best. All words must be somewhere in it.
fn rank<T>(option: &PickOption<T>, query: &str, words: &[&str]) -> Option<u8> {
    let label = option.label.to_lowercase();
    if label.starts_with(query) {
        return Some(0);
    }
    let starts = |word: &&str| {
        label
            .split(|letter: char| !letter.is_alphanumeric())
            .any(|part| part.starts_with(*word))
    };
    if words.iter().all(starts) {
        return Some(1);
    }
    if words.iter().all(|word| label.contains(word)) {
        return Some(2);
    }
    let rest = format!(
        "{label} {} {} {}",
        option.detail.as_deref().unwrap_or_default(),
        option.group.as_deref().unwrap_or_default(),
        option.words
    )
    .to_lowercase();
    words.iter().all(|word| rest.contains(word)).then_some(3)
}

/// The line that `key` leads to, around both ends for single steps.
pub(super) fn step(lines: &[Line], from: Option<usize>, key: &Key) -> Option<usize> {
    let places: Vec<usize> = (0..lines.len())
        .filter(|place| lines[*place].can_be_active())
        .collect();
    let last = places.len().checked_sub(1)?;
    let at = from.and_then(|from| places.iter().position(|place| *place == from));
    let next = match (key, at) {
        (Key::ArrowDown, Some(at)) if at < last => at + 1,
        (Key::ArrowDown | Key::Home, _) => 0,
        (Key::ArrowUp, Some(at)) if at > 0 => at - 1,
        (Key::ArrowUp | Key::End, _) => last,
        (Key::PageDown, at) => (at.unwrap_or(0) + 8).min(last),
        (Key::PageUp, at) => at.unwrap_or(0).saturating_sub(8),
        _ => return None,
    };
    Some(places[next])
}

/// The section after `current` in the round "all, then each of them".
pub(super) fn next_section(
    sections: &[PickSection],
    current: Option<&str>,
    back: bool,
) -> Option<String> {
    let count = sections.len() + 1;
    let at = current
        .and_then(|current| sections.iter().position(|section| section.id == current))
        .map_or(0, |index| index + 1);
    let next = if back { at + count - 1 } else { at + 1 } % count;
    next.checked_sub(1).map(|index| sections[index].id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(options: &[PickOption<u8>], query: &str, create: bool) -> Vec<String> {
        let wanted = Wanted {
            query,
            section: None,
            filter: true,
            create,
        };
        lines(options, &wanted)
            .into_iter()
            .map(|line| match line {
                Line::Heading(text) => format!("# {text}"),
                Line::Option(index) => options[index].label.clone(),
                Line::Create => "+".into(),
            })
            .collect()
    }

    #[test]
    fn the_best_match_comes_first_within_its_group() {
        let options = [
            PickOption::new(1, "Django").group("Web"),
            PickOption::new(2, "Hugo").group("Web").words("static site"),
            PickOption::new(3, "Go"),
            PickOption::new(4, "Let it Go").group("Web"),
        ];
        for (query, create, expected) in [
            ("", true, vec!["Go", "# Web", "Django", "Hugo", "Let it Go"]),
            (
                "go",
                true,
                vec!["Go", "# Web", "Let it Go", "Django", "Hugo"],
            ),
            ("site static", false, vec!["# Web", "Hugo"]),
            ("web dj", false, vec!["# Web", "Django"]),
            ("rust", true, vec!["+"]),
            ("rust", false, vec![]),
        ] {
            assert_eq!(shown(&options, query, create), expected, "{query:?}");
        }
    }

    #[test]
    fn keys_skip_headings_and_go_around() {
        let lines = [
            Line::Heading("A".into()),
            Line::Option(0),
            Line::Heading("B".into()),
            Line::Option(1),
            Line::Create,
        ];
        for (from, key, expected) in [
            (None, Key::ArrowDown, Some(1)),
            (Some(1), Key::ArrowDown, Some(3)),
            (Some(4), Key::ArrowDown, Some(1)),
            (Some(1), Key::ArrowUp, Some(4)),
            (Some(1), Key::PageDown, Some(4)),
            (Some(3), Key::Enter, None),
        ] {
            assert_eq!(step(&lines, from, &key), expected, "{from:?} {key}");
        }
        assert_eq!(step(&[], None, &Key::ArrowDown), None);
    }
}
