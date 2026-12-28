use super::*;
#[component]
pub(super) fn Suggestions(ui: EditorUiState, handle: EngineHandle) -> Element {
    let Some(suggestion) = ui.suggestion.clone() else {
        return rsx! {};
    };
    let slash = suggestion.matched.trigger == "/";
    let placement = suggestion_style(&ui);
    let id = suggestion.listbox_id.clone();
    let mut group = String::new();
    let active_id = format!("{}-{}", id, suggestion.active_index);
    let generation = suggestion.generation;
    let empty_manual_slash = slash && suggestion.manual && suggestion.matched.query.is_empty();
    use_effect(use_reactive(
        (&active_id, &generation),
        move |(active_id, _)| {
            if let Some(element) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id(&active_id))
            {
                if let Some(list) = element.parent_element() {
                    let item = element.get_bounding_client_rect();
                    let bounds = list.get_bounding_client_rect();
                    let delta = if item.top() < bounds.top() {
                        item.top() - bounds.top()
                    } else {
                        (item.bottom() - bounds.bottom()).max(0.0)
                    };
                    if delta != 0.0 {
                        list.set_scroll_top(list.scroll_top() + delta.round() as i32);
                    }
                }
            }
        },
    ));
    let docked = docks(&ui);
    let class = match (slash, docked) {
        (true, true) => "dxeditor-engine__surface dxeditor-engine__slash dxeditor-sheet",
        (true, false) => "dxeditor-engine__surface dxeditor-engine__slash",
        (false, true) => "dxeditor-engine__surface dxeditor-engine__mentions dxeditor-sheet",
        (false, false) => "dxeditor-engine__surface dxeditor-engine__mentions",
    };
    let search = if slash {
        "Search blocks"
    } else {
        "Search entities"
    };
    let keys = handle.clone();
    let query = suggestion.matched.query.clone();
    // The text keeps the focus and the keys; the options never take it.
    rsx! {
        div {
            class,
            id: "{id}",
            role: "listbox",
            aria_label: if slash { "Insert block" } else { "Mention entity" },
            style: "{placement}",
            onmounted: move |event| keep_in_view(&event, None),
            onkeydown: move |event: KeyboardEvent| {
                let command = match event.key() {
                    Key::ArrowDown => Command::SuggestionNext(1),
                    Key::ArrowUp => Command::SuggestionNext(-1),
                    Key::Home => Command::SuggestionFirst,
                    Key::End => Command::SuggestionLast,
                    Key::Escape => Command::DismissSuggestion,
                    Key::Backspace if empty_manual_slash => Command::DismissSuggestion,
                    Key::Enter => Command::AcceptSuggestion,
                    _ => return,
                };
                let done = matches!(command, Command::AcceptSuggestion | Command::DismissSuggestion);
                event.prevent_default();
                event.stop_propagation();
                keys.run(command);
                if done {
                    keys.run(Command::Focus);
                }
            },
            if suggestion.manual {
                input {
                    r#type: "search",
                    autofocus: true,
                    onmounted: focus_input,
                    placeholder: search,
                    aria_label: search,
                    value: "{suggestion.matched.query}",
                    oninput: {
                        let handle = handle.clone();
                        move |event: FormEvent| handle.run(Command::SetSuggestionQuery(event.value()))
                    },
                }
            }
            if suggestion.searching {
                div { role: "status", "Searching…" }
            }
            if let Some(error) = &suggestion.error {
                div { role: "alert", class: "dxeditor-slash-empty", "The search failed. {error}" }
            }
            for (index , item) in suggestion.items.iter().enumerate() {
                {
                    let next = item.data.get("group").and_then(serde_json::Value::as_str).unwrap_or_default();
                    let heading = (next != group && query.is_empty()).then(|| group_title(next));
                    group = next.to_owned();
                    let steps = suggestion.items[..index].iter().filter(|item| !disabled(item)).count();
                    rsx! {
                        Fragment { key: "{index}-{item.id}",
                            if let Some(heading) = heading.filter(|heading| !heading.is_empty()) {
                                div { class: "dxeditor-menu-group", role: "presentation", "{heading}" }
                            }
                            SuggestionRow {
                                id: "{id}-{index}",
                                item: item.clone(),
                                active: index == suggestion.active_index,
                                steps,
                                handle: handle.clone(),
                            }
                        }
                    }
                }
            }
            if suggestion.items.is_empty() && !suggestion.searching && suggestion.error.is_none() {
                div { role: "status", class: "dxeditor-slash-empty",
                    if slash { "No block for “{query}”. " } else { "Nothing found for “{query}”. " }
                    kbd { "Esc" }
                    " keeps the text."
                }
            }
        }
    }
}

fn disabled(item: &crate::SuggestionItem) -> bool {
    item.data
        .get("disabled")
        .and_then(serde_json::Value::as_bool)
        == Some(true)
}

fn group_title(group: &str) -> String {
    match group {
        "suggested" => "Suggested".into(),
        "basic" => "Basic".into(),
        "media" => "Media".into(),
        "semantic" => "From your data".into(),
        "advanced" => "Advanced".into(),
        other => other.into(),
    }
}

/// One option. Moving through the list draws two of them.
#[component]
fn SuggestionRow(
    id: String,
    item: crate::SuggestionItem,
    active: bool,
    /// How many options above it can be chosen.
    steps: usize,
    handle: EngineHandle,
) -> Element {
    let disabled = disabled(&item);
    let go = move |handle: &EngineHandle| {
        handle.run(Command::SuggestionFirst);
        if steps > 0 {
            handle.run(Command::SuggestionNext(steps as i32));
        }
    };
    let hover = handle.clone();
    // What a block does shows only for one of a plugin; the names of the others say it.
    let own = item.data.get("insert").is_some() || item.data.get("kind").is_none();
    let shortcut = item
        .data
        .get("shortcut")
        .and_then(serde_json::Value::as_str)
        .map(|keys| keys.trim_end_matches(" Space").to_owned());
    rsx! {
        button {
            r#type: "button",
            id,
            role: "option",
            tabindex: "-1",
            class: "dxeditor-engine__button",
            title: item.description.clone(),
            aria_selected: active.to_string(),
            aria_disabled: disabled.to_string(),
            onmousedown: move |event| event.prevent_default(),
            // The pointer moves the active option, so that one is marked and not two.
            onmousemove: move |_| {
                if !active && !disabled {
                    go(&hover);
                }
            },
            onclick: move |_| {
                if !disabled {
                    go(&handle);
                    handle.run(Command::AcceptSuggestion);
                    handle.run(Command::Focus);
                }
            },
            icons::Icon { name: item.icon.clone().unwrap_or_default() }
            span { class: "dxeditor-slash-copy",
                span { "{item.label}" }
                if let Some(description) = item.description.as_ref().filter(|_| own) {
                    small { class: "dxeditor-slash-description", "{description}" }
                }
            }
            if let Some(shortcut) = shortcut {
                kbd { "{shortcut}" }
            }
        }
    }
}
