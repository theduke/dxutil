use super::{
    DomHost, Following, Host, inside_island, is_form_control, mapping, selection_sync,
    target_element,
};
use crate::engine::{
    Command, EditorSelection, EngineInput, EngineOutput, RenderPlan, TextPoint, TextRange,
    input_types::{self, InputDisposition},
    keymap::{self, KeyChord},
};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, InputEvent, KeyboardEvent};
/// Whether the pointer crosses the gap between a mention and its preview.
fn near_preview(event: &web_sys::Event) -> bool {
    const GAP: f64 = 14.;
    let Some(pointer) = event.dyn_ref::<web_sys::MouseEvent>() else {
        return false;
    };
    let (x, y) = (f64::from(pointer.client_x()), f64::from(pointer.client_y()));
    let preview = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            let selector = ".dxeditor-engine__entity-preview";
            document.query_selector(selector).ok().flatten()
        });
    preview.is_some_and(|preview| {
        let bounds = preview.get_bounding_client_rect();
        x >= bounds.left() - GAP
            && x <= bounds.right() + GAP
            && y >= bounds.top() - GAP
            && y <= bounds.bottom() + GAP
    })
}

/// Selected blocks and cells hide the native selection, which then no longer
/// counts. While the pointer selects text and has crossed a border it does:
/// the selection becomes text again when the pointer returns.
fn follows_native_selection(host: &DomHost) -> bool {
    !host
        .root
        .class_list()
        .contains("dxeditor-engine--hide-selection")
        || host.following != Following::No
            && matches!(
                host.engine.borrow().selection(),
                EditorSelection::Blocks { .. }
            )
}
/// Focus the edge of the editor, from where the browser moves on to what comes next. The controls
/// and toolbars in between are skipped, so that one step is enough in any document.
fn focus_edge(root: &Element, backwards: bool) {
    let side = if backwards { "start" } else { "end" };
    let edge = root
        .closest(".dxeditor")
        .ok()
        .flatten()
        .and_then(|editor| {
            editor
                .query_selector(&format!(":scope > [data-dxeditor-edge='{side}']"))
                .ok()
                .flatten()
        })
        .and_then(|edge| edge.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(edge) = edge {
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = edge.focus_with_options(&options);
    }
}
/// Whether the application acts on `key` itself in some paragraphs.
fn is_host_shortcut(root: &Element, key: &KeyboardEvent) -> bool {
    root.closest("[data-dxeditor-paragraph-shortcuts]")
        .ok()
        .flatten()
        .and_then(|e| e.get_attribute("data-dxeditor-paragraph-shortcuts"))
        .is_some_and(|v| v.split_whitespace().any(|k| k == key.key().to_lowercase()))
}
/// From here on a selection of blocks stays one.
fn stop_following(host: &Host) {
    let following = std::mem::replace(&mut host.borrow_mut().following, Following::No);
    if following == Following::No {
        return;
    }
    let selection = host.borrow().engine.borrow().selection().clone();
    // The native selection still spans the text the pointer went over.
    if matches!(selection, EditorSelection::Blocks { .. }) {
        DomHost::publish(host, vec![EngineOutput::ApplySelection(selection)]);
    }
}
fn sync(host: &Host) {
    let selection = {
        let h = host.borrow();
        if !follows_native_selection(&h) {
            return;
        }
        selection_sync::read(&h.root)
    };
    if let Some(selection) = selection {
        let h = host.borrow();
        h.engine
            .borrow_mut()
            .handle(EngineInput::SelectionChanged(selection));
    }
}
fn adopt_native_selection(host: &Host) {
    let selection = {
        let h = host.borrow();
        if h.composing.is_some() || !h.drag_uids.is_empty() || !follows_native_selection(&h) {
            return;
        }
        selection_sync::read(&h.root)
    };
    if let Some(selection) = selection
        && host.borrow().engine.borrow().selection() != &selection
    {
        DomHost::dispatch(host, EngineInput::SelectionChanged(selection));
    }
}
/// What puts the caret back when the text gets the focus without a click, as from a dialog that
/// closes. The browser's selection is then still where the focus was, so that nothing that is
/// typed arrives, or at the start of the document.
fn selection_after_absence(host: &Host, event: &web_sys::Event) -> Option<EngineOutput> {
    let h = host.borrow();
    let is_lost = match selection_sync::read(&h.root) {
        None => true,
        Some(EditorSelection::Text(range)) => {
            range.is_collapsed()
                && range.head.offset == 0
                && mapping::first_container(&h.root) == Some(range.head.container)
        }
        Some(_) => false,
    };
    let on_text = target_element(event).as_ref() == Some(&h.root);
    (on_text && is_lost)
        .then(|| EngineOutput::ApplySelection(h.engine.borrow().selection().clone()))
}
fn target_range(host: &Host, event: &InputEvent) -> Option<TextRange> {
    let range = event
        .get_target_ranges()
        .get(0)
        .dyn_into::<web_sys::StaticRange>()
        .ok()?;
    let h = host.borrow();
    Some(TextRange {
        anchor: mapping::from_dom(&h.root, &range.start_container(), range.start_offset())?,
        head: mapping::from_dom(&h.root, &range.end_container(), range.end_offset())?,
    })
}
/// The block the browser composes in is left alone until it is done. The
/// engine puts the caret there first, where a selection of blocks was.
fn start_composition(host: &Host) {
    sync(host);
    DomHost::dispatch(host, EngineInput::CompositionStart);
    let container = host
        .borrow()
        .engine
        .borrow()
        .selection()
        .text_range()
        .map(|range| range.head.container.clone());
    host.borrow_mut().composing = container;
}
/// Takes over what the browser wrote. Returns false if it wrote into no text
/// that belongs to the document.
fn read_back(host: &Host) -> bool {
    let value = {
        let h = host.borrow();
        let container = h.composing.clone().or_else(|| {
            h.engine
                .borrow()
                .selection()
                .text_range()
                .map(|r| r.head.container.clone())
        });
        container.and_then(|container| {
            let point = TextPoint::new(container.clone(), 0);
            let (node, _) = mapping::to_dom(&h.root, &point)?;
            let (el, _) = mapping::container(&node, &h.root)?;
            let text = mapping::read_text(&el);
            let caret =
                selection_sync::read(&h.root).and_then(|s| s.text_range().map(|r| r.head.offset));
            Some((container, text, caret))
        })
    };
    let Some((container, dom_text, dom_caret)) = value else {
        return false;
    };
    DomHost::dispatch(
        host,
        EngineInput::CompositionEnd {
            container,
            dom_text,
            dom_caret,
        },
    );
    true
}
pub fn install(host: &Host) -> Result<(), JsValue> {
    let root = host.borrow().root.clone();
    let doc = root.owner_document().unwrap();
    let window = web_sys::window().unwrap();
    DomHost::listen(host, root.as_ref(), "beforeinput", false, |host, event| {
        if inside_island(&event, &host.borrow().root)
            || target_element(&event).as_ref().is_some_and(is_form_control)
        {
            return;
        }
        let Some(input) = event.dyn_ref::<InputEvent>() else {
            return;
        };
        if host.borrow().engine.borrow().read_only() {
            if event.cancelable() {
                event.prevent_default();
            }
            return;
        }
        if input.is_composing() || host.borrow().composing.is_some() {
            return;
        }
        sync(host);
        if super::composer::beforeinput(host, input) {
            return;
        }
        let disposition = input_types::translate(
            &input.input_type(),
            input.data().as_deref(),
            target_range(host, input),
            host.borrow().shift,
        );
        match disposition {
            InputDisposition::AllowComposition => {}
            InputDisposition::Input(input) => {
                if event.cancelable() {
                    event.prevent_default();
                    DomHost::dispatch(host, input);
                }
            }
            InputDisposition::Command(command) => {
                if event.cancelable() {
                    event.prevent_default();
                    DomHost::run(host, command);
                }
            }
            InputDisposition::HandledElsewhere | InputDisposition::Ignore => {
                if event.cancelable() {
                    event.prevent_default();
                }
            }
        }
    })?;
    DomHost::listen(host, root.as_ref(), "input", false, |host, event| {
        if inside_island(&event, &host.borrow().root)
            || target_element(&event).as_ref().is_some_and(is_form_control)
        {
            return;
        }
        let composing = event
            .dyn_ref::<InputEvent>()
            .is_some_and(|e| e.is_composing());
        if composing {
            if host.borrow().composing.is_none() {
                start_composition(host);
            }
            return;
        }
        if host.borrow().composing.is_none() && !read_back(host) {
            DomHost::redraw(host);
        }
    })?;
    DomHost::listen(
        host,
        root.as_ref(),
        "compositionstart",
        false,
        |host, event| {
            if inside_island(&event, &host.borrow().root) {
                return;
            }
            start_composition(host);
        },
    )?;
    DomHost::listen(
        host,
        root.as_ref(),
        "compositionend",
        false,
        |host, event| {
            if inside_island(&event, &host.borrow().root) {
                return;
            }
            host.borrow_mut().last_composition = dxutil::time::now_ms();
            // Drawn anew below, also when the text and the caret went elsewhere.
            let composed = host.borrow().composing.as_ref().and_then(|container| {
                let host = host.borrow();
                crate::engine::commands::blocks::owner(&host.engine.borrow(), container)
            });
            let taken_over = read_back(host);
            host.borrow_mut().composing = None;
            if !taken_over {
                let output = host.borrow().engine.borrow_mut().end_composition();
                DomHost::publish(host, output);
                DomHost::redraw(host);
                return;
            }
            let uid = host
                .borrow()
                .engine
                .borrow()
                .selection()
                .text_range()
                .and_then(|r| {
                    crate::engine::commands::blocks::owner(
                        &host.borrow().engine.borrow(),
                        &r.head.container,
                    )
                });
            let dirty: std::collections::BTreeSet<_> = composed.into_iter().chain(uid).collect();
            if !dirty.is_empty() {
                for uid in &dirty {
                    host.borrow_mut().renderer.invalidate(uid);
                }
                let selection = host.borrow().engine.borrow().selection().clone();
                DomHost::publish(
                    host,
                    vec![
                        EngineOutput::Render(RenderPlan {
                            dirty: dirty.into_iter().collect(),
                            structure_changed: false,
                            full: false,
                        }),
                        EngineOutput::ApplySelection(selection),
                    ],
                );
            }
        },
    )?;
    DomHost::listen(host, root.as_ref(), "keydown", false, |host, event| {
        let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
            return;
        };
        if super::containers::tab_key(host, &event, key) {
            return;
        }
        // Form controls inside the content (a code block's language picker)
        // handle their own keys.
        if target_element(&event).as_ref().is_some_and(is_form_control)
            && !inside_island(&event, &host.borrow().root)
        {
            return;
        }
        let root = host.borrow().root.clone();
        if inside_island(&event, &root) {
            // A dialog that an island has opened closes itself.
            let in_dialog = || {
                target_element(&event)
                    .and_then(|el| el.closest(".dxeditor-island dialog[open]").ok().flatten())
                    .is_some()
            };
            if key.key() == "Escape" && !in_dialog() {
                if let Some(uid) = target_element(&event)
                    .and_then(|el| el.closest("[data-island-uid]").ok().flatten())
                    .and_then(|el| el.get_attribute("data-island-uid"))
                {
                    event.prevent_default();
                    event.stop_propagation();
                    DomHost::run(host, Command::SelectNode(uid));
                    DomHost::run(host, Command::Focus);
                    let back = {
                        let host = host.borrow();
                        let engine = host.engine.borrow();
                        // Tab moves on through a document for reading as through any other text.
                        (!engine.read_only())
                            .then(|| crate::engine::commands::blocks::resting_caret(&engine))
                    };
                    host.borrow_mut().leaving = back;
                }
            }
            return;
        }
        host.borrow_mut().shift = key.shift_key();
        // Shift is a key of its own that comes before the Tab of Shift+Tab.
        let leaving = match key.key().as_str() {
            "Shift" => None,
            _ => host.borrow_mut().leaving.take(),
        };
        let modified = key.ctrl_key() || key.meta_key() || key.alt_key();
        if key.key() == "Tab"
            && !modified
            && let Some(back) = leaving
        {
            if is_host_shortcut(&root, key) {
                event.stop_propagation();
            }
            // A block that stays selected would be replaced by what is typed after coming back.
            DomHost::run(host, Command::SetSelection(back));
            focus_edge(&root, key.shift_key());
            return;
        }
        if host.borrow().following == Following::Handles {
            stop_following(host);
        }
        if key.is_composing() || key.key_code() == 229 || host.borrow().composing.is_some() {
            return;
        }
        let now = dxutil::time::now_ms();
        if key.key() == "Enter"
            && host.borrow().safari
            && now - host.borrow().last_composition < 500.
        {
            event.prevent_default();
            return;
        }
        sync(host);
        if host.borrow().engine.borrow().read_only() {
            // Tab moves on through the page, as in any other text.
            if matches!(key.key().as_str(), "Enter" | "Backspace" | "Delete")
                || ((key.ctrl_key() || key.meta_key())
                    && !matches!(key.key().to_lowercase().as_str(), "a" | "c"))
            {
                event.prevent_default();
            }
            return;
        }
        let bare = !key.ctrl_key() && !key.meta_key() && !key.alt_key() && !key.shift_key();
        if bare && matches!(key.key().as_str(), "Tab" | "Enter") {
            if is_host_shortcut(&root, key) {
                if keymap::host_paragraph_shortcut_eligible(&host.borrow().engine.borrow()) {
                    event.prevent_default();
                    return;
                }
                event.stop_propagation();
            }
        }
        if key.key() == "Escape"
            && (!host.borrow().drag_uids.is_empty() || host.borrow().table_drag.is_some())
        {
            event.prevent_default();
            super::clipboard::cancel_drag(host);
            return;
        }
        let chord = KeyChord {
            key: key.key(),
            ctrl: key.ctrl_key(),
            meta: key.meta_key(),
            alt: key.alt_key(),
            shift: key.shift_key(),
            composing: false,
        };
        let action = keymap::resolve(&host.borrow().engine.borrow(), &chord);
        // An Escape that closed a menu was meant for the menu.
        let leaves = key.key() == "Escape"
            && matches!(
                action,
                None | Some(keymap::KeyAction::Command(Command::SelectBlocks))
            );
        // Every further Escape selects more, but the caret was where it was before the first.
        let back = leaves.then(|| {
            leaving.unwrap_or_else(|| {
                crate::engine::commands::blocks::resting_caret(&host.borrow().engine.borrow())
            })
        });
        if action.is_some() {
            event.prevent_default();
            if host.borrow().engine.borrow().suggestion().active.is_some() {
                event.stop_propagation();
            }
            if matches!(action, Some(keymap::KeyAction::PlainPaste)) {
                host.borrow_mut().plain_paste = true;
            }
            DomHost::dispatch(host, EngineInput::Key(chord));
        }
        if back.is_some() {
            host.borrow_mut().leaving = back;
        }
    })?;
    DomHost::listen(host, root.as_ref(), "keyup", false, |host, event| {
        if let Some(key) = event.dyn_ref::<KeyboardEvent>() {
            host.borrow_mut().shift = key.shift_key();
        }
    })?;
    DomHost::listen(host, doc.as_ref(), "selectionchange", false, |host, _| {
        adopt_native_selection(host);
    })?;
    let focus_owner = root
        .closest(".dxeditor,.dx-composer-editor")?
        .unwrap_or_else(|| root.clone());
    for (name, focused) in [("focusin", true), ("focusout", false)] {
        DomHost::listen(
            host,
            focus_owner.as_ref(),
            name,
            false,
            move |host, event| {
                if inside_island(&event, &host.borrow().root) {
                    return;
                }
                if !focused {
                    // Also when it only goes to a menu or a toolbar of the editor.
                    host.borrow_mut().leaving = None;
                    let moving_inside = event
                        .dyn_ref::<web_sys::FocusEvent>()
                        .and_then(|event| event.related_target())
                        .and_then(|target| target.dyn_into::<Element>().ok())
                        .is_some_and(|target| host.borrow().owns_focus(&target));
                    if moving_inside {
                        return;
                    }
                }
                let mut output = host.borrow().engine.borrow_mut().set_focused(focused);
                if focused {
                    output.extend(selection_after_absence(host, &event));
                }
                DomHost::publish(host, output);
            },
        )?;
    }
    DomHost::listen(host, root.as_ref(), "click", false, |host, event| {
        let root = host.borrow().root.clone();
        if inside_island(&event, &root) {
            return;
        }
        let Some(target) = target_element(&event) else {
            return;
        };
        if let Some(uid) = target
            .closest("[data-todo]")
            .ok()
            .flatten()
            .and_then(|e| e.get_attribute("data-todo"))
        {
            event.prevent_default();
            if !host.borrow().engine.borrow().read_only() {
                // Ticking a to-do leaves the selection where it was rather
                // than selecting the whole block.
                let previous = host.borrow().engine.borrow().selection().clone();
                DomHost::run(
                    host,
                    Command::SetSelection(EditorSelection::Node(uid.clone())),
                );
                DomHost::run(host, Command::ToggleChecked);
                let restored = if matches!(previous, EditorSelection::Text(_)) {
                    previous
                } else {
                    restore_caret_at_end(host, uid)
                };
                DomHost::run(host, Command::SetSelection(restored));
                focus_in_place(host);
            } else {
                DomHost::publish(
                    host,
                    vec![EngineOutput::Render(RenderPlan {
                        full: true,
                        structure_changed: true,
                        dirty: vec![],
                    })],
                );
            }
            return;
        }
        if let Some(uid) = target
            .closest("[data-toggle]")
            .ok()
            .flatten()
            .and_then(|e| e.get_attribute("data-toggle"))
        {
            event.prevent_default();
            DomHost::run(host, Command::ToggleCollapsed(uid));
            // Keyboard focus stays in the text rather than on the arrow.
            focus_in_place(host);
            return;
        }
        if let Some(chip) = target.closest("[data-composer-chip]").ok().flatten() {
            event.prevent_default();
            let raw = chip.get_attribute("data-composer-chip").unwrap_or_default();
            if let Ok(attrs) = serde_json::from_str::<crate::AttributeMap>(&raw) {
                let value = crate::profiles::composer::ComposerChip {
                    kind: attrs
                        .get("kind")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .into(),
                    label: attrs
                        .get("label")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .into(),
                    payload: attrs
                        .get("payload")
                        .and_then(|v| v.as_str())
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or(serde_json::Value::Null),
                };
                let remove = target
                    .closest("[data-chip-remove]")
                    .ok()
                    .flatten()
                    .is_some();
                if remove {
                    if host.borrow().engine.borrow().read_only() {
                        return;
                    }
                    if let Some(parent) = chip.parent_node() {
                        let index = (0..parent.child_nodes().length())
                            .find(|&i| parent.child_nodes().item(i).as_ref() == Some(chip.as_ref()))
                            .unwrap_or(0);
                        if let (Some(start), Some(end)) = (
                            mapping::from_dom(&root, &parent, index),
                            mapping::from_dom(&root, &parent, index + 1),
                        ) {
                            DomHost::run(
                                host,
                                Command::ReplaceRange {
                                    range: TextRange {
                                        anchor: start,
                                        head: end,
                                    },
                                    text: String::new(),
                                },
                            );
                        }
                    }
                }
                let callback = host.borrow().composer_callback.clone();
                if let Some(callback) = callback {
                    callback(if remove {
                        crate::profiles::composer::ComposerEvent::ChipRemoved(value)
                    } else {
                        crate::profiles::composer::ComposerEvent::ChipActivated(value)
                    });
                }
            }
            return;
        }
        if let Some(link) = target.closest("a[href]").ok().flatten() {
            let href = link.get_attribute("href").unwrap_or_default();
            if let Some(id) = crate::entity_id_of_url(&href) {
                event.prevent_default();
                if !link.has_attribute("data-deleted") {
                    DomHost::publish(
                        host,
                        vec![EngineOutput::EntityOpen {
                            entity_id: id.into(),
                        }],
                    );
                }
            } else if let Some(win) = web_sys::window() {
                event.prevent_default();
                // While editing, a plain click places the caret in the link (its
                // popover offers Open); a modified click opens it directly.
                let modified = event
                    .dyn_ref::<web_sys::MouseEvent>()
                    .is_some_and(|mouse| mouse.ctrl_key() || mouse.meta_key());
                let editable = !host.borrow().engine.borrow().read_only();
                if crate::is_safe_url(&href) && (modified || !editable) {
                    let _ = win.open_with_url_and_target(&href, "_blank");
                }
            }
            return;
        }
        if target.tag_name() == "IMG" || target.class_list().contains("dx-doc-image-upload") {
            if let Some(block) = target.closest(".dx-block[data-uid]").ok().flatten() {
                if let Some(uid) = block.get_attribute("data-uid") {
                    DomHost::run(host, Command::SelectNode(uid.clone()));
                    DomHost::run(host, Command::Focus);
                    // While editing, a click selects the image for its toolbar;
                    // a double click (or any click when reading) opens it.
                    if host.borrow().engine.borrow().read_only() {
                        open_media(host, uid);
                    }
                }
            }
        }
    })?;
    DomHost::listen(host, root.as_ref(), "dblclick", false, |host, event| {
        if inside_island(&event, &host.borrow().root) {
            return;
        }
        if let Some(uid) = target_element(&event)
            .filter(|target| target.tag_name() == "IMG")
            .and_then(|target| target.closest(".dx-block[data-uid]").ok().flatten())
            .and_then(|block| block.get_attribute("data-uid"))
        {
            event.prevent_default();
            open_media(host, uid);
        }
    })?;
    DomHost::listen(host, root.as_ref(), "change", false, |host, event| {
        if inside_island(&event, &host.borrow().root) {
            return;
        }
        let Some(select) = target_element(&event)
            .and_then(|target| target.dyn_into::<web_sys::HtmlSelectElement>().ok())
        else {
            return;
        };
        let Some(uid) = select.get_attribute("data-code-language") else {
            return;
        };
        let value = select.value();
        let mut attrs = crate::AttributeMap::new();
        attrs.insert(
            "language".into(),
            if value.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::Value::String(value)
            },
        );
        DomHost::run(
            host,
            Command::UpdateNodeAttrs {
                uid,
                attrs,
                add_to_history: true,
            },
        );
    })?;
    DomHost::listen(host, root.as_ref(), "pointerdown", false, |host, event| {
        host.borrow_mut().following = Following::No;
        host.borrow_mut().leaving = None;
        if inside_island(&event, &host.borrow().root) {
            return;
        }
        host.borrow_mut().cell_drag = cell_at(&event);
        if let Some(target) = target_element(&event) {
            if let Some(content) = target
                .closest("[data-content-kind='divider'],[data-content-kind='opaque_markdown']")
                .ok()
                .flatten()
            {
                if let Some(uid) = content
                    .closest(".dx-block[data-uid]")
                    .ok()
                    .flatten()
                    .and_then(|el| el.get_attribute("data-uid"))
                {
                    event.prevent_default();
                    DomHost::run(host, Command::SelectNode(uid));
                    return;
                }
            }
        }
        if let Some(el) = target_element(&event) {
            if el
                .closest("[data-inline-container]")
                .ok()
                .flatten()
                .is_some()
            {
                let mut host = host.borrow_mut();
                host.following = Following::Pointer;
                let _ = host
                    .root
                    .class_list()
                    .remove_1("dxeditor-engine--hide-selection");
            }
        }
        if let Some(mouse) = event.dyn_ref::<web_sys::MouseEvent>() {
            if !mouse.shift_key() && !target_element(&event).as_ref().is_some_and(is_form_control) {
                if let Some(inline) = target_element(&event)
                    .and_then(|el| {
                        el.closest("[data-content-kind='code_block']")
                            .ok()
                            .flatten()
                    })
                    .and_then(|pre| pre.query_selector("[data-inline-container]").ok().flatten())
                {
                    let root = host.borrow().root.clone();
                    if let Some(container) =
                        inline
                            .get_attribute("data-inline-container")
                            .and_then(|raw| {
                                serde_json::from_str::<crate::engine::InlineContainerRef>(&raw).ok()
                            })
                    {
                        let point = super::geometry::caret_from_point(
                            &root,
                            mouse.client_x() as f64,
                            mouse.client_y() as f64,
                        )
                        .filter(|point| point.container == container)
                        .unwrap_or_else(|| {
                            crate::engine::TextPoint::new(
                                container,
                                mapping::read_text(&inline).chars().count(),
                            )
                        });
                        event.prevent_default();
                        DomHost::run(
                            host,
                            Command::SetSelection(EditorSelection::caret(
                                point.container,
                                point.offset,
                            )),
                        );
                        DomHost::run(host, Command::Focus);
                    }
                }
            }
        }
        if let Some(mouse) = event.dyn_ref::<web_sys::MouseEvent>() {
            if mouse.shift_key() {
                if let Some(uid) = target_element(&event)
                    .and_then(|e| e.closest(".dx-block[data-uid]").ok().flatten())
                    .and_then(|e| e.get_attribute("data-uid"))
                {
                    let selection = host.borrow().engine.borrow().selection().clone();
                    if let EditorSelection::Blocks { anchor, .. } = selection {
                        event.prevent_default();
                        DomHost::run(
                            host,
                            Command::SetSelection(EditorSelection::Blocks { anchor, head: uid }),
                        );
                    }
                }
            }
        }
    })?;
    DomHost::listen(host, root.as_ref(), "pointermove", false, |host, event| {
        if !host.borrow().drag_uids.is_empty() {
            return;
        }
        let inside = inside_island(&event, &host.borrow().root);
        let cell = if inside { None } else { cell_at(&event) };
        let anchor = host.borrow().cell_drag.clone();
        if event
            .dyn_ref::<web_sys::MouseEvent>()
            .is_some_and(|e| e.buttons() == 1)
        {
            if let (Some((table, anchor)), Some((target, head))) = (anchor, cell.clone()) {
                if table == target && anchor != head {
                    event.prevent_default();
                    DomHost::run(
                        host,
                        Command::SetSelection(EditorSelection::Cells {
                            table,
                            anchor,
                            head,
                        }),
                    );
                    return;
                }
            }
        }
        // Inside an island (a card, a graph) the island's own block is hovered.
        let uid = target_element(&event)
            .map(|target| {
                target
                    .closest(".dxeditor-island")
                    .ok()
                    .flatten()
                    .unwrap_or(target)
            })
            .and_then(|e| e.closest(".dx-block[data-uid]").ok().flatten())
            .and_then(|e| e.get_attribute("data-uid"))
            .and_then(|uid| hovered(host, uid, &event));
        let cell_changed = {
            let mut host = host.borrow_mut();
            let changed = host.hovered_cell != cell;
            host.hovered_cell = cell;
            changed
        };
        let output = host.borrow().engine.borrow_mut().set_hover_block(uid);
        if cell_changed || !output.is_empty() {
            DomHost::publish(host, output);
        }
    })?;
    // A click below the last block continues writing there: at the end of a
    // text block, or in a new paragraph after a non-text block (an embed).
    DomHost::listen(
        host,
        focus_owner.as_ref(),
        "pointerdown",
        false,
        |host, event| {
            let root = host.borrow().root.clone();
            let Some(mouse) = event.dyn_ref::<web_sys::MouseEvent>() else {
                return;
            };
            let target = target_element(&event);
            // The space below the blocks of a column or tab.
            let in_part = target.as_ref().is_some_and(|target| {
                root.contains(Some(target)) && space_of_container(host, target)
            });
            if mouse.button() != 0
                || host.borrow().engine.borrow().read_only()
                || host.borrow().engine.borrow().profile() != crate::engine::Profile::BlockDocument
                || !in_part && target.is_some_and(|target| {
                    target != root && root.contains(Some(&target)) || target.closest(".dxeditor__overlays,.dxeditor-engine__surface,.dxeditor-gutter,.dxeditor-table-edges").ok().flatten().is_some()
                })
            {
                return;
            }
            let y = f64::from(mouse.client_y());
            let x = f64::from(mouse.client_x());
            let last = if in_part {
                super::hit::nearest(&host.borrow(), x, y).map(|hit| hit.block)
            } else {
                root.query_selector(":scope > .dx-block-group > .dx-block:last-child")
                    .ok()
                    .flatten()
            };
            let Some(last) = last else {
                return;
            };
            let bounds = last.get_bounding_client_rect();
            if y <= bounds.bottom() || !in_part && (x < bounds.left() || x > bounds.right()) {
                return;
            }
            let Some(uid) = last.get_attribute("data-uid") else {
                return;
            };
            event.prevent_default();
            // The end of a text block, else a new paragraph after the block.
            let text_end = {
                let host = host.borrow();
                let engine = host.engine.borrow();
                let container = crate::engine::InlineContainerRef::Block(uid.clone());
                engine
                    .content(&uid)
                    .filter(|content| crate::engine::model::is_text_kind(&content.kind.0))
                    .map(|_| {
                        let length = engine
                            .inline(&container)
                            .map_or(0, |nodes| crate::engine::text::len(nodes));
                        EditorSelection::caret(container, length)
                    })
            };
            match text_end {
                Some(caret) => {
                    DomHost::run(host, Command::SetSelection(caret));
                    DomHost::run(host, Command::Focus);
                }
                None => DomHost::run(host, Command::FocusAfterBlock(uid)),
            }
        },
    )?;
    // The gutter controls sit in the editor's margin, outside the content.
    // Moving along that margin hovers the block at the pointer's height.
    DomHost::listen(
        host,
        focus_owner.as_ref(),
        "pointermove",
        false,
        |host, event| {
            let root = host.borrow().root.clone();
            if !host.borrow().drag_uids.is_empty()
                || target_element(&event).is_some_and(|target| {
                    root.contains(Some(&target))
                        || target
                            .closest(".dxeditor__overlays,.dxeditor-engine__surface")
                            .ok()
                            .flatten()
                            .is_some()
                })
            {
                return;
            }
            let Some(mouse) = event.dyn_ref::<web_sys::MouseEvent>() else {
                return;
            };
            if mouse.buttons() != 0 {
                return;
            }
            let bounds = root.get_bounding_client_rect();
            let y = f64::from(mouse.client_y());
            if y < bounds.top() || y > bounds.bottom() {
                return;
            }
            let Some(document) = root.owner_document() else {
                return;
            };
            let uid = document
                .element_from_point((bounds.left() + bounds.width() / 2.) as f32, y as f32)
                .filter(|element| root.contains(Some(element)))
                .and_then(|element| element.closest(".dx-block[data-uid]").ok().flatten())
                .and_then(|block| block.get_attribute("data-uid"))
                .and_then(|uid| hovered(host, uid, &event));
            if uid.is_some() {
                let output = host.borrow().engine.borrow_mut().set_hover_block(uid);
                DomHost::publish(host, output);
            }
        },
    )?;
    DomHost::listen(
        host,
        focus_owner.as_ref(),
        "pointerleave",
        false,
        |host, _| {
            if !host.borrow().drag_uids.is_empty() {
                return;
            }
            host.borrow_mut().hovered_cell = None;
            let output = host.borrow().engine.borrow_mut().set_hover_block(None);
            DomHost::publish(host, output);
        },
    )?;
    // A touch that turns into scrolling is cancelled.
    DomHost::listen(host, doc.as_ref(), "pointerup", false, |host, _| {
        host.borrow_mut().cell_drag = None;
        // The browser reports the last change of the selection only later.
        if host.borrow().following != Following::No {
            adopt_native_selection(host);
        }
        stop_following(host);
    })?;
    DomHost::listen(host, doc.as_ref(), "pointercancel", false, |host, _| {
        let mut host = host.borrow_mut();
        host.cell_drag = None;
        if host.following == Following::Pointer {
            host.following = Following::Handles;
        }
    })?;
    for name in ["mouseover", "focusin"] {
        DomHost::listen(host, root.as_ref(), name, false, |host, event| {
            if inside_island(&event, &host.borrow().root) {
                return;
            }
            if let Some(el) = target_element(&event).and_then(|e| {
                e.closest("[data-semantic-mention],[data-entity-id]")
                    .ok()
                    .flatten()
            }) {
                if let Some(entity_id) = el
                    .get_attribute("data-semantic-mention")
                    .or_else(|| el.get_attribute("data-entity-id"))
                {
                    DomHost::publish(host, vec![EngineOutput::QueryEntityPreview { entity_id }]);
                }
            }
        })?;
    }
    // The preview goes with the pointer, unless that goes on to the preview.
    DomHost::listen(host, doc.as_ref(), "mouseover", false, |host, event| {
        let by_pointer = host
            .borrow()
            .engine
            .borrow()
            .ui_state()
            .entity_preview
            .is_some();
        let Some(element) = target_element(&event).filter(|_| by_pointer) else {
            return;
        };
        let on_it = element
            .closest("[data-semantic-mention],[data-entity-id],.dxeditor-engine__entity-preview")
            .ok()
            .flatten()
            .is_some();
        if on_it || near_preview(&event) {
            return;
        }
        let output = host.borrow().engine.borrow_mut().clear_entity_preview();
        DomHost::publish(host, output);
    })?;
    for name in ["resize", "scroll"] {
        DomHost::listen(host, window.as_ref(), name, true, |host, _| {
            if floats(host) {
                DomHost::publish(host, vec![]);
            }
        })?;
    }
    if let Some(v) = window.visual_viewport() {
        for name in ["resize", "scroll"] {
            DomHost::listen(host, v.as_ref(), name, false, |host, _| {
                if floats(host) {
                    DomHost::publish(host, vec![]);
                }
            })?;
        }
    }
    // Pointer and keyboard navigation away from any editor dismiss its overlays
    // without stealing focus from another editor, popover, or host control.
    for name in ["pointerdown", "focusin"] {
        DomHost::listen(host, doc.as_ref(), name, false, |host, event| {
            if target_element(&event).is_some_and(|el| !host.borrow().owns_focus(&el)) {
                let output = host.borrow().engine.borrow_mut().dismiss_overlays();
                if !output.is_empty() {
                    DomHost::publish(host, output);
                }
            }
        })?;
    }
    Ok(())
}

/// Whether something may float beside the text, which has to go with it.
fn floats(host: &Host) -> bool {
    let host = host.borrow();
    let engine = host.engine.borrow();
    engine.focused || engine.entity_preview.is_some()
}

/// Whether an element is the empty space of a container or part, rather than a
/// block in it or its tabs.
fn space_of_container(host: &Host, element: &Element) -> bool {
    let block = element.closest(".dx-block[data-uid]").ok().flatten();
    (block.as_ref() == Some(element) || element.has_attribute("data-children"))
        && block
            .and_then(|block| block.get_attribute("data-uid"))
            .is_some_and(|uid| host.borrow().engine.borrow().is_structural(&uid))
}

/// The block whose controls show for the pointer over block `uid`: beside
/// columns and between their blocks, the nearest one in the same column. A
/// selected container keeps its controls.
fn hovered(host: &Host, uid: String, event: &web_sys::Event) -> Option<String> {
    let current = host.borrow();
    let engine = current.engine.borrow();
    if !engine.is_structural(&uid) && engine.part_around(&uid).is_none() {
        return Some(uid);
    }
    let selected = match engine.selection() {
        EditorSelection::Text(_) | EditorSelection::Cells { .. } => None,
        _ => crate::engine::commands::blocks::current_uid(&engine)
            .filter(|selected| engine.container(selected).is_some()),
    };
    if let Some(selected) = selected {
        if selected == uid || engine.ancestors(&uid).any(|around| around == selected) {
            return Some(selected);
        }
    }
    let mouse = event.dyn_ref::<web_sys::MouseEvent>()?;
    let (x, y) = (f64::from(mouse.client_x()), f64::from(mouse.client_y()));
    if !engine.is_structural(&uid) && super::hit::in_part(&current, &uid, x, y) {
        return Some(uid);
    }
    Some(super::hit::nearest(&current, x, y).map_or(uid, |hit| hit.uid))
}

fn cell_at(event: &web_sys::Event) -> Option<(String, (usize, usize))> {
    let cell = target_element(event)?.closest("td,th").ok()??;
    let row = cell.parent_element()?;
    let table = row.closest("table").ok()??;
    let uid = table
        .closest(".dx-block[data-uid]")
        .ok()??
        .get_attribute("data-uid")?;
    let r = row.get_attribute("data-table-row-index")?.parse().ok()?;
    let c = cell
        .get_attribute("data-table-column-index")?
        .parse()
        .ok()?;
    Some((uid, (r, c)))
}

/// Returns focus to the text after a click on a control inside it (a to-do's
/// box, a toggle's arrow) without scrolling to the caret, which may lie
/// outside the viewport.
pub(super) fn focus_in_place(host: &Host) {
    DomHost::run(host, Command::Focus);
    host.borrow_mut().scroll_selection = false;
}

/// A caret at the end of block `uid`'s text.
fn restore_caret_at_end(host: &Host, uid: String) -> EditorSelection {
    let container = crate::engine::InlineContainerRef::Block(uid);
    let length = host
        .borrow()
        .engine
        .borrow()
        .inline(&container)
        .map_or(0, |nodes| crate::engine::text::len(nodes));
    EditorSelection::caret(container, length)
}

/// Asks the host to show block `uid`'s media.
fn open_media(host: &Host, uid: String) {
    let media = crate::engine::model::content(host.borrow().engine.borrow().document(), &uid)
        .and_then(|n| n.attrs.get("media"))
        .and_then(|v| v.as_object())
        .cloned();
    DomHost::publish(
        host,
        vec![EngineOutput::Request(crate::EngineEvent::MediaOpen {
            uid,
            media,
        })],
    );
}
