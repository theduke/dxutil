//! Dragging things of the page, and files from outside, to places that take them.
//!
//! One [`DragProvider`] around the page does the work: it follows the pointer, finds the target
//! below it, scrolls near an edge and shows what will happen. A source hands its [`DragPayload`]
//! to [`Drags::press`]; a target says with a [`DropTarget`] what it takes. A move of the pointer
//! draws only the small pill beside it, and a target only when it is entered or left.
use std::{any::Any, rc::Rc};

use dioxus::{html::FileData, prelude::*};

use crate::dom::{Axis, NodeRef, use_node_ref};

mod layer;
mod place;

#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub(crate) use layer::PointerNews;
pub use layer::{DragId, DragProvider, Drags, use_drags};
pub use place::DropPlace;
pub(crate) use place::place_at;

/// What is dragged.
#[derive(Clone)]
pub enum DragPayload {
    Items {
        /// What they are, for targets that take only some kinds: "entity", "tab".
        kind: &'static str,
        /// Shown beside the pointer: "Tides" or "3 notes".
        label: String,
        count: usize,
        /// Usually the ids.
        data: Rc<dyn Any>,
    },
    /// Files from outside of the page. Which ones is known only when they are dropped: until
    /// then the list is empty.
    OsFiles(Vec<FileData>),
}

impl DragPayload {
    pub fn items<T: 'static>(kind: &'static str, label: impl Into<String>, items: Vec<T>) -> Self {
        Self::Items {
            kind,
            label: label.into(),
            count: items.len(),
            data: Rc::new(items),
        }
    }

    /// The items, if they are of this type.
    pub fn get<T: 'static>(&self) -> Option<&Vec<T>> {
        match self {
            Self::Items { data, .. } => data.downcast_ref(),
            Self::OsFiles(_) => None,
        }
    }

    /// The kind of the items; `None` for files.
    pub fn kind(&self) -> Option<&'static str> {
        match self {
            Self::Items { kind, .. } => Some(kind),
            Self::OsFiles(_) => None,
        }
    }
}

/// Where a target can take something. In a sorted list only `into` makes sense.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DropPlaces {
    pub between: bool,
    pub into: bool,
}

#[derive(Clone)]
pub struct DropQuery {
    pub payload: DragPayload,
    pub place: DropPlace,
    /// The user holds the key for a copy: Ctrl, or Alt.
    pub copy: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DropVerdict {
    /// What will happen, shown beside the pointer: "Move into Archive".
    Accept(String),
    /// Why not.
    Refuse(String),
    /// Asks the target around this one.
    Ignore,
    /// Nothing happens here, and nobody else is asked: a row above itself.
    Nothing,
}

/// A place that takes what is dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct DropTarget {
    pub places: DropPlaces,
    /// Must be quick: it runs while the pointer moves.
    pub judge: Callback<DropQuery, DropVerdict>,
    /// Only after an [`DropVerdict::Accept`].
    pub on_drop: Callback<DropQuery>,
    /// The pointer rests here for 600 ms, for example to open a folder.
    pub on_dwell: Option<Callback<()>>,
}

/// What a target shows of a drag above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropMark {
    At(DropPlace),
    Refused,
}

impl DropMark {
    /// For an attribute: `before`, `into`, `after`, `refused`.
    pub fn name(self) -> &'static str {
        match self {
            Self::At(DropPlace::Before) => "before",
            Self::At(DropPlace::Into) => "into",
            Self::At(DropPlace::After) => "after",
            Self::Refused => "refused",
        }
    }
}

/// How an element is a target: put `id` into its attribute `data-dxc-drop`.
#[derive(Clone, Copy, PartialEq)]
pub struct DropBinding {
    /// `None` without a target.
    pub id: Option<DragId>,
    /// What to show now. Changes only when the drag comes, goes or finds another place here.
    pub mark: Memo<Option<DropMark>>,
}

/// Makes the element `node` a target while `target` is there. `axis` is the direction in which
/// "before" and "after" lie. The first `target` counts; its callbacks may change.
pub fn use_drop_target(node: NodeRef, axis: Axis, target: Option<DropTarget>) -> DropBinding {
    let drags = use_drags();
    let has = target.is_some();
    let latest = use_hook(|| CopyValue::new(None::<DropTarget>));
    *latest.write_unchecked() = target;
    let id = use_hook(|| {
        let drags = drags.filter(|_| has)?;
        Some(drags.add_target(node, axis, latest))
    });
    use_drop(move || {
        if let (Some(drags), Some(id)) = (drags, id) {
            drags.remove_target(id);
        }
    });
    DropBinding {
        id,
        mark: use_memo(move || drags?.mark(id?)),
    }
}

/// Whether something of `kind` is dragged now, to point out where it can go.
pub fn use_dragging(kind: &'static str) -> Memo<bool> {
    let drags = use_drags();
    use_memo(move || drags.is_some_and(|drags| drags.kind() == Some(kind)))
}

/// How far a finger may slip while it rests to lift something.
pub(crate) const SLIP: f64 = 10.0;

/// Makes its content draggable: with the mouse at once, with a finger after a long press. For
/// something that is not in a list. Offer a menu or a key for the same, since not everybody can
/// drag.
#[component]
pub fn DragSource(
    /// Runs when the drag begins; `None` if it cannot be dragged.
    payload: Callback<(), Option<DragPayload>>,
    children: Element,
) -> Element {
    let drags = use_drags();
    let id = use_hook(DragId::new);
    let mut waiting = use_hook(|| CopyValue::new(None::<(dioxus::core::Task, f64, f64)>));
    let mut stop = move || {
        if let Some((task, ..)) = waiting.take() {
            task.cancel();
        }
    };
    let is_dragged = use_memo(move || drags.is_some_and(|drags| drags.is_source(id)));
    let Some(drags) = drags else {
        return rsx! { {children} };
    };
    rsx! {
        div {
            class: "dxc-drag-source",
            "data-dragging": is_dragged().then_some("true"),
            onpointerdown: move |event| drags.press(&event, id, payload),
            ontouchstart: move |event: TouchEvent| {
                stop();
                let touches = event.touches();
                let [touch] = touches.as_slice() else { return };
                let at = touch.client_coordinates();
                let task = spawn(async move {
                    dioxus_sdk_time::sleep(std::time::Duration::from_millis(480)).await;
                    waiting.take();
                    drags.lift(id, payload, at.x, at.y);
                });
                waiting.set(Some((task, at.x, at.y)));
            },
            ontouchmove: move |event: TouchEvent| {
                let Some(at) = event.touches().first().map(|touch| touch.client_coordinates()) else { return };
                if drags.is_source(id) {
                    event.prevent_default();
                    drags.carry(at.x, at.y);
                } else if waiting.peek().is_some_and(|(_, x, y)| (at.x - x).hypot(at.y - y) > SLIP) {
                    stop();
                }
            },
            ontouchend: move |event: TouchEvent| {
                stop();
                if drags.is_source(id) {
                    event.prevent_default();
                    drags.let_go();
                }
            },
            ontouchcancel: move |_| {
                stop();
                if drags.is_source(id) {
                    drags.cancel();
                }
            },
            {children}
        }
    }
}

/// Makes its content a target for what is dragged in the page, for example a heading or a whole
/// page. For files alone there is [`super::DropZone`].
#[component]
pub fn DropArea(target: DropTarget, children: Element) -> Element {
    let node = use_node_ref();
    let binding = use_drop_target(node, Axis::Vertical, Some(target));
    rsx! {
        div {
            class: "dxc-drop-target",
            "data-dxc-drop": binding.id.map(|id| id.to_string()),
            "data-drop": (binding.mark)().map(DropMark::name),
            onmounted: move |event| node.set(event),
            {children}
        }
    }
}
