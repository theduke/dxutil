//! The core parts: controls that share one set of typed variants and one token contract.
//!
//! They are the successors of the components at the crate root, which stay as they are.
//! A part has no `class`, `style` or spread attributes. What a caller may choose is an enum,
//! what it may fill is a slot, and what it may handle is an explicit callback.
//!
//! Render [`Styles`] once near the root. All its rules are in the cascade layers `dx.reset`
//! and `dx.components`, with class names that start with `dxc-`, so that every rule of an
//! application outside of those layers wins.
use dioxus::prelude::*;

mod badge;
mod button;
mod colour;
mod date;
mod dialog;
mod drag;
mod drop_zone;
mod field;
mod floating;
mod hover_card;
/// For the links that an application draws itself.
pub mod link;
mod menu;
mod pager;
mod pick;
mod popover;
mod progress;
mod segmented;
mod slider;
mod split;
mod strip;
mod tabs;
mod toast;
mod tooltip;
mod variants;

pub use badge::*;
pub use button::*;
pub use colour::ColorField;
pub use date::{Calendar, DatePicker, DatePreset, DateTimePicker};
pub use dialog::*;
pub use drag::*;
pub use drop_zone::{DropZone, FileButton, FileRules};
pub use field::{
    Autofill, Checkbox, Choice, Field, FieldProblems, Input, InputKind, NumberInput, PasswordInput,
    RadioGroup, Stepper, Switch, TextArea, TimeInput, TypedValue, use_field_problems,
    use_typed_value,
};
pub use floating::{Align, Anchor, Floating, FocusUse, Placement, Side, TabEnd, place};
pub use hover_card::HoverCard;
pub use menu::*;
pub use pager::Pager;
pub use pick::{Combobox, MultiSelect, PickList, PickOption, PickSection, Select, SuggestInput};
pub use popover::*;
pub use progress::Progress;
pub use segmented::*;
pub use slider::{Slider, SliderTrack};
pub use split::{SplitDivider, SplitMove, SplitPane, SplitSide};
pub use tabs::{Tab, TabLook, TabPanel, Tabs};
pub use toast::{Toast, ToastId, ToastProvider, ToastTime, Toasts, use_toasts};
pub use tooltip::Tooltip;
pub use variants::*;

/// Neutral values for the tokens that the parts read, on `:root` and on every element with
/// the class [`THEME_SCOPE`]. An application with a theme of its own leaves this out and
/// defines the same names; the README lists them.
pub const TOKENS: &str = include_str!("../../assets/parts/tokens.css");

/// The rules of all parts, without values for the tokens.
pub const CSS: &str = concat!(
    include_str!("../../assets/parts/base.css"),
    include_str!("../../assets/parts/button.css"),
    include_str!("../../assets/parts/badge.css"),
    include_str!("../../assets/parts/segmented.css"),
    include_str!("../../assets/parts/tabs.css"),
    include_str!("../../assets/parts/field.css"),
    include_str!("../../assets/parts/slider.css"),
    include_str!("../../assets/parts/files.css"),
    include_str!("../../assets/parts/drag.css"),
    include_str!("../../assets/parts/floating.css"),
    include_str!("../../assets/parts/menu.css"),
    include_str!("../../assets/parts/pick.css"),
    include_str!("../../assets/parts/date.css"),
    include_str!("../../assets/parts/dialog.css"),
    include_str!("../../assets/parts/toast.css"),
    include_str!("../../assets/parts/split.css"),
);

/// The class of an element that starts a theme of its own: `data-theme` (`light`, `dark`),
/// `data-colour` (`quiet`, `balanced`, `vivid`) and the `--dx-tint-*` and `--dx-accent-*`
/// parameters set on it apply to all that is in it.
pub const THEME_SCOPE: &str = "dxc-theme";

/// Mounts [`TOKENS`] and [`CSS`].
#[component]
pub fn Styles() -> Element {
    rsx! {
        style { {TOKENS} }
        style { {CSS} }
    }
}

#[cfg(test)]
mod tests;
