use std::{collections::BTreeMap, rc::Rc};

use futures::{
    future::LocalBoxFuture,
    stream::{self, LocalBoxStream, StreamExt},
};
use serde_json::Value;

use crate::catalog::EditorCatalog;

#[derive(Clone, Debug, PartialEq)]
pub struct SuggestionItem {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub data: Value,
    pub priority: i32,
}

#[derive(Clone)]
pub struct SuggestionQueryContext {
    pub query: String,
    /// The list has just opened: what a provider loads once for as long as it is open, it
    /// loads now.
    pub opens: bool,
    pub catalog: EditorCatalog,
}

/// What a provider has for a query.
pub enum SuggestionAnswer {
    /// Everything there is, shown in the same turn.
    Now(Vec<SuggestionItem>),
    /// Something has to be searched. `rest` is first polled after the debounce.
    Later {
        /// Shown in the same turn. Leave empty to keep the rows that still match.
        at_hand: Vec<SuggestionItem>,
        /// Whole lists, each in place of the one before.
        rest: LocalBoxStream<'static, Vec<SuggestionItem>>,
    },
}

/// One step of an answer, for the editor to show.
#[derive(Clone, Debug, PartialEq)]
pub enum SuggestionUpdate {
    /// The whole answer.
    All(Vec<SuggestionItem>),
    /// A list with more to come.
    Partial(Vec<SuggestionItem>),
    /// Nothing more comes.
    Done,
}

impl SuggestionAnswer {
    /// Gives `show` what is at hand, before returning. Returns the search that is still to be
    /// run, if there is one: it waits for `debounce`, so dropping it in that time searches
    /// nothing.
    pub fn deliver(
        self,
        debounce: impl Future<Output = ()> + 'static,
        mut show: impl FnMut(SuggestionUpdate) + 'static,
    ) -> Option<LocalBoxFuture<'static, ()>> {
        match self {
            Self::Now(items) => {
                show(SuggestionUpdate::All(items));
                None
            }
            Self::Later { at_hand, mut rest } => {
                if !at_hand.is_empty() {
                    show(SuggestionUpdate::Partial(at_hand));
                }
                Some(Box::pin(async move {
                    debounce.await;
                    while let Some(items) = rest.next().await {
                        show(SuggestionUpdate::Partial(items));
                    }
                    show(SuggestionUpdate::Done);
                }))
            }
        }
    }
}

/// Implement `answer`, or `query` for a provider that always has to search.
pub trait SuggestionProvider {
    fn trigger(&self) -> char;

    fn query(&self, _ctx: SuggestionQueryContext) -> LocalBoxFuture<'static, Vec<SuggestionItem>> {
        Box::pin(async { Vec::new() })
    }

    fn answer(&self, ctx: SuggestionQueryContext) -> SuggestionAnswer {
        SuggestionAnswer::Later {
            at_hand: Vec::new(),
            rest: stream::once(self.query(ctx)).boxed_local(),
        }
    }
}

#[derive(Clone, Default)]
pub struct SuggestionRegistry {
    providers: BTreeMap<char, Rc<dyn SuggestionProvider>>,
}

impl SuggestionRegistry {
    pub fn register(&mut self, provider: Rc<dyn SuggestionProvider>) {
        self.providers.insert(provider.trigger(), provider);
    }

    pub fn triggers(&self) -> Vec<char> {
        self.providers.keys().copied().collect()
    }

    pub fn provider(&self, trigger: char) -> Option<Rc<dyn SuggestionProvider>> {
        self.providers.get(&trigger).cloned()
    }
}

pub struct EntityMentionSuggestionProvider;

impl SuggestionProvider for EntityMentionSuggestionProvider {
    fn trigger(&self) -> char {
        '@'
    }
}

impl PartialEq for SuggestionRegistry {
    fn eq(&self, other: &Self) -> bool {
        self.providers.len() == other.providers.len()
            && self.providers.iter().all(|(key, value)| {
                other
                    .providers
                    .get(key)
                    .is_some_and(|other| Rc::ptr_eq(value, other))
            })
    }
}
