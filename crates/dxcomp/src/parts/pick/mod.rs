//! Choosing out of a list: behind a field, behind a button, or in a surface of the owner.
use dioxus::prelude::*;
use dioxus_icons::lucide::{ChevronDown, X};

mod list;
mod model;
mod state;

pub use list::PickList;
pub use model::{PickOption, PickSection};

use super::field::{RawField, Wiring, attr, use_wiring};
use super::{
    Align, Anchor, Button, Floating, FocusUse, Icon, IconButton, IconSlot, Look, Popup, Side, Size,
    TabEnd,
};
use crate::dom::{NodeRef, use_node_ref};
use list::{Rows, use_line};
use state::{Rules, use_pick_state};

/// One of some fixed choices.
///
/// From nine options on the list has a field to search in. For choices that come from a server,
/// can be created or need a rail see [`Combobox`]; for two to four short words [`super::Segmented`].
#[component]
pub fn Select<T: Clone + PartialEq + 'static>(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    /// `None` while nothing is chosen.
    value: Option<T>,
    options: Vec<PickOption<T>>,
    on_change: Callback<T>,
    /// Offers to choose nothing.
    #[props(default)]
    on_clear: Option<Callback<()>>,
    #[props(default)] placeholder: Option<String>,
    /// A button with this look in place of a field, for toolbars.
    #[props(default)]
    look: Option<Look>,
    #[props(default)] size: Size,
    /// Of the field or button, in place of that of the option.
    #[props(default)]
    icon: Option<Icon>,
    /// Of the open list. Without it, at least as wide as the field.
    #[props(default)]
    width: Option<f64>,
    #[props(default)] disabled: bool,
    /// Why it is disabled.
    #[props(default)]
    reason: Option<String>,
) -> Element {
    rsx! {
        Combobox {
            label, value, options, on_change, on_clear, placeholder, look, size, icon, width, disabled, reason,
            search: None::<bool>,
        }
    }
}

/// One of many choices, with a field to search in.
///
/// With `on_search` the owner searches; `loading`, `error` and `on_retry` say how that goes.
/// The list is only drawn while it is open, and `on_open` runs when that begins.
#[component]
pub fn Combobox<T: Clone + PartialEq + 'static>(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    /// `None` while nothing is chosen.
    value: Option<T>,
    options: Vec<PickOption<T>>,
    on_change: Callback<T>,
    /// Offers to choose nothing.
    #[props(default)]
    on_clear: Option<Callback<()>>,
    /// The text of the value, for one that is not among the options.
    #[props(default)]
    text: Option<String>,
    #[props(default)] placeholder: Option<String>,
    #[props(default)] look: Option<Look>,
    #[props(default)] size: Size,
    #[props(default)] icon: Option<Icon>,
    #[props(default)] width: Option<f64>,
    #[props(default)] side: Side,
    #[props(default)] align: Align,
    #[props(default)] disabled: bool,
    #[props(default)] reason: Option<String>,
    /// To open it from elsewhere, such as with a shortcut.
    #[props(default)]
    open: Option<Signal<bool>>,
    #[props(default)] on_open: Option<Callback<()>>,
    // The list, see `PickList`.
    #[props(default = Some(true))] search: Option<bool>,
    #[props(default)] search_placeholder: Option<String>,
    #[props(default)] on_search: Option<Callback<String>>,
    #[props(default)] loading: bool,
    #[props(default)] error: Option<String>,
    #[props(default)] on_retry: Option<Callback<()>>,
    #[props(default)] empty: Option<String>,
    #[props(default)] on_create: Option<Callback<String>>,
    #[props(default)] create_label: Option<String>,
    #[props(default)] lead: Option<Callback<T, Element>>,
    #[props(default)] sections: Vec<PickSection>,
    #[props(default)] foot: Option<Element>,
) -> Element {
    let own_open = use_signal(|| false);
    let mut open = open.unwrap_or(own_open);
    let wiring = use_wiring(label.clone(), disabled, false);
    let node = use_node_ref();
    use_opened(open, on_open);
    let chosen = value
        .as_ref()
        .and_then(|value| options.iter().find(|option| option.value == *value));
    let icon = icon.or_else(|| chosen.and_then(|option| option.icon));
    let shown = chosen.map(|option| option.label.clone()).or(text);
    let head = lead
        .zip(value.clone())
        .map(|(lead, value)| lead.call(value));
    let close = use_callback(move |()| open.set(false));
    let on_pick = use_callback(move |value: T| {
        open.set(false);
        on_change.call(value);
    });
    let create = use_callback(move |text: String| {
        open.set(false);
        if let Some(on_create) = on_create {
            on_create.call(text);
        }
    });
    let name = label
        .or_else(|| placeholder.clone())
        .unwrap_or_else(|| "Choices".into());
    let selected: Vec<T> = value.into_iter().collect();
    let blocked = wiring.disabled || reason.is_some();
    let clear = on_clear.filter(|_| shown.is_some() && !blocked && !wiring.read_only);
    let toggle = use_callback(move |()| {
        if !blocked {
            open.toggle();
        }
    });
    let onkeydown = use_callback(move |event: KeyboardEvent| {
        if matches!(event.key(), Key::ArrowDown | Key::ArrowUp) && !blocked {
            event.prevent_default();
            open.set(true);
        }
    });
    rsx! {
        if let Some(look) = look {
            span { class: "dxc-anchor",
                Button {
                    look, size, icon: icon.filter(|_| head.is_none()), end_icon: Icon(|| rsx! { ChevronDown {} }),
                    disabled: blocked, reason, node, popup: Popup::listbox(open()), onkeydown,
                    onclick: move |_| toggle.call(()),
                    if let Some(head) = head { span { class: "dxc-pick-lead", {head} } }
                    if let Some(shown) = shown { "{shown}" } else { {placeholder.unwrap_or_else(|| name.clone())} }
                }
            }
        } else {
            Trigger {
                wiring, node, open: open(), size, icon, head, shown, placeholder, reason, blocked, clear, toggle, onkeydown,
            }
        }
        if open() {
            Surface { label: name.clone(), anchor: node, side, align, width, close,
                tab_end: if sections.is_empty() { TabEnd::Close } else { TabEnd::Around },
                PickList {
                    label: name, options, selected, on_pick, search, placeholder: search_placeholder,
                    on_search, loading, error, on_retry, empty, create_label, lead, sections, foot,
                    on_create: on_create.map(|_| create),
                }
            }
        }
    }
}

/// Calls `on_open` each time `open` turns true, however that comes about.
fn use_opened(open: Signal<bool>, on_open: Option<Callback<()>>) {
    use_effect(move || {
        if open()
            && let Some(on_open) = on_open
        {
            on_open.call(());
        }
    });
}

/// The floating surface around a [`PickList`].
#[component]
fn Surface(
    label: String,
    anchor: NodeRef,
    side: Side,
    align: Align,
    width: Option<f64>,
    close: Callback<()>,
    tab_end: TabEnd,
    children: Element,
) -> Element {
    rsx! {
        Floating {
            anchor: Anchor::Node(anchor), label: label.clone(), side, align, width, gap: 4.0,
            fit_anchor: true, tab_end, on_close: close,
            div { class: "dxc-sheet-title", aria_hidden: "true", "{label}" }
            {children}
        }
    }
}

/// A button that looks like a field.
#[component]
fn Trigger(
    wiring: Wiring,
    node: NodeRef,
    open: bool,
    size: Size,
    icon: Option<Icon>,
    head: Option<Element>,
    /// The text of what is chosen.
    shown: Option<String>,
    placeholder: Option<String>,
    reason: Option<String>,
    blocked: bool,
    clear: Option<Callback<()>>,
    toggle: Callback<()>,
    onkeydown: Callback<KeyboardEvent>,
) -> Element {
    let is_empty = shown.is_none();
    let text = shown.unwrap_or_else(|| placeholder.unwrap_or_else(|| "Choose".into()));
    rsx! {
        div {
            class: "dxc-input",
            "data-pick": "true",
            "data-size": size.name(),
            "data-open": open.then_some("true"),
            "data-invalid": wiring.invalid.then_some("true"),
            "data-disabled": blocked.then_some("true"),
            "data-read-only": wiring.read_only.then_some("true"),
            title: reason,
            onclick: move |_| if !wiring.read_only { toggle.call(()) },
            if let Some(head) = head {
                span { class: "dxc-pick-lead", {head} }
            } else if let Some(icon) = icon {
                IconSlot { icon }
            }
            button {
                class: "dxc-text dxc-pick-value",
                r#type: "button",
                role: "combobox",
                id: wiring.id,
                disabled: blocked,
                aria_label: wiring.label,
                aria_labelledby: wiring.labelledby,
                aria_describedby: wiring.describedby,
                aria_invalid: wiring.invalid.then_some("true"),
                aria_required: wiring.required.then_some("true"),
                aria_readonly: wiring.read_only.then_some("true"),
                aria_haspopup: "listbox",
                aria_expanded: open.to_string(),
                "data-empty": is_empty.then_some("true"),
                onmounted: move |event| node.set(event),
                onfocus: move |_| node.note_focus(),
                onblur: move |_| node.note_blur(),
                onkeydown: move |event| onkeydown.call(event),
                "{text}"
            }
            if let Some(clear) = clear {
                IconButton {
                    label: "Clear", icon: Icon(|| rsx! { X {} }), size: Size::Small,
                    onclick: move |event: MouseEvent| {
                        event.stop_propagation();
                        clear.call(());
                    },
                }
            }
            span { class: "dxc-pick-chevron", IconSlot { icon: Icon(|| rsx! { ChevronDown {} }) } }
        }
    }
}

/// Some of many choices, shown as chips in the field.
///
/// The list stays open while things are chosen. Backspace in its empty search takes the last
/// one away.
#[component]
pub fn MultiSelect<T: Clone + PartialEq + 'static>(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    values: Vec<T>,
    options: Vec<PickOption<T>>,
    /// All that are chosen now, in the order in which they were.
    on_change: Callback<Vec<T>>,
    /// The text of a value that is not among the options.
    #[props(default)]
    text: Option<Callback<T, String>>,
    #[props(default)] placeholder: Option<String>,
    #[props(default)] width: Option<f64>,
    #[props(default)] disabled: bool,
    #[props(default)] on_open: Option<Callback<()>>,
    // The list, see `PickList`.
    #[props(default)] search: Option<bool>,
    #[props(default)] on_search: Option<Callback<String>>,
    #[props(default)] loading: bool,
    #[props(default)] error: Option<String>,
    #[props(default)] on_retry: Option<Callback<()>>,
    #[props(default)] empty: Option<String>,
    /// Makes a new thing out of the text. The owner adds it to `values`.
    #[props(default)]
    on_create: Option<Callback<String>>,
    #[props(default)] create_label: Option<String>,
    #[props(default)] lead: Option<Callback<T, Element>>,
    #[props(default)] foot: Option<Element>,
) -> Element {
    let mut open = use_signal(|| false);
    let wiring = use_wiring(label.clone(), disabled, false);
    let node = use_node_ref();
    let frame = use_node_ref();
    use_opened(open, on_open);
    let close = use_callback(move |()| open.set(false));
    let fixed = wiring.disabled || wiring.read_only;
    let now = values.clone();
    let on_pick = use_callback(move |value: T| {
        let mut next = now.clone();
        match next.iter().position(|chosen| *chosen == value) {
            Some(place) => drop(next.remove(place)),
            None => next.push(value),
        }
        on_change.call(next);
    });
    let now = values.clone();
    let on_backspace = use_callback(move |()| {
        if let Some((_, rest)) = now.split_last() {
            on_change.call(rest.to_vec());
        }
    });
    let name = label
        .or_else(|| placeholder.clone())
        .unwrap_or_else(|| "Choices".into());
    let chips: Vec<(T, String, Option<super::Hue>)> = values
        .iter()
        .map(|value| {
            let option = options.iter().find(|option| option.value == *value);
            let shown = option
                .map(|option| option.label.clone())
                .or_else(|| text.map(|text| text.call(value.clone())))
                .unwrap_or_else(|| "Unknown".into());
            (value.clone(), shown, option.and_then(|option| option.hue))
        })
        .collect();
    let is_empty = chips.is_empty();
    let hint = placeholder.unwrap_or_else(|| "Choose".into());
    rsx! {
        div {
            class: "dxc-input",
            "data-pick": "many",
            "data-open": open().then_some("true"),
            "data-invalid": wiring.invalid.then_some("true"),
            "data-disabled": wiring.disabled.then_some("true"),
            "data-read-only": wiring.read_only.then_some("true"),
            onmounted: move |event| frame.set(event),
            onclick: move |_| if !fixed { open.toggle() },
            div { class: "dxc-pick-chips",
                for (index, (value, shown, hue)) in chips.into_iter().enumerate() {
                    span { key: "{index}-{shown}", class: "dxc-pick-chip", "data-hue": hue.map(|hue| hue.name()),
                        if hue.is_some() { span { class: "dxc-pick-dot" } }
                        span { class: "dxc-pick-chip-text", "{shown}" }
                        if !fixed {
                            button {
                                class: "dxc-pick-chip-remove",
                                r#type: "button",
                                aria_label: "Remove {shown}",
                                onclick: move |event| {
                                    event.stop_propagation();
                                    on_pick.call(value.clone());
                                    spawn(async move { node.focus().await });
                                },
                                X {}
                            }
                        }
                    }
                }
                button {
                    class: "dxc-text dxc-pick-value",
                    r#type: "button",
                    role: "combobox",
                    id: wiring.id,
                    disabled: wiring.disabled,
                    aria_label: wiring.label,
                    aria_labelledby: wiring.labelledby,
                    aria_describedby: wiring.describedby,
                    aria_invalid: wiring.invalid.then_some("true"),
                    aria_required: wiring.required.then_some("true"),
                    aria_haspopup: "listbox",
                    aria_expanded: open().to_string(),
                    "data-empty": "true",
                    onmounted: move |event| node.set(event),
                    onfocus: move |_| node.note_focus(),
                    onblur: move |_| node.note_blur(),
                    onkeydown: move |event: KeyboardEvent| {
                        if fixed {
                            return;
                        }
                        match event.key() {
                            Key::ArrowDown | Key::ArrowUp => {
                                event.prevent_default();
                                open.set(true);
                            }
                            Key::Backspace => on_backspace.call(()),
                            _ => {}
                        }
                    },
                    if is_empty { "{hint}" } else { span { class: "dxc-hidden", "{hint}" } }
                }
            }
            span { class: "dxc-pick-chevron", IconSlot { icon: Icon(|| rsx! { ChevronDown {} }) } }
        }
        if open() {
            Surface { label: name.clone(), anchor: frame, side: Side::default(), align: Align::default(), width, close, tab_end: TabEnd::Close,
                PickList {
                    label: name, options, selected: values, on_pick, multiple: true, search,
                    on_search, loading, error, on_retry, empty, on_create, create_label, lead, foot, on_backspace,
                }
            }
        }
    }
}

/// A line of text with proposals below it. Any text is fine; a proposal only saves typing.
///
/// Nothing is marked before the first arrow key, so Enter keeps what was typed.
#[component]
pub fn SuggestInput(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    value: String,
    on_input: Callback<String>,
    /// Their value is the text that is put in.
    options: Vec<PickOption<String>>,
    /// A proposal was taken. Without it, `on_input` gets its text.
    #[props(default)]
    on_pick: Option<Callback<String>>,
    /// Enter without a marked proposal, or leaving the field after a change.
    #[props(default)]
    on_change: Option<Callback<String>>,
    /// The options are all that fit the text already.
    #[props(default)]
    searched: bool,
    #[props(default)] loading: bool,
    #[props(default)] error: Option<String>,
    #[props(default)] on_retry: Option<Callback<()>>,
    #[props(default)] size: Size,
    #[props(default)] placeholder: Option<String>,
    #[props(default)] icon: Option<Icon>,
    /// Letters of equal width.
    #[props(default)]
    code: bool,
    #[props(default)] disabled: bool,
    #[props(default)] autofocus: bool,
    #[props(default)] node: Option<NodeRef>,
) -> Element {
    let own_node = use_node_ref();
    let node = node.unwrap_or(own_node);
    let frame = use_node_ref();
    let wiring = use_wiring(label.clone(), disabled, false);
    let mut open = use_signal(|| false);
    let close = use_callback(move |()| open.set(false));
    let options = use_memo(use_reactive!(|options| options));
    let query = use_memo(use_reactive!(|value| value));
    let rules = Rules {
        searched,
        create: false,
        free: true,
    };
    let state = use_pick_state(options.into(), query.into(), None, rules);
    let take = use_callback(move |text: String| {
        open.set(false);
        on_pick.unwrap_or(on_input).call(text);
    });
    let on_line = use_line(state, take, None);
    let typed = use_callback(move |text: String| {
        open.set(true);
        state.restart();
        on_input.call(text);
    });
    let onkeydown = use_callback(move |event: KeyboardEvent| {
        if open() {
            state.handle(&event, true, &[], on_line);
        } else if event.key() == Key::ArrowDown && event.modifiers().is_empty() {
            event.prevent_default();
            open.set(true);
        }
    });
    let selected = use_signal(Vec::<String>::new);
    let list_id = format!("{}-list", state.id.peek());
    // Without a match there is nothing to say: the text is fine as it is.
    let shown = open()
        && !wiring.read_only
        && (loading || error.is_some() || !state.lines.read().is_empty());
    let attributes = vec![
        attr("role", "combobox"),
        attr("placeholder", placeholder),
        attr("autocomplete", "off"),
        attr("autocapitalize", code.then_some("none")),
        attr("autocorrect", code.then_some("off")),
        attr("spellcheck", code.then_some("false")),
        attr("aria-autocomplete", "list"),
        attr("aria-expanded", shown.to_string()),
        attr("aria-controls", shown.then(|| list_id.clone())),
        attr(
            "aria-activedescendant",
            shown.then(|| state.active_id()).flatten(),
        ),
    ];
    let name = label.unwrap_or_else(|| "Proposals".into());
    rsx! {
        div {
            class: "dxc-input",
            "data-size": size.name(),
            "data-mono": code.then_some("true"),
            "data-invalid": wiring.invalid.then_some("true"),
            "data-disabled": wiring.disabled.then_some("true"),
            "data-read-only": wiring.read_only.then_some("true"),
            onmounted: move |event| frame.set(event),
            onclick: move |_| async move { node.focus().await },
            if let Some(icon) = icon { IconSlot { icon } }
            RawField {
                class: "dxc-text", kind: "text", value: query(), wiring: wiring.clone(), node, autofocus, attributes,
                on_input: typed, on_change, onkeydown,
                onblur: close,
            }
            if loading { span { class: "dxc-spinner", aria_hidden: "true" } }
        }
        if shown {
            Floating {
                anchor: Anchor::Node(frame), label: name.clone(), role: "presentation", gap: 4.0, fit_anchor: true,
                focus: FocusUse::Keep, sheet: false, on_close: close,
                div { class: "dxc-picks",
                    div { class: "dxc-picks-body",
                        Rows { state, label: name, list_id, selected, multiple: false, on_line, loading, error, on_retry }
                    }
                }
            }
        }
    }
}
