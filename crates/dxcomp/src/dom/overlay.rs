//! What every open overlay shares: the order in which Escape closes them, clicks outside,
//! the browser's top layer, and where the focus goes afterwards.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dioxus::prelude::*;

#[cfg(all(feature = "web", target_arch = "wasm32"))]
use super::web;
use super::{NodeRef, Rect};

/// Whether overlays are in the browser's top layer. Elsewhere they are fixed elements with a
/// backdrop of their own, which takes the clicks outside.
pub(crate) const TOP_LAYER: bool = cfg!(all(feature = "web", target_arch = "wasm32"));

thread_local! {
    /// The open overlays, innermost last.
    static OPEN: RefCell<Vec<(u64, Callback<()>)>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
}

/// Closes the innermost overlay. `false` if none is open.
pub(crate) fn dismiss_top() -> bool {
    let top = OPEN.with_borrow(|open| open.last().map(|(_, close)| *close));
    if let Some(close) = top {
        close.call(());
    }
    top.is_some()
}

/// What an overlay wants to hear from the page around it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct OverlayEvents {
    /// Escape, or a press outside. `None` for an overlay that does not react, like a tooltip.
    pub(crate) on_close: Option<Callback<()>>,
    /// Something scrolled or changed its size, so the place may be wrong.
    pub(crate) on_move: Callback<()>,
    /// The element that opens and closes the overlay itself.
    pub(crate) opener: Option<NodeRef>,
    /// Give the focus back in the end.
    pub(crate) return_focus: bool,
}

/// Keeps the calling component on the stack of overlays as long as it lives.
pub(crate) fn use_overlay(events: OverlayEvents) -> Overlay {
    let overlay = use_hook(|| Overlay(Rc::new(Inner::new(events))));
    let drop = overlay.clone();
    use_drop(move || drop.0.close());
    overlay
}

#[derive(Clone)]
pub(crate) struct Overlay(Rc<Inner>);

struct Inner {
    id: u64,
    events: OverlayEvents,
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    page: RefCell<Option<web::Page>>,
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    focus: web::FocusReturn,
}

impl Inner {
    fn new(events: OverlayEvents) -> Self {
        let id = NEXT.with(|next| next.replace(next.get() + 1));
        if let Some(close) = events.on_close {
            OPEN.with_borrow_mut(|open| open.push((id, close)));
        }
        Self {
            id,
            events,
            #[cfg(all(feature = "web", target_arch = "wasm32"))]
            page: RefCell::new(None),
            #[cfg(all(feature = "web", target_arch = "wasm32"))]
            focus: web::FocusReturn::capture(),
        }
    }

    fn close(&self) {
        OPEN.with_borrow_mut(|open| open.retain(|(id, _)| *id != self.id));
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        if let Some(page) = self.page.take()
            && self.events.return_focus
        {
            self.focus.restore(page.layer());
        }
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        if self.events.return_focus
            && dioxus::core::Runtime::try_current().is_some()
            && let Some(node) = self.events.opener.and_then(NodeRef::peek)
        {
            // The task must outlive the overlay.
            dioxus::core::spawn_forever(async move {
                let _ = node.set_focus(true).await;
            });
        }
    }
}

impl Overlay {
    /// Puts the drawn layer on top of the page and starts to listen. For `onmounted`.
    pub(crate) fn show(&self, layer: &Rc<MountedData>) {
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        {
            let id = self.0.id;
            let is_top =
                move || OPEN.with_borrow(|open| open.last().is_some_and(|(top, _)| *top == id));
            let page = web::Page::open(layer, self.0.events, is_top);
            self.0.page.replace(page);
        }
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        let _ = layer;
    }

    /// Whether the focus is already in the layer, for example by `autofocus`.
    pub(crate) fn has_focus(&self) -> bool {
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        return self
            .0
            .page
            .borrow()
            .as_ref()
            .is_some_and(web::Page::has_focus);
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        false
    }
}

/// The part of the window that is visible, without an on-screen keyboard. `layer` fills the
/// window, for renderers that cannot tell.
pub(crate) async fn viewport(layer: NodeRef) -> Option<Rect> {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    if let Some(rect) = web::viewport() {
        return Some(rect);
    }
    layer.rect().await
}

/// Focuses the last control in an element, or the element itself where that cannot be told.
pub(crate) async fn focus_last(node: NodeRef) {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    if node.peek().is_some_and(|node| web::focus_last(&node)) {
        return;
    }
    node.focus().await;
}

/// Whether the focus came by keyboard, as far as the renderer tells.
pub(crate) fn focus_is_visible() -> bool {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    return web::focus_is_visible();
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    true
}

/// Whether a right click is on text to edit, where the browser's own menu is of more use.
pub(crate) fn is_on_text_field(event: &MouseEvent) -> bool {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    return web::is_on_text_field(event);
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    {
        let _ = event;
        false
    }
}

/// The element with the focus, for a menu that a key opened.
pub(crate) fn focused_rect() -> Option<Rect> {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    return web::focused_rect();
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    None
}
