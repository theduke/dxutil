//! Stories of `dxcomp::parts`, the core parts on the token contract.
use dioxus::prelude::*;
use dioxus_icons::lucide::{
    Archive, ArrowUpRight, ChevronDown, Ellipsis, LayoutGrid, List, PanelLeft, Pin, Plus, Search,
    SquareKanban, Star, Table, Trash2, Workflow,
};
use dxcomp::dom::use_node_ref;
use dxcomp::parts::{
    Badge, Button, ButtonKind, Count, Hue, Icon, IconButton, Look, Segment, Segmented, Size, Tone,
};

const LOOKS: [(Look, &str); 6] = [
    (Look::Primary, "Create task"),
    (Look::Outline, "Edit"),
    (Look::Ghost, "Cancel"),
    (Look::Soft, "Ask an agent"),
    (Look::Danger, "Delete note"),
    (Look::DangerGhost, "Delete"),
];
const SIZES: [(Size, &str); 4] = [
    (Size::Small, "Small, 26"),
    (Size::Default, "Default, 32"),
    (Size::Field, "Field, 36"),
    (Size::Large, "Large, 44"),
];
const PLUS: Icon = Icon(|| rsx! { Plus {} });
const DOWN: Icon = Icon(|| rsx! { ChevronDown {} });
const TRASH: Icon = Icon(|| rsx! { Trash2 {} });
const OUT: Icon = Icon(|| rsx! { ArrowUpRight {} });
const SEARCH: Icon = Icon(|| rsx! { Search {} });
const PIN: Icon = Icon(|| rsx! { Pin {} });
const MORE: Icon = Icon(|| rsx! { Ellipsis {} });
const PANEL: Icon = Icon(|| rsx! { PanelLeft {} });

#[derive(Clone, Copy, PartialEq)]
enum Level {
    Quiet,
    Balanced,
    Vivid,
}

/// The ground of a story, with a choice of the colour level.
#[component]
pub(super) fn Ground(children: Element) -> Element {
    let mut level = use_signal(|| Level::Balanced);
    let name = match level() {
        Level::Quiet => "quiet",
        Level::Balanced => "balanced",
        Level::Vivid => "vivid",
    };
    rsx! {
        div { class: "{dxcomp::parts::THEME_SCOPE} core-ground", "data-colour": name,
            Block { title: "Colour level",
                Segmented {
                    label: "Colour level",
                    value: level(),
                    options: vec![
                        Segment::new(Level::Quiet, "Quiet"),
                        Segment::new(Level::Balanced, "Balanced"),
                        Segment::new(Level::Vivid, "Vivid"),
                    ],
                    size: Size::Small,
                    on_change: move |next| level.set(next),
                }
            }
            {children}
        }
    }
}

#[component]
pub(super) fn Block(title: String, children: Element) -> Element {
    rsx! {
        section { class: "core-block",
            h3 { "{title}" }
            div { class: "core-row", {children} }
        }
    }
}

#[component]
pub fn Buttons() -> Element {
    let mut clicks = use_signal(|| 0u32);
    let mut sent = use_signal(|| 0u32);
    let mut saving = use_signal(|| false);
    let mut watching = use_signal(|| false);
    let target = use_node_ref();
    let count = move |_| clicks += 1;
    rsx! {
        Ground {
            for (size, name) in SIZES {
                Block { key: "{name}", title: name,
                    for (look, label) in LOOKS {
                        Button { key: "{label}", look, size, onclick: count, "{label}" }
                    }
                }
            }
            for force in ["hover", "active", "focus"] {
                Block { key: "{force}", title: "Shown as {force}",
                    for (look, label) in LOOKS {
                        span { key: "{label}", "data-force": force, Button { look, onclick: count, "{label}" } }
                    }
                }
            }
            Block { title: "Icons",
                Button { look: Look::Primary, icon: PLUS, onclick: count, "New" }
                Button { icon: SEARCH, onclick: count, "Find" }
                Button { end_icon: DOWN, onclick: count, "Sort by date" }
                Button { look: Look::DangerGhost, icon: TRASH, onclick: count, "Delete" }
                Button { size: Size::Small, icon: PLUS, end_icon: DOWN, onclick: count, "Add" }
            }
            Block { title: "Pending keeps the width and the focus",
                Button { look: Look::Primary, pending: saving(), onclick: move |_| { clicks += 1; saving.set(true); }, "Save changes" }
                Button { icon: PLUS, pending: saving(), onclick: count, "Add to list" }
                Button { look: Look::Danger, pending: saving(), onclick: count, "Delete note" }
                Button { look: Look::Ghost, onclick: move |_| saving.toggle(), if saving() { "Finish" } else { "Start" } }
            }
            Block { title: "Toggle",
                Button { pressed: watching(), onclick: move |_| watching.toggle(), "Watching" }
                Button { look: Look::Ghost, pressed: watching(), icon: PIN, onclick: move |_| watching.toggle(), "Pinned" }
                Button { look: Look::Soft, pressed: watching(), onclick: move |_| watching.toggle(), "Highlighted" }
            }
            Block { title: "Disabled, without and with a reason",
                for (look, label) in LOOKS {
                    Button { key: "{label}", look, disabled: true, onclick: count, "{label}" }
                }
                Button { disabled: true, reason: "You can only read this scope", onclick: count, "Share" }
            }
            Block { title: "Links",
                Button { to: NavigationTarget::from("/?story=core-badge"), onclick: count, "Badges" }
                Button { to: NavigationTarget::from("/?story=core-badge"), new_tab: true, end_icon: OUT, "Badges in a new tab" }
                Button { look: Look::Ghost, to: NavigationTarget::from("https://dioxuslabs.com"), new_tab: true, end_icon: OUT, "Dioxus" }
                Button { to: NavigationTarget::from("/?story=core-badge"), disabled: true, "Not for you" }
            }
            Block { title: "In a form, and focus by code",
                form { onsubmit: move |event| { event.prevent_default(); sent += 1; },
                    Button { kind: ButtonKind::Submit, look: Look::Primary, node: target, "Send" }
                }
                Button { look: Look::Ghost, onclick: move |_| async move { target.focus().await }, "Focus Send" }
            }
            Block { title: "Full width, and a label that does not fit",
                div { class: "core-narrow",
                    Button { look: Look::Primary, wide: true, onclick: count, "Continue" }
                    Button { wide: true, icon: PLUS, onclick: count, "Add the results of the winter salinity survey to this document" }
                }
            }
            p { class: "state-line", role: "status", "Clicks: {clicks}, sent: {sent}" }
        }
    }
}

#[component]
pub fn IconButtons() -> Element {
    let mut open = use_signal(|| true);
    let mut clicks = use_signal(|| 0u32);
    let count = move |_| clicks += 1;
    rsx! {
        Ground {
            for (size, name) in SIZES {
                Block { key: "{name}", title: name,
                    for (look, label) in LOOKS {
                        IconButton { key: "{label}", look, size, icon: if matches!(look, Look::Danger | Look::DangerGhost) { TRASH } else { PLUS }, label, onclick: count }
                    }
                }
            }
            Block { title: "Toggle",
                IconButton { label: "Sidebar", icon: PANEL, pressed: open(), tooltip: "Sidebar  [", onclick: move |_| open.toggle() }
                IconButton { label: "Pinned", icon: PIN, look: Look::Outline, pressed: open(), onclick: move |_| open.toggle() }
            }
            Block { title: "Pending, disabled, disabled with a reason, link",
                IconButton { label: "Refresh", icon: SEARCH, pending: true, onclick: count }
                IconButton { label: "Delete", icon: TRASH, look: Look::DangerGhost, disabled: true, onclick: count }
                IconButton { label: "Delete", icon: TRASH, look: Look::Outline, disabled: true, reason: "Only the owner can delete this", onclick: count }
                IconButton { label: "Open the badges", icon: OUT, to: NavigationTarget::from("/?story=core-badge") }
            }
            Block { title: "In a row",
                div { class: "core-toolbar",
                    span { "Winter salinity survey" }
                    IconButton { label: "Search", icon: SEARCH, onclick: count }
                    IconButton { label: "New", icon: PLUS, onclick: count }
                    IconButton { label: "More", icon: MORE, onclick: count }
                }
            }
            p { class: "state-line", role: "status", "Clicks: {clicks}, sidebar: {open}" }
        }
    }
}

#[component]
pub fn Badges() -> Element {
    let tones = [
        (Tone::Neutral, "Draft"),
        (Tone::Accent, "Working"),
        (Tone::Ok, "Done"),
        (Tone::Warning, "Needs you"),
        (Tone::Danger, "Failed"),
    ];
    rsx! {
        Ground {
            Block { title: "Tones",
                for (tone, text) in tones { Badge { key: "{text}", tone, text } }
            }
            Block { title: "Hues",
                for hue in Hue::ALL { Badge { key: "{hue:?}", hue, text: "{hue:?}" } }
            }
            Block { title: "With an icon",
                Badge { tone: Tone::Ok, icon: Icon(|| rsx! { Star {} }), text: "Favourite" }
                Badge { icon: Icon(|| rsx! { Archive {} }), text: "Archived" }
                Badge { hue: Hue::Purple, icon: Icon(|| rsx! { Workflow {} }), text: "Workflow" }
            }
            Block { title: "A text that does not fit",
                div { class: "core-narrow", Badge { hue: Hue::Teal, text: "Oceanography, long term measurements and calibration" } }
            }
            Block { title: "On other grounds",
                for ground in ["side", "raised", "fill-active"] {
                    div { key: "{ground}", class: "core-swatch", style: "background: var(--dx-{ground_token(ground)})",
                        for (tone, text) in tones { Badge { key: "{text}", tone, text } }
                        Badge { hue: Hue::Amber, text: "Amber" }
                        Count { value: 1204 }
                    }
                }
            }
            Block { title: "Count",
                for value in [0, 9, 128, 1204] { Count { key: "{value}", value } }
                Count { value: 5000, max: 999 }
            }
            Block { title: "Count that asks for attention",
                for (tone, name) in tones { Count { key: "{name}", tone, value: 3, label: "unread" } }
                Count { tone: Tone::Warning, value: 128, max: 99, label: "waiting" }
            }
        }
    }
}

fn ground_token(ground: &str) -> &str {
    match ground {
        "side" => "surface-side",
        "raised" => "surface-raised",
        other => other,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Display {
    Cards,
    List,
    Table,
    Board,
    Graph,
    Gallery,
}

/// A small window with an optional line at `x`.
fn layout(x: Option<u32>) -> Element {
    rsx! {
        svg { view_box: "0 0 64 40", fill: "none", stroke: "currentColor", stroke_width: "2",
            rect { x: "1", y: "1", width: "62", height: "38", rx: "5" }
            if let Some(x) = x { path { d: "M{x} 1v38" } }
        }
    }
}

#[component]
pub fn SegmentedStory() -> Element {
    let mut display = use_signal(|| Display::Table);
    let mut locked = use_signal(|| false);
    let set = move |next| {
        if !locked() {
            display.set(next);
        }
    };
    let all = [
        (Display::Cards, Icon(|| rsx! { LayoutGrid {} })),
        (Display::List, Icon(|| rsx! { List {} })),
        (Display::Table, Icon(|| rsx! { Table {} })),
        (Display::Board, Icon(|| rsx! { SquareKanban {} })),
        (Display::Graph, Icon(|| rsx! { Workflow {} })),
        (Display::Gallery, Icon(|| rsx! { Star {} })),
    ];
    let options = move |count: usize| -> Vec<Segment<Display>> {
        all.into_iter()
            .take(count)
            .map(|(value, icon)| Segment::new(value, format!("{value:?}")).icon(icon))
            .collect()
    };
    let text = |count: usize| -> Vec<Segment<Display>> {
        all.into_iter()
            .take(count)
            .map(|(value, _)| Segment::new(value, format!("{value:?}")))
            .collect()
    };
    rsx! {
        Ground {
            for (size, name) in SIZES {
                Block { key: "{name}", title: name,
                    Segmented { label: "Display, {name}", value: display(), options: options(3), size, on_change: set }
                }
            }
            Block { title: "Icons only", Segmented { label: "Icons", value: display(), options: options(6), icon_only: true, on_change: set } }
            Block { title: "Two options", Segmented { label: "Two", value: display(), options: text(2), on_change: set } }
            Block { title: "Six options, scrolls when narrow", Segmented { label: "Six", value: display(), options: options(6), on_change: set } }
            Block { title: "A second line, and pictures",
                Segmented {
                    label: "Details", value: display(), on_change: set,
                    options: vec![
                        Segment::new(Display::Cards, "Quiet").detail("Only text"),
                        Segment::new(Display::List, "Balanced").detail("Soft grounds"),
                        Segment::new(Display::Table, "Vivid").detail("Filled icons"),
                    ],
                }
                Segmented {
                    label: "Layout", value: display(), on_change: set,
                    options: vec![
                        Segment::new(Display::Cards, "Whole").picture(Icon(|| layout(None))),
                        Segment::new(Display::Table, "Beside").picture(Icon(|| layout(Some(38)))),
                        Segment::new(Display::Graph, "Far").picture(Icon(|| layout(Some(50)))).blocked("The window is too narrow."),
                    ],
                }
            }
            Block { title: "Counts, one option disabled",
                Segmented {
                    label: "Counts", value: display(), on_change: set,
                    options: vec![
                        Segment::new(Display::Cards, "Open").count(12),
                        Segment::new(Display::List, "Waiting").count(0),
                        Segment::new(Display::Board, "Blocked").disabled(true),
                        Segment::new(Display::Table, "Done").count(1204),
                    ],
                }
            }
            Block { title: "Full width", Segmented { label: "Wide", value: display(), options: text(3), wide: true, on_change: set } }
            Block { title: "Links",
                Segmented {
                    label: "Stories", value: 1,
                    options: vec![
                        Segment::new(0, "Badges").to("/?story=core-badge"),
                        Segment::new(1, "Segmented").to("/?story=core-segmented"),
                        Segment::new(2, "Buttons").to("/?story=core-button"),
                    ],
                }
            }
            Block { title: "The caller may refuse",
                Button { pressed: locked(), onclick: move |_| locked.toggle(), "Locked" }
            }
            p { class: "state-line", role: "status", "Display: {display():?}" }
        }
    }
}
