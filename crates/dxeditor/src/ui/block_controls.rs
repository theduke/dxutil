use super::controls::{
    MenuGroup, MenuRow, MenuSeparator, SwatchRow, mount_menu, turn_into_options,
};
use super::*;
use crate::engine::commands::ContainerCommand;

/// Space between the gutter controls and the start of the block's text.
const GUTTER_GAP: f64 = 6.;
/// The approximate width of the gutter controls; block menus open below them.
const GUTTER_WIDTH: f64 = 44.;
/// The tallest first line the controls centre on; taller lines (images,
/// embeds) keep the controls at their top.
const GUTTER_LINE: f64 = 48.;
#[component]
pub(super) fn BlockControls(
    ui: EditorUiState,
    handle: EngineHandle,
    catalog: EditorCatalog,
) -> Element {
    // Graph nodes have their own structural controls outside this nested editor.
    if ui.read_only
        || ui.composing
        || ui.profile == crate::engine::Profile::GraphNode
        || catalog.component_specs().spec_by_id("heading").is_none()
    {
        return rsx! {};
    }
    let Some(uid) = ui
        .hover_block
        .clone()
        .or_else(|| ui.focused.then(|| ui.selection.uid.clone()).flatten())
    else {
        return rsx! {};
    };
    let Some(line) = ui.geometry.block_line.or(ui.geometry.block) else {
        return rsx! {};
    };
    let (sx, sy) = ui.geometry.scale();
    // The controls size themselves: their right edge sits a small gap before
    // the text and they centre on its first line, whatever their hit target.
    let placement = format!(
        "left:{}px;top:{}px;transform:scale({},{}) translate(-100%,-50%);transform-origin:top left",
        line.x - GUTTER_GAP / sx,
        (line.y + line.height.min(GUTTER_LINE / sy) / 2.).max(14. / sy),
        1.0 / sx,
        1.0 / sy
    );
    let add_uid = uid.clone();
    let add_handle = handle.clone();
    let menu_uid = uid.clone();
    let menu_handle = handle.clone();
    // A block among several that are selected keeps them all.
    let selected = ui.selection.blocks.contains(&uid);
    rsx! {div{class:"dxeditor-gutter dxeditor-engine__block-controls",style:"{placement}",
        button{r#type:"button",class:"dxeditor-engine__button",title:"Add a block below (Alt+click: above)",aria_label:"Insert block",onmousedown:move|e|e.prevent_default(),onclick:move|event|{
            let block=crate::engine::model::paragraph();let new_uid=block.id.as_ref().unwrap().0.clone();
            add_handle.run(Command::InsertBlocks{at:crate::InsertAt::AfterBlock{uid:add_uid.clone()},nodes:vec![block]});
            if event.modifiers().alt(){add_handle.run(Command::MoveBlocks{uids:vec![new_uid.clone()],target:add_uid.clone(),placement:crate::engine::commands::BlockPlacement::Before});}
            add_handle.run(Command::SetSelection(EditorSelection::caret(InlineContainerRef::Block(new_uid),0)));add_handle.run(Command::Focus);add_handle.run(Command::OpenMenu("insert".into()));
            },icons::Icon{name:"plus"}}
            // Cancelling mousedown here prevents native dragging in browsers.
            button{r#type:"button",class:"dxeditor-engine__button dxeditor-block-grip",title:"Drag to move, click for actions",aria_label:"Block actions","aria-description":"Drag to reorder. Click for block actions, including Move up and Move down.",aria_haspopup:"menu",draggable:true,"data-dxeditor-drag":"{uid}","data-uid":"{uid}",onclick:move |_|{menu_handle.run(Command::OpenMenu("block".into()));if !selected{menu_handle.run(Command::SelectNode(menu_uid.clone()));}},
                svg{width:"10",height:"16",view_box:"0 0 12 18",fill:"currentColor","aria-hidden":"true","focusable":"false",
                    for (x,y) in [(3,4),(9,4),(3,9),(9,9),(3,14),(9,14)]{circle{cx:"{x}",cy:"{y}",r:"1.35"}}
                }
            }
    }}
}
#[component]
pub(super) fn BlockMenu(
    ui: EditorUiState,
    handle: EngineHandle,
    catalog: EditorCatalog,
) -> Element {
    let Some(uid) = ui.selection.uid.clone() else {
        return rsx! {};
    };
    let (sx, _) = ui.geometry.scale();
    let anchor = ui
        .geometry
        .block_line
        .or(ui.geometry.block)
        .map(|line| Rect {
            x: line.x - (GUTTER_GAP + GUTTER_WIDTH) / sx,
            ..line
        });
    let placement = style(
        &ui,
        anchor,
        Size {
            width: 264.,
            height: 300.,
        },
        Side::Bottom,
    );
    let many = ui.selection.blocks.len();
    let keys = handle.clone();
    let kind = ui.selection.kind.as_deref();
    let textual = kind.is_some_and(crate::engine::model::is_text_kind);
    let run = |command: Command| {
        let handle = handle.clone();
        move |_| {
            handle.run(command.clone());
            handle.close();
        }
    };
    let options = if textual {
        turn_into_options(&catalog)
    } else {
        Vec::new()
    };
    rsx! {
        div {
            class: "dxeditor-engine__surface dxeditor-engine__block-menu dxeditor-sheet",
            role: "menu",
            aria_label: "Block actions",
            style: "{placement}",
            popover: "manual",
            onmounted: {
                let uid = uid.clone();
                move |event: MountedEvent| {
                    raise(&event);
                    keep_in_view(&event, Some(&uid));
                    mount_menu(event);
                }
            },
            onfocusin: roving_focus,
            onkeydown: move |event| menu_keys(event, keys.clone()),
            if many > 1 {
                div { class: "dxeditor-menu__head", role: "presentation", "{many} blocks" }
            }
            if textual || !ui.wraps.is_empty() {
                MenuGroup { label: "Turn into", icon: "turn_into", name: "dxeditor-block-menu",
                    for option in options {
                        MenuRow {
                            label: option.label.clone(),
                            icon: option.icon.clone(),
                            shortcut: option.shortcut,
                            checked: Some(option.matches(kind, &ui.selection.attrs)),
                            radio: true,
                            onclick: run(Command::TurnInto { kind: option.kind, attrs: option.attrs }),
                        }
                    }
                    for wrap in ui.wraps.iter() {
                        MenuRow {
                            label: wrap.label.clone(),
                            icon: container_menu::icon(wrap.layout),
                            onclick: run(Command::Container(ContainerCommand::Wrap { kind: wrap.kind.clone() })),
                        }
                    }
                }
                if textual && ui.profile.allows_colors() && catalog.component_specs().spec_by_id("highlight").is_some() {
                    MenuGroup { label: "Colour", icon: "colour", name: "dxeditor-block-menu",
                        for (key, label, filled) in [("text_color", "Text colour", false), ("background_color", "Background", true)] {
                            SwatchRow {
                                label,
                                filled,
                                current: ui.selection.attrs.get(key).and_then(serde_json::Value::as_str).map(str::to_owned),
                                onpick: {
                                    let handle = handle.clone();
                                    move |color| {
                                        handle.run(Command::SetColor { key: key.into(), color });
                                        handle.close();
                                    }
                                },
                            }
                        }
                    }
                }
                MenuSeparator {}
            }
            MenuRow { label: "Duplicate", icon: "duplicate", onclick: run(Command::Duplicate) }
            // Only a document has an address, and blocks that others can take.
            if ui.profile == crate::engine::Profile::BlockDocument {
                if many <= 1 {
                    MenuRow { label: "Copy link to block", icon: "link", onclick: run(Command::Request(EngineEvent::CopyBlockLink { uid: uid.clone() })) }
                }
                MenuRow { label: "Move to document…", icon: "move_to", onclick: {
                    let handle = handle.clone();
                    let uids = if many > 1 { ui.selection.blocks.clone() } else { vec![uid.clone()] };
                    move |_| handle.run(Command::Request(EngineEvent::MoveToRequest { uids: uids.clone() }))
                } }
            }
            MenuRow { label: "Move up", icon: "arrow_up", shortcut: "Control+Shift+ArrowUp", onclick: run(Command::MoveUp) }
            MenuRow { label: "Move down", icon: "arrow_down", shortcut: "Control+Shift+ArrowDown", onclick: run(Command::MoveDown) }
            if kind == Some("todo") && ui.creates_entities && catalog.component_specs().spec_by_id("entity_embed").is_some() {
                MenuRow { label: "Convert to task", icon: "todo", onclick: {
                    let handle = handle.clone();
                    let state = ui.clone();
                    move |_| handle.create(&state, "task", String::new())
                } }
            }
            container_menu::ContainerGroups { ui: ui.clone(), handle: handle.clone() }
            MenuSeparator {}
            MenuRow { label: "Delete", icon: "delete", danger: true, onclick: run(Command::DeleteBlocks) }
        }
    }
}
