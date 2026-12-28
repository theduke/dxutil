use super::position::{self, Side, Size};
use crate::engine::{
    Command, EditorSelection, EditorUiState, InlineContainerRef,
    commands::{Axis, TableCommand},
    ui_state::Rect,
};
use crate::styles::{self, Style};
use crate::{AttributeMap, ComponentMark, DismissLayer, EditorCatalog, EngineEvent};
use dioxus::prelude::*;
use std::{
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};
use wasm_bindgen::JsCast;
#[path = "block_controls.rs"]
mod block_controls;
#[path = "bubble.rs"]
mod bubble;
#[path = "container_menu.rs"]
mod container_menu;
#[path = "controls.rs"]
mod controls;
#[path = "entity_preview.rs"]
mod entity_preview;
#[path = "icons.rs"]
mod icons;
#[path = "image_menu.rs"]
mod image_menu;
#[path = "slash.rs"]
mod slash;
#[path = "table_menu.rs"]
mod table_menu;
#[path = "touch.rs"]
mod touch;

#[derive(Clone)]
pub struct EngineHandle(Rc<dyn Fn(Command)>);
impl EngineHandle {
    pub fn new(run: Rc<dyn Fn(Command)>) -> Self {
        Self(run)
    }
    pub fn run(&self, command: Command) {
        (self.0)(command);
    }
    pub fn close(&self) {
        self.run(Command::CloseMenu);
    }
    pub fn picker(&self, mode: &str) {
        self.run(Command::Request(EngineEvent::EntityPickerRequest {
            request_id: request_id(),
            mode: mode.into(),
        }));
    }
    pub fn create(&self, ui: &EditorUiState, trigger: &str, query: String) {
        self.run(Command::Request(EngineEvent::EntityCreateRequest {
            request_id: request_id(),
            query,
            trigger: trigger.into(),
            uids: ui.selection.uid.iter().cloned().collect(),
            checked: ui
                .selection
                .attrs
                .get("checked")
                .and_then(serde_json::Value::as_bool),
        }));
    }
}
impl PartialEq for EngineHandle {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
static REQUEST: AtomicU64 = AtomicU64::new(1 << 48);
fn request_id() -> u64 {
    REQUEST.fetch_add(1, Ordering::Relaxed)
}
fn attr(value: serde_json::Value) -> AttributeMap {
    value.as_object().cloned().unwrap_or_default()
}
fn style(ui: &EditorUiState, anchor: Option<Rect>, size: Size, side: Side) -> String {
    place_surface(ui, anchor, size, side).0
}
/// Places a floating surface of `size` next to `anchor` (the caret or block
/// when absent), returning its inline style and its placement in the
/// editor's local coordinates.
fn place_surface(
    ui: &EditorUiState,
    anchor: Option<Rect>,
    size: Size,
    side: Side,
) -> (String, position::Placement) {
    let anchor = anchor
        .or(ui.geometry.caret)
        .or(ui.geometry.block)
        .unwrap_or_default();
    let viewport = ui.geometry.viewport;
    let viewport = if viewport.width > 0.0 {
        viewport
    } else {
        Rect {
            x: 0.,
            y: 0.,
            width: 800.,
            height: 600.,
        }
    };
    let sx = if ui.geometry.scale_x > 0.0 {
        ui.geometry.scale_x
    } else {
        1.
    };
    let sy = if ui.geometry.scale_y > 0.0 {
        ui.geometry.scale_y
    } else {
        1.
    };
    let placed = position::place(
        position::Rect {
            x: anchor.x,
            y: anchor.y,
            width: anchor.width,
            height: anchor.height,
        },
        Size {
            width: size.width / sx,
            height: size.height / sy,
        },
        position::Rect {
            x: viewport.x,
            y: viewport.y,
            width: viewport.width,
            height: viewport.height,
        },
        side,
        8. / sy,
    );
    // Above its anchor a surface is placed by its bottom edge, so it touches
    // the anchor whatever its rendered height (the size is only an estimate).
    let (top, lift) = if placed.side == Side::Top {
        (anchor.y - 8. / sy, " translateY(-100%)")
    } else {
        (placed.y, "")
    };
    // The room on the chosen side; surfaces with a preferred height of their
    // own cap themselves to it with `--dx-room`.
    let room = (placed.max_height * sy).max(80.);
    let style = format!(
        "position:absolute;left:{}px;top:{}px;max-height:{room}px;--dx-room:{room}px;z-index:10;pointer-events:auto;transform:scale({},{}){lift};transform-origin:top left",
        placed.x,
        top,
        1. / sx,
        1. / sy
    );
    (format!("{style};{}", docked(ui)), placed)
}
/// Where a sheet or a bar at the foot of the screen goes, for `chrome.css`. Only small screens and
/// fingers get one.
fn docked(ui: &EditorUiState) -> String {
    let screen = ui.geometry.screen;
    let half = (screen.height / 2.).max(200.).min(screen.height - 72.);
    format!(
        "--dx-touch-left:{}px;--dx-touch-width:{}px;--dx-touch-bottom:{}px;--dx-sheet-height:{half}px",
        screen.x,
        screen.width,
        screen.y + screen.height
    )
}
/// Whether menus may be docked to the window. An idea of a map lies in a world of its own scale,
/// where nothing can.
fn docks(ui: &EditorUiState) -> bool {
    !matches!(
        ui.profile,
        crate::engine::Profile::GraphNode | crate::engine::Profile::Composer
    )
}
/// Scrolls what a menu at the foot of the screen is about, so that it stays in view above it.
fn keep_in_view(event: &MountedEvent, uid: Option<&str>) {
    use dioxus::web::WebEventExt;
    let Some(menu) = event.data().try_as_web_event() else {
        return;
    };
    let Some(window) = web_sys::window() else {
        return;
    };
    let sheet = menu.get_bounding_client_rect();
    let fixed = window
        .get_computed_style(&menu)
        .ok()
        .flatten()
        .and_then(|style| style.get_property_value("position").ok())
        .is_some_and(|position| position == "fixed");
    if !fixed {
        return;
    }
    let editor = menu.closest(".dxeditor").ok().flatten();
    let block = uid.and_then(|uid| {
        editor
            .as_ref()?
            .query_selector(&format!("[data-uid='{uid}']"))
            .ok()?
    });
    let line = block.or_else(|| {
        let node = window.get_selection().ok()??.focus_node()?;
        node.dyn_ref::<web_sys::Element>()
            .cloned()
            .or_else(|| node.parent_element())?
            .closest(".dx-block,[data-inline-container]")
            .ok()?
    });
    let Some(line) = line else {
        return;
    };
    let rect = line.get_bounding_client_rect();
    // Of a long block its first lines are enough.
    let mut hidden = rect.bottom().min(rect.top() + 120.) + 12. - sheet.top();
    let mut ancestor = line.parent_element();
    while let Some(element) = ancestor {
        if hidden <= 0. {
            return;
        }
        let before = element.scroll_top();
        if element.scroll_height() > element.client_height() {
            element.set_scroll_top(before + hidden.ceil() as i32);
            hidden -= f64::from(element.scroll_top() - before);
        }
        ancestor = element.parent_element();
    }
}
fn suggestion_style(ui: &EditorUiState) -> String {
    if docks(ui) {
        return style(
            ui,
            ui.geometry.suggestion_anchor.or(ui.geometry.caret),
            Size {
                width: 304.,
                height: 360.,
            },
            Side::Bottom,
        );
    }
    let sx = if ui.geometry.scale_x > 0.0 {
        ui.geometry.scale_x
    } else {
        1.
    };
    let sy = if ui.geometry.scale_y > 0.0 {
        ui.geometry.scale_y
    } else {
        1.
    };
    let viewport = ui.geometry.viewport;
    if viewport.width * sx > 0.0 && viewport.width * sx <= 640. {
        let height = (viewport.height * sy * 0.55).min(420.);
        format!(
            "position:absolute!important;left:{}px!important;top:{}px!important;bottom:auto!important;width:{}px!important;max-height:{}px!important;box-sizing:border-box!important;min-width:0!important;max-width:none!important;z-index:10;pointer-events:auto;transform:scale({},{});transform-origin:top left",
            viewport.x,
            viewport.y + viewport.height - height / sy,
            viewport.width * sx,
            height,
            1. / sx,
            1. / sy
        )
    } else {
        style(
            ui,
            ui.geometry.suggestion_anchor.or(ui.geometry.caret),
            Size {
                width: 320.,
                height: 360.,
            },
            Side::Bottom,
        )
    }
}
/// Closes the open group of a menu that `target` is in, and goes back to its title.
fn leave_group(target: &web_sys::Element) -> bool {
    let Ok(Some(group)) = target.closest("details[open]") else {
        return false;
    };
    let Ok(Some(summary)) = group.query_selector(":scope > summary") else {
        return false;
    };
    let _ = group.remove_attribute("open");
    if let Ok(summary) = summary.dyn_into::<web_sys::HtmlElement>() {
        let _ = summary.focus();
    }
    true
}
/// One step out of a menu: out of the open group that `target` is in, else out of the menu.
fn leave_menu(target: Option<&web_sys::Element>, handle: &EngineHandle) {
    if !target.is_some_and(leave_group) {
        handle.close();
    }
}
fn focused() -> Option<web_sys::Element> {
    web_sys::window()?.document()?.active_element()
}
/// Gives a surface its place in the host's order of Escape while it is open. The surfaces inside
/// of it come after it, so they get the key first.
fn use_dismiss(open: impl Into<ReadSignal<bool>>, dismiss: impl FnMut() + 'static) {
    let layer = use_hook(try_consume_context::<DismissLayer>);
    let mut dismiss = dismiss;
    let dismiss = use_callback(move |()| dismiss());
    if let Some(DismissLayer(use_layer)) = layer {
        use_layer(open.into(), dismiss);
    }
}
fn menu_keys(event: KeyboardEvent, handle: EngineHandle) {
    let key = event.key().to_string();
    use dioxus::web::WebEventExt;
    if key == "Escape" {
        event.prevent_default();
        event.stop_propagation();
        let target = event
            .data()
            .try_as_web_event()
            .and_then(|web| web.target()?.dyn_into::<web_sys::Element>().ok());
        leave_menu(target.as_ref(), &handle);
        return;
    }
    if !matches!(
        key.as_str(),
        "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight" | "Home" | "End"
    ) {
        return;
    }
    let Some(web) = event.data().try_as_web_event() else {
        return;
    };
    let Some(target) = web
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    if target
        .matches("input,textarea,[contenteditable=true]")
        .unwrap_or(false)
    {
        return;
    }
    let Ok(Some(menu)) = target.closest("[role=menu],[role=toolbar]") else {
        return;
    };
    // Inside a group's rows the arrow keys stay within the group; ArrowLeft
    // returns to its title.
    let submenu = target.closest(".dxeditor-menu__submenu").ok().flatten();
    let nested = submenu.is_some();
    let scope = submenu.unwrap_or(menu);
    let Ok(buttons) = scope.query_selector_all("button:not([disabled]),input,summary") else {
        return;
    };
    let mut choices = Vec::new();
    for i in 0..buttons.length() {
        if let Some(element) = buttons
            .item(i)
            .and_then(|n| n.dyn_into::<web_sys::HtmlElement>().ok())
        {
            // Rows of a flyout are reached through its title, not by walking
            // the menu they sit beside.
            if navigable(&element) && (nested || !controls::in_flyout(&element)) {
                choices.push(element);
            }
        }
    }
    if choices.is_empty() {
        return;
    }
    if target.tag_name() == "SUMMARY"
        && let Some(group) = target.parent_element()
        && group.tag_name() == "DETAILS"
        && matches!(key.as_str(), "ArrowLeft" | "ArrowRight")
    {
        let open = key == "ArrowRight";
        if open {
            let _ = group.set_attribute("open", "");
            controls::fit_submenu(&group);
            if let Ok(Some(item)) = group.query_selector("button:not([disabled])")
                && let Ok(item) = item.dyn_into::<web_sys::HtmlElement>()
            {
                let _ = item.focus();
            }
        } else {
            let _ = group.remove_attribute("open");
        }
        event.prevent_default();
        event.stop_propagation();
        return;
    }
    if key == "ArrowLeft" && leave_group(&target) {
        event.prevent_default();
        event.stop_propagation();
        return;
    }
    let current = choices
        .iter()
        .position(|e| e.is_same_node(Some(&target)))
        .unwrap_or(0);
    let next = match key.as_str() {
        "Home" => 0,
        "End" => choices.len() - 1,
        "ArrowUp" | "ArrowLeft" => (current + choices.len() - 1) % choices.len(),
        _ => (current + 1) % choices.len(),
    };
    for (index, element) in choices.iter().enumerate() {
        element.set_tab_index(if index == next { 0 } else { -1 });
    }
    let _ = choices[next].focus();
    if !nested {
        controls::close_flyouts(&scope, &choices[next]);
    }
    event.prevent_default();
    event.stop_propagation();
}
/// Whether a menu control is shown: laid out, and not inside a collapsed
/// group (other than that group's own summary).
fn navigable(element: &web_sys::HtmlElement) -> bool {
    if element.get_client_rects().length() == 0 {
        return false;
    }
    match element.closest("details:not([open])").ok().flatten() {
        Some(closed) => {
            element.tag_name() == "SUMMARY"
                && element
                    .parent_element()
                    .is_some_and(|parent| parent == closed)
        }
        None => true,
    }
}
fn roving(element: &web_sys::Element) {
    if let Ok(items) = element.query_selector_all("button:not([disabled]),input,summary") {
        let active = element
            .owner_document()
            .and_then(|document| document.active_element());
        let choices: Vec<_> = (0..items.length())
            .filter_map(|index| {
                items
                    .item(index)
                    .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
            })
            .filter(|item| navigable(item))
            .collect();
        let selected = choices
            .iter()
            .position(|item| {
                active
                    .as_ref()
                    .is_some_and(|active| item.is_same_node(Some(active)))
            })
            .unwrap_or(0);
        for (index, item) in choices.iter().enumerate() {
            item.set_tab_index(if index == selected { 0 } else { -1 });
        }
    }
}
fn init_roving(event: MountedEvent) {
    use dioxus::web::WebEventExt;
    if let Some(element) = event.data().try_as_web_event() {
        roving(&element);
    }
}
fn roving_focus(event: FocusEvent) {
    use dioxus::web::WebEventExt;
    if let Some(element) = event
        .data()
        .try_as_web_event()
        .and_then(|event| event.target())
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|target| target.closest("[role=toolbar],[role=menu]").ok().flatten())
    {
        roving(&element);
    }
}
fn focus_input(event: MountedEvent) {
    use dioxus::web::WebEventExt;
    if let Some(element) = event.data().try_as_web_event() {
        if let Some(input) = element.dyn_ref::<web_sys::HtmlElement>() {
            let _ = input.focus();
        }
    }
}
fn focus_first(event: MountedEvent) {
    use dioxus::web::WebEventExt;
    if let Some(element) = event.data().try_as_web_event() {
        roving(&element);
        if let Ok(Some(button)) = element.query_selector("[tabindex='0']") {
            if let Some(button) = button.dyn_ref::<web_sys::HtmlElement>() {
                let _ = button.focus();
            }
        }
    }
}
#[component]
fn ActionButton(
    label: String,
    handle: EngineHandle,
    command: Command,
    #[props(default)] pressed: bool,
    #[props(default)] shortcut: String,
    #[props(default)] destructive: bool,
) -> Element {
    let mac = web_sys::window()
        .and_then(|window| window.navigator().platform().ok())
        .is_some_and(|platform| {
            platform.contains("Mac") || platform.contains("iPhone") || platform.contains("iPad")
        });
    let shortcut = if mac {
        shortcut.replace("Control+", "Meta+")
    } else {
        shortcut
    };
    let shortcut_display = if mac {
        shortcut
            .replace("Meta+", "⌘")
            .replace("Shift+", "⇧")
            .replace("Alt+", "⌥")
    } else {
        shortcut.replace("Control+", "Ctrl+")
    };
    let title = if shortcut.is_empty() {
        label.clone()
    } else {
        format!("{label} ({shortcut_display})")
    };
    rsx! {button{r#type:"button",class:if destructive{"dxeditor-engine__button dxeditor-table-destructive"}else{"dxeditor-engine__button"},title:"{title}",aria_label:"{label}",aria_pressed:pressed.to_string(),aria_keyshortcuts:"{shortcut}",onmousedown:move|e|e.prevent_default(),onclick:move |_|handle.run(command.clone()),"{label}"}}
}
#[component]
pub fn EditorSurfaces(
    state: ReadSignal<EditorUiState>,
    handle: EngineHandle,
    catalog: EditorCatalog,
) -> Element {
    let open = use_memo(move || {
        let ui = state.read();
        ui.open_menu.is_some() || ui.suggestion.is_some()
    });
    use_dismiss(open, {
        let handle = handle.clone();
        move || {
            // The commands write the state, so nothing may still read it.
            let in_menu = state.peek().open_menu.is_some();
            if in_menu {
                leave_menu(focused().as_ref(), &handle);
            } else {
                handle.run(Command::DismissSuggestion);
                handle.run(Command::Focus);
            }
        }
    });
    let ui = state();
    if ui.composing {
        return rsx! {};
    }
    if ui.read_only {
        return rsx! {
            Style { css: styles::SURFACES }
            entity_preview::EntityPreview { ui, handle }
        };
    }
    let text_selected = ui.focused
        && !ui.selection.collapsed
        && matches!(ui.selection.selection, EditorSelection::Text(_));
    let manual_suggestion = ui
        .suggestion
        .as_ref()
        .is_some_and(|suggestion| suggestion.manual);
    // At most one contextual surface is shown; the table's edge controls stay
    // while text inside one of its cells is formatted.
    let menu = ui.open_menu.clone();
    let contextual = menu.is_none() && !manual_suggestion && ui.image.is_none();
    let touch = docks(&ui) && ui.profile.has_blocks() && ui.focused && touch::is_touch();
    let block_controls = !touch
        && menu.is_none()
        && ui
            .table
            .as_ref()
            .is_none_or(|table| ui.hover_block.as_ref().is_some_and(|uid| uid != &table.uid))
        && ui.image.is_none()
        && ui.suggestion.is_none()
        && !text_selected
        && ui.selection.kind.as_deref() != Some("chip");
    rsx! {
        Style { css: styles::SURFACES }
        for (index, rect) in ui.geometry.link_selection.iter().enumerate() {
            div {
                key: "{index}",
                aria_hidden: "true",
                class: "dxeditor-link-selection",
                style: "left:{rect.x}px;top:{rect.y}px;width:{rect.width}px;height:{rect.height}px",
            }
        }
        if let Some(menu) = &menu {
            match menu.as_str() {
                "image-url" => rsx! { image_menu::ImageUrlPopover { ui: ui.clone(), handle: handle.clone() } },
                "bookmark" => rsx! { bubble::BookmarkPopover { ui: ui.clone(), handle: handle.clone() } },
                "link" => rsx! { bubble::LinkPopover { ui: ui.clone(), handle: handle.clone() } },
                "block" => rsx! { block_controls::BlockMenu { ui: ui.clone(), handle: handle.clone(), catalog: catalog.clone() } },
                "turn-into" => rsx! { touch::TurnIntoSheet { ui: ui.clone(), handle: handle.clone(), catalog: catalog.clone() } },
                "colour" => rsx! { touch::ColourSheet { ui: ui.clone(), handle: handle.clone() } },
                "table" | "table-row" | "table-column" => rsx! {
                    table_menu::TableEdges { ui: ui.clone(), handle: handle.clone() }
                    table_menu::TableMenu { ui: ui.clone(), handle: handle.clone() }
                },
                "tab" => rsx! { container_menu::TabMenu { ui: ui.clone(), handle: handle.clone() } },
                "image" => rsx! { image_menu::ImageMenu { ui: ui.clone(), handle: handle.clone() } },
                _ => rsx! {},
            }
        } else if manual_suggestion {
            slash::Suggestions { ui: ui.clone(), handle: handle.clone() }
        } else if ui.focused && ui.image.is_some() {
            image_menu::ImageMenu { ui: ui.clone(), handle: handle.clone() }
        }
        if contextual && ui.focused && ui.table.is_some() {
            table_menu::TableEdges { ui: ui.clone(), handle: handle.clone() }
        }
        if touch && menu.is_none() {
            touch::TouchBar { ui: ui.clone(), handle: handle.clone(), catalog: catalog.clone() }
        }
        if contextual && text_selected && !touch {
            bubble::Bubble { ui: ui.clone(), handle: handle.clone(), catalog: catalog.clone() }
        } else if contextual && ui.suggestion.is_some() {
            slash::Suggestions { ui: ui.clone(), handle: handle.clone() }
        } else if contextual && ui.focused && ui.selection.collapsed && ui.selection.link.is_some() {
            bubble::LinkPreview { ui: ui.clone(), handle: handle.clone() }
        }
        if ui.entity_preview.is_some() {
            entity_preview::EntityPreview { ui: ui.clone(), handle: handle.clone() }
        }
        container_menu::ColumnBorders { borders: ui.geometry.column_borders.clone(), handle: handle.clone() }
        if block_controls {
            block_controls::BlockControls { ui, handle, catalog }
        }
    }
}
