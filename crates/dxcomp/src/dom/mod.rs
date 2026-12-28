//! What parts need from the drawn page, without script.
//!
//! [`NodeRef`] works on every renderer through Dioxus' [`MountedData`]. In the browser it
//! uses `web-sys` where that can do more. This is the only module of the new parts with
//! platform code.
use std::rc::Rc;

use dioxus::html::{ScrollLogicalPosition, ScrollToOptions, geometry::PixelsVector2D};
use dioxus::prelude::*;

mod overlay;
#[cfg(all(feature = "web", target_arch = "wasm32"))]
mod web;

#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub(crate) use web::{DragWatch, drop_targets_at, scroll_at_edge};

pub(crate) use overlay::*;
pub use overlay::{
    dismiss_top, overlay_open, reveal_focused, use_dismiss, use_dismiss_by_back, watch_overlays,
};

/// Position and size in CSS pixels, relative to the viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    /// A rectangle without a size.
    pub const fn point(x: f64, y: f64) -> Self {
        Self {
            x,
            y,
            width: 0.0,
            height: 0.0,
        }
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// Whether files from outside are dragged, and not something of the page.
pub(crate) fn drags_files(event: &DragData) -> bool {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    if let Some(files) = web::drags_files(event) {
        return files;
    }
    // Other renderers do not tell the kinds, but a page can only drag these.
    const OF_PAGES: [&str; 4] = [
        "text/plain",
        "text/html",
        "text/uri-list",
        "application/json",
    ];
    let data = event.data_transfer();
    !data.files().is_empty() || OF_PAGES.iter().all(|kind| data.get_data(kind).is_none())
}

/// Puts a `popover` above everything else in the page. Outside of the browser the sheet does.
pub(crate) fn raise(event: &MountedEvent) {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    web::raise(event);
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    let _ = event;
}

/// Where the text caret is, or the marked text. Only in the browser, and only for text that
/// is part of the page: a text field does not tell.
pub fn caret() -> Option<Rect> {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    return web::caret();
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    None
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

    /// Selects the text of a field, so that typing replaces it. Only in the browser; elsewhere
    /// the field keeps its caret.
    pub fn select_text(self) {
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        if let Some(node) = self.peek() {
            web::select_text(&node);
        }
    }

    /// Opens the chooser of the file field in the element, for a key. Only in the browser;
    /// elsewhere only a press on the field does it.
    pub(crate) fn choose_files(self) {
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        if let Some(node) = self.peek() {
            web::choose_files(&node);
        }
    }

    /// For `onfocus` of an element that may open an overlay. Outside of the browser nobody can
    /// be asked what has the focus, so an overlay that closes gives it to the element that has
    /// told so. The parts of this crate do it by themselves.
    pub fn note_focus(self) {
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        overlay::set_focused(Some(self), None);
    }

    /// For `onblur` of the same element.
    pub fn note_blur(self) {
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        overlay::set_focused(None, Some(self));
    }

    /// Whether text in the element is marked. Only the browser tells, elsewhere it is `false`.
    pub fn has_marked_text(self) -> bool {
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        return self.peek().is_some_and(|node| web::has_marked_text(&node));
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        false
    }

    /// Scrolls what is around the element until it is in view.
    pub async fn scroll_into_view(self) {
        let Some(node) = self.peek() else { return };
        let options = ScrollToOptions {
            behavior: ScrollBehavior::Instant,
            vertical: ScrollLogicalPosition::Nearest,
            horizontal: ScrollLogicalPosition::Nearest,
        };
        let _ = node.scroll_to_with_options(options).await;
    }

    /// Whether there is more before and after what a scrolling element shows.
    pub(crate) async fn hidden_sides(self) -> (bool, bool) {
        let Some(node) = self.peek() else {
            return (false, false);
        };
        let (Ok(offset), Ok(size), Some(rect)) = (
            node.get_scroll_offset().await,
            node.get_scroll_size().await,
            self.rect().await,
        ) else {
            return (false, false);
        };
        (offset.x > 1.0, offset.x + rect.width < size.width - 1.0)
    }

    /// The height of the content, also of what is scrolled out of view.
    pub(crate) async fn content_height(self) -> Option<f64> {
        Some(self.peek()?.get_scroll_size().await.ok()?.height)
    }

    /// Scroll `container` until this element is visible in it, with `margin` pixels to spare.
    /// Nothing else scrolls, unlike with `scrollIntoView`.
    pub async fn reveal(self, container: NodeRef, axis: Axis, margin: f64) {
        let (Some(item), Some(view)) = (self.rect().await, container.rect().await) else {
            return;
        };
        let Some(node) = container.peek() else { return };
        let Ok(offset) = node.get_scroll_offset().await else {
            return;
        };
        let (delta, target) = match axis {
            Axis::Horizontal => {
                let delta = reveal_delta((item.x, item.width), (view.x, view.width), margin);
                (delta, PixelsVector2D::new(offset.x + delta, offset.y))
            }
            Axis::Vertical => {
                let delta = reveal_delta((item.y, item.height), (view.y, view.height), margin);
                (delta, PixelsVector2D::new(offset.x, offset.y + delta))
            }
        };
        if delta != 0.0 {
            let _ = node.scroll(target, ScrollBehavior::Instant).await;
        }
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
