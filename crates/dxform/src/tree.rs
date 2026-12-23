use std::{
    any::Any,
    collections::BTreeMap,
    ops::Bound::{Excluded, Included, Unbounded},
    rc::Rc,
};

use dioxus::prelude::*;
use futures::future::LocalBoxFuture;

use crate::{
    FieldMeta, FieldPath, FormError, FormRoot, ListMeta, LocatedError, NodeId, Places, ScopeMeta,
    ValidationPhase, Validity,
};

pub type ListItemKey = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormNodeKind {
    Field,
    Scope,
    List,
    ListItem,
}

pub(crate) type DynValidator<Root> =
    Rc<dyn Fn(ValidationPhase, &FormRoot<Root>) -> LocalBoxFuture<'static, Vec<FormError>>>;
pub(crate) type ValueApplier<Root> = Rc<dyn Fn(&mut Root)>;
/// Takes the value from the parent again and says whether it was another one. What is typed but
/// not saved yet only stays with an unchanged value, and not at all with [`Refresh::Reset`].
pub(crate) type ValueRefresher<Root> = Rc<dyn Fn(&Root, Refresh) -> bool>;
pub(crate) type InitialValueRefresher<Root> = Rc<dyn Fn(&Root)>;
/// Whether a value differs from its initial one.
pub(crate) type ChangeCheck = Rc<dyn Fn() -> bool>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refresh {
    Changed,
    Reset,
}

/// The keys of a list's items, and those of the items it started with.
#[derive(Clone, Copy)]
pub(crate) struct ListKeys {
    pub current: Signal<Vec<ListItemKey>>,
    pub initial: Signal<Vec<ListItemKey>>,
}

/// The signals a node keeps for its handles. Their types are known to the handles only.
#[derive(Default)]
pub(crate) struct NodeSignals {
    pub value: TypedSignal,
    pub initial_value: TypedSignal,
    pub draft: TypedSignal,
    pub initial_draft: TypedSignal,
}

#[derive(Default)]
pub(crate) struct TypedSignal(Option<Box<dyn Any>>);

impl TypedSignal {
    /// The signal of an earlier handle, or a new one with `value`.
    pub fn ensure<Value: 'static>(&mut self, value: Value, owner: ScopeId) -> Signal<Value> {
        let existing = self.0.as_ref().and_then(|signal| signal.downcast_ref());
        if let Some(signal) = existing {
            return *signal;
        }
        let signal = Signal::new_in_scope(value, owner);
        self.0 = Some(Box::new(signal));
        signal
    }
}

/// What the nodes below a node add to its state. It is kept apart from the node's own state and
/// computed anew each time, so that it goes away when the nodes below are reset.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Below {
    pub touched: bool,
    pub dirty: bool,
    pub validating: bool,
    pub invalid: bool,
}

pub(crate) struct FormNodeState<Root: Clone + PartialEq + 'static> {
    pub kind: FormNodeKind,
    /// Where the node is now.
    pub path: FieldPath,
    pub touched: bool,
    pub focused: bool,
    pub dirty: bool,
    pub empty: bool,
    pub validating: bool,
    pub validity: Validity,
    pub parse_errors: Vec<FormError>,
    pub errors: Vec<FormError>,
    pub submit_errors: Vec<FormError>,
    pub validation_epoch: u64,
    pub validators: Vec<DynValidator<Root>>,
    pub current_value_applier: Option<ValueApplier<Root>>,
    pub field_meta_signal: Signal<FieldMeta>,
    pub scope_meta_signal: Signal<ScopeMeta>,
    pub list_meta_signal: Signal<ListMeta>,
    pub value_refresher: Option<ValueRefresher<Root>>,
    pub initial_value_refresher: Option<InitialValueRefresher<Root>>,
    pub signals: NodeSignals,
    pub keys: Option<ListKeys>,
    pub changed: Option<ChangeCheck>,
    pub below: Below,
}

impl<Root: Clone + PartialEq + 'static> FormNodeState<Root> {
    pub fn new(kind: FormNodeKind, path: FieldPath, owner: ScopeId) -> Self {
        let state = Self {
            kind,
            path: path.clone(),
            touched: false,
            focused: false,
            dirty: false,
            empty: true,
            validating: false,
            validity: Validity::NotValidated,
            parse_errors: Vec::new(),
            errors: Vec::new(),
            submit_errors: Vec::new(),
            validation_epoch: 0,
            validators: Vec::new(),
            current_value_applier: None,
            field_meta_signal: Signal::new_in_scope(FieldMeta::new(path.clone()), owner),
            scope_meta_signal: Signal::new_in_scope(ScopeMeta::new(path.clone()), owner),
            list_meta_signal: Signal::new_in_scope(ListMeta::new(path), owner),
            value_refresher: None,
            initial_value_refresher: None,
            signals: NodeSignals::default(),
            keys: None,
            changed: None,
            below: Below::default(),
        };
        state.sync_meta_signals();
        state
    }

    fn error_lists(&mut self) -> [&mut Vec<FormError>; 3] {
        [
            &mut self.parse_errors,
            &mut self.errors,
            &mut self.submit_errors,
        ]
    }

    /// Forget what was done with the node since the form was opened, except its value.
    pub fn clear_marks(&mut self) {
        self.touched = false;
        self.focused = false;
        self.validating = false;
        self.validity = Validity::NotValidated;
        self.parse_errors.clear();
        self.errors.clear();
        self.submit_errors.clear();
    }

    /// Without what lies below: a text that is no value yet is a change, too.
    pub fn refresh_dirty(&mut self) {
        self.dirty =
            !self.parse_errors.is_empty() || self.changed.as_ref().is_some_and(|changed| changed());
    }

    pub fn is_touched(&self) -> bool {
        self.touched || self.below.touched
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty || self.below.dirty
    }

    pub fn is_validating(&self) -> bool {
        self.validating || self.below.validating
    }

    pub fn current_validity(&self) -> Validity {
        let invalid = self.below.invalid
            || !self.parse_errors.is_empty()
            || !self.errors.is_empty()
            || !self.submit_errors.is_empty();
        // What is wrong elsewhere stays so while one part is checked.
        if self.validating {
            Validity::Validating
        } else if invalid {
            Validity::Invalid
        } else if self.below.validating {
            Validity::Validating
        } else if self.validity == Validity::NotValidated {
            Validity::NotValidated
        } else {
            Validity::Valid
        }
    }

    pub fn field_meta(&self) -> FieldMeta {
        FieldMeta {
            path: self.path.clone(),
            touched: self.is_touched(),
            focused: self.focused,
            dirty: self.is_dirty(),
            empty: self.empty,
            validating: self.is_validating(),
            validity: self.current_validity(),
            errors: combined_errors(&self.parse_errors, &self.errors),
            submit_errors: self.submit_errors.clone(),
        }
    }

    pub fn scope_meta(&self) -> ScopeMeta {
        ScopeMeta {
            path: self.path.clone(),
            touched: self.is_touched(),
            dirty: self.is_dirty(),
            empty: self.empty,
            validating: self.is_validating(),
            validity: self.current_validity(),
            errors: combined_errors(&self.parse_errors, &self.errors),
            submit_errors: self.submit_errors.clone(),
        }
    }

    pub fn list_meta(&self) -> ListMeta {
        ListMeta {
            path: self.path.clone(),
            touched: self.is_touched(),
            dirty: self.is_dirty(),
            empty: self.empty,
            validating: self.is_validating(),
            validity: self.current_validity(),
            errors: combined_errors(&self.parse_errors, &self.errors),
            submit_errors: self.submit_errors.clone(),
        }
    }

    pub fn sync_meta_signals(&self) {
        set_signal_if_changed(self.field_meta_signal, self.field_meta());
        set_signal_if_changed(self.scope_meta_signal, self.scope_meta());
        set_signal_if_changed(self.list_meta_signal, self.list_meta());
    }
}

fn combined_errors(parse_errors: &[FormError], validation_errors: &[FormError]) -> Vec<FormError> {
    parse_errors
        .iter()
        .chain(validation_errors.iter())
        .cloned()
        .collect()
}

/// Everything the form remembers, by the identity of what it belongs to.
pub(crate) struct FormRegistry<Root: Clone + PartialEq + 'static> {
    nodes: BTreeMap<NodeId, FormNodeState<Root>>,
    /// Counts the changes that gave nodes another place.
    version: u64,
}

impl<Root: Clone + PartialEq + 'static> Default for FormRegistry<Root> {
    fn default() -> Self {
        Self {
            nodes: BTreeMap::new(),
            version: 0,
        }
    }
}

impl<Root: Clone + PartialEq + 'static> FormRegistry<Root> {
    /// Let `f` set up the node `id`, which is added if it is new.
    ///
    /// A handle from before an item was removed gets a node of its own that nobody else sees.
    /// Otherwise the form would check something that is no longer shown.
    pub fn register<R>(
        &mut self,
        id: &NodeId,
        kind: FormNodeKind,
        path: &FieldPath,
        owner: ScopeId,
        f: impl FnOnce(&mut FormNodeState<Root>) -> R,
    ) -> R {
        let new = || FormNodeState::new(kind, path.clone(), owner);
        if self.exists(id) {
            f(self.nodes.entry(id.clone()).or_insert_with(new))
        } else {
            f(&mut new())
        }
    }

    /// Whether every item around `id` is still in its list.
    fn exists(&self, id: &NodeId) -> bool {
        id.enclosing_items().all(|(list, key)| {
            self.nodes
                .get(&list)
                .and_then(|node| node.keys)
                .is_some_and(|keys| keys.current.peek().contains(&key))
        })
    }

    pub fn get(&self, id: &NodeId) -> Option<&FormNodeState<Root>> {
        self.nodes.get(id)
    }

    pub fn get_mut(&mut self, id: &NodeId) -> Option<&mut FormNodeState<Root>> {
        self.nodes.get_mut(id)
    }

    pub fn ids(&self) -> Vec<NodeId> {
        self.nodes.keys().cloned().collect()
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut FormNodeState<Root>> {
        self.nodes.values_mut()
    }

    /// The node `id` and everything below it, parents before their children.
    pub fn within(&self, id: &NodeId) -> impl Iterator<Item = (&NodeId, &FormNodeState<Root>)> {
        self.nodes
            .range((Included(id), Unbounded))
            .take_while(move |(node, _)| node.is_within(id))
    }

    pub fn within_mut(&mut self, id: &NodeId) -> impl Iterator<Item = &mut FormNodeState<Root>> {
        self.nodes
            .range_mut((Included(id), Unbounded))
            .take_while(move |(node, _)| node.is_within(id))
            .map(|(_, node)| node)
    }

    /// Everything below the node `id`, parents before their children.
    pub fn below(&self, id: &NodeId) -> impl Iterator<Item = (&NodeId, &FormNodeState<Root>)> {
        self.nodes
            .range((Excluded(id), Unbounded))
            .take_while(move |(node, _)| node.is_within(id))
    }

    /// The node `id` and everything below it, sorted by where it is now.
    pub fn by_path(&self, id: &NodeId) -> Vec<(&NodeId, &FormNodeState<Root>)> {
        let mut nodes = self.within(id).collect::<Vec<_>>();
        nodes.sort_by(|(_, left), (_, right)| left.path.cmp(&right.path));
        nodes
    }

    /// Forget everything registered at `id` and below.
    pub fn remove(&mut self, id: &NodeId) {
        self.nodes.retain(|node, _| !node.is_within(id));
    }

    pub fn places(&self) -> Places {
        let nodes = self.nodes.iter().map(|(id, node)| (&node.path, id));
        Places::new(nodes, self.version)
    }

    pub fn is_current(&self, places: &Places) -> bool {
        places.version == self.version
    }

    /// The error with the present path of what it is about, and the node with exactly that path,
    /// which may have been added since. `None` if the node it was located at is gone.
    pub fn settle(&self, located: LocatedError) -> Option<(Option<NodeId>, FormError)> {
        let LocatedError {
            mut error,
            node,
            version,
        } = located;
        let Some((around, mut rest)) = node else {
            return Some((None, error));
        };
        let path = &self.nodes.get(&around)?.path;
        let at = |rest: &str| {
            let path = FieldPath::new(format!("{path}{rest}"));
            let id = self
                .within(&around)
                .find(|(_, node)| node.path == path)
                .map(|(id, _)| id.clone());
            (path, id)
        };
        // The items of a list that was added since may not be in the places they had.
        if version != self.version
            && let Some(list) = rest.find('[')
            && at(&rest[..list]).1.is_some()
        {
            rest.truncate(list);
        }
        let (path, id) = at(&rest);
        error.path = Some(path);
        Some((id, error))
    }

    /// Give the list `id` the items `keys`. An item that was there before keeps everything that
    /// belongs to it in its new place, and an item that is gone takes it along.
    pub fn set_items(&mut self, id: &NodeId, keys: &[ListItemKey], owner: ScopeId) {
        let Some((list_keys, list_path)) = self
            .nodes
            .get(id)
            .and_then(|node| Some((node.keys?, node.path.clone())))
        else {
            return;
        };
        let mut current = list_keys.current;
        if *current.peek() == keys {
            return;
        }
        let before = self.places();
        let previous = std::mem::replace(&mut *current.write(), keys.to_vec());
        let previous = previous
            .into_iter()
            .enumerate()
            .map(|(index, key)| (key, list_path.index(index)))
            .collect::<BTreeMap<_, _>>();
        let now = keys
            .iter()
            .enumerate()
            .map(|(index, key)| (*key, list_path.index(index)))
            .collect::<BTreeMap<_, _>>();
        self.nodes
            .retain(|node, _| node.item_of(id).is_none_or(|item| now.contains_key(&item)));
        self.version += 1;
        for (node, state) in &mut self.nodes {
            let Some(item) = node.item_of(id) else {
                continue;
            };
            if let (Some(previous), Some(now)) = (previous.get(&item), now.get(&item)) {
                let rest = &state.path.as_str()[previous.as_str().len()..];
                state.path = FieldPath::new(format!("{now}{rest}"));
            }
        }
        self.add_item_nodes(id, owner);
        self.update_error_paths(&before);
    }

    /// Items are known before they are drawn, so that errors can be about them.
    pub fn add_item_nodes(&mut self, id: &NodeId, owner: ScopeId) {
        let Some((keys, path)) = self
            .nodes
            .get(id)
            .and_then(|node| Some((node.keys?.current.peek().clone(), node.path.clone())))
        else {
            return;
        };
        for (index, key) in keys.into_iter().enumerate() {
            self.nodes.entry(id.item(key)).or_insert_with(|| {
                FormNodeState::new(FormNodeKind::ListItem, path.index(index), owner)
            });
        }
    }

    /// Errors also name the place of what they are about.
    fn update_error_paths(&mut self, before: &Places) {
        for id in self.ids() {
            let Some(node) = self.nodes.get_mut(&id) else {
                continue;
            };
            let current = node.error_lists().map(std::mem::take).map(|errors| {
                errors
                    .into_iter()
                    .filter_map(|error| self.settle(before.locate(error)))
                    .map(|(_, error)| error)
                    .collect::<Vec<_>>()
            });
            if let Some(node) = self.nodes.get_mut(&id) {
                for (errors, current) in node.error_lists().into_iter().zip(current) {
                    *errors = current;
                }
            }
        }
    }

    pub fn clear_errors_under(&mut self, id: &NodeId, submit: bool) {
        for node in self.within_mut(id) {
            if submit {
                node.submit_errors.clear();
            } else {
                node.parse_errors.clear();
                node.errors.clear();
            }
            if node.parse_errors.is_empty() && node.errors.is_empty() {
                node.validity = Validity::NotValidated;
            }
            node.sync_meta_signals();
        }
    }

    pub fn touch_under(&mut self, id: &NodeId) {
        for node in self.within_mut(id) {
            node.touched = true;
            node.sync_meta_signals();
        }
    }
}

pub(crate) fn set_signal_if_changed<T>(signal: Signal<T>, value: T)
where
    T: Clone + PartialEq + 'static,
{
    if *signal.peek() != value {
        let mut signal = signal;
        signal.set(value);
    }
}
