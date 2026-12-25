//! The browser's side of [`super`], with `web-sys`.
use std::rc::Rc;

use dioxus::prelude::{Event, MountedData, MouseData};
use dxutil::web::EventListener;
use web_sys::wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, Node};

use super::{OverlayEvents, Rect};

const TABBABLE: &str = "a[href], button:not(:disabled), input:not(:disabled), \
    select:not(:disabled), textarea:not(:disabled), summary, [contenteditable=true], \
    [tabindex]:not([tabindex='-1'])";

fn document() -> Option<web_sys::Document> {
    web_sys::window()?.document()
}

fn active() -> Option<HtmlElement> {
    document()?.active_element()?.dyn_into().ok()
}

fn html(node: &MountedData) -> Option<HtmlElement> {
    node.downcast::<Element>()?.dyn_ref().cloned()
}

fn rect(rect: &web_sys::DomRect) -> Rect {
    Rect {
        x: rect.x(),
        y: rect.y(),
        width: rect.width(),
        height: rect.height(),
    }
}

fn focus(element: &HtmlElement) -> bool {
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    element.focus_with_options(&options).is_ok()
}

/// Focus without scrolling the page. `false` if the element is not one of the browser's.
pub(super) fn focus_quietly(node: &MountedData) -> bool {
    html(node).is_some_and(|element| focus(&element))
}

pub(super) fn focus_last(node: &MountedData) -> bool {
    let Some(list) = html(node).and_then(|element| element.query_selector_all(TABBABLE).ok())
    else {
        return false;
    };
    (0..list.length())
        .rev()
        .filter_map(|index| list.item(index)?.dyn_into::<HtmlElement>().ok())
        // What is not drawn cannot take the focus.
        .find(|element| element.get_client_rects().length() > 0)
        .is_some_and(|element| focus(&element))
}

pub(super) fn focus_is_visible() -> bool {
    active().is_some_and(|element| element.matches(":focus-visible").unwrap_or(true))
}

pub(super) fn focused_rect() -> Option<Rect> {
    Some(rect(&active()?.get_bounding_client_rect()))
}

pub(super) fn is_on_text_field(event: &Event<MouseData>) -> bool {
    event
        .downcast::<web_sys::MouseEvent>()
        .and_then(|event| event.target()?.dyn_into::<Element>().ok())
        .and_then(|element| {
            let selector = "input, textarea, select, [contenteditable=true]";
            element.closest(selector).ok()?
        })
        .is_some()
}

pub(super) fn viewport() -> Option<Rect> {
    let window = web_sys::window()?;
    let Some(view) = window.visual_viewport() else {
        return Some(Rect {
            x: 0.0,
            y: 0.0,
            width: window.inner_width().ok()?.as_f64()?,
            height: window.inner_height().ok()?.as_f64()?,
        });
    };
    Some(Rect {
        x: view.offset_left(),
        y: view.offset_top(),
        width: view.width(),
        height: view.height(),
    })
}

pub(super) fn caret() -> Option<Rect> {
    let selection = web_sys::window()?.get_selection().ok()??;
    if selection.range_count() == 0 {
        return None;
    }
    let range = selection.get_range_at(0).ok()?;
    let found = rect(&range.get_bounding_client_rect());
    if found.height > 0.0 {
        return Some(found);
    }
    // A caret in an empty line has no rectangle, so take the line.
    let node = range.start_container().ok()?;
    let element = match node.dyn_ref::<Element>() {
        Some(element) => element.clone(),
        None => node.parent_element()?,
    };
    let line = rect(&element.get_bounding_client_rect());
    Some(Rect { width: 0.0, ..line })
}

/// Where the focus was, with the places to go to if that element is gone by then.
pub(super) struct FocusReturn(Vec<HtmlElement>);

impl FocusReturn {
    pub(super) fn capture() -> Self {
        let mut places: Vec<HtmlElement> = active().into_iter().collect();
        // A menu that opens this overlay closes at the same time. Its opener stays.
        LAYERS.with_borrow(|layers| {
            for (layer, focus) in layers.iter().rev() {
                if places.iter().any(|place| layer.contains(Some(place))) {
                    places.extend(focus.iter().cloned());
                }
            }
        });
        Self(places)
    }

    /// Gives the focus back, unless it has already gone somewhere else.
    pub(super) fn restore(&self, layer: &Node) {
        let ours = match active() {
            Some(active) => layer.contains(Some(&active)) || active.tag_name() == "BODY",
            None => true,
        };
        if ours
            && let Some(place) = self
                .0
                .iter()
                .find(|place| place.is_connected() && !layer.contains(Some(place)))
        {
            focus(place);
        }
    }
}

thread_local! {
    /// The drawn layers with the focus from before.
    static LAYERS: std::cell::RefCell<Vec<(Node, Vec<HtmlElement>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// An overlay's layer in the page, and its listeners. Dropping it removes them.
pub(super) struct Page {
    layer: HtmlElement,
    _listeners: Vec<EventListener>,
}

impl Page {
    pub(super) fn open(
        layer: &Rc<MountedData>,
        events: OverlayEvents,
        is_top: impl Fn() -> bool + 'static,
    ) -> Option<Self> {
        let layer = html(layer)?;
        let before = FocusReturn::capture().0;
        // Fails only if it is shown already.
        let _ = layer.show_popover();
        LAYERS.with_borrow_mut(|layers| layers.push((layer.clone().into(), before)));

        let window = web_sys::window()?;
        let document = window.document()?;
        let mut listeners = Vec::new();
        let mut listen =
            |target: &web_sys::EventTarget, name: &str, handler: Box<dyn FnMut(web_sys::Event)>| {
                // Capture, so that no handler of the page can keep the event from here.
                listeners.extend(EventListener::new(target, name, true, handler).ok());
            };

        if let Some(on_close) = events.on_close {
            listen(
                &document,
                "keydown",
                Box::new(move |event| {
                    let Some(key) = event.dyn_ref::<web_sys::KeyboardEvent>() else {
                        return;
                    };
                    // Escape in an input method only ends the composition.
                    if key.key() == "Escape" && !key.is_composing() && is_top() {
                        event.prevent_default();
                        event.stop_immediate_propagation();
                        on_close.call(());
                    }
                }),
            );
            let inside = layer.clone();
            listen(
                &document,
                "pointerdown",
                Box::new(move |event| {
                    let target = event.target().and_then(|t| t.dyn_into::<Node>().ok());
                    let opener = events.opener.and_then(|node| html(&*node.peek()?));
                    let on = |element: &HtmlElement| element.contains(target.as_ref());
                    if !on(&inside) && !opener.as_ref().is_some_and(on) {
                        on_close.call(());
                    }
                }),
            );
        }

        let inside = layer.clone();
        let on_move = events.on_move;
        listen(
            &document,
            "scroll",
            Box::new(move |event| {
                let target = event.target().and_then(|t| t.dyn_into::<Node>().ok());
                if !inside.contains(target.as_ref()) {
                    on_move.call(());
                }
            }),
        );
        let moved = move || Box::new(move |_: web_sys::Event| on_move.call(()));
        listen(&window, "resize", moved());
        if let Some(view) = window.visual_viewport() {
            listen(&view, "resize", moved());
            listen(&view, "scroll", moved());
        }
        Some(Self {
            layer,
            _listeners: listeners,
        })
    }

    pub(super) fn layer(&self) -> &Node {
        &self.layer
    }

    pub(super) fn has_focus(&self) -> bool {
        active().is_some_and(|active| self.layer.contains(Some(&active)))
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        LAYERS.with_borrow_mut(|layers| {
            layers.retain(|(layer, _)| !layer.is_same_node(Some(&self.layer)));
        });
    }
}
