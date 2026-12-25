use std::collections::HashMap;

use dioxus::prelude::*;

use super::badge::count_text;
use super::link::{follow, href};
use super::tooltip::{TipText, use_tip};
use super::{Icon, IconSlot, Size};
use crate::dom::{Axis, NodeRef, use_node_ref};

/// One option of a [`Segmented`].
#[derive(Clone, Debug, PartialEq)]
pub struct Segment<T> {
    value: T,
    face: Face,
}

/// What an option shows, without the type of its value.
#[derive(Clone, Debug, PartialEq)]
struct Face {
    label: String,
    icon: Option<Icon>,
    count: Option<usize>,
    disabled: bool,
    to: Option<NavigationTarget>,
}

impl<T> Segment<T> {
    pub fn new(value: T, label: impl Into<String>) -> Self {
        let face = Face {
            label: label.into(),
            icon: None,
            count: None,
            disabled: false,
            to: None,
        };
        Self { value, face }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.face.icon = Some(icon);
        self
    }

    pub fn count(mut self, count: usize) -> Self {
        self.face.count = Some(count);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.face.disabled = disabled;
        self
    }

    /// Makes the option a link. Give all options of a control a target, or none.
    pub fn to(mut self, to: impl Into<NavigationTarget>) -> Self {
        self.face.to = Some(to.into());
        self
    }
}

/// Picks one of a few options that are all visible.
///
/// The options are radio buttons, of which the arrow keys pick the next one, or links when
/// they have a target. `value` alone decides which one is shown as picked, so a caller may
/// refuse a change. In a narrow container the row scrolls and keeps the picked option in
/// view.
#[component]
pub fn Segmented<T: Clone + PartialEq + 'static>(
    /// Names the group for assistive technology.
    label: String,
    value: T,
    options: Vec<Segment<T>>,
    #[props(default)] size: Size,
    /// Shows icons only; the labels become names and tooltips. An option without an icon
    /// keeps its label.
    #[props(default)]
    icon_only: bool,
    /// Fills the width of its container with options of equal width.
    #[props(default)]
    wide: bool,
    /// Not called for links.
    #[props(default)]
    on_change: Option<EventHandler<T>>,
) -> Element {
    let view = use_node_ref();
    let mut nodes = use_hook(|| CopyValue::new(HashMap::<usize, NodeRef>::new()));

    let picked = options.iter().position(|option| option.value == value);
    let enabled: Vec<bool> = options.iter().map(|option| !option.face.disabled).collect();
    // One stop for the Tab key: the picked option, else the first that can be picked.
    let stop = picked
        .filter(|index| enabled[*index])
        .or_else(|| enabled.iter().position(|enabled| *enabled));
    let links = options.iter().any(|option| option.face.to.is_some());
    let values: Vec<T> = options.iter().map(|option| option.value.clone()).collect();

    let pick = use_callback(move |index: usize| {
        if let (Some(on_change), Some(value)) = (on_change, values.get(index))
            && picked != Some(index)
        {
            on_change.call(value.clone());
        }
    });
    let on_key = use_callback(move |(index, event): (usize, KeyboardEvent)| {
        if !event.modifiers().is_empty() {
            return;
        }
        let Some(next) = next_option(index, &event.key(), &enabled) else {
            return;
        };
        event.prevent_default();
        pick.call(next);
        let node = nodes.read().get(&next).copied();
        if let Some(node) = node {
            spawn(async move { node.focus().await });
        }
    });
    let on_node = use_callback(move |(index, node): (usize, NodeRef)| {
        nodes.write().insert(index, node);
    });

    // The options are fixed by the caller and have no id of their own, so the place is the key.
    let items = options.into_iter().enumerate().map(|(index, option)| {
        rsx! {
            SegmentItem {
                key: "{index}",
                index,
                face: option.face,
                picked: picked == Some(index),
                tab_stop: stop == Some(index),
                icon_only,
                view,
                on_pick: pick,
                on_key,
                on_node,
            }
        }
    });
    let track = rsx! {
        div { class: "dxc-segmented-track", {items} }
    };
    let onmounted = move |event| view.set(event);
    let wide = wide.then_some("true");
    if links {
        rsx! {
            nav {
                class: "dxc-segmented", aria_label: label,
                "data-size": size.name(), "data-wide": wide, onmounted,
                {track}
            }
        }
    } else {
        rsx! {
            div {
                class: "dxc-segmented", role: "radiogroup", aria_label: label,
                "data-size": size.name(), "data-wide": wide, onmounted,
                {track}
            }
        }
    }
}

#[component]
fn SegmentItem(
    index: usize,
    face: Face,
    picked: bool,
    tab_stop: bool,
    icon_only: bool,
    view: NodeRef,
    on_pick: Callback<usize>,
    on_key: Callback<(usize, KeyboardEvent)>,
    on_node: Callback<(usize, NodeRef)>,
) -> Element {
    let node = use_node_ref();
    use_effect(use_reactive!(|picked| {
        if picked && node.is_mounted() && view.is_mounted() {
            spawn(async move { node.reveal(view, Axis::Horizontal, 12.0).await });
        }
    }));
    let onmounted = move |event| {
        node.set(event);
        on_node.call((index, node));
    };

    let Face {
        label,
        icon,
        count,
        disabled,
        to,
    } = face;
    let bare = icon_only && icon.is_some();
    let name = bare.then(|| label.clone());
    let tip = use_tip();
    let onpointerenter = move |event: PointerEvent| {
        if bare {
            tip.enter(&event);
        }
    };
    let onpointerleave = move |_| tip.hide();
    let onpointerdown = move |_| tip.press();
    let onfocus = move |_| {
        if bare {
            tip.focus();
        }
    };
    let onblur = move |_| tip.hide();
    let tip_text = rsx! {
        if let Some(text) = name.clone() {
            TipText { tip, anchor: node, text }
        }
    };
    let content = rsx! {
        if let Some(icon) = icon { IconSlot { icon } }
        if !bare { span { "{label}" } }
        if let Some(count) = count {
            span { class: "dxc-segment-count", {count_text(count, None)} }
        }
    };
    if let Some(to) = to {
        return rsx! {
            a {
                class: "dxc-segment",
                href: (!disabled).then(|| href(&to)),
                role: disabled.then_some("link"),
                                aria_label: name,
                aria_current: picked.then_some("page"),
                aria_disabled: disabled.then_some("true"),
                "data-picked": picked.then_some("true"),
                onmounted, onpointerenter, onpointerleave, onpointerdown, onfocus, onblur,
                onclick: move |event| {
                    if !disabled { follow(event, &to, None); }
                },
                {content}
            }
            {tip_text}
        };
    }
    rsx! {
        button {
            class: "dxc-segment",
            r#type: "button",
            role: "radio",
            disabled,
            tabindex: if tab_stop { "0" } else { "-1" },
                        aria_label: name,
            aria_checked: picked.to_string(),
            "data-picked": picked.then_some("true"),
            onmounted, onpointerenter, onpointerleave, onpointerdown, onfocus, onblur,
            onclick: move |_| on_pick.call(index),
            onkeydown: move |event| on_key.call((index, event)),
            {content}
        }
        {tip_text}
    }
}

/// The option that a key picks, going around at the ends and past disabled ones.
pub(super) fn next_option(from: usize, key: &Key, enabled: &[bool]) -> Option<usize> {
    let len = enabled.len();
    let usable = |index: &usize| enabled[*index];
    match key {
        Key::ArrowRight | Key::ArrowDown => (1..=len).map(|n| (from + n) % len).find(usable),
        Key::ArrowLeft | Key::ArrowUp => (1..=len).map(|n| (from + len - n) % len).find(usable),
        Key::Home => (0..len).find(usable),
        Key::End => (0..len).rev().find(usable),
        _ => None,
    }
}
