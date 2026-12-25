use dioxus::prelude::*;

use super::link::{follow, href};
use super::{Icon, IconSlot, Look, Size};
use crate::dom::NodeRef;

/// What a button does in the form around it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
    #[default]
    Button,
    Submit,
    Reset,
}

impl ButtonKind {
    const fn name(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Submit => "submit",
            Self::Reset => "reset",
        }
    }
}

/// A labelled action, or with `to` a link that looks like one.
///
/// While `pending` it keeps its width and the focus, shows a spinner and ignores clicks. The
/// caller owns the operation and announces its result.
#[component]
pub fn Button(
    #[props(default)] look: Look,
    #[props(default)] size: Size,
    #[props(default)] kind: ButtonKind,
    #[props(default)] icon: Option<Icon>,
    #[props(default)] end_icon: Option<Icon>,
    /// Makes it a toggle.
    #[props(default)]
    pressed: Option<bool>,
    #[props(default)] pending: bool,
    #[props(default)] disabled: bool,
    /// Why it is disabled. The button then stays reachable by keyboard, so that the reason is.
    #[props(default)]
    reason: Option<String>,
    /// Fills the width of its container.
    #[props(default)]
    wide: bool,
    /// Makes it a link. `onclick` runs first and may call `prevent_default`.
    #[props(default)]
    to: Option<NavigationTarget>,
    #[props(default)] new_tab: bool,
    #[props(default)] id: Option<String>,
    /// A handle to focus or measure the button.
    #[props(default)]
    node: Option<NodeRef>,
    #[props(default)] onclick: Option<EventHandler<MouseEvent>>,
    /// The label.
    children: Element,
) -> Element {
    rsx! {
        Control {
            look, size, kind, pressed, pending, disabled, wide, to, new_tab, id, node, onclick,
            tooltip: reason.clone(),
            explained: reason.is_some(),
            // Without an icon that it can replace, the spinner lies over the label.
            overlay: pending && icon.is_none(),
            if let Some(icon) = icon {
                if pending { Spinner {} } else { IconSlot { icon } }
            }
            span { class: "dxc-button-label", {children} }
            if let Some(icon) = end_icon { IconSlot { icon } }
        }
    }
}

/// An action that shows only an icon. `label` names it and is its tooltip.
#[component]
pub fn IconButton(
    label: String,
    icon: Icon,
    #[props(default = Look::Ghost)] look: Look,
    #[props(default)] size: Size,
    #[props(default)] kind: ButtonKind,
    /// Makes it a toggle. The label then names what is on or off and does not change.
    #[props(default)]
    pressed: Option<bool>,
    #[props(default)] pending: bool,
    #[props(default)] disabled: bool,
    /// Why it is disabled, see [`Button`].
    #[props(default)]
    reason: Option<String>,
    /// Another text than the label, for example with the shortcut.
    #[props(default)]
    tooltip: Option<String>,
    /// Makes it a link, see [`Button`].
    #[props(default)]
    to: Option<NavigationTarget>,
    #[props(default)] new_tab: bool,
    #[props(default)] id: Option<String>,
    #[props(default)] node: Option<NodeRef>,
    #[props(default)] onclick: Option<EventHandler<MouseEvent>>,
) -> Element {
    let explained = reason.is_some();
    let tooltip = reason.or(tooltip).unwrap_or_else(|| label.clone());
    rsx! {
        Control {
            look, size, kind, pressed, pending, disabled, to, new_tab, id, node, onclick,
            label, tooltip, explained,
            icon_only: true,
            if pending { Spinner {} } else { IconSlot { icon } }
        }
    }
}

/// The element behind both buttons: a `button`, an `a`, or an `a` without an address.
#[component]
fn Control(
    look: Look,
    size: Size,
    kind: ButtonKind,
    pressed: Option<bool>,
    pending: bool,
    disabled: bool,
    explained: bool,
    #[props(default)] wide: bool,
    #[props(default)] icon_only: bool,
    #[props(default)] overlay: bool,
    to: Option<NavigationTarget>,
    new_tab: bool,
    id: Option<String>,
    label: Option<String>,
    tooltip: Option<String>,
    node: Option<NodeRef>,
    onclick: Option<EventHandler<MouseEvent>>,
    children: Element,
) -> Element {
    let blocked = pending || disabled;
    // A disabled element would lose the focus when the work starts, and hide its reason.
    let removed = disabled && !explained && !pending;
    let onmounted = move |event: MountedEvent| {
        if let Some(node) = node {
            node.set(event);
        }
    };
    let content = rsx! {
        {children}
        if overlay {
            span { class: "dxc-button-overlay", Spinner {} }
        }
    };
    let Some(to) = to else {
        return rsx! {
            button {
                class: "dxc-button",
                id,
                r#type: kind.name(),
                disabled: removed,
                title: tooltip,
                aria_label: label,
                aria_pressed: pressed.map(|pressed| pressed.to_string()),
                aria_disabled: (blocked && !removed).then_some("true"),
                aria_busy: pending.then_some("true"),
                "data-look": look.name(),
                "data-size": size.name(),
                "data-icon-only": icon_only.then_some("true"),
                "data-wide": wide.then_some("true"),
                "data-overlay": overlay.then_some("true"),
                onmounted,
                onclick: move |event| {
                    if blocked {
                        // Also keeps a second Enter from sending the form again.
                        event.prevent_default();
                    } else if let Some(onclick) = onclick {
                        onclick.call(event);
                    }
                },
                {content}
            }
        };
    };
    rsx! {
        a {
            class: "dxc-button",
            id,
            // An `a` without an address is no link for the browser, so it says what it is.
            href: (!blocked).then(|| href(&to)),
            role: blocked.then_some("link"),
            tabindex: (blocked && !removed).then_some("0"),
            target: new_tab.then_some("_blank"),
            rel: new_tab.then_some("noopener"),
            title: tooltip,
            aria_label: label,
            aria_disabled: blocked.then_some("true"),
            aria_busy: pending.then_some("true"),
            "data-look": look.name(),
            "data-size": size.name(),
            "data-icon-only": icon_only.then_some("true"),
            "data-wide": wide.then_some("true"),
            "data-overlay": overlay.then_some("true"),
            onmounted,
            onclick: move |event| {
                if blocked {
                    event.prevent_default();
                } else {
                    follow(event, &to, onclick);
                }
            },
            {content}
        }
    }
}

#[component]
fn Spinner() -> Element {
    rsx! {
        span { class: "dxc-spinner", aria_hidden: "true" }
    }
}
