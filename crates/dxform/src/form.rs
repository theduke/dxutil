use std::rc::Rc;

use dioxus::prelude::dioxus_core::current_scope_id;
use dioxus::prelude::*;
use futures::FutureExt;

use crate::{
    Below, DynValidator, FieldPath, FormError, FormErrorSource, FormMeta, FormNodeKind,
    FormRegistry, FormScope, FormValidationContext, FormValidator, NodeId, Places, Refresh,
    SubmitContext, SubmitError, SubmitHandler, ValidationPhase, ValidationStrategy, Validity,
    set_signal_if_changed,
};

#[derive(Clone)]
pub struct FormOptions<T> {
    pub initial_values: T,
    pub validation: ValidationStrategy,
    pub validators: Vec<FormValidator<T>>,
    pub submit: Option<SubmitHandler<T>>,
    pub clear_submit_errors_on_change: bool,
    pub prevent_concurrent_submit: bool,
}

impl<T> FormOptions<T> {
    pub fn new(initial_values: T) -> Self {
        Self {
            initial_values,
            validation: ValidationStrategy::default(),
            validators: Vec::new(),
            submit: None,
            clear_submit_errors_on_change: true,
            prevent_concurrent_submit: true,
        }
    }

    pub fn validator(mut self, validator: FormValidator<T>) -> Self {
        self.validators.push(validator);
        self
    }

    pub fn on_submit(mut self, submit: SubmitHandler<T>) -> Self {
        self.submit = Some(submit);
        self
    }

    pub fn validation(mut self, validation: ValidationStrategy) -> Self {
        self.validation = validation;
        self
    }
}

pub(crate) struct FormState<Root: Clone + PartialEq + 'static> {
    pub owner: ScopeId,
    pub values: Signal<Root>,
    pub initial_values: Signal<Root>,
    pub meta: Signal<FormMeta>,
    pub registry: Signal<FormRegistry<Root>>,
    pub options: Rc<FormOptions<Root>>,
    pub next_key: Signal<u64>,
}

#[derive(Clone)]
pub struct FormRoot<T: Clone + PartialEq + 'static> {
    pub(crate) state: Rc<FormState<T>>,
}

impl<T: Clone + PartialEq + 'static> PartialEq for FormRoot<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.state, &other.state)
    }
}

pub fn use_form<T>(initial: impl FnOnce() -> T) -> FormRoot<T>
where
    T: Clone + PartialEq + 'static,
{
    use_hook(|| FormRoot::new(initial()))
}

pub fn use_form_with_options<T>(options: impl FnOnce() -> FormOptions<T>) -> FormRoot<T>
where
    T: Clone + PartialEq + 'static,
{
    use_hook(|| FormRoot::with_options(options()))
}

pub fn use_form_scope_from_root<T>(form: FormRoot<T>) -> FormScope<T>
where
    T: Clone + PartialEq + 'static,
{
    use_hook(move || form.scope())
}

impl<T: Clone + PartialEq + 'static> FormRoot<T> {
    pub fn new(initial_values: T) -> Self {
        Self::with_options(FormOptions::new(initial_values))
    }

    pub fn with_options(options: FormOptions<T>) -> Self {
        let owner = current_scope_id();
        let initial_values = options.initial_values.clone();
        let mut registry = FormRegistry::default();
        registry.register(
            &NodeId::root(),
            FormNodeKind::Scope,
            &FieldPath::root(),
            owner,
            |root| root.empty = false,
        );
        let root = Self {
            state: Rc::new(FormState {
                owner,
                values: Signal::new_in_scope(initial_values.clone(), owner),
                initial_values: Signal::new_in_scope(initial_values, owner),
                meta: Signal::new_in_scope(FormMeta::default(), owner),
                registry: Signal::new_in_scope(registry, owner),
                options: Rc::new(options),
                next_key: Signal::new_in_scope(1, owner),
            }),
        };
        root.register_form_validators();
        root.recompute_all_meta();
        root
    }

    /// The present values. A component or memo that asks for them runs again after each change.
    pub fn values(&self) -> T {
        // They are collected from the fields. This tells of a change of any of them.
        self.state.values.read();
        self.materialize_values()
    }

    pub fn meta(&self) -> FormMeta {
        self.state.meta.read().clone()
    }

    pub fn meta_signal(&self) -> ReadSignal<FormMeta> {
        self.state.meta.into()
    }

    pub fn scope(&self) -> FormScope<T> {
        FormScope::new(
            self.clone(),
            NodeId::root(),
            FieldPath::root(),
            Rc::new(|value: &T| value.clone()),
            Rc::new(|root: &mut T, value: T| *root = value),
            Rc::new(|_value: &T| false),
        )
    }

    pub fn reset(&self) {
        let initial = self.state.initial_values.read().clone();
        self.set_values_signal(initial);
        self.refresh_value_signals(&NodeId::root(), Some(Refresh::Reset), Refresh::Reset);
        self.refresh_initial_value_signals();
        self.with_registry(|registry| {
            for node in registry.values_mut() {
                node.clear_marks();
            }
        });
        self.recompute_all_meta();
    }

    pub fn reset_to(&self, values: T) {
        self.set_initial_values_signal(values.clone());
        self.set_values_signal(values);
        self.refresh_initial_value_signals();
        self.reset();
    }

    pub fn commit_current_as_initial(&self) {
        self.set_initial_values_signal(self.materialize_values());
        self.refresh_initial_value_signals();
        self.recompute_all_meta();
    }

    pub fn touch_all(&self) {
        self.with_registry(|registry| registry.touch_under(&NodeId::root()));
        self.recompute_all_meta();
    }

    pub fn clear_errors(&self) {
        self.with_registry(|registry| registry.clear_errors_under(&NodeId::root(), false));
        self.recompute_all_meta();
    }

    pub fn clear_submit_errors(&self) {
        self.with_registry(|registry| registry.clear_errors_under(&NodeId::root(), true));
        self.recompute_all_meta();
    }

    pub async fn validate(&self) -> std::result::Result<(), Vec<FormError>> {
        self.validate_node(&NodeId::root(), ValidationPhase::Manual)
            .await
    }

    pub async fn submit(&self) -> std::result::Result<T, SubmitError> {
        if self.state.options.prevent_concurrent_submit && self.meta().submitting {
            return Err(SubmitError::message("form is already submitting"));
        }

        self.touch_all();
        self.with_meta(|meta| {
            meta.submit_attempted = true;
            meta.submit_count += 1;
            meta.submit_succeeded = false;
            meta.submit_failed = false;
        });

        if let Err(errors) = self
            .validate_node(&NodeId::root(), ValidationPhase::Submit)
            .await
        {
            self.with_meta(|meta| {
                meta.submit_failed = true;
                meta.errors = errors.clone();
            });
            return Err(SubmitError::errors(errors));
        }

        self.with_meta(|meta| meta.submitting = true);
        let values = self.materialize_values();
        let places = self.state.registry.peek().places();
        let submit_count = self.meta().submit_count;
        let result = if let Some(submit) = &self.state.options.submit {
            submit
                .submit(SubmitContext {
                    values: values.clone(),
                    submit_count,
                })
                .await
        } else {
            Ok(())
        };

        self.with_meta(|meta| {
            meta.submitting = false;
            match &result {
                Ok(()) => {
                    meta.submit_succeeded = true;
                    meta.submit_failed = false;
                    meta.submit_errors.clear();
                    meta.dirty_since_last_submit = false;
                }
                Err(err) => {
                    meta.submit_succeeded = false;
                    meta.submit_failed = true;
                    meta.submit_errors = submit_errors(err);
                }
            }
        });

        match result {
            Ok(()) => Ok(values),
            Err(err) => {
                self.apply_submit_errors(&err, &places);
                Err(err)
            }
        }
    }

    pub fn submit_handler(&self) -> EventHandler<FormEvent> {
        let form = self.clone();
        EventHandler::new(move |event: FormEvent| {
            event.prevent_default();
            let form = form.clone();
            spawn(async move {
                let _ = form.submit().await;
            });
        })
    }

    pub(crate) fn allocate_key(&self) -> u64 {
        self.allocate_keys(1)[0]
    }

    pub(crate) fn allocate_keys(&self, count: usize) -> Vec<u64> {
        allocate_keys(self.state.next_key, count)
    }

    pub(crate) fn mutate_values(&self, f: impl FnOnce(&mut T)) {
        let mut values = self.state.values.peek().clone();
        f(&mut values);
        self.set_values_signal(values);
        self.with_meta(|meta| {
            meta.submit_succeeded = false;
            meta.dirty_since_last_submit = true;
        });
        if self.state.options.clear_submit_errors_on_change {
            self.clear_submit_errors();
        }
        self.recompute_all_meta();
    }

    /// The present path of a node, or the last one known if the node is gone.
    pub(crate) fn path_of(&self, id: &NodeId, last_known: &FieldPath) -> FieldPath {
        let registry = self.state.registry.peek();
        registry
            .get(id)
            .map_or(last_known, |node| &node.path)
            .clone()
    }

    /// Give the node `id`, if `itself` is set, and everything below it the value of its parent.
    pub(crate) fn refresh_value_signals(
        &self,
        id: &NodeId,
        itself: Option<Refresh>,
        below: Refresh,
    ) {
        let root = self.state.values.peek().clone();
        let refreshers = {
            let registry = self.state.registry.peek();
            registry
                .within(id)
                .filter_map(|(node, state)| {
                    let refresh = if node == id { itself? } else { below };
                    Some((node.clone(), state.value_refresher.clone()?, refresh))
                })
                .collect::<Vec<_>>()
        };
        for (node, refresher, refresh) in refreshers {
            // A list drops items while it takes its new value.
            if self.state.registry.peek().get(&node).is_none() || !refresher(&root, refresh) {
                continue;
            }
            self.with_registry(|registry| {
                if let Some(state) = registry.get_mut(&node) {
                    state.parse_errors.clear();
                }
            });
        }
    }

    pub(crate) fn refresh_initial_value_signals(&self) {
        let root = self.state.initial_values.peek().clone();
        let refreshers = self
            .state
            .registry
            .peek()
            .within(&NodeId::root())
            .filter_map(|(_, node)| node.initial_value_refresher.clone())
            .collect::<Vec<_>>();
        for refresh in refreshers {
            refresh(&root);
        }
    }

    pub(crate) fn recompute_all_meta(&self) {
        let previous_meta = self.state.meta.peek().clone();
        let next_meta = self.with_registry(|registry| {
            for node in registry.values_mut() {
                node.refresh_dirty();
            }
            let mut next_meta = None;
            for id in registry.ids().into_iter().rev() {
                let mut below = Below::default();
                let mut empty = true;
                for (_, child) in registry.below(&id) {
                    below.touched |= child.touched;
                    below.dirty |= child.dirty;
                    below.validating |= child.validating;
                    below.invalid |= !child.parse_errors.is_empty() || !child.errors.is_empty();
                    if matches!(child.kind, FormNodeKind::Field | FormNodeKind::List) {
                        empty &= child.empty;
                    }
                }
                let (mut errors, mut submit_errors) = (Vec::new(), Vec::new());
                if id.is_root() {
                    for (_, node) in registry.by_path(&id) {
                        errors.extend(node.parse_errors.iter().chain(&node.errors).cloned());
                        submit_errors.extend(node.submit_errors.iter().cloned());
                    }
                }
                if let Some(node) = registry.get_mut(&id) {
                    node.below = below;
                    node.empty = empty;
                    if id.is_root() {
                        next_meta = Some(FormMeta {
                            touched: node.is_touched(),
                            dirty: node.is_dirty(),
                            empty: node.empty,
                            validating: node.is_validating(),
                            validity: node.current_validity(),
                            errors,
                            submit_errors,
                            submitting: previous_meta.submitting,
                            submit_count: previous_meta.submit_count,
                            submit_attempted: previous_meta.submit_attempted,
                            submit_succeeded: previous_meta.submit_succeeded,
                            submit_failed: previous_meta.submit_failed,
                            dirty_since_last_submit: previous_meta.dirty_since_last_submit,
                        });
                    }
                    node.sync_meta_signals();
                }
            }
            next_meta
        });
        if let Some(next_meta) = next_meta {
            self.set_meta(next_meta);
        }
    }

    pub(crate) async fn validate_node(
        &self,
        id: &NodeId,
        phase: ValidationPhase,
    ) -> std::result::Result<(), Vec<FormError>> {
        let (checked, validators) = {
            let registry = self.state.registry.peek();
            let checked = registry
                .within(id)
                .map(|(node, _)| node.clone())
                .collect::<Vec<_>>();
            let validators = registry
                .by_path(id)
                .into_iter()
                .flat_map(|(node, state)| {
                    let validators = state.validators.iter().cloned();
                    validators.map(|validator| (node.clone(), validator))
                })
                .collect::<Vec<_>>();
            (checked, validators)
        };

        self.with_registry(|registry| {
            for node in registry.within_mut(id) {
                node.validating = true;
                node.validation_epoch += 1;
                node.errors.clear();
            }
        });
        self.recompute_all_meta();

        let mut found = Vec::new();
        let mut places = self.state.registry.peek().places();
        for (node, validator) in validators {
            {
                let registry = self.state.registry.peek();
                if registry.get(&node).is_none() {
                    // It was removed while something else was checked.
                    continue;
                }
                if !registry.is_current(&places) {
                    places = registry.places();
                }
            }
            // The paths in the result are those of now, whatever happens until it is there.
            let errors = validator(phase, self).await;
            found.extend(errors.into_iter().map(|error| places.locate(error)));
        }

        let mut all_errors = self.with_registry(|registry| {
            for node in &checked {
                let Some(node) = registry.get_mut(node) else {
                    continue;
                };
                node.validating = false;
                node.validity = if node.parse_errors.is_empty() {
                    Validity::Valid
                } else {
                    Validity::Invalid
                };
                node.errors.clear();
            }
            let mut errors = Vec::new();
            for located in found {
                let Some((node, error)) = registry.settle(located) else {
                    continue;
                };
                if let Some(node) = registry.get_mut(node.as_ref().unwrap_or(id)) {
                    node.errors.push(error.clone());
                    node.validity = Validity::Invalid;
                }
                errors.push(error);
            }
            errors
        });
        self.recompute_all_meta();

        all_errors.extend(self.parse_errors_under(id));

        if all_errors.is_empty() {
            Ok(())
        } else {
            Err(all_errors)
        }
    }

    /// Show the errors of a submit whose values had the given places.
    fn apply_submit_errors(&self, err: &SubmitError, places: &Places) {
        let errors = submit_errors(err);
        self.with_registry(|registry| {
            for node in registry.values_mut() {
                node.submit_errors.clear();
            }
            for error in errors {
                let message = error.clone();
                // An error about an item that is gone is still the reason why nothing was saved.
                let (node, error) = registry.settle(places.locate(error)).unwrap_or((
                    None,
                    FormError {
                        path: None,
                        ..message
                    },
                ));
                if let Some(node) = registry.get_mut(&node.unwrap_or_else(NodeId::root)) {
                    node.submit_errors.push(error);
                }
            }
        });
        self.recompute_all_meta();
    }

    pub(crate) fn register_form_validators(&self) {
        let validators = self
            .state
            .options
            .validators
            .iter()
            .cloned()
            .map(|validator| {
                Rc::new(move |phase, form: &FormRoot<T>| {
                    let validator = validator.clone();
                    let values = form.materialize_values();
                    async move {
                        validator
                            .validate(FormValidationContext { phase, values })
                            .await
                    }
                    .boxed_local()
                }) as DynValidator<T>
            })
            .collect::<Vec<_>>();
        self.with_registry(|registry| {
            if let Some(node) = registry.get_mut(&NodeId::root()) {
                node.validators.extend(validators);
            }
        });
    }

    pub(crate) fn with_registry<R>(&self, f: impl FnOnce(&mut FormRegistry<T>) -> R) -> R {
        let mut registry = self.state.registry;
        registry.with_mut(f)
    }

    fn with_meta<R>(&self, f: impl FnOnce(&mut FormMeta) -> R) -> R {
        let mut meta = self.state.meta;
        meta.with_mut(f)
    }

    fn set_meta(&self, value: FormMeta) {
        set_signal_if_changed(self.state.meta, value);
    }

    fn set_values_signal(&self, value: T) {
        set_signal_if_changed(self.state.values, value);
    }

    fn set_initial_values_signal(&self, value: T) {
        set_signal_if_changed(self.state.initial_values, value);
    }

    fn parse_errors_under(&self, id: &NodeId) -> Vec<FormError> {
        self.state
            .registry
            .peek()
            .by_path(id)
            .into_iter()
            .flat_map(|(_, node)| node.parse_errors.clone())
            .collect()
    }

    fn materialize_values(&self) -> T {
        let mut values = self.state.initial_values.peek().clone();
        let appliers = {
            let registry = self.state.registry.peek();
            let mut nodes = registry
                .within(&NodeId::root())
                .filter_map(|(_, node)| {
                    node.current_value_applier
                        .clone()
                        .map(|applier| (node.path.clone(), applier))
                })
                .collect::<Vec<_>>();
            nodes.sort_by(|(left, _), (right, _)| {
                let left_len = left.as_str().len();
                let right_len = right.as_str().len();
                left_len
                    .cmp(&right_len)
                    .then_with(|| left.as_str().cmp(right.as_str()))
            });
            nodes
        };
        for (_, apply) in appliers {
            apply(&mut values);
        }
        values
    }
}

/// The next unused keys for list items.
pub(crate) fn allocate_keys(mut next_key: Signal<u64>, count: usize) -> Vec<u64> {
    if count == 0 {
        return Vec::new();
    }
    let start = *next_key.peek();
    let end = start + count as u64;
    next_key.set(end);
    (start..end).collect()
}

fn submit_errors(err: &SubmitError) -> Vec<FormError> {
    if err.errors.is_empty() {
        err.message
            .as_ref()
            .map(|message| {
                FormError::new(message.clone())
                    .with_source(FormErrorSource::Submission)
                    .at_path(&FieldPath::root())
            })
            .into_iter()
            .collect()
    } else {
        err.errors
            .iter()
            .cloned()
            .map(|error| error.with_source(FormErrorSource::Submission))
            .collect()
    }
}

pub fn provide_form_root<T>(form: FormRoot<T>) -> FormRoot<T>
where
    T: Clone + PartialEq + 'static,
{
    provide_context(form)
}

pub fn use_form_root<T>() -> FormRoot<T>
where
    T: Clone + PartialEq + 'static,
{
    use_context()
}
