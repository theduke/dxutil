use dioxus::prelude::*;

use super::{Hue, Icon, IconSlot, Tone};

/// A short word about a thing: its state with a [`Tone`], or its category with a [`Hue`].
///
/// The token `--dx-pill` decides whether the colour is a soft ground (1) or a dot (0).
#[component]
pub fn Badge(
    text: String,
    #[props(default)] tone: Tone,
    /// Takes the place of `tone`.
    #[props(default)]
    hue: Option<Hue>,
    /// Takes the place of the dot.
    #[props(default)]
    icon: Option<Icon>,
) -> Element {
    rsx! {
        span {
            class: "dxc-badge",
            "data-tone": hue.is_none().then(|| tone.name()),
            "data-hue": hue.map(Hue::name),
            if let Some(icon) = icon {
                IconSlot { icon }
            } else {
                span { class: "dxc-badge-dot" }
            }
            span { class: "dxc-badge-text", "{text}" }
        }
    }
}

/// A number, with digits of equal width. Any tone but `Neutral` gets a filled ground, for
/// numbers that ask for attention.
#[component]
pub fn Count(
    value: usize,
    /// A larger value is shown as this number and a plus.
    #[props(default)]
    max: Option<usize>,
    #[props(default)] tone: Tone,
    /// What is counted, for assistive technology: "unread" for "3 unread".
    #[props(default)]
    label: Option<String>,
) -> Element {
    let text = count_text(value, max);
    rsx! {
        span { class: "dxc-count", "data-tone": tone.name(),
            "{text}"
            if let Some(label) = label {
                span { class: "dxc-hidden", " {label}" }
            }
        }
    }
}

pub(super) fn count_text(value: usize, max: Option<usize>) -> String {
    match max {
        Some(max) if value > max => grouped(max) + "+",
        _ => grouped(value),
    }
}

/// Groups of three digits: 1204 as "1,204".
fn grouped(value: usize) -> String {
    let digits = value.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
