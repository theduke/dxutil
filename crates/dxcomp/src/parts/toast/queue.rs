//! Which messages there are and which of them are shown.
use std::rc::Rc;
use std::time::Duration;

use super::super::Tone;

/// Tells one shown message from another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ToastId(pub(super) u64);

/// How long a message stays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastTime {
    /// 4 s for something done, 5 s for information, 8 s for a warning or with an action.
    /// Errors stay.
    #[default]
    Automatic,
    /// Until it is closed.
    Stays,
    After(Duration),
}

#[derive(Clone)]
pub(super) struct ToastAction {
    pub(super) label: String,
    pub(super) run: Rc<dyn Fn()>,
}

impl PartialEq for ToastAction {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label && Rc::ptr_eq(&self.run, &other.run)
    }
}

/// A short message about something that has happened.
#[derive(Clone, PartialEq)]
pub struct Toast {
    pub(super) tone: Tone,
    pub(super) title: Option<String>,
    pub(super) text: String,
    pub(super) action: Option<ToastAction>,
    pub(super) time: ToastTime,
    pub(super) group: Option<String>,
}

impl Toast {
    pub fn new(tone: Tone, text: impl Into<String>) -> Self {
        Self {
            tone,
            title: None,
            text: text.into(),
            action: None,
            time: ToastTime::Automatic,
            group: None,
        }
    }

    pub fn info(text: impl Into<String>) -> Self {
        Self::new(Tone::Accent, text)
    }

    pub fn done(text: impl Into<String>) -> Self {
        Self::new(Tone::Ok, text)
    }

    pub fn warning(text: impl Into<String>) -> Self {
        Self::new(Tone::Warning, text)
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self::new(Tone::Danger, text)
    }

    /// A bold line above the text.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// A button, such as Undo, which also closes the message.
    ///
    /// It runs in the scope of the [`super::ToastProvider`], since the page that sent the
    /// message may be gone. So `run` must only use what lives as long, such as services.
    pub fn action(mut self, label: impl Into<String>, run: impl Fn() + 'static) -> Self {
        self.action = Some(ToastAction {
            label: label.into(),
            run: Rc::new(run),
        });
        self
    }

    pub fn time(mut self, time: ToastTime) -> Self {
        self.time = time;
        self
    }

    /// Takes the place of an earlier message with the same key, and counts how often if the
    /// text is the same.
    pub fn group(mut self, key: impl Into<String>) -> Self {
        self.group = Some(key.into());
        self
    }

    pub(super) fn duration(&self) -> Option<Duration> {
        let seconds = match (self.time, self.tone, &self.action) {
            (ToastTime::After(time), ..) => return Some(time),
            (ToastTime::Stays, ..) | (_, Tone::Danger, _) => return None,
            (_, Tone::Warning, _) | (_, _, Some(_)) => 8,
            (_, Tone::Ok, _) => 4,
            _ => 5,
        };
        Some(Duration::from_secs(seconds))
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Entry {
    pub(super) id: ToastId,
    /// Changes when another message takes this place, so that its time starts again.
    pub(super) revision: u64,
    pub(super) count: usize,
    pub(super) toast: Toast,
}

/// All messages, the oldest first. The first ones are shown and the others wait.
#[derive(Default)]
pub(super) struct Queue {
    entries: Vec<Entry>,
    last: u64,
    newest: Option<ToastId>,
}

/// More would cover the page.
const SHOWN: usize = 3;

impl Queue {
    pub(super) fn push(&mut self, toast: Toast) -> ToastId {
        self.last += 1;
        let same = toast.group.as_ref().and_then(|group| {
            let has_group = |entry: &&mut Entry| entry.toast.group.as_ref() == Some(group);
            self.entries.iter_mut().find(has_group)
        });
        let id = if let Some(entry) = same {
            let again = entry.toast.text == toast.text && entry.toast.title == toast.title;
            entry.count = if again { entry.count + 1 } else { 1 };
            entry.revision = self.last;
            entry.toast = toast;
            entry.id
        } else {
            let id = ToastId(self.last);
            self.entries.push(Entry {
                id,
                revision: self.last,
                count: 1,
                toast,
            });
            id
        };
        self.newest = Some(id);
        id
    }

    pub(super) fn remove(&mut self, id: ToastId) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        self.entries.len() != before
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(super) fn shown(&self) -> &[Entry] {
        &self.entries[..self.entries.len().min(SHOWN)]
    }

    pub(super) fn waiting(&self) -> usize {
        self.entries.len().saturating_sub(SHOWN)
    }

    /// The one to read out, also while it waits.
    pub(super) fn newest(&self) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| Some(entry.id) == self.newest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(queue: &Queue) -> Vec<&str> {
        queue
            .shown()
            .iter()
            .map(|e| e.toast.text.as_str())
            .collect()
    }

    #[test]
    fn later_messages_wait_for_a_place() {
        let mut queue = Queue::default();
        let ids: Vec<ToastId> = ["a", "b", "c", "d", "e"]
            .map(|text| queue.push(Toast::error(text)))
            .to_vec();
        assert_eq!((texts(&queue), queue.waiting()), (vec!["a", "b", "c"], 2));
        assert!(queue.remove(ids[1]));
        assert!(!queue.remove(ids[1]));
        assert_eq!((texts(&queue), queue.waiting()), (vec!["a", "c", "d"], 1));
        assert_eq!(queue.newest().map(|entry| entry.id), Some(ids[4]));
    }

    #[test]
    fn a_group_has_one_place() {
        let mut queue = Queue::default();
        let first = queue.push(Toast::info("Saving").group("save"));
        queue.push(Toast::info("Other"));
        let again = queue.push(Toast::info("Saving").group("save"));
        assert_eq!(first, again);
        assert_eq!(queue.shown()[0].count, 2);
        let revision = queue.shown()[0].revision;
        queue.push(Toast::done("Saved").group("save"));
        assert_eq!(texts(&queue), ["Saved", "Other"]);
        assert_eq!(queue.shown()[0].count, 1);
        assert_ne!(queue.shown()[0].revision, revision);
    }

    #[test]
    fn errors_stay_and_an_action_leaves_time_to_use_it() {
        let error = Toast::error("a").action("Retry", || {});
        assert_eq!(error.duration(), None);
        let done = Toast::done("a");
        let with_action = done.clone().action("Undo", || {});
        assert!(with_action.duration() > done.duration());
        assert_eq!(done.time(ToastTime::Stays).duration(), None);
    }
}
