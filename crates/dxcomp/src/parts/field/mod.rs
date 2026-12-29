//! Fields: a label with a control, a hint and an error, and the controls themselves.
use dioxus::prelude::*;
use dioxus_icons::lucide::{CircleAlert, RotateCcw};
use dxutil::id::use_unique_id;

use super::{Icon, IconButton, IconSlot, Size};

mod choice;
mod echo;
mod number;
mod raw;
mod text;

pub use choice::{Checkbox, Choice, RadioGroup, Switch};
pub use echo::{TypedValue, use_typed_value};
pub use number::{NumberInput, Stepper, TimeInput};
pub(crate) use raw::{RawField, attr};
pub use text::{Autofill, Input, InputKind, PasswordInput, TextArea};

/// What a control has to know of the [`Field`] around it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Facts {
    control: String,
    label: String,
    describedby: Option<String>,
    invalid: bool,
    required: bool,
    disabled: bool,
    read_only: bool,
}

/// `None` inside of a control that is made of other controls.
#[derive(Clone, Copy)]
struct FieldContext(Option<Memo<Facts>>);

/// A label with one control, and what there is to say about it.
///
/// The control inside finds its id, label, hint and error by itself, so assistive technology
/// reads them together. `error` replaces nothing: the hint stays, since it often says how to
/// get rid of the error.
#[component]
pub fn Field(
    label: String,
    /// Below the control.
    #[props(default)]
    hint: Option<String>,
    #[props(default)] error: Option<String>,
    #[props(default)] required: bool,
    #[props(default)] disabled: bool,
    #[props(default)] read_only: bool,
    /// Where the value comes from while there is none here, such as "From the workspace".
    #[props(default)]
    inherited: Option<String>,
    /// Shows a button beside the label that goes back to the standard or inherited value.
    #[props(default)]
    on_reset: Option<Callback<()>>,
    /// The label beside the control where there is room.
    #[props(default)]
    beside: bool,
    children: Element,
) -> Element {
    let id = use_unique_id("dxc-field");
    let hint_id = format!("{id}-hint");
    let error_id = format!("{id}-error");
    let label_id = format!("{id}-label");
    let from_id = format!("{id}-from");
    let described: Vec<&str> = [
        error.is_some().then_some(error_id.as_str()),
        inherited.is_some().then_some(from_id.as_str()),
        hint.is_some().then_some(hint_id.as_str()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let facts = Facts {
        control: id.clone(),
        label: label_id.clone(),
        describedby: (!described.is_empty()).then(|| described.join(" ")),
        invalid: error.is_some(),
        required,
        disabled,
        read_only,
    };
    let facts = use_memo(use_reactive!(|facts| facts));
    use_context_provider(|| FieldContext(Some(facts)));
    let has_from = inherited.is_some();
    rsx! {
        div {
            class: "dxc-field",
            "data-beside": beside.then_some("true"),
            "data-disabled": disabled.then_some("true"),
            div { class: "dxc-field-head",
                label { class: "dxc-field-label", id: label_id, r#for: id, "{label}"
                    // The control says it as well.
                    if required { span { class: "dxc-field-required", aria_hidden: "true", "*" } }
                }
                if let Some(from) = inherited {
                    span { class: "dxc-field-from", id: from_id, "{from}" }
                }
                if let Some(on_reset) = on_reset {
                    IconButton {
                        label: if has_from { format!("Use the inherited value of {label}") } else { format!("Reset {label}") },
                        icon: Icon(|| rsx! { RotateCcw {} }),
                        size: Size::Small,
                        disabled: disabled || read_only,
                        onclick: move |_| on_reset.call(()),
                    }
                }
            }
            div { class: "dxc-field-body",
                {children}
                Problem { id: error_id, text: error }
                if let Some(hint) = hint {
                    div { class: "dxc-field-hint", id: hint_id, "{hint}" }
                }
            }
        }
    }
}

/// What is wrong with a value. It is always there, so that a new text is announced.
#[component]
fn Problem(id: String, text: Option<String>) -> Element {
    rsx! {
        div { class: "dxc-field-error", id, aria_live: "polite",
            if let Some(text) = text {
                IconSlot { icon: Icon(|| rsx! { CircleAlert {} }) }
                span { "{text}" }
            }
        }
    }
}

/// Counts the controls below that show a problem with what is in them.
#[derive(Clone, Copy, PartialEq)]
pub struct FieldProblems {
    count: Signal<usize>,
    /// Of a form around this one.
    outer: Option<CopyValue<FieldProblems>>,
}

impl FieldProblems {
    /// Whether a control below shows a problem. A form must not save then: the value it has
    /// is not what the field shows.
    pub fn any(&self) -> bool {
        self.count() > 0
    }

    /// How many controls below show a problem.
    pub fn count(&self) -> usize {
        (self.count)()
    }

    fn add(mut self, change: isize) {
        // The form may be gone already when its fields go.
        if let Ok(mut count) = self.count.try_write() {
            *count = count.saturating_add_signed(change);
        }
        if let Some(outer) = self
            .outer
            .and_then(|outer| outer.try_read().ok().map(|it| *it))
        {
            outer.add(change);
        }
    }
}

/// For a form that saves with a button of its own: call it in the component that has the
/// button and renders the fields.
pub fn use_field_problems() -> FieldProblems {
    let count = use_signal(|| 0);
    let outer = use_hook(|| try_consume_context::<FieldProblems>().map(CopyValue::new));
    use_context_provider(|| FieldProblems { count, outer })
}

/// Tells the forms around a control whether it shows a problem.
fn use_report_problem(has_problem: bool) {
    let form = use_hook(try_consume_context::<FieldProblems>);
    let mut told = use_hook(|| CopyValue::new(false));
    use_effect(use_reactive!(|has_problem| {
        if let Some(form) = form
            && told.replace(has_problem) != has_problem
        {
            form.add(if has_problem { 1 } else { -1 });
        }
    }));
    use_drop(move || {
        if let Some(form) = form
            && *told.peek()
        {
            form.add(-1);
        }
    });
}

/// Keeps the controls of a composed control from taking the id and label of the field.
#[component]
pub(crate) fn Unlabelled(children: Element) -> Element {
    use_context_provider(|| FieldContext(None));
    children
}

/// Ids and states of a control, from its own props and from the field around it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Wiring {
    pub(crate) id: Option<String>,
    pub(crate) label: Option<String>,
    pub(crate) labelledby: Option<String>,
    pub(crate) describedby: Option<String>,
    pub(crate) invalid: bool,
    pub(crate) required: bool,
    pub(crate) disabled: bool,
    pub(crate) read_only: bool,
}

impl Wiring {
    fn attributes(&self) -> Vec<Attribute> {
        vec![
            attr("id", self.id.clone()),
            attr("aria-label", self.label.clone()),
            attr("aria-describedby", self.describedby.clone()),
            attr("aria-invalid", self.invalid.then_some("true")),
            // Not `required`, with which the browser shows a message of its own.
            attr("aria-required", self.required.then_some("true")),
            attr("disabled", self.disabled),
            attr("readonly", self.read_only),
        ]
    }
}

/// `label` names a control outside of a [`Field`].
pub(crate) fn use_wiring(label: Option<String>, disabled: bool, read_only: bool) -> Wiring {
    let context = use_hook(try_consume_context::<FieldContext>);
    let facts = context.and_then(|context| context.0).map(|facts| facts());
    let Some(facts) = facts else {
        return Wiring {
            label,
            disabled,
            read_only,
            ..Wiring::default()
        };
    };
    Wiring {
        id: Some(facts.control),
        labelledby: label.is_none().then_some(facts.label),
        label,
        describedby: facts.describedby,
        invalid: facts.invalid,
        required: facts.required,
        disabled: disabled || facts.disabled,
        read_only: read_only || facts.read_only,
    }
}
