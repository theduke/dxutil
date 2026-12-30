//! The layer under popover, menu and tooltip.
use dioxus::prelude::*;

mod place;

pub use place::{Align, Placement, Side, place};

use crate::dom::{self, NodeRef, OverlayEvents, Rect, use_node_ref, use_overlay};

/// What an overlay belongs to.
#[derive(Clone, Copy, PartialEq)]
pub enum Anchor {
    /// An element. The overlay follows it when the page scrolls.
    Node(NodeRef),
    /// A place in the window, for example of the pointer.
    Rect(Rect),
    /// The text caret or the marked text. Browser only, elsewhere it is at the bottom.
    Caret,
}

impl Anchor {
    pub const fn point(x: f64, y: f64) -> Self {
        Self::Rect(Rect::point(x, y))
    }

    async fn rect(self) -> Option<Rect> {
        match self {
            Self::Node(node) => node.rect().await,
            Self::Rect(rect) => Some(rect),
            Self::Caret => dom::caret(),
        }
    }
}

/// What the Tab key does at the end of an overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabEnd {
    /// Closes it, and the focus is where it was before.
    #[default]
    Close,
    /// Starts again, so that the focus stays inside.
    Around,
}

/// What an overlay does with the focus of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusUse {
    /// Takes it, and gives it back in the end.
    #[default]
    Take,
    /// Takes it only when somebody presses in it, for example to mark text. For what the pointer
    /// has opened to be read.
    Leave,
    /// Leaves the focus, the caret and the marked text of the page where they are, also when the
    /// pointer presses something in it. Whoever has the focus forwards the keys.
    Keep,
}

/// A surface next to an anchor, above everything else, as long as it is drawn.
///
/// It is written where it belongs and sees the contexts of that place. Clicks and plain keys
/// in it do not reach the elements around it. Escape closes the innermost one first, a press
/// outside closes it, and the focus returns. On a phone it is a sheet at the bottom, unless
/// `sheet` is off.
///
/// Elements around it must not have `transform`, `filter` or `contain: layout`; outside of
/// the browser these would capture it.
#[component]
pub fn Floating(
    anchor: Anchor,
    /// Names it for assistive technology.
    label: String,
    #[props(default = "dialog")] role: &'static str,
    #[props(default)] id: Option<String>,
    #[props(default)] side: Side,
    #[props(default)] align: Align,
    #[props(default = 6.0)] gap: f64,
    /// Width of the content in pixels. Without it, as wide as needed.
    #[props(default)]
    width: Option<f64>,
    /// At least as wide as the anchor.
    #[props(default)]
    fit_anchor: bool,
    #[props(default)] focus: FocusUse,
    #[props(default)] tab_end: TabEnd,
    #[props(default = true)] sheet: bool,
    /// Catches a press outside where the page cannot be asked. Off for what only the pointer
    /// has opened.
    #[props(default = true)]
    scrim: bool,
    /// The id of the active row, for a surface with rows.
    #[props(default)]
    active: Option<String>,
    /// Keys that nothing inside has handled.
    #[props(default)]
    onkeydown: Option<EventHandler<KeyboardEvent>>,
    /// The pointer came onto the surface, or onto one that a row of it has opened.
    #[props(default)]
    on_enter: Option<Callback<()>>,
    /// The surface itself, for example to scroll in it.
    #[props(default)]
    node: Option<NodeRef>,
    on_close: Callback<()>,
    children: Element,
) -> Element {
    let own_node = use_node_ref();
    let panel = node.unwrap_or(own_node);
    let (layer, placement, update) = use_placement(anchor, panel, side, align, gap);
    let overlay = use_overlay(OverlayEvents {
        on_close: Some(on_close),
        light: true,
        modal: false,
        on_move: update,
        opener: match anchor {
            Anchor::Node(node) => Some(node),
            Anchor::Rect(_) | Anchor::Caret => None,
        },
        focus,
    });

    // A layer can take the focus once it is shown, which `layer` tells.
    let shown = overlay.clone();
    let noting = overlay.clone();
    use_effect(move || {
        if focus == FocusUse::Take && layer.is_mounted() && panel.is_mounted() {
            let shown = shown.clone();
            spawn(async move { shown.take_focus(panel).await });
        }
    });

    let at_end = move |_| {
        if tab_end == TabEnd::Close {
            on_close.call(());
        } else {
            spawn(async move { panel.focus().await });
        }
    };
    let at_start = move |_| {
        if tab_end == TabEnd::Close {
            on_close.call(());
        } else {
            spawn(async move { dom::focus_last(panel).await });
        }
    };
    let keep = move |event: MouseEvent| {
        if focus == FocusUse::Keep {
            event.prevent_default();
        }
    };
    let sentinel = (focus == FocusUse::Take).then_some(());
    let anchor_width = placement().filter(|_| fit_anchor).map(|(_, width)| width);
    rsx! {
        div {
            class: "dxc-layer",
            popover: dom::TOP_LAYER.then_some("manual"),
            "data-sheet": sheet.then_some("true"),
            "data-fallback": (!dom::TOP_LAYER).then_some("true"),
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
                // In the browser the page has seen it before.
                if event.key() == Key::Escape && !event.is_composing() && dom::dismiss_top() {
                    event.prevent_default();
                    event.stop_propagation();
                    return;
                }
                if let Some(onkeydown) = onkeydown && event.default_action_enabled() {
                    onkeydown.call(event.clone());
                }
                // Shortcuts of the application go on, single letters do not.
                if !event.modifiers().intersects(Modifiers::CONTROL | Modifiers::META | Modifiers::ALT) {
                    event.stop_propagation();
                }
            },
            if scrim {
                div {
                    class: "dxc-scrim",
                    onmousedown: keep,
                    onclick: move |_| on_close.call(()),
                    oncontextmenu: move |event| {
                        event.prevent_default();
                        on_close.call(());
                    },
                }
            }
            if sentinel.is_some() { div { tabindex: "0", onfocus: at_start } }
            div {
                class: "dxc-floating",
                id,
                role,
                tabindex: "-1",
                aria_label: label,
                aria_modal: (tab_end == TabEnd::Around).then_some("true"),
                aria_activedescendant: active,
                "data-side": placement().map(|(placement, _)| placement.side.name()),
                "data-placing": placement().is_none().then_some("true"),
                style: style(placement(), width, anchor_width),
                onmounted: move |event| panel.set(event),
                onresize: move |event| {
                    event.stop_propagation();
                    update.call(());
                },
                onmousedown: keep,
                onpointerenter: move |_| if let Some(on_enter) = on_enter { on_enter.call(()) },
                {children}
            }
            if sentinel.is_some() { div { tabindex: "0", onfocus: at_end } }
        }
    }
}

/// A text next to an element. The pointer may go to it, for example to read it with a
/// magnifier; it closes when the pointer leaves it, and with Escape.
#[component]
pub(crate) fn FloatingText(
    anchor: NodeRef,
    side: Side,
    text: String,
    on_enter: Callback<()>,
    on_close: Callback<()>,
) -> Element {
    dom::use_escape(on_close);
    let panel = use_node_ref();
    let (layer, placement, update) =
        use_placement(Anchor::Node(anchor), panel, side, Align::Center, 6.0);
    let overlay = use_overlay(OverlayEvents {
        on_close: None,
        light: false,
        modal: false,
        on_move: update,
        opener: None,
        focus: FocusUse::Keep,
    });
    rsx! {
        div {
            class: "dxc-layer",
            popover: dom::TOP_LAYER.then_some("manual"),
            "data-fallback": (!dom::TOP_LAYER).then_some("true"),
            onmounted: move |event| {
                overlay.show(&event.data());
                layer.set(event);
            },
            div {
                class: "dxc-floating dxc-tooltip",
                role: "tooltip",
                "data-side": placement().map(|(placement, _)| placement.side.name()),
                "data-placing": placement().is_none().then_some("true"),
                style: style(placement(), None, None),
                onmounted: move |event| panel.set(event),
                onpointerenter: move |_| on_enter.call(()),
                onpointerleave: move |_| on_close.call(()),
                "{text}"
            }
        }
    }
}

type Placed = Signal<Option<(Placement, f64)>>;

/// The layer, the place with the width of the anchor, and a callback that computes it again.
fn use_placement(
    anchor: Anchor,
    panel: NodeRef,
    side: Side,
    align: Align,
    gap: f64,
) -> (NodeRef, Placed, Callback<()>) {
    let layer = use_node_ref();
    let mut placed: Placed = use_signal(|| None);
    let update = use_callback(move |()| {
        spawn(async move {
            let (Some(view), Some(size), Some(height)) = (
                dom::viewport(layer).await,
                panel.rect().await,
                panel.content_height().await,
            ) else {
                return;
            };
            let at = anchor.rect().await.unwrap_or_else(|| {
                Rect::point(view.x + (view.width - size.width) / 2.0, view.bottom())
            });
            let before = *placed.peek();
            // It does not change sides while it is open just because it got shorter.
            let side = before.map_or(side, |(before, _)| before.side);
            let mut next = place(at, (size.width, height), view, side, align, gap);
            // It stays where it is while the caret moves on in the line.
            if let (Anchor::Caret, Some((before, _))) = (anchor, before) {
                next.x = before.x.min(view.right() - size.width).max(view.x);
            }
            if before != Some((next, at.width)) {
                placed.set(Some((next, at.width)));
            }
        });
    });
    use_effect(use_reactive!(|anchor| {
        let _ = anchor;
        if layer.is_mounted() && panel.is_mounted() {
            update.call(());
        }
    }));
    (layer, placed, update)
}

fn style(
    placement: Option<(Placement, f64)>,
    width: Option<f64>,
    min_width: Option<f64>,
) -> Option<String> {
    let mut style = String::new();
    if let Some((place, _)) = placement {
        style = format!(
            "--f-x: {}px; --f-y: {}px; --f-height: {}px;",
            place.x.round(),
            place.y.round(),
            place.max_height.floor()
        );
    }
    if let Some(width) = width {
        style += &format!("--f-width: {width}px;");
    }
    if let Some(width) = min_width {
        style += &format!("--f-min-width: {width}px;");
    }
    (!style.is_empty()).then_some(style)
}
