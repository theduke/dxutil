use dioxus::prelude::*;

use super::Tone;

/// How far something has come.
#[component]
pub fn Progress(
    /// Names it for assistive technology.
    label: String,
    /// From 0 to 1; `None` while nobody can tell.
    value: Option<f64>,
    #[props(default = Tone::Accent)] tone: Tone,
    /// What to say instead of the per cent, such as "12 of 40 files".
    #[props(default)]
    text: Option<String>,
) -> Element {
    let percent = value.map(|value| (value.clamp(0.0, 1.0) * 100.0).round());
    rsx! {
        div {
            class: "dxc-progress",
            role: "progressbar",
            aria_label: label,
            aria_valuemin: "0",
            aria_valuemax: "100",
            aria_valuenow: percent.map(|percent| percent.to_string()),
            aria_valuetext: text,
            "data-tone": tone.name(),
            "data-unknown": percent.is_none().then_some("true"),
            style: percent.map(|percent| format!("--p-value: {percent}%")),
            div { class: "dxc-progress-bar" }
        }
    }
}
