//! Controls of columns and tabs: the borders columns are resized by, the menu
//! of a tab, and the groups the block menu shows for blocks in either.
use super::controls::{MenuGroup, MenuRow, MenuSeparator};
use super::*;
use crate::ContainerLayout;
use crate::engine::{
    commands::ContainerCommand,
    ui_state::{ColumnBorder, ContainerUi, MIN_SHARE, moved_border},
};

/// How much a column grows or shrinks per key press, in percent.
const STEP: f64 = 5.;
/// The width of the strip a border is grabbed by.
const BORDER: f64 = 10.;

pub(super) fn icon(layout: ContainerLayout) -> &'static str {
    match layout {
        ContainerLayout::Columns => "columns",
        ContainerLayout::Tabs => "tabs",
    }
}

fn resize(container: &str, shares: Vec<f64>) -> Command {
    Command::Container(ContainerCommand::Resize {
        container: container.into(),
        shares,
    })
}

/// Dragging is handled with the other pointer events of the document.
#[component]
pub(super) fn ColumnBorders(borders: Vec<ColumnBorder>, handle: EngineHandle) -> Element {
    rsx! {
        for border in borders {
            div {
                key: "{border.container}-{border.index}",
                class: "dxeditor-column-border",
                role: "separator",
                tabindex: "0",
                aria_orientation: "vertical",
                aria_label: "Width of column {border.index + 1}",
                aria_valuemin: "{MIN_SHARE}",
                aria_valuemax: "{(border.shares[border.index] + border.shares[border.index + 1] - MIN_SHARE).round()}",
                aria_valuenow: "{border.shares[border.index].round()}",
                aria_valuetext: "{border.shares[border.index].round()} percent",
                title: "Drag to resize · Double-click for equal widths",
                "data-column-edge": "{border.container}",
                "data-index": "{border.index}",
                style: "left:{border.rect.x - 3.}px;top:{border.rect.y}px;width:{BORDER}px;height:{border.rect.height}px",
                onkeydown: {
                    let handle = handle.clone();
                    let border = border.clone();
                    move |event: KeyboardEvent| {
                        let delta = match event.key() {
                            Key::ArrowLeft => -STEP,
                            Key::ArrowRight => STEP,
                            Key::Home => -100.,
                            Key::End => 100.,
                            _ => return,
                        };
                        event.prevent_default();
                        event.stop_propagation();
                        handle.run(resize(&border.container, moved_border(&border.shares, border.index, delta)));
                    }
                },
                ondoubleclick: {
                    let handle = handle.clone();
                    let border = border.clone();
                    move |_| handle.run(resize(&border.container, vec![1.; border.shares.len()]))
                },
            }
        }
    }
}

/// What can be done with the columns or tabs around the selected block, or
/// with the selected container.
#[component]
pub(super) fn ContainerGroups(ui: EditorUiState, handle: EngineHandle) -> Element {
    if ui.containers.is_empty() {
        return rsx! {};
    }
    rsx! {
        MenuSeparator {}
        for container in ui.containers.iter() {
            MenuGroup {
                key: "{container.uid}",
                label: match container.layout {
                    ContainerLayout::Columns if container.current.is_some() => "Column",
                    ContainerLayout::Columns => "Columns",
                    ContainerLayout::Tabs if container.current.is_some() => "Tab",
                    ContainerLayout::Tabs => "Tabs",
                },
                icon: icon(container.layout),
                name: "dxeditor-block-menu",
                PartRows { container: container.clone(), handle: handle.clone(), in_block_menu: true }
            }
        }
    }
}

/// The rows for one part, or for all if the container itself is selected.
#[component]
fn PartRows(container: ContainerUi, handle: EngineHandle, in_block_menu: bool) -> Element {
    let columns = container.layout == ContainerLayout::Columns;
    let noun = if columns { "column" } else { "tab" };
    let part = container.current_part().cloned();
    let mut confirming = use_signal(|| false);
    let run = |command: ContainerCommand| {
        let handle = handle.clone();
        move |_| {
            handle.run(Command::Container(command.clone()));
            handle.close();
        }
    };
    let resize_by = |delta: f64| {
        let current = container.current?;
        // The last column moves the border before it, the others the one after.
        let (border, delta) = if current + 1 < container.shares.len() {
            (current, delta)
        } else {
            (current.checked_sub(1)?, -delta)
        };
        let shares = moved_border(&container.shares, border, delta);
        (shares != container.shares).then(|| ContainerCommand::Resize {
            container: container.uid.clone(),
            shares,
        })
    };
    let equal = container
        .shares
        .windows(2)
        .all(|pair| (pair[0] - pair[1]).abs() < 0.1);
    let count = container.parts.len();
    rsx! {
        if let Some(part) = part.as_ref().filter(|_| !columns && in_block_menu) {
            MenuRow {
                key: "{part.uid}",
                label: "Rename tab…",
                icon: "rename",
                onclick: {
                    let handle = handle.clone();
                    move |_| handle.run(Command::OpenMenu("tab".into()))
                },
            }
        }
        if part.is_some() && !columns && in_block_menu && count > 1 {
            for (label , shortcut , forward) in [("Next tab", "Alt+PageDown", true), ("Previous tab", "Alt+PageUp", false)] {
                MenuRow {
                    key: "{label}",
                    label,
                    icon: if forward { "arrow_right" } else { "arrow_left" },
                    shortcut,
                    onclick: run(ContainerCommand::ShowNext { container: container.uid.clone(), forward }),
                }
            }
        }
        if !container.full {
            MenuRow {
                label: "Add {noun}",
                icon: "plus",
                onclick: run(ContainerCommand::AddPart {
                    container: container.uid.clone(),
                    after: part.as_ref().map(|part| part.uid.clone()),
                }),
            }
        }
        if let Some(part) = &part {
            if container.current > Some(0) {
                MenuRow {
                    label: "Move {noun} left",
                    icon: "arrow_left",
                    onclick: run(ContainerCommand::MovePart { part: part.uid.clone(), forward: false }),
                }
            }
            if container.current.is_some_and(|current| current + 1 < count) {
                MenuRow {
                    label: "Move {noun} right",
                    icon: "arrow_right",
                    onclick: run(ContainerCommand::MovePart { part: part.uid.clone(), forward: true }),
                }
            }
        }
        if let Some(command) = resize_by(STEP) {
            MenuRow { label: "Wider", icon: "wider", onclick: run(command) }
        }
        if let Some(command) = resize_by(-STEP) {
            MenuRow { label: "Narrower", icon: "narrower", onclick: run(command) }
        }
        if columns && !equal {
            MenuRow {
                label: "Equal widths",
                icon: "equal",
                onclick: run(ContainerCommand::Resize {
                    container: container.uid.clone(),
                    shares: vec![1.; count],
                }),
            }
        }
        MenuSeparator {}
        if let Some(part) = &part {
            if columns {
                MenuRow {
                    label: "Remove column, keep its blocks",
                    icon: "clear",
                    onclick: run(ContainerCommand::RemovePart(part.uid.clone())),
                }
            }
        }
        MenuRow {
            label: if columns { "Remove all columns, keep blocks" } else { "Remove tabs, keep blocks" },
            icon: "unlink",
            onclick: run(ContainerCommand::Dissolve(container.uid.clone())),
        }
        if let Some(part) = part.as_ref().filter(|_| !columns) {
            MenuRow {
                label: if confirming() { "Delete “{part.label}” and its blocks?" } else { "Delete tab" },
                icon: "delete",
                danger: true,
                onclick: {
                    let handle = handle.clone();
                    let uid = part.uid.clone();
                    let blank = part.blank;
                    move |_| {
                        if !blank && !confirming() {
                            confirming.set(true);
                            return;
                        }
                        handle.run(Command::Container(ContainerCommand::RemovePart(uid.clone())));
                        handle.close();
                    }
                },
            }
        }
    }
}

/// Opened from a tab: its name, and what can be done with it.
#[component]
pub(super) fn TabMenu(ui: EditorUiState, handle: EngineHandle) -> Element {
    let container = ui
        .containers
        .iter()
        .find(|container| container.layout == ContainerLayout::Tabs && container.current.is_some());
    let Some((container, part)) = container
        .and_then(|container| Some((container.clone(), container.current_part()?.clone())))
    else {
        return rsx! {};
    };
    let placement = style(
        &ui,
        ui.geometry.tab.or(ui.geometry.block),
        Size {
            width: 260.,
            height: 260.,
        },
        Side::Bottom,
    );
    rsx! {
        TabPanel { key: "{part.uid}", container, part_uid: part.uid, label: part.label, placement, handle }
    }
}

#[component]
fn TabPanel(
    container: ContainerUi,
    part_uid: String,
    label: String,
    placement: String,
    handle: EngineHandle,
) -> Element {
    let name = use_signal(|| label.clone());
    let mut cancelled = use_signal(|| false);
    // However the menu closes, except with Escape, the name typed is kept.
    use_drop({
        let handle = handle.clone();
        let label = label.clone();
        let part = part_uid.clone();
        move || {
            let name = name.peek().trim().to_owned();
            if *cancelled.peek() || name.is_empty() || name == label {
                return;
            }
            wasm_bindgen_futures::spawn_local(async move {
                handle.run(Command::Container(ContainerCommand::Rename {
                    part,
                    label: name,
                }));
            });
        }
    });
    let mut value = name;
    let keys = handle.clone();
    let enter = handle.clone();
    let open = use_signal(|| true);
    use_dismiss(open, {
        let handle = handle.clone();
        move || {
            cancelled.set(true);
            handle.close();
        }
    });
    rsx! {
        div {
            class: "dxeditor-engine__surface dxeditor-engine__block-menu dxeditor-tab-menu",
            role: "dialog",
            aria_label: "Tab “{label}”",
            style: "{placement}",
            popover: "manual",
            onmounted: raised,
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    cancelled.set(true);
                }
                menu_keys(event, keys.clone());
            },
            input {
                r#type: "text",
                aria_label: "Tab name",
                value: "{value}",
                maxlength: "120",
                onmounted: select_input,
                oninput: move |event| value.set(event.value()),
                onkeydown: move |event| {
                    if event.key() == Key::Enter {
                        event.prevent_default();
                        event.stop_propagation();
                        enter.close();
                    }
                },
            }
            div {
                role: "menu",
                aria_label: "Tab actions",
                class: "dxeditor-tab-menu__actions",
                onmounted: init_roving,
                onfocusin: roving_focus,
                PartRows { container, handle, in_block_menu: false }
            }
        }
    }
}

fn select_input(event: MountedEvent) {
    use dioxus::web::WebEventExt;
    if let Some(input) = event
        .data()
        .try_as_web_event()
        .and_then(|element| element.dyn_into::<web_sys::HtmlInputElement>().ok())
    {
        let _ = input.focus();
        input.select();
    }
}
