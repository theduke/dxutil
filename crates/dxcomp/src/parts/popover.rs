use dioxus::prelude::*;

use super::{Align, Anchor, Floating, FocusUse, Side, TabEnd};
use crate::dom::use_node_ref;

/// Free content next to its trigger, such as filters or details.
///
/// The trigger opens it by setting `open`; pass `popup: Popup::dialog(open())` to a
/// [`super::Button`]. The content is drawn only while it is open, and `autofocus` on a field
/// in it takes the focus.
#[component]
pub fn Popover(
    /// Names it for assistive technology.
    label: String,
    trigger: Element,
    open: Signal<bool>,
    #[props(default)] side: Side,
    #[props(default)] align: Align,
    /// In pixels. Without it, as wide as the content.
    #[props(default)]
    width: Option<f64>,
    /// Keeps the Tab key inside.
    #[props(default)]
    modal: bool,
    /// Leaves focus and marked text where they are, see [`Floating`].
    #[props(default)]
    keep_selection: bool,
    /// Stays in view below the content.
    #[props(default)]
    footer: Option<Element>,
    children: Element,
) -> Element {
    let anchor = use_node_ref();
    let close = use_callback(move |()| open.set(false));
    rsx! {
        span { class: "dxc-anchor", onmounted: move |event| anchor.set(event), {trigger} }
        if open() {
            Floating {
                anchor: Anchor::Node(anchor),
                label: label.clone(), side, align, width,
                focus: if keep_selection { FocusUse::Keep } else { FocusUse::Take },
                sheet: !keep_selection,
                tab_end: if modal { TabEnd::Around } else { TabEnd::Close },
                on_close: close,
                if !keep_selection {
                    // The name of the surface says the same already.
                    div { class: "dxc-sheet-title", aria_hidden: "true", "{label}" }
                }
                div { class: "dxc-popover-body", {children} }
                if let Some(footer) = footer {
                    div { class: "dxc-popover-foot", {footer} }
                }
            }
        }
    }
}
