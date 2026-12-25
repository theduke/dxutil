use std::collections::HashMap;

use dioxus::prelude::*;
use dioxus_icons::lucide::{Check, Minus};

use super::super::strip::next_option;
use super::use_wiring;
use crate::dom::{NodeRef, use_node_ref};

/// Yes or no, as one of several settings that are sent together, or a choice of rows.
///
/// `checked` alone decides what it shows, so the owner may refuse a change.
#[component]
pub fn Checkbox(
    label: String,
    checked: bool,
    /// Some of what it stands for are checked, others not.
    #[props(default)]
    mixed: bool,
    on_change: Callback<bool>,
    #[props(default)] hint: Option<String>,
    /// Shows only the box; the label becomes its name.
    #[props(default)]
    bare: bool,
    #[props(default)] disabled: bool,
    #[props(default)] node: Option<NodeRef>,
) -> Element {
    rsx! {
        Toggle {
            role: "checkbox", label, checked, mixed, on_change, hint, bare, disabled, node,
            span { class: "dxc-check",
                if mixed { Minus {} } else if checked { Check {} }
            }
        }
    }
}

/// Switches something on or off at once.
#[component]
pub fn Switch(
    label: String,
    checked: bool,
    on_change: Callback<bool>,
    #[props(default)] hint: Option<String>,
    /// Shows only the switch; the label becomes its name.
    #[props(default)]
    bare: bool,
    /// The change is on its way.
    #[props(default)]
    pending: bool,
    #[props(default)] disabled: bool,
    #[props(default)] node: Option<NodeRef>,
) -> Element {
    rsx! {
        Toggle {
            role: "switch", label, checked, on_change, hint, bare, pending, disabled, node,
            span { class: "dxc-switch",
                if pending { span { class: "dxc-spinner", aria_hidden: "true" } }
            }
        }
    }
}

/// A button, since the browser would change a native box before the owner agrees.
#[component]
fn Toggle(
    role: &'static str,
    label: String,
    checked: bool,
    #[props(default)] mixed: bool,
    on_change: Callback<bool>,
    hint: Option<String>,
    bare: bool,
    #[props(default)] pending: bool,
    disabled: bool,
    node: Option<NodeRef>,
    children: Element,
) -> Element {
    let own_node = use_node_ref();
    let node = node.unwrap_or(own_node);
    // It has a label of its own.
    let wiring = use_wiring(Some(label.clone()), disabled, false);
    let fixed = wiring.read_only || pending;
    rsx! {
        button {
            class: "dxc-toggle",
            r#type: "button",
            role,
            id: wiring.id,
            disabled: wiring.disabled,
            aria_label: bare.then(|| label.clone()),
            aria_checked: if mixed { "mixed" } else if checked { "true" } else { "false" },
            aria_describedby: wiring.describedby,
            aria_invalid: wiring.invalid.then_some("true"),
            aria_readonly: wiring.read_only.then_some("true"),
            aria_busy: pending.then_some("true"),
            "data-bare": bare.then_some("true"),
            onmounted: move |event| node.set(event),
            onfocus: move |_| node.note_focus(),
            onblur: move |_| node.note_blur(),
            onclick: move |_| {
                if !fixed {
                    on_change.call(mixed || !checked);
                }
            },
            {children}
            if !bare {
                span { class: "dxc-toggle-text",
                    span { "{label}" }
                    if let Some(hint) = hint { span { class: "dxc-toggle-hint", "{hint}" } }
                }
            }
        }
    }
}

/// One option of a [`RadioGroup`].
#[derive(Clone, Debug, PartialEq)]
pub struct Choice<T> {
    value: T,
    label: String,
    hint: Option<String>,
    disabled: bool,
}

impl<T> Choice<T> {
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            hint: None,
            disabled: false,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Picks one of a few options that need more words than a [`Segmented`](crate::parts::Segmented)
/// has room for.
///
/// It is one stop for the Tab key; the arrow keys pick the next option.
#[component]
pub fn RadioGroup<T: Clone + PartialEq + 'static>(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    /// `None` while nothing is picked.
    value: Option<T>,
    options: Vec<Choice<T>>,
    on_change: Callback<T>,
    /// Beside each other instead of below.
    #[props(default)]
    row: bool,
    #[props(default)] disabled: bool,
) -> Element {
    let wiring = use_wiring(label, disabled, false);
    let mut nodes = use_hook(|| CopyValue::new(HashMap::<usize, NodeRef>::new()));
    let picked = options
        .iter()
        .position(|option| value.as_ref() == Some(&option.value));
    let enabled: Vec<bool> = options
        .iter()
        .map(|option| !option.disabled && !wiring.disabled)
        .collect();
    let stop = picked
        .filter(|index| enabled[*index])
        .or_else(|| enabled.iter().position(|enabled| *enabled));
    let values: Vec<T> = options.iter().map(|option| option.value.clone()).collect();
    let read_only = wiring.read_only;
    let on_pick = use_callback(move |index: usize| {
        if picked != Some(index) && !read_only {
            on_change.call(values[index].clone());
        }
    });
    let keys = enabled.clone();
    let on_key = use_callback(move |(index, event): (usize, KeyboardEvent)| {
        if !event.modifiers().is_empty() {
            return;
        }
        let Some(next) = next_option(index, &event.key(), &keys) else {
            return;
        };
        event.prevent_default();
        on_pick.call(next);
        let node = nodes.read().get(&next).copied();
        if let Some(node) = node {
            spawn(async move { node.focus().await });
        }
    });
    let on_node = use_callback(move |(index, node): (usize, NodeRef)| {
        nodes.write().insert(index, node);
    });
    rsx! {
        div {
            class: "dxc-radios",
            role: "radiogroup",
            id: wiring.id,
            aria_label: wiring.label,
            aria_labelledby: wiring.labelledby,
            aria_describedby: wiring.describedby,
            aria_invalid: wiring.invalid.then_some("true"),
            aria_required: wiring.required.then_some("true"),
            aria_readonly: read_only.then_some("true"),
            "data-row": row.then_some("true"),
            for (index, option) in options.into_iter().enumerate() {
                Radio {
                    key: "{index}",
                    index, label: option.label, hint: option.hint, enabled: enabled[index],
                    picked: picked == Some(index), tab_stop: stop == Some(index),
                    on_pick, on_key, on_node,
                }
            }
        }
    }
}

#[component]
fn Radio(
    index: usize,
    label: String,
    hint: Option<String>,
    enabled: bool,
    picked: bool,
    tab_stop: bool,
    on_pick: Callback<usize>,
    on_key: Callback<(usize, KeyboardEvent)>,
    on_node: Callback<(usize, NodeRef)>,
) -> Element {
    let node = use_node_ref();
    rsx! {
        button {
            class: "dxc-toggle",
            r#type: "button",
            role: "radio",
            disabled: !enabled,
            tabindex: if tab_stop { "0" } else { "-1" },
            aria_checked: picked.to_string(),
            onmounted: move |event| {
                node.set(event);
                on_node.call((index, node));
            },
            onfocus: move |_| node.note_focus(),
            onblur: move |_| node.note_blur(),
            onclick: move |_| on_pick.call(index),
            onkeydown: move |event| on_key.call((index, event)),
            span { class: "dxc-radio" }
            span { class: "dxc-toggle-text",
                span { "{label}" }
                if let Some(hint) = hint { span { class: "dxc-toggle-hint", "{hint}" } }
            }
        }
    }
}
