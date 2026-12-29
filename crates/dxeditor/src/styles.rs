use dioxus::prelude::*;

pub(crate) const EDITOR: &str = include_str!("component.css");
/// How the blocks of a document look, below an element with the class `dx-doc`. The editor brings
/// it along. A page that only shows documents and draws the same elements mounts it itself.
pub const BLOCK_STYLES: &str = concat!(
    include_str!("profiles/widths.css"),
    include_str!("profiles/blocks.css")
);
/// For a text that is only read, whose elements are not those of the editor.
pub(crate) const READER: &str = concat!(
    include_str!("component.css"),
    include_str!("profiles/widths.css")
);
pub(crate) const BLOCKS: &str = concat!(
    include_str!("profiles/widths.css"),
    include_str!("profiles/blocks.css"),
    include_str!("profiles/chrome.css")
);
pub(crate) const COMPOSER: &str = concat!(
    include_str!("ui/float.css"),
    include_str!("profiles/composer.css")
);
#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub(crate) const SURFACES: &str = concat!(
    include_str!("ui/float.css"),
    include_str!("ui/surfaces.css")
);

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
