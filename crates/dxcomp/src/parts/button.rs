use dioxus::prelude::*;

use super::link::{follow, href};
use super::tooltip::{TipText, use_tip};
use super::{Icon, IconSlot, Look, Size};
use crate::dom::{NodeRef, use_node_ref};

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

/// What a button opens, for assistive technology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Popup {
    /// `None` for what opens in the page itself.
    kind: Option<&'static str>,
    open: bool,
}

impl Popup {
    pub const fn menu(open: bool) -> Self {
        Self {
            kind: Some("menu"),
            open,
        }
    }

    /// Not a popup but a part of the page, such as the rows below a row.
    pub const fn part(open: bool) -> Self {
        Self { kind: None, open }
    }

    pub const fn dialog(open: bool) -> Self {
        Self {
            kind: Some("dialog"),
            open,
        }
    }

    pub const fn listbox(open: bool) -> Self {
        Self {
            kind: Some("listbox"),
            open,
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
    /// Set while the button can open something.
    #[props(default)]
    popup: Option<Popup>,
    #[props(default)] onkeydown: Option<EventHandler<KeyboardEvent>>,
    #[props(default)] onclick: Option<EventHandler<MouseEvent>>,
    /// The label.
    children: Element,
) -> Element {
    rsx! {
        Control {
            look, size, kind, pressed, pending, disabled, wide, to, new_tab, id, node, popup, onkeydown, onclick,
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
    /// Off inside of a composed control whose keys do the same.
    #[props(default = true)]
    tab_stop: bool,
    /// Set while the button can open something.
    #[props(default)]
    popup: Option<Popup>,
    #[props(default)] onkeydown: Option<EventHandler<KeyboardEvent>>,
    #[props(default)] onclick: Option<EventHandler<MouseEvent>>,
) -> Element {
    let explained = reason.is_some();
    let tooltip = reason.or(tooltip).unwrap_or_else(|| label.clone());
    rsx! {
        Control {
            look, size, kind, pressed, pending, disabled, to, new_tab, id, node, popup, onkeydown, onclick,
            label, tooltip, explained, tab_stop,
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
    #[props(default = true)] tab_stop: bool,
    to: Option<NavigationTarget>,
    new_tab: bool,
    id: Option<String>,
    label: Option<String>,
    tooltip: Option<String>,
    node: Option<NodeRef>,
    popup: Option<Popup>,
    onkeydown: Option<EventHandler<KeyboardEvent>>,
    onclick: Option<EventHandler<MouseEvent>>,
    children: Element,
) -> Element {
    let blocked = pending || disabled;
    // A disabled element would lose the focus when the work starts, and hide its reason.
    let removed = disabled && !explained && !pending;
    let own_node = use_node_ref();
    let node = node.unwrap_or(own_node);
    let onmounted = move |event| node.set(event);
    // The tooltip of an open popup would lie over it.
    let has_tip = tooltip.is_some() && !popup.is_some_and(|popup| popup.open);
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
    let onkeydown = move |event: KeyboardEvent| {
        tip.hide();
        if let Some(onkeydown) = onkeydown {
            onkeydown.call(event);
        }
    };
    // The name does not repeat what the description says.
    let description = tooltip.clone().filter(|text| label.as_ref() != Some(text));
    let content = rsx! {
        {children}
        if overlay {
            span { class: "dxc-button-overlay", Spinner {} }
        }
    };
    let tip_text = rsx! {
        if has_tip && let Some(text) = tooltip {
            TipText { tip, anchor: node, text }
        }
    };
    let Some(to) = to else {
        return rsx! {
            button {
                class: "dxc-button",
                id,
                r#type: kind.name(),
                disabled: removed,
                tabindex: (!tab_stop).then_some("-1"),
                "aria-description": description,
                aria_label: label,
                aria_pressed: pressed.map(|pressed| pressed.to_string()),
                aria_disabled: (blocked && !removed).then_some("true"),
                aria_busy: pending.then_some("true"),
                "data-look": look.name(),
                "data-size": size.name(),
                "data-icon-only": icon_only.then_some("true"),
                "data-wide": wide.then_some("true"),
                "data-overlay": overlay.then_some("true"),
                aria_haspopup: popup.and_then(|popup| popup.kind),
                aria_expanded: popup.map(|popup| popup.open.to_string()),
                onmounted,
                onpointerenter,
                onpointerleave,
                onpointerdown,
                onfocus,
                onblur,
                onkeydown,
                onclick: move |event| {
                    if blocked {
                        // Also keeps a second Enter from sending the form again.
                        event.prevent_default();
                        if explained && has_tip {
                            tip.tell();
                        }
                    } else if let Some(onclick) = onclick {
                        onclick.call(event);
                    }
                },
                {content}
            }
            {tip_text}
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
            "aria-description": description,
            aria_label: label,
            aria_disabled: blocked.then_some("true"),
            aria_busy: pending.then_some("true"),
            "data-look": look.name(),
            "data-size": size.name(),
            "data-icon-only": icon_only.then_some("true"),
            "data-wide": wide.then_some("true"),
            "data-overlay": overlay.then_some("true"),
            onmounted,
            onpointerenter,
            onpointerleave,
            onpointerdown,
            onfocus,
            onblur,
            onkeydown,
            onclick: move |event| {
                if blocked {
                    event.prevent_default();
                    if explained && has_tip {
                        tip.tell();
                    }
                } else {
                    follow(event, &to, new_tab, onclick);
                }
            },
            {content}
        }
        {tip_text}
    }
}

#[component]
fn Spinner() -> Element {
    rsx! {
        span { class: "dxc-spinner", aria_hidden: "true" }
    }
}
