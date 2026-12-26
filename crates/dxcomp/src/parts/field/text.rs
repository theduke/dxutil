use dioxus::prelude::*;
use dioxus_icons::lucide::{Eye, EyeOff, Search, X};

use super::raw::{RawField, attr};
use super::{Wiring, use_wiring};
use crate::dom::{NodeRef, use_node_ref};
use crate::parts::{Icon, IconButton, IconSlot, Size};

/// What a text field is for. It decides the keyboard of a touch device, and what the browser
/// offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputKind {
    #[default]
    Text,
    /// With a magnifier, and a button that empties it. Escape does that too.
    Search,
    Email,
    Url,
    Phone,
    /// A name, path or key that is not a word: no corrections, letters of equal width.
    Code,
    /// The name of an account: no corrections and no capital letter at the start.
    Account,
}

impl InputKind {
    const fn html(self) -> &'static str {
        match self {
            // `search` has a button of its own, which cannot be named.
            Self::Text | Self::Search | Self::Code | Self::Account => "text",
            Self::Email => "email",
            Self::Url => "url",
            Self::Phone => "tel",
        }
    }
}

/// The frame around a text element. A press on its icon or unit goes to the text.
#[component]
pub(super) fn Frame(
    node: NodeRef,
    wiring: Wiring,
    #[props(default)] size: Size,
    #[props(default)] mono: bool,
    #[props(default)] tall: bool,
    #[props(default)] narrow: bool,
    children: Element,
) -> Element {
    rsx! {
        div {
            class: "dxc-input",
            "data-size": size.name(),
            "data-mono": mono.then_some("true"),
            "data-tall": tall.then_some("true"),
            "data-narrow": narrow.then_some("true"),
            "data-invalid": wiring.invalid.then_some("true"),
            "data-disabled": wiring.disabled.then_some("true"),
            "data-read-only": wiring.read_only.then_some("true"),
            onclick: move |_| async move {
                if !wiring.disabled { node.focus().await }
            },
            {children}
        }
    }
}

/// One line of text.
///
/// `value` is what the field shows. What the user types stays even if the owner is slow to
/// take it; a value from elsewhere replaces it.
#[component]
pub fn Input(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    value: String,
    on_input: Callback<String>,
    /// Enter, or leaving the field after a change.
    #[props(default)]
    on_change: Option<Callback<String>>,
    #[props(default)] kind: InputKind,
    #[props(default)] size: Size,
    #[props(default)] placeholder: Option<String>,
    #[props(default)] icon: Option<Icon>,
    /// Short text after the value, such as "MB".
    #[props(default)]
    unit: Option<String>,
    /// Buttons at the end.
    #[props(default)]
    end: Option<Element>,
    #[props(default)] disabled: bool,
    #[props(default)] read_only: bool,
    #[props(default)] autofocus: bool,
    #[props(default)] max_length: Option<usize>,
    /// The HTML value of `autocomplete`, such as `username`. Off by default.
    #[props(default)]
    autocomplete: Option<String>,
    /// Its name in the form around it. Password managers look at it, and the event of the form
    /// has the value under it.
    #[props(default)]
    name: Option<String>,
    #[props(default)] node: Option<NodeRef>,
    #[props(default)] onkeydown: Option<Callback<KeyboardEvent>>,
) -> Element {
    let own_node = use_node_ref();
    let node = node.unwrap_or(own_node);
    let wiring = use_wiring(label, disabled, read_only);
    let search = kind == InputKind::Search;
    let icon = icon.or(search.then_some(Icon(|| rsx! { Search {} })));
    let clearable = search && !value.is_empty() && !wiring.disabled && !wiring.read_only;
    let plain = kind != InputKind::Text;
    let attributes = vec![
        attr("placeholder", placeholder),
        attr("maxlength", max_length.map(|max| max.to_string())),
        attr("autocomplete", autocomplete.unwrap_or_else(|| "off".into())),
        attr("name", name),
        attr("autocapitalize", plain.then_some("none")),
        attr("autocorrect", plain.then_some("off")),
        attr("spellcheck", plain.then_some("false")),
        attr("enterkeyhint", search.then_some("search")),
        attr("role", search.then_some("searchbox")),
    ];
    let onkeydown = use_callback(move |event: KeyboardEvent| {
        if clearable && event.key() == Key::Escape && !event.is_composing() {
            event.prevent_default();
            event.stop_propagation();
            on_input.call(String::new());
        } else if let Some(onkeydown) = onkeydown {
            onkeydown.call(event);
        }
    });
    rsx! {
        Frame { node, wiring: wiring.clone(), size, mono: kind == InputKind::Code,
            if let Some(icon) = icon { IconSlot { icon } }
            RawField {
                class: "dxc-text", kind: kind.html(), value, wiring, node, autofocus, attributes,
                on_input, on_change, onkeydown,
            }
            if let Some(unit) = unit { span { class: "dxc-input-unit", "{unit}" } }
            if clearable {
                IconButton {
                    label: "Clear", icon: Icon(|| rsx! { X {} }), size: Size::Small,
                    onclick: move |_| on_input.call(String::new()),
                }
            }
            if let Some(end) = end {
                span { class: "dxc-input-end", onclick: |event| event.stop_propagation(), {end} }
            }
        }
    }
}

/// Several lines of text, as high as the text between `rows` and `max_rows`.
#[component]
pub fn TextArea(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    value: String,
    on_input: Callback<String>,
    /// Leaving the field after a change.
    #[props(default)]
    on_change: Option<Callback<String>>,
    #[props(default = 3)] rows: usize,
    #[props(default = 12)] max_rows: usize,
    #[props(default)] placeholder: Option<String>,
    /// Letters of equal width, and no corrections.
    #[props(default)]
    code: bool,
    /// Shows dots until the user asks for the text, and keeps password managers away.
    #[props(default)]
    secret: bool,
    #[props(default)] disabled: bool,
    #[props(default)] read_only: bool,
    #[props(default)] autofocus: bool,
    #[props(default)] max_length: Option<usize>,
    #[props(default)] node: Option<NodeRef>,
    #[props(default)] onkeydown: Option<Callback<KeyboardEvent>>,
) -> Element {
    let own_node = use_node_ref();
    let node = node.unwrap_or(own_node);
    let wiring = use_wiring(label, disabled, read_only);
    let shown = use_signal(|| false);
    let plain = code || secret;
    let mut attributes = vec![
        attr("placeholder", placeholder),
        attr("rows", rows.to_string()),
        attr("maxlength", max_length.map(|max| max.to_string())),
        attr("autocapitalize", plain.then_some("none")),
        attr("autocorrect", plain.then_some("off")),
        attr("spellcheck", plain.then_some("false")),
        attr("data-masked", (secret && !shown()).then_some("true")),
    ];
    if secret {
        attributes.extend(no_autofill());
    }
    // Where the browser cannot size it by its text, an invisible copy does. A secret is not
    // copied into the page.
    let copy = (!secret).then(|| format!("{value} "));
    rsx! {
        Frame { node, wiring: wiring.clone(), mono: code, tall: true,
            div { class: "dxc-area", style: "--a-rows: {rows}; --a-max: {max_rows};",
                RawField {
                    class: "dxc-text", value, wiring, node, autofocus, attributes,
                    on_input, on_change, onkeydown,
                }
                if let Some(copy) = copy { div { class: "dxc-area-copy", aria_hidden: "true", {copy} } }
            }
            if secret { Reveal { shown } }
        }
    }
}

/// What a password manager may do with a [`PasswordInput`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Autofill {
    /// Fills in the password of the account.
    #[default]
    Current,
    /// Proposes a new password and stores it.
    New,
    /// Leaves it alone, for tokens and keys that are not a password of the user.
    Off,
}

/// A password or token, as dots until the user asks for the text.
#[component]
pub fn PasswordInput(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    value: String,
    on_input: Callback<String>,
    #[props(default)] on_change: Option<Callback<String>>,
    #[props(default)] autofill: Autofill,
    /// Its name in the form around it, see [`Input`].
    #[props(default)]
    name: Option<String>,
    #[props(default)] size: Size,
    #[props(default)] placeholder: Option<String>,
    #[props(default)] disabled: bool,
    #[props(default)] read_only: bool,
    #[props(default)] autofocus: bool,
    #[props(default)] node: Option<NodeRef>,
    #[props(default)] onkeydown: Option<Callback<KeyboardEvent>>,
) -> Element {
    let own_node = use_node_ref();
    let node = node.unwrap_or(own_node);
    let wiring = use_wiring(label, disabled, read_only);
    let shown = use_signal(|| false);
    let mut attributes = vec![
        attr("placeholder", placeholder),
        attr("name", name),
        attr("autocapitalize", "none"),
        attr("autocorrect", "off"),
        attr("spellcheck", "false"),
    ];
    // Browsers offer to store whatever is in a field of the type `password`.
    let kind = if autofill != Autofill::Off && !shown() {
        "password"
    } else {
        "text"
    };
    match autofill {
        Autofill::Current => attributes.push(attr("autocomplete", "current-password")),
        Autofill::New => attributes.push(attr("autocomplete", "new-password")),
        Autofill::Off => {
            attributes.push(attr("data-masked", (!shown()).then_some("true")));
            attributes.extend(no_autofill());
        }
    }
    rsx! {
        Frame { node, wiring: wiring.clone(), size,
            RawField {
                class: "dxc-text", kind,
                value, wiring, node, autofocus, attributes, on_input, on_change, onkeydown,
            }
            Reveal { shown }
        }
    }
}

fn no_autofill() -> [Attribute; 3] {
    [
        attr("autocomplete", "off"),
        // 1Password and LastPass, which do not mind the line above.
        attr("data-1p-ignore", "true"),
        attr("data-lpignore", "true"),
    ]
}

#[component]
fn Reveal(shown: Signal<bool>) -> Element {
    rsx! {
        IconButton {
            label: "Show the text",
            icon: if shown() { Icon(|| rsx! { EyeOff {} }) } else { Icon(|| rsx! { Eye {} }) },
            tooltip: if shown() { "Hide" } else { "Show" },
            size: Size::Small,
            pressed: shown(),
            onclick: move |event: MouseEvent| {
                event.stop_propagation();
                shown.toggle();
            },
        }
    }
}
