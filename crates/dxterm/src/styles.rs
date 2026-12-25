use dioxus::prelude::*;

/// The styles of the components of this crate.
pub const CSS: &str = include_str!("terminal.css");

/// A context for hosts that load [`CSS`] themselves, for instance once and in a cascade layer.
/// Components below it add no `style` elements of their own.
#[derive(Clone, Copy, Debug)]
pub struct HostStyles;

/// The styles of a component, unless the host has loaded it.
#[component]
pub(crate) fn Style() -> Element {
    let host = use_hook(|| try_consume_context::<HostStyles>().is_some());
    rsx! {
        if !host {
            style { dangerous_inner_html: CSS }
        }
    }
}
