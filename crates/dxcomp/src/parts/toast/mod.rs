//! Short messages at the top of the window.
use std::rc::Rc;

use dioxus::core::{Runtime, current_scope_id};
use dioxus::prelude::*;
use dioxus_icons::lucide::{CircleAlert, CircleCheck, Info, TriangleAlert, X};
use dioxus_sdk_time::sleep;

mod queue;

pub use queue::{Toast, ToastId, ToastTime};

use super::{Button, Count, FocusUse, Icon, IconButton, IconSlot, Look, Size, Tone};
use crate::dom::{self, OverlayEvents, use_overlay};
use queue::{Entry, Queue};

const CLOSE: Icon = Icon(|| rsx! { X {} });

/// Sends messages, see [`use_toasts`]. A component that has it is not drawn again when they
/// change.
#[derive(Clone, Copy, PartialEq)]
pub struct Toasts {
    queue: Signal<Queue>,
    /// The places that can show them, the last one does.
    hosts: Signal<Vec<ScopeId>>,
    scope: ScopeId,
}

impl Toasts {
    pub fn show(mut self, toast: Toast) -> ToastId {
        self.queue.write().push(toast)
    }

    /// `false` if it was gone already.
    pub fn dismiss(mut self, id: ToastId) -> bool {
        self.queue.write().remove(id)
    }

    pub fn clear(mut self) {
        self.queue.write().clear();
    }
}

/// Gives [`use_toasts`] to its children and shows the messages: the newest three, and of those
/// that stay the newest two. The others wait behind a line that opens the list.
#[component]
pub fn ToastProvider(children: Element) -> Element {
    let queue = use_signal(Queue::default);
    let hosts = use_signal(Vec::new);
    use_context_provider(|| Toasts {
        queue,
        hosts,
        scope: current_scope_id(),
    });
    rsx! {
        {children}
        ToastHost {}
    }
}

/// The messages of the [`ToastProvider`] around the caller.
pub fn use_toasts() -> Toasts {
    use_context()
}

/// A place for the messages, if there is a provider. A modal dialog has one, since nothing
/// outside of it can be used.
#[component]
pub(super) fn ToastHost() -> Element {
    let toasts = use_hook(try_consume_context::<Toasts>);
    rsx! {
        if let Some(toasts) = toasts { Host { toasts } }
    }
}

#[component]
fn Host(toasts: Toasts) -> Element {
    let me = use_hook(current_scope_id);
    use_hook(move || {
        let mut hosts = toasts.hosts;
        // Not while it is drawn, since the others read this.
        spawn(async move { hosts.write().push(me) });
    });
    use_drop(move || {
        let mut hosts = toasts.hosts;
        if let Ok(mut hosts) = hosts.try_write() {
            hosts.retain(|host| *host != me);
        }
    });
    let is_mine = use_memo(move || toasts.hosts.read().last() == Some(&me));
    let has_any = use_memo(move || !toasts.queue.read().is_empty());
    rsx! {
        if is_mine() {
            Announcer { toasts }
            if has_any() { List { toasts } }
        }
    }
}

/// Reads new messages out. The regions must be there before their text is.
#[component]
fn Announcer(toasts: Toasts) -> Element {
    let newest = use_memo(move || {
        let queue = toasts.queue.read();
        queue.newest().map(|entry| {
            let Entry {
                revision,
                count,
                toast,
                ..
            } = entry;
            let mut text = toast
                .title
                .iter()
                .chain([&toast.text])
                .cloned()
                .collect::<Vec<_>>()
                .join(". ");
            if *count > 1 {
                text += &format!(" ({count})");
            }
            (*revision, toast.tone, text)
        })
    });
    // What was there before has been read out in another place.
    let old = use_hook(|| newest.peek().as_ref().map(|(revision, ..)| *revision));
    let text = |is_error: bool| {
        let newest = newest.read();
        let (revision, tone, text) = newest.as_ref()?;
        let fits = Some(*revision) != old && (*tone == Tone::Danger) == is_error;
        fits.then(|| text.clone())
    };
    rsx! {
        div { class: "dxc-hidden", role: "status", {text(false)} }
        div { class: "dxc-hidden", role: "alert", {text(true)} }
    }
}

#[component]
fn List(toasts: Toasts) -> Element {
    let mut hovered = use_signal(|| false);
    let mut focused = use_signal(|| false);
    let paused = use_memo(move || hovered() || focused());
    let overlay = use_overlay(OverlayEvents {
        on_close: None,
        light: false,
        modal: false,
        on_move: use_callback(|()| {}),
        opener: None,
        focus: FocusUse::Keep,
    });
    let shown = overlay.clone();
    // Its button is about to go, so the focus must go first.
    let dismiss = use_callback(move |id: ToastId| {
        overlay.return_focus();
        focused.set(false);
        // The browser may not tell that the pointer left what it was on. If it is still over
        // another message, its next move tells.
        hovered.set(false);
        toasts.dismiss(id);
    });
    let mut all = use_signal(|| false);
    let (entries, waiting) = toasts.queue.read().shown(all());
    rsx! {
        div {
            class: "dxc-layer dxc-toasts",
            popover: dom::TOP_LAYER.then_some("manual"),
            "data-fallback": (!dom::TOP_LAYER).then_some("true"),
            onmounted: move |event| shown.show(&event.data()),
            onclick: move |event| event.stop_propagation(),
            div {
                class: "dxc-toast-list",
                "data-all": all().then_some("true"),
                role: "region",
                aria_label: "Notifications",
                onpointermove: move |event| {
                    if event.pointer_type() != "touch" && !*hovered.peek() {
                        hovered.set(true);
                    }
                },
                onpointerleave: move |_| hovered.set(false),
                onfocusin: move |_| focused.set(true),
                onfocusout: move |_| focused.set(false),
                for entry in entries {
                    Item { key: "{entry.id.0}", entry, toasts, paused, on_dismiss: dismiss }
                }
                if waiting > 0 {
                    div { class: "dxc-toast dxc-toast-more",
                        if !all() { span { class: "dxc-toast-text", "{waiting} more" } }
                        Button {
                            look: Look::Ghost, size: Size::Small, onclick: move |_| all.toggle(),
                            if all() { "Show fewer" } else { "Show all" }
                        }
                        Button { look: Look::Ghost, size: Size::Small, onclick: move |_| toasts.clear(), "Close all" }
                    }
                }
            }
        }
    }
}

#[component]
fn Item(
    entry: Entry,
    toasts: Toasts,
    paused: ReadSignal<bool>,
    on_dismiss: Callback<ToastId>,
) -> Element {
    let Entry {
        id,
        revision,
        count,
        toast,
    } = entry;
    let time = toast.duration();
    let mut running = use_hook(|| CopyValue::new(None::<dioxus::core::Task>));
    // While the pointer is over the messages none of them goes. Afterwards each has its whole
    // time again.
    use_effect(use_reactive!(|(revision, time)| {
        let _ = revision;
        let is_paused = paused();
        let before = running.write().take();
        if let Some(task) = before {
            task.cancel();
        }
        if let Some(time) = time.filter(|_| !is_paused) {
            running.set(Some(spawn(async move {
                sleep(time).await;
                toasts.dismiss(id);
            })));
        }
    }));
    let action = toast.action.map(|action| {
        let run: Rc<dyn Fn()> = action.run;
        let onclick = move |_| {
            on_dismiss.call(id);
            Runtime::current().in_scope(toasts.scope, || run());
        };
        rsx! { Button { look: Look::Soft, size: Size::Small, onclick, "{action.label}" } }
    });
    rsx! {
        div { class: "dxc-toast", role: "group", "data-tone": toast.tone.name(),
            IconSlot { icon: icon(toast.tone) }
            div { class: "dxc-toast-text",
                if let Some(title) = toast.title { strong { "{title}" } }
                span { "{toast.text}" }
            }
            if count > 1 { Count { value: count } }
            {action}
            IconButton { label: "Close", icon: CLOSE, size: Size::Small, onclick: move |_| on_dismiss.call(id) }
        }
    }
}

fn icon(tone: Tone) -> Icon {
    Icon(match tone {
        Tone::Ok => || rsx! { CircleCheck {} },
        Tone::Warning => || rsx! { TriangleAlert {} },
        Tone::Danger => || rsx! { CircleAlert {} },
        Tone::Neutral | Tone::Accent => || rsx! { Info {} },
    })
}
