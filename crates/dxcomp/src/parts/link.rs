//! Links that look like a control.
//!
//! The router's `Link` does not tell its handler about a click with a modifier key, which
//! applications use to open a target beside the current one.
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use dioxus::router::try_router;

/// The address for `href`, so that the browser's own ways to open a link work.
pub(crate) fn href(to: &NavigationTarget) -> String {
    match to {
        NavigationTarget::Internal(path) => {
            let prefix = try_router().and_then(|router| router.prefix());
            prefix.unwrap_or_default() + path
        }
        NavigationTarget::External(address) => address.clone(),
    }
}

/// Handles a click on a link: first the caller, who may call `prevent_default`, then the
/// router for a plain click on an internal target. Everything else is left to the browser, also
/// a link that opens a tab of its own.
pub(crate) fn follow(
    event: MouseEvent,
    to: &NavigationTarget,
    new_tab: bool,
    onclick: Option<EventHandler<MouseEvent>>,
) {
    if let Some(onclick) = onclick {
        onclick.call(event.clone());
    }
    let plain =
        event.modifiers().is_empty() && event.trigger_button() == Some(MouseButton::Primary);
    if !event.default_action_enabled() || !plain || new_tab {
        return;
    }
    if let (NavigationTarget::Internal(_), Some(router)) = (to, try_router()) {
        event.prevent_default();
        router.push(to.clone());
    }
}

/// Opens a target without a click on its link, for a key.
pub(crate) fn go(to: &NavigationTarget) {
    if let Some(router) = try_router() {
        router.push(to.clone());
    }
}
