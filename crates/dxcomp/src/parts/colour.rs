use dioxus::prelude::*;
use dxutil::id::use_unique_id;
use palette::{FromColor, Hsl, Srgb};

use super::field::{Input, InputKind, Unlabelled, use_wiring};
use super::{Popover, Size, Slider, SliderTrack};
use crate::dom::use_node_ref;

/// A colour as `#rrggbb` or, with transparency, `#rrggbbaa`: a sample that opens sliders, and the code as text.
#[component]
pub fn ColorField(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    /// `#rrggbb`, `#rrggbbaa` or `#rgb`. Anything else counts as no colour.
    value: String,
    /// Each complete colour, also while a slider moves. The sliders keep the transparency.
    on_change: Callback<String>,
    /// Name and code of colours to offer.
    #[props(default)]
    samples: Vec<(String, String)>,
    #[props(default)] size: Size,
    #[props(default)] disabled: bool,
) -> Element {
    let mut open = use_signal(|| false);
    let node = use_node_ref();
    let button = use_unique_id("dxc-colour");
    let wiring = use_wiring(label.clone(), disabled, false);
    let disabled = wiring.disabled;
    let read_only = wiring.read_only;
    // Also of sliders that were open before.
    let on_change = use_callback(move |next: String| {
        if !disabled && !read_only {
            on_change.call(next);
        }
    });
    let name = match &wiring.label {
        Some(label) => format!("{label}: choose a colour"),
        None => "Choose a colour".into(),
    };
    // The label of the field, then its own.
    let labelledby = wiring.labelledby.map(|label| format!("{label} {button}"));
    // A code that is not complete, with the value at that moment.
    let mut draft = use_signal(|| None::<(String, String)>);
    let shown = draft()
        .filter(|(text, before)| *before == value || code(text).as_ref() == Some(&value))
        .map_or_else(|| value.clone(), |(text, _)| text);
    let colour = code(&value);
    let before = value.clone();
    rsx! {
        div { class: "dxc-colour", "data-size": size.name(),
            Popover {
                label: "Colour", open, width: 264.0,
                trigger: rsx! {
                    button {
                        class: "dxc-colour-button",
                        r#type: "button",
                        id: button,
                        aria_label: name,
                        aria_labelledby: labelledby,
                        aria_haspopup: "dialog",
                        aria_expanded: open().to_string(),
                        disabled,
                        aria_disabled: read_only.then_some("true"),
                        style: colour.as_ref().map(|colour| format!("--c: {colour}")),
                        onmounted: move |event| node.set(event),
                        onfocus: move |_| node.note_focus(),
                        onblur: move |_| node.note_blur(),
                        onclick: move |_| if !read_only { open.toggle() },
                    }
                },
                Unlabelled { Mixer { value: colour.unwrap_or_else(|| "#808080".into()), samples, on_change } }
            }
            Input {
                label, value: shown, kind: InputKind::Code, size, disabled, placeholder: "#rrggbb", max_length: 9,
                on_input: move |text: String| {
                    if let Some(next) = code(&text) && next != before {
                        on_change.call(next);
                    }
                    draft.set(Some((text, before.clone())));
                },
                on_change: move |_| draft.set(None),
            }
        }
    }
}

/// `#rrggbb` or `#rrggbbaa` for a complete code, with or without `#`.
fn code(text: &str) -> Option<String> {
    let digits = text.trim().trim_start_matches('#').to_lowercase();
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        3 => Some(
            digits
                .chars()
                .flat_map(|c| [c, c])
                .fold("#".into(), |mut text: String, c| {
                    text.push(c);
                    text
                }),
        ),
        6 | 8 => Some(format!("#{digits}")),
        _ => None,
    }
}

/// Hue in degrees, saturation and lightness in per cent, and the two digits of the
/// transparency, which the sliders do not change.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mix {
    hue: f64,
    saturation: f64,
    lightness: f64,
    alpha: Option<u8>,
}

impl Mix {
    fn from_code(text: &str) -> Self {
        let (colour, alpha) = match text.len() {
            9 => text.split_at_checked(7).unwrap_or((text, "")),
            _ => (text, ""),
        };
        let colour: Srgb<u8> = colour.parse().unwrap_or_default();
        let colour = Hsl::from_color(colour.into_format::<f64>());
        Self {
            hue: colour.hue.into_positive_degrees().round(),
            saturation: (colour.saturation * 100.0).round(),
            lightness: (colour.lightness * 100.0).round(),
            alpha: u8::from_str_radix(alpha, 16).ok(),
        }
    }

    fn code(self) -> String {
        let colour = Hsl::new(self.hue, self.saturation / 100.0, self.lightness / 100.0);
        let alpha = self.alpha.map(|alpha| format!("{alpha:02x}"));
        format!(
            "#{:x}{}",
            Srgb::from_color(colour).into_format::<u8>(),
            alpha.unwrap_or_default()
        )
    }

    fn css(self) -> String {
        format!("hsl({} {}% {}%)", self.hue, self.saturation, self.lightness)
    }
}

#[component]
fn Mixer(value: String, samples: Vec<(String, String)>, on_change: Callback<String>) -> Element {
    // A grey has no hue and black no saturation, so the place of the sliders is kept apart.
    let first = value.clone();
    let mut kept = use_signal(move || (Mix::from_code(&first), first));
    let (mix, of) = kept();
    let mix = if of == value {
        mix
    } else {
        Mix::from_code(&value)
    };
    let send = use_callback(move |mix: Mix| {
        let next = mix.code();
        kept.set((mix, next.clone()));
        on_change.call(next);
    });
    let pick = move |code: String| on_change.call(code);
    let with = |saturation, lightness| {
        Mix {
            saturation,
            lightness,
            ..mix
        }
        .css()
    };
    rsx! {
        div { class: "dxc-mixer",
            span { class: "dxc-mixer-name", aria_hidden: "true", "Hue" }
            Slider {
                label: "Hue", value: mix.hue, max: 360.0,
                // The hues of `hsl` are other ones than those of `SliderTrack::Hue`.
                track: SliderTrack::Colours((0..=6).map(|step| format!("hsl({} 100% 50%)", step * 60)).collect()),
                on_input: move |hue| send.call(Mix { hue, ..mix }),
            }
            span { class: "dxc-mixer-name", aria_hidden: "true", "Strength" }
            Slider {
                label: "Strength", value: mix.saturation,
                track: SliderTrack::Colours(vec![with(0.0, mix.lightness), with(100.0, mix.lightness)]),
                on_input: move |saturation| send.call(Mix { saturation, ..mix }),
            }
            span { class: "dxc-mixer-name", aria_hidden: "true", "Lightness" }
            Slider {
                label: "Lightness", value: mix.lightness,
                track: SliderTrack::Colours(vec![with(mix.saturation, 0.0), with(mix.saturation, 50.0), with(mix.saturation, 100.0)]),
                on_input: move |lightness| send.call(Mix { lightness, ..mix }),
            }
        }
        if !samples.is_empty() {
            div { class: "dxc-samples", role: "group", aria_label: "Suggestions",
                for (name, sample) in samples {
                    button {
                        key: "{name}",
                        class: "dxc-sample",
                        r#type: "button",
                        aria_label: name,
                        aria_pressed: (code(&sample).as_ref() == Some(&value)).to_string(),
                        style: "--c: {sample}",
                        onclick: move |_| if let Some(sample) = code(&sample) { pick(sample) },
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_completed_and_survive_the_sliders() {
        for (text, expected) in [
            ("#1A73e8", Some("#1a73e8")),
            ("fa0", Some("#ffaa00")),
            ("#11223380", Some("#11223380")),
            ("#12345", None),
            ("#ggg", None),
            ("", None),
        ] {
            assert_eq!(code(text).as_deref(), expected, "{text}");
        }
        for text in [
            "#000000",
            "#ffffff",
            "#808080",
            "#ff0000",
            "#0000ff",
            "#80808080",
        ] {
            assert_eq!(Mix::from_code(text).code(), text);
        }
    }
}
