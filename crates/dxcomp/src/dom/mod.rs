//! What parts need from the drawn page, without script.
//!
//! [`NodeRef`] works on every renderer through Dioxus' [`MountedData`]. In the browser it
//! uses `web-sys` where that can do more. This is the only module of the new parts with
//! platform code.
use std::rc::Rc;

use dioxus::html::geometry::PixelsVector2D;
use dioxus::prelude::*;

#[cfg(all(feature = "web", target_arch = "wasm32"))]
mod web;

/// Position and size in CSS pixels, relative to the viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A handle to one drawn element: pass `onmounted: move |event| node.set(event)`.
///
/// It is empty until the element is drawn, and all methods then do nothing.
#[derive(Clone, Copy, PartialEq)]
pub struct NodeRef(Signal<Option<Rc<MountedData>>>);

/// A [`NodeRef`] that lives as long as the calling component.
pub fn use_node_ref() -> NodeRef {
    NodeRef(use_signal(|| None))
}

impl NodeRef {
    /// Remember the element. Meant for `onmounted`.
    pub fn set(mut self, event: MountedEvent) {
        self.0.set(Some(event.data()));
    }

    /// Whether the element is drawn. Subscribes the caller.
    pub fn is_mounted(self) -> bool {
        self.0.read().is_some()
    }

    fn peek(self) -> Option<Rc<MountedData>> {
        self.0.try_peek().ok()?.clone()
    }

    pub async fn rect(self) -> Option<Rect> {
        let rect = self.peek()?.get_client_rect().await.ok()?;
        Some(Rect {
            x: rect.origin.x,
            y: rect.origin.y,
            width: rect.size.width,
            height: rect.size.height,
        })
    }

    /// Give the element the keyboard focus. In the browser the page does not scroll to it.
    pub async fn focus(self) {
        let Some(node) = self.peek() else { return };
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        if web::focus_quietly(&node) {
            return;
        }
        // An element that has just gone cannot take the focus; nothing is left to do.
        let _ = node.set_focus(true).await;
    }

    /// Scroll `container` sideways until this element is visible in it, with `margin` pixels
    /// to spare. Nothing else scrolls, unlike with `scrollIntoView`.
    pub async fn reveal_across(self, container: NodeRef, margin: f64) {
        let (Some(item), Some(view)) = (self.rect().await, container.rect().await) else {
            return;
        };
        let delta = reveal_delta((item.x, item.width), (view.x, view.width), margin);
        let Some(node) = container.peek() else { return };
        if delta == 0.0 {
            return;
        }
        let Ok(offset) = node.get_scroll_offset().await else {
            return;
        };
        let target = PixelsVector2D::new(offset.x + delta, offset.y);
        let _ = node.scroll(target, ScrollBehavior::Instant).await;
    }
}

/// How far a view must scroll to show an item. Both are `(start, length)` on one axis. An item
/// that does not fit is aligned with its start.
fn reveal_delta(item: (f64, f64), view: (f64, f64), margin: f64) -> f64 {
    let before = item.0 - margin - view.0;
    let after = (item.0 + item.1 + margin) - (view.0 + view.1);
    if before < 0.0 {
        before
    } else if after > 0.0 {
        after.min(before)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::reveal_delta;

    #[test]
    fn revealing_moves_no_further_than_needed() {
        for (item, view, expected) in [
            ((20.0, 40.0), (0.0, 100.0), 0.0),
            ((90.0, 40.0), (0.0, 100.0), 40.0),
            ((-30.0, 40.0), (0.0, 100.0), -40.0),
            // Wider than the view: its start wins.
            ((50.0, 300.0), (0.0, 100.0), 40.0),
        ] {
            assert_eq!(reveal_delta(item, view, 10.0), expected, "{item:?}");
        }
    }
}
