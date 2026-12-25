use dioxus::prelude::MountedData;
use web_sys::wasm_bindgen::JsCast;

/// Focus without scrolling the page. `false` if the element is not one of the browser's.
pub(super) fn focus_quietly(node: &MountedData) -> bool {
    let Some(element) = node
        .downcast::<web_sys::Element>()
        .and_then(|element| element.dyn_ref::<web_sys::HtmlElement>())
    else {
        return false;
    };
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    element.focus_with_options(&options).is_ok()
}
