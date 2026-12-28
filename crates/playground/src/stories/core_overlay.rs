//! Stories of popover, menu and tooltip of `dxcomp::parts`.
use dioxus::prelude::*;
use dioxus_icons::lucide::{
    Archive, Bold, Copy, Ellipsis, FolderInput, Heading1, Italic, List, ListFilter, Pencil, Pin,
    Quote, Trash2,
};
use dxcomp::dom::use_node_ref;
use dxcomp::parts::{
    Align, Anchor, Badge, Button, ContextMenu, Floating, FocusUse, Icon, IconButton, Look, Menu,
    MenuAction, MenuButton, MenuItem, Popover, Popup, Side, Size, Submenu, Tooltip, use_menu_keys,
};

use super::core::{Block, Ground};

const MORE: Icon = Icon(|| rsx! { Ellipsis {} });
const FILTER: Icon = Icon(|| rsx! { ListFilter {} });
const RENAME: Icon = Icon(|| rsx! { Pencil {} });
const COPY: Icon = Icon(|| rsx! { Copy {} });
const PIN: Icon = Icon(|| rsx! { Pin {} });
const MOVE: Icon = Icon(|| rsx! { FolderInput {} });
const ARCHIVE: Icon = Icon(|| rsx! { Archive {} });
const TRASH: Icon = Icon(|| rsx! { Trash2 {} });
const HEADING: Icon = Icon(|| rsx! { Heading1 {} });
const LIST: Icon = Icon(|| rsx! { List {} });
const QUOTE: Icon = Icon(|| rsx! { Quote {} });
const BOLD: Icon = Icon(|| rsx! { Bold {} });
const ITALIC: Icon = Icon(|| rsx! { Italic {} });

const SIDES: [(Side, &str); 4] = [
    (Side::Above, "Above"),
    (Side::Below, "Below"),
    (Side::Left, "Left"),
    (Side::Right, "Right"),
];

/// Three triggers over the whole width of the page.
#[component]
fn Edges(children: Element) -> Element {
    rsx! { div { class: "core-edges", {children} } }
}

#[component]
pub fn Popovers() -> Element {
    let open = use_signal(|| false);
    let mut mine = use_signal(|| true);
    let mut done = use_signal(|| false);
    let mut outside = use_signal(|| 0u32);
    let sort = use_callback(move |()| {
        ["Priority", "Due date", "Title"]
            .into_iter()
            .map(|label| MenuAction::new(label, Callback::new(|()| {})).into())
            .collect::<Vec<MenuItem>>()
    });
    rsx! {
        Ground {
            Block { title: "With fields, a footer and a menu in it. Tab stays inside.",
                Popover {
                    label: "Filters", open, width: 300.0, modal: true,
                    trigger: rsx! {
                        Button { icon: FILTER, look: Look::Outline, popup: Popup::dialog(open()), onclick: toggle(open), "Filter" }
                    },
                    footer: rsx! {
                        Button { look: Look::Ghost, onclick: move |_| { mine.set(false); done.set(false); }, "Clear" }
                        Button { look: Look::Primary, onclick: close(open), "Done" }
                    },
                    div { class: "core-form",
                        label { input { r#type: "checkbox", checked: mine(), oninput: move |event| mine.set(event.checked()) } "Only mine" }
                        label { input { r#type: "checkbox", checked: done(), oninput: move |event| done.set(event.checked()) } "Also done" }
                        MenuButton { label: "Sort by", items: sort, look: Look::Outline, size: Size::Small, "Sort by" }
                    }
                }
            }
            Block { title: "Near the edges",
                Edges {
                    for (label, align) in [("Start", Align::Start), ("Center", Align::Center), ("End", Align::End)] {
                        Info { key: "{label}", label, align }
                    }
                }
            }
            Block { title: "Sides, which change where there is no room",
                for (side, label) in SIDES {
                    Info { key: "{label}", label, side, align: Align::Center }
                }
            }
            Block { title: "In a pane that clips and scrolls, in rows that can be clicked",
                div { class: "core-clip",
                    for row in 0..8 {
                        div { key: "{row}", class: "core-clip-row", onclick: move |_| outside += 1,
                            span { "Row {row + 1}" }
                            Info { label: "Details {row + 1}" }
                        }
                    }
                }
            }
            Block { title: "Next to marked text, which stays marked", Selection {} }
            output { class: "dxc-hidden", role: "status", "Row clicks: {outside}" }
        }
    }
}

fn toggle(mut open: Signal<bool>) -> impl FnMut(MouseEvent) + 'static {
    move |_| open.toggle()
}

fn close(mut open: Signal<bool>) -> impl FnMut(MouseEvent) + 'static {
    move |_| open.set(false)
}

#[component]
fn Info(label: String, #[props(default)] side: Side, #[props(default)] align: Align) -> Element {
    let open = use_signal(|| false);
    rsx! {
        Popover {
            label: label.clone(), open, side, align, width: 240.0,
            trigger: rsx! {
                Button { look: Look::Outline, size: Size::Small, popup: Popup::dialog(open()), onclick: toggle(open), "{label}" }
            },
            p { class: "core-text", "It is whole, wherever its button is, and Escape gives the focus back." }
        }
    }
}

/// A bar over the marked text, as an editor has one.
#[component]
fn Selection() -> Element {
    let mut open = use_signal(|| false);
    let mut used = use_signal(|| "nothing");
    let node = use_node_ref();
    let check = move |_: Event<MouseData>| {
        // The browser tells the new selection after the event.
        spawn(async move {
            dioxus_sdk_time::sleep(std::time::Duration::from_millis(20)).await;
            open.set(dxcomp::dom::caret().is_some_and(|marked| marked.width > 1.0));
        });
    };
    rsx! {
        div {
            class: "core-editor", role: "textbox", aria_label: "Text to mark", contenteditable: "true", spellcheck: "false",
            onmounted: move |event| node.set(event),
            onmouseup: check,
            ondoubleclick: check,
            onkeydown: move |_| open.set(false),
            "Mark some words with the pointer, then press a button of the bar."
        }
        if open() {
            Floating {
                anchor: Anchor::Caret, side: Side::Above, align: Align::Center, label: "Format", role: "toolbar",
                focus: FocusUse::Keep, sheet: false, on_close: move |()| open.set(false),
                div { class: "core-bar",
                    IconButton { label: "Bold", icon: BOLD, size: Size::Small, onclick: move |_| used.set("Bold") }
                    IconButton { label: "Italic", icon: ITALIC, size: Size::Small, onclick: move |_| used.set("Italic") }
                }
            }
        }
        Badge { text: "Used: {used}" }
    }
}

#[component]
pub fn Menus() -> Element {
    let mut last = use_signal(|| String::from("nothing"));
    let mut pinned = use_signal(|| true);
    let mut density = use_signal(|| "Compact");
    let mut outside = use_signal(|| 0u32);
    let run = move |label: &'static str| Callback::new(move |()| last.set(label.to_string()));
    let all = use_callback(move |()| -> Vec<MenuItem> {
        let mut items: Vec<MenuItem> = vec![
            MenuAction::new("Rename", run("Rename"))
                .icon(RENAME)
                .shortcut("F2")
                .into(),
            MenuAction::new("Duplicate", run("Duplicate"))
                .icon(COPY)
                .shortcut("Ctrl D")
                .into(),
            Submenu::new(
                "Move to",
                vec![
                    MenuAction::new("Inbox", run("Inbox")).into(),
                    MenuAction::new("Reading list", run("Reading list")).into(),
                    Submenu::new(
                        "Projects",
                        vec![
                            MenuAction::new("Garden", run("Garden")).into(),
                            MenuAction::new("Kitchen", run("Kitchen")).into(),
                        ],
                    )
                    .into(),
                ],
            )
            .icon(MOVE)
            .into(),
            Submenu::new("Share with", Vec::new())
                .disabled(Some("Only owners can share.".into()))
                .into(),
            MenuAction::link("Open the badges", "/?story=core-badge")
                .beside(run("Badges beside"))
                .into(),
            MenuItem::Separator,
            MenuItem::Group("View".into()),
            MenuAction::new("Pinned", Callback::new(move |()| pinned.toggle()))
                .icon(PIN)
                .checked(pinned())
                .keep_open()
                .into(),
        ];
        for name in ["Compact", "Comfortable"] {
            let pick = Callback::new(move |()| density.set(name));
            let row = MenuAction::new(name, pick)
                .radio(density() == name)
                .keep_open();
            items.push(row.into());
        }
        items.extend([
            MenuItem::Separator,
            MenuAction::new("Archive", run("Archive"))
                .icon(ARCHIVE)
                .disabled(Some("Two tasks in it are open".into()))
                .into(),
            MenuAction::new("Delete", run("Delete"))
                .icon(TRASH)
                .danger()
                .into(),
        ]);
        items
    });
    let short = use_callback(move |()| -> Vec<MenuItem> {
        vec![
            MenuAction::new("Rename", run("Rename")).into(),
            MenuAction::new("Archive", run("Archive")).into(),
            MenuAction::new("Delete", run("Delete")).danger().into(),
        ]
    });
    let custom = use_callback(move |()| -> Vec<MenuItem> {
        vec![
            MenuItem::Custom(rsx! {
                input { class: "core-input", aria_label: "Name", placeholder: "A field in a menu" }
            }),
            MenuItem::Separator,
            MenuAction::new("Apply", run("Apply")).into(),
        ]
    });
    // Which row it is about. Nothing has to be drawn for that, so it is no signal.
    let mut asked = use_hook(|| CopyValue::new(1));
    let of_row = use_callback(move |()| -> Vec<MenuItem> {
        let mut items = vec![MenuItem::Group(format!("Row {}", asked.peek()))];
        items.extend(short.call(()));
        items
    });
    rsx! {
        Ground {
            Block { title: "From a button: groups, checks, a submenu, a reason",
                MenuButton { label: "Note", items: all, look: Look::Outline, "Note" }
                MenuButton { label: "More", items: all, icon: MORE }
                MenuButton { label: "Custom row", items: custom, look: Look::Outline, "Custom row" }
                MenuButton { label: "Locked", items: short, look: Look::Outline, disabled: true, reason: "Read only", "Locked" }
            }
            Block { title: "Near the edges",
                Edges {
                    for (label, align) in [("Start", Align::Start), ("Center", Align::Center), ("End", Align::End)] {
                        MenuButton { key: "{label}", label, items: all, align, look: Look::Outline, size: Size::Small, "{label}" }
                    }
                }
            }
            Block { title: "In a pane that clips and scrolls. Right click, Shift+F10 or a long press opens it on a row.",
                ContextMenu { label: "Row", items: of_row,
                    div { class: "core-clip",
                        for row in 0..8 {
                            div { key: "{row}", class: "core-clip-row", tabindex: "0", onclick: move |_| outside += 1,
                                oncontextmenu: move |_| asked.set(row + 1),
                                span { "Row {row + 1}" }
                                MenuButton { label: "Actions of row {row + 1}", items: short, icon: MORE, size: Size::Small, align: Align::End }
                            }
                        }
                    }
                }
            }
            Block { title: "While typing: a slash opens it, the text keeps the focus", Slash {} }
            Block { title: "What ran last",
                output { role: "status", "{last}, row clicks: {outside}, {density}" }
            }
        }
    }
}

/// A slash menu, as an editor has one.
#[component]
fn Slash() -> Element {
    let mut open = use_signal(|| false);
    let mut query = use_signal(String::new);
    let mut picked = use_signal(|| String::from("nothing"));
    let keys = use_menu_keys();
    let items = use_callback(move |()| -> Vec<MenuItem> {
        let query = query.read().to_lowercase();
        [("Heading", HEADING), ("List", LIST), ("Quote", QUOTE)]
            .into_iter()
            .filter(|(label, _)| label.to_lowercase().starts_with(&query))
            .map(|(label, icon)| {
                let pick = Callback::new(move |()| picked.set(label.into()));
                MenuAction::new(label, pick).icon(icon).into()
            })
            .collect()
    });
    rsx! {
        div {
            class: "core-editor", role: "textbox", aria_label: "Text with a slash menu", contenteditable: "true", spellcheck: "false",
            aria_activedescendant: keys.active(), aria_controls: keys.menu(), aria_expanded: keys.menu().is_some().to_string(), aria_haspopup: "menu",
            onkeydown: move |event| {
                if open() && keys.handle(event.key()) {
                    event.prevent_default();
                    return;
                }
                match event.key() {
                    Key::Character(text) if text == "/" => {
                        query.set(String::new());
                        // The slash is not in the text yet.
                        spawn(async move {
                            dioxus_sdk_time::sleep(std::time::Duration::from_millis(20)).await;
                            open.set(true);
                        });
                    }
                    Key::Character(text) if open() => query.write().push_str(&text),
                    Key::Backspace if open() && query.write().pop().is_none() => open.set(false),
                    _ => {}
                }
            },
            "Type a slash after this: "
        }
        Menu { label: "Insert", open, anchor: Anchor::Caret, items, keep_selection: true, keys }
        Badge { text: "Inserted: {picked}" }
    }
}

#[component]
pub fn Tooltips() -> Element {
    let mut clicks = use_signal(|| 0u32);
    rsx! {
        Ground {
            Block { title: "Icon buttons have one: hover, or reach them with Tab",
                IconButton { label: "Rename", icon: RENAME, onclick: move |_| clicks += 1 }
                IconButton { label: "Duplicate", tooltip: "Duplicate with all its tasks", icon: COPY, onclick: move |_| clicks += 1 }
                IconButton { label: "Move", icon: MOVE, onclick: move |_| clicks += 1 }
            }
            Block { title: "A reason shows on a tap as well",
                Button { look: Look::Outline, disabled: true, reason: "Only the owner can share it", "Share" }
            }
            Block { title: "On any content, on each side",
                for (side, label) in SIDES {
                    Tooltip { key: "{label}", text: "Changed yesterday by an agent", side, Badge { text: "{label}" } }
                }
            }
            Block { title: "Near the edges",
                Edges {
                    for label in ["Start", "Center", "End"] {
                        Tooltip { key: "{label}", text: "A long text that needs more than one line to say what it has to say",
                            Button { look: Look::Outline, size: Size::Small, "{label}" }
                        }
                    }
                }
            }
            output { class: "dxc-hidden", role: "status", "Clicks: {clicks}" }
        }
    }
}
