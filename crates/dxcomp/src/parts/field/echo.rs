use dioxus::prelude::*;
use std::collections::VecDeque;

/// What an `input` of your own does with its value, so that no letter is lost in a renderer that
/// is apart from the page. The fields of this crate do it themselves.
#[derive(Clone, Copy)]
pub struct TypedValue(CopyValue<Echo>);

impl TypedValue {
    /// Call it in `oninput`, before the owner gets the value.
    pub fn typed(mut self, value: &str) {
        self.0.write().typed(value);
    }
}

/// Draws `value`, but does not write back what was typed. Spread the second part over the
/// `input` in place of `value`.
pub fn use_typed_value(value: &str) -> (TypedValue, Vec<Attribute>) {
    let mut echo = use_hook(|| CopyValue::new(Echo::new(value)));
    let drawn = echo.write().draw(value);
    if drawn.volatile {
        dioxus::core::needs_update();
    }
    let attribute = Attribute::new("value", drawn.value, None, drawn.volatile);
    (TypedValue(echo), vec![attribute])
}

/// Decides when the value of a text field is written into the page.
///
/// A renderer that is apart from the page (desktop, Android) hears of a letter only after it
/// was typed, and what it writes arrives later still. Writing back what the user has typed
/// would undo the letters typed since. So a value that only repeats them is not written, and
/// one from elsewhere is.
#[derive(Debug, Default)]
pub(super) struct Echo {
    /// What the page has, as far as known.
    page: String,
    /// The value of the owner at the last draw.
    owner: String,
    /// Typed, and not yet seen in the value of the owner. The oldest first.
    typed: VecDeque<String>,
    /// The attribute of the last draw.
    drawn: String,
    armed: bool,
}

/// The attribute `value` for one draw.
#[derive(Debug, PartialEq)]
pub(super) struct Drawn {
    pub(super) value: String,
    /// Makes the next draw write it even if it is the same.
    pub(super) volatile: bool,
}

impl Echo {
    pub(super) fn new(value: &str) -> Self {
        Self {
            page: value.into(),
            owner: value.into(),
            drawn: value.into(),
            ..Self::default()
        }
    }

    pub(super) fn typed(&mut self, value: &str) {
        self.page = value.into();
        self.typed.push_back(value.into());
        // An owner that never takes a value must not make this grow.
        if self.typed.len() > 64 {
            self.typed.pop_front();
        }
    }

    /// If the result is `volatile`, draw once more.
    pub(super) fn draw(&mut self, owner: &str) -> Drawn {
        if self.owner != owner {
            self.owner = owner.into();
            if let Some(place) = self.typed.iter().rposition(|typed| typed == owner) {
                self.typed.drain(..=place);
            } else {
                self.typed.clear();
                if self.page != owner {
                    self.page = owner.into();
                    // The attribute is written only if it differs from the last one, which
                    // may have been overwritten by typing.
                    self.armed = self.drawn == owner;
                    self.drawn = owner.into();
                    return Drawn {
                        value: self.drawn.clone(),
                        volatile: self.armed,
                    };
                }
            }
        }
        self.armed = false;
        Drawn {
            value: self.drawn.clone(),
            volatile: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page as Dioxus writes it: an attribute that changed, or whose last draw was volatile.
    struct Page {
        echo: Echo,
        last: Drawn,
        text: String,
    }

    impl Page {
        fn new(value: &str) -> Self {
            let mut echo = Echo::new(value);
            let last = echo.draw(value);
            Self {
                echo,
                text: last.value.clone(),
                last,
            }
        }

        fn draw(&mut self, owner: &str) {
            loop {
                let next = self.echo.draw(owner);
                if self.last.volatile || self.last.value != next.value {
                    self.text = next.value.clone();
                }
                self.last = next;
                if !self.last.volatile {
                    break;
                }
            }
        }
    }

    #[test]
    fn typing_is_not_written_back() {
        let mut page = Page::new("");
        // Three letters are in the page before the first one is heard of.
        page.text = "abc".into();
        for typed in ["a", "ab", "abc"] {
            page.echo.typed(typed);
            page.draw(typed);
            assert_eq!(page.text, "abc");
        }
        // An owner that is behind.
        page.text = "abcde".into();
        page.echo.typed("abcd");
        page.echo.typed("abcde");
        for owner in ["abc", "abcd", "abcde"] {
            page.draw(owner);
            assert_eq!(page.text, "abcde");
        }
    }

    #[test]
    fn a_value_from_elsewhere_is_written() {
        let mut page = Page::new("");
        page.text = "abc".into();
        page.echo.typed("abc");
        page.draw("abc");
        // Sent and emptied: the same attribute as at the start.
        page.draw("");
        assert_eq!(page.text, "");
        page.text = "x".into();
        page.echo.typed("x");
        page.draw("X");
        assert_eq!(page.text, "X");
        // Back to something typed before.
        page.draw("x");
        assert_eq!(page.text, "x");
    }
}
