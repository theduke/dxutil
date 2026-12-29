use std::cell::Cell;
use std::time::Duration;

use dioxus::core::Task;
use dioxus::prelude::*;
use dioxus_sdk_time::sleep;
use dxutil::time::now_ms;

use super::Side;
use super::floating::FloatingText;
use crate::dom::{NodeRef, focus_is_visible, use_node_ref};

const DELAY: Duration = Duration::from_millis(400);
/// After one tooltip the next shows at once for this long.
const WARM_MS: f64 = 300.0;
/// Time for the pointer to get from the element to the text.
const GRACE: Duration = Duration::from_millis(120);
/// A focus this soon after a press comes from the press.
const PRESS_MS: f64 = 500.0;

thread_local! {
    static LAST_HIDDEN: Cell<f64> = const { Cell::new(f64::NEG_INFINITY) };
    static SHOWN: Cell<Option<Tip>> = const { Cell::new(None) };
}

/// When to show the tooltip of one element.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Tip {
    open: Signal<bool>,
    waiting: CopyValue<Option<Task>>,
    pressed: CopyValue<f64>,
}

pub(crate) fn use_tip() -> Tip {
    Tip {
        open: use_signal(|| false),
        waiting: use_hook(|| CopyValue::new(None)),
        pressed: use_hook(|| CopyValue::new(f64::NEG_INFINITY)),
    }
}

impl Tip {
    /// The pointer is over the element. Touch has no such state.
    pub(crate) fn enter(mut self, event: &PointerEvent) {
        if event.pointer_type() == "touch" {
            return;
        }
        self.stop_waiting();
        if *self.open.peek() {
            return;
        }
        if SHOWN.get().is_some() || now_ms() - LAST_HIDDEN.get() < WARM_MS {
            self.show();
            return;
        }
        let task = spawn(async move {
            sleep(DELAY).await;
            self.show();
        });
        self.waiting.set(Some(task));
    }

    /// The pointer has left the element, perhaps for the text.
    pub(crate) fn leave(mut self) {
        self.stop_waiting();
        if *self.open.peek() {
            let task = spawn(async move {
                sleep(GRACE).await;
                self.hide();
            });
            self.waiting.set(Some(task));
        }
    }

    /// The pointer is over the text.
    fn stay(self) {
        self.stop_waiting();
    }

    fn show(mut self) {
        // One at a time.
        if let Some(other) = SHOWN.replace(Some(self))
            && other != self
        {
            other.hide_shown();
        }
        self.open.set(true);
    }

    /// Its element may have gone since.
    fn hide_shown(mut self) {
        if let Ok(mut open) = self.open.try_write() {
            *open = false;
        }
    }

    pub(crate) fn focus(self) {
        if now_ms() - *self.pressed.peek() > PRESS_MS && focus_is_visible() {
            self.show();
        }
    }

    pub(crate) fn press(mut self) {
        self.pressed.set(now_ms());
        self.hide();
    }

    /// Shows it without a wait, for something that must be said on touch as well.
    pub(crate) fn tell(mut self) {
        self.stop_waiting();
        self.show();
        let task = spawn(async move {
            sleep(Duration::from_secs(4)).await;
            self.hide();
        });
        self.waiting.set(Some(task));
    }

    pub(crate) fn hide(mut self) {
        self.stop_waiting();
        if *self.open.peek() {
            LAST_HIDDEN.set(now_ms());
            if SHOWN.get() == Some(self) {
                SHOWN.set(None);
            }
            self.open.set(false);
        }
    }

    fn stop_waiting(mut self) {
        let waiting = self.waiting.write().take();
        if let Some(task) = waiting {
            task.cancel();
        }
    }
}

/// Draws the text while the tip is open.
#[component]
pub(crate) fn TipText(
    tip: Tip,
    anchor: NodeRef,
    text: String,
    #[props(default)] side: Side,
) -> Element {
    rsx! {
        if (tip.open)() {
            FloatingText {
                anchor, side, text,
                on_enter: move |()| tip.stay(),
                on_close: move |()| tip.hide(),
            }
        }
    }
}

/// Shows a short text about its content after 400 ms, or at once with the keyboard focus.
///
/// It shows on touch only with `on_tap`, and assistive technology may skip it, so it must not be
/// the only place for something important. [`super::IconButton`] has one already.
#[component]
pub fn Tooltip(
    text: String,
    #[props(default)] side: Side,
    /// A tap shows it for some seconds. For content that does nothing else on a tap.
    #[props(default)]
    on_tap: bool,
    children: Element,
) -> Element {
    let tip = use_tip();
    let anchor = use_node_ref();
    rsx! {
        span {
            class: "dxc-anchor",
            onmounted: move |event| anchor.set(event),
            onpointerenter: move |event| tip.enter(&event),
            onpointerleave: move |_| tip.leave(),
            onpointerdown: move |_| tip.press(),
            onpointerup: move |event| {
                if on_tap && event.pointer_type() == "touch" {
                    tip.tell();
                }
            },
            onkeydown: move |_| tip.hide(),
            onfocusin: move |_| tip.focus(),
            onfocusout: move |_| tip.hide(),
            {children}
        }
        TipText { tip, anchor, text, side }
    }
}
