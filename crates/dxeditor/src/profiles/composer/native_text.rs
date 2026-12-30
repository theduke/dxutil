//! What the native textarea holds, which the user edits and Rust only replaces.
use std::collections::VecDeque;

/// Reports the owner has not given back that are kept to recognise them.
const MAX_REPORTED: usize = 64;

/// The native renderers draw late: events are handled while earlier renders are still on
/// their way to the webview, and the owner's `value` lags behind the same way. Writing
/// either back over the textarea would undo the keys pressed in the meantime, so the
/// `value` attribute changes only when the content is replaced from outside.
pub(super) struct NativeText {
    /// The textarea's `value` attribute. Removing it empties the textarea.
    attribute: Option<String>,
    /// The last replacement, or what was typed since.
    holds: String,
    /// Typed texts the owner may still give back.
    reported: VecDeque<String>,
    restores: bool,
}

impl NativeText {
    pub(super) fn new(text: String) -> Self {
        Self {
            attribute: Some(text.clone()),
            holds: text,
            reported: VecDeque::new(),
            restores: false,
        }
    }

    pub(super) fn attribute(&self) -> Option<String> {
        self.attribute.clone()
    }

    /// The user typed: the textarea already shows it.
    pub(super) fn typed(&mut self, text: String) {
        self.holds = text.clone();
        self.restores = false;
        if self.reported.len() == MAX_REPORTED {
            self.reported.pop_front();
        }
        self.reported.push_back(text);
    }

    /// Whether the owner's `value` only gives back what was typed, possibly late.
    pub(super) fn take_echo(&mut self, text: &str) -> bool {
        let Some(at) = self.reported.iter().position(|reported| reported == text) else {
            return false;
        };
        self.reported.drain(..=at);
        true
    }

    /// Puts `text` into the textarea in place of what it holds.
    pub(super) fn replace(&mut self, text: String) {
        self.reported.clear();
        if self.holds == text {
            return;
        }
        self.holds = text.clone();
        // An attribute that stays the same is not written again, though the user typed
        // over it. Removing it empties the textarea, and `restore` sets it anew.
        if self.attribute.as_ref() == Some(&text) {
            self.attribute = None;
            self.restores = !text.is_empty();
        } else {
            self.attribute = Some(text);
            self.restores = false;
        }
    }

    pub(super) fn restores(&self) -> bool {
        self.restores
    }

    /// The second half of a replacement, once the removal is rendered.
    pub(super) fn restore(&mut self) {
        if std::mem::take(&mut self.restores) {
            self.attribute = Some(self.holds.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NativeText;

    #[test]
    fn only_replacements_from_outside_write_the_textarea() {
        let mut text = NativeText::new(String::new());
        for typed in ["a", "ab", "abc"] {
            text.typed(typed.into());
        }
        // Late echoes of the owner change nothing.
        assert!(text.take_echo("a"));
        assert!(text.take_echo("abc"));
        assert_eq!(text.attribute().as_deref(), Some(""));

        // Clearing works although the attribute was empty all along.
        assert!(!text.take_echo(""));
        text.replace(String::new());
        assert_eq!(text.attribute(), None);

        // So does replacing with the text the attribute already has.
        text.replace("recalled".into());
        text.typed("recalled, edited".into());
        text.replace("recalled".into());
        assert_eq!(text.attribute(), None);
        assert!(text.restores());
        text.restore();
        assert_eq!(text.attribute().as_deref(), Some("recalled"));
    }
}
