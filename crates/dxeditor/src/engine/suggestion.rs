//! Trigger matching and cancellation are model state; debounce belongs to the adapter.
use super::{InlineContainerRef, TextPoint, TextRange};
use crate::SuggestionItem;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerMatch {
    pub trigger: String,
    pub query: String,
    pub range: TextRange,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SuggestionState {
    pub active: Option<TriggerMatch>,
    pub items: Vec<SuggestionItem>,
    pub active_index: usize,
    pub generation: u64,
    pub searching: bool,
    /// Why nothing could be searched.
    pub error: Option<String>,
    dismissed: Option<TriggerMatch>,
    /// A list for this query is here.
    answered: bool,
    /// The user moved the selection in this query.
    moved: bool,
}
impl SuggestionState {
    pub fn update(&mut self, next: Option<TriggerMatch>) -> bool {
        // A dismissed trigger stays dismissed while its query is typed on.
        let same_trigger = |a: &TriggerMatch, b: &TriggerMatch| {
            a.trigger == b.trigger && a.range.anchor == b.range.anchor && a.query == b.query
        };
        if !matches!((&self.dismissed, &next), (Some(dismissed), Some(next)) if same_trigger(dismissed, next))
        {
            self.dismissed = None;
        }
        let next = if self.dismissed.is_some() { None } else { next };
        if self.active == next {
            return false;
        }
        self.generation = self.generation.wrapping_add(1);
        self.active = next;
        self.items.clear();
        self.error = None;
        self.active_index = 0;
        self.searching = self.active.is_some();
        self.answered = false;
        self.moved = false;
        true
    }
    /// Like `update`, but while the same trigger is typed on, the rows that still match stay
    /// usable until the next list is there.
    pub fn refine(&mut self, next: Option<TriggerMatch>) -> bool {
        let kept = match (&self.active, &next) {
            (Some(open), Some(next))
                if open.trigger == next.trigger && open.range.anchor == next.range.anchor =>
            {
                self.items
                    .iter()
                    .filter(|item| fuzzy_score(&next.query, &item.label).is_some())
                    .cloned()
                    .collect()
            }
            _ => Vec::new(),
        };
        if !self.update(next) {
            return false;
        }
        if self.active.is_some() {
            self.items = kept;
            self.first();
            self.moved = false;
        }
        true
    }
    pub fn dismiss(&mut self) {
        if let Some(active) = self.active.take() {
            self.dismissed = Some(active);
        }
        self.items.clear();
        self.error = None;
        self.searching = false;
        self.generation = self.generation.wrapping_add(1);
    }
    pub fn close(&mut self) {
        self.active = None;
        self.items.clear();
        self.error = None;
        self.searching = false;
        self.generation = self.generation.wrapping_add(1);
    }
    /// The whole answer to the query of `generation`; an older one is dropped.
    pub fn set_items(&mut self, generation: u64, items: Vec<SuggestionItem>) -> bool {
        let set = self.set_partial_items(generation, items);
        if set {
            self.searching = false;
        }
        set
    }
    /// A list with more to come. The chosen row stays chosen where it is still listed, unless
    /// it is only the first one of rows left from the query before.
    pub fn set_partial_items(&mut self, generation: u64, items: Vec<SuggestionItem>) -> bool {
        if self.generation != generation || self.active.is_none() {
            return false;
        }
        let chosen = (self.answered || self.moved)
            .then(|| self.selected().map(|item| item.id.clone()))
            .flatten();
        self.items = items;
        self.error = None;
        self.active_index = chosen
            .and_then(|id| {
                self.items
                    .iter()
                    .position(|item| item.id == id && selectable(item))
            })
            .or_else(|| self.items.iter().position(selectable))
            .unwrap_or(0);
        self.answered = true;
        true
    }
    /// Nothing more comes. Rows that no list of this query confirmed are dropped.
    pub fn finish(&mut self, generation: u64) {
        if self.generation != generation || self.active.is_none() {
            return;
        }
        if !self.answered {
            self.items.clear();
            self.active_index = 0;
        }
        self.searching = false;
    }
    pub fn fail(&mut self, generation: u64, error: String) {
        if self.set_items(generation, Vec::new()) {
            self.error = Some(error);
        }
    }
    pub fn step(&mut self, delta: i32) {
        let indices = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| selectable(item).then_some(i))
            .collect::<Vec<_>>();
        if indices.is_empty() {
            return;
        }
        let current = indices
            .iter()
            .position(|i| *i == self.active_index)
            .unwrap_or(0) as i32;
        self.active_index = indices[(current + delta).rem_euclid(indices.len() as i32) as usize];
        self.moved = true;
    }
    pub fn first(&mut self) {
        if let Some(i) = self.items.iter().position(selectable) {
            self.active_index = i;
            self.moved = true;
        }
    }
    pub fn last(&mut self) {
        if let Some(i) = self.items.iter().rposition(selectable) {
            self.active_index = i;
            self.moved = true;
        }
    }
    pub fn selected(&self) -> Option<&SuggestionItem> {
        self.items.get(self.active_index).filter(|i| selectable(i))
    }
}
fn selectable(item: &SuggestionItem) -> bool {
    item.data
        .get("disabled")
        .and_then(serde_json::Value::as_bool)
        != Some(true)
}
pub fn detect(
    text: &str,
    container: InlineContainerRef,
    triggers: &[String],
    composer: bool,
    aliases: &[String],
) -> Option<TriggerMatch> {
    let mut occurrences = triggers
        .iter()
        .filter_map(|trigger| text.rfind(trigger).map(|i| (i, trigger)))
        .collect::<Vec<_>>();
    occurrences.sort_by_key(|(i, _)| std::cmp::Reverse(*i));
    for (at, trigger) in occurrences {
        if trigger.is_empty() {
            continue;
        }
        if trigger != "[["
            && at > 0
            && !text[..at]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace)
        {
            continue;
        }
        let query = &text[at + trigger.len()..];
        if query.contains(['\n', '\r', '\u{fffc}']) {
            continue;
        }
        let accepted = if composer {
            trigger != "/" || !query.chars().any(|c| c.is_whitespace() || c == '/')
        } else {
            match trigger.as_str() {
                "[[" => !query.contains(']'),
                "@" => !query.chars().any(char::is_whitespace),
                "/" => {
                    !query.contains('/')
                        && !query.contains('\t')
                        && (!query.contains(' ')
                            || aliases.iter().any(|alias| {
                                alias.contains(' ')
                                    && alias.to_lowercase().starts_with(&query.to_lowercase())
                            }))
                }
                _ => !query.chars().any(char::is_whitespace),
            }
        };
        if accepted {
            return Some(TriggerMatch {
                trigger: trigger.clone(),
                query: query.into(),
                range: TextRange {
                    anchor: TextPoint::new(container.clone(), text[..at].chars().count()),
                    head: TextPoint::new(container, text.chars().count()),
                },
            });
        }
    }
    None
}
/// Lower scores rank higher; exact prefixes win, then compact subsequences.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<usize> {
    let query = query.to_lowercase();
    let candidate = candidate.to_lowercase();
    if candidate.starts_with(&query) {
        return Some(0);
    }
    let mut cursor = 0;
    let chars = candidate.chars().collect::<Vec<_>>();
    let mut score = 0;
    for wanted in query.chars() {
        let offset = chars[cursor..].iter().position(|c| *c == wanted)?;
        score += offset + 1;
        cursor += offset + 1;
    }
    Some(score + candidate.chars().count())
}
