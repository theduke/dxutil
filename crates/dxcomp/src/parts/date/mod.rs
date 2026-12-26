//! A date: typed in the notation of the device, or picked in a calendar.
use dioxus::prelude::*;
use dioxus_icons::lucide::{Calendar as CalendarIcon, ChevronLeft, ChevronRight, X};
use dxutil::time::now_ms;
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time, Weekday};

mod model;

use super::field::{RawField, TimeInput, Unlabelled, attr, use_wiring};
use super::{Anchor, Button, Floating, Icon, IconButton, Look, Size, TabEnd};
use crate::dom::{NodeRef, use_node_ref};

/// A date that is chosen with one press, such as "In a week".
#[derive(Clone, Debug, PartialEq)]
pub struct DatePreset {
    pub label: String,
    /// `None` empties the field.
    pub date: Option<Date>,
}

impl DatePreset {
    pub fn new(label: impl Into<String>, date: impl Into<Option<Date>>) -> Self {
        Self {
            label: label.into(),
            date: date.into(),
        }
    }
}

/// Today in UTC, for an owner who does not know the zone of the user.
fn utc_today() -> Date {
    OffsetDateTime::from_unix_timestamp((now_ms() / 1000.0) as i64)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
        .date()
}

/// The days of one month.
///
/// Arrow keys go through the days, Page Up and Page Down through the months, with Shift through
/// the years; Enter picks.
#[component]
pub fn Calendar(
    /// Names it for assistive technology.
    label: String,
    value: Option<Date>,
    on_pick: Callback<Date>,
    /// Marked, and where it starts without a value. Without it, today in UTC.
    #[props(default)]
    today: Option<Date>,
    #[props(default)] min: Option<Date>,
    #[props(default)] max: Option<Date>,
    /// The other end of a range; the days between are marked.
    #[props(default)]
    range_with: Option<Date>,
    #[props(default = Weekday::Monday)] week_start: Weekday,
    #[props(default)] autofocus: bool,
) -> Element {
    let today = today.unwrap_or_else(utc_today);
    let clamp = move |day: Date| {
        let day = min.map_or(day, |min| day.max(min));
        max.map_or(day, |max| day.min(max))
    };
    let mut at = use_signal(|| clamp(value.unwrap_or(today)));
    // A value from elsewhere, for example typed, shows its month.
    let mut known = use_hook(|| CopyValue::new(value));
    use_effect(use_reactive!(|value| {
        if known.replace(value) != value
            && let Some(value) = value
        {
            at.set(value);
        }
    }));
    let mut to_focus = use_hook(|| CopyValue::new(autofocus));
    let month = at();
    let days = model::weeks(month, week_start);
    let allowed =
        move |day: Date| min.is_none_or(|min| day >= min) && max.is_none_or(|max| day <= max);
    let range = value.zip(range_with).map(|(a, b)| (a.min(b), a.max(b)));
    let onkeydown = move |event: KeyboardEvent| {
        let modifiers = event.modifiers();
        if modifiers.intersects(Modifiers::CONTROL | Modifiers::META | Modifiers::ALT) {
            return;
        }
        let from = *at.peek();
        if let Some(next) = model::go(from, &event.key(), modifiers, week_start) {
            event.prevent_default();
            event.stop_propagation();
            to_focus.set(true);
            at.set(clamp(next));
        }
    };
    let turn = move |months: i32| {
        let from = *at.peek();
        at.set(clamp(model::add_months(from, months)));
    };
    let same_month = |day: Date| (day.year(), day.month()) == (month.year(), month.month());
    let first = month.replace_day(1).unwrap_or(month);
    let has_before = min.is_none_or(|min| min < first);
    let has_after = max.is_none_or(|max| max >= model::add_months(first, 1));
    let mut turn_back = turn;
    let mut turn_on = turn;
    rsx! {
        div { class: "dxc-calendar", role: "group", aria_label: label,
            div { class: "dxc-calendar-head",
                span { class: "dxc-calendar-title", aria_live: "polite", "{month.month()} {month.year()}" }
                IconButton {
                    label: "Previous month", icon: Icon(|| rsx! { ChevronLeft {} }), size: Size::Small,
                    disabled: !has_before, onclick: move |_| turn_back(-1),
                }
                IconButton {
                    label: "Next month", icon: Icon(|| rsx! { ChevronRight {} }), size: Size::Small,
                    disabled: !has_after, onclick: move |_| turn_on(1),
                }
            }
            div { class: "dxc-calendar-grid", role: "grid", onkeydown,
                div { class: "dxc-calendar-week", role: "row",
                    for day in model::weekdays(week_start) {
                        span { key: "{day}", class: "dxc-calendar-weekday", role: "columnheader", aria_label: "{day}", {day.to_string().chars().take(2).collect::<String>()} }
                    }
                }
                for week in days.chunks(7) {
                    div { key: "{week[0]}", class: "dxc-calendar-week", role: "row",
                        for day in week.iter().copied() {
                            Day {
                                key: "{day}",
                                day,
                                picked: value == Some(day) || range_with == Some(day),
                                between: range.is_some_and(|(from, to)| day > from && day < to),
                                today: day == today,
                                other: !same_month(day),
                                enabled: allowed(day),
                                active: day == month,
                                to_focus,
                                on_pick: move |day| {
                                    at.set(day);
                                    on_pick.call(day);
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Day(
    day: Date,
    picked: bool,
    between: bool,
    today: bool,
    other: bool,
    enabled: bool,
    /// The one that the Tab key reaches.
    active: bool,
    to_focus: CopyValue<bool>,
    on_pick: Callback<Date>,
) -> Element {
    let node = use_node_ref();
    use_effect(use_reactive!(|active| {
        if active && node.is_mounted() && to_focus.replace(false) {
            spawn(async move { node.focus().await });
        }
    }));
    rsx! {
        button {
            class: "dxc-calendar-day",
            r#type: "button",
            role: "gridcell",
            tabindex: if active { "0" } else { "-1" },
            disabled: !enabled,
            aria_label: "{day.weekday()}, {day.day()} {day.month()} {day.year()}",
            aria_selected: picked.to_string(),
            aria_current: today.then_some("date"),
            "data-other": other.then_some("true"),
            "data-between": between.then_some("true"),
            onmounted: move |event| node.set(event),
            onfocus: move |_| node.note_focus(),
            onblur: move |_| node.note_blur(),
            onclick: move |_| on_pick.call(day),
            "{day.day()}"
        }
    }
}

/// A date, typed or picked.
#[component]
pub fn DatePicker(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    value: Option<Date>,
    /// `None` also while only a part of the date is filled in.
    on_change: Callback<Option<Date>>,
    #[props(default)] min: Option<Date>,
    #[props(default)] max: Option<Date>,
    /// Without it, today in UTC.
    #[props(default)]
    today: Option<Date>,
    /// Beside the calendar.
    #[props(default)]
    presets: Vec<DatePreset>,
    /// Shows a button that empties it.
    #[props(default)]
    clearable: bool,
    #[props(default = Weekday::Monday)] week_start: Weekday,
    #[props(default)] size: Size,
    #[props(default)] disabled: bool,
    #[props(default)] read_only: bool,
    #[props(default)] node: Option<NodeRef>,
) -> Element {
    let own_node = use_node_ref();
    let node = node.unwrap_or(own_node);
    let frame = use_node_ref();
    let mut open = use_signal(|| false);
    let wiring = use_wiring(label.clone(), disabled, read_only);
    let fixed = wiring.disabled || wiring.read_only;
    // While a date is typed the field has parts that no date can show. They stay.
    let mut partial = use_signal(|| false);
    let on_input = use_callback(move |text: String| {
        let date = model::parse(&text);
        partial.set(date.is_none());
        on_change.call(date);
    });
    let close = use_callback(move |()| open.set(false));
    let on_pick = use_callback(move |date: Option<Date>| {
        open.set(false);
        on_change.call(date);
    });
    let name = label.unwrap_or_else(|| "Date".into());
    let outside = value.is_some_and(|value| {
        min.is_some_and(|min| value < min) || max.is_some_and(|max| value > max)
    });
    let mut wiring = wiring;
    wiring.invalid |= outside;
    let attributes = vec![
        attr("min", min.map(model::show)),
        attr(
            "max",
            max.map(model::show).unwrap_or_else(|| "9999-12-31".into()),
        ),
        attr(
            "data-empty",
            (value.is_none() && !partial()).then_some("true"),
        ),
    ];
    rsx! {
        div {
            class: "dxc-input",
            "data-date": "true",
            "data-narrow": "true",
            "data-size": size.name(),
            "data-invalid": wiring.invalid.then_some("true"),
            "data-disabled": wiring.disabled.then_some("true"),
            "data-read-only": wiring.read_only.then_some("true"),
            onmounted: move |event| frame.set(event),
            RawField {
                class: "dxc-text", kind: "date", value: value.map(model::show).unwrap_or_default(), wiring: wiring.clone(), node, attributes, on_input,
                onkeydown: move |event: KeyboardEvent| {
                    if event.key() == Key::ArrowDown && event.modifiers() == Modifiers::ALT && !fixed {
                        event.prevent_default();
                        open.set(true);
                    }
                },
            }
            if clearable && value.is_some() && !fixed {
                IconButton { label: "Clear", icon: Icon(|| rsx! { X {} }), size: Size::Small, onclick: move |_| on_change.call(None) }
            }
            IconButton {
                label: "Choose in a calendar", icon: Icon(|| rsx! { CalendarIcon {} }), size: Size::Small,
                disabled: fixed, popup: super::Popup::dialog(open()), onclick: move |_| open.toggle(),
            }
        }
        if open() {
            Floating {
                anchor: Anchor::Node(frame), label: name.clone(), gap: 4.0, tab_end: TabEnd::Around, on_close: close,
                div { class: "dxc-sheet-title", aria_hidden: "true", "{name}" }
                div { class: "dxc-date-panel",
                    if !presets.is_empty() {
                        div { class: "dxc-date-presets",
                            for (index, preset) in presets.into_iter().enumerate() {
                                Button {
                                    key: "{index}", size: Size::Small, look: Look::Ghost, pressed: preset.date == value,
                                    onclick: move |_| on_pick.call(preset.date), "{preset.label}"
                                }
                            }
                        }
                    }
                    Calendar { label: name, value, today, min, max, week_start, autofocus: true, on_pick: move |date| on_pick.call(Some(date)) }
                }
            }
        }
    }
}

/// A date and a time of the day, on the clock of the zone it names.
#[component]
pub fn DateTimePicker(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    value: Option<PrimitiveDateTime>,
    on_change: Callback<Option<PrimitiveDateTime>>,
    /// Shown after the time, such as "Vienna, UTC+1".
    #[props(default)]
    zone: Option<String>,
    /// The time that a date gets when there is none yet.
    #[props(default = Time::from_hms(9, 0, 0).unwrap_or(Time::MIDNIGHT))]
    usual_time: Time,
    #[props(default)] seconds: bool,
    #[props(default)] min: Option<Date>,
    #[props(default)] max: Option<Date>,
    #[props(default)] today: Option<Date>,
    #[props(default)] presets: Vec<DatePreset>,
    #[props(default)] clearable: bool,
    #[props(default = Weekday::Monday)] week_start: Weekday,
    #[props(default)] size: Size,
    #[props(default)] disabled: bool,
    #[props(default)] read_only: bool,
) -> Element {
    let wiring = use_wiring(label, disabled, read_only);
    // One half may be there before the other.
    let mut time = use_signal(|| None::<Time>);
    let mut date = use_signal(|| None::<Date>);
    let shown_date = value.map(PrimitiveDateTime::date).or(date());
    let shown_time = value.map(PrimitiveDateTime::time).or(time());
    let on_date = use_callback(move |next: Option<Date>| {
        date.set(next);
        if let Some(value) = value {
            time.set(Some(value.time()));
        }
        let at = value.map(PrimitiveDateTime::time).or(*time.peek());
        on_change.call(next.map(|next| PrimitiveDateTime::new(next, at.unwrap_or(usual_time))));
    });
    let on_time = use_callback(move |next: Option<Time>| {
        time.set(next);
        if let Some(value) = value {
            date.set(Some(value.date()));
        }
        let day = value.map(PrimitiveDateTime::date).or(*date.peek());
        on_change.call(
            day.zip(next)
                .map(|(day, next)| PrimitiveDateTime::new(day, next)),
        );
    });
    let (disabled, read_only) = (wiring.disabled, wiring.read_only);
    rsx! {
        div {
            class: "dxc-datetime",
            role: "group",
            id: wiring.id,
            aria_label: wiring.label,
            aria_labelledby: wiring.labelledby,
            aria_describedby: wiring.describedby,
            "data-invalid": wiring.invalid.then_some("true"),
            Unlabelled {
                DatePicker { label: "Date", value: shown_date, on_change: on_date, min, max, today, presets, clearable, week_start, size, disabled, read_only }
                TimeInput { label: "Time", value: shown_time, on_change: on_time, seconds, size, disabled, read_only }
            }
            if let Some(zone) = zone { span { class: "dxc-datetime-zone", "{zone}" } }
        }
    }
}
