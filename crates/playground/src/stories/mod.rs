mod actions_fields;
mod code;
mod components;
mod core;
mod core_dialog;
mod core_field;
mod core_overlay;
mod core_pick;
mod editor;
mod form;
mod form_fields;
mod graph;
mod spinner;
mod terminal;

use dioxus::prelude::*;

pub fn render(id: &str) -> Element {
    match id {
        "actions-fields" => rsx! { actions_fields::ActionsFields {} },
        "core-button" => rsx! { core::Buttons {} },
        "core-icon-button" => rsx! { core::IconButtons {} },
        "core-badge" => rsx! { core::Badges {} },
        "core-segmented" => rsx! { core::SegmentedStory {} },
        "core-popover" => rsx! { core_overlay::Popovers {} },
        "core-menu" => rsx! { core_overlay::Menus {} },
        "core-dialog" => rsx! { core_dialog::Dialogs {} },
        "core-sheet" => rsx! { core_dialog::Sheets {} },
        "core-toast" => rsx! { core_dialog::ToastStory {} },
        "core-split" => rsx! { core_dialog::Splits {} },
        "core-field" => rsx! { core_field::Fields {} },
        "core-choice" => rsx! { core_field::Choices {} },
        "core-slider" => rsx! { core_field::Sliders {} },
        "core-tabs" => rsx! { core_field::TabsStory {} },
        "core-files" => rsx! { core_field::FilesStory {} },
        "core-pick" => rsx! { core_pick::Picks {} },
        "core-date" => rsx! { core_pick::Dates {} },
        "core-hover-card" => rsx! { core_pick::Cards {} },
        "core-tooltip" => rsx! { core_overlay::Tooltips {} },
        "inputs" => rsx! { components::Inputs {} },
        "dialog" => rsx! { components::DialogStory {} },
        "spinners" => rsx! { spinner::Spinners {} },
        "virtual-list" => rsx! { components::VirtualListStory {} },
        "markdown" => rsx! { editor::Markdown {} },
        "composer" => rsx! { editor::Composer {} },
        "graph" => rsx! { graph::Graph {} },
        "form-fields" => rsx! { form_fields::FormFields {} },
        "form" => rsx! { form::ProfileForm {} },
        "terminal" => rsx! { terminal::Terminal {} },
        "code" => rsx! { code::Code {} },
        "text-editor" => rsx! { code::PlainEditor {} },
        _ => rsx! { components::Buttons {} },
    }
}

pub fn source(id: &str) -> &'static str {
    match id {
        "actions-fields" => include_str!("actions_fields.rs"),
        "core-dialog" | "core-sheet" | "core-toast" | "core-split" => {
            include_str!("core_dialog.rs")
        }
        "core-field" | "core-choice" | "core-slider" | "core-tabs" | "core-files" => {
            include_str!("core_field.rs")
        }
        "core-popover" | "core-menu" | "core-tooltip" => include_str!("core_overlay.rs"),
        "core-pick" | "core-date" | "core-hover-card" => include_str!("core_pick.rs"),
        id if id.starts_with("core-") => include_str!("core.rs"),
        "markdown" | "composer" => include_str!("editor.rs"),
        "graph" => include_str!("graph.rs"),
        "spinners" => include_str!("spinner.rs"),
        "form-fields" => include_str!("form_fields.rs"),
        "form" => include_str!("form.rs"),
        "terminal" => include_str!("terminal.rs"),
        "code" | "text-editor" => include_str!("code.rs"),
        _ => include_str!("components.rs"),
    }
}
