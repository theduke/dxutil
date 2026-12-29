//! Two areas with a divider that can be moved.
use dioxus::prelude::*;
use dxutil::id::use_unique_id;

use crate::dom::{Axis, NodeRef, use_node_ref};

/// The side of the pane that has the size; the rest takes what is left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitSide {
    /// Left, or above.
    #[default]
    Start,
    /// Right, or below.
    End,
}

const STEP: f64 = 24.0;

/// A pane with a size of its own beside the rest, with a divider between them.
///
/// The divider moves by pointer, by arrow keys in steps of 24 px, and with Home, End and Enter
/// for an even split. A double click sets `default` again. Only the box around `pane`
/// follows `size`; neither `pane` nor `children` are drawn again.
#[component]
pub fn SplitPane(
    /// Names the divider, for example "Width of the sidebar".
    label: String,
    /// Horizontal: beside each other.
    #[props(default = Axis::Horizontal)]
    axis: Axis,
    #[props(default)] side: SplitSide,
    /// In pixels. It changes with every move of the pointer.
    size: Signal<f64>,
    /// What a double click goes back to. Without it, the size at the start, which may be one that
    /// the user chose earlier.
    #[props(default)]
    default: Option<f64>,
    #[props(default = 160.0)] min: f64,
    #[props(default = f64::INFINITY)] max: f64,
    /// What always remains for the rest.
    #[props(default = 200.0)]
    min_rest: f64,
    /// The new size once the pointer lets go, or after a key, to store it.
    #[props(default)]
    on_resize: Option<Callback<f64>>,
    pane: Element,
    children: Element,
) -> Element {
    let mut size = size;
    let pane_node = use_node_ref();
    let rest_node = use_node_ref();
    let id = use_unique_id("dxc-pane");
    let first = use_hook(|| *size.peek());
    let limits = Limits { min, max, min_rest };
    let on_move = use_callback(move |next: SplitMove| {
        if *size.peek() != next.size {
            size.set(next.size);
        }
    });
    let on_end = use_callback(move |end: SplitMove| {
        on_move.call(end);
        if let Some(on_resize) = on_resize {
            on_resize.call(end.size);
        }
    });
    let on_reset = use_callback(move |()| {
        let size = default.unwrap_or(first);
        on_end.call(SplitMove { size, room: size });
    });
    let pane = rsx! {
        Pane { id: id.clone(), node: pane_node, size, limits, {pane} }
    };
    let divider = rsx! {
        SplitDivider {
            label, axis, side, value: size, min, max, min_rest, controls: id,
            pane: pane_node, rest: rest_node, on_move, on_end, on_reset,
        }
    };
    let rest = rsx! { div { class: "dxc-split-rest", onmounted: move |event| rest_node.set(event), {children} } };
    rsx! {
        div {
            class: "dxc-split",
            "data-axis": axis_name(axis),
            if side == SplitSide::Start {
                {pane}
                {divider}
                {rest}
            } else {
                {rest}
                {divider}
                {pane}
            }
        }
    }
}

fn axis_name(axis: Axis) -> &'static str {
    match axis {
        Axis::Horizontal => "horizontal",
        Axis::Vertical => "vertical",
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Limits {
    min: f64,
    max: f64,
    min_rest: f64,
}

impl Limits {
    /// The allowed size in a room of this length. The smallest size wins over the rest.
    fn clamp(self, size: f64, room: f64) -> f64 {
        size.min(self.max)
            .min(room - self.min_rest)
            .max(self.min)
            .round()
    }

    fn key(self, key: &Key, axis: Axis, side: SplitSide, size: f64, room: f64) -> Option<f64> {
        let (less, more) = match axis {
            Axis::Horizontal => (Key::ArrowLeft, Key::ArrowRight),
            Axis::Vertical => (Key::ArrowUp, Key::ArrowDown),
        };
        let step = match side {
            SplitSide::Start => STEP,
            SplitSide::End => -STEP,
        };
        let next = match key {
            key if *key == less => size - step,
            key if *key == more => size + step,
            Key::Home => self.min,
            Key::End => room,
            Key::Enter => room / 2.0,
            _ => return None,
        };
        Some(self.clamp(next, room))
    }
}

/// The only part that is drawn again while the divider moves, besides the divider.
#[component]
fn Pane(
    id: String,
    node: NodeRef,
    size: Signal<f64>,
    limits: Limits,
    children: Element,
) -> Element {
    // The style sheet applies the limits again, since the window may have become smaller.
    let style = format!(
        "--dx-pane-size: {}px; --dx-pane-min: {}px; --dx-pane-rest: {}px;",
        size().min(limits.max),
        limits.min,
        limits.min_rest,
    );
    rsx! {
        div { class: "dxc-split-pane", id, style, onmounted: move |event| node.set(event), {children} }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Drag {
    from: f64,
    /// At the start, and now.
    size: f64,
    now: f64,
    room: f64,
}

/// Where a [`SplitDivider`] was moved to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplitMove {
    /// Of the element on the side of the divider, in pixels.
    pub size: f64,
    /// Of both elements together.
    pub room: f64,
}

/// The divider of a [`SplitPane`] for a layout of one's own, such as more than two panes in a
/// row: it stands between two elements, measures them and tells where the user moves it. The
/// owner changes their sizes.
#[component]
pub fn SplitDivider(
    /// Names it, for example "Width of the sidebar".
    label: String,
    #[props(default = Axis::Horizontal)] axis: Axis,
    /// Which of the two elements is measured by `min` and `max`, and named by `controls`.
    #[props(default)]
    side: SplitSide,
    /// The size of that element, for assistive technology.
    value: ReadSignal<f64>,
    #[props(default = 160.0)] min: f64,
    #[props(default = f64::INFINITY)] max: f64,
    /// What always remains for the other one.
    #[props(default = 200.0)]
    min_rest: f64,
    /// The `id` of the element.
    controls: String,
    pane: NodeRef,
    /// The other element.
    rest: NodeRef,
    /// With every move of the pointer.
    on_move: Callback<SplitMove>,
    /// Once the pointer lets go, or after a key.
    on_end: Callback<SplitMove>,
    /// A double click.
    on_reset: Callback<()>,
) -> Element {
    let limits = Limits { min, max, min_rest };
    let mut drag = use_signal(|| None::<Drag>);
    let mut down = use_hook(|| CopyValue::new(false));
    let length = move |rect: crate::dom::Rect| match axis {
        Axis::Horizontal => rect.width,
        Axis::Vertical => rect.height,
    };
    // The drawn size and the room, since the pane may be smaller than asked for.
    let measure = move || async move {
        let size = length(pane.rect().await?);
        Some((size, size + length(rest.rect().await?)))
    };
    let along = move |event: &PointerEvent| {
        let place = event.client_coordinates();
        match axis {
            Axis::Horizontal => place.x,
            Axis::Vertical => place.y,
        }
    };
    let mut release = move || {
        down.set(false);
        let was = *drag.peek();
        if let Some(was) = was {
            drag.set(None);
            if was.now != was.size {
                on_end.call(SplitMove {
                    size: was.now,
                    room: was.room,
                });
            }
        }
    };
    let max = limits.max.is_finite().then(|| limits.max.to_string());
    rsx! {
        div {
            class: "dxc-split-divider",
            "data-axis": axis_name(axis),
            role: "separator",
            tabindex: "0",
            aria_label: label,
            aria_controls: controls,
            aria_orientation: match axis { Axis::Horizontal => "vertical", Axis::Vertical => "horizontal" },
            aria_valuenow: value().round().to_string(),
            aria_valuemin: limits.min.to_string(),
            aria_valuemax: max,
            "data-dragging": drag().is_some().then_some("true"),
            onpointerdown: move |event| {
                if event.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) {
                    return;
                }
                // No text gets marked on the way.
                event.prevent_default();
                down.set(true);
                let from = along(&event);
                spawn(async move {
                    if let Some((size, room)) = measure().await
                        && *down.peek()
                    {
                        drag.set(Some(Drag { from, size, now: size, room }));
                    }
                });
            },
            onpointermove: move |event| {
                let Some(start) = *drag.peek() else { return };
                // The button was released outside of the window.
                if event.held_buttons().is_empty() {
                    release();
                    return;
                }
                let moved = along(&event) - start.from;
                let moved = if side == SplitSide::Start { moved } else { -moved };
                let next = limits.clamp(start.size + moved, start.room);
                if start.now != next {
                    drag.set(Some(Drag { now: next, ..start }));
                    on_move.call(SplitMove { size: next, room: start.room });
                }
            },
            onpointerup: move |_| release(),
            onpointercancel: move |_| release(),
            ondoubleclick: move |_| on_reset.call(()),
            onkeydown: move |event| {
                let key = event.key();
                if !event.modifiers().is_empty() || limits.key(&key, axis, side, 0.0, 0.0).is_none() {
                    return;
                }
                event.prevent_default();
                event.stop_propagation();
                spawn(async move {
                    if let Some((size, room)) = measure().await
                        && let Some(next) = limits.key(&key, axis, side, size, room)
                    {
                        on_end.call(SplitMove { size: next, room });
                    }
                });
            },
            // Gets the pointer wherever it goes, also over an embedded page.
            if drag().is_some() { div { class: "dxc-drag-cover" } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        min: 160.0,
        max: 500.0,
        min_rest: 200.0,
    };

    #[test]
    fn keys_move_the_divider_and_not_the_edge() {
        use Axis::{Horizontal, Vertical};
        use SplitSide::{End, Start};
        for (key, axis, side, room, expected) in [
            (Key::ArrowRight, Horizontal, Start, 1000.0, Some(324.0)),
            (Key::ArrowRight, Horizontal, End, 1000.0, Some(276.0)),
            (Key::ArrowUp, Vertical, Start, 1000.0, Some(276.0)),
            (Key::ArrowUp, Horizontal, Start, 1000.0, None),
            (Key::Home, Horizontal, End, 1000.0, Some(160.0)),
            (Key::End, Horizontal, Start, 1000.0, Some(500.0)),
            (Key::End, Horizontal, Start, 600.0, Some(400.0)),
            (Key::Enter, Horizontal, Start, 900.0, Some(450.0)),
            // No room for both: the pane keeps its smallest size.
            (Key::ArrowRight, Horizontal, Start, 300.0, Some(160.0)),
        ] {
            let next = LIMITS.key(&key, axis, side, 300.0, room);
            assert_eq!(next, expected, "{key} {axis:?} {side:?} {room}");
        }
    }
}
