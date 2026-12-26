//! Block hit testing uses viewport geometry, including the document's gutter
//! and gaps. The engine performs the move, preserving identities and history.
use super::{
    DomHost, Host, clipboard,
    hit::{self, Hit},
};
use crate::engine::{
    Command, Uid,
    commands::{
        BlockPlacement,
        blocks::{can_move, selected_uids},
    },
    model,
};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{DomRect, Element, Event, EventTarget, PointerEvent};

/// Takes hold of a block, with the others that are selected together with it.
pub(super) fn begin(host: &Host, uid: &str) -> Vec<Uid> {
    clipboard::cancel_drag(host);
    let ids = {
        let current = host.borrow();
        let engine = current.engine.borrow();
        let ids = selected_uids(&engine);
        if ids.iter().any(|id| id == uid) {
            ids
        } else {
            vec![uid.to_owned()]
        }
    };
    let mut current = host.borrow_mut();
    if !current.renderer.blocks.contains_key(uid) {
        return Vec::new();
    }
    let _ = current.root.set_attribute("data-block-dragging", "true");
    for block in ids.iter().filter_map(|id| current.renderer.blocks.get(id)) {
        let _ = block.set_attribute("data-dragging", "true");
    }
    current.drag_uids = ids.clone();
    ids
}

/// Lets the held blocks go at a point of the window.
pub(super) fn finish(host: &Host, x: f64, y: f64) {
    // Scrolling or the pointer may have changed since the last movement.
    update_target(host, x, y);
    let uids = host.borrow().drag_uids.clone();
    let target = host.borrow().drop_target.clone();
    clipboard::cancel_drag(host);
    if let Some((target, placement)) = target {
        DomHost::run(
            host,
            Command::MoveBlocks {
                uids,
                target,
                placement,
            },
        );
        DomHost::run(host, Command::Focus);
    }
}

/// Browsers drag with a mouse only. A finger on the grip of a block moves it here.
pub(super) fn attach_touch(host: &Host, wrapper: &EventTarget) -> Result<(), JsValue> {
    let finger = |event: &Event| {
        event
            .dyn_ref::<PointerEvent>()
            .filter(|pointer| pointer.is_primary() && pointer.pointer_type() != "mouse")
            .map(|pointer| (f64::from(pointer.client_x()), f64::from(pointer.client_y())))
    };
    DomHost::listen(host, wrapper, "pointerdown", false, move |host, event| {
        let grip = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
            .and_then(|target| target.closest("[data-dxeditor-touch-drag]").ok().flatten());
        let Some(uid) = grip.and_then(|grip| grip.get_attribute("data-dxeditor-touch-drag")) else {
            return;
        };
        if finger(&event).is_some() && !host.borrow().engine.borrow().read_only() {
            event.prevent_default();
            begin(host, &uid);
        }
    })?;
    DomHost::listen(host, wrapper, "pointermove", false, move |host, event| {
        let Some((x, y)) = finger(&event).filter(|_| !host.borrow().drag_uids.is_empty()) else {
            return;
        };
        event.prevent_default();
        autoscroll(host, x, y);
        update_target(host, x, y);
    })?;
    DomHost::listen(host, wrapper, "pointerup", false, move |host, event| {
        if let Some((x, y)) = finger(&event).filter(|_| !host.borrow().drag_uids.is_empty()) {
            finish(host, x, y);
        }
    })?;
    DomHost::listen(host, wrapper, "pointercancel", false, move |host, event| {
        if finger(&event).is_some() {
            clipboard::cancel_drag(host);
        }
    })
}

pub(super) fn clear_target(host: &Host) {
    let mut current = host.borrow_mut();
    current.drop_target = None;
    if let Some(indicator) = current.drag_indicator.take() {
        indicator.remove();
    }
}

/// How long blocks are held over a tab before it opens.
const TAB_DELAY: f64 = 500.;

pub(super) fn update_target(host: &Host, x: f64, y: f64) {
    if over_tab(host, x, y) {
        return;
    }
    let Some(target) = target(host, x, y) else {
        clear_target(host);
        return;
    };
    let rect = &target.rect;
    let indicator = match target.placement {
        BlockPlacement::Before => (rect.x(), rect.top(), rect.width(), None),
        BlockPlacement::After => (rect.x(), rect.bottom(), rect.width(), None),
        BlockPlacement::Inside => (rect.x() + 24., rect.bottom(), rect.width() - 24., None),
        BlockPlacement::Left => (rect.left() - 6., rect.top(), 3., Some(rect.height())),
        BlockPlacement::Right => (rect.right() + 3., rect.top(), 3., Some(rect.height())),
    };
    clipboard::show_indicator(host, indicator.0, indicator.1, indicator.2, indicator.3);
    host.borrow_mut().drop_target = Some((target.uid, target.placement));
}

/// Blocks dropped on a tab go into it; held over it, they open it.
fn over_tab(host: &Host, x: f64, y: f64) -> bool {
    let tab = {
        let current = host.borrow();
        current
            .root
            .owner_document()
            .and_then(|document| document.element_from_point(x as f32, y as f32))
            .and_then(|element| element.closest("[data-tab]").ok().flatten())
            .filter(|tab| super::mapping::owns_node(&current.root, tab.as_ref()))
    };
    let Some((tab, part)) = tab.and_then(|tab| Some((tab.clone(), tab.get_attribute("data-tab")?)))
    else {
        host.borrow_mut().hovered_tab = None;
        return false;
    };
    let now = dxutil::time::now_ms();
    let due = {
        let mut current = host.borrow_mut();
        match &current.hovered_tab {
            Some((hovered, since)) if *hovered == part => now - since > TAB_DELAY,
            _ => {
                current.hovered_tab = Some((part.clone(), now));
                false
            }
        }
    };
    if due {
        super::containers::show(host, part.clone());
    }
    let fits = {
        let current = host.borrow();
        let engine = current.engine.borrow();
        can_move(&engine, &current.drag_uids, &part, BlockPlacement::Inside)
    };
    if fits {
        let rect = tab.get_bounding_client_rect();
        clipboard::show_indicator(host, rect.x(), rect.bottom(), rect.width(), None);
        host.borrow_mut().drop_target = Some((part, BlockPlacement::Inside));
    } else {
        clear_target(host);
    }
    true
}

struct Target {
    uid: Uid,
    placement: BlockPlacement,
    /// What the indicator is drawn along.
    rect: DomRect,
}

fn target(host: &Host, x: f64, y: f64) -> Option<Target> {
    let current = host.borrow();
    let engine = current.engine.borrow();
    let Hit {
        uid, block, rect, ..
    } = hit::nearest(&current, x, y)?;
    // Reject the source and its descendants before drawing any promise of a
    // drop. The command also enforces this invariant independently.
    if current.drag_uids.iter().any(|source| {
        engine
            .block(source)
            .is_some_and(|node| model::find(node, &uid).is_some())
    }) {
        return None;
    }
    if engine.schema().catalog.has_containers() && hit::has_side(&block) {
        let edge = (rect.width() * 0.15).min(48.);
        // The controls of a block are beside it, so on the left the edge
        // begins behind them. They stay where they are while a block is
        // dragged down past others that are indented further.
        let side = if x > rect.right() - edge {
            Some(BlockPlacement::Right)
        } else if x < hit::area_left(&block) - hit::GUTTER {
            Some(BlockPlacement::Left)
        } else {
            None
        };
        if let Some(placement) =
            side.filter(|side| can_move(&engine, &current.drag_uids, &uid, *side))
        {
            // A new column is as high as the columns it joins.
            let column = engine
                .part_around(&uid)
                .and_then(|part| current.renderer.blocks.get(&part))
                .filter(|part| part.get_attribute("data-part").as_deref() == Some("column"));
            let rect = column.unwrap_or(&block).get_bounding_client_rect();
            return Some(Target {
                uid,
                placement,
                rect,
            });
        }
    }
    let inside = x > rect.x() + rect.width() / 2.0
        && y > rect.top() + rect.height() * 0.25
        && y < rect.bottom() - rect.height() * 0.25
        && !engine.is_collapsed(&uid)
        && model::content(engine.document(), &uid)
            .is_some_and(|node| engine.schema().allows_children(&node.kind.0));
    let placement = if inside {
        BlockPlacement::Inside
    } else if y < rect.y() + rect.height() / 2.0 {
        BlockPlacement::Before
    } else {
        BlockPlacement::After
    };
    // After means after the whole subtree; Inside means below the parent's
    // own content, with an indented line above its first child.
    let rect = if inside {
        rect
    } else {
        block.get_bounding_client_rect()
    };
    can_move(&engine, &current.drag_uids, &uid, placement).then_some(Target {
        uid,
        placement,
        rect,
    })
}

/// Native dragover repeats while the pointer rests at an edge. Scroll the
/// nearest available container, then fall through to the page at its limits.
pub(super) fn autoscroll(host: &Host, x: f64, y: f64) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let root = host.borrow().root.clone();
    let page = root
        .owner_document()
        .and_then(|doc| doc.scrolling_element());
    let mut ancestor = Some(root);
    while let Some(element) = ancestor {
        ancestor = element.parent_element();
        let Some(html) = element.dyn_ref::<web_sys::HtmlElement>() else {
            continue;
        };
        if element.scroll_height() <= element.client_height() {
            continue;
        }
        let is_page = page.as_ref() == Some(&element);
        let scrollable = is_page
            || window
                .get_computed_style(&element)
                .ok()
                .flatten()
                .and_then(|style| style.get_property_value("overflow-y").ok())
                .is_some_and(|value| matches!(value.as_str(), "auto" | "scroll"));
        if !scrollable {
            continue;
        }
        let rect = element.get_bounding_client_rect();
        let (top, bottom) = if is_page {
            (
                0.0,
                window
                    .inner_height()
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(800.0),
            )
        } else {
            if x < rect.left() || x > rect.right() {
                continue;
            }
            (
                rect.top().max(0.0),
                rect.bottom().min(
                    window
                        .inner_height()
                        .ok()
                        .and_then(|v| v.as_f64())
                        .unwrap_or(800.0),
                ),
            )
        };
        let edge = 48.0_f64.min((bottom - top) / 3.0);
        if edge <= 0.0 {
            continue;
        }
        let delta = if y < top + edge {
            -((top + edge - y) / edge).clamp(0.0, 1.0) * 24.0
        } else if y > bottom - edge {
            ((y - bottom + edge) / edge).clamp(0.0, 1.0) * 24.0
        } else {
            0.0
        };
        if delta == 0.0 {
            return;
        }
        let before = element.scroll_top();
        html.set_scroll_top(before + delta.round() as i32);
        if element.scroll_top() != before {
            return;
        }
    }
}
