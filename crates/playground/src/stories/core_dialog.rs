//! Stories of dialog, sheet, toast and split of `dxcomp::parts`.
use std::time::Duration;

use dioxus::prelude::*;
use dxcomp::dom::Axis;
use dxcomp::parts::{
    AlertDialog, Badge, Button, Dialog, DialogSize, Field, FinderDialog, Input, Look, MenuAction,
    MenuButton, MenuItem, Sheet, SheetLimit, SheetSide, Size, SplitPane, SplitSide, Toast,
    ToastProvider, use_toasts,
};

use super::core::{Block, Ground};

fn show(mut open: Signal<bool>) -> impl FnMut(MouseEvent) + 'static {
    move |_| open.set(true)
}

fn closer(mut open: Signal<bool>) -> Callback<()> {
    use_callback(move |()| open.set(false))
}

#[component]
pub fn Dialogs() -> Element {
    rsx! {
        ToastProvider {
            Ground {
                Block { title: "A form, with a menu in it, and a question when it is left with changes", Form {} }
                Block { title: "A question that fails the first time", Question {} }
                Block { title: "200 rows between title and footer", Long {} }
                Block { title: "With a list of sections, and as large as the window", Large {} }
                Block { title: "A field with what it finds, and nothing else", Finder {} }
            }
        }
    }
}

#[component]
fn Finder() -> Element {
    let open = use_signal(|| false);
    let mut text = use_signal(String::new);
    let close = closer(open);
    let found = ["Apple", "Apricot", "Banana", "Cherry"]
        .into_iter()
        .filter(|name| name.to_lowercase().contains(&text.read().to_lowercase()));
    rsx! {
        Button { look: Look::Outline, onclick: show(open), "Find a fruit" }
        FinderDialog {
            open, label: "Find a fruit", on_close: close,
            head: rsx! {
                Input { label: "Fruit", autofocus: true, value: text(), on_input: move |next| text.set(next) }
            },
            for name in found {
                Button { key: "{name}", look: Look::Ghost, onclick: move |_| close.call(()), "{name}" }
            }
        }
    }
}

#[component]
fn Form() -> Element {
    let open = use_signal(|| false);
    let mut asking = use_signal(|| false);
    let mut name = use_signal(|| String::from("Garden"));
    let mut kind = use_signal(|| "List");
    let toasts = use_toasts();
    let close = closer(open);
    let leave = use_callback(move |()| {
        if name.peek().as_str() == "Garden" {
            close.call(());
        } else {
            asking.set(true);
        }
    });
    let kinds = use_callback(move |()| -> Vec<MenuItem> {
        ["List", "Board", "Table"]
            .into_iter()
            .map(|name| {
                let pick = Callback::new(move |()| kind.set(name));
                MenuAction::new(name, pick).radio(kind() == name).into()
            })
            .collect()
    });
    rsx! {
        Button { look: Look::Outline, onclick: show(open), "Edit collection" }
        Dialog {
            open, title: "Edit collection", description: "Everyone in the scope sees the new name.",
            on_close: leave,
            footer: rsx! {
                Button { look: Look::Ghost, onclick: move |_| leave.call(()), "Cancel" }
                Button {
                    look: Look::Primary,
                    onclick: move |_| {
                        name.set("Garden".into());
                        close.call(());
                        toasts.show(Toast::done("Saved the collection"));
                    },
                    "Save"
                }
            },
            div { class: "core-form",
                Field { label: "Name",
                    Input { autofocus: true, value: name(), on_input: move |text| name.set(text) }
                }
                MenuButton { label: "Kind", items: kinds, look: Look::Outline, "Kind: {kind}" }
                Button {
                    look: Look::Soft, size: Size::Small,
                    onclick: move |_| {
                        toasts.show(Toast::warning("Two others are editing it").action("Tell them", move || {
                            toasts.show(Toast::done("Told them"));
                        }));
                    },
                    "Who else is here?"
                }
            }
        }
        AlertDialog {
            open: asking, title: "Save the new name?", confirm: "Save", cancel: "Keep editing",
            on_close: move |()| asking.set(false),
            on_confirm: move |()| {
                asking.set(false);
                close.call(());
            },
            discard: ("Discard".to_string(), Callback::new(move |()| {
                asking.set(false);
                name.set("Garden".into());
                close.call(());
            })),
            "The new name will be lost."
        }
    }
}

#[component]
fn Question() -> Element {
    let mut open = use_signal(|| false);
    let mut pending = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let mut deleted = use_signal(|| false);
    let answer = move |()| {
        spawn(async move {
            pending.set(true);
            dioxus_sdk_time::sleep(Duration::from_millis(700)).await;
            pending.set(false);
            if error.take().is_none() {
                error.set(Some(
                    "The server did not answer. Nothing was deleted.".into(),
                ));
            } else {
                deleted.set(true);
                open.set(false);
            }
        });
    };
    rsx! {
        Button { look: Look::DangerGhost, onclick: show(open), "Delete Kitchen" }
        AlertDialog {
            open, title: "Delete the collection “Kitchen”?", confirm: "Delete", danger: true,
            pending: pending(), error: error(),
            on_close: move |()| { open.set(false); error.set(None); },
            on_confirm: answer,
            "Its 14 entries stay, but lose this collection."
        }
        if deleted() { Badge { text: "Deleted" } }
    }
}

#[component]
fn Long() -> Element {
    let open = use_signal(|| false);
    let close = closer(open);
    rsx! {
        Button { look: Look::Outline, onclick: show(open), "Choose entries" }
        Dialog {
            open, title: "Choose entries", on_close: close,
            footer: rsx! { Button { look: Look::Primary, onclick: move |_| close.call(()), "Use 3 entries" } },
            for row in 1..=199 { div { key: "{row}", class: "core-line", "Entry {row}" } }
            input { class: "core-input", aria_label: "Last entry", placeholder: "Entry 200" }
        }
    }
}

#[component]
fn Large() -> Element {
    let sections = use_signal(|| false);
    let full = use_signal(|| false);
    let close_sections = closer(sections);
    let close_full = closer(full);
    let mut section = use_signal(|| "General");
    rsx! {
        Button { look: Look::Outline, onclick: show(sections), "Sections" }
        Dialog {
            open: sections, title: "Edit agent", size: DialogSize::Large, on_close: close_sections,
            side: rsx! {
                for name in ["General", "Instructions", "Permissions"] {
                    Button {
                        key: "{name}", look: Look::Ghost, pressed: section() == name,
                        onclick: move |_| section.set(name), "{name}"
                    }
                }
            },
            p { class: "core-text", "{section}: the list is beside the content, and above it on a phone." }
        }
        Button { look: Look::Outline, onclick: show(full), "Whole window" }
        Dialog { open: full, title: "Whole window", size: DialogSize::Full, on_close: close_full,
            p { class: "core-text", "For something that needs the room, such as a comparison." }
        }
    }
}

#[component]
pub fn Sheets() -> Element {
    let bottom = use_signal(|| false);
    let right = use_signal(|| false);
    let mut block = use_signal(|| None::<usize>);
    let half = use_memo(move || block().is_some());
    let mut free = use_signal(|| 0.0);
    let close_bottom = closer(bottom);
    let close_right = closer(right);
    rsx! {
        Ground {
            Block { title: "At the bottom and at the side. Drag the title down to close it.",
                Button { look: Look::Outline, onclick: show(bottom), "From below" }
                Button { look: Look::Outline, onclick: show(right), "From the side" }
                Sheet { open: bottom, title: "Filter", on_close: close_bottom,
                    footer: rsx! { Button { look: Look::Primary, onclick: move |_| close_bottom.call(()), "Show 12" } },
                    for row in 1..=30 { div { key: "{row}", class: "core-line", "Label {row}" } }
                }
                Sheet { open: right, title: "Details", side: SheetSide::Right, on_close: close_right,
                    p { class: "core-text", "On a phone it comes from below as well." }
                }
            }
            Block { title: "At most half of the window, and the page can still be used",
                div { class: "core-list",
                    for row in 1..=4 {
                        Button {
                            key: "{row}", look: Look::Ghost, pressed: block() == Some(row),
                            onclick: move |_| block.set(Some(row)), "Block {row}"
                        }
                    }
                }
                output { role: "status", "Free above: {free}" }
                Sheet {
                    open: half, title: "Block {block().unwrap_or_default()}", limit: SheetLimit::Half,
                    modal: false, keep_selection: true,
                    on_close: move |()| block.set(None),
                    on_free_height: move |height| free.set(height),
                    for row in 1..=30 { div { key: "{row}", class: "core-line", "Setting {row}" } }
                }
            }
        }
    }
}

#[component]
pub fn ToastStory() -> Element {
    rsx! { ToastProvider { Ground { ToastButtons {} } } }
}

#[component]
fn ToastButtons() -> Element {
    let toasts = use_toasts();
    let restored = use_signal(|| 0u32);
    let mut sent = use_signal(|| 0u32);
    rsx! {
        Block { title: "Each goes by itself, except errors. The pointer over them stops the time.",
            Button { look: Look::Outline, onclick: move |_| { toasts.show(Toast::info("A new version is ready")); }, "Info" }
            Button { look: Look::Outline, onclick: move |_| { toasts.show(Toast::done("Copied")); }, "Done" }
            Button { look: Look::Outline, onclick: move |_| { toasts.show(Toast::warning("The server is slow")); }, "Warning" }
            Button {
                look: Look::Outline,
                onclick: move |_| { toasts.show(Toast::error("The disk of the server is full.").title("Could not save the note")); },
                "Error"
            }
        }
        Block { title: "With an action, in a group, and more than there is room for",
            Button {
                look: Look::Outline,
                onclick: move |_| { toasts.show(Toast::done("Deleted “Kitchen”").action("Undo", move || { let mut restored = restored; restored += 1; })); },
                "Delete"
            }
            Button {
                look: Look::Outline,
                onclick: move |_| { toasts.show(Toast::info("Saving the settings").group("save")); },
                "Save again"
            }
            Button {
                look: Look::Outline,
                onclick: move |_| {
                    for _ in 0..5 {
                        sent += 1;
                        toasts.show(Toast::error(format!("File {sent} could not be read")));
                    }
                },
                "Five at once"
            }
            Badge { text: "Restored: {restored}" }
        }
    }
}

#[component]
pub fn Splits() -> Element {
    let side = use_signal(|| 220.0);
    let below = use_signal(|| 120.0);
    let mut stored = use_signal(|| String::from("nothing"));
    rsx! {
        Ground {
            Block { title: "A sidebar, and a pane below. Drag, use the arrow keys, or double click.",
                div { class: "core-split",
                    SplitPane {
                        label: "Width of the sidebar", size: side, default: 200.0, min: 120.0, max: 420.0, min_rest: 120.0,
                        on_resize: move |size| stored.set(format!("sidebar {size}")),
                        pane: rsx! { Filled { name: "Sidebar" } },
                        SplitPane {
                            label: "Height of the output", axis: Axis::Vertical, side: SplitSide::End, size: below,
                            min: 60.0, min_rest: 80.0,
                            on_resize: move |size| stored.set(format!("output {size}")),
                            pane: rsx! { Filled { name: "Output" } },
                            Filled { name: "Content" }
                        }
                    }
                }
                output { role: "status", "Stored: {stored}" }
            }
        }
    }
}

/// Counts how often it is drawn.
#[component]
fn Filled(name: String) -> Element {
    let mut drawn = use_hook(|| CopyValue::new(0u32));
    drawn += 1;
    rsx! { div { class: "core-filled", "{name}, drawn {drawn}×" } }
}
