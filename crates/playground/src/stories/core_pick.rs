//! Stories of choosing out of a list, of dates, and of the hover card.
use std::time::Duration;

use dioxus::prelude::*;
use dioxus_icons::lucide::{Bot, Folder, Star};
use dioxus_sdk_time::sleep;
use dxcomp::parts::*;
use time::macros::date;

use super::core::{Block, Ground};

fn people() -> Vec<PickOption<u32>> {
    [
        ("Ada Lovelace", "Engine"),
        ("Grace Hopper", "Compilers"),
        ("Alan Kay", "Smalltalk"),
        ("Barbara Liskov", "Abstraction"),
        ("Edsger Dijkstra", "Paths"),
        ("Donald Knuth", "Letters"),
        ("Radia Perlman", "Bridges"),
        ("Tony Hoare", "Quicksort"),
        ("Frances Allen", "Optimizing"),
        ("Leslie Lamport", "Clocks"),
    ]
    .into_iter()
    .zip(0..)
    .map(|((name, detail), id)| PickOption::new(id, name).detail(detail))
    .collect()
}

/// Select, combobox, several choices, proposals.
#[component]
pub fn Picks() -> Element {
    let mut state = use_signal(|| Some("open"));
    let mut person = use_signal(|| None::<u32>);
    let mut model = use_signal(|| Some("opus"));
    let mut labels = use_signal(|| vec!["sea", "hot"]);
    let mut many = use_signal(|| None::<u32>);
    let mut town = use_signal(String::new);
    let states = vec![
        PickOption::new("open", "Open").hue(Hue::Blue),
        PickOption::new("busy", "In progress").hue(Hue::Amber),
        PickOption::new("done", "Done").hue(Hue::Green),
        PickOption::new("gone", "Archived").blocked("Only owners can archive"),
    ];
    let models = vec![
        PickOption::new("opus", "Opus")
            .group("Claude")
            .section("claude")
            .detail("For hard work")
            .icon(Icon(|| rsx! { Bot {} })),
        PickOption::new("haiku", "Haiku")
            .group("Claude")
            .section("claude")
            .detail("Quick")
            .icon(Icon(|| rsx! { Bot {} })),
        PickOption::new("local", "Local model")
            .group("This device")
            .section("own")
            .icon(Icon(|| rsx! { Folder {} })),
    ];
    let sections = vec![
        PickSection::new("claude", "Claude", Icon(|| rsx! { Bot {} })),
        PickSection::new("own", "This device", Icon(|| rsx! { Star {} })),
    ];
    let known = [
        ("sea", "Marine", Hue::Teal),
        ("hot", "Urgent", Hue::Red),
        ("old", "Archive", Hue::Slate),
    ]
    .map(|(id, name, hue)| PickOption::new(id, name).hue(hue));
    let towns = ["Vienna", "Venice", "Verona", "Valletta"]
        .map(|name| PickOption::new(name.to_string(), name));
    rsx! {
        Ground {
            Block { title: "In a form",
                div { class: "core-fields",
                    Field { label: "State", Select { value: state(), options: states.clone(), on_change: move |next| state.set(Some(next)) } }
                    Field { label: "Person", hint: "Has a search from nine on.",
                        Select { value: person(), options: people(), on_change: move |next| person.set(Some(next)), on_clear: move |()| person.set(None), placeholder: "Nobody" }
                    }
                    Field { label: "Labels", MultiSelect { values: labels(), options: known.to_vec(), on_change: move |next| labels.set(next), on_create: |_| {} } }
                    Field { label: "Town", SuggestInput { value: town(), on_input: move |next| town.set(next), options: towns.to_vec(), placeholder: "Any town" } }
                    Field { label: "Empty", error: "Choose one.", Select::<u32> { options: Vec::new(), on_change: |_| {} } }
                }
            }
            Block { title: "In a toolbar",
                Select { label: "State", value: state(), options: states, on_change: move |next| state.set(Some(next)), look: Look::Ghost }
                Combobox { label: "Model", value: model(), options: models, on_change: move |next| model.set(Some(next)), look: Look::Outline, sections, width: 380.0,
                    foot: rsx! { Button { look: Look::Ghost, size: Size::Small, "Manage models" } }
                }
            }
            Block { title: "5,000 options, and a slow server",
                div { class: "core-fields",
                    Field { label: "Number",
                        Combobox { value: many(), options: (0..5000).map(|number| PickOption::new(number, format!("Number {number}"))).collect::<Vec<_>>(), on_change: move |next| many.set(Some(next)) }
                    }
                    Slow {}
                }
            }
        }
    }
}

/// Every third search fails.
#[component]
fn Slow() -> Element {
    let mut value = use_signal(|| None::<u32>);
    let mut found = use_signal(Vec::new);
    let mut loading = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let mut turn = use_signal(|| 0);
    let search = use_callback(move |text: String| {
        turn += 1;
        let current = turn();
        loading.set(true);
        error.set(None);
        spawn(async move {
            sleep(Duration::from_millis(700)).await;
            if turn() != current {
                return;
            }
            loading.set(false);
            if current % 3 == 0 {
                error.set(Some("The server did not answer".into()));
            } else {
                let text = text.to_lowercase();
                found.set(
                    people()
                        .into_iter()
                        .filter(|person| person.label.to_lowercase().contains(&text))
                        .collect(),
                );
            }
        });
    });
    rsx! {
        Field { label: "From a server",
            Combobox {
                value: value(), options: found(), on_change: move |next| value.set(Some(next)),
                on_open: move |()| search.call(String::new()), on_search: search,
                loading: loading(), error: error(), on_retry: move |()| search.call(String::new()),
                on_create: |_| {}, create_label: "Invite",
            }
        }
    }
}

/// Dates and times.
#[component]
pub fn Dates() -> Element {
    let mut day = use_signal(|| Some(date!(2026 - 12 - 26)));
    let mut at = use_signal(|| None);
    let today = date!(2026 - 12 - 26);
    let presets = vec![
        DatePreset::new("Today", today),
        DatePreset::new("In a week", date!(2027 - 01 - 02)),
        DatePreset::new("No date", None),
    ];
    rsx! {
        Ground {
            Block { title: "In a form",
                div { class: "core-fields",
                    Field { label: "Due", DatePicker { value: day(), on_change: move |next| day.set(next), today, presets, clearable: true } }
                    Field { label: "Starts", hint: "On the clock of that place.",
                        DateTimePicker { value: at(), on_change: move |next| at.set(next), today, zone: "Europe/Vienna" }
                    }
                    Field { label: "This month only", DatePicker { value: day(), on_change: move |next| day.set(next), today, min: date!(2026 - 12 - 01), max: date!(2026 - 12 - 31) } }
                }
            }
            Block { title: "A range", Calendar { label: "Days", value: day(), range_with: date!(2026 - 12 - 18), today, on_pick: move |next| day.set(Some(next)) } }
        }
    }
}

/// A preview on hover or with Alt and the down key.
#[component]
pub fn Cards() -> Element {
    rsx! {
        Ground {
            Block { title: "Rest the pointer on it, or press Alt and the down key",
                HoverCard { label: "Grace Hopper", content: |()| rsx! { strong { "Grace Hopper" } p { class: "core-text", "Wrote the first compiler." } },
                    Button { look: Look::Ghost, "Grace Hopper" }
                }
            }
        }
    }
}
