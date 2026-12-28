use dioxus::prelude::*;
use dioxus_icons::lucide::{Minus, Plus};
use time::Time;

use super::raw::{RawField, attr};
use super::text::Frame;
use super::{Problem, use_wiring};
use crate::dom::{NodeRef, use_node_ref};
use crate::parts::{Icon, IconButton, Size};
use dxutil::id::use_unique_id;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Range {
    min: Option<f64>,
    max: Option<f64>,
    step: f64,
}

impl Range {
    fn clamp(self, value: f64) -> f64 {
        let value = self.max.map_or(value, |max| value.min(max));
        self.min.map_or(value, |min| value.max(min))
    }

    /// `steps` further, on a multiple of the step, without the noise of floating point.
    fn step(self, value: Option<f64>, steps: f64) -> f64 {
        let Some(value) = value else {
            return self.clamp(0.0);
        };
        let base = self.min.unwrap_or(0.0);
        let place = (value - base) / self.step;
        let place = if steps > 0.0 {
            (place + 1e-9).floor() + steps
        } else {
            (place - 1e-9).ceil() + steps
        };
        self.clamp(((base + place * self.step) * 1e9).round() / 1e9)
    }
}

/// Reads a number as people write it. `Ok(None)` for an empty text.
///
/// One comma is a decimal sign, unless it may as well be a thousands sign.
fn parse(text: &str, whole: bool) -> Result<Option<f64>, ()> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let text = text.replace('−', "-");
    if text.is_empty() {
        return Ok(None);
    }
    let text = match text.split_once(',') {
        None => text,
        Some((before, after)) => {
            let digits = before.trim_start_matches('-');
            let thousands = after.len() == 3 && !digits.is_empty() && digits != "0";
            if thousands || text.contains('.') {
                return Err(());
            }
            format!("{before}.{after}")
        }
    };
    // `inf` and `1e5` are numbers for Rust.
    if text.chars().any(|c| !matches!(c, '0'..='9' | '.' | '-')) {
        return Err(());
    }
    let value: f64 = text.parse().map_err(|_| ())?;
    if whole && value.fract() != 0.0 {
        return Err(());
    }
    Ok(Some(value))
}

fn show(value: Option<f64>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

/// What is wrong with the text in the field, in words. `None` if its number can be taken.
fn problem(text: &str, whole: bool, range: Range) -> Option<String> {
    let Ok(value) = parse(text, whole) else {
        let words = if whole {
            "Enter a whole number."
        } else {
            "Enter a number."
        };
        return Some(words.to_owned());
    };
    let value = value?;
    let below = range.min.filter(|min| value < *min);
    let above = range.max.filter(|max| value > *max);
    below
        .map(|min| format!("At least {min}."))
        .or_else(|| above.map(|max| format!("At most {max}.")))
}

/// Text that does not have to look like the value, such as `1.` or `abc`.
#[derive(Clone, Debug, PartialEq)]
struct Draft {
    text: String,
    /// The value of the owner at that moment.
    before: Option<f64>,
}

impl Draft {
    /// Whether it is still newer than the value of the owner.
    fn holds(&self, value: Option<f64>, whole: bool) -> bool {
        self.before == value || parse(&self.text, whole).is_ok_and(|parsed| parsed == value)
    }
}

/// A number. The arrow keys go one step up and down, Page Up and Page Down ten.
///
/// `on_change` gets each number that is typed and allowed, and `None` for an empty field. A
/// number out of range moves into it when the user leaves the field; a text that is no number
/// stays. As long as a text cannot be taken, the field says below it why.
#[component]
pub fn NumberInput(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    value: Option<f64>,
    on_change: Callback<Option<f64>>,
    #[props(default)] min: Option<f64>,
    #[props(default)] max: Option<f64>,
    #[props(default = 1.0)] step: f64,
    /// Allows no fractions.
    #[props(default)]
    whole: bool,
    /// Short text after the value, such as "MB".
    #[props(default)]
    unit: Option<String>,
    #[props(default)] placeholder: Option<String>,
    #[props(default)] size: Size,
    #[props(default)] disabled: bool,
    #[props(default)] read_only: bool,
    #[props(default)] autofocus: bool,
    #[props(default)] node: Option<NodeRef>,
) -> Element {
    rsx! {
        Number {
            label, value, on_change, range: Range { min, max, step }, whole, unit, placeholder, size,
            disabled, read_only, autofocus, node,
        }
    }
}

#[component]
fn Number(
    label: Option<String>,
    value: Option<f64>,
    on_change: Callback<Option<f64>>,
    range: Range,
    whole: bool,
    unit: Option<String>,
    placeholder: Option<String>,
    size: Size,
    disabled: bool,
    read_only: bool,
    #[props(default)] autofocus: bool,
    node: Option<NodeRef>,
    /// With a button on both sides.
    #[props(default)]
    buttons: bool,
) -> Element {
    let own_node = use_node_ref();
    let node = node.unwrap_or(own_node);
    let mut draft = use_signal(|| None::<Draft>);
    let mut wiring = use_wiring(label, disabled, read_only);
    let fixed = wiring.disabled || wiring.read_only;

    let text = draft()
        .filter(|draft| draft.holds(value, whole))
        .map(|draft| draft.text);
    let problem = text.as_deref().and_then(|text| problem(text, whole, range));
    let problem_id = use_unique_id("dxc-number-problem");
    if problem.is_some() {
        wiring.invalid = true;
        let others = wiring.describedby.take();
        let all = [Some(problem_id.clone()), others];
        wiring.describedby = Some(all.into_iter().flatten().collect::<Vec<_>>().join(" "));
    }
    let text = text.unwrap_or_else(|| show(value));

    let on_input = use_callback(move |text: String| {
        if let Ok(next) = parse(&text, whole)
            && next.is_none_or(|next| range.clamp(next) == next)
            && next != value
        {
            on_change.call(next);
        }
        draft.set(Some(Draft {
            text,
            before: value,
        }));
    });
    let leave = use_callback(move |()| {
        let Some(last) = draft.peek().clone() else {
            return;
        };
        if let Ok(next) = parse(&last.text, whole) {
            draft.set(None);
            let next = next.map(|next| range.clamp(next));
            if last.holds(value, whole) && next != value {
                on_change.call(next);
            }
        }
    });
    let go = use_callback(move |steps: f64| {
        if fixed {
            return;
        }
        // From what is in the field, also if that was not allowed.
        let from = draft
            .peek()
            .as_ref()
            .and_then(|draft| parse(&draft.text, whole).ok().flatten())
            .or(value);
        let next = Some(range.step(from, steps));
        draft.set(None);
        if next != value {
            on_change.call(next);
        }
    });
    let onkeydown = use_callback(move |event: KeyboardEvent| {
        let steps = match event.key() {
            Key::ArrowUp => 1.0,
            Key::ArrowDown => -1.0,
            Key::PageUp => 10.0,
            Key::PageDown => -10.0,
            // No `preventDefault`: Enter also sends the form.
            Key::Enter => return leave.call(()),
            _ => return,
        };
        if event.modifiers().is_empty() {
            event.prevent_default();
            go.call(steps);
        }
    });

    let signed = range.min.is_none_or(|min| min < 0.0);
    let attributes = vec![
        attr("placeholder", placeholder),
        attr("role", "spinbutton"),
        attr("autocomplete", "off"),
        // Some keyboards for numbers have no minus.
        attr(
            "inputmode",
            match (signed, whole) {
                (true, _) => "text",
                (false, true) => "numeric",
                (false, false) => "decimal",
            },
        ),
        attr("aria-valuenow", value.map(|value| value.to_string())),
        attr("aria-valuemin", range.min.map(|min| min.to_string())),
        attr("aria-valuemax", range.max.map(|max| max.to_string())),
        attr(
            "aria-valuetext",
            unit.as_ref()
                .and_then(|unit| value.map(|value| format!("{value} {unit}"))),
        ),
    ];
    let less = !fixed && value.is_none_or(|value| range.min.is_none_or(|min| value > min));
    let more = !fixed && value.is_none_or(|value| range.max.is_none_or(|max| value < max));
    rsx! {
        div { class: "dxc-number",
            Frame { node, wiring: wiring.clone(), size, narrow: true,
                if buttons {
                    Step { label: "Less", icon: Icon(|| rsx! { Minus {} }), enabled: less, on_press: move |()| go.call(-1.0) }
                }
                RawField {
                    class: "dxc-text", kind: "text", value: text, wiring, node, autofocus, attributes,
                    on_input, onkeydown, onblur: leave,
                }
                if let Some(unit) = unit { span { class: "dxc-input-unit", "{unit}" } }
                if buttons {
                    Step { label: "More", icon: Icon(|| rsx! { Plus {} }), enabled: more, on_press: move |()| go.call(1.0) }
                }
            }
            Problem { id: problem_id, text: problem }
        }
    }
}

#[component]
fn Step(label: String, icon: Icon, enabled: bool, on_press: Callback<()>) -> Element {
    rsx! {
        // The keys of the field do the same, so there is no stop for the Tab key.
        span { class: "dxc-step",
            IconButton {
                label, icon, size: Size::Small, disabled: !enabled, tab_stop: false,
                onclick: move |event: MouseEvent| {
                    event.stop_propagation();
                    on_press.call(());
                },
            }
        }
    }
}

/// A small whole number between a button for less and one for more. It can be typed as well.
#[component]
pub fn Stepper(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    value: i64,
    on_change: Callback<i64>,
    #[props(default = 0)] min: i64,
    #[props(default)] max: Option<i64>,
    #[props(default)] unit: Option<String>,
    #[props(default)] size: Size,
    #[props(default)] disabled: bool,
    #[props(default)] read_only: bool,
    #[props(default)] node: Option<NodeRef>,
) -> Element {
    let range = Range {
        min: Some(min as f64),
        max: max.map(|max| max as f64),
        step: 1.0,
    };
    let on_change = use_callback(move |next: Option<f64>| {
        // Empty while somebody types another number.
        if let Some(next) = next {
            on_change.call(next as i64);
        }
    });
    rsx! {
        Number {
            label, value: Some(value as f64), on_change, range, whole: true, unit, size,
            disabled, read_only, node, buttons: true,
        }
    }
}

/// A time of the day, in the notation of the device.
#[component]
pub fn TimeInput(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    value: Option<Time>,
    /// `None` also while only a part of the time is filled in.
    on_change: Callback<Option<Time>>,
    #[props(default)] seconds: bool,
    #[props(default)] size: Size,
    #[props(default)] disabled: bool,
    #[props(default)] read_only: bool,
    #[props(default)] node: Option<NodeRef>,
) -> Element {
    let own_node = use_node_ref();
    let node = node.unwrap_or(own_node);
    let wiring = use_wiring(label, disabled, read_only);
    let on_input = use_callback(move |text: String| on_change.call(parse_time(&text)));
    rsx! {
        Frame { node, wiring: wiring.clone(), size, narrow: true,
            RawField {
                class: "dxc-text", kind: "time", value: value.map(|time| show_time(time, seconds)).unwrap_or_default(),
                wiring, node, attributes: vec![attr("step", seconds.then_some("1"))], on_input,
            }
        }
    }
}

fn show_time(time: Time, seconds: bool) -> String {
    let (hour, minute, second) = time.as_hms();
    if seconds {
        format!("{hour:02}:{minute:02}:{second:02}")
    } else {
        format!("{hour:02}:{minute:02}")
    }
}

fn parse_time(text: &str) -> Option<Time> {
    let mut parts = text.split(':').map(|part| part.parse::<u8>().ok());
    let time = Time::from_hms(
        parts.next()??,
        parts.next()??,
        parts.next().unwrap_or(Some(0))?,
    );
    time.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_people_write_them() {
        for (text, whole, expected) in [
            ("", false, Ok(None)),
            ("42", true, Ok(Some(42.0))),
            (" 1 204 ", true, Ok(Some(1204.0))),
            ("−3", true, Ok(Some(-3.0))),
            ("1.", false, Ok(Some(1.0))),
            ("1,5", false, Ok(Some(1.5))),
            ("0,125", false, Ok(Some(0.125))),
            ("1,204", false, Err(())),
            ("1,204.5", false, Err(())),
            ("1.5", true, Err(())),
            ("1e5", false, Err(())),
            ("inf", false, Err(())),
            ("-", false, Err(())),
        ] {
            assert_eq!(parse(text, whole), expected, "{text:?}");
        }
    }

    #[test]
    fn a_text_that_cannot_be_taken_has_a_reason() {
        let range = Range {
            min: Some(5.0),
            max: Some(60.0),
            step: 1.0,
        };
        for (text, whole, names) in [
            ("", true, None),
            ("5", true, None),
            ("7,5", false, None),
            ("7,5", true, Some("whole")),
            ("abc", false, Some("number")),
            ("4", true, Some("5")),
            ("61", true, Some("60")),
        ] {
            let found = problem(text, whole, range);
            assert_eq!(found.is_some(), names.is_some(), "{text:?} {found:?}");
            assert!(
                found
                    .unwrap_or_default()
                    .contains(names.unwrap_or_default())
            );
        }
    }

    #[test]
    fn steps_stay_on_the_grid_and_in_range() {
        let range = |min, max, step| Range { min, max, step };
        let tenth = range(Some(0.0), Some(1.0), 0.1);
        for (range, from, steps, expected) in [
            (tenth, Some(0.2), 1.0, 0.3),
            (tenth, Some(0.25), 1.0, 0.3),
            (tenth, Some(0.25), -1.0, 0.2),
            (tenth, Some(0.95), 10.0, 1.0),
            (range(Some(1.0), None, 5.0), Some(1.0), 1.0, 6.0),
            (range(None, None, 1.0), Some(-1.0), -1.0, -2.0),
            (range(Some(3.0), None, 1.0), None, 1.0, 3.0),
        ] {
            assert_eq!(
                range.step(from, steps),
                expected,
                "{range:?} {from:?} {steps}"
            );
        }
    }
}
