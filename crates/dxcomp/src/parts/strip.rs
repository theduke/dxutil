//! A row of options with one stop for the Tab key: the common part of [`super::Segmented`] and
//! [`super::Tabs`].
use std::collections::HashMap;

use dioxus::prelude::*;

use super::badge::count_text;
use super::link::{follow, href};
use super::tooltip::{TipText, use_tip};
use super::{Icon, IconSlot, Size};
use crate::dom::{Axis, NodeRef, use_node_ref};

/// What an option shows, without the type of its value.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Face {
    pub(super) label: String,
    pub(super) detail: Option<String>,
    pub(super) icon: Option<Icon>,
    pub(super) picture: Option<Icon>,
    pub(super) count: Option<usize>,
    pub(super) disabled: bool,
    pub(super) reason: Option<String>,
    pub(super) to: Option<NavigationTarget>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StripKind {
    Segmented,
    Tabs,
}

/// Which options show their label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Labels {
    All,
    Picked,
    None,
}

#[component]
pub(super) fn Strip(
    kind: StripKind,
    label: String,
    faces: Vec<Face>,
    picked: Option<usize>,
    size: Size,
    labels: Labels,
    wide: bool,
    /// Prefix of the ids that a tab panel refers to.
    #[props(default)]
    id: Option<String>,
    on_pick: Callback<usize>,
) -> Element {
    let view = use_node_ref();
    let mut nodes = use_hook(|| CopyValue::new(HashMap::<usize, NodeRef>::new()));
    // An option with a reason can be reached, so that the reason can.
    let reachable: Vec<bool> = faces
        .iter()
        .map(|face| !face.disabled || face.reason.is_some())
        .collect();
    let blocked: Vec<bool> = faces.iter().map(|face| face.disabled).collect();
    // One stop for the Tab key: the picked option, else the first that can be picked.
    let stop = picked
        .filter(|index| reachable[*index])
        .or_else(|| reachable.iter().position(|reachable| *reachable));
    let links = faces.iter().any(|face| face.to.is_some());

    let pick = use_callback(move |index: usize| {
        if picked != Some(index) && !blocked[index] {
            on_pick.call(index);
        }
    });
    let on_key = use_callback(move |(index, event): (usize, KeyboardEvent)| {
        // Up and down stay with the page, except where the options are radio buttons.
        let across = matches!(event.key(), Key::ArrowUp | Key::ArrowDown);
        if !event.modifiers().is_empty() || (across && kind == StripKind::Tabs) {
            return;
        }
        let Some(next) = next_option(index, &event.key(), &reachable) else {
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

    let mut hidden = use_signal(|| (false, false));
    let measure = move || {
        spawn(async move {
            let next = view.hidden_sides().await;
            if *hidden.peek() != next {
                hidden.set(next);
            }
        });
    };
    let (before, after) = hidden();

    let class = match kind {
        StripKind::Segmented => "dxc-segmented",
        StripKind::Tabs => "dxc-tabs",
    };
    let track = match kind {
        StripKind::Segmented => "dxc-segmented-track",
        StripKind::Tabs => "dxc-tabs-track",
    };
    // The options are fixed by the caller and have no id of their own, so the place is the key.
    let items = faces.into_iter().enumerate().map(|(index, face)| {
        let bare = match labels {
            Labels::All => false,
            Labels::Picked => picked != Some(index),
            Labels::None => true,
        };
        rsx! {
            StripItem {
                key: "{index}",
                kind, index, picked: picked == Some(index), tab_stop: stop == Some(index),
                bare: bare && face.icon.is_some(), face, view, id: id.clone(),
                on_pick: pick, on_key, on_node,
            }
        }
    });
    let content = rsx! {
        div { class: track, role: (kind == StripKind::Tabs && !links).then_some("presentation"),
            onresize: move |event| {
                event.stop_propagation();
                measure();
            },
            {items}
        }
    };
    let onmounted = move |event| view.set(event);
    let onscroll = move |_| measure();
    let onresize = move |_| measure();
    let wide = wide.then_some("true");
    let before = before.then_some("true");
    let after = after.then_some("true");
    if links {
        rsx! {
            nav {
                class, aria_label: label,
                "data-size": size.name(), "data-wide": wide, "data-before": before, "data-after": after,
                onmounted, onscroll, onresize,
                {content}
            }
        }
    } else {
        rsx! {
            div {
                class, aria_label: label,
                role: match kind { StripKind::Segmented => "radiogroup", StripKind::Tabs => "tablist" },
                "data-size": size.name(), "data-wide": wide, "data-before": before, "data-after": after,
                onmounted, onscroll, onresize,
                {content}
            }
        }
    }
}

#[component]
fn StripItem(
    kind: StripKind,
    index: usize,
    face: Face,
    picked: bool,
    tab_stop: bool,
    /// Shows only the icon.
    bare: bool,
    view: NodeRef,
    id: Option<String>,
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
        detail,
        icon,
        picture,
        count,
        disabled,
        reason,
        to,
    } = face;
    let name = bare.then(|| label.clone());
    let explained = disabled && reason.is_some();
    let removed = disabled && !explained;
    let description = reason.clone().filter(|_| disabled);
    let has_tip = bare || explained;
    let tip_label = match (explained, bare) {
        (true, true) => reason.map(|reason| format!("{label}. {reason}")),
        (true, false) => reason,
        (false, bare) => bare.then(|| label.clone()),
    };
    let tall = detail.is_some() || picture.is_some();
    let tip = use_tip();
    let onpointerenter = move |event: PointerEvent| {
        if has_tip {
            tip.enter(&event);
        }
    };
    let onpointerleave = move |_| tip.leave();
    let onpointerdown = move |_| tip.press();
    let onfocus = move |_| {
        node.note_focus();
        if has_tip {
            tip.focus();
        }
    };
    let onblur = move |_| {
        node.note_blur();
        tip.hide();
    };
    let tip_text = rsx! {
        if let Some(text) = tip_label {
            TipText { tip, anchor: node, text }
        }
    };
    let content = rsx! {
        if let Some(picture) = picture {
            span { class: "dxc-segment-picture", aria_hidden: "true", {(picture.0)()} }
        }
        if let Some(icon) = icon { IconSlot { icon } }
        if !bare {
            span { class: "dxc-segment-text",
                span { "{label}" }
                if let Some(detail) = detail { span { class: "dxc-segment-detail", "{detail}" } }
            }
        }
        if let Some(count) = count {
            span { class: "dxc-segment-count", {count_text(count, None)} }
        }
    };
    let class = match kind {
        StripKind::Segmented => "dxc-segment",
        StripKind::Tabs => "dxc-tab",
    };
    let tab = kind == StripKind::Tabs;
    if let Some(to) = to {
        return rsx! {
            a {
                class,
                href: (!disabled).then(|| href(&to)),
                role: disabled.then_some("link"),
                tabindex: explained.then_some("0"),
                aria_label: name,
                "aria-description": description,
                aria_current: picked.then_some("page"),
                aria_disabled: disabled.then_some("true"),
                "data-picked": picked.then_some("true"),
                "data-bare": bare.then_some("true"),
                "data-tall": tall.then_some("true"),
                onmounted, onpointerenter, onpointerleave, onpointerdown, onfocus, onblur,
                onclick: move |event| {
                    if !disabled {
                        follow(event, &to, false, None);
                    } else if explained {
                        tip.tell();
                    }
                },
                {content}
            }
            {tip_text}
        };
    }
    rsx! {
        button {
            class,
            r#type: "button",
            role: if tab { "tab" } else { "radio" },
            // Only the picked tab has a panel, and the panel is named by it.
            id: id.as_ref().filter(|_| picked).map(|id| format!("{id}-tab")),
            aria_controls: id.as_ref().filter(|_| picked).map(|id| format!("{id}-panel")),
            disabled: removed,
            aria_disabled: explained.then_some("true"),
            tabindex: if tab_stop { "0" } else { "-1" },
            aria_label: name,
            "aria-description": description,
            aria_checked: (!tab).then(|| picked.to_string()),
            aria_selected: tab.then(|| picked.to_string()),
            "data-picked": picked.then_some("true"),
            "data-bare": bare.then_some("true"),
            "data-tall": tall.then_some("true"),
            onmounted, onpointerenter, onpointerleave, onpointerdown, onfocus, onblur,
            onclick: move |_| {
                if explained { tip.tell(); }
                on_pick.call(index);
            },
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
