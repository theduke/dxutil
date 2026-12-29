use std::time::Duration;

use dioxus::core::Task;
use dioxus::prelude::*;
use dioxus_sdk_time::sleep;

use super::{Align, Anchor, Floating, FocusUse, Side};
use crate::dom::use_node_ref;

const DELAY: Duration = Duration::from_millis(450);
/// Time for the pointer to get from the element to the card.
const GRACE: Duration = Duration::from_millis(160);

/// A preview of what its content names, after a short rest of the pointer, or with Alt and the
/// down key while something in it has the focus. Never on touch.
///
/// Its text can be marked: the card stays while somebody does that, and as long as text in it is
/// marked. Then a press outside or Escape closes it.
///
/// With the key the focus goes into the card, and Escape brings it back. `content` runs when
/// the card opens, so it may start to load.
#[component]
pub fn HoverCard(
    /// Names the card.
    label: String,
    content: Callback<(), Element>,
    #[props(default = 320.0)] width: f64,
    #[props(default)] side: Side,
    #[props(default)] align: Align,
    children: Element,
) -> Element {
    let mut open = use_signal(|| false);
    let mut by_key = use_signal(|| false);
    let mut waiting = use_hook(|| CopyValue::new(None::<Task>));
    let anchor = use_node_ref();
    let card = use_node_ref();
    let turn = use_callback(move |next: Option<(bool, Duration)>| {
        let task = next.map(|(next, delay)| {
            spawn(async move {
                sleep(delay).await;
                by_key.set(false);
                open.set(next);
            })
        });
        if let Some(before) = waiting.replace(task) {
            before.cancel();
        }
    });
    let close = use_callback(move |()| {
        turn(None);
        open.set(false);
    });
    rsx! {
        span {
            class: "dxc-anchor",
            onmounted: move |event| anchor.set(event),
            // The card is inside of this element, so going there is not leaving it.
            onpointerenter: move |event| {
                if event.pointer_type() == "touch" {
                    return;
                }
                turn((!open()).then_some((true, DELAY)));
            },
            onpointerleave: move |event: PointerEvent| {
                let in_use = by_key() || !event.held_buttons().is_empty() || card.has_marked_text();
                if open() && in_use {
                    return;
                }
                turn(open().then_some((false, GRACE)));
            },
            onpointerdown: move |_| close.call(()),
            onkeydown: move |event| {
                if event.key() == Key::ArrowDown && event.modifiers() == Modifiers::ALT {
                    event.prevent_default();
                    event.stop_propagation();
                    turn(None);
                    by_key.set(true);
                    open.set(true);
                }
            },
            {children}
            if open() {
                Floating {
                    anchor: Anchor::Node(anchor), label, side, align, width,
                    focus: if by_key() { FocusUse::Take } else { FocusUse::Leave }, node: card, sheet: false, scrim: false, on_close: close,
                    div { class: "dxc-popover-body", {content.call(())} }
                }
            }
        }
    }
}
