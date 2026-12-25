use dioxus::prelude::*;

pub(crate) const EDITOR: &str = include_str!("component.css");
pub(crate) const BLOCKS: &str = include_str!("profiles/block_document.css");
pub(crate) const COMPOSER: &str = include_str!("profiles/composer.css");
#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub(crate) const SURFACES: &str = include_str!("ui/surfaces.css");

/// The styles of all components of this crate.
pub const CSS: &str = concat!(
    include_str!("component.css"),
    "\n",
    include_str!("profiles/block_document.css"),
    "\n",
    include_str!("profiles/composer.css"),
    "\n",
    include_str!("ui/surfaces.css"),
);

/// A context for hosts that load [`CSS`] themselves, for instance once and in a cascade layer.
/// Components below it add no `style` elements of their own.
#[derive(Clone, Copy, Debug)]
pub struct HostStyles;

/// The sheet of a component, unless the host has loaded it.
#[component]
pub(crate) fn Style(css: &'static str) -> Element {
    let host = use_hook(|| try_consume_context::<HostStyles>().is_some());
    rsx! {
        if !host {
            style { dangerous_inner_html: css }
        }
    }
}
