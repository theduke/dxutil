//! What a menu holds, and which row a key goes to.
use dioxus::prelude::*;

use super::super::{FileRules, Icon};
use dioxus::html::FileData;

/// One row of a menu that does something.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuAction {
    pub(super) key: String,
    pub(super) label: String,
    pub(super) detail: Option<String>,
    pub(super) icon: Option<Icon>,
    pub(super) shortcut: Option<String>,
    pub(super) check: Option<Check>,
    pub(super) danger: bool,
    pub(super) disabled: bool,
    pub(super) keep_open: bool,
    pub(super) to: Option<NavigationTarget>,
    pub(super) run: Option<Callback<()>>,
    pub(super) beside: Option<Callback<()>>,
    pub(super) explain: Option<Callback<()>>,
    pub(super) files: Option<(FileRules, Callback<Vec<FileData>>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Check {
    /// One of any number.
    Box(bool),
    /// One of a group.
    Radio(bool),
}

impl Check {
    pub(super) fn is_on(self) -> bool {
        matches!(self, Self::Box(true) | Self::Radio(true))
    }
}

impl MenuAction {
    pub fn new(label: impl Into<String>, run: Callback<()>) -> Self {
        Self {
            run: Some(run),
            ..Self::blank(label.into())
        }
    }

    /// A row that is a link.
    pub fn link(label: impl Into<String>, to: impl Into<NavigationTarget>) -> Self {
        Self {
            to: Some(to.into()),
            ..Self::blank(label.into())
        }
    }

    /// A row that lets the reader choose files. The menu closes once they are chosen.
    pub fn files(
        label: impl Into<String>,
        rules: FileRules,
        on_files: Callback<Vec<FileData>>,
    ) -> Self {
        Self {
            files: Some((rules, on_files)),
            ..Self::blank(label.into())
        }
    }

    fn blank(label: String) -> Self {
        Self {
            key: label.clone(),
            label,
            detail: None,
            icon: None,
            shortcut: None,
            check: None,
            danger: false,
            disabled: false,
            keep_open: false,
            to: None,
            run: None,
            beside: None,
            explain: None,
            files: None,
        }
    }

    /// Tells it from another row with the same label.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }

    /// What a link does besides, for example to note where it leads.
    pub fn run(mut self, run: Callback<()>) -> Self {
        self.run = Some(run);
        self
    }

    /// What a click or Enter with Ctrl or Cmd does instead, such as opening the target beside
    /// the page.
    pub fn beside(mut self, open: Callback<()>) -> Self {
        self.beside = Some(open);
        self
    }

    /// A second line below the label.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The keys that do the same, as text. The menu only shows them.
    pub fn shortcut(mut self, keys: impl Into<String>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    /// A setting that is on or off.
    pub fn checked(mut self, on: bool) -> Self {
        self.check = Some(Check::Box(on));
        self
    }

    /// One of several settings that exclude each other.
    pub fn radio(mut self, on: bool) -> Self {
        self.check = Some(Check::Radio(on));
        self
    }

    /// Destroys something.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Cannot run now. The reason is shown as the second line.
    pub fn disabled(mut self, reason: Option<String>) -> Self {
        self.disabled = true;
        self.detail = reason.or(self.detail);
        self
    }

    /// After [`Self::disabled`]: picking the row says more about the reason.
    pub fn explain(mut self, explain: Callback<()>) -> Self {
        self.explain = Some(explain);
        self
    }

    /// The menu stays open after it, for a setting.
    pub fn keep_open(mut self) -> Self {
        self.keep_open = true;
        self
    }
}

/// One entry of a menu.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuItem {
    Action(MenuAction),
    /// The heading of the rows after it.
    Group(String),
    Separator,
    Submenu(Submenu),
    /// Anything else, with its own keys and focus. Reached with Tab.
    Custom(Element),
}

/// A row that opens more rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Submenu {
    pub(super) key: String,
    pub(super) label: String,
    pub(super) detail: Option<String>,
    pub(super) icon: Option<Icon>,
    pub(super) disabled: bool,
    pub(super) items: Vec<MenuItem>,
}

impl Submenu {
    pub fn new(label: impl Into<String>, items: Vec<MenuItem>) -> Self {
        let label = label.into();
        Self {
            key: label.clone(),
            label,
            detail: None,
            icon: None,
            disabled: false,
            items,
        }
    }

    /// Tells it from another row with the same label.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Cannot be opened now. The reason is shown as the second line.
    pub fn disabled(mut self, reason: Option<String>) -> Self {
        self.disabled = true;
        self.detail = reason;
        self
    }
}

impl From<Submenu> for MenuItem {
    fn from(submenu: Submenu) -> Self {
        Self::Submenu(submenu)
    }
}

impl From<MenuAction> for MenuItem {
    fn from(action: MenuAction) -> Self {
        Self::Action(action)
    }
}

impl MenuItem {
    /// What names the row, if the arrow keys stop at it.
    pub(super) fn row(&self) -> Option<Row<'_>> {
        match self {
            Self::Action(action) => Some(Row {
                key: &action.key,
                label: &action.label,
            }),
            Self::Submenu(submenu) => Some(Row {
                key: &submenu.key,
                label: &submenu.label,
            }),
            Self::Group(_) | Self::Separator | Self::Custom(_) => None,
        }
    }
}

/// A key for each entry that no other has, also if two rows have the same label.
pub(super) fn entry_keys(items: &[MenuItem]) -> Vec<String> {
    let mut seen = std::collections::HashMap::<&str, usize>::new();
    let entries = items.iter().enumerate();
    entries
        .map(|(index, item)| match item.row() {
            Some(row) => {
                let number = seen.entry(row.key).or_default();
                *number += 1;
                format!("row-{number}-{}", row.key)
            }
            None => format!("other-{index}"),
        })
        .collect()
}

pub(super) struct Row<'a> {
    pub(super) key: &'a str,
    label: &'a str,
}

/// The row that is active, remembered by place and key, since a list may change under it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Active {
    pub(super) index: usize,
    key: String,
}

impl Active {
    pub(super) fn at(items: &[MenuItem], index: usize) -> Option<Self> {
        let key = items.get(index)?.row()?.key.to_owned();
        Some(Self { index, key })
    }

    /// Where the row is now.
    pub(super) fn find(&self, items: &[MenuItem]) -> Option<usize> {
        let is_it = |item: &MenuItem| item.row().is_some_and(|row| row.key == self.key);
        if items.get(self.index).is_some_and(is_it) {
            return Some(self.index);
        }
        items.iter().position(is_it)
    }
}

/// The row that a key goes to, around at the ends.
pub(super) fn step(items: &[MenuItem], from: Option<usize>, key: &Key) -> Option<usize> {
    let rows: Vec<usize> = (0..items.len())
        .filter(|index| items[*index].row().is_some())
        .collect();
    let at = from.and_then(|from| rows.iter().position(|row| *row == from));
    let last = rows.len().checked_sub(1)?;
    let next = match (key, at) {
        (Key::ArrowDown, Some(at)) if at < last => at + 1,
        (Key::ArrowUp, Some(at)) if at > 0 => at - 1,
        (Key::ArrowDown | Key::Home, _) => 0,
        (Key::ArrowUp | Key::End, _) => last,
        _ => return None,
    };
    Some(rows[next])
}

/// The next row whose label starts with what was typed. The same letter again goes on to the
/// next one.
pub(super) fn type_ahead(items: &[MenuItem], from: Option<usize>, typed: &str) -> Option<usize> {
    let typed = typed.to_lowercase();
    let first = typed.chars().next()?;
    let repeated = typed.chars().all(|letter| letter == first);
    let wanted = if repeated {
        first.to_string()
    } else {
        typed.clone()
    };
    // A longer text may still be about the row that its first letter found.
    let start = match from {
        Some(from) if repeated => from + 1,
        Some(from) => from,
        None => 0,
    };
    (0..items.len())
        .map(|step| (start + step) % items.len())
        .find(|index| {
            let row = items[*index].row();
            row.is_some_and(|row| row.label.to_lowercase().starts_with(&wanted))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<MenuItem> {
        let action = |label: &str| MenuAction::blank(label.into());
        vec![
            MenuItem::Group("Edit".into()),
            action("Rename").into(),
            action("Remove").disabled(None).into(),
            MenuItem::Separator,
            Submenu::new("Move to", Vec::new()).into(),
            action("Reload").into(),
        ]
    }

    #[test]
    fn arrows_stop_at_rows_only() {
        let items = items();
        for (from, key, expected) in [
            (None, Key::ArrowDown, Some(1)),
            (None, Key::ArrowUp, Some(5)),
            (Some(2), Key::ArrowDown, Some(4)),
            (Some(4), Key::ArrowUp, Some(2)),
            (Some(5), Key::ArrowDown, Some(1)),
            (Some(1), Key::ArrowUp, Some(5)),
            (Some(4), Key::Home, Some(1)),
            (Some(1), Key::End, Some(5)),
            (Some(1), Key::Enter, None),
        ] {
            assert_eq!(step(&items, from, &key), expected, "{from:?} {key}");
        }
        assert_eq!(step(&[MenuItem::Separator], None, &Key::ArrowDown), None);
    }

    #[test]
    fn typing_finds_labels() {
        let items = items();
        for (from, typed, expected) in [
            (None, "r", Some(1)),
            (Some(1), "r", Some(2)),
            (Some(2), "rr", Some(5)),
            (Some(5), "r", Some(1)),
            (Some(1), "rem", Some(2)),
            (Some(1), "M", Some(4)),
            (None, "x", None),
        ] {
            assert_eq!(
                type_ahead(&items, from, typed),
                expected,
                "{from:?} {typed}"
            );
        }
    }

    #[test]
    fn the_active_row_survives_a_change_of_the_list() {
        let mut items = items();
        let active = Active::at(&items, 5).unwrap();
        items.remove(0);
        assert_eq!(active.find(&items), Some(4));
        items.remove(4);
        assert_eq!(active.find(&items), None);
    }

    #[test]
    fn rows_with_the_same_label_have_different_keys() {
        let action = |label: &str| MenuItem::from(MenuAction::blank(label.into()));
        let items = [
            action("Notes"),
            MenuItem::Separator,
            action("Notes"),
            Submenu::new("Notes", Vec::new()).into(),
            action("1"),
        ];
        let keys = entry_keys(&items);
        let different: std::collections::HashSet<_> = keys.iter().collect();
        assert_eq!(different.len(), items.len(), "{keys:?}");
    }
}
