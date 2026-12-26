//! One menu for a button, a right click, a long press and a list of suggestions.
use std::rc::Rc;
use std::time::Duration;

use dioxus::core::Task;
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use dioxus_sdk_time::sleep;

mod level;
mod model;

pub use level::MenuKeys;
pub use level::use_menu_keys;
pub use model::{MenuAction, MenuItem, Submenu};

use super::{Align, Anchor, Button, Icon, IconButton, Look, Popup, Side, Size};
use crate::dom::{self, use_node_ref};
use level::{Level, Start};

/// A menu at an anchor, drawn while `open` is set.
///
/// `items` runs when it opens, and again when a signal changes that it reads. A `Callback::new`
/// in it lives as long as the component that made `items`, so for a menu that opens often take
/// callbacks from `use_callback`. Arrow keys,
/// Home, End, Enter and the first letters of a label pick a row. The focus stays on the menu
/// itself; with `keep_selection` it stays where it was, and its owner passes the keys on with
/// `keys`.
#[component]
pub fn Menu(
    /// Names it, and is the title of the sheet on a phone.
    label: String,
    open: Signal<bool>,
    anchor: Anchor,
    items: Callback<(), Vec<MenuItem>>,
    #[props(default)] side: Side,
    #[props(default)] align: Align,
    /// At least as wide as the anchor.
    #[props(default)]
    fit_anchor: bool,
    /// The first row is active at once, as after opening with a key.
    #[props(default)]
    preselect: bool,
    /// Leaves focus, caret and marked text where they are.
    #[props(default)]
    keep_selection: bool,
    /// For the owner of the focus, with `keep_selection`.
    #[props(default)]
    keys: Option<MenuKeys>,
) -> Element {
    let own_keys = use_menu_keys();
    let close = use_callback(move |()| open.set(false));
    let start = if preselect || keep_selection {
        Start::First
    } else {
        Start::None
    };
    rsx! {
        if open() {
            OpenMenu {
                label, anchor, items, side, align, fit_anchor, start, keep_selection,
                keys: keys.unwrap_or(own_keys),
                on_close: close,
            }
        }
    }
}

/// Builds the rows while the menu is open.
#[component]
fn OpenMenu(
    label: String,
    anchor: Anchor,
    items: Callback<(), Vec<MenuItem>>,
    side: Side,
    align: Align,
    fit_anchor: bool,
    start: Start,
    keep_selection: bool,
    keys: MenuKeys,
    on_close: Callback<()>,
) -> Element {
    let rows: Memo<Rc<Vec<MenuItem>>> = use_memo(move || Rc::new(items.call(())));
    rsx! {
        Level {
            label, anchor, side, align, fit_anchor, start, keep_selection, keys,
            items: rows(),
            nested: false,
            on_close,
            on_done: on_close,
        }
    }
}

/// A button that opens a menu.
#[component]
pub fn MenuButton(
    /// Names the menu, and the button if it shows only an icon.
    label: String,
    items: Callback<(), Vec<MenuItem>>,
    #[props(default)] look: Look,
    #[props(default)] size: Size,
    #[props(default)] icon: Option<Icon>,
    #[props(default)] end_icon: Option<Icon>,
    #[props(default)] side: Side,
    #[props(default)] align: Align,
    #[props(default)] disabled: bool,
    #[props(default)] reason: Option<String>,
    #[props(default)] id: Option<String>,
    /// The text of the button. Without it, the button shows only the icon.
    children: Option<Element>,
) -> Element {
    let mut open = use_signal(|| false);
    let mut by_key = use_signal(|| false);
    let node = use_node_ref();
    let popup = Popup::menu(open());
    // Whether a key makes the next click. The click itself does not tell in every browser.
    let mut pressed_key = use_hook(|| CopyValue::new(false));
    let onclick = move |_| {
        by_key.set(pressed_key.replace(false));
        open.toggle();
    };
    let onkeydown = move |event: KeyboardEvent| {
        let is_press = event.key() == Key::Enter || event.code() == Code::Space;
        pressed_key.set(is_press);
        if event.key() == Key::ArrowDown && event.modifiers().is_empty() && !disabled {
            event.prevent_default();
            by_key.set(true);
            open.set(true);
        }
    };
    let button = match (children, icon) {
        (None, Some(icon)) => rsx! {
            IconButton { label: label.clone(), icon, look, size, disabled, reason, id, node, popup, onkeydown, onclick }
        },
        (text, icon) => rsx! {
            Button { icon, end_icon, look, size, disabled, reason, id, node, popup, onkeydown, onclick, {text} }
        },
    };
    rsx! {
        {button}
        Menu { label, open, anchor: Anchor::Node(node), items, side, align, preselect: by_key() }
    }
}

const LONG_PRESS: Duration = Duration::from_millis(500);
const LONG_PRESS_MOVE: f64 = 10.0;

/// Opens a menu for its content on a right click, Shift+F10 or the menu key, and on touch
/// after a long press.
///
/// Text fields in it, and a right click with Shift, keep the menu of the browser. A list has
/// one of these around all rows rather than one per row, and `items` finds out which row it
/// is about.
#[component]
pub fn ContextMenu(
    label: String,
    items: Callback<(), Vec<MenuItem>>,
    /// Off where a long press does something else, such as selecting.
    #[props(default = true)]
    long_press: bool,
    children: Element,
) -> Element {
    let mut open = use_signal(|| false);
    let mut at = use_signal(|| Anchor::point(0.0, 0.0));
    let mut by_key = use_signal(|| false);
    let mut turn = use_signal(|| 0_u32);
    let keys = use_menu_keys();
    let close = use_callback(move |()| open.set(false));
    let mut waiting = use_hook(|| CopyValue::new(None::<(Task, f64, f64)>));
    let mut pressed = use_hook(|| CopyValue::new(false));
    let mut stop_waiting = move || {
        let waiting = waiting.write().take();
        if let Some((task, ..)) = waiting {
            task.cancel();
        }
    };
    rsx! {
        div {
            class: "dxc-context",
            oncontextmenu: move |event| {
                // Shift with a click asks for the menu of the browser, Shift with F10 for ours.
                let native = event.modifiers().shift()
                    && event.trigger_button() == Some(MouseButton::Secondary);
                if dom::is_on_text_field(&event) || native {
                    return;
                }
                event.prevent_default();
                event.stop_propagation();
                let touch = waiting.peek().is_some() || *pressed.peek();
                stop_waiting();
                // Some browsers send this for a long press that has opened it already.
                if open() {
                    return;
                }
                let place = event.client_coordinates();
                // A key has no button, and its place differs between browsers. Control with a
                // click is a right click on a Mac.
                let key = !touch
                    && event.trigger_button() != Some(MouseButton::Secondary)
                    && !event.modifiers().ctrl();
                let focused = key.then(dom::focused_rect).flatten();
                at.set(focused.map_or(Anchor::point(place.x, place.y), Anchor::Rect));
                by_key.set(key);
                turn += 1;
                open.set(true);
            },
            ontouchstart: move |event| {
                stop_waiting();
                pressed.set(false);
                let touches = event.touches();
                let [touch] = touches.as_slice() else { return };
                if !long_press {
                    return;
                }
                event.stop_propagation();
                let place = touch.client_coordinates();
                let task = spawn(async move {
                    sleep(LONG_PRESS).await;
                    waiting.set(None);
                    pressed.set(true);
                    at.set(Anchor::point(place.x, place.y));
                    by_key.set(false);
                    turn += 1;
                open.set(true);
                });
                waiting.set(Some((task, place.x, place.y)));
            },
            ontouchmove: move |event| {
                let start = waiting.peek().as_ref().map(|(_, x, y)| (*x, *y));
                if let (Some((x, y)), Some(touch)) = (start, event.touches().first()) {
                    let place = touch.client_coordinates();
                    if (place.x - x).hypot(place.y - y) > LONG_PRESS_MOVE {
                        stop_waiting();
                    }
                }
            },
            ontouchend: move |event| {
                stop_waiting();
                // Else the press would also click what is under the finger.
                if pressed.replace(false) {
                    event.prevent_default();
                }
            },
            ontouchcancel: move |_| stop_waiting(),
            {children}
        }
        // A right click on another row closes the menu and opens it again in one step. As an
        // entry of a list with a new key it still starts afresh, with the items of that row.
        for turn in open().then_some(turn()) {
            OpenMenu {
                key: "{turn}",
                label: label.clone(), anchor: at(), items, side: Side::default(), align: Align::default(),
                fit_anchor: false, start: if by_key() { Start::First } else { Start::None },
                keep_selection: false, keys, on_close: close,
            }
        }
    }
}
