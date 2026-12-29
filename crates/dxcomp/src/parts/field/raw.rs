use dioxus::prelude::*;

use super::Wiring;
use super::echo::use_typed_value;
use crate::dom::NodeRef;

/// An attribute for [`RawField`].
pub(crate) fn attr(name: &'static str, value: impl dioxus::core::IntoAttributeValue) -> Attribute {
    Attribute::new(name, value, None, false)
}

/// The `input` or `textarea` of all fields. It never writes back what was typed, see [`use_typed_value`].
#[component]
pub(crate) fn RawField(
    class: &'static str,
    /// The type of the `input`; without it, a `textarea`.
    kind: Option<&'static str>,
    value: String,
    wiring: Wiring,
    node: NodeRef,
    #[props(default)] autofocus: bool,
    #[props(default)] attributes: Vec<Attribute>,
    on_input: Callback<String>,
    /// The user has finished: Enter, leaving the field, or letting go of a slider.
    #[props(default)]
    on_change: Option<Callback<String>>,
    #[props(default)] onkeydown: Option<Callback<KeyboardEvent>>,
    #[props(default)] onfocus: Option<Callback<()>>,
    #[props(default)] onblur: Option<Callback<()>>,
) -> Element {
    let (echo, drawn) = use_typed_value(&value);

    let mut attributes = attributes;
    attributes.extend(drawn);
    attributes.extend(wiring.attributes());
    // Dioxus compares two draws in the order of the names.
    attributes.sort_by_key(|attribute| attribute.name);

    let onmounted = move |event| {
        node.set(event);
        // The browser itself minds `autofocus` only while a page or a dialog opens.
        if autofocus {
            spawn(async move { node.focus().await });
        }
    };
    let oninput = move |event: FormEvent| {
        let value = event.value();
        echo.typed(&value);
        on_input.call(value);
    };
    let onchange = move |event: FormEvent| {
        if let Some(on_change) = on_change {
            on_change.call(event.value());
        }
    };
    let onkeydown = move |event| {
        if let Some(onkeydown) = onkeydown {
            onkeydown.call(event);
        }
    };
    let onfocus = move |_| {
        node.note_focus();
        if let Some(onfocus) = onfocus {
            onfocus.call(());
        }
    };
    let onblur = move |_| {
        node.note_blur();
        if let Some(onblur) = onblur {
            onblur.call(());
        }
    };
    match kind {
        Some(kind) => rsx! {
            input {
                class, r#type: kind, autofocus,
                onmounted, oninput, onchange, onkeydown, onfocus, onblur,
                ..attributes,
            }
        },
        None => rsx! {
            textarea {
                class, autofocus,
                onmounted, oninput, onchange, onkeydown, onfocus, onblur,
                ..attributes,
            }
        },
    }
}
