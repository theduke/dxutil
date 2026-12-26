//! Stories of the fields and other small inputs of `dxcomp::parts`.
use dioxus::prelude::*;
use dioxus_icons::lucide::{
    Activity, AtSign, FileText, GitBranch, Info, Paperclip, SquareTerminal,
};
use dxcomp::dom::Axis;
use dxcomp::parts::*;

use super::core::{Block, Ground};

/// Parts below each other in the whole width.
#[component]
fn Stack(title: String, children: Element) -> Element {
    rsx! { Block { title, div { class: "core-stack", {children} } } }
}

/// Text and number fields.
#[component]
pub fn Fields() -> Element {
    let mut name = use_signal(|| "Garden".to_string());
    let mut query = use_signal(|| "seeds".to_string());
    let mut notes = use_signal(|| "Water the beans.\nOrder more soil.".to_string());
    let mut password = use_signal(|| "correct horse".to_string());
    let mut token = use_signal(|| "sk-live-1234".to_string());
    let mut key = use_signal(|| "line one\nline two\nline three".to_string());
    let mut branch = use_signal(|| "feature/fields".to_string());
    let mut size = use_signal(|| Some(20.0));
    let mut ratio = use_signal(|| None);
    let mut copies = use_signal(|| 3_i64);
    let mut time = use_signal(|| time::Time::from_hms(8, 30, 0).ok());
    let number = |value: Option<f64>| value.map_or("none".to_string(), |value| value.to_string());
    let at = time().map_or("no time".to_string(), |time| {
        format!("{:02}:{:02}", time.hour(), time.minute())
    });
    let mut model = use_signal(String::new);
    let error = name()
        .trim()
        .is_empty()
        .then(|| "Give the collection a name.".to_string());
    rsx! {
        Ground {
            Stack { title: "Text",
                div { class: "core-fields",
                    Field { label: "Name", hint: "Everyone in the scope sees it.", required: true, error,
                        Input { value: name(), on_input: move |text| name.set(text) }
                    }
                    Field { label: "Search notes",
                        Input { value: query(), on_input: move |text| query.set(text), kind: InputKind::Search, placeholder: "Title or text" }
                    }
                    Field { label: "Branch", hint: "Without corrections.",
                        Input { value: branch(), on_input: move |text| branch.set(text), kind: InputKind::Code, icon: Icon(|| rsx! { GitBranch {} }) }
                    }
                    Field { label: "Model", inherited: "From the workspace",
                        on_reset: move |()| model.set(String::new()),
                        Input { value: model(), on_input: move |text| model.set(text), placeholder: "Opus" }
                    }
                    Field { label: "Notes",
                        TextArea { value: notes(), on_input: move |text| notes.set(text), rows: 2, max_rows: 6 }
                    }
                    Field { label: "Email",  error: "That does not look like an address.",
                        Input { value: "ada at example", on_input: |_| {}, kind: InputKind::Email, icon: Icon(|| rsx! { AtSign {} }), read_only: true }
                    }
                }
            }
            Stack { title: "Secrets",
                div { class: "core-fields",
                    Field { label: "Password",
                        PasswordInput { value: password(), on_input: move |text| password.set(text) }
                    }
                    Field { label: "Access token", hint: "No password manager offers to store it.",
                        PasswordInput { value: token(), on_input: move |text| token.set(text), autofill: Autofill::Off }
                    }
                    Field { label: "Private key",
                        TextArea { value: key(), on_input: move |text| key.set(text), secret: true, code: true }
                    }
                }
            }
            Stack { title: "Numbers and time",
                div { class: "core-fields",
                    Field { label: "Largest file", hint: "From 1 to 500, in steps of 5 with the arrow keys.",
                        NumberInput { value: size(), on_change: move |next| size.set(next), min: 1.0, max: 500.0, step: 5.0, unit: "MB", whole: true }
                    }
                    Field { label: "Ratio", hint: "1,5 is one and a half.",
                        NumberInput { value: ratio(), on_change: move |next| ratio.set(next), step: 0.1, placeholder: "None" }
                    }
                    Field { label: "Copies",
                        Stepper { value: copies(), on_change: move |next| copies.set(next), min: 1, max: 9 }
                    }
                    Field { label: "Every day at",
                        TimeInput { value: time(), on_change: move |next| time.set(next) }
                    }
                }
                output { class: "core-text", "data-testid": "numbers",
                    "{number(size())} MB, ratio {number(ratio())}, {copies} copies, at {at}"
                }
            }
            Stack { title: "Sizes, disabled, beside the label",
                for size in [Size::Small, Size::Default, Size::Field, Size::Large] {
                    div { class: "core-row",
                        div { class: "core-short", Input { label: "Text", value: name(), on_input: move |text| name.set(text), size, unit: "beds" } }
                        div { class: "core-short", Input { label: "Text, disabled", value: name(), on_input: |_| {}, size, disabled: true } }
                        Button { size, "Save" }
                    }
                }
                Field { label: "Beside", hint: "Above on a phone.", beside: true,
                    Input { value: name(), on_input: move |text| name.set(text) }
                }
            }
        }
    }
}

/// Check boxes, radio buttons and switches.
#[component]
pub fn Choices() -> Element {
    let mut rows = use_signal(|| [true, false, false]);
    let mut who = use_signal(|| Some("team"));
    let mut plan = use_signal(|| None::<&str>);
    let mut sync = use_signal(|| true);
    let mut slow = use_signal(|| false);
    let mut pending = use_signal(|| false);
    let all = rows().iter().all(|row| *row);
    let some = rows().iter().any(|row| *row);
    rsx! {
        Ground {
            Stack { title: "Check boxes",
                Checkbox { label: "All days", checked: all, mixed: some && !all, on_change: move |next| rows.set([next; 3]) }
                for (index, day) in ["Monday", "Tuesday", "Wednesday"].into_iter().enumerate() {
                    div { key: "{day}", class: "core-indent",
                        Checkbox { label: day, checked: rows()[index], on_change: move |next| rows.write()[index] = next }
                    }
                }
                Checkbox {
                    label: "Send a summary", hint: "Once a week, only if something has changed.", checked: false, disabled: true, on_change: |_| {},
                }
                Checkbox { label: "Without text", bare: true, checked: true, on_change: |_| {} }
            }
            Stack { title: "Radio buttons",
                Field { label: "Who can see it", hint: "You can change it later.",
                    RadioGroup {
                        value: who(),
                        options: vec![
                            Choice::new("me", "Only me"),
                            Choice::new("team", "The team").hint("Everyone with access to this scope, also those who join later."),
                            Choice::new("all", "Everyone").hint("Sharing is off for this scope.").disabled(true),
                        ],
                        on_change: move |next| who.set(Some(next)),
                    }
                }
                Field { label: "Plan", required: true, error: plan().is_none().then(|| "Pick one.".to_string()),
                    RadioGroup {
                        value: plan(), row: true,
                        options: vec![Choice::new("free", "Free"), Choice::new("pro", "Pro"), Choice::new("max", "Max")],
                        on_change: move |next| plan.set(Some(next)),
                    }
                }
            }
            Stack { title: "Switches",
                Switch { label: "Sync in the background", checked: sync(), on_change: move |next| sync.set(next) }
                Switch {
                    label: "Slow to change", hint: "The server answers after a second.", checked: slow(), pending: pending(),
                    on_change: move |next| {
                        spawn(async move {
                            pending.set(true);
                            dioxus_sdk_time::sleep(std::time::Duration::from_secs(1)).await;
                            slow.set(next);
                            pending.set(false);
                        });
                    },
                }
                Switch { label: "Not for you", checked: true, disabled: true, on_change: |_| {} }
            }
        }
    }
}

fn clock(seconds: f64) -> String {
    let seconds = seconds as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Sliders and progress.
#[component]
pub fn Sliders() -> Element {
    let mut place = use_signal(|| 64.0);
    let mut stored = use_signal(|| 64.0);
    let mut done = use_signal(|| 40.0);
    let mut hue = use_signal(|| 85.0);
    let mut volume = use_signal(|| 0.7);
    let say = use_callback(clock);
    rsx! {
        Ground {
            Stack { title: "Buffered, with the value above the thumb",
                Slider {
                    label: "Position", value: place(), max: 240.0, buffered: 150.0, text: say, bubble: true,
                    on_input: move |next| place.set(next), on_change: move |next| stored.set(next),
                }
                output { class: "core-text", "data-testid": "place", "At {clock(place())}, stored {clock(stored())}" }
                Button { look: Look::Outline, onclick: move |_| place.set(60.0), "Skip to 1:00" }
            }
            Stack { title: "In a field, told only at the end",
                Field { label: "Progress", hint: "{done()} %",
                    Slider { value: done(), step: 5.0, bubble: true, on_change: move |next| done.set(next) }
                }
            }
            Stack { title: "Colours",
                Slider { label: "Tint colour", value: hue(), max: 360.0, track: SliderTrack::Hue, on_input: move |next| hue.set(next) }
                Slider {
                    label: "Strength", value: hue(), max: 360.0, on_input: move |next| hue.set(next),
                    track: SliderTrack::Colours(vec!["#ddd".into(), format!("hsl({} 90% 45%)", hue())]),
                }
            }
            Stack { title: "Vertical, and disabled",
                div { class: "core-row core-tall",
                    Slider { label: "Volume", value: volume(), max: 1.0, step: 0.05, axis: Axis::Vertical, bubble: true, on_input: move |next| volume.set(next) }
                    Slider { label: "Bass", value: 0.3, max: 1.0, step: 0.05, axis: Axis::Vertical, buffered: 0.6, on_input: |_| {} }
                }
                Slider { label: "Disabled", value: 30.0, disabled: true }
            }
            Stack { title: "Progress",
                Progress { label: "Upload", value: done() / 100.0 }
                Progress { label: "Backup", value: 0.8, tone: Tone::Warning, text: "8 of 10 files" }
                Progress { label: "Indexing", value: None }
            }
        }
    }
}

const TEXT: Icon = Icon(|| rsx! { FileText {} });
const TERMINAL: Icon = Icon(|| rsx! { SquareTerminal {} });
const BRANCH: Icon = Icon(|| rsx! { GitBranch {} });
const ACTIVITY: Icon = Icon(|| rsx! { Activity {} });
const INFO: Icon = Icon(|| rsx! { Info {} });

/// Tabs and pages.
#[component]
pub fn TabsStory() -> Element {
    let mut open = use_signal(|| "notes");
    let mut pane = use_signal(|| "changes");
    let mut page = use_signal(|| 5_usize);
    rsx! {
        Ground {
            Stack { title: "Views of one thing",
                Tabs {
                    label: "Project", id: "project", value: open(), on_change: move |next| open.set(next),
                    tabs: vec![
                        Tab::new("notes", "Notes").count(12),
                        Tab::new("files", "Files").count(1204),
                        Tab::new("members", "Members"),
                        Tab::new("costs", "Costs").blocked("Only owners see the costs."),
                        Tab::new("history", "History"),
                    ],
                }
                TabPanel { tabs: "project", focusable: true, p { class: "core-text", "The view {open()}." } }
            }
            Stack { title: "Icons, in a narrow pane",
                div { class: "core-narrow",
                    Tabs {
                        label: "Thread", id: "thread", value: pane(), look: TabLook::Icons, size: Size::Small, on_change: move |next| pane.set(next),
                        tabs: vec![
                            Tab::new("changes", "Changes").icon(BRANCH).count(4),
                            Tab::new("files", "Files").icon(TEXT),
                            Tab::new("terminal", "Terminal").icon(TERMINAL).blocked("The machine is offline."),
                            Tab::new("trace", "Trace").icon(ACTIVITY).count(120),
                            Tab::new("details", "Details").icon(INFO),
                        ],
                    }
                    TabPanel { tabs: "thread", p { class: "core-text", "The pane {pane()}." } }
                }
            }
            Stack { title: "More than there is room for, as links",
                div { class: "core-narrow",
                    Tabs {
                        label: "Settings", id: "settings", value: 2,
                        tabs: ["General", "Appearance", "Members", "Shortcuts", "Notifications", "Servers"]
                            .into_iter()
                            .enumerate()
                            .map(|(index, name)| Tab::new(index, name).to("https://example.com"))
                            .collect::<Vec<_>>(),
                    }
                }
            }
            Stack { title: "Pages",
                Pager { label: "Pages of the log", page: page(), pages: 1204, on_page: move |next| page.set(next) }
                div { class: "core-narrow", Pager { label: "Pages in a pane", page: page(), pages: 1204, on_page: move |next| page.set(next) } }
            }
        }
    }
}

/// Files and colours.
#[component]
pub fn FilesStory() -> Element {
    let mut files = use_signal(Vec::<String>::new);
    let mut refused = use_signal(|| None::<String>);
    let mut touched = use_signal(|| 0_u32);
    let mut colour = use_signal(|| "#2f6bb8".to_string());
    let rules = FileRules {
        accept: vec![".csv".into(), "image/*".into()],
        max_bytes: Some(5 << 20),
        multiple: true,
    };
    let take = use_callback(move |list: Vec<dioxus::html::FileData>| {
        files.write().extend(list.iter().map(|file| file.name()));
    });
    rsx! {
        Ground {
            Stack { title: "Drop, or choose",
                DropZone { label: "Drop images or tables here, or choose them", hint: "CSV and pictures, up to 5 MB each", rules: rules.clone(), on_files: take }
                DropZone { label: "Add a file", slim: true, rules: rules.clone(), on_files: take }
                DropZone { label: "Nothing can be added here", slim: true, disabled: true, on_files: take }
                div { class: "core-row",
                    FileButton { label: "Attach", icon: Icon(|| rsx! { Paperclip {} }), rules: rules.clone(), on_files: take, on_refuse: move |reason| refused.set(Some(reason)) }
                    if let Some(reason) = refused() { span { class: "core-text", "{reason}" } }
                }
                output { class: "core-text", "data-testid": "files", {if files().is_empty() { "No files yet.".into() } else { files().join(", ") }} }
            }
            Stack { title: "Read only: they show their value and take nothing",
                div { class: "core-fields",
                    Field { label: "Volume", read_only: true,
                        Slider { value: 30.0, on_input: move |_| touched += 1, on_change: move |_| touched += 1 }
                    }
                    Field { label: "Tint", read_only: true,
                        ColorField { value: "#3f7d4e", on_change: move |_| touched += 1 }
                    }
                    Field { label: "Picture", read_only: true,
                        DropZone { label: "Drop a picture", slim: true, on_files: move |_| touched += 1 }
                    }
                    Field { label: "Copies", read_only: true,
                        Stepper { value: 3, on_change: move |_| touched += 1 }
                    }
                    Field { label: "Backups", read_only: true,
                        Switch { label: "Every night", checked: true, on_change: move |_| touched += 1 }
                    }
                    Field { label: "Plan", read_only: true,
                        RadioGroup {
                            value: Some(1), options: vec![Choice::new(1, "Small"), Choice::new(2, "Large")],
                            on_change: move |_| touched += 1,
                        }
                    }
                }
                output { class: "core-text", "data-testid": "touched", "Changes: {touched}" }
            }
            Stack { title: "Over a whole list",
                DropZone { label: "Add to the list", rules, on_files: take,
                    div { class: "core-clip",
                        for row in 1..=6 { div { key: "{row}", class: "core-clip-row", "Row {row}" } }
                    }
                }
            }
            Stack { title: "Colour",
                Field { label: "Accent", hint: "Links, selection and the main action.",
                    ColorField {
                        value: colour(), on_change: move |next| colour.set(next),
                        samples: [("Red", "#c0392b"), ("Moss", "#3f7d4e"), ("Fjord", "#0b7a99"), ("Blue", "#2f6bb8"), ("Plum", "#8e44a0")]
                            .map(|(name, code)| (name.to_string(), code.to_string())).to_vec(),
                    }
                }
                ColorField { label: "No colour", value: "", on_change: |_| {}, size: Size::Small }
            }
        }
    }
}
