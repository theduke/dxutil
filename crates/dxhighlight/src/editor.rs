use crate::{CodeSelection, LineTarget, browser, styles::Style};
use dioxus::html::geometry::PixelsVector2D;
use dioxus::prelude::*;
use std::rc::Rc;

const LINE_HEIGHT: f64 = 20.0;

/// A plain textarea for source text, styled like [`crate::CodeView`]. Text is
/// kept verbatim apart from the browser's LF normalization. `goto` moves the
/// caret and scrolls; `on_selection` reports the selected lines. Only a browser
/// (feature `web`) tells the selection and sets the caret, elsewhere `goto`
/// scrolls. Ctrl/Cmd+S calls `on_save`.
#[component]
pub fn TextEditor(
    value: String,
    on_input: EventHandler<String>,
    #[props(default)] on_save: Option<EventHandler<()>>,
    #[props(default)] goto: Option<LineTarget>,
    #[props(default)] on_selection: Option<EventHandler<CodeSelection>>,
    #[props(default)] read_only: bool,
    #[props(default)] wrap: bool,
    #[props(default)] label: Option<String>,
) -> Element {
    let mut node = use_signal(|| None::<Rc<MountedData>>);
    // `value` may be only what the editor started with, so this is what it has now.
    let mut text = use_hook(|| CopyValue::new(value.clone()));
    let mut given = use_hook(|| CopyValue::new(value.clone()));
    if *given.peek() != value {
        given.set(value.clone());
        text.set(value.clone());
    }
    use_effect(use_reactive((&goto,), move |(goto,)| {
        if let (Some(target), Some(node)) = (goto, node()) {
            let text = text.peek().clone();
            spawn(async move { go_to(node, text, target).await });
        }
    }));
    rsx! {
        Style {}
        textarea {
            class: "dxhighlight-editor",
            aria_label: label.unwrap_or_else(|| "Text".into()),
            spellcheck: false,
            wrap: if wrap { "soft" } else { "off" },
            readonly: read_only,
            value,
            onmounted: move |event| node.set(Some(event.data())),
            oninput: move |event| {
                text.set(event.value());
                on_input.call(event.value());
            },
            onselect: move |_| {
                let (Some(handler), Some(node)) = (on_selection, node.peek().clone()) else { return };
                let text = text.peek();
                if let Some(range) = browser::marked(&node, &text) {
                    let line = |byte: usize| text[..byte].matches('\n').count() as u32 + 1;
                    handler.call(CodeSelection {
                        start_line: line(range.start),
                        end_line: line(range.end),
                        text: text[range].to_owned(),
                    });
                }
            },
            onkeydown: move |event| {
                if let Some(on_save) = on_save
                    && (event.modifiers().ctrl() || event.modifiers().meta())
                    && event.key() == Key::Character("s".into())
                {
                    event.prevent_default();
                    on_save.call(());
                }
            },
        }
    }
}

async fn go_to(node: Rc<MountedData>, text: String, target: LineTarget) {
    let byte = byte_of(&text, &target);
    let line = text[..byte].matches('\n').count() as f64;
    if browser::HERE {
        browser::mark(&node, &text, byte..byte);
    } else {
        let _ = node.set_focus(true).await;
    }
    let height = node
        .get_client_rect()
        .await
        .map_or(0.0, |rect| rect.size.height);
    let top = (line * LINE_HEIGHT - height / 2.0).max(0.0);
    let _ = node
        .scroll(PixelsVector2D::new(0.0, top), ScrollBehavior::Instant)
        .await;
}

/// The byte of a place in a text; one behind its end is the end of its line, or of the text.
pub(crate) fn byte_of(text: &str, target: &LineTarget) -> usize {
    let line = target.line.saturating_sub(1) as usize;
    let start = match line {
        0 => 0,
        line => text
            .match_indices('\n')
            .nth(line - 1)
            .map_or_else(|| text.rfind('\n').map_or(0, |at| at + 1), |(at, _)| at + 1),
    };
    let rest = text[start..].split(['\n', '\r']).next().unwrap_or_default();
    let column = target.column.unwrap_or(1).saturating_sub(1) as usize;
    start
        + rest
            .char_indices()
            .nth(column)
            .map_or(rest.len(), |(at, _)| at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_stay_within_the_text() {
        let text = "ab\r\nécd\n";
        for (line, column, byte) in [
            (1, None, 0),
            (1, Some(9), 2),
            (2, Some(2), 6),
            (2, Some(9), 8),
            (3, Some(4), 9),
            (9, None, 9),
        ] {
            assert_eq!(
                byte_of(text, &LineTarget { line, column }),
                byte,
                "{line}:{column:?}"
            );
        }
    }
}
