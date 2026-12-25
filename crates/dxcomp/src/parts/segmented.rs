use dioxus::prelude::*;

use super::strip::{Face, Labels, Strip, StripKind};
use super::{Icon, Size};

/// One option of a [`Segmented`].
#[derive(Clone, Debug, PartialEq)]
pub struct Segment<T> {
    value: T,
    face: Face,
}

impl<T> Segment<T> {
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

    /// A second line. Give all options one, or none.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.face.detail = Some(detail.into());
        self
    }

    /// A drawing above the label, 64 px wide, for a choice of a layout or look.
    pub fn picture(mut self, picture: Icon) -> Self {
        self.face.picture = Some(picture);
        self
    }

    pub fn count(mut self, count: usize) -> Self {
        self.face.count = Some(count);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.face.disabled = disabled;
        self
    }

    /// Disables it and tells why. The option can still be reached, so that the reason can.
    pub fn blocked(mut self, reason: impl Into<String>) -> Self {
        self.face.disabled = true;
        self.face.reason = Some(reason.into());
        self
    }

    /// Makes the option a link. Give all options of a control a target, or none.
    pub fn to(mut self, to: impl Into<NavigationTarget>) -> Self {
        self.face.to = Some(to.into());
        self
    }
}

/// Picks one of a few options that are all visible.
///
/// The options are radio buttons, of which the arrow keys pick the next one, or links when
/// they have a target. `value` alone decides which one is shown as picked, so a caller may
/// refuse a change. In a narrow container the row scrolls and keeps the picked option in
/// view.
#[component]
pub fn Segmented<T: Clone + PartialEq + 'static>(
    /// Names the group for assistive technology.
    label: String,
    value: T,
    options: Vec<Segment<T>>,
    #[props(default)] size: Size,
    /// Shows icons only; the labels become names and tooltips. An option without an icon
    /// keeps its label.
    #[props(default)]
    icon_only: bool,
    /// Fills the width of its container with options of equal width.
    #[props(default)]
    wide: bool,
    /// Not called for links.
    #[props(default)]
    on_change: Option<EventHandler<T>>,
) -> Element {
    let picked = options.iter().position(|option| option.value == value);
    let (values, faces): (Vec<T>, Vec<Face>) = options
        .into_iter()
        .map(|option| (option.value, option.face))
        .unzip();
    let on_pick = use_callback(move |index: usize| {
        if let (Some(on_change), Some(value)) = (on_change, values.get(index)) {
            on_change.call(value.clone());
        }
    });
    rsx! {
        Strip {
            kind: StripKind::Segmented, label, faces, picked, size, wide, on_pick,
            labels: if icon_only { Labels::None } else { Labels::All },
        }
    }
}
