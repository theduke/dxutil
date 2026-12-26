//! The text, the active line and the keys of one open list.
use dioxus::prelude::*;
use dxutil::id::use_unique_id;
use dxutil::time::now_ms;

use super::model::{Line, PickOption, PickSection, Wanted, lines, next_section, step};
use crate::dom::{NodeRef, use_node_ref};

const TYPING_MS: f64 = 700.0;
/// So many lines are drawn at first, and more when the end comes near.
const PIECE: usize = 100;

#[derive(Clone, Debug, PartialEq)]
enum Spot<T> {
    Option(T),
    Create,
}

/// What the user can do besides choosing.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Rules {
    /// The owner searches, so all options fit.
    pub(super) searched: bool,
    pub(super) create: bool,
    /// Nothing is active before an arrow key, for a field in which any text is fine.
    pub(super) free: bool,
}

pub(super) struct PickState<T: 'static> {
    pub(super) options: ReadSignal<Vec<PickOption<T>>>,
    pub(super) query: ReadSignal<String>,
    pub(super) section: Signal<Option<String>>,
    pub(super) list: NodeRef,
    pub(super) lines: Memo<Vec<Line>>,
    /// The place of the active line.
    pub(super) place: Memo<Option<usize>>,
    /// How many lines are drawn.
    pub(super) drawn: Memo<usize>,
    pub(super) id: CopyValue<String>,
    /// The last move was made with a key, so the list has to follow.
    pub(super) by_key: CopyValue<bool>,
    active: Signal<Option<Spot<T>>>,
    pieces: Signal<usize>,
    typed: CopyValue<(String, f64)>,
    pointer: CopyValue<(f64, f64)>,
}

impl<T> Clone for PickState<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for PickState<T> {}
impl<T> PartialEq for PickState<T> {
    fn eq(&self, other: &Self) -> bool {
        self.active == other.active && self.query == other.query && self.options == other.options
    }
}

pub(super) fn use_pick_state<T: Clone + PartialEq + 'static>(
    options: ReadSignal<Vec<PickOption<T>>>,
    query: ReadSignal<String>,
    first: Option<T>,
    rules: Rules,
) -> PickState<T> {
    let id = use_unique_id("dxc-picks");
    let id = use_hook(|| CopyValue::new(id));
    let section = use_signal(|| None::<String>);
    let active = use_signal(|| first.map(Spot::Option));
    let pieces = use_signal(|| 1_usize);
    let rules = use_memo(use_reactive!(|rules| rules));
    let lines = use_memo(move || {
        let rules = rules();
        lines(
            &options.read(),
            &Wanted {
                query: &query.read(),
                section: section.read().as_deref(),
                filter: !rules.searched,
                create: rules.create,
            },
        )
    });
    let place = use_memo(move || {
        let (lines, options, active) = (lines.read(), options.read(), active.read());
        let at = match &*active {
            Some(Spot::Create) => lines.iter().position(|line| *line == Line::Create),
            Some(Spot::Option(value)) => lines.iter().position(
                |line| matches!(line, Line::Option(index) if options[*index].value == *value),
            ),
            None => None,
        };
        at.or_else(|| {
            let first = !rules().free;
            first.then(|| step(&lines, None, &Key::Home)).flatten()
        })
    });
    let drawn = use_memo(move || {
        let needed = place().map_or(0, |place| place + PIECE / 2);
        (pieces() * PIECE).max(needed.next_multiple_of(PIECE))
    });
    PickState {
        options,
        query,
        section,
        list: use_node_ref(),
        lines,
        place,
        drawn,
        id,
        by_key: use_hook(|| CopyValue::new(true)),
        active,
        pieces,
        typed: use_hook(|| CopyValue::new((String::new(), 0.0))),
        pointer: use_hook(|| CopyValue::new((f64::NAN, f64::NAN))),
    }
}

impl<T: Clone + PartialEq + 'static> PickState<T> {
    pub(super) fn line_id(&self, place: usize) -> String {
        format!("{}-{place}", self.id.peek())
    }

    /// For `aria-activedescendant` of what has the focus.
    pub(super) fn active_id(&self) -> Option<String> {
        let place = *self.place.read();
        place.map(|place| self.line_id(place))
    }

    /// The text or the section is another one: start at the top.
    pub(super) fn restart(mut self) {
        self.by_key.set(true);
        self.active.set(None);
        self.pieces.set(1);
    }

    pub(super) fn set_section(mut self, section: Option<String>) {
        self.section.set(section);
        self.restart();
    }

    fn activate(mut self, place: usize) {
        let next = match self.lines.peek().get(place) {
            Some(Line::Option(index)) => self
                .options
                .peek()
                .get(*index)
                .map(|option| Spot::Option(option.value.clone())),
            Some(Line::Create) => Some(Spot::Create),
            _ => None,
        };
        if *self.active.peek() != next {
            self.active.set(next);
        }
    }

    /// The pointer is over a line. A list that scrolls below a resting pointer does not count.
    pub(super) fn point(mut self, place: usize, at: (f64, f64)) {
        if self.pointer.replace(at) != at && *self.place.peek() != Some(place) {
            self.by_key.set(false);
            self.activate(place);
        }
    }

    pub(super) fn scrolled(mut self, event: &ScrollEvent) {
        let left = f64::from(event.scroll_height() - event.client_height()) - event.scroll_top();
        let drawn = *self.drawn.peek();
        if left < 400.0 && drawn < self.lines.peek().len() {
            self.pieces.set(drawn / PIECE + 1);
        }
    }

    /// Whether the key was for the list. `text`: what has the focus is a text field.
    pub(super) fn handle(
        mut self,
        event: &KeyboardEvent,
        text: bool,
        sections: &[PickSection],
        on_line: Callback<usize>,
    ) -> bool {
        if event.is_composing() {
            return false;
        }
        let modifiers = event.modifiers();
        let mut key = event.key();
        if let Key::Character(letter) = &key
            && modifiers == Modifiers::CONTROL
        {
            key = match letter.to_ascii_lowercase().as_str() {
                "n" => Key::ArrowDown,
                "p" => Key::ArrowUp,
                _ => return false,
            };
        } else if modifiers.intersects(Modifiers::CONTROL | Modifiers::META | Modifiers::ALT) {
            return false;
        }
        let used = match &key {
            Key::Tab if !sections.is_empty() => {
                let next =
                    next_section(sections, self.section.peek().as_deref(), modifiers.shift());
                self.set_section(next);
                true
            }
            Key::Enter if !modifiers.shift() => {
                let place = *self.place.peek();
                if let Some(place) = place {
                    on_line.call(place);
                }
                place.is_some()
            }
            // They move the caret while there is text.
            Key::Home | Key::End if text && !self.query.peek().is_empty() => false,
            Key::Character(letter) if !text => {
                let place = *self.place.peek();
                if letter == " " && now_ms() - self.typed.peek().1 > TYPING_MS {
                    if let Some(place) = place {
                        on_line.call(place);
                    }
                } else {
                    self.type_ahead(letter);
                }
                true
            }
            key => {
                let next = step(&self.lines.peek(), *self.place.peek(), key);
                if let Some(next) = next {
                    self.by_key.set(true);
                    self.activate(next);
                }
                next.is_some()
            }
        };
        if used {
            event.prevent_default();
        }
        used
    }

    fn type_ahead(mut self, letter: &str) {
        let now = now_ms();
        let (mut typed, before) = self.typed.replace((String::new(), now));
        if now - before > TYPING_MS {
            typed.clear();
        }
        typed.push_str(&letter.to_lowercase());
        let next = {
            let (lines, options) = (self.lines.peek(), self.options.peek());
            let place = self.place.peek().unwrap_or(0);
            // One letter goes on to the next match, more of them refine the current one.
            let start = place + usize::from(typed.chars().count() == 1);
            (0..lines.len())
                .map(|offset| (start + offset) % lines.len())
                .find(|place| {
                    matches!(&lines[*place], Line::Option(index)
                        if options[*index].label.to_lowercase().starts_with(&typed))
                })
        };
        self.typed.set((typed, now));
        if let Some(next) = next {
            self.by_key.set(true);
            self.activate(next);
        }
    }
}
