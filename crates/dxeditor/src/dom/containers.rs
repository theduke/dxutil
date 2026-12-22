//! Pointer and keyboard use of columns and tabs in the browser.
use super::{DomHost, Host, hit, target_element};
use crate::engine::{Command, commands::ContainerCommand, ui_state::moved_border};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, Event, KeyboardEvent, PointerEvent};

/// A border between columns that is being dragged.
pub(crate) struct Resize {
    container: String,
    index: usize,
    start_x: f64,
    /// The width of all columns without the gaps, in client pixels.
    width: f64,
    before: Vec<f64>,
    shares: Vec<f64>,
}

pub(super) fn install(host: &Host) -> Result<(), JsValue> {
    let root = host.borrow().root.clone();
    let wrapper = root
        .closest(".dxeditor,.dx-composer-editor")?
        .unwrap_or_else(|| root.clone());
    DomHost::listen(host, root.as_ref(), "click", false, |host, event| {
        if let Some(part) = attribute_at(host, &event, "data-tab") {
            event.prevent_default();
            let active = target_element(&event)
                .is_some_and(|tab| tab.get_attribute("aria-selected").as_deref() == Some("true"));
            if !active {
                show(host, part.clone());
                // Who was writing in the tab before goes on in this one.
                // Everyone else only looks at it, and the focus stays on the
                // tab: no on-screen keyboard opens, and nothing is typed into
                // text elsewhere.
                let pointer = event
                    .dyn_ref::<web_sys::MouseEvent>()
                    .is_some_and(|event| event.detail() > 0);
                let writing = std::mem::take(&mut host.borrow_mut().writing);
                if pointer && writing && holds_selection(host, &part) {
                    super::input::focus_in_place(host);
                } else {
                    focus_tab(host, &part);
                }
            } else if !host.borrow().engine.borrow().read_only() {
                open_tab_menu(host, &part);
            }
        } else if let Some(container) = attribute_at(host, &event, "data-tab-add") {
            event.prevent_default();
            DomHost::run(
                host,
                Command::Container(ContainerCommand::AddPart {
                    container,
                    after: None,
                }),
            );
            DomHost::run(host, Command::Focus);
        }
    })?;
    DomHost::listen(
        host,
        wrapper.as_ref(),
        "pointerdown",
        false,
        |host, event| {
            // Read before the browser gives the focus to what is pressed.
            let writing = {
                let host = host.borrow();
                let active = host
                    .root
                    .owner_document()
                    .and_then(|document| document.active_element());
                active.as_ref() == Some(&host.root) && !host.engine.borrow().read_only()
            };
            host.borrow_mut().writing = writing;
            let Some(pointer) = event.dyn_ref::<PointerEvent>().filter(|e| e.button() == 0) else {
                return;
            };
            let Some(edge) = target_element(&event)
                .and_then(|target| target.closest("[data-column-edge]").ok().flatten())
            else {
                return;
            };
            let (Some(container), Some(index)) = (
                edge.get_attribute("data-column-edge"),
                edge.get_attribute("data-index")
                    .and_then(|index| index.parse::<usize>().ok()),
            ) else {
                return;
            };
            let columns = columns(host, &container);
            let before = host.borrow().engine.borrow().column_shares(&container);
            if index + 1 >= before.len() || columns.len() != before.len() {
                return;
            }
            event.prevent_default();
            let _ = edge.set_pointer_capture(pointer.pointer_id());
            host.borrow_mut().resizing = Some(Resize {
                container,
                index,
                start_x: f64::from(pointer.client_x()),
                width: columns
                    .iter()
                    .map(|column| column.get_bounding_client_rect().width())
                    .sum(),
                shares: before.clone(),
                before,
            });
        },
    )?;
    DomHost::listen(
        host,
        wrapper.as_ref(),
        "pointermove",
        false,
        |host, event| {
            let Some(pointer) = event.dyn_ref::<PointerEvent>() else {
                return;
            };
            let preview = {
                let mut current = host.borrow_mut();
                let Some(resize) = &mut current.resizing else {
                    return;
                };
                if resize.width <= 0. {
                    return;
                }
                let delta = (f64::from(pointer.client_x()) - resize.start_x) / resize.width * 100.;
                resize.shares = moved_border(&resize.before, resize.index, delta);
                (resize.container.clone(), resize.shares.clone())
            };
            preview_shares(host, &preview.0, &preview.1);
        },
    )?;
    for (name, keep) in [("pointerup", true), ("pointercancel", false)] {
        DomHost::listen(host, wrapper.as_ref(), name, false, move |host, _| {
            finish_resize(host, keep);
        })?;
    }
    Ok(())
}

fn columns(host: &Host, container: &str) -> Vec<Element> {
    host.borrow()
        .renderer
        .blocks
        .get(container)
        .map(hit::parts)
        .unwrap_or_default()
}

fn preview_shares(host: &Host, container: &str, shares: &[f64]) {
    for (column, share) in columns(host, container).iter().zip(shares) {
        let _ = column.set_attribute("style", &format!("--dx-column-share: {share}"));
    }
    DomHost::schedule_geometry(host);
}

/// Ends the drag of a border: one step for all of it, or none.
pub(super) fn finish_resize(host: &Host, keep: bool) -> bool {
    let Some(resize) = host.borrow_mut().resizing.take() else {
        return false;
    };
    preview_shares(host, &resize.container, &resize.before);
    if keep && resize.shares != resize.before {
        DomHost::run(
            host,
            Command::Container(ContainerCommand::Resize {
                container: resize.container,
                shares: resize.shares,
            }),
        );
    }
    true
}

fn attribute_at(host: &Host, event: &Event, name: &str) -> Option<String> {
    let element = target_element(event)?
        .closest(&format!("[{name}]"))
        .ok()??;
    let owned = super::mapping::owns_node(&host.borrow().root, element.as_ref());
    owned.then(|| element.get_attribute(name)).flatten()
}

pub(super) fn show(host: &Host, part: String) {
    DomHost::run(host, Command::Container(ContainerCommand::ShowPart(part)));
}

fn holds_selection(host: &Host, part: &str) -> bool {
    let host = host.borrow();
    let engine = host.engine.borrow();
    crate::engine::commands::blocks::current_uid(&engine)
        .is_some_and(|uid| engine.ancestors(&uid).any(|uid| uid == part))
}

/// Opens the menu of a tab. The menu acts on the tab around the caret.
fn open_tab_menu(host: &Host, part: &str) {
    if !holds_selection(host, part) {
        let caret = {
            let host = host.borrow();
            let engine = host.engine.borrow();
            engine
                .block(part)
                .and_then(crate::engine::model::first_caret_in)
        };
        if let Some(caret) = caret {
            DomHost::run(host, Command::SetSelection(caret));
        }
    }
    DomHost::run(host, Command::OpenMenu("tab".into()));
}

/// Keys on the tabs themselves, which are outside the text.
pub(super) fn tab_key(host: &Host, event: &Event, key: &KeyboardEvent) -> bool {
    let Some(part) = attribute_at(host, event, "data-tab") else {
        return false;
    };
    if key.ctrl_key() || key.meta_key() || key.alt_key() {
        return true;
    }
    let Some(container) = host.borrow().engine.borrow().parent(&part) else {
        return true;
    };
    let tabs = {
        let host = host.borrow();
        let engine = host.engine.borrow();
        crate::engine::model::children(engine.document(), Some(&container))
            .into_iter()
            .flatten()
            .filter_map(|part| part.id.as_ref().map(|id| id.0.clone()))
            .collect::<Vec<_>>()
    };
    let at = tabs.iter().position(|uid| *uid == part).unwrap_or(0);
    let next = match key.key().as_str() {
        "ArrowRight" => (at + 1) % tabs.len(),
        "ArrowLeft" => (at + tabs.len() - 1) % tabs.len(),
        "Home" => 0,
        "End" => tabs.len() - 1,
        "ArrowDown" | "Escape" => {
            event.prevent_default();
            let caret = {
                let host = host.borrow();
                let engine = host.engine.borrow();
                engine
                    .block(&part)
                    .and_then(crate::engine::model::first_caret_in)
            };
            if let Some(caret) = caret {
                DomHost::run(host, Command::SetSelection(caret));
            }
            DomHost::run(host, Command::Focus);
            return true;
        }
        "F2" if !host.borrow().engine.borrow().read_only() => {
            event.prevent_default();
            open_tab_menu(host, &part);
            return true;
        }
        // Enter and Space click the button.
        _ => return true,
    };
    event.prevent_default();
    show(host, tabs[next].clone());
    focus_tab(host, &tabs[next]);
    true
}

fn focus_tab(host: &Host, part: &str) {
    let tab = host
        .borrow()
        .root
        .query_selector(&format!("[data-tab='{part}']"))
        .ok()
        .flatten()
        .and_then(|tab| tab.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(tab) = tab {
        let _ = tab.focus();
    }
}
