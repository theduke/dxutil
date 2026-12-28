//! The bar at the foot of the screen, on top of the keyboard, while the pointer is a finger. It
//! takes the place of the handles in the gutter, of the bar over marked text and of the keys that
//! a keyboard on the screen does not have.
use super::controls::{MenuRow, SwatchRow, turn_into_options};
use super::*;

/// How much of the window the keyboard covers at least while it is open.
const KEYBOARD: f64 = 120.;

pub(super) fn is_touch() -> bool {
    web_sys::window()
        .and_then(|window| window.match_media("(pointer: coarse)").ok().flatten())
        .is_some_and(|query| query.matches())
}

#[component]
fn BarButton(
    label: String,
    icon: String,
    onclick: EventHandler<()>,
    #[props(default)] pressed: Option<bool>,
    #[props(default)] disabled: bool,
    /// Stays at the end while the others scroll.
    #[props(default)]
    fixed: bool,
    #[props(default)] danger: bool,
    /// Shows its name below the icon.
    #[props(default)]
    named: bool,
) -> Element {
    rsx! {
        button {
            r#type: "button",
            tabindex: "-1",
            aria_label: "{label}",
            aria_pressed: pressed.map(|pressed| pressed.to_string()),
            disabled,
            "data-fixed": fixed.then_some(""),
            "data-danger": danger.then_some(""),
            // The text keeps the focus, and with it the keyboard.
            onpointerdown: move |event| event.stop_propagation(),
            onmousedown: move |event| event.prevent_default(),
            onclick: move |_| onclick.call(()),
            icons::Icon { name: icon }
            if named {
                span { "{label}" }
            }
        }
    }
}

#[component]
pub(super) fn TouchBar(ui: EditorUiState, handle: EngineHandle, catalog: EditorCatalog) -> Element {
    let mut formats = use_signal(|| false);
    let blocks = !matches!(
        ui.selection.selection,
        EditorSelection::Text(_) | EditorSelection::Cells { .. }
    );
    let marked = !ui.selection.collapsed && ui.selection.selection.text_range().is_some();
    let inner = web_sys::window()
        .and_then(|window| window.inner_height().ok()?.as_f64())
        .unwrap_or_default();
    let resting = inner - ui.geometry.screen.y - ui.geometry.screen.height < KEYBOARD;
    let name = if blocks { "Selected block" } else { "Editing" };
    let dock = edges(ui.geometry.screen);
    let (_, sy) = ui.geometry.scale();
    let held = blocks
        .then(|| ui.selection.uid.clone().zip(ui.geometry.block))
        .flatten()
        .map(|(uid, block)| {
            let middle = block.y + (block.height / 2.).min(24. / sy);
            (
                uid,
                format!("left:{}px;top:{middle}px", block.x + block.width),
            )
        });
    rsx! {
        if let Some((uid , place)) = held {
            div {
                class: "dxeditor-touch-grip",
                style: place,
                "aria-hidden": "true",
                "data-dxeditor-touch-drag": uid,
                onmousedown: move |event| event.prevent_default(),
                icons::Icon { name: "grip" }
            }
        }
        div {
            class: "dxeditor-touch-bar",
            role: "toolbar",
            aria_label: name,
            style: dock,
            popover: "manual",
            onmounted: raised,
            "data-resting": resting.then_some(""),
            if blocks {
                BlockButtons { ui, handle }
            } else if marked || formats() {
                FormatButtons { ui, handle, catalog, marked, on_back: move |()| formats.set(false) }
            } else {
                TextButtons { ui, handle, on_formats: move |()| formats.set(true) }
            }
        }
    }
}

/// While one writes.
#[component]
fn TextButtons(ui: EditorUiState, handle: EngineHandle, on_formats: EventHandler<()>) -> Element {
    let kind = ui.selection.kind.clone();
    let uid = ui.selection.uid.clone();
    let run = |command: Command| {
        let handle = handle.clone();
        move |()| handle.run(command.clone())
    };
    // A second tap turns the block back into text.
    let turn = |to: &str| {
        let on = kind.as_deref() == Some(to);
        let mut attrs = AttributeMap::new();
        if to == "todo" && !on {
            attrs.insert("checked".into(), false.into());
        }
        let command = Command::TurnInto {
            kind: if on { "paragraph" } else { to }.into(),
            attrs,
        };
        (on, run(command))
    };
    let (todo, to_todo) = turn("todo");
    let (list, to_list) = turn("bulleted_list_item");
    let actions = handle.clone();
    let action_uid = uid.clone();
    rsx! {
        div { class: "dxeditor-touch-bar__scroll",
            BarButton { label: "Insert block", icon: "plus", onclick: run(Command::OpenMenu("insert".into())) }
            BarButton { label: "Format text", icon: "format", onclick: on_formats }
            BarButton { label: "To-do", icon: "todo", pressed: todo, onclick: to_todo }
            BarButton { label: "List", icon: "bulleted_list_item", pressed: list, onclick: to_list }
            BarButton { label: "Move out", icon: "outdent", onclick: run(Command::Outdent) }
            BarButton { label: "Indent", icon: "indent", onclick: run(Command::Indent) }
            if ui.profile != crate::engine::Profile::MarkdownNotes {
                BarButton { label: "Mention", icon: "mention", onclick: run(Command::InsertText("@".into())) }
            }
            BarButton { label: "Undo", icon: "undo", disabled: !ui.can_undo, onclick: run(Command::Undo) }
            BarButton { label: "Redo", icon: "redo", disabled: !ui.can_redo, onclick: run(Command::Redo) }
            if let Some(uid) = uid {
                BarButton { label: "Select block", icon: "select_block", onclick: run(Command::SelectNode(uid)) }
            }
            BarButton {
                label: "Block actions",
                icon: "more",
                onclick: move |()| {
                    actions.run(Command::OpenMenu("block".into()));
                    if let Some(uid) = &action_uid {
                        actions.run(Command::SelectNode(uid.clone()));
                    }
                },
            }
        }
        BarButton { label: "Hide keyboard", icon: "keyboard_hide", fixed: true, onclick: move |()| hide_keyboard() }
    }
}

#[component]
fn FormatButtons(
    ui: EditorUiState,
    handle: EngineHandle,
    catalog: EditorCatalog,
    marked: bool,
    on_back: EventHandler<()>,
) -> Element {
    let specs = catalog.component_specs();
    let has = |kind: &str| specs.spec_by_id(kind).is_some() && ui.profile.allows_mark(kind);
    let run = |command: Command| {
        let handle = handle.clone();
        move |()| handle.run(command.clone())
    };
    let marks = [
        ("bold", "Bold"),
        ("italic", "Italic"),
        ("underline", "Underline"),
        ("strike", "Strikethrough"),
        ("code", "Inline code"),
    ];
    rsx! {
        if !marked {
            BarButton { label: "Back", icon: "back", onclick: on_back }
        }
        div { class: "dxeditor-touch-bar__scroll",
            BarButton { label: "Turn into", icon: "turn_into", onclick: run(Command::OpenMenu("turn-into".into())) }
            for (kind , label) in marks.into_iter().filter(|(kind, _)| has(kind)) {
                BarButton {
                    label,
                    icon: kind,
                    pressed: ui.selection.active_marks.iter().any(|mark| mark.kind.0 == kind),
                    onclick: run(Command::ToggleMark(ComponentMark::new(kind))),
                }
            }
            if has("text_color") {
                BarButton { label: "Colour", icon: "colour", onclick: run(Command::OpenMenu("colour".into())) }
            }
            if has("link") && marked {
                BarButton {
                    label: "Link",
                    icon: "link",
                    pressed: ui.selection.link.is_some(),
                    onclick: run(Command::OpenMenu("link".into())),
                }
            }
            if has("entity_link") && marked {
                BarButton {
                    label: "Link to item",
                    icon: "entity_embed",
                    onclick: {
                        let handle = handle.clone();
                        move |()| handle.picker("link")
                    },
                }
            }
            if ui.creates_entities && specs.spec_by_id("entity_embed").is_some() && marked {
                BarButton {
                    label: "Create from selection",
                    icon: "create_entity",
                    onclick: {
                        let handle = handle.clone();
                        let ui = ui.clone();
                        move |()| handle.create(&ui, "selection", String::new())
                    },
                }
            }
        }
        BarButton { label: "Hide keyboard", icon: "keyboard_hide", fixed: true, onclick: move |()| hide_keyboard() }
    }
}

/// For a block that is selected as a whole: what dragging does with a mouse.
#[component]
fn BlockButtons(ui: EditorUiState, handle: EngineHandle) -> Element {
    let run = |command: Command| {
        let handle = handle.clone();
        move |()| handle.run(command.clone())
    };
    let done = handle.clone();
    let editable = ui
        .selection
        .kind
        .as_deref()
        .is_some_and(crate::engine::model::is_text_kind);
    let uid = ui.selection.uid.clone();
    rsx! {
        div { class: "dxeditor-touch-bar__scroll",
            BarButton { label: "Up", icon: "arrow_up", named: true, onclick: run(Command::MoveUp) }
            BarButton { label: "Down", icon: "arrow_down", named: true, onclick: run(Command::MoveDown) }
            BarButton { label: "Out", icon: "outdent", named: true, onclick: run(Command::Outdent) }
            BarButton { label: "In", icon: "indent", named: true, onclick: run(Command::Indent) }
            BarButton { label: "Copy", icon: "duplicate", named: true, onclick: run(Command::Duplicate) }
            BarButton { label: "More", icon: "more", named: true, onclick: run(Command::OpenMenu("block".into())) }
            BarButton { label: "Delete", icon: "delete", named: true, danger: true, onclick: run(Command::DeleteBlocks) }
        }
        BarButton {
            label: "Done",
            icon: "check",
            fixed: true,
            named: true,
            onclick: move |()| match (editable, &uid) {
                (true, _) => {
                    done.run(Command::EditSelected);
                    done.run(Command::Focus);
                }
                (false, Some(uid)) => done.run(Command::FocusAfterBlock(uid.clone())),
                _ => hide_keyboard(),
            },
        }
    }
}

#[component]
pub(super) fn TurnIntoSheet(
    ui: EditorUiState,
    handle: EngineHandle,
    catalog: EditorCatalog,
) -> Element {
    let keys = handle.clone();
    let uid = ui.selection.uid.clone();
    rsx! {
        div {
            class: "dxeditor-engine__surface dxeditor-engine__block-menu dxeditor-sheet",
            role: "menu",
            aria_label: "Turn into",
            style: docked(&ui.geometry),
            popover: "manual",
            onmounted: move |event| {
                raise(&event);
                keep_in_view(&event, uid.as_deref());
                focus_first(event);
            },
            onkeydown: move |event| menu_keys(event, keys.clone()),
            div { class: "dxeditor-menu__head", role: "presentation", "Turn into" }
            for option in turn_into_options(&catalog) {
                MenuRow {
                    label: option.label.clone(),
                    icon: option.icon.clone(),
                    checked: Some(option.matches(ui.selection.kind.as_deref(), &ui.selection.attrs)),
                    radio: true,
                    onclick: {
                        let handle = handle.clone();
                        move |()| {
                            handle.run(Command::TurnInto { kind: option.kind.clone(), attrs: option.attrs.clone() });
                            handle.close();
                            handle.run(Command::Focus);
                        }
                    },
                }
            }
        }
    }
}

#[component]
pub(super) fn ColourSheet(ui: EditorUiState, handle: EngineHandle) -> Element {
    let keys = handle.clone();
    let uid = ui.selection.uid.clone();
    let current = |kind: &str| {
        let mark = ui
            .selection
            .active_marks
            .iter()
            .find(|mark| mark.kind.0 == kind)?;
        mark.attrs.get("color")?.as_str().map(str::to_owned)
    };
    rsx! {
        div {
            class: "dxeditor-engine__surface dxeditor-engine__block-menu dxeditor-sheet",
            role: "menu",
            aria_label: "Colour",
            style: docked(&ui.geometry),
            popover: "manual",
            onmounted: move |event| {
                raise(&event);
                keep_in_view(&event, uid.as_deref());
                focus_first(event);
            },
            onkeydown: move |event| menu_keys(event, keys.clone()),
            for (kind , label , filled) in [("text_color", "Text", false), ("highlight", "Highlight", true)] {
                SwatchRow {
                    label,
                    filled,
                    current: current(kind),
                    onpick: {
                        let handle = handle.clone();
                        move |color: Option<String>| {
                            handle.run(bubble::color_mark_command(kind, color));
                            handle.close();
                            handle.run(Command::Focus);
                        }
                    },
                }
            }
        }
    }
}

fn hide_keyboard() {
    if let Some(active) = web_sys::window()
        .and_then(|window| window.document()?.active_element())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = active.blur();
    }
}
