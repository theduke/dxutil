//! The open list: the text above it, the rail, the rows, and what to say without rows.
use std::time::Duration;

use dioxus::core::Task;
use dioxus::prelude::*;
use dioxus_icons::lucide::{Check, CircleAlert, LayoutGrid, Plus, Search};
use dioxus_sdk_time::sleep;

use super::model::{Line, PickOption, PickSection};
use super::state::{PickState, Rules, use_pick_state};
use crate::dom::{Axis, NodeRef, use_node_ref};
use crate::parts::field::{RawField, Wiring, attr};
use crate::parts::{Button, Icon, IconSlot, Look, Size};

/// A search goes out this long after the last letter.
const SEARCH_WAIT: Duration = Duration::from_millis(150);
/// From here on a list has a field to search in.
const MANY: usize = 9;

/// Choices with a field to search in, for inside of a popover or a menu.
///
/// The focus stays in the field: arrow keys, Ctrl+N and Ctrl+P move through the rows, Enter
/// chooses, and Tab goes through the sections if there are some. [`super::Select`] and
/// [`super::Combobox`] are this list behind a field.
#[component]
pub fn PickList<T: Clone + PartialEq + 'static>(
    label: String,
    options: ReadSignal<Vec<PickOption<T>>>,
    /// What is chosen now.
    selected: ReadSignal<Vec<T>>,
    on_pick: Callback<T>,
    /// Several can be chosen; the rows have check boxes.
    #[props(default)]
    multiple: bool,
    /// Whether there is a field to search in. By itself from nine options on, or if the owner
    /// searches or takes new ones.
    #[props(default)]
    search: Option<bool>,
    #[props(default)] placeholder: Option<String>,
    /// Gets the text, 150 ms after the last letter; `options` are then all that fit. Without
    /// it the list searches by itself.
    #[props(default)]
    on_search: Option<Callback<String>>,
    #[props(default)] loading: bool,
    /// Why there are no options, or not all.
    #[props(default)]
    error: Option<String>,
    #[props(default)] on_retry: Option<Callback<()>>,
    /// Instead of "Nothing to choose yet".
    #[props(default)]
    empty: Option<String>,
    /// Makes something new out of the text.
    #[props(default)]
    on_create: Option<Callback<String>>,
    /// "Create", before the text.
    #[props(default)]
    create_label: Option<String>,
    /// Drawn at the start of a row, in place of its icon: a picture, an avatar.
    #[props(default)]
    lead: Option<Callback<T, Element>>,
    #[props(default)] sections: Vec<PickSection>,
    /// Stays in view below the rows.
    #[props(default)]
    foot: Option<Element>,
    /// Off if something else has the focus.
    #[props(default = true)]
    autofocus: bool,
    /// Backspace without a text, to take the last choice away.
    #[props(default)]
    on_backspace: Option<Callback<()>>,
) -> Element {
    let mut query = use_signal(String::new);
    let mut waiting = use_hook(|| CopyValue::new(None::<Task>));
    let mut has_field = use_hook(|| CopyValue::new(false));
    if !*has_field.peek() {
        has_field.set(search.unwrap_or(
            loading || on_search.is_some() || on_create.is_some() || options.read().len() >= MANY,
        ));
    }
    let has_field = has_field();
    let first = use_hook(|| selected.peek().first().filter(|_| !multiple).cloned());
    let rules = Rules {
        searched: on_search.is_some(),
        create: on_create.is_some(),
        free: false,
    };
    let state = use_pick_state(options, query.into(), first, rules);
    let on_line = use_line(state, on_pick, on_create);
    let on_input = use_callback(move |text: String| {
        query.set(text.clone());
        state.restart();
        if let Some(on_search) = on_search {
            let task = spawn(async move {
                sleep(SEARCH_WAIT).await;
                on_search.call(text);
            });
            if let Some(before) = waiting.replace(Some(task)) {
                before.cancel();
            }
        }
    });
    let key_sections = sections.clone();
    let onkeydown = use_callback(move |event: KeyboardEvent| {
        if state.handle(&event, has_field, &key_sections, on_line) {
            return;
        }
        if event.key() == Key::Backspace
            && query.peek().is_empty()
            && let Some(on_backspace) = on_backspace
        {
            on_backspace.call(());
        }
    });
    let field = use_node_ref();
    let list_id = format!("{}-list", state.id.peek());
    rsx! {
        div {
            class: "dxc-picks",
            "data-rail": (!sections.is_empty()).then_some("true"),
            onkeydown: move |event| {
                // A menu around it must not take the letters. Escape and shortcuts go on.
                let plain = !event.modifiers().intersects(Modifiers::CONTROL | Modifiers::META | Modifiers::ALT);
                if plain && !matches!(event.key(), Key::Escape | Key::Tab) {
                    event.stop_propagation();
                }
            },
            if has_field {
                div { class: "dxc-picks-search",
                    IconSlot { icon: Icon(|| rsx! { Search {} }) }
                    SearchField { state, label: label.clone(), list_id: list_id.clone(), placeholder, autofocus, node: field, on_input, onkeydown }
                    if loading { span { class: "dxc-spinner", aria_hidden: "true" } }
                }
            }
            div { class: "dxc-picks-body",
                if !sections.is_empty() {
                    Rail { state, label: label.clone(), sections: sections.clone(), field }
                }
                Rows {
                    state, label, list_id, selected, multiple, lead, on_line, create_label,
                    focus: (!has_field).then_some(autofocus),
                    onkeydown,
                    loading, error, on_retry, empty,
                }
            }
            if let Some(foot) = foot { div { class: "dxc-picks-foot", {foot} } }
        }
    }
}

/// Turns the line that was chosen into the callback of the owner.
pub(super) fn use_line<T: Clone + PartialEq + 'static>(
    state: PickState<T>,
    on_pick: Callback<T>,
    on_create: Option<Callback<String>>,
) -> Callback<usize> {
    use_callback(move |place: usize| {
        let line = state.lines.peek().get(place).cloned();
        match line {
            Some(Line::Option(index)) => {
                let value = state
                    .options
                    .peek()
                    .get(index)
                    .filter(|option| option.reason.is_none())
                    .map(|option| option.value.clone());
                if let Some(value) = value {
                    on_pick.call(value);
                }
            }
            Some(Line::Create) => {
                let text = state.query.peek().trim().to_string();
                if let Some(on_create) = on_create {
                    on_create.call(text);
                }
            }
            _ => {}
        }
    })
}

#[component]
fn SearchField<T: Clone + PartialEq + 'static>(
    state: PickState<T>,
    label: String,
    list_id: String,
    placeholder: Option<String>,
    autofocus: bool,
    node: NodeRef,
    on_input: Callback<String>,
    onkeydown: Callback<KeyboardEvent>,
) -> Element {
    let wiring = Wiring {
        label: Some(label),
        ..Wiring::default()
    };
    let attributes = vec![
        attr("role", "combobox"),
        attr(
            "placeholder",
            placeholder.unwrap_or_else(|| "Search".into()),
        ),
        attr("autocomplete", "off"),
        attr("autocapitalize", "none"),
        attr("autocorrect", "off"),
        attr("spellcheck", "false"),
        attr("aria-autocomplete", "list"),
        attr("aria-expanded", "true"),
        attr("aria-controls", list_id),
        attr("aria-activedescendant", state.active_id()),
    ];
    rsx! {
        RawField {
            class: "dxc-text", kind: "text", value: (state.query)(), wiring, node, autofocus, attributes,
            on_input, onkeydown,
        }
    }
}

#[component]
fn Rail<T: Clone + PartialEq + 'static>(
    state: PickState<T>,
    label: String,
    sections: Vec<PickSection>,
    field: NodeRef,
) -> Element {
    let current = (state.section)();
    let all = PickSection::new("", "All", Icon(|| rsx! { LayoutGrid {} }));
    rsx! {
        div { class: "dxc-picks-rail", role: "group", aria_label: "Parts of {label}",
            for section in std::iter::once(all).chain(sections) {
                button {
                    key: "{section.id}",
                    class: "dxc-picks-section",
                    r#type: "button",
                    tabindex: "-1",
                    title: "{section.label}",
                    aria_label: section.label.clone(),
                    aria_pressed: (current.as_deref().unwrap_or_default() == section.id).to_string(),
                    onclick: move |_| {
                        state.set_section((!section.id.is_empty()).then(|| section.id.clone()));
                        spawn(async move { field.focus().await });
                    },
                    IconSlot { icon: section.icon }
                }
            }
        }
    }
}

/// The rows, or what to say in their place.
#[component]
pub(super) fn Rows<T: Clone + PartialEq + 'static>(
    state: PickState<T>,
    label: String,
    list_id: String,
    selected: ReadSignal<Vec<T>>,
    multiple: bool,
    #[props(default)] lead: Option<Callback<T, Element>>,
    on_line: Callback<usize>,
    #[props(default)] create_label: Option<String>,
    /// Set if the list itself has the focus; whether it takes it.
    #[props(default)]
    focus: Option<bool>,
    #[props(default)] onkeydown: Option<Callback<KeyboardEvent>>,
    loading: bool,
    error: Option<String>,
    on_retry: Option<Callback<()>>,
    #[props(default)] empty: Option<String>,
) -> Element {
    let list = state.list;
    let count = (state.drawn)();
    let lines = state.lines.read();
    let none = lines.is_empty();
    let query = state.query.read();
    let text = if query.trim().is_empty() {
        empty.unwrap_or_else(|| "Nothing to choose yet".into())
    } else {
        format!("Nothing matches “{}”", query.trim())
    };
    rsx! {
        div {
            class: "dxc-picks-list",
            role: "listbox",
            id: list_id,
            tabindex: if focus.is_some() { "0" } else { "-1" },
            aria_label: label,
            aria_multiselectable: multiple.then_some("true"),
            aria_busy: loading.then_some("true"),
            aria_activedescendant: focus.and(state.active_id()),
            "data-stale": (loading && !none).then_some("true"),
            onmounted: move |event| {
                list.set(event);
                if focus == Some(true) {
                    spawn(async move { list.focus().await });
                }
            },
            onscroll: move |event| state.scrolled(&event),
            onkeydown: move |event| if focus.is_some() && let Some(onkeydown) = onkeydown { onkeydown.call(event) },
            for (place, line) in lines.iter().take(count).enumerate() {
                match line {
                    Line::Heading(text) => rsx! {
                        div { key: "h{text}", class: "dxc-picks-group", role: "presentation", "{text}" }
                    },
                    Line::Option(index) => rsx! {
                        Row { key: "{index}", state, place, index: *index, selected, multiple, lead, on_line }
                    },
                    Line::Create => rsx! {
                        CreateRow { key: "new-{place}", state, place, label: create_label.clone(), on_line }
                    },
                }
            }
            if none && loading {
                for width in ["62%", "45%", "71%", "38%"] {
                    div { key: "{width}", class: "dxc-pick-ghost", span { style: "width: {width}" } }
                }
            }
        }
        // Always there, so that a change is announced.
        div { class: "dxc-picks-say", role: "status",
            if let Some(error) = error {
                span { class: "dxc-picks-error",
                    IconSlot { icon: Icon(|| rsx! { CircleAlert {} }) }
                    span { "{error}" }
                }
                if let Some(on_retry) = on_retry {
                    Button { size: Size::Small, look: Look::Outline, onclick: move |_| on_retry.call(()), "Try again" }
                }
            } else if none && !loading {
                span { "{text}" }
            }
        }
    }
}

/// Whether the line at `place` is the active one, and its element, which the list scrolls to.
fn use_row<T: Clone + PartialEq + 'static>(
    state: PickState<T>,
    place: usize,
) -> (Memo<bool>, NodeRef) {
    let node = use_node_ref();
    let here = use_memo(use_reactive!(|place| (state.place)() == Some(place)));
    use_effect(move || {
        if here() && node.is_mounted() && state.list.is_mounted() && *state.by_key.peek() {
            spawn(async move { node.reveal(state.list, Axis::Vertical, 30.0).await });
        }
    });
    (here, node)
}

#[component]
fn Row<T: Clone + PartialEq + 'static>(
    state: PickState<T>,
    place: usize,
    index: usize,
    selected: ReadSignal<Vec<T>>,
    multiple: bool,
    lead: Option<Callback<T, Element>>,
    on_line: Callback<usize>,
) -> Element {
    let (here, node) = use_row(state, place);
    let options = state.options.read();
    // The options may be shorter while the lines are not yet counted again.
    let Some(option) = options.get(index) else {
        return rsx! {};
    };
    let picked = selected.read().contains(&option.value);
    let detail = option.reason.as_ref().or(option.detail.as_ref());
    rsx! {
        div {
            class: "dxc-pick-row",
            role: "option",
            id: state.line_id(place),
            aria_selected: picked.to_string(),
            aria_disabled: option.reason.is_some().then_some("true"),
            "data-active": here().then_some("true"),
            "data-hue": option.hue.map(|hue| hue.name()),
            onmounted: move |event| node.set(event),
            onpointermove: move |event| {
                let at = event.client_coordinates();
                state.point(place, (at.x, at.y));
            },
            // The field keeps the focus.
            onmousedown: move |event| event.prevent_default(),
            onclick: move |_| on_line.call(place),
            if multiple {
                span { class: "dxc-pick-box", aria_hidden: "true", if picked { Check {} } }
            }
            if let Some(lead) = lead {
                span { class: "dxc-pick-lead", {lead.call(option.value.clone())} }
            } else if let Some(icon) = option.icon {
                IconSlot { icon }
            } else if option.hue.is_some() {
                span { class: "dxc-pick-dot" }
            }
            span { class: "dxc-pick-text",
                span { class: "dxc-pick-label", "{option.label}" }
                if let Some(detail) = detail { span { class: "dxc-pick-detail", "{detail}" } }
            }
            if let Some(end) = &option.end { span { class: "dxc-pick-end", "{end}" } }
            if picked && !multiple {
                span { class: "dxc-pick-mark", IconSlot { icon: Icon(|| rsx! { Check {} }) } }
            }
        }
    }
}

#[component]
fn CreateRow<T: Clone + PartialEq + 'static>(
    state: PickState<T>,
    place: usize,
    label: Option<String>,
    on_line: Callback<usize>,
) -> Element {
    let (here, node) = use_row(state, place);
    let label = label.unwrap_or_else(|| "Create".into());
    rsx! {
        div {
            class: "dxc-pick-row",
            role: "option",
            id: state.line_id(place),
            aria_selected: "false",
            "data-active": here().then_some("true"),
            "data-create": "true",
            onmounted: move |event| node.set(event),
            onpointermove: move |event| {
                let at = event.client_coordinates();
                state.point(place, (at.x, at.y));
            },
            onmousedown: move |event| event.prevent_default(),
            onclick: move |_| on_line.call(place),
            IconSlot { icon: Icon(|| rsx! { Plus {} }) }
            span { class: "dxc-pick-text",
                span { class: "dxc-pick-label", "{label} “{state.query.read().trim()}”" }
            }
        }
    }
}
