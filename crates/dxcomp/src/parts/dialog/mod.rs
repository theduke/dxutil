//! Dialog, question and sheet.
use dioxus::prelude::*;
use dioxus_icons::lucide::X;
use dxutil::id::use_unique_id;
use dxutil::time::now_ms;

mod frame;

use super::{Button, Icon, IconButton, Look};
use crate::dom::{NodeRef, use_node_ref, viewport};
use frame::{Frame, Place};

const CLOSE: Icon = Icon(|| rsx! { X {} });

/// Width of a [`Dialog`] in pixels, where there is room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogSize {
    /// 400, for a question.
    Small,
    /// 520, for a form.
    #[default]
    Medium,
    /// 720, for something with a side list or a table.
    Large,
    /// The whole window with a margin.
    Full,
}

impl DialogSize {
    const fn name(self) -> &'static str {
        match self {
            Self::Small => "400",
            Self::Medium => "520",
            Self::Large => "720",
            Self::Full => "full",
        }
    }
}

/// A task over the page, which cannot be used meanwhile. On a phone it is at the bottom and as
/// wide as the screen.
///
/// The content scrolls between title and footer and is drawn only while the dialog is open.
/// `autofocus` on a field in it takes the focus, else the dialog itself has it. Afterwards
/// the focus returns.
#[component]
pub fn Dialog(
    open: ReadSignal<bool>,
    title: String,
    /// Asks to close it: Escape, the back button, a press outside or the button in the
    /// corner. The owner decides, for example after a question about unsaved changes.
    on_close: Callback<()>,
    #[props(default)] description: Option<String>,
    #[props(default)] size: DialogSize,
    /// Off while something runs that must not be left. `on_close` is then not called.
    #[props(default = true)]
    dismissible: bool,
    /// Next to the button in the corner.
    #[props(default)]
    actions: Option<Element>,
    /// A list of sections beside the content; above it on a phone.
    #[props(default)]
    side: Option<Element>,
    /// Buttons that stay in view, the main one last.
    #[props(default)]
    footer: Option<Element>,
    /// Hears each key that is pressed in it, before Escape closes it. A modal surface lets no key
    /// out. Whoever stops the event has used the key.
    #[props(default)]
    onkeydown: Option<Callback<KeyboardEvent>>,
    children: Element,
) -> Element {
    let node = use_node_ref();
    let id = use_unique_id("dxc-dialog");
    let close = use_close(dismissible, on_close);
    rsx! {
        if open() {
            Frame {
                place: Place::Center,
                size: size.name(),
                modal: true,
                role: "dialog",
                labelledby: "{id}-title",
                describedby: description.is_some().then(|| format!("{id}-text")),
                on_close: close,
                on_outside: close,
                node,
                onkeydown,
                div { class: "dxc-panel-head",
                    Title { id: id.clone(), title, description }
                    {actions}
                    if dismissible {
                        IconButton { label: "Close", icon: CLOSE, onclick: move |_| close.call(()) }
                    }
                }
                div { class: "dxc-panel-main",
                    if let Some(side) = side { div { class: "dxc-panel-side", {side} } }
                    div { class: "dxc-panel-body", {children} }
                }
                if let Some(footer) = footer { div { class: "dxc-panel-foot", {footer} } }
            }
        }
    }
}

/// A field over the page with what it finds below, such as a command palette. On a phone it fills
/// the window above the keyboard.
///
/// It has no title and no room of its own: `head` holds the field, with `autofocus`, and for
/// fingers a button that closes it; `children` scroll by themselves. Focus and closing are those
/// of [`Dialog`].
#[component]
pub fn FinderDialog(
    open: ReadSignal<bool>,
    /// What it is, for those who cannot see it.
    label: String,
    /// Asks to close it: Escape, the back button or a press outside.
    on_close: Callback<()>,
    head: Element,
    #[props(default)] footer: Option<Element>,
    children: Element,
) -> Element {
    let node = use_node_ref();
    rsx! {
        if open() {
            Frame {
                place: Place::Center,
                size: "660",
                modal: true,
                role: "dialog",
                label,
                on_close,
                on_outside: on_close,
                node,
                {head}
                {children}
                {footer}
            }
        }
    }
}

/// A question that must be answered, such as before something is deleted.
///
/// A press outside does not close it. While `pending` it cannot be left, and an `error` is
/// shown in it, so that the answer can be given again.
#[component]
pub fn AlertDialog(
    open: ReadSignal<bool>,
    /// The question, with the name of the thing.
    title: String,
    /// What the main button does, as a verb.
    confirm: String,
    on_confirm: Callback<()>,
    on_close: Callback<()>,
    #[props(default = "Cancel".to_string())] cancel: String,
    /// It cannot be taken back.
    #[props(default)]
    danger: bool,
    #[props(default)] pending: bool,
    #[props(default)] error: Option<String>,
    /// The main button cannot be used yet, for example until a name is typed.
    #[props(default)]
    disabled: bool,
    /// A third answer that loses something, between the other two: "Discard changes" beside
    /// "Keep editing" and "Save".
    #[props(default)]
    discard: Option<(String, Callback<()>)>,
    /// What happens, and any details.
    children: Element,
) -> Element {
    let node = use_node_ref();
    let id = use_unique_id("dxc-question");
    let close = use_close(!pending, on_close);
    rsx! {
        if open() {
            Frame {
                place: Place::Center,
                size: DialogSize::Small.name(),
                modal: true,
                role: "alertdialog",
                labelledby: "{id}-title",
                describedby: "{id}-text",
                on_close: close,
                node,
                div { class: "dxc-panel-head", Title { id: id.clone(), title } }
                div { class: "dxc-panel-main",
                    div { class: "dxc-panel-body", id: "{id}-text", {children} }
                }
                if let Some(error) = error {
                    p { class: "dxc-panel-error", role: "alert", "{error}" }
                }
                div { class: "dxc-panel-foot",
                    Button { look: Look::Ghost, disabled: pending, onclick: move |_| close.call(()), "{cancel}" }
                    if let Some((label, on_discard)) = discard {
                        Button {
                            look: Look::DangerGhost, disabled: pending,
                            onclick: move |_| on_discard.call(()),
                            "{label}"
                        }
                    }
                    Button {
                        look: if danger { Look::Danger } else { Look::Primary },
                        pending, disabled,
                        onclick: move |_| on_confirm.call(()),
                        "{confirm}"
                    }
                }
            }
        }
    }
}

/// The edge that a [`Sheet`] comes from. On a phone it is always the lower one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetSide {
    #[default]
    Bottom,
    Left,
    Right,
}

/// The most that a [`Sheet`] at the bottom covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetLimit {
    /// All but a strip at the top.
    #[default]
    Full,
    /// Half of the window, so that what it is about can stay in view.
    Half,
}

/// A surface at an edge of the window. At the bottom it can be dragged down to close it.
#[component]
pub fn Sheet(
    open: ReadSignal<bool>,
    title: String,
    on_close: Callback<()>,
    #[props(default)] side: SheetSide,
    #[props(default)] limit: SheetLimit,
    /// Off: the page behind stays as it is and can be used while the sheet is open.
    #[props(default = true)]
    modal: bool,
    /// Leaves focus, caret and marked text in the page. Only without `modal`.
    #[props(default)]
    keep_selection: bool,
    /// The height in pixels that stays free above the sheet, when it opens and whenever it
    /// changes. With it the owner scrolls what the sheet is about into view.
    #[props(default)]
    on_free_height: Option<Callback<f64>>,
    #[props(default)] footer: Option<Element>,
    /// As for [`Dialog`].
    #[props(default)]
    onkeydown: Option<Callback<KeyboardEvent>>,
    children: Element,
) -> Element {
    let node = use_node_ref();
    let id = use_unique_id("dxc-sheet");
    let layer = use_node_ref();
    let drag = use_drag_down(layer, node, on_close);
    let place = match side {
        SheetSide::Bottom => Place::Bottom,
        SheetSide::Left => Place::Left,
        SheetSide::Right => Place::Right,
    };
    rsx! {
        if open() {
            Frame {
                place,
                half: limit == SheetLimit::Half,
                modal,
                keep_selection: keep_selection && !modal,
                role: "dialog",
                labelledby: "{id}-title",
                on_close,
                on_outside: on_close,
                on_free_height,
                drag: (drag.offset)(),
                layer,
                node,
                onkeydown,
                div {
                    class: "dxc-panel-head dxc-panel-grip",
                    onpointerdown: move |event| drag.start(&event),
                    onpointermove: move |event| drag.move_to(&event),
                    onpointerup: move |_| drag.end(),
                    onpointercancel: move |_| drag.cancel(),
                    Title { id: id.clone(), title }
                    IconButton { label: "Close", icon: CLOSE, onclick: move |_| on_close.call(()) }
                    // Gets the pointer wherever it goes.
                    if (drag.offset)() > 0.0 { div { class: "dxc-drag-cover" } }
                }
                div { class: "dxc-panel-main", div { class: "dxc-panel-body", {children} } }
                if let Some(footer) = footer { div { class: "dxc-panel-foot", {footer} } }
            }
        }
    }
}

#[component]
fn Title(id: String, title: String, #[props(default)] description: Option<String>) -> Element {
    rsx! {
        div { class: "dxc-panel-title",
            h2 { class: "dxc-panel-name", id: "{id}-title", "{title}" }
            if let Some(description) = description { p { class: "dxc-panel-description", id: "{id}-text", "{description}" } }
        }
    }
}

fn use_close(allowed: bool, on_close: Callback<()>) -> Callback<()> {
    use_callback(move |()| {
        if allowed {
            on_close.call(());
        }
    })
}

/// Moves shorter than this are a press.
const DRAG_START: f64 = 4.0;
/// Further down than this it closes, or with this speed in pixels per millisecond.
const DRAG_CLOSE: f64 = 110.0;
const DRAG_SPEED: f64 = 0.6;

#[derive(Clone, Copy, PartialEq)]
struct DragDown {
    layer: NodeRef,
    node: NodeRef,
    on_close: Callback<()>,
    offset: Signal<f64>,
    /// Where the pointer went down, and its last place with the time and the speed.
    track: CopyValue<Option<Track>>,
}

#[derive(Clone, Copy, PartialEq)]
struct Track {
    start: f64,
    last: f64,
    at: f64,
    speed: f64,
}

fn use_drag_down(layer: NodeRef, node: NodeRef, on_close: Callback<()>) -> DragDown {
    let close = use_callback(move |()| on_close.call(()));
    DragDown {
        layer,
        node,
        on_close: close,
        offset: use_signal(|| 0.0),
        track: use_hook(|| CopyValue::new(None)),
    }
}

impl DragDown {
    fn start(mut self, event: &PointerEvent) {
        let y = event.client_coordinates().y;
        let (layer, node) = (self.layer, self.node);
        spawn(async move {
            // A sheet at the side of a wide window does not move down.
            let (Some(panel), Some(view)) = (node.rect().await, viewport(layer).await) else {
                return;
            };
            if panel.bottom() >= view.bottom() - 1.0 && panel.width >= view.width - 1.0 {
                self.track.set(Some(Track {
                    start: y,
                    last: y,
                    at: now_ms(),
                    speed: 0.0,
                }));
            }
        });
    }

    fn move_to(mut self, event: &PointerEvent) {
        let Some(track) = *self.track.peek() else {
            return;
        };
        // The button was released outside of the window.
        if event.held_buttons().is_empty() {
            return self.cancel();
        }
        let (y, now) = (event.client_coordinates().y, now_ms());
        let speed = (y - track.last) / (now - track.at).max(1.0);
        self.track.set(Some(Track {
            last: y,
            at: now,
            speed,
            ..track
        }));
        let moved = y - track.start;
        let offset = if moved > DRAG_START { moved } else { 0.0 };
        if *self.offset.peek() != offset {
            self.offset.set(offset);
        }
    }

    fn end(mut self) {
        let offset = *self.offset.peek();
        let track = self.track.replace(None);
        // A finger that rested before it left has no speed any more.
        let fast =
            track.is_some_and(|track| track.speed > DRAG_SPEED && now_ms() - track.at < 80.0);
        self.offset.set(0.0);
        if offset > DRAG_CLOSE || (offset > 0.0 && fast) {
            self.on_close.call(());
        }
    }

    fn cancel(mut self) {
        self.track.set(None);
        self.offset.set(0.0);
    }
}
