use std::time::Duration;

use dioxus::prelude::*;
use dioxus_sdk_time::sleep;

use super::field::{RawField, attr, use_wiring};
use crate::dom::{Axis, NodeRef, use_node_ref};

/// What the track of a [`Slider`] shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SliderTrack {
    /// Filled up to the value.
    #[default]
    Fill,
    /// All hues of `oklch`, for a value from 0 to 360.
    Hue,
    /// A gradient between CSS colours.
    Colours(Vec<String>),
}

/// How long after the pointer let go the change may still come.
const CHANGE_FOLLOWS: Duration = Duration::from_millis(60);

/// A value in a range where the place matters more than the number.
///
/// `on_input` follows the pointer, `on_change` comes once it lets go, and after each key. With
/// only `on_change` the slider shows the way in between by itself. Arrow keys go one step,
/// Page Up and Page Down further, Home and End to the ends. While the user moves it, a new
/// `value` waits, so an owner that ticks does not take the thumb away.
#[component]
pub fn Slider(
    /// Names it outside of a [`Field`](super::Field).
    #[props(default)]
    label: Option<String>,
    value: f64,
    #[props(default = 0.0)] min: f64,
    #[props(default = 100.0)] max: f64,
    #[props(default = 1.0)] step: f64,
    #[props(default)] on_input: Option<Callback<f64>>,
    #[props(default)] on_change: Option<Callback<f64>>,
    /// Loaded so far, in the unit of the value. Shown behind the value.
    #[props(default)]
    buffered: Option<f64>,
    /// How to say a value, such as "1:04".
    #[props(default)]
    text: Option<Callback<f64, String>>,
    /// Shows the value above the thumb while it moves or has the focus.
    #[props(default)]
    bubble: bool,
    #[props(default)] track: SliderTrack,
    /// Vertical: the greater value is above. It fills the height of its container.
    #[props(default = Axis::Horizontal)]
    axis: Axis,
    #[props(default)] disabled: bool,
    #[props(default)] node: Option<NodeRef>,
) -> Element {
    let own_node = use_node_ref();
    let node = node.unwrap_or(own_node);
    let wiring = use_wiring(label, disabled, false);
    let read_only = wiring.read_only;
    // Where the thumb is until the owner has the value.
    let mut moving = use_signal(|| None::<f64>);
    let mut inputs = use_hook(|| CopyValue::new(0_u32));
    let shown = moving().unwrap_or(value);
    let said = text.map(|text| text.call(shown));

    let input = use_callback(move |raw: String| {
        if let Ok(next) = raw.parse::<f64>() {
            inputs += 1;
            moving.set(Some(next));
            if read_only {
                // Only assistive technology gets here. The page shows the value again once it
                // has drawn this one.
                spawn(async move {
                    sleep(Duration::from_millis(1)).await;
                    moving.set(None);
                });
                return;
            }
            if let Some(on_input) = on_input {
                on_input.call(next);
            }
        }
    });
    let change = use_callback(move |raw: String| {
        if read_only {
            return;
        }
        moving.set(None);
        if let (Some(on_change), Ok(next)) = (on_change, raw.parse::<f64>()) {
            on_change.call(next);
        }
    });

    // A browser tells no change if the thumb came back to where it was. It tells one right after
    // this, so this waits for it.
    let let_go = use_callback(move |()| {
        let now = *inputs.peek();
        if moving.peek().is_some() {
            spawn(async move {
                sleep(CHANGE_FOLLOWS).await;
                if *inputs.peek() == now && moving.peek().is_some() {
                    moving.set(None);
                }
            });
        }
    });
    let onkeydown = use_callback(move |event: KeyboardEvent| {
        if read_only && event.key() != Key::Tab {
            event.prevent_default();
        }
    });

    let off = wiring.disabled.then_some("true");
    let vertical = axis == Axis::Vertical;
    let attributes = vec![
        attr("min", min.to_string()),
        attr("max", max.to_string()),
        attr("step", step.to_string()),
        attr("aria-valuetext", said.clone()),
        attr("aria-orientation", vertical.then_some("vertical")),
        // `readonly` means nothing for this input.
        attr("aria-readonly", read_only.then_some("true")),
    ];
    let part = |value: f64| {
        let part = (value - min) / (max - min);
        if part.is_finite() {
            part.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let mut style = format!("--r-value: {};", part(shown));
    if let Some(buffered) = buffered {
        style += &format!("--r-buffered: {};", part(buffered));
    }
    if let SliderTrack::Colours(colours) = &track {
        let to = if vertical { "to top" } else { "to right" };
        style += &format!("--r-track: linear-gradient({to}, {});", colours.join(", "));
    }
    rsx! {
        div {
            class: "dxc-slider",
            "data-vertical": vertical.then_some("true"),
            "data-disabled": off,
            "data-readonly": read_only.then_some("true"),
            "data-track": match track { SliderTrack::Fill => "fill", SliderTrack::Hue => "hue", SliderTrack::Colours(_) => "colours" },
            style,
            onpointerup: move |_| let_go.call(()),
            onpointercancel: move |_| let_go.call(()),
            onfocusout: move |_| let_go.call(()),
            div { class: "dxc-slider-track",
                if buffered.is_some() { div { class: "dxc-slider-buffered" } }
                if track == SliderTrack::Fill { div { class: "dxc-slider-fill" } }
            }
            RawField {
                class: "dxc-range", kind: "range", value: shown.to_string(), wiring, node, attributes,
                on_input: input, on_change: change, onkeydown,
            }
            if bubble {
                output { class: "dxc-slider-bubble", aria_hidden: "true", {said.unwrap_or_else(|| shown.to_string())} }
            }
        }
    }
}
