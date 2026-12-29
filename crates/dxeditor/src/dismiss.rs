use dioxus::prelude::*;

/// A context for hosts in which Escape closes what opened last, such as a dialog around an
/// editor: a hook that takes part in their order while its signal is true, and calls back when it
/// is the turn of the editor. The menus of the editors below it use it. Without one they only
/// hear the key when nothing around them has taken it.
///
/// ```
/// # use dioxus::prelude::*;
/// # fn use_layer(_open: ReadSignal<bool>, _dismiss: Callback<()>) {}
/// # fn Host() -> Element {
/// use_context_provider(|| dxeditor::DismissLayer(use_layer));
/// # rsx! {}
/// # }
/// ```
#[derive(Clone, Copy)]
pub struct DismissLayer(pub fn(ReadSignal<bool>, Callback<()>));
