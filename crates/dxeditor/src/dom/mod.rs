//! Browser adapter. The engine owns no browser objects and remains native-testable.
mod block_drag;
mod clipboard;
mod composer;
mod containers;
pub mod geometry;
mod hit;
mod input;
pub mod islands;
pub mod mapping;
pub mod media;
pub mod render;
mod scrolling;
pub mod selection_sync;
use crate::engine::{
    Command, EditorEngine, EditorSelection, EngineInput, EngineOutput, FocusTarget,
    InlineContainerRef, RenderPlan,
};
use dxutil::{time::now_ms, web::EventListener};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Element, Event, MutationObserver, MutationObserverInit};
fn is_form_control(element: &Element) -> bool {
    matches!(
        element.tag_name().as_str(),
        "SELECT" | "INPUT" | "TEXTAREA" | "BUTTON"
    )
}
/// Whether the native selection counts while blocks are selected, so that a
/// selection which crossed a border can become text again.
#[derive(Clone, Copy, PartialEq)]
enum Following {
    No,
    /// The pointer went down in text and is still there.
    Pointer,
    /// The browser took a touch over. Its handles report no pointer events, so
    /// this lasts until the next one or a key.
    Handles,
}

pub type Host = Rc<RefCell<DomHost>>;
pub struct DomHost {
    pub root: Element,
    pub engine: Rc<RefCell<EditorEngine>>,
    pub(crate) renderer: render::Renderer,
    pub(crate) composing: Option<InlineContainerRef>,
    /// Set while Escape was the last thing that happened, so that Tab leaves the editor instead of
    /// indenting. Holds where writing continues for whoever comes back.
    pub(crate) leaving: Option<EditorSelection>,
    pub(crate) shift: bool,
    pub(crate) last_composition: f64,
    pub(crate) safari: bool,
    pub(crate) plain_paste: bool,
    pub(crate) max_inline_paste_chars: usize,
    pub(crate) drag_uids: Vec<String>,
    pub(crate) drop_target: Option<(String, crate::engine::commands::BlockPlacement)>,
    listeners: Vec<EventListener>,
    observer: Option<MutationObserver>,
    observer_callback: Option<Closure<dyn FnMut(js_sys::Array, MutationObserver)>>,
    resize: Option<web_sys::ResizeObserver>,
    resize_callback: Option<Closure<dyn FnMut(js_sys::Array, web_sys::ResizeObserver)>>,
    session: String,
    callback: Rc<dyn Fn(Vec<EngineOutput>)>,
    pub(crate) composer_callback: Option<Rc<dyn Fn(crate::profiles::composer::ComposerEvent)>>,
    visibility_callback: Option<Rc<dyn Fn(String, bool)>>,
    intersection: Option<web_sys::IntersectionObserver>,
    intersection_callback: Option<Closure<dyn FnMut(js_sys::Array, web_sys::IntersectionObserver)>>,
    media: media::Media,
    pending: Vec<EngineOutput>,
    destroyed: bool,
    pub(crate) native_file_drop: bool,
    pub(crate) drag_indicator: Option<Element>,
    pub(crate) drag_ghost: Option<Element>,
    pub(crate) cell_drag: Option<(String, (usize, usize))>,
    pub(crate) hovered_cell: Option<(String, (usize, usize))>,
    pub(crate) table_drag: Option<(String, usize)>,
    /// A column border being dragged.
    resizing: Option<containers::Resize>,
    /// The tab under dragged blocks and since when.
    hovered_tab: Option<(String, f64)>,
    following: Following,
    /// The text had the focus when the pointer went down.
    writing: bool,
    frame: Option<i32>,
    scroll_selection: bool,
    last_geometry: crate::engine::ui_state::Geometry,
    /// Where the editor lay in the window when it was measured.
    last_place: crate::engine::ui_state::Rect,
    follow_frame: Option<i32>,
    /// The selection whose decorations (`data-selected`) the DOM currently shows.
    decorated: Option<crate::engine::EditorSelection>,
    /// The block holding the text caret, marked `data-caret`.
    caret_block: Option<Element>,
}
impl DomHost {
    pub fn mount(
        host: Element,
        engine: Rc<RefCell<EditorEngine>>,
        callback: Rc<dyn Fn(Vec<EngineOutput>)>,
    ) -> Result<Host, JsValue> {
        if let Some(window) = web_sys::window() {
            engine.borrow_mut().options.origin = window.location().origin().ok();
            let platform = window
                .navigator()
                .platform()
                .unwrap_or_default()
                .to_lowercase();
            engine.borrow_mut().options.mac = platform.contains("mac")
                || platform.contains("iphone")
                || platform.contains("ipad");
        }
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            if let Some(raw) = storage.get_item("dxeditor-recent-blocks").ok().flatten() {
                if let Ok(ids) = serde_json::from_str(&raw) {
                    engine.borrow_mut().set_recent_blocks(ids);
                }
            }
            if let Some(raw) = storage.get_item("dxeditor-recent-mentions").ok().flatten() {
                if let Ok(candidates) = serde_json::from_str(&raw) {
                    engine.borrow_mut().set_recent_mentions(candidates);
                }
            }
            if let Some(color) = storage.get_item("dxeditor-last-highlight").ok().flatten() {
                engine.borrow_mut().set_last_highlight(color);
            }
        }
        let doc = host
            .owner_document()
            .ok_or_else(|| JsValue::from_str("Editor host has no document"))?;
        let root = doc.create_element("div")?;
        let composer = engine.borrow().profile() == crate::engine::Profile::Composer;
        root.set_class_name(if composer {
            "dxeditor-engine__content dx-composer-content"
        } else {
            "dxeditor-engine__content dxeditor-engine__blocks"
        });
        root.set_attribute(
            "contenteditable",
            if engine.borrow().read_only() {
                "false"
            } else {
                "true"
            },
        )?;
        root.set_attribute("role", "textbox")?;
        root.set_attribute("aria-multiline", "true")?;
        root.set_attribute("aria-label", "Document editor")?;
        root.set_attribute("translate", "no")?;
        root.set_attribute("spellcheck", "true")?;
        root.set_attribute("tabindex", "0")?;
        let session = host
            .closest("[data-dxeditor-session]")?
            .and_then(|e| e.get_attribute("data-dxeditor-session"))
            .unwrap_or_default();
        if !composer {
            root.set_attribute("aria-describedby", &format!("{session}-keys"))?;
        }
        let native_file_drop =
            host.get_attribute("data-native-file-drop").as_deref() == Some("true");
        host.set_text_content(None);
        host.append_child(&root)?;
        let result = Rc::new(RefCell::new(Self {
            root,
            engine,
            renderer: render::Renderer::default(),
            composing: None,
            shift: false,
            leaving: None,
            last_composition: -1000.,
            safari: web_sys::window()
                .and_then(|w| w.navigator().user_agent().ok())
                .is_some_and(|s| {
                    s.contains("Safari")
                        && !s.contains("Chrome")
                        && !s.contains("Chromium")
                        && !s.contains("Android")
                }),
            plain_paste: false,
            max_inline_paste_chars: 5000,
            drag_uids: vec![],
            drop_target: None,
            listeners: vec![],
            observer: None,
            observer_callback: None,
            resize: None,
            resize_callback: None,
            session,
            callback,
            composer_callback: None,
            visibility_callback: None,
            intersection: None,
            intersection_callback: None,
            media: media::Media::default(),
            pending: vec![],
            destroyed: false,
            native_file_drop,
            drag_indicator: None,
            drag_ghost: None,
            cell_drag: None,
            hovered_cell: None,
            table_drag: None,
            resizing: None,
            hovered_tab: None,
            following: Following::No,
            writing: false,
            frame: None,
            scroll_selection: false,
            last_geometry: crate::engine::ui_state::Geometry::default(),
            last_place: crate::engine::ui_state::Rect::default(),
            follow_frame: None,
            decorated: None,
            caret_block: None,
        }));
        {
            let mut h = result.borrow_mut();
            let plan = RenderPlan {
                full: true,
                structure_changed: true,
                dirty: vec![],
            };
            let root = h.root.clone();
            let engine = h.engine.clone();
            h.renderer.render(&root, &engine.borrow(), &plan, None)?;
        }
        input::install(&result)?;
        clipboard::install(&result)?;
        media::install(&result)?;
        containers::install(&result)?;
        Self::observe(&result)?;
        {
            let mut h = result.borrow_mut();
            islands::adopt_all(&h.root, &h.session);
            let root = h.root.clone();
            let engine = h.engine.clone();
            let requests = h.media.refresh(&root, &engine.borrow(), None);
            h.pending.extend(requests);
        }
        let initial = result.borrow().engine.borrow().ui_state();
        Self::publish(&result, vec![EngineOutput::UiState(initial)]);
        Ok(result)
    }
    pub fn dispatch(host: &Host, input: EngineInput) {
        // Without a picker of the host, the editor answers with suggestions of its own.
        let asks =
            matches!(&input, EngineInput::Command(Command::Request(event)) if event.opens_dialog());
        if let Ok(mut h) = host.try_borrow_mut() {
            h.leaving = None;
        }
        let measured = now_ms();
        let output = {
            let Ok(h) = host.try_borrow() else { return };
            if h.destroyed {
                return;
            }
            let mut e = h.engine.borrow_mut();
            if web_sys::window().and_then(|w| w.performance()).is_some() {
                e.set_time_ms(now_ms() as u64);
            }
            if let EngineInput::Command(Command::InsertBlocks {
                at: crate::InsertAt::Coords { x, y },
                mut nodes,
            }) = input
            {
                // The engine is borrowed here, and hit testing reads it too.
                drop(e);
                let nearest = hit::nearest(&h, x, y);
                e = h.engine.borrow_mut();
                if let Some(hit::Hit { uid, rect, .. }) = nearest {
                    let (parent, index) =
                        crate::engine::model::location(e.document(), &uid).unwrap();
                    for node in &mut nodes {
                        if node.kind.0 != "block" {
                            *node = crate::engine::model::block_node(node.clone());
                        }
                    }
                    let selection = nodes
                        .last()
                        .and_then(|n| n.id.as_ref())
                        .map(|id| crate::engine::EditorSelection::Node(id.0.clone()))
                        .unwrap_or_else(|| e.selection().clone());
                    let tx = crate::engine::Transaction::new(
                        vec![crate::engine::Op::InsertBlocks {
                            parent,
                            index: index + usize::from(y >= rect.y() + rect.height() / 2.),
                            blocks: nodes,
                        }],
                        e.selection().clone(),
                        selection,
                        crate::engine::TxKind::Paste,
                    );
                    e.transact(tx).unwrap_or_default()
                } else {
                    e.run(Command::InsertBlocks {
                        at: crate::InsertAt::Selection,
                        nodes,
                    })
                }
            } else {
                e.handle(input)
            }
        };
        let elapsed = now_ms() - measured;
        if host.borrow().root.has_attribute("data-measure-timings") {
            let _ = host
                .borrow()
                .root
                .set_attribute("data-perf-engine-ms", &elapsed.to_string());
        }
        Self::publish_answer(host, output, asks);
    }
    pub fn run(host: &Host, command: Command) {
        Self::dispatch(host, EngineInput::Command(command));
    }
    /// Writes the whole document again, over whatever the browser made of it.
    pub(crate) fn redraw(host: &Host) {
        if let Ok(mut host) = host.try_borrow_mut() {
            host.renderer = render::Renderer::default();
        }
        let selection = host.borrow().engine.borrow().selection().clone();
        Self::publish(
            host,
            vec![
                EngineOutput::Render(RenderPlan {
                    full: true,
                    structure_changed: true,
                    dirty: vec![],
                }),
                EngineOutput::ApplySelection(selection),
            ],
        );
    }
    pub fn publish(host: &Host, output: Vec<EngineOutput>) {
        Self::publish_answer(host, output, false);
    }
    /// `asked`: these are the answers to a request for a dialog.
    fn publish_answer(host: &Host, mut output: Vec<EngineOutput>, asked: bool) {
        let measured = now_ms();
        let callback = {
            let Ok(mut h) = host.try_borrow_mut() else {
                return;
            };
            if h.destroyed {
                return;
            }
            if let Err(err) = h.refresh(&output) {
                output.push(EngineOutput::Request(crate::EngineEvent::Error {
                    code: "dom".into(),
                    message: format!("{err:?}"),
                    recoverable: true,
                }));
            }
            output.append(&mut h.pending);
            let opens = |output: &EngineOutput| matches!(output, EngineOutput::Request(event) if event.opens_dialog());
            if asked || output.iter().any(opens) {
                h.hand_over_focus();
            }
            h.reconcile_focus();
            let mut state = h.engine.borrow().ui_state();
            h.follow_list(state.suggestion.is_some());
            state.geometry = h.last_geometry.clone();
            output.retain(|o| !matches!(o, EngineOutput::UiState(_)));
            output.push(EngineOutput::UiState(state));
            h.callback.clone()
        };
        let render_elapsed = now_ms() - measured;
        let root = host.borrow().root.clone();
        if root.has_attribute("data-measure-timings") {
            let _ = root.set_attribute("data-perf-render-ms", &render_elapsed.to_string());
        }
        let callback_started = now_ms();
        let media_requested = output.iter().any(|o| {
            matches!(
                o,
                EngineOutput::Request(crate::EngineEvent::MediaUrlQuery { .. })
            )
        });
        callback(output);
        if root.has_attribute("data-measure-timings") {
            let _ = root.set_attribute(
                "data-perf-callback-ms",
                &(now_ms() - callback_started).to_string(),
            );
        }
        if media_requested {
            media::schedule_timeout(host);
        }
        Self::schedule_geometry(host);
    }
    /// Keeps the selection decorations in step with the engine. They are
    /// refreshed whenever the selection changes, natively or by command, and
    /// after a render that may have replaced decorated elements. Moving a
    /// text caret only moves the `data-caret` mark of its block.
    fn decorate_selection(&mut self, output: &[EngineOutput]) {
        use crate::engine::EditorSelection;
        let engine = self.engine.borrow();
        let selection = engine.selection();
        let rendered = output.iter().any(|o| matches!(o, EngineOutput::Render(_)));
        let text = matches!(selection, EditorSelection::Text(_));
        let was_text = matches!(self.decorated, Some(EditorSelection::Text(_)));
        let unchanged = self.decorated.as_ref() == Some(selection);
        // Text-to-text moves carry no decorations; an unchanged non-text
        // selection needs them again only when a render replaced elements.
        let between_text = text && was_text;
        let still_decorated = unchanged && !(rendered && !text);
        if !between_text && !still_decorated {
            selection_sync::decorate(&self.root, &engine);
        }
        self.decorated = Some(selection.clone());
        let caret = text
            .then(|| crate::engine::commands::blocks::current_uid(&engine))
            .flatten()
            .and_then(|uid| self.renderer.blocks.get(&uid).cloned());
        if rendered || caret != self.caret_block {
            if let Some(previous) = self.caret_block.take() {
                let _ = previous.remove_attribute("data-caret");
            }
            if let Some(block) = &caret {
                let _ = block.set_attribute("data-caret", "");
            }
            self.caret_block = caret;
        }
    }
    pub(crate) fn owns_focus(&self, element: &Element) -> bool {
        if element
            .closest(".dxeditor-island")
            .ok()
            .flatten()
            .is_some_and(|island| self.root.contains(Some(&island)))
        {
            return false;
        }
        if self.root.contains(Some(element)) {
            return true;
        }
        let wrapper = self
            .root
            .closest(".dxeditor,.dx-composer-editor")
            .ok()
            .flatten();
        let owner = element
            .closest(".dxeditor,.dx-composer-editor")
            .ok()
            .flatten();
        wrapper.is_some()&&wrapper==owner&&element.closest("[data-dxeditor-overlays],.dxeditor-engine__surface,.dxeditor-gutter,.dx-composer-suggestions").ok().flatten().is_some()
    }
    fn focus_text(&self) -> Result<(), JsValue> {
        self.engine.borrow_mut().set_focused(true);
        if let Some(root) = self.root.dyn_ref::<web_sys::HtmlElement>() {
            // Focusing the whole document element would scroll it into view; the
            // caret is revealed with a minimal scroll on the next frame instead.
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            root.focus_with_options(&options)?;
        }
        Ok(())
    }
    /// The one way in which the focus leaves a menu or toolbar of the editor for what it asked
    /// for. The menu is gone by then, so the text takes the focus, and whatever opens gives it
    /// back to there: a dialog of the host, or the list of the editor with a field of its own.
    ///
    /// Only the request moves the focus. The queries that follow come from that field.
    fn hand_over_focus(&self) {
        let in_surface = || {
            let active = self.root.owner_document()?.active_element()?;
            Some(active != self.root && self.owns_focus(&active))
        };
        if in_surface() == Some(true) {
            // Without it the dialog finds the focus where it is now.
            let _ = self.focus_text();
        }
    }
    fn reconcile_focus(&self) {
        let focused = self
            .root
            .owner_document()
            .and_then(|document| document.active_element())
            .is_some_and(|element| self.owns_focus(&element));
        self.engine.borrow_mut().focused = focused;
    }
    /// Whether something is drawn by where things lie. A composer has nothing but its list of
    /// suggestions; the other profiles have their controls beside the text.
    fn needs_geometry(&self) -> bool {
        let engine = self.engine.borrow();
        engine.profile() != crate::engine::Profile::Composer || engine.suggestion().active.is_some()
    }
    /// A composer's place is measured only while its list is open. So the list is measured as it
    /// opens, and nothing is kept that a later list would be placed by.
    fn follow_list(&mut self, open: bool) {
        if self.engine.borrow().profile() != crate::engine::Profile::Composer {
            return;
        }
        if !open {
            self.last_geometry = Default::default();
        } else if self.last_geometry.suggestion_anchor.is_none() {
            self.last_geometry = geometry::measure(&self.root, &self.engine.borrow());
        }
    }
    fn schedule_geometry(host: &Host) {
        let mut h = host.borrow_mut();
        if h.destroyed || h.frame.is_some() {
            return;
        }
        let weak = Rc::downgrade(host);
        let callback = Closure::once_into_js(move || {
            let Some(host) = weak.upgrade() else { return };
            let (callback, state) = {
                let Ok(mut h) = host.try_borrow_mut() else {
                    return;
                };
                h.frame = None;
                if h.destroyed {
                    return;
                }
                h.reconcile_focus();
                if std::mem::take(&mut h.scroll_selection) && h.engine.borrow().focused {
                    scrolling::reveal_selection(&h.root, &h.engine.borrow());
                }
                if !h.needs_geometry() {
                    return;
                }
                let mut geometry = geometry::measure(&h.root, &h.engine.borrow());
                let mut state = h.engine.borrow().ui_state();
                geometry.hovered_cell = h.hovered_cell.as_ref().and_then(|(uid, cell)| {
                    state
                        .table
                        .as_ref()
                        .filter(|table| table.uid == *uid)
                        .map(|_| *cell)
                });
                h.last_geometry = geometry.clone();
                h.last_place = geometry::place(&h.root);
                state.geometry = geometry;
                (h.callback.clone(), state)
            };
            callback(vec![EngineOutput::UiState(state)]);
            Self::follow(&host);
        });
        if let Some(window) = web_sys::window() {
            h.frame = window
                .request_animation_frame(callback.unchecked_ref())
                .ok();
        }
    }
    /// What floats beside the text has its place in the window. A map moves and scales its ideas
    /// without an event of scrolling, so while one writes in an idea, each frame looks for that.
    fn follow(host: &Host) {
        let mut h = host.borrow_mut();
        let follows = h.engine.borrow().profile() == crate::engine::Profile::GraphNode
            && h.engine.borrow().focused;
        if h.destroyed || h.follow_frame.is_some() || !follows {
            return;
        }
        let weak = Rc::downgrade(host);
        let callback = Closure::once_into_js(move || {
            let Some(host) = weak.upgrade() else { return };
            let moved = {
                let Ok(mut h) = host.try_borrow_mut() else {
                    return;
                };
                h.follow_frame = None;
                !h.destroyed && geometry::place(&h.root) != h.last_place
            };
            if moved {
                Self::schedule_geometry(&host);
            } else {
                Self::follow(&host);
            }
        });
        if let Some(window) = web_sys::window() {
            h.follow_frame = window
                .request_animation_frame(callback.unchecked_ref())
                .ok();
        }
    }
    pub fn refresh(&mut self, output: &[EngineOutput]) -> Result<(), JsValue> {
        if self.destroyed {
            return Ok(());
        }
        // Where writing would continue may be gone, also when the document came from outside.
        if output
            .iter()
            .any(|output| matches!(output, EngineOutput::Render(_)))
        {
            self.leaving = None;
        }
        let editable = if self.engine.borrow().read_only() {
            "false"
        } else {
            "true"
        };
        if self.root.get_attribute("contenteditable").as_deref() != Some(editable) {
            self.root.set_attribute("contenteditable", editable)?;
        }
        let readonly = if editable == "false" { "true" } else { "false" };
        if self.root.get_attribute("aria-readonly").as_deref() != Some(readonly) {
            self.root.set_attribute("aria-readonly", readonly)?;
        }
        let patch_started = now_ms();
        for item in output {
            match item{EngineOutput::Render(plan)=>{self.renderer.render(&self.root,&self.engine.borrow(),plan,self.composing.as_ref())?;if plan.structure_changed||plan.full{if let Some(observer)=&self.intersection{if let Ok(nodes)=self.root.query_selector_all("[data-island-uid]"){for i in 0..nodes.length(){if let Some(el)=nodes.item(i).and_then(|n|n.dyn_into::<Element>().ok()){observer.observe(&el);}}}}}},
   EngineOutput::RememberSuggestion{trigger,item}=>{remember(trigger,item);},EngineOutput::Focus{target}=>match target{FocusTarget::Editor=>self.focus_text()?,FocusTarget::Island(uid)|FocusTarget::Block(uid)=>{if let Some(el)=self.root.query_selector(&format!("[data-uid='{uid}'] button,[data-uid='{uid}'] input,[data-uid='{uid}'] [tabindex='0']"))?.and_then(|e|e.dyn_into::<web_sys::HtmlElement>().ok()){el.focus()?;}},FocusTarget::AfterBlock(_)=>{}},EngineOutput::Scroll{uid,highlight}=>{if let Some(el)=self.renderer.blocks.get(uid){el.scroll_into_view();if *highlight{el.set_attribute("data-highlight","")?;let el=el.clone();let callback=Closure::once_into_js(move||{let _=el.remove_attribute("data-highlight");});if let Some(w)=web_sys::window(){let _=w.set_timeout_with_callback_and_timeout_and_arguments_0(callback.unchecked_ref(),1600);}}}},_=>{}}
        }
        if self.root.has_attribute("data-measure-timings") {
            let _ = self.root.set_attribute(
                "data-perf-patch-ms",
                &(now_ms() - patch_started).to_string(),
            );
        }
        let media_started = now_ms();
        let structural = output
            .iter()
            .any(|o| matches!(o,EngineOutput::Render(p) if p.full||p.structure_changed));
        if structural {
            islands::adopt_all(&self.root, &self.session);
            self.pending
                .extend(self.media.refresh(&self.root, &self.engine.borrow(), None));
        } else {
            let dirty: Vec<_> = output
                .iter()
                .filter_map(|o| {
                    if let EngineOutput::Render(p) = o {
                        Some(p.dirty.clone())
                    } else {
                        None
                    }
                })
                .flatten()
                .collect();
            if !dirty.is_empty() {
                self.pending.extend(self.media.refresh(
                    &self.root,
                    &self.engine.borrow(),
                    Some(&dirty),
                ));
                for uid in &dirty {
                    if let Some(block) = self.renderer.blocks.get(uid) {
                        if let Some(group) = block
                            .query_selector(":scope > [data-children]")
                            .ok()
                            .flatten()
                        {
                            if self.engine.borrow().is_collapsed(uid) {
                                let _ = group.set_attribute("hidden", "");
                            } else {
                                let _ = group.remove_attribute("hidden");
                            }
                        }
                    }
                }
            }
        }
        if self.root.has_attribute("data-measure-timings") {
            let _ = self.root.set_attribute(
                "data-perf-media-ms",
                &(now_ms() - media_started).to_string(),
            );
        }
        let selection_started = now_ms();
        self.decorate_selection(output);
        // A parent document can receive island attribute updates while a
        // nested editor owns focus. Its retained selection must not take over
        // the browser's single selection (and with it keyboard focus).
        // A selection written into the text also gives it the focus. So while
        // nobody has it, only a text that had it, or is asked to take it, may
        // write one: a page that opens with a text stays unfocused.
        let takes_focus = self.engine.borrow().focused
            || output
                .iter()
                .any(|output| matches!(output, EngineOutput::Focus { .. }));
        let owns_selection = self.root.owner_document().is_some_and(|document| {
            match document
                .active_element()
                .filter(|active| active.tag_name() != "BODY")
            {
                Some(active) => {
                    self.owns_focus(&active)
                        && !(self.root.contains(Some(&active)) && is_form_control(&active))
                }
                None => takes_focus,
            }
        });
        if self.composing.is_none()
            && owns_selection
            && output.iter().any(|o| {
                matches!(
                    o,
                    EngineOutput::ApplySelection(_) | EngineOutput::Focus { .. }
                )
            })
        {
            // For selected blocks the native selection becomes a caret, which
            // says nothing about what is selected.
            if matches!(
                self.engine.borrow().selection(),
                EditorSelection::Blocks { .. }
            ) {
                self.following = Following::No;
            }
            selection_sync::write_with(&self.root, &self.engine.borrow(), |point| {
                self.renderer.point(&self.root, point)
            });
            // Reveal after layout, coalesced with the geometry frame. Pure
            // geometry/hover updates must preserve deliberate user scrolling.
            self.scroll_selection |= output
                .iter()
                .any(|o| matches!(o, EngineOutput::Render(_) | EngineOutput::Focus { .. }));
        }
        if self.root.has_attribute("data-measure-timings") {
            let _ = self.root.set_attribute(
                "data-perf-selection-ms",
                &(now_ms() - selection_started).to_string(),
            );
        }
        let state = self.engine.borrow().ui_state();
        if let Some(preview) = &state.entity_preview {
            if !preview.loading {
                if let Ok(elements) = self
                    .root
                    .query_selector_all("[data-semantic-mention],[data-entity-id]")
                {
                    for i in 0..elements.length() {
                        if let Some(el) =
                            elements.item(i).and_then(|n| n.dyn_into::<Element>().ok())
                        {
                            if el
                                .get_attribute("data-semantic-mention")
                                .or_else(|| el.get_attribute("data-entity-id"))
                                .as_ref()
                                == Some(&preview.entity_id)
                            {
                                if preview.preview.is_none() {
                                    let _ = el.set_attribute("data-deleted", "");
                                    let _ = el.remove_attribute("href");
                                } else {
                                    let _ = el.remove_attribute("data-deleted");
                                    let _ = el.set_attribute(
                                        "href",
                                        &crate::entity_url(&preview.entity_id),
                                    );
                                    if el.has_attribute("data-semantic-mention") {
                                        if let Some(value) = &preview.preview {
                                            let label = format!("@{}", value.label);
                                            if el.text_content().as_deref() != Some(&label) {
                                                el.set_text_content(Some(&label));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(s) = state.suggestion {
            self.root.set_attribute("aria-haspopup", "listbox")?;
            self.root.set_attribute("aria-controls", &s.listbox_id)?;
            self.root.set_attribute(
                "aria-activedescendant",
                &format!("{}-{}", s.listbox_id, s.active_index),
            )?;
        } else {
            self.root.remove_attribute("aria-haspopup")?;
            self.root.remove_attribute("aria-controls")?;
            self.root.remove_attribute("aria-activedescendant")?;
        }
        if let Some(observer) = &self.observer {
            observer.take_records();
        }
        Ok(())
    }
    pub fn set_aria_label(&mut self, label: &str) {
        let _ = self.root.set_attribute("aria-label", label);
    }
    pub fn set_placeholder(&mut self, text: &str) {
        let _ = self.root.set_attribute("data-placeholder", text);
    }
    pub fn set_max_inline_paste_chars(&mut self, n: usize) {
        self.max_inline_paste_chars = n;
    }
    pub fn set_composer_event_callback(
        &mut self,
        callback: Rc<dyn Fn(crate::profiles::composer::ComposerEvent)>,
    ) {
        self.composer_callback = Some(callback);
    }
    pub fn set_island_visibility_callback(&mut self, callback: Rc<dyn Fn(String, bool)>) {
        self.visibility_callback = Some(callback);
    }
    pub fn media_url_result(&mut self, id: u64, url: Option<String>) {
        self.media.result(id, url);
        self.pending
            .extend(self.media.refresh(&self.root, &self.engine.borrow(), None));
    }
    pub fn island_ready(&mut self, uid: &str) {
        islands::adopt(&self.root, &self.session, uid);
    }
    pub fn destroy(&mut self) {
        if self.destroyed {
            return;
        }
        self.destroyed = true;
        for id in [self.frame.take(), self.follow_frame.take()]
            .into_iter()
            .flatten()
        {
            if let Some(window) = web_sys::window() {
                let _ = window.cancel_animation_frame(id);
            }
        }
        self.listeners.clear();
        if let Some(o) = self.observer.take() {
            o.disconnect();
        }
        if let Some(o) = self.intersection.take() {
            o.disconnect();
        }
        if let Some(observer) = self.resize.take() {
            observer.disconnect();
        }
        self.resize_callback.take();
        self.observer_callback.take();
        self.intersection_callback.take();
        islands::park_descendants(&self.root);
        self.root.remove();
        if let Some(ghost) = self.drag_ghost.take() {
            ghost.remove();
        }
        if let Some(indicator) = self.drag_indicator.take() {
            indicator.remove();
        }
    }
    pub(crate) fn listen(
        host: &Host,
        target: &web_sys::EventTarget,
        name: &str,
        capture: bool,
        mut callback: impl FnMut(&Host, Event) + 'static,
    ) -> Result<(), JsValue> {
        let weak = Rc::downgrade(host);
        let listener = EventListener::new(target, name, capture, move |event| {
            if let Some(host) = weak.upgrade() {
                let available = host.try_borrow_mut().is_ok();
                let engine = host.try_borrow().ok().map(|h| h.engine.clone());
                let engine_available = engine.as_ref().is_some_and(|e| e.try_borrow_mut().is_ok());
                if available && engine_available {
                    callback(&host, event);
                }
            }
        })?;
        host.borrow_mut().listeners.push(listener);
        Ok(())
    }
    fn observe(host: &Host) -> Result<(), JsValue> {
        let weak = Rc::downgrade(host);
        let callback = Closure::wrap(
            Box::new(move |records: js_sys::Array, _: MutationObserver| {
                let Some(h) = weak.upgrade() else { return };
                let mut changed = Vec::new();
                let mut foreign = false;
                let mut invalid = false;
                {
                    let Ok(host) = h.try_borrow() else { return };
                    if host.composing.is_some() || host.destroyed {
                        return;
                    }
                    for record in records
                        .iter()
                        .filter_map(|r| r.dyn_into::<web_sys::MutationRecord>().ok())
                    {
                        if let Some(target) = record.target() {
                            if target
                                .dyn_ref::<Element>()
                                .cloned()
                                .or_else(|| target.parent_element())
                                .and_then(|e| e.closest(".dxeditor-island").ok().flatten())
                                .is_some()
                            {
                                continue;
                            }
                            foreign = true;
                            if let Some((el, c)) = mapping::container(&target, &host.root) {
                                let children = el.child_nodes();
                                let simple = (0..children.length()).all(|i| {
                                    children.item(i).is_some_and(|n| {
                                        n.node_type() == web_sys::Node::TEXT_NODE
                                            || n.dyn_ref::<Element>().is_some_and(|e| {
                                                e.tag_name() == "BR"
                                                    && !e.has_attribute("data-inline-atom")
                                            })
                                    })
                                });
                                if simple {
                                    changed.push((c, mapping::read_text(&el)));
                                } else {
                                    invalid = true;
                                }
                            } else {
                                invalid = true;
                            }
                        }
                    }
                }
                if !foreign {
                    Self::schedule_geometry(&h);
                    return;
                }
                for (c, text) in changed {
                    DomHost::dispatch(
                        &h,
                        EngineInput::CompositionEnd {
                            container: c,
                            dom_text: text,
                            dom_caret: None,
                        },
                    );
                }
                if invalid {
                    Self::redraw(&h);
                }
            }) as Box<dyn FnMut(js_sys::Array, MutationObserver)>,
        );
        let observer = MutationObserver::new(callback.as_ref().unchecked_ref())?;
        let options = MutationObserverInit::new();
        options.set_child_list(true);
        options.set_subtree(true);
        options.set_character_data(true);
        observer.observe_with_options(&host.borrow().root, &options)?;
        {
            let mut h = host.borrow_mut();
            h.observer = Some(observer);
            h.observer_callback = Some(callback);
        }
        let weak = Rc::downgrade(host);
        let resized = Closure::wrap(
            Box::new(move |_: js_sys::Array, _: web_sys::ResizeObserver| {
                if let Some(host) = weak.upgrade() {
                    let available = host.try_borrow_mut().is_ok();
                    if available {
                        DomHost::schedule_geometry(&host);
                    }
                }
            }) as Box<dyn FnMut(js_sys::Array, web_sys::ResizeObserver)>,
        );
        let resize = web_sys::ResizeObserver::new(resized.as_ref().unchecked_ref())?;
        resize.observe(&host.borrow().root);
        {
            let mut h = host.borrow_mut();
            h.resize = Some(resize);
            h.resize_callback = Some(resized);
        }
        let weak = Rc::downgrade(host);
        let callback = Closure::wrap(Box::new(
            move |records: js_sys::Array, _: web_sys::IntersectionObserver| {
                let Some(h) = weak.upgrade() else { return };
                let Ok(host) = h.try_borrow() else { return };
                let Some(callback) = &host.visibility_callback else {
                    return;
                };
                for record in records
                    .iter()
                    .filter_map(|r| r.dyn_into::<web_sys::IntersectionObserverEntry>().ok())
                {
                    if let Some(uid) = record.target().get_attribute("data-island-uid") {
                        callback(uid, record.is_intersecting());
                    }
                }
            },
        )
            as Box<dyn FnMut(js_sys::Array, web_sys::IntersectionObserver)>);
        let options = web_sys::IntersectionObserverInit::new();
        options.set_root_margin("200px");
        let observer = web_sys::IntersectionObserver::new_with_options(
            callback.as_ref().unchecked_ref(),
            &options,
        )?;
        {
            let mut h = host.borrow_mut();
            if let Ok(list) = h.root.query_selector_all("[data-island-uid]") {
                for i in 0..list.length() {
                    if let Some(el) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                        observer.observe(&el);
                    }
                }
            }
            h.intersection = Some(observer);
            h.intersection_callback = Some(callback);
        }
        Ok(())
    }
}
impl Drop for DomHost {
    fn drop(&mut self) {
        self.destroy();
    }
}
pub(crate) fn target_element(event: &Event) -> Option<Element> {
    let target = event.target()?;
    target.dyn_ref::<Element>().cloned().or_else(|| {
        target
            .dyn_ref::<web_sys::Node>()
            .and_then(|node| node.parent_element())
    })
}
pub(crate) fn inside_island(event: &Event, root: &Element) -> bool {
    target_element(event)
        .and_then(|e| e.closest(".dxeditor-island").ok().flatten())
        .is_some_and(|e| root.contains(Some(&e)))
}

fn remember(trigger: &str, item: &crate::SuggestionItem) {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return;
    };
    if trigger == "/" {
        let mut ids: Vec<String> = storage
            .get_item("dxeditor-recent-blocks")
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        ids.retain(|id| id != &item.id);
        ids.insert(0, item.id.clone());
        ids.truncate(5);
        if let Ok(raw) = serde_json::to_string(&ids) {
            let _ = storage.set_item("dxeditor-recent-blocks", &raw);
        }
    } else {
        let candidate: Option<crate::EntityLinkCandidate> = item
            .data
            .get("entity")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok());
        if let Some(candidate) = candidate {
            let mut items: Vec<crate::EntityLinkCandidate> = storage
                .get_item("dxeditor-recent-mentions")
                .ok()
                .flatten()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            items.retain(|c| c.id != candidate.id);
            items.insert(0, candidate);
            items.truncate(5);
            if let Ok(raw) = serde_json::to_string(&items) {
                let _ = storage.set_item("dxeditor-recent-mentions", &raw);
            }
        }
    }
}
