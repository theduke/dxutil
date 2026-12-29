//! What every open overlay shares: the order in which Escape closes them, clicks outside,
//! the browser's top layer, and where the focus goes afterwards.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dioxus::prelude::*;

#[cfg(all(feature = "web", target_arch = "wasm32"))]
use super::web;
use super::{NodeRef, Rect};
use crate::parts::FocusUse;

/// Whether overlays are in the browser's top layer. Elsewhere they are fixed elements with a
/// backdrop of their own, which takes the clicks outside.
pub(crate) const TOP_LAYER: bool = cfg!(all(feature = "web", target_arch = "wasm32"));

thread_local! {
    /// The open overlays, innermost last.
    static OPEN: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
    static WATCH: RefCell<Option<Rc<dyn Fn(bool)>>> = const { RefCell::new(None) };
    /// The part with the focus, where the renderer cannot be asked.
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    static FOCUSED: Cell<Option<NodeRef>> = const { Cell::new(None) };
}

/// Remembers which element has the focus. See [`NodeRef::note_focus`].
#[cfg(not(all(feature = "web", target_arch = "wasm32")))]
pub(super) fn set_focused(node: Option<NodeRef>, unless: Option<NodeRef>) {
    FOCUSED.with(|focused| {
        if unless.is_none() || focused.get() == unless {
            focused.set(node);
        }
    });
}

/// Scrolls the part with the focus into view, for when an on-screen keyboard has made the window
/// smaller. Does nothing in the browser, which does so by itself.
pub async fn reveal_focused() {
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    if let Some(node) = FOCUSED.get() {
        node.scroll_into_view().await;
    }
}

struct Open {
    id: u64,
    close: Callback<()>,
    /// Where the focus goes when this closes.
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    opener: Option<NodeRef>,
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    surface: Option<NodeRef>,
}

/// Closes the innermost overlay. `false` if none is open.
///
/// For the back button of a device; Escape does it by itself.
pub fn dismiss_top() -> bool {
    let top = OPEN.with_borrow(|open| open.last().map(|top| top.close));
    if let Some(close) = top {
        close.call(());
    }
    top.is_some()
}

/// Whether an overlay is open that Escape would close. It has the focus or is about to take it.
pub fn overlay_open() -> bool {
    OPEN.with_borrow(|open| !open.is_empty())
}

/// Runs `on_change` with `true` when the first overlay opens and with `false` when the last one
/// has closed, for a device whose back button must be claimed before it is pressed. A later
/// watcher takes the place of an earlier one.
pub fn watch_overlays(on_change: impl Fn(bool) + 'static) {
    WATCH.set(Some(Rc::new(on_change)));
}

/// Tells the watcher if there were none before, or are none any more.
fn tell_watcher(before: usize) {
    let now = OPEN.with_borrow(Vec::len);
    if (before == 0) != (now == 0)
        && let Some(watch) = WATCH.with_borrow(Clone::clone)
    {
        watch(now > 0);
    }
}

/// What an overlay wants to hear from the page around it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct OverlayEvents {
    /// Escape. `None` for an overlay that does not react, like a tooltip.
    pub(crate) on_close: Option<Callback<()>>,
    /// A press outside closes it as well.
    pub(crate) light: bool,
    /// Nothing else can be used while it is open. The layer must be a `dialog`.
    pub(crate) modal: bool,
    /// Something scrolled or changed its size, so the place may be wrong.
    pub(crate) on_move: Callback<()>,
    /// The element that opens and closes the overlay itself.
    pub(crate) opener: Option<NodeRef>,
    pub(crate) focus: FocusUse,
}

/// Closes something that is not a part of this crate in the order of the overlays: while
/// `active` is set, Escape and [`dismiss_top`] call `on_dismiss` unless an overlay was opened
/// later.
pub fn use_dismiss(active: ReadSignal<bool>, on_dismiss: Callback<()>) {
    use_place_in_order(active, on_dismiss, true);
}

/// As [`use_dismiss`], for something in which Escape has steps of its own: only [`dismiss_top`]
/// calls `on_dismiss`, and Escape stays with the page.
pub fn use_dismiss_by_back(active: ReadSignal<bool>, on_dismiss: Callback<()>) {
    use_place_in_order(active, on_dismiss, false);
}

fn use_place_in_order(active: ReadSignal<bool>, on_dismiss: Callback<()>, by_escape: bool) {
    let mut entry = use_hook(|| CopyValue::new(None::<Entry>));
    use_effect(move || {
        // The old one goes first, so that its place in the order goes too.
        entry.set(None);
        if active() {
            entry.set(Some(Entry::new(on_dismiss, by_escape)));
        }
    });
}

/// Tells of Escape while the calling component lives, and leaves the key to the page. Outside
/// of the browser it does nothing.
pub(crate) fn use_escape(on_escape: Callback<()>) {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    use_hook(|| Rc::new(web::on_escape(|| true, on_escape, false)));
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    let _ = on_escape;
}

/// A place in the order of overlays that lasts as long as this value.
struct Entry {
    id: u64,
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    _escape: Option<dxutil::web::EventListener>,
}

impl Entry {
    fn new(on_close: Callback<()>, by_escape: bool) -> Self {
        let id = NEXT.with(|next| next.replace(next.get() + 1));
        let before = OPEN.with_borrow(Vec::len);
        OPEN.with_borrow_mut(|open| {
            open.push(Open {
                id,
                close: on_close,
                #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
                opener: None,
                #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
                surface: None,
            });
        });
        tell_watcher(before);
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        let _ = by_escape;
        Self {
            id,
            #[cfg(all(feature = "web", target_arch = "wasm32"))]
            _escape: by_escape
                .then(|| web::on_escape(move || is_top(id), on_close, true))
                .flatten(),
        }
    }
}

#[cfg(not(all(feature = "web", target_arch = "wasm32")))]
impl Entry {
    fn update(&self, update: impl FnOnce(&mut Open)) {
        OPEN.with_borrow_mut(|open| {
            if let Some(open) = open.iter_mut().find(|open| open.id == self.id) {
                update(open);
            }
        });
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        let before = OPEN.with_borrow(Vec::len);
        OPEN.with_borrow_mut(|open| open.retain(|open| open.id != self.id));
        tell_watcher(before);
    }
}

#[cfg(all(feature = "web", target_arch = "wasm32"))]
fn is_top(id: u64) -> bool {
    OPEN.with_borrow(|open| open.last().is_some_and(|top| top.id == id))
}

#[cfg(not(all(feature = "web", target_arch = "wasm32")))]
fn focus_places() -> Vec<NodeRef> {
    // What has the focus may go away together with the overlay that it is in, so the places
    // further out follow.
    let mut places: Vec<_> = FOCUSED.get().into_iter().collect();
    OPEN.with_borrow(|open| {
        for open in open.iter().rev() {
            places.extend(open.opener);
            places.extend(open.surface);
        }
    });
    places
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
    /// Taken when it closes, so before what waits for the focus.
    entry: RefCell<Option<Entry>>,
    events: OverlayEvents,
    /// Where the focus was, the best place first.
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    before: Vec<NodeRef>,
    /// Something in the layer has had the focus.
    focused: Cell<bool>,
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    page: RefCell<Option<web::Page>>,
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    focus: web::FocusReturn,
}

impl Inner {
    fn new(events: OverlayEvents) -> Self {
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        let before = events.opener.into_iter().chain(focus_places()).collect();
        let entry = events.on_close.map(|on_close| Entry::new(on_close, true));
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        if let Some(entry) = &entry {
            entry.update(|open| open.opener = events.opener);
        }
        Self {
            entry: RefCell::new(entry),
            events,
            #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
            before,
            focused: Cell::new(false),
            #[cfg(all(feature = "web", target_arch = "wasm32"))]
            page: RefCell::new(None),
            #[cfg(all(feature = "web", target_arch = "wasm32"))]
            focus: web::FocusReturn::capture(events.opener),
        }
    }

    /// Whether it has taken the focus, so that it has to give it back.
    fn returns_focus(&self) -> bool {
        match self.events.focus {
            FocusUse::Take => true,
            FocusUse::Leave => self.focused.get(),
            FocusUse::Keep => false,
        }
    }

    fn close(&self) {
        self.entry.take();
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        if let Some(page) = self.page.take()
            && self.returns_focus()
        {
            page.release();
            self.focus.restore(page.layer());
        }
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        if self.returns_focus() && dioxus::core::Runtime::try_current().is_some() {
            let places = self.before.clone();
            // An overlay that opens in the same moment must find the focus where it will be.
            if let Some(place) = places.iter().find(|place| place.peek().is_some()) {
                set_focused(Some(*place), None);
            }
            // The task must outlive the overlay.
            dioxus::core::spawn_forever(async move {
                // The desktop renderer always reports a failure, so the best place comes last
                // instead of the first that works. Places that have gone change nothing.
                for place in places.into_iter().rev() {
                    place.focus().await;
                }
            });
        }
    }
}

impl Overlay {
    /// Puts the drawn layer on top of the page and starts to listen. For `onmounted`.
    pub(crate) fn show(&self, layer: &Rc<MountedData>) {
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        {
            let page = web::Page::open(layer, self.0.events);
            self.0.page.replace(page);
        }
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        let _ = layer;
    }

    /// Gives the focus back while the layer stays, for a control in it that goes away.
    pub(crate) fn return_focus(&self) {
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        if let Some(page) = self.0.page.borrow().as_ref() {
            self.0.focus.restore(page.layer());
        }
    }

    /// For `onfocusin` of the layer.
    pub(crate) fn note_focus(&self) {
        self.0.focused.set(true);
    }

    /// Gives the focus to the surface, unless something in the layer has asked for it, such as
    /// a field with `autofocus`.
    pub(crate) async fn take_focus(&self, surface: NodeRef) {
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        let has_focus = self
            .0
            .page
            .borrow()
            .as_ref()
            .is_some_and(web::Page::has_focus);
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        let has_focus = {
            if let Some(entry) = self.0.entry.borrow().as_ref() {
                entry.update(|open| open.surface = Some(surface));
            }
            // Only events tell here, and they take their time.
            dioxus_sdk_time::sleep(std::time::Duration::from_millis(60)).await;
            self.0.focused.get()
        };
        if !has_focus {
            surface.focus().await;
        }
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

/// How much of the window's lower end an on-screen keyboard covers, where the window does not
/// shrink for it.
pub(crate) fn covered_below() -> f64 {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    return web::covered_below().unwrap_or(0.0);
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    0.0
}
