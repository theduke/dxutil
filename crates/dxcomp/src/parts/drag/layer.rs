//! The one drag of the page, and the pill beside the pointer.
use std::{cell::Cell, collections::HashMap, fmt, hash::Hash, time::Duration};

use dioxus::{
    html::{HasFileData, input_data::MouseButton},
    prelude::*,
};
use dioxus_icons::lucide::{Ban, Files};
use dxutil::time::now_ms;

use super::{DragPayload, DropMark, DropPlace, DropQuery, DropTarget, DropVerdict, place_at};
use crate::dom::{self, Axis, NodeRef, Rect};
use crate::parts::{Count, Icon, IconSlot};

/// How far the pointer moves before a press is a drag.
const START: f64 = 5.0;
const DWELL_MS: f64 = 600.0;
const TICK: Duration = Duration::from_millis(16);
/// Files that were not heard of for this long have left the page.
const FILES_GONE_MS: f64 = 700.0;

/// Names a source or a target of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DragId(u64);

impl DragId {
    #[allow(clippy::new_without_default)] // Each one is another.
    pub fn new() -> Self {
        thread_local! {
            static NEXT: Cell<u64> = const { Cell::new(1) };
        }
        Self(NEXT.with(|next| next.replace(next.get() + 1)))
    }

    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    pub(crate) fn parse(text: &str) -> Option<Self> {
        text.parse().ok().map(Self)
    }
}

impl fmt::Display for DragId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// What the page sees of a drag.
#[derive(Clone)]
struct Active {
    /// `None` for files from outside.
    source: Option<DragId>,
    payload: DragPayload,
}

#[derive(Clone, PartialEq)]
struct Over {
    target: DragId,
    place: DropPlace,
    /// What will happen, or why not.
    verdict: Result<String, String>,
}

#[derive(Clone, Copy)]
struct Target {
    /// The browser finds an element by its place, others ask each for it.
    #[cfg_attr(all(feature = "web", target_arch = "wasm32"), allow(dead_code))]
    node: NodeRef,
    axis: Axis,
    target: CopyValue<Option<DropTarget>>,
}

/// A press that may become a drag.
#[derive(Clone, Copy)]
struct Armed {
    source: DragId,
    payload: Callback<(), Option<DragPayload>>,
    x: f64,
    y: f64,
}

#[derive(Default)]
struct Inner {
    targets: HashMap<DragId, Target>,
    armed: Option<Armed>,
    at: (f64, f64),
    copy: bool,
    /// Since when the pointer has been at the same place of the same target. `None` once
    /// somebody was told.
    dwells: Option<f64>,
    /// When the last drag ended.
    ended: f64,
    /// When files were last seen.
    files: f64,
    /// Outside of the browser: where the targets are.
    rects: Vec<(DragId, Rect)>,
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    watch: Option<dom::DragWatch>,
}

/// A handle to the [`DragProvider`].
#[derive(Clone, Copy)]
pub struct Drags {
    active: Signal<Option<Active>>,
    over: Signal<Option<Over>>,
    /// Read by the pill only.
    pointer: Signal<(f64, f64)>,
    inner: CopyValue<Inner>,
    #[cfg_attr(not(all(feature = "web", target_arch = "wasm32")), allow(dead_code))]
    on_pointer: CopyValue<Option<Callback<PointerNews>>>,
}

impl PartialEq for Drags {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

/// What the window tells while something is pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PointerNews {
    Move { x: f64, y: f64, copy: bool },
    Up { copy: bool },
    Copy(bool),
    Cancel,
}

/// The handle, for lists that draw their own sources. `None` without a [`DragProvider`]: then
/// nothing can be dragged.
pub fn use_drags() -> Option<Drags> {
    use_hook(try_consume_context::<Drags>)
}

impl Drags {
    /// For `onpointerdown` of a source. A finger scrolls, so for it use [`Drags::lift`] after a
    /// long press. A press on a field or on another source inside of this one is not taken.
    pub fn press(
        self,
        event: &PointerEvent,
        source: DragId,
        payload: Callback<(), Option<DragPayload>>,
    ) {
        let mut inner = self.inner;
        if event.pointer_type() == "touch"
            || event.trigger_button() != Some(MouseButton::Primary)
            || inner.peek().armed.is_some()
            || self.active.peek().is_some()
        {
            return;
        }
        let at = event.client_coordinates();
        inner.write().armed = Some(Armed {
            source,
            payload,
            x: at.x,
            y: at.y,
        });
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        if let Some(on_pointer) = *self.on_pointer.peek() {
            inner.write().watch = dom::DragWatch::start(on_pointer);
        }
    }

    /// Begins at once. For a finger that has rested on something. Returns whether there is
    /// something to drag. Then call [`Drags::carry`] and [`Drags::let_go`].
    pub fn lift(
        self,
        source: DragId,
        payload: Callback<(), Option<DragPayload>>,
        x: f64,
        y: f64,
    ) -> bool {
        let Some(payload) = payload.call(()) else {
            return false;
        };
        self.begin(Some(source), payload, x, y);
        true
    }

    pub fn carry(self, x: f64, y: f64) {
        self.moved(x, y);
    }

    /// Drops it where it is.
    pub fn let_go(self) {
        self.end(true);
    }

    pub fn cancel(self) {
        self.end(false);
    }

    /// Whether `source` is dragged. Subscribes the caller to the start and end of all drags.
    pub fn is_source(self, source: DragId) -> bool {
        let active = self.active.read();
        active.as_ref().and_then(|active| active.source) == Some(source)
    }

    /// Whether a drag has ended just now, so that a click is only its end.
    pub fn just_ended(self) -> bool {
        now_ms() - self.inner.peek().ended < 60.0
    }

    pub(super) fn kind(self) -> Option<&'static str> {
        self.active.read().as_ref()?.payload.kind()
    }

    pub(super) fn mark(self, target: DragId) -> Option<DropMark> {
        let over = self.over.read();
        let over = over.as_ref().filter(|over| over.target == target)?;
        Some(match over.verdict {
            Ok(_) => DropMark::At(over.place),
            Err(_) => DropMark::Refused,
        })
    }

    pub(super) fn add_target(
        self,
        node: NodeRef,
        axis: Axis,
        target: CopyValue<Option<DropTarget>>,
    ) -> DragId {
        let (id, mut inner) = (DragId::new(), self.inner);
        inner
            .write()
            .targets
            .insert(id, Target { node, axis, target });
        id
    }

    pub(super) fn remove_target(mut self, id: DragId) {
        if let Ok(mut inner) = self.inner.try_write() {
            inner.targets.remove(&id);
        }
        if (self.over.try_peek()).is_ok_and(|over| over.as_ref().is_some_and(|o| o.target == id)) {
            self.over.set(None);
        }
    }

    fn begin(mut self, source: Option<DragId>, payload: DragPayload, x: f64, y: f64) {
        {
            let mut inner = self.inner.write();
            inner.armed = None;
            inner.at = (x, y);
            inner.rects.clear();
        }
        self.pointer.set((x, y));
        self.active.set(Some(Active { source, payload }));
        self.look();
    }

    fn news(mut self, news: PointerNews) {
        match news {
            PointerNews::Move { x, y, copy } => {
                self.inner.write().copy = copy;
                self.moved(x, y);
            }
            PointerNews::Copy(copy) => {
                if self.inner.peek().copy != copy {
                    self.inner.write().copy = copy;
                    self.look();
                }
            }
            PointerNews::Up { copy } => {
                self.inner.write().copy = copy;
                self.end(true);
            }
            PointerNews::Cancel => self.end(false),
        }
    }

    fn moved(mut self, x: f64, y: f64) {
        if self.active.peek().is_some() {
            if self.inner.peek().at != (x, y) {
                self.inner.write().at = (x, y);
                self.pointer.set((x, y));
                self.look();
            }
            return;
        }
        let armed = self.inner.peek().armed;
        let far = |armed: &Armed| (x - armed.x).hypot(y - armed.y) > START;
        let Some(armed) = armed.filter(far) else {
            return;
        };
        match armed.payload.call(()) {
            Some(payload) => self.begin(Some(armed.source), payload, x, y),
            None => self.disarm(),
        }
    }

    fn disarm(mut self) {
        let mut inner = self.inner.write();
        inner.armed = None;
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        {
            inner.watch = None;
        }
    }

    fn end(mut self, drops: bool) {
        let active = self.active.peek().clone();
        let Some(active) = active else {
            self.disarm();
            return;
        };
        let over = self.over.peek().clone();
        {
            let mut inner = self.inner.write();
            inner.ended = now_ms();
            // The press that ends a drag is no click on what is below it.
            #[cfg(all(feature = "web", target_arch = "wasm32"))]
            if let Some(watch) = inner.watch.take() {
                watch.swallow_click();
            }
        }
        self.active.set(None);
        if self.over.peek().is_some() {
            self.over.set(None);
        }
        let Some(over) = over.filter(|over| drops && over.verdict.is_ok()) else {
            return;
        };
        let target = self.inner.peek().targets.get(&over.target).copied();
        let target = target.and_then(|target| target.target.peek().clone());
        if let Some(target) = target {
            target.on_drop.call(DropQuery {
                payload: active.payload,
                place: over.place,
                copy: self.inner.peek().copy,
            });
        }
    }

    /// Asks the targets below the pointer, the innermost first.
    fn look(mut self) {
        let Some(payload) = (self.active.peek().as_ref()).map(|active| active.payload.clone())
        else {
            return;
        };
        let ((x, y), copy) = {
            let inner = self.inner.peek();
            (inner.at, inner.copy)
        };
        let mut found = None;
        for (id, rect) in self.below(x, y) {
            let target = self.inner.peek().targets.get(&id).copied();
            let Some((axis, target)) =
                target.and_then(|target| Some((target.axis, target.target.peek().clone()?)))
            else {
                continue;
            };
            let Some((first, second)) = place_at(rect, x, y, target.places, axis) else {
                continue;
            };
            let ask = |place| {
                target.judge.call(DropQuery {
                    payload: payload.clone(),
                    place,
                    copy,
                })
            };
            let (mut place, mut verdict) = (first, ask(first));
            if let (Some(second), DropVerdict::Refuse(_) | DropVerdict::Ignore) = (second, &verdict)
            {
                let other = ask(second);
                if matches!(other, DropVerdict::Accept(_)) || verdict == DropVerdict::Ignore {
                    (place, verdict) = (second, other);
                }
            }
            let verdict = match verdict {
                DropVerdict::Accept(text) => Ok(text),
                DropVerdict::Refuse(why) => Err(why),
                DropVerdict::Ignore => continue,
                DropVerdict::Nothing => break,
            };
            found = Some(Over {
                target: id,
                place,
                verdict,
            });
            break;
        }
        if *self.over.peek() == found {
            return;
        }
        let same = {
            let over = self.over.peek();
            let place = |over: &Over| (over.target, over.place);
            over.as_ref().map(place) == found.as_ref().map(place)
        };
        if !same {
            self.inner.write().dwells = found.is_some().then(now_ms);
        }
        self.over.set(found);
    }

    fn below(self, x: f64, y: f64) -> Vec<(DragId, Rect)> {
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        return dom::drop_targets_at(x, y);
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        {
            let inner = self.inner.peek();
            let is_in =
                |rect: &Rect| x >= rect.x && x < rect.right() && y >= rect.y && y < rect.bottom();
            let hits = inner.rects.iter().filter(|(_, rect)| is_in(rect));
            let mut hits: Vec<_> = hits.copied().collect();
            // The inner one of two is the smaller one.
            let size = |rect: &Rect| rect.width * rect.height;
            hits.sort_by(|a, b| size(&a.1).total_cmp(&size(&b.1)));
            hits
        }
    }

    /// Scrolls near an edge, and tells a target where the pointer rests.
    async fn tick(mut self, turn: u32) {
        let (x, y) = self.inner.peek().at;
        #[cfg(all(feature = "web", target_arch = "wasm32"))]
        let look = dom::scroll_at_edge(x, y) || turn % 12 == 0;
        #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
        let look = {
            let _ = (x, y);
            let fresh = turn % 12 == 0;
            if fresh {
                self.measure().await;
            }
            fresh
        };
        if look {
            self.look();
        }
        let dwells = self.inner.peek().dwells;
        if dwells.is_some_and(|since| now_ms() - since > DWELL_MS) {
            self.inner.write().dwells = None;
            let into = (self.over.peek().as_ref())
                .filter(|over| over.place == DropPlace::Into)
                .map(|over| over.target);
            let target = into.and_then(|id| self.inner.peek().targets.get(&id).copied());
            let dwell = target.and_then(|target| target.target.peek().as_ref()?.on_dwell);
            if let Some(dwell) = dwell {
                dwell.call(());
            }
        }
        let files = matches!(
            self.active.peek().as_ref().map(|active| &active.payload),
            Some(DragPayload::OsFiles(_))
        );
        if files && now_ms() - self.inner.peek().files > FILES_GONE_MS {
            self.end(false);
        }
    }

    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    async fn measure(mut self) {
        // The target below the pointer comes wholly into view, and so the page goes on.
        let over = self.over.peek().as_ref().map(|over| over.target);
        let targets: Vec<_> = (self.inner.peek().targets.iter())
            .map(|(id, target)| (*id, target.node))
            .collect();
        let mut rects = Vec::with_capacity(targets.len());
        for (id, node) in targets {
            if Some(id) == over {
                node.scroll_into_view().await;
            }
            if let Some(rect) = node.rect().await {
                rects.push((id, rect));
            }
        }
        self.inner.write().rects = rects;
    }

    /// Files from outside are over the page. Returns whether something takes them.
    fn files_over(mut self, event: &DragEvent) -> bool {
        if !dom::drags_files(event) {
            return false;
        }
        let at = event.client_coordinates();
        self.inner.write().files = now_ms();
        if self.active.peek().is_none() {
            self.begin(None, DragPayload::OsFiles(Vec::new()), at.x, at.y);
        } else {
            self.moved(at.x, at.y);
        }
        self.over
            .peek()
            .as_ref()
            .is_some_and(|over| over.verdict.is_ok())
    }

    fn files_dropped(mut self, event: &DragEvent) {
        if self.files_over(event) {
            event.prevent_default();
            let files = DragPayload::OsFiles(event.files());
            if let Some(active) = self.active.write().as_mut() {
                active.payload = files;
            }
            self.end(true);
        } else if self.active.peek().is_some() {
            self.end(false);
        }
    }
}

/// Lets everything in it be dragged and take what is dragged. Once, around the page.
#[component]
pub fn DragProvider(children: Element) -> Element {
    let drags = Drags {
        active: use_signal(|| None),
        over: use_signal(|| None),
        pointer: use_signal(|| (0.0, 0.0)),
        inner: use_hook(|| CopyValue::new(Inner::default())),
        on_pointer: use_hook(|| CopyValue::new(None)),
    };
    let drags = use_context_provider(|| drags);
    let on_pointer = use_callback(move |news| drags.news(news));
    use_hook(|| {
        let mut slot = drags.on_pointer;
        slot.set(Some(on_pointer));
    });
    let is_active = use_memo(move || drags.active.read().is_some());
    dom::use_dismiss(is_active.into(), use_callback(move |()| drags.cancel()));
    use_resource(move || {
        let on = is_active();
        async move {
            // The resource starts again, and so ends the loop, when the drag is over.
            if !on {
                return;
            }
            let mut turn = 0;
            loop {
                drags.tick(turn).await;
                turn += 1;
                dioxus_sdk_time::sleep(TICK).await;
            }
        }
    });
    rsx! {
        div {
            class: "dxc-drag-page",
            ondragover: move |event: DragEvent| if drags.files_over(&event) { event.prevent_default() },
            ondrop: move |event: DragEvent| drags.files_dropped(&event),
            onpointermove: move |event: PointerEvent| root_news(drags, &event, false),
            onpointerup: move |event: PointerEvent| root_news(drags, &event, true),
            {children}
        }
        if is_active() {
            Pill { drags }
        }
    }
}

/// In the browser the window tells, also when the pointer is outside of it.
fn root_news(drags: Drags, event: &PointerEvent, up: bool) {
    if cfg!(all(feature = "web", target_arch = "wasm32"))
        || event.pointer_type() == "touch"
        || (drags.inner.peek().armed.is_none() && drags.active.peek().is_none())
    {
        return;
    }
    let (at, keys) = (event.client_coordinates(), event.modifiers());
    let copy = keys.ctrl() || keys.alt();
    // The button was let go outside of the window.
    let gone = !up && event.held_buttons().is_empty();
    drags.news(match (up, gone) {
        (true, _) => PointerNews::Up { copy },
        (_, true) => PointerNews::Cancel,
        _ => PointerNews::Move {
            x: at.x,
            y: at.y,
            copy,
        },
    });
}

/// What is dragged and what will happen, beside the pointer.
#[component]
fn Pill(drags: Drags) -> Element {
    let (label, count, files) = match drags.active.read().as_ref().map(|active| &active.payload) {
        Some(DragPayload::Items { label, count, .. }) => (label.clone(), *count, false),
        Some(DragPayload::OsFiles(_)) => (String::new(), 0, true),
        None => return rsx! {},
    };
    let over = drags.over.read().clone();
    let copies = drags.inner.peek().copy;
    let refused = over.as_ref().is_some_and(|over| over.verdict.is_err());
    let text = over.map(|over| match over.verdict {
        Ok(text) | Err(text) => text,
    });
    if files && text.is_none() {
        return rsx! {};
    }
    rsx! {
        style { "html, html * {{ cursor: grabbing !important; -webkit-user-select: none !important; user-select: none !important; }}" }
        Follower { drags,
            div {
                class: "dxc-drag-pill", role: "status",
                "data-refused": refused.then_some("true"),
                if !files {
                    div { class: "dxc-drag-what",
                        if count > 1 { Count { value: count } }
                        span { class: "dxc-drag-label", "{label}" }
                    }
                }
                if let Some(text) = text.filter(|text| !text.is_empty()) {
                    div { class: "dxc-drag-verdict",
                        if refused {
                            IconSlot { icon: Icon(|| rsx! { Ban {} }) }
                        } else if copies {
                            IconSlot { icon: Icon(|| rsx! { Files {} }) }
                        }
                        span { "{text}" }
                    }
                }
            }
        }
    }
}

/// Alone with the pointer: a move draws nothing but this place.
#[component]
fn Follower(drags: Drags, children: Element) -> Element {
    let (x, y) = (drags.pointer)();
    rsx! {
        div {
            class: "dxc-drag-follower", popover: "manual",
            style: "--d-x: {x:.0}px; --d-y: {y:.0}px",
            onmounted: move |event| dom::raise(&event),
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::super::DropPlaces;
    use super::*;

    #[test]
    fn the_innermost_target_that_wants_it_gets_it() {
        fn app() -> Element {
            rsx! { DragProvider { Inside {} } }
        }
        #[component]
        fn Inside() -> Element {
            let drags = use_context::<Drags>();
            let log = use_context::<Rc<RefCell<Vec<String>>>>();
            let nodes = [crate::dom::use_node_ref(), crate::dom::use_node_ref()];
            use_hook(move || {
                let target = |name: &'static str, places, only: Option<DropPlace>| {
                    let log = log.clone();
                    CopyValue::new(Some(DropTarget {
                        places,
                        judge: Callback::new(move |query: DropQuery| {
                            if query.copy {
                                DropVerdict::Refuse("no copies".into())
                            } else if only.is_some_and(|only| only != query.place) {
                                DropVerdict::Ignore
                            } else {
                                DropVerdict::Accept(name.into())
                            }
                        }),
                        on_drop: Callback::new(move |query: DropQuery| {
                            log.borrow_mut().push(format!("{name} {:?}", query.place));
                        }),
                        on_dwell: None,
                    }))
                };
                let (between, into) = (true, true);
                let row = target("row", DropPlaces { between, into }, Some(DropPlace::Before));
                let page = target(
                    "page",
                    DropPlaces {
                        between: false,
                        into,
                    },
                    None,
                );
                let row = drags.add_target(nodes[0], Axis::Vertical, row);
                let page = drags.add_target(nodes[1], Axis::Vertical, page);
                let rect = |y, height| Rect {
                    x: 0.0,
                    y,
                    width: 100.0,
                    height,
                };
                let source = DragId::new();
                let payload = Callback::new(|()| Some(DragPayload::items("row", "A", vec![1])));
                let rects = vec![(page, rect(0.0, 400.0)), (row, rect(100.0, 40.0))];
                let at = |x, y, copy| {
                    let mut inner = drags.inner;
                    assert!(drags.lift(source, payload, 0.0, 0.0));
                    inner.write().rects = rects.clone();
                    drags.news(PointerNews::Move { x, y, copy });
                };
                for (y, copy) in [
                    (105.0, false),
                    (135.0, false),
                    (300.0, false),
                    (300.0, true),
                ] {
                    at(10.0, y, copy);
                    drags.let_go();
                }
                // Outside of all, and given up.
                at(500.0, 10.0, false);
                drags.let_go();
                at(10.0, 105.0, false);
                drags.cancel();
                assert!(drags.active.peek().is_none() && drags.over.peek().is_none());
            });
            rsx! {}
        }
        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        let mut dom = VirtualDom::new(app);
        dom.provide_root_context(log.clone());
        dom.rebuild_in_place();
        assert_eq!(*log.borrow(), ["row Before", "page Into", "page Into"]);
    }
}
