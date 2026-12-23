use std::rc::Rc;

use dioxus::prelude::*;
use futures::FutureExt;

use crate::{
    DynValidator, FieldHandle, FieldPath, FieldSpec, FormNodeKind, FormRoot, ListHandle, ListSpec,
    NodeId, Refresh, ScopeMeta, ScopeValidationContext, ScopeValidator, ValidationPhase,
    ValidationStrategy, set_signal_if_changed,
};

type Getter<Root, T> = Rc<dyn Fn(&Root) -> T>;
type Setter<Root, T> = Rc<dyn Fn(&mut Root, T)>;
type Empty<T> = Rc<dyn Fn(&T) -> bool>;

pub(crate) struct FormAccessors<Root, T> {
    pub get: Getter<Root, T>,
    pub initial_get: Getter<Root, T>,
    pub set: Setter<Root, T>,
    pub pure_get: Getter<Root, T>,
    pub pure_set: Setter<Root, T>,
    pub is_empty: Empty<T>,
}

pub struct SubformSpec<Parent, Child> {
    pub name: String,
    pub get: crate::ValueGetter<Parent, Child>,
    pub set: crate::ValueSetter<Parent, Child>,
    pub is_empty: Rc<dyn Fn(&Child) -> bool>,
    pub validators: Vec<ScopeValidator<Child>>,
    pub validation: ValidationStrategy,
}

impl<Parent, Child> SubformSpec<Parent, Child>
where
    Child: Default + PartialEq + 'static,
{
    pub fn new(
        name: impl Into<String>,
        get: impl Fn(&Parent) -> Child + 'static,
        set: impl Fn(&mut Parent, Child) + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            get: Rc::new(get),
            set: Rc::new(set),
            is_empty: Rc::new(|value: &Child| value == &Child::default()),
            validators: Vec::new(),
            validation: ValidationStrategy::default(),
        }
    }
}

impl<Parent, Child> SubformSpec<Parent, Child> {
    pub fn validator(mut self, validator: ScopeValidator<Child>) -> Self {
        self.validators.push(validator);
        self
    }

    pub fn is_empty(mut self, f: impl Fn(&Child) -> bool + 'static) -> Self {
        self.is_empty = Rc::new(f);
        self
    }

    pub fn validation(mut self, strategy: ValidationStrategy) -> Self {
        self.validation = strategy;
        self
    }
}

pub struct FormScope<T, Root = T>
where
    Root: Clone + PartialEq + 'static,
    T: Clone + PartialEq + 'static,
{
    pub(crate) root: FormRoot<Root>,
    pub(crate) id: NodeId,
    /// Where the scope was when the handle was made.
    pub(crate) path: FieldPath,
    pub(crate) get: Getter<Root, T>,
    pub(crate) set: Setter<Root, T>,
    pub(crate) pure_get: Getter<Root, T>,
    pub(crate) pure_set: Setter<Root, T>,
    pub(crate) is_empty: Empty<T>,
    pub(crate) value_signal: Signal<T>,
    pub(crate) initial_value_signal: Signal<T>,
    pub(crate) meta_signal: Signal<ScopeMeta>,
}

impl<T, Root> Clone for FormScope<T, Root>
where
    Root: Clone + PartialEq + 'static,
    T: Clone + PartialEq + 'static,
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
            is_empty: self.is_empty.clone(),
            value_signal: self.value_signal,
            initial_value_signal: self.initial_value_signal,
            meta_signal: self.meta_signal,
        }
    }
}

impl<T, Root> PartialEq for FormScope<T, Root>
where
    Root: Clone + PartialEq + 'static,
    T: Clone + PartialEq + 'static,
{
    fn eq(&self, other: &Self) -> bool {
        // Components are drawn again if the scope has another place, or was registered anew.
        self.root == other.root
            && self.id == other.id
            && self.path == other.path
            && self.value_signal == other.value_signal
    }
}

impl<T, Root> FormScope<T, Root>
where
    Root: Clone + PartialEq + 'static,
    T: Clone + PartialEq + 'static,
{
    pub(crate) fn new(
        root: FormRoot<Root>,
        id: NodeId,
        path: FieldPath,
        get: Getter<Root, T>,
        set: Setter<Root, T>,
        is_empty: Empty<T>,
    ) -> Self {
        let initial_get = get.clone();
        let pure_get = get.clone();
        let pure_set = set.clone();
        Self::new_with_accessors(
            root,
            id,
            path,
            FormAccessors {
                get,
                initial_get,
                set,
                pure_get,
                pure_set,
                is_empty,
            },
        )
    }

    pub(crate) fn new_with_accessors(
        root: FormRoot<Root>,
        id: NodeId,
        path: FieldPath,
        params: FormAccessors<Root, T>,
    ) -> Self {
        let FormAccessors {
            get,
            initial_get,
            set,
            pure_get,
            pure_set,
            is_empty,
        } = params;

        let current = get(&root.state.values.peek());
        let initial = initial_get(&root.state.initial_values.peek());
        let owner = root.state.owner;
        let (value_signal, initial_value_signal, meta_signal) = root.with_registry(|registry| {
            registry.register(&id, FormNodeKind::Scope, &path, owner, |node| {
                let value_signal = node.signals.value.ensure(current, owner);
                let initial_value_signal = node.signals.initial_value.ensure(initial, owner);
                node.current_value_applier = Some({
                    let pure_set = pure_set.clone();
                    Rc::new(move |root: &mut Root| {
                        pure_set(root, value_signal.peek().clone());
                    })
                });
                node.value_refresher = Some({
                    let get = get.clone();
                    Rc::new(move |root: &Root, _| {
                        let value = get(root);
                        let replaced = *value_signal.peek() != value;
                        set_signal_if_changed(value_signal, value);
                        replaced
                    })
                });
                node.changed = Some(Rc::new(move || {
                    *value_signal.peek() != *initial_value_signal.peek()
                }));
                node.initial_value_refresher = Some({
                    let initial_get = initial_get.clone();
                    Rc::new(move |root: &Root| {
                        set_signal_if_changed(initial_value_signal, initial_get(root));
                    })
                });
                (value_signal, initial_value_signal, node.scope_meta_signal)
            })
        });
        let scope = Self {
            root,
            id,
            path,
            get,
            set,
            pure_get,
            pure_set,
            is_empty,
            value_signal,
            initial_value_signal,
            meta_signal,
        };
        scope.refresh_node_state_local();
        scope
    }

    /// Where the scope is now.
    pub fn path(&self) -> FieldPath {
        self.root.path_of(&self.id, &self.path)
    }

    pub fn value(&self) -> T {
        self.value_signal.read().clone()
    }

    /// Update this scope's value, preserving the form's dirty tracking.
    pub fn update_value(&self, update: impl FnOnce(&mut T)) {
        let mut value = self.value();
        update(&mut value);
        self.set_value(value);
    }

    /// Unregister a dynamic child and its descendants before removing its value.
    /// This also removes stale validation errors and submit-time value appliers.
    pub fn unregister_field(&self, name: &str) {
        let id = self.id.child(name);
        self.root.with_registry(|registry| registry.remove(&id));
        self.root.recompute_all_meta();
    }

    pub fn root_value(&self) -> Root {
        self.root.values()
    }

    pub fn value_signal(&self) -> ReadSignal<T> {
        self.value_signal.into()
    }

    pub fn meta(&self) -> ScopeMeta {
        self.meta_signal.read().clone()
    }

    pub fn meta_signal(&self) -> ReadSignal<ScopeMeta> {
        self.meta_signal.into()
    }

    pub fn reset(&self) {
        let initial = self.initial_value_signal.peek().clone();
        self.replace_value(initial, Refresh::Reset);
        self.root.with_registry(|registry| {
            for node in registry.within_mut(&self.id) {
                node.clear_marks();
            }
        });
        self.root.recompute_all_meta();
    }

    pub fn touch_all(&self) {
        self.root
            .with_registry(|registry| registry.touch_under(&self.id));
        self.root.recompute_all_meta();
    }

    pub fn clear_errors(&self) {
        self.root
            .with_registry(|registry| registry.clear_errors_under(&self.id, false));
        self.root.recompute_all_meta();
    }

    pub fn clear_submit_errors(&self) {
        self.root
            .with_registry(|registry| registry.clear_errors_under(&self.id, true));
        self.root.recompute_all_meta();
    }

    pub async fn validate(&self) -> std::result::Result<(), Vec<crate::FormError>> {
        self.root
            .validate_node(&self.id, ValidationPhase::Manual)
            .await
    }

    pub fn subform<Child>(&self, spec: SubformSpec<T, Child>) -> FormScope<Child, Root>
    where
        Child: Clone + PartialEq + 'static,
    {
        let id = self.id.child(&spec.name);
        let path = self.path().child(&spec.name);
        let parent_value_signal_for_child = self.value_signal;
        let parent_initial_value_signal_for_child = self.initial_value_signal;
        let parent_value_signal_for_set = self.value_signal;
        let parent_set = self.set.clone();
        let parent_pure_get_for_child = self.pure_get.clone();
        let parent_pure_get_for_set = self.pure_get.clone();
        let parent_pure_set = self.pure_set.clone();
        let child_get = spec.get.clone();
        let child_initial_get = spec.get.clone();
        let child_pure_get = spec.get.clone();
        let child_set = spec.set.clone();
        let child_pure_set = spec.set.clone();
        let get: Getter<Root, Child> = Rc::new(move |_root| {
            let parent = parent_value_signal_for_child.peek().clone();
            child_get(&parent)
        });
        let initial_get: Getter<Root, Child> = Rc::new(move |_root| {
            let parent = parent_initial_value_signal_for_child.peek().clone();
            child_initial_get(&parent)
        });
        let set: Setter<Root, Child> = Rc::new(move |root, value| {
            let mut parent = parent_value_signal_for_set.peek().clone();
            child_set(&mut parent, value);
            set_signal_if_changed(parent_value_signal_for_set, parent.clone());
            parent_set(root, parent);
        });
        let pure_get: Getter<Root, Child> = Rc::new(move |root| {
            let parent = parent_pure_get_for_child(root);
            child_pure_get(&parent)
        });
        let pure_set: Setter<Root, Child> = Rc::new(move |root, value| {
            let mut parent = parent_pure_get_for_set(root);
            child_pure_set(&mut parent, value);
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
                    let value = get(&form.state.values.peek());
                    async move {
                        validator
                            .validate(ScopeValidationContext { phase, path, value })
                            .await
                    }
                    .boxed_local()
                }) as DynValidator<Root>
            })
            .collect::<Vec<_>>();
        self.root.with_registry(|registry| {
            let owner = self.root.state.owner;
            registry.register(&id, FormNodeKind::Scope, &path, owner, |node| {
                node.validators = validators;
            });
        });
        FormScope::new_with_accessors(
            self.root.clone(),
            id,
            path,
            FormAccessors {
                get,
                initial_get,
                set,
                pure_get,
                pure_set,
                is_empty: spec.is_empty,
            },
        )
    }

    pub fn field<Value, Draft>(
        &self,
        spec: FieldSpec<T, Value, Draft>,
    ) -> FieldHandle<Value, Root, Draft>
    where
        Value: Clone + PartialEq + 'static,
        Draft: Clone + PartialEq + 'static,
    {
        FieldHandle::new(self, spec)
    }

    pub fn list<Item>(&self, spec: ListSpec<T, Item>) -> ListHandle<Item, Root>
    where
        Item: Clone + PartialEq + 'static,
    {
        ListHandle::new(self, spec)
    }

    pub(crate) fn set_value(&self, value: T) {
        self.replace_value(value, Refresh::Changed);
        self.refresh_node_state();
    }

    /// Make `value` the scope's value in the form and in what is registered in the scope. What is
    /// inside would otherwise write its old value back when the values are collected.
    fn replace_value(&self, value: T, refresh: Refresh) {
        let changed = *self.value_signal.peek() != value;
        let set = self.set.clone();
        set_signal_if_changed(self.value_signal, value.clone());
        self.root.mutate_values(move |root| set(root, value));
        // This may be the scope of a field, which also has a text. The root has no parent to
        // take its value from.
        let itself = (changed || refresh == Refresh::Reset) && !self.id.is_root();
        self.root
            .refresh_value_signals(&self.id, itself.then_some(Refresh::Reset), refresh);
    }

    fn refresh_node_state(&self) {
        self.refresh_node_state_local();
        self.root.recompute_all_meta();
    }

    fn refresh_node_state_local(&self) {
        let empty = (self.is_empty)(&self.value_signal.peek());
        self.root.with_registry(|registry| {
            if let Some(node) = registry.get_mut(&self.id) {
                node.refresh_dirty();
                node.empty = empty;
                node.sync_meta_signals();
            }
        });
    }
}

pub fn use_subform<Parent, Child, Root>(
    scope: FormScope<Parent, Root>,
    spec: impl FnOnce() -> SubformSpec<Parent, Child>,
) -> FormScope<Child, Root>
where
    Root: Clone + PartialEq + 'static,
    Parent: Clone + PartialEq + 'static,
    Child: Clone + PartialEq + 'static,
{
    scope.subform(spec())
}

pub fn provide_form_scope<T, Root>(scope: FormScope<T, Root>) -> FormScope<T, Root>
where
    Root: Clone + PartialEq + 'static,
    T: Clone + PartialEq + 'static,
{
    provide_context(scope)
}

pub fn use_form_scope<T>() -> FormScope<T>
where
    T: Clone + PartialEq + 'static,
{
    use_context()
}

pub fn use_form_scope_in<T, Root>() -> FormScope<T, Root>
where
    Root: Clone + PartialEq + 'static,
    T: Clone + PartialEq + 'static,
{
    use_context()
}
