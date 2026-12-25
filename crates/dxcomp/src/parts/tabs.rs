use dioxus::prelude::*;

use super::strip::{Face, Labels, Strip, StripKind};
use super::{Icon, Size};

/// One of the [`Tabs`].
#[derive(Clone, Debug, PartialEq)]
pub struct Tab<T> {
    value: T,
    face: Face,
}

impl<T> Tab<T> {
    pub fn new(value: T, label: impl Into<String>) -> Self {
        let face = Face {
            label: label.into(),
            ..Face::default()
        };
        Self { value, face }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.face.icon = Some(icon);
        self
    }

    pub fn count(mut self, count: usize) -> Self {
        self.face.count = Some(count);
        self
    }

    /// Disables it and tells why. The tab can still be reached, so that the reason can.
    pub fn blocked(mut self, reason: impl Into<String>) -> Self {
        self.face.disabled = true;
        self.face.reason = Some(reason.into());
        self
    }

    /// Makes it a link. Give all tabs a target, or none.
    pub fn to(mut self, to: impl Into<NavigationTarget>) -> Self {
        self.face.to = Some(to.into());
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabLook {
    #[default]
    Text,
    /// Only the open tab shows its name, the others their icon and count. For narrow panes.
    Icons,
}

/// Switches between views of the same thing.
///
/// Put the view into a [`TabPanel`] with the same `id`. The arrow keys, Home and End open the
/// next tab. In a narrow container the row scrolls, and fades where there is more.
#[component]
pub fn Tabs<T: Clone + PartialEq + 'static>(
    /// Names the row for assistive technology.
    label: String,
    /// Unique in the page.
    id: String,
    value: T,
    tabs: Vec<Tab<T>>,
    #[props(default)] look: TabLook,
    #[props(default)] size: Size,
    /// Not called for links.
    #[props(default)]
    on_change: Option<EventHandler<T>>,
) -> Element {
    let picked = tabs.iter().position(|tab| tab.value == value);
    let (values, faces): (Vec<T>, Vec<Face>) =
        tabs.into_iter().map(|tab| (tab.value, tab.face)).unzip();
    let on_pick = use_callback(move |index: usize| {
        if let (Some(on_change), Some(value)) = (on_change, values.get(index)) {
            on_change.call(value.clone());
        }
    });
    rsx! {
        Strip {
            kind: StripKind::Tabs, label, faces, picked, size, wide: false, id, on_pick,
            labels: if look == TabLook::Icons { Labels::Picked } else { Labels::All },
        }
    }
}

/// The view of the open tab.
#[component]
pub fn TabPanel(
    /// The `id` of the [`Tabs`].
    tabs: String,
    /// Makes the panel itself a stop for the Tab key, for a view without controls.
    #[props(default)]
    focusable: bool,
    children: Element,
) -> Element {
    rsx! {
        div {
            class: "dxc-tab-panel",
            role: "tabpanel",
            id: "{tabs}-panel",
            aria_labelledby: "{tabs}-tab",
            tabindex: focusable.then_some("0"),
            {children}
        }
    }
}
