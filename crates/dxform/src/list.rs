use crate::scope::FormAccessors;
use std::rc::Rc;

use dioxus::prelude::*;
use futures::FutureExt;

use crate::{
    DynValidator, FieldPath, FormNodeKind, FormRoot, FormScope, ListItemKey, ListKeys, ListMeta,
    ListValidationContext, ListValidator, NodeId, Refresh, ValidationPhase, ValidationStrategy,
    allocate_keys, set_signal_if_changed,
};

pub struct ListSpec<Parent, Item> {
    pub name: String,
    pub get: crate::ValueGetter<Parent, Vec<Item>>,
    pub set: crate::ValueSetter<Parent, Vec<Item>>,
    pub item_empty: Rc<dyn Fn(&Item) -> bool>,
    pub validators: Vec<ListValidator<Item>>,
    pub validation: ValidationStrategy,
}

impl<Parent, Item> ListSpec<Parent, Item>
where
    Item: Default + PartialEq + 'static,
{
    pub fn new(
        name: impl Into<String>,
        get: impl Fn(&Parent) -> Vec<Item> + 'static,
        set: impl Fn(&mut Parent, Vec<Item>) + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            get: Rc::new(get),
            set: Rc::new(set),
            item_empty: Rc::new(|item: &Item| item == &Item::default()),
            validators: Vec::new(),
            validation: ValidationStrategy::default(),
        }
    }
}

impl<Parent, Item> ListSpec<Parent, Item> {
    pub fn validator(mut self, validator: ListValidator<Item>) -> Self {
        self.validators.push(validator);
        self
    }

    pub fn item_empty(mut self, f: impl Fn(&Item) -> bool + 'static) -> Self {
        self.item_empty = Rc::new(f);
        self
    }

    pub fn validation(mut self, strategy: ValidationStrategy) -> Self {
        self.validation = strategy;
        self
    }
}

pub struct ListHandle<Item, Root = Item>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    root: FormRoot<Root>,
    id: NodeId,
    /// Where the list was when the handle was made.
    path: FieldPath,
    get: crate::ValueGetter<Root, Vec<Item>>,
    set: crate::ValueSetter<Root, Vec<Item>>,
    pure_get: crate::ValueGetter<Root, Vec<Item>>,
    pure_set: crate::ValueSetter<Root, Vec<Item>>,
    item_empty: Rc<dyn Fn(&Item) -> bool>,
    value_signal: Signal<Vec<Item>>,
    initial_value_signal: Signal<Vec<Item>>,
    keys: ListKeys,
    meta_signal: Signal<ListMeta>,
}

impl<Item, Root> Clone for ListHandle<Item, Root>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    fn clone(&self) -> Self {
        Self {
            root: self.root.clone(),
            id: self.id.clone(),
            path: self.path.clone(),
            get: self.get.clone(),
            set: self.set.clone(),
            pure_get: self.pure_get.clone(),
            pure_set: self.pure_set.clone(),
            item_empty: self.item_empty.clone(),
            value_signal: self.value_signal,
            initial_value_signal: self.initial_value_signal,
            keys: self.keys,
            meta_signal: self.meta_signal,
        }
    }
}

impl<Item, Root> PartialEq for ListHandle<Item, Root>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    fn eq(&self, other: &Self) -> bool {
        // Components are drawn again if the list has another place, or was registered anew.
        self.root == other.root
            && self.id == other.id
            && self.path == other.path
            && self.value_signal == other.value_signal
    }
}

impl<Item, Root> ListHandle<Item, Root>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    pub(crate) fn new<Parent>(scope: &FormScope<Parent, Root>, spec: ListSpec<Parent, Item>) -> Self
    where
        Parent: Clone + PartialEq + 'static,
    {
        let id = scope.id.child(&spec.name);
        let path = scope.path().child(&spec.name);
        let parent_value_signal_for_child = scope.value_signal;
        let parent_initial_value_signal_for_child = scope.initial_value_signal;
        let parent_value_signal_for_set = scope.value_signal;
        let parent_set = scope.set.clone();
        let parent_pure_get_for_child = scope.pure_get.clone();
        let parent_pure_get_for_set = scope.pure_get.clone();
        let parent_pure_set = scope.pure_set.clone();
        let list_get = spec.get.clone();
        let list_initial_get = spec.get.clone();
        let list_pure_get = spec.get.clone();
        let list_set = spec.set.clone();
        let list_pure_set = spec.set.clone();
        let get: crate::ValueGetter<Root, Vec<Item>> = Rc::new(move |_root| {
            let parent = parent_value_signal_for_child.peek().clone();
            list_get(&parent)
        });
        let initial_get: crate::ValueGetter<Root, Vec<Item>> = Rc::new(move |_root| {
            let parent = parent_initial_value_signal_for_child.peek().clone();
            list_initial_get(&parent)
        });
        let set: crate::ValueSetter<Root, Vec<Item>> = Rc::new(move |root, value| {
            let mut parent = parent_value_signal_for_set.peek().clone();
            list_set(&mut parent, value);
            set_signal_if_changed(parent_value_signal_for_set, parent.clone());
            parent_set(root, parent);
        });
        let pure_get: crate::ValueGetter<Root, Vec<Item>> = Rc::new(move |root| {
            let parent = parent_pure_get_for_child(root);
            list_pure_get(&parent)
        });
        let pure_set: crate::ValueSetter<Root, Vec<Item>> = Rc::new(move |root, value| {
            let mut parent = parent_pure_get_for_set(root);
            list_pure_set(&mut parent, value);
            parent_pure_set(root, parent);
        });
        let validators = spec
            .validators
            .into_iter()
            .map(|validator| {
                let get = get.clone();
                let (id, path) = (id.clone(), path.clone());
                Rc::new(move |phase, form: &FormRoot<Root>| {
                    let validator = validator.clone();
                    let path = form.path_of(&id, &path);
                    let items = get(&form.state.values.peek());
                    async move {
                        validator
                            .validate(ListValidationContext { phase, path, items })
                            .await
                    }
                    .boxed_local()
                }) as DynValidator<Root>
            })
            .collect::<Vec<_>>();
        let current = get(&scope.root.state.values.peek());
        let initial = initial_get(&scope.root.state.initial_values.peek());
        let owner = scope.root.state.owner;
        let next_key = scope.root.state.next_key;
        let registry = scope.root.state.registry;
        let (value_signal, initial_value_signal, keys, meta_signal) =
            scope.root.with_registry(|registry_now| {
                let registered =
                    registry_now.register(&id, FormNodeKind::List, &path, owner, |node| {
                        let keys = *node.keys.get_or_insert_with(|| {
                            let keys = allocate_keys(next_key, current.len());
                            let initial_keys = fit_keys(next_key, &current, &keys, &initial);
                            ListKeys {
                                current: Signal::new_in_scope(keys, owner),
                                initial: Signal::new_in_scope(initial_keys, owner),
                            }
                        });
                        let value_signal = node.signals.value.ensure(current, owner);
                        let initial_value_signal =
                            node.signals.initial_value.ensure(initial, owner);
                        node.validators = validators;
                        node.current_value_applier = Some({
                            let pure_set = pure_set.clone();
                            Rc::new(move |root: &mut Root| {
                                pure_set(root, value_signal.peek().clone());
                            })
                        });
                        node.value_refresher = Some({
                            let (get, id) = (get.clone(), id.clone());
                            Rc::new(move |root: &Root, _| {
                                let values = get(root);
                                if *value_signal.peek() == values {
                                    return false;
                                }
                                let next = if *initial_value_signal.peek() == values {
                                    initial_keys(next_key, keys)
                                } else {
                                    let (values_now, keys_now) =
                                        (value_signal.peek(), keys.current.peek());
                                    fit_keys(next_key, &values_now, &keys_now, &values)
                                };
                                { registry }
                                    .with_mut(|registry| registry.set_items(&id, &next, owner));
                                set_signal_if_changed(value_signal, values);
                                true
                            })
                        });
                        node.changed = Some(Rc::new(move || {
                            *value_signal.peek() != *initial_value_signal.peek()
                        }));
                        node.initial_value_refresher = Some({
                            let initial_get = initial_get.clone();
                            Rc::new(move |root: &Root| {
                                let values = initial_get(root);
                                let next = if *value_signal.peek() == values {
                                    keys.current.peek().clone()
                                } else {
                                    let (before, keys) =
                                        (initial_value_signal.peek(), keys.initial.peek());
                                    fit_keys(next_key, &before, &keys, &values)
                                };
                                set_signal_if_changed(keys.initial, next);
                                set_signal_if_changed(initial_value_signal, values);
                            })
                        });
                        (
                            value_signal,
                            initial_value_signal,
                            keys,
                            node.list_meta_signal,
                        )
                    });
                registry_now.add_item_nodes(&id, owner);
                registered
            });
        let handle = Self {
            root: scope.root.clone(),
            id,
            path,
            get,
            set,
            pure_get,
            pure_set,
            item_empty: spec.item_empty,
            value_signal,
            initial_value_signal,
            keys,
            meta_signal,
        };
        handle.refresh_node_state_local();
        handle
    }

    /// Where the list is now.
    pub fn path(&self) -> FieldPath {
        self.root.path_of(&self.id, &self.path)
    }

    pub fn meta(&self) -> ListMeta {
        self.meta_signal.read().clone()
    }

    pub fn meta_signal(&self) -> ReadSignal<ListMeta> {
        self.meta_signal.into()
    }

    pub fn values(&self) -> Vec<Item> {
        self.value_signal.read().clone()
    }

    pub fn values_signal(&self) -> ReadSignal<Vec<Item>> {
        self.value_signal.into()
    }

    pub fn keys_signal(&self) -> ReadSignal<Vec<ListItemKey>> {
        self.keys.current.into()
    }

    pub fn items(&self) -> Vec<ListItemHandle<Item, Root>> {
        let keys = self.keys.current.read().clone();
        let values = self.value_signal.read().clone();
        keys.into_iter()
            .zip(values)
            .enumerate()
            .map(|(index, (key, value))| ListItemHandle {
                list: self.clone(),
                index,
                key,
                value,
            })
            .collect()
    }

    pub fn len(&self) -> usize {
        self.values().len()
    }

    pub fn is_empty(&self) -> bool {
        self.values().is_empty()
    }

    pub fn push(&self, value: Item) {
        self.insert(self.len(), value);
    }

    pub fn insert(&self, index: usize, value: Item) {
        let key = self.root.allocate_key();
        self.change(|items| items.insert(index.min(items.len()), (key, value)));
    }

    pub fn remove(&self, index: usize) -> Option<Item> {
        if index >= self.value_signal.peek().len() {
            return None;
        }
        Some(self.change(|items| items.remove(index).1))
    }

    pub fn clear(&self) {
        self.change(Vec::clear);
    }

    pub fn swap(&self, a: usize, b: usize) {
        let len = self.value_signal.peek().len();
        if a < len && b < len && a != b {
            self.change(|items| items.swap(a, b));
        }
    }

    pub fn move_item(&self, from: usize, to: usize) {
        let len = self.value_signal.peek().len();
        if from < len && to < len && from != to {
            self.change(|items| {
                let item = items.remove(from);
                items.insert(to, item);
            });
        }
    }

    /// Bring back the items the list started with. Those that are still in it keep their keys.
    pub fn reset(&self) {
        let keys = initial_keys(self.root.state.next_key, self.keys);
        let values = self.initial_value_signal.peek().clone();
        self.change(|items| *items = keys.into_iter().zip(values).collect());
        self.root
            .refresh_value_signals(&self.id, None, Refresh::Reset);
        self.root.with_registry(|registry| {
            for node in registry.within_mut(&self.id) {
                node.clear_marks();
            }
        });
        self.refresh_node_state();
    }

    /// Change the order or the number of the items. Every item goes with its key, and what the
    /// form remembers about it goes with it, too.
    fn change<R>(&self, change: impl FnOnce(&mut Vec<(ListItemKey, Item)>) -> R) -> R {
        let values = self.value_signal.peek().clone();
        let keys = keys_of(self.root.state.next_key, &self.keys.current.peek(), &values);
        let mut items = keys.into_iter().zip(values).collect::<Vec<_>>();
        let result = change(&mut items);
        let (keys, values) = items.into_iter().unzip::<_, _, Vec<_>, Vec<_>>();
        self.root
            .with_registry(|registry| registry.set_items(&self.id, &keys, self.root.state.owner));
        // Another signal than the one just set only if the list is no longer registered.
        set_signal_if_changed(self.keys.current, keys);
        set_signal_if_changed(self.value_signal, values.clone());
        let set = self.set.clone();
        self.root.mutate_values(move |root| set(root, values));
        self.refresh_node_state();
        result
    }

    fn index_of(&self, key: ListItemKey) -> Option<usize> {
        index_of(self.keys.current, key)
    }

    pub async fn validate(&self) -> std::result::Result<(), Vec<crate::FormError>> {
        self.root
            .validate_node(&self.id, ValidationPhase::Manual)
            .await
    }

    pub fn add_handler(&self, new_item: Rc<dyn Fn() -> Item>) -> EventHandler<MouseEvent> {
        let list = self.clone();
        EventHandler::new(move |_| list.push(new_item()))
    }

    pub fn clear_handler(&self) -> EventHandler<MouseEvent> {
        let list = self.clone();
        EventHandler::new(move |_| list.clear())
    }

    fn refresh_node_state(&self) {
        self.refresh_node_state_local();
        self.root.recompute_all_meta();
    }

    fn refresh_node_state_local(&self) {
        let empty = self
            .value_signal
            .peek()
            .iter()
            .all(|item| (self.item_empty)(item));
        self.root.with_registry(|registry| {
            if let Some(node) = registry.get_mut(&self.id) {
                node.refresh_dirty();
                node.empty = empty;
                node.sync_meta_signals();
            }
        });
    }
}

fn index_of(keys: Signal<Vec<ListItemKey>>, key: ListItemKey) -> Option<usize> {
    keys.peek().iter().position(|item| *item == key)
}

/// The keys for the items a list started with. An item that was removed comes back as another
/// one, because whatever was registered for it is gone.
fn initial_keys(next_key: Signal<u64>, keys: ListKeys) -> Vec<ListItemKey> {
    let current = keys.current.peek().clone();
    let initial = keys
        .initial
        .peek()
        .iter()
        .map(|key| match current.contains(key) {
            true => *key,
            false => allocate_keys(next_key, 1)[0],
        })
        .collect::<Vec<_>>();
    set_signal_if_changed(keys.initial, initial.clone());
    initial
}

/// The keys of `values`, with new ones if a field of the same name added items.
fn keys_of<Item>(next_key: Signal<u64>, keys: &[ListItemKey], values: &[Item]) -> Vec<ListItemKey> {
    let known = keys.len().min(values.len());
    let added = allocate_keys(next_key, values.len() - known);
    [&keys[..known], &added].concat()
}

/// Which items `values` are, when they replace the items `before` as a whole. What is the same at
/// the start and at the end stays, and what is between was edited in its place.
fn fit_keys<Item: PartialEq>(
    next_key: Signal<u64>,
    before: &[Item],
    keys: &[ListItemKey],
    values: &[Item],
) -> Vec<ListItemKey> {
    let keys = keys_of(next_key, keys, before);
    let same = |(before, after): &(&Item, &Item)| before == after;
    let start = before.iter().zip(values).take_while(same).count();
    let shared = before.len().min(values.len());
    let end = before
        .iter()
        .rev()
        .zip(values.iter().rev())
        .take(shared - start)
        .take_while(same)
        .count();
    let kept = &keys[..shared - end];
    let added = allocate_keys(next_key, values.len() - shared);
    [kept, &added, &keys[before.len() - end..]].concat()
}

pub fn use_list<Parent, Item, Root>(
    scope: FormScope<Parent, Root>,
    spec: impl FnOnce() -> ListSpec<Parent, Item>,
) -> ListHandle<Item, Root>
where
    Root: Clone + PartialEq + 'static,
    Parent: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    scope.list(spec())
}

pub struct ListItemHandle<Item, Root = Item>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    list: ListHandle<Item, Root>,
    /// Where the item was when the handle was made.
    index: usize,
    key: ListItemKey,
    value: Item,
}

pub fn use_list_item_scope<Item, Root>(item: ListItemHandle<Item, Root>) -> FormScope<Item, Root>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    item.scope()
}

impl<Item, Root> Clone for ListItemHandle<Item, Root>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    fn clone(&self) -> Self {
        Self {
            list: self.list.clone(),
            index: self.index,
            key: self.key,
            value: self.value.clone(),
        }
    }
}

impl<Item, Root> PartialEq for ListItemHandle<Item, Root>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list && self.key == other.key && self.index == other.index
    }
}

impl<Item, Root> ListItemHandle<Item, Root>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    pub fn key(&self) -> u64 {
        self.key
    }

    /// Where the item is now.
    pub fn index(&self) -> usize {
        self.list.index_of(self.key).unwrap_or(self.index)
    }

    pub fn path(&self) -> FieldPath {
        self.list.path().index(self.index())
    }

    pub fn scope(&self) -> FormScope<Item, Root> {
        let value_signal = self.list.value_signal;
        let initial_value_signal = self.list.initial_value_signal;
        let list_set = self.list.set.clone();
        let list_pure_get = self.list.pure_get.clone();
        let list_pure_set = self.list.pure_set.clone();
        let list_pure_get_for_set = self.list.pure_get.clone();
        let ListKeys { current, initial } = self.list.keys;
        let key = self.key;
        let fallback = Rc::new(self.value.clone());
        // Each looks for the item when it runs, because the item may have been moved by then.
        let item = move |keys, items: &[Item]| {
            let index = index_of(keys, key)?;
            items.get(index).cloned()
        };
        let replace = move |items: &mut Vec<Item>, item: Item| {
            let place = index_of(current, key).and_then(|index| items.get_mut(index));
            place.map(|place| *place = item).is_some()
        };
        let get = Rc::new({
            let fallback = fallback.clone();
            move |_root: &Root| {
                item(current, &value_signal.peek()).unwrap_or_else(|| (*fallback).clone())
            }
        });
        let initial_get = Rc::new({
            let fallback = fallback.clone();
            move |_root: &Root| {
                item(initial, &initial_value_signal.peek()).unwrap_or_else(|| (*fallback).clone())
            }
        });
        let set = Rc::new(move |root: &mut Root, item: Item| {
            let mut items = value_signal.peek().clone();
            if replace(&mut items, item) {
                set_signal_if_changed(value_signal, items.clone());
                list_set(root, items);
            }
        });
        let pure_get = Rc::new(move |root: &Root| {
            item(current, &list_pure_get(root)).unwrap_or_else(|| (*fallback).clone())
        });
        let pure_set = Rc::new(move |root: &mut Root, item: Item| {
            let mut items = list_pure_get_for_set(root);
            if replace(&mut items, item) {
                list_pure_set(root, items);
            }
        });
        FormScope::new_with_accessors(
            self.list.root.clone(),
            self.list.id.item(self.key),
            self.path(),
            FormAccessors {
                get,
                initial_get,
                set,
                pure_get,
                pure_set,
                is_empty: self.list.item_empty.clone(),
            },
        )
    }

    pub fn remove(&self) {
        if let Some(index) = self.list.index_of(self.key) {
            self.list.remove(index);
        }
    }

    pub fn remove_handler(&self) -> EventHandler<MouseEvent> {
        let item = self.clone();
        EventHandler::new(move |_| item.remove())
    }
}

pub fn provide_list_item<Item, Root>(item: ListItemHandle<Item, Root>) -> ListItemHandle<Item, Root>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    provide_context(item)
}

pub fn use_list_item<Item, Root>() -> ListItemHandle<Item, Root>
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    use_context()
}

#[allow(non_snake_case)]
pub fn ListAddButton<Item, Root>(
    list: ListHandle<Item, Root>,
    new_item: Rc<dyn Fn() -> Item>,
    disabled: Option<bool>,
    children: Element,
) -> Element
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    rsx! {
        button {
            r#type: "button",
            disabled: disabled.unwrap_or(false),
            onclick: list.add_handler(new_item),
            {children}
        }
    }
}

#[allow(non_snake_case)]
pub fn ListClearButton<Item, Root>(
    list: ListHandle<Item, Root>,
    disabled: Option<bool>,
    children: Element,
) -> Element
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    rsx! {
        button {
            r#type: "button",
            disabled: disabled.unwrap_or(false),
            onclick: list.clear_handler(),
            {children}
        }
    }
}

#[allow(non_snake_case)]
pub fn ListItemRemoveButton<Item, Root>(
    item: ListItemHandle<Item, Root>,
    disabled: Option<bool>,
    children: Element,
) -> Element
where
    Root: Clone + PartialEq + 'static,
    Item: Clone + PartialEq + 'static,
{
    rsx! {
        button {
            r#type: "button",
            disabled: disabled.unwrap_or(false),
            onclick: item.remove_handler(),
            {children}
        }
    }
}
