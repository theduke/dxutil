use dioxus::prelude::*;

/// The styles of the components of this crate.
const CSS: &str = include_str!("code.css");

/// A context for hosts with cascade layers: the components below it put their styles into this
/// layer. Each still brings only its own, for as long as it is mounted.
///
/// ```
/// # use dioxus::prelude::*;
/// # fn Host() -> Element {
/// use_context_provider(|| dxhighlight::StyleLayer("legacy"));
/// # rsx! {}
/// # }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StyleLayer(pub &'static str);

/// The styles of a component.
#[component]
pub(crate) fn Style() -> Element {
    let css = use_hook(|| match try_consume_context::<StyleLayer>() {
        Some(StyleLayer(layer)) => format!("@layer {layer} {{\n{CSS}\n}}"),
        None => CSS.to_owned(),
    });
    rsx! {
        style { dangerous_inner_html: css }
    }
}
