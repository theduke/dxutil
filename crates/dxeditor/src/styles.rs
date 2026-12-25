use dioxus::prelude::*;

pub(crate) const EDITOR: &str = include_str!("component.css");
pub(crate) const BLOCKS: &str = include_str!("profiles/block_document.css");
pub(crate) const COMPOSER: &str = include_str!("profiles/composer.css");
#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub(crate) const SURFACES: &str = include_str!("ui/surfaces.css");

/// A context for hosts with cascade layers: the components below it put their styles into this
/// layer. Each still brings only its own, for as long as it is mounted.
///
/// ```
/// # use dioxus::prelude::*;
/// # fn Host() -> Element {
/// use_context_provider(|| dxeditor::StyleLayer("legacy"));
/// # rsx! {}
/// # }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StyleLayer(pub &'static str);

/// The styles of a component.
#[component]
pub(crate) fn Style(css: &'static str) -> Element {
    let css = use_hook(|| match try_consume_context::<StyleLayer>() {
        Some(StyleLayer(layer)) => format!("@layer {layer} {{\n{css}\n}}"),
        None => css.to_owned(),
    });
    rsx! {
        style { dangerous_inner_html: css }
    }
}
