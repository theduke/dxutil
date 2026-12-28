//! The surface under dialog and sheet.
use dioxus::prelude::*;

use super::super::{FocusUse, toast::ToastHost};
use crate::dom::{self, NodeRef, OverlayEvents, use_node_ref, use_overlay};

/// Where the surface is. On a phone all of them are at the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Center,
    Bottom,
    Left,
    Right,
}

impl Place {
    const fn name(self) -> &'static str {
        match self {
            Self::Center => "center",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

/// A surface over the window, drawn as long as it is open.
///
/// It is written where it belongs and sees the contexts of that place. Clicks and plain keys
/// in it do not reach the elements around it.
#[component]
pub(super) fn Frame(
    place: Place,
    /// `400`, `520`, `660`, `720` or `full`.
    #[props(default)]
    size: Option<&'static str>,
    #[props(default)] half: bool,
    /// The page behind is dark and cannot be used.
    modal: bool,
    /// Leaves focus, caret and marked text where they are.
    #[props(default)]
    keep_selection: bool,
    role: &'static str,
    #[props(default)] labelledby: Option<String>,
    /// Its name, if nothing in it shows one.
    #[props(default)]
    label: Option<String>,
    #[props(default)] describedby: Option<String>,
    /// Escape and the back button.
    on_close: Callback<()>,
    /// A press on the dark ground.
    #[props(default)]
    on_outside: Option<Callback<()>>,
    /// The height of the window that stays free, whenever it changes.
    #[props(default)]
    on_free_height: Option<Callback<f64>>,
    /// Pixels that a finger has moved it down.
    #[props(default)]
    drag: f64,
    #[props(default)] layer: Option<NodeRef>,
    #[props(default)] onkeydown: Option<Callback<KeyboardEvent>>,
    node: NodeRef,
    children: Element,
) -> Element {
    let own_layer = use_node_ref();
    let layer = layer.unwrap_or(own_layer);
    let mut covered = use_signal(|| 0.0_f64);
    let mut reported = use_hook(|| CopyValue::new(None::<f64>));
    let update = use_callback(move |()| {
        let below = dom::covered_below();
        if *covered.peek() != below {
            covered.set(below);
        }
        let Some(on_free_height) = on_free_height else {
            return;
        };
        spawn(async move {
            if let (Some(view), Some(panel)) = (dom::viewport(layer).await, node.rect().await) {
                let free = (view.height - panel.height).max(0.0).round();
                if reported.replace(Some(free)) != Some(free) {
                    on_free_height.call(free);
                }
            }
        });
    });
    let overlay = use_overlay(OverlayEvents {
        on_close: Some(on_close),
        light: false,
        modal,
        on_move: update,
        opener: None,
        focus: match keep_selection {
            true => FocusUse::Keep,
            false => FocusUse::Take,
        },
    });
    let shown = overlay.clone();
    let noting = overlay.clone();
    use_effect(move || {
        if layer.is_mounted() && node.is_mounted() {
            update.call(());
            if !keep_selection {
                let shown = shown.clone();
                spawn(async move { shown.take_focus(node).await });
            }
        }
    });

    // The browser keeps the Tab key in a modal dialog.
    let trap = modal && !dom::TOP_LAYER;
    let keep = move |event: MouseEvent| {
        if keep_selection {
            event.prevent_default();
        }
    };
    let style = format!("--d-covered: {}px; --d-drag: {}px;", covered(), drag);
    rsx! {
        dialog {
            class: "dxc-layer dxc-stage",
            popover: (dom::TOP_LAYER && !modal).then_some("manual"),
            open: !dom::TOP_LAYER,
            role,
            aria_modal: modal.then_some("true"),
            aria_label: label,
            aria_labelledby: labelledby,
            aria_describedby: describedby,
            "data-place": place.name(),
            "data-size": size,
            "data-half": half.then_some("true"),
            "data-modal": modal.then_some("true"),
            "data-dragging": (drag > 0.0).then_some("true"),
            "data-fallback": (!dom::TOP_LAYER).then_some("true"),
            style,
            onmounted: move |event| {
                overlay.show(&event.data());
                layer.set(event);
            },
            onfocusin: move |_| noting.note_focus(),
            onclick: move |event| event.stop_propagation(),
            ondoubleclick: move |event| event.stop_propagation(),
            oncontextmenu: move |event| event.stop_propagation(),
            onpointerdown: move |event| event.stop_propagation(),
            onmousedown: move |event| event.stop_propagation(),
            ontouchstart: move |event| event.stop_propagation(),
            onkeydown: move |event| {
                if let Some(onkeydown) = onkeydown {
                    onkeydown.call(event.clone());
                    if !event.propagates() {
                        return;
                    }
                }
                // In the browser the page has seen it before.
                if event.key() == Key::Escape && !event.is_composing() && dom::dismiss_top() {
                    event.prevent_default();
                    event.stop_propagation();
                } else if modal
                    || !event.modifiers().intersects(Modifiers::CONTROL | Modifiers::META | Modifiers::ALT)
                {
                    // The page behind cannot be used, so its shortcuts cannot either.
                    event.stop_propagation();
                }
            },
            if modal {
                div {
                    class: "dxc-scrim",
                    onclick: move |_| {
                        if let Some(on_outside) = on_outside {
                            on_outside.call(());
                        }
                    },
                }
            }
            if trap { div { tabindex: "0", onfocus: move |_| async move { dom::focus_last(node).await } } }
            div {
                class: "dxc-panel",
                tabindex: "-1",
                onmounted: move |event| node.set(event),
                onresize: move |event| {
                    event.stop_propagation();
                    update.call(());
                },
                onmousedown: keep,
                {children}
            }
            if trap { div { tabindex: "0", onfocus: move |_| async move { node.focus().await } } }
            // Nothing outside of a modal dialog can be pressed, so messages come into it.
            if modal { ToastHost {} }
        }
    }
}
