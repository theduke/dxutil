//! One level of an open menu: its rows, its active row and its open submenu.
use std::rc::Rc;
use std::time::Duration;

use dioxus::core::Task;
use dioxus::prelude::*;
use dioxus_icons::lucide::{Check as CheckMark, ChevronLeft, ChevronRight};
use dioxus_sdk_time::sleep;
use dxutil::id::use_unique_id;
use dxutil::time::now_ms;

use super::super::drop_zone::Files;
use super::super::link::{follow, go, href};
use super::super::{Align, Anchor, Floating, FocusUse, IconSlot, Side, TabEnd};
use super::model::{Active, Check, MenuAction, MenuItem, Submenu, entry_keys, step, type_ahead};
use crate::dom::{self, Axis, NodeRef, use_node_ref};

/// How long the pointer rests on a row before its submenu opens or another one closes. Long
/// enough to cross other rows on the way into the submenu.
const HOVER: Duration = Duration::from_millis(180);
const TYPING_MS: f64 = 700.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Start {
    First,
    None,
}

/// Passes keys to an open menu from an element that keeps the focus, such as an editor.
#[derive(Clone, Copy, PartialEq)]
pub struct MenuKeys {
    handler: CopyValue<Option<Callback<Key, bool>>>,
    beside: CopyValue<Option<Callback<()>>>,
    /// The id of the active row of this level.
    active: Signal<Option<String>>,
    submenu: Signal<Option<MenuKeys>>,
    menu: Signal<Option<String>>,
}

pub fn use_menu_keys() -> MenuKeys {
    MenuKeys {
        handler: use_hook(|| CopyValue::new(None)),
        beside: use_hook(|| CopyValue::new(None)),
        active: use_signal(|| None),
        submenu: use_signal(|| None),
        menu: use_signal(|| None),
    }
}

impl MenuKeys {
    /// Whether the menu has used the key; the element must then ignore it. In the
    /// browser, Escape reaches the menu before the element.
    pub fn handle(&self, key: Key) -> bool {
        let handler = *self.handler.peek();
        handler.is_some_and(|handler| handler.call(key))
    }

    /// The id of the open menu, for `aria-controls` of that element, and to tell with
    /// `aria-expanded` that there is one.
    pub fn menu(&self) -> Option<String> {
        self.menu.read().clone()
    }

    /// Ctrl or Cmd with Enter on the active row.
    fn beside(&self) {
        let beside = *self.beside.peek();
        if let Some(beside) = beside {
            beside.call(());
        }
    }

    /// The id of the active row, for `aria-activedescendant` of the element with the focus.
    pub fn active(&self) -> Option<String> {
        let submenu = *self.submenu.read();
        submenu
            .and_then(|keys| keys.active())
            .or_else(|| self.active.read().clone())
    }
}

#[component]
pub(super) fn Level(
    label: String,
    items: Rc<Vec<MenuItem>>,
    anchor: Anchor,
    side: Side,
    align: Align,
    #[props(default)] fit_anchor: bool,
    start: Start,
    keep_selection: bool,
    /// Opened by a row of another level.
    nested: bool,
    keys: MenuKeys,
    /// Closes this level.
    on_close: Callback<()>,
    /// Closes the whole menu.
    on_done: Callback<()>,
    /// The pointer is on this level or on one that it has opened.
    #[props(default)]
    on_enter: Option<Callback<()>>,
) -> Element {
    let menu_id = use_unique_id("dxc-menu");
    let panel = use_node_ref();
    let mut picked = use_signal(|| None::<Active>);
    let mut submenu = use_signal(|| None::<(usize, Start)>);
    let sub_keys = use_menu_keys();
    let mut resting = use_hook(|| CopyValue::new(None::<Task>));
    let mut typed = use_hook(|| CopyValue::new((String::new(), 0.0)));
    let nodes = use_hook(|| CopyValue::new(std::collections::HashMap::<usize, NodeRef>::new()));

    // The rows may have changed since. A list of suggestions always has an active row.
    let mut current = use_hook(|| CopyValue::new(items.clone()));
    current.set(items.clone());
    let start_first = start == Start::First;
    let find = move |rows: &[MenuItem], picked: Option<&Active>| {
        picked.and_then(|picked| picked.find(rows)).or_else(|| {
            let first = (picked.is_none() && start_first) || keep_selection;
            first.then(|| step(rows, None, &Key::Home)).flatten()
        })
    };
    let active = find(&items, picked.read().as_ref());

    let set_active = use_callback(move |index: usize| {
        let rows = current.peek().clone();
        picked.set(Active::at(&rows, index));
        let node = nodes.peek().get(&index).copied();
        if let Some(node) = node {
            spawn(async move { node.reveal(panel, Axis::Vertical, 6.0).await });
        }
    });
    let mut stop_resting = move || {
        let task = resting.write().take();
        if let Some(task) = task {
            task.cancel();
        }
    };
    let mut open_submenu = move |index: usize, start: Start| {
        stop_resting();
        submenu.set(Some((index, start)));
    };
    let close_submenu = use_callback(move |()| submenu.set(None));

    let activate = use_callback(move |index: usize| {
        let rows = current.peek().clone();
        match rows.get(index) {
            Some(MenuItem::Submenu(submenu)) if !submenu.disabled => {
                open_submenu(index, Start::First);
            }
            // The chooser belongs to the row, so the menu waits for it.
            Some(MenuItem::Action(action)) if !action.disabled && action.files.is_some() => {
                if let Some(node) = nodes.peek().get(&index) {
                    node.choose_files();
                }
            }
            Some(MenuItem::Action(action)) if !action.disabled => {
                if !action.keep_open {
                    on_done.call(());
                }
                if let Some(run) = action.run {
                    run.call(());
                }
            }
            Some(MenuItem::Action(MenuAction {
                explain: Some(explain),
                ..
            })) => {
                on_done.call(());
                explain.call(());
            }
            _ => {}
        }
    });

    // Whether it has done something. Without `beside` a link is left to the browser.
    let beside = use_callback(move |(index, modifiers): (usize, Modifiers)| -> bool {
        let rows = current.peek().clone();
        let Some(MenuItem::Action(action)) = rows.get(index) else {
            return false;
        };
        let Some(run) = action.beside.filter(|_| {
            !action.disabled && modifiers.intersects(Modifiers::CONTROL | Modifiers::META)
        }) else {
            return false;
        };
        on_done.call(());
        run.call(());
        true
    });

    let on_key = use_callback(move |key: Key| -> bool {
        if key == Key::Escape {
            return dom::dismiss_top();
        }
        // The submenu gets the keys as soon as one of its rows is active.
        if submenu.peek().is_some() && sub_keys.active.peek().is_some() {
            return sub_keys.handle(key);
        }
        let rows = current.peek().clone();
        let active = find(&rows, picked.peek().as_ref());
        if let Some(next) = step(&rows, active, &key) {
            close_submenu.call(());
            set_active.call(next);
            return true;
        }
        let is_submenu = |index: &usize| opens(&rows, *index);
        match key {
            Key::ArrowRight => match active.filter(is_submenu) {
                Some(index) => {
                    open_submenu(index, Start::First);
                    true
                }
                None => false,
            },
            Key::ArrowLeft if nested => {
                on_close.call(());
                true
            }
            Key::Enter => match active {
                Some(index) => {
                    if let Some(MenuItem::Action(action)) = rows.get(index)
                        && !action.disabled
                        && let Some(to) = &action.to
                    {
                        go(to);
                    }
                    activate.call(index);
                    true
                }
                None => false,
            },
            Key::Character(letter) if !keep_selection => {
                let (mut text, at) = typed.peek().clone();
                let now = now_ms();
                if now - at > TYPING_MS {
                    text.clear();
                }
                if letter == " " && text.is_empty() {
                    if let Some(index) = active {
                        activate.call(index);
                    }
                    return true;
                }
                text.push_str(&letter);
                if let Some(next) = type_ahead(&rows, active, &text) {
                    close_submenu.call(());
                    set_active.call(next);
                }
                typed.set((text, now));
                true
            }
            _ => false,
        }
    });

    let on_key_beside = use_callback(move |()| {
        if submenu.peek().is_some() && sub_keys.active.peek().is_some() {
            return sub_keys.beside();
        }
        if let Some(index) = find(&current.peek().clone(), picked.peek().as_ref()) {
            beside.call((index, Modifiers::CONTROL));
        }
    });

    // Whoever has the focus reaches the drawn level through `keys`, a handle to outside.
    let row_id = active.map(|index| format!("{menu_id}-{index}"));
    let own_active = row_id.clone();
    use_effect(use_reactive!(|row_id| {
        let mut keys = keys;
        if *keys.active.peek() != row_id {
            keys.active.set(row_id);
        }
    }));
    use_hook(move || {
        let mut keys = keys;
        keys.handler.set(Some(on_key));
        keys.beside.set(Some(on_key_beside));
    });
    use_drop(move || {
        let mut keys = keys;
        if let Ok(mut handler) = keys.handler.try_write() {
            *handler = None;
        }
        if let Ok(mut beside) = keys.beside.try_write() {
            *beside = None;
        }
        if let Ok(mut active) = keys.active.try_write() {
            *active = None;
        }
        if let Ok(mut menu) = keys.menu.try_write() {
            *menu = None;
        }
        // It lives as long as this level, but the keys may be used for the next one.
        if let Ok(mut submenu) = keys.submenu.try_write() {
            *submenu = None;
        }
    });
    let own_id = menu_id.clone();
    use_effect(move || {
        let mut keys = keys;
        keys.menu.set(Some(own_id.clone()));
    });
    let submenu_open = submenu.read().is_some();
    // Not from `keys`, which gets it only after this is drawn.
    let active_id = (!nested && !keep_selection)
        .then(|| {
            let below = submenu_open.then(|| sub_keys.active()).flatten();
            below.or(own_active)
        })
        .flatten();
    use_effect(use_reactive!(|submenu_open| {
        let mut keys = keys;
        keys.submenu.set(submenu_open.then_some(sub_keys));
    }));

    // The way into a submenu crosses other rows, which would close it.
    let keep_submenu = use_callback(move |()| {
        let opened = submenu.peek().as_ref().map(|(index, _)| *index);
        if let Some(index) = opened {
            stop_resting();
            let row = Active::at(&current.peek().clone(), index);
            if *picked.peek() != row {
                picked.set(row);
            }
        }
    });
    let hover = use_callback(move |index: usize| {
        let rows = current.peek().clone();
        if find(&rows, picked.peek().as_ref()) == Some(index)
            && picked.peek().is_some()
            && resting.peek().is_none()
            && submenu
                .peek()
                .as_ref()
                .is_none_or(|(open, _)| *open == index)
            && !(opens(&rows, index) && submenu.peek().is_none())
        {
            return;
        }
        if find(&rows, picked.peek().as_ref()) != Some(index) || picked.peek().is_none() {
            picked.set(Active::at(&rows, index));
            stop_resting();
        }
        if resting.peek().is_some() {
            return;
        }
        let opens = opens(&rows, index);
        let task = spawn(async move {
            sleep(HOVER).await;
            resting.set(None);
            let next = opens.then_some((index, Start::None));
            if submenu.peek().as_ref().map(|(open, _)| *open) != next.map(|(open, _)| open) {
                submenu.set(next);
            }
        });
        resting.set(Some(task));
    });

    let has_custom = items.iter().any(|item| matches!(item, MenuItem::Custom(_)));
    let has_icons = items.iter().any(|item| {
        matches!(
            item,
            MenuItem::Action(MenuAction { icon: Some(_), .. })
                | MenuItem::Submenu(Submenu { icon: Some(_), .. })
        )
    });
    let on_node = use_callback(move |(index, node): (usize, NodeRef)| {
        let mut nodes = nodes;
        nodes.write().insert(index, node);
    });
    let opened = *submenu.read();
    let open_row = opened.and_then(|(index, start)| match items.get(index) {
        Some(MenuItem::Submenu(submenu)) => Some((
            index,
            start,
            submenu.label.clone(),
            Rc::new(submenu.items.clone()),
        )),
        _ => None,
    });

    // A row is known by its key, a heading or a line by its place.
    let entries = items.iter().zip(entry_keys(&items)).enumerate();
    let rows = entries.map(|(index, (item, key))| {
        let row_id = format!("{menu_id}-{index}");
        let is_active = active == Some(index);
        match item {
            MenuItem::Action(action) => rsx! {
                ActionRow {
                    key: "{key}",
                    id: row_id, index, action: action.clone(), active: is_active, has_icons,
                    on_hover: hover, on_run: activate, on_beside: beside, on_done, on_node,
                }
            },
            MenuItem::Submenu(submenu) => {
                let expanded = open_row.as_ref().filter(|(open, ..)| *open == index);
                rsx! {
                    SubmenuRow {
                        key: "{key}",
                        id: row_id, index, submenu: submenu.clone(), active: is_active, has_icons,
                        expanded: expanded.is_some(),
                        on_hover: hover, on_open: activate, on_node,
                        if let Some((_, start, label, items)) = expanded.cloned() {
                            Level {
                                label, items, start, keep_selection,
                                anchor: nodes.peek().get(&index).copied().map_or(Anchor::Caret, Anchor::Node),
                                side: Side::Right,
                                align: Align::Start,
                                nested: true,
                                keys: sub_keys,
                                on_close: close_submenu,
                                on_done,
                                on_enter: keep_submenu,
                            }
                        }
                    }
                }
            }
            MenuItem::Group(label) => rsx! {
                div { key: "{key}", class: "dxc-menu-group", role: "presentation", "{label}" }
            },
            MenuItem::Separator => rsx! {
                div { key: "{key}", class: "dxc-menu-line", role: "separator" }
            },
            MenuItem::Custom(content) => rsx! {
                div {
                    key: "{key}",
                    class: "dxc-menu-custom",
                    // Its keys are its own, but it does not hold the menu open.
                    onkeydown: move |event| {
                        if event.key() != Key::Escape { event.stop_propagation(); }
                    },
                    {content}
                }
            },
        }
    });
    rsx! {
        Floating {
            anchor, side, align, fit_anchor,
            gap: if nested { 2.0 } else { 4.0 },
            label: label.clone(),
            role: "menu",
            id: menu_id.clone(),
            node: panel,
            // A nested level leaves the focus on the first one, which gets all keys.
            focus: if keep_selection || nested { FocusUse::Keep } else { FocusUse::Take },
            sheet: !keep_selection,
            tab_end: TabEnd::Close,
            active: active_id,
            on_enter,
            on_close,
            onkeydown: move |event: KeyboardEvent| {
                if nested || keep_selection || event.is_composing() {
                    return;
                }
                let plain = !event.modifiers().intersects(Modifiers::CONTROL | Modifiers::META | Modifiers::ALT);
                if event.key() == Key::Tab {
                    if !has_custom {
                        event.prevent_default();
                        on_done.call(());
                    }
                } else if event.key() == Key::Enter
                    && event.modifiers().intersects(Modifiers::CONTROL | Modifiers::META)
                {
                    event.prevent_default();
                    keys.beside();
                } else if plain && on_key.call(event.key()) {
                    event.prevent_default();
                }
            },
            div { class: "dxc-sheet-title", role: "presentation",
                if nested {
                    button {
                        class: "dxc-menu-back", r#type: "button", tabindex: "-1", aria_label: "Back",
                        onclick: move |_| on_close.call(()),
                        ChevronLeft {}
                    }
                }
                span { "{label}" }
            }
            {rows}
        }
    }
}

fn opens(rows: &[MenuItem], index: usize) -> bool {
    matches!(rows.get(index), Some(MenuItem::Submenu(submenu)) if !submenu.disabled)
}

#[component]
fn ActionRow(
    id: String,
    index: usize,
    action: MenuAction,
    active: bool,
    has_icons: bool,
    on_hover: Callback<usize>,
    on_run: Callback<usize>,
    on_beside: Callback<(usize, Modifiers), bool>,
    on_done: Callback<()>,
    on_node: Callback<(usize, NodeRef)>,
) -> Element {
    let onmounted = use_row_node(index, on_node);
    let role = match action.check {
        None => "menuitem",
        Some(Check::Box(_)) => "menuitemcheckbox",
        Some(Check::Radio(_)) => "menuitemradio",
    };
    let checked = action.check.map(|check| check.is_on().to_string());
    let onpointermove = move |event: PointerEvent| {
        if event.pointer_type() != "touch" {
            on_hover.call(index);
        }
    };
    let content = rsx! {
        if let Some(icon) = action.icon {
            IconSlot { icon }
        } else if has_icons {
            span { class: "dxc-icon" }
        }
        span { class: "dxc-menu-text",
            span { class: "dxc-menu-label", "{action.label}" }
            if let Some(detail) = action.detail { span { class: "dxc-menu-detail", "{detail}" } }
        }
        if let Some(keys) = action.shortcut { kbd { class: "dxc-menu-keys", "{keys}" } }
        if let Some(check) = action.check {
            span { class: "dxc-icon dxc-menu-check", aria_hidden: "true",
                match check {
                    Check::Box(true) => rsx! { CheckMark {} },
                    Check::Radio(true) => rsx! { span { class: "dxc-menu-dot" } },
                    _ => rsx! {},
                }
            }
        }
    };
    let danger = action.danger.then_some("true");
    let disabled = action.disabled.then_some("true");
    if let Some(to) = action.to {
        return rsx! {
            a {
                class: "dxc-menu-row", id, role, tabindex: "-1",
                href: (!action.disabled).then(|| href(&to)),
                aria_checked: checked, aria_disabled: disabled,
                "data-active": active.then_some("true"), "data-danger": danger,
                onmounted, onpointermove,
                onclick: move |event| {
                    if action.disabled {
                        event.prevent_default();
                        on_run.call(index);
                    } else {
                        if on_beside.call((index, event.modifiers())) {
                            event.prevent_default();
                            return;
                        }
                        follow(event, &to, false, None);
                        on_run.call(index);
                    }
                },
                {content}
            }
        };
    }
    if let Some((rules, on_files)) = action.files.filter(|_| !action.disabled) {
        return rsx! {
            div {
                class: "dxc-menu-row", id, role, tabindex: "-1",
                "data-active": active.then_some("true"), "data-files": "true",
                onmounted, onpointermove,
                {content}
                // It covers the row, so a press opens the chooser on every platform.
                Files {
                    rules, disabled: false,
                    on_files: move |files| {
                        on_done.call(());
                        on_files.call(files);
                    },
                }
            }
        };
    }
    rsx! {
        div {
            class: "dxc-menu-row", id, role, tabindex: "-1",
            aria_checked: checked, aria_disabled: disabled,
            "data-active": active.then_some("true"), "data-danger": danger,
            onmounted, onpointermove,
            onclick: move |event| {
                if !on_beside.call((index, event.modifiers())) {
                    on_run.call(index);
                }
            },
            {content}
        }
    }
}

/// The row of a submenu, which is drawn in it.
#[component]
fn SubmenuRow(
    id: String,
    index: usize,
    submenu: Submenu,
    active: bool,
    has_icons: bool,
    expanded: bool,
    on_hover: Callback<usize>,
    on_open: Callback<usize>,
    on_node: Callback<(usize, NodeRef)>,
    children: Element,
) -> Element {
    let onmounted = use_row_node(index, on_node);
    rsx! {
        div {
            class: "dxc-menu-row", id, role: "menuitem", tabindex: "-1",
            aria_haspopup: "menu",
            aria_expanded: expanded.to_string(),
            aria_disabled: submenu.disabled.then_some("true"),
            "data-active": active.then_some("true"),
            onmounted,
            onpointermove: move |event| {
                if event.pointer_type() != "touch" {
                    on_hover.call(index);
                }
            },
            onclick: move |_| on_open.call(index),
            if let Some(icon) = submenu.icon {
                IconSlot { icon }
            } else if has_icons {
                span { class: "dxc-icon" }
            }
            span { class: "dxc-menu-text",
                span { class: "dxc-menu-label", "{submenu.label}" }
                if let Some(detail) = submenu.detail { span { class: "dxc-menu-detail", "{detail}" } }
            }
            span { class: "dxc-icon dxc-menu-more", aria_hidden: "true", ChevronRight {} }
        }
        {children}
    }
}

fn use_row_node(
    index: usize,
    on_node: Callback<(usize, NodeRef)>,
) -> impl FnMut(MountedEvent) + 'static {
    let node = use_node_ref();
    // The place of a row can change while it stays drawn.
    use_effect(use_reactive!(|index| on_node.call((index, node))));
    move |event| node.set(event)
}
