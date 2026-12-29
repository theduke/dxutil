//! What only the page itself can tell or do, with `web-sys`. Elsewhere these functions do
//! nothing, and their callers have something simpler.
use crate::CodeSelection;
use dioxus::prelude::*;
use std::ops::Range;

#[cfg(all(feature = "web", target_arch = "wasm32"))]
mod imp {
    use super::*;
    use dioxus::web::WebEventExt;
    use wasm_bindgen::JsCast;
    use web_sys::{Element, HtmlDocument, HtmlElement, HtmlTextAreaElement, Node};

    pub(crate) const HERE: bool = true;

    fn element<T: JsCast>(node: &MountedData) -> Option<T> {
        node.try_as_web_event()?.dyn_into().ok()
    }

    /// The marked text of a text area, or its caret, in bytes of `text`.
    pub(crate) fn marked(node: &MountedData, text: &str) -> Option<Range<usize>> {
        let area: HtmlTextAreaElement = element(node)?;
        let start = area.selection_start().ok()??;
        let end = area.selection_end().ok()??;
        Some(super::byte_at(text, start as usize)..super::byte_at(text, end as usize))
    }

    pub(crate) fn mark(node: &MountedData, text: &str, range: Range<usize>) {
        let Some(area) = element::<HtmlTextAreaElement>(node) else {
            return;
        };
        let (start, end) = (
            super::utf16_at(text, range.start),
            super::utf16_at(text, range.end),
        );
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = area.focus_with_options(&options);
        let _ = area.set_selection_range(start as u32, end as u32);
    }

    /// Types over a part of a text area, as if the person had done it: it can be undone, and
    /// the `input` event follows. That event must not come within another one, so all this
    /// happens right after the current one.
    pub(crate) fn type_over(
        node: &MountedData,
        text: &str,
        range: Range<usize>,
        new: String,
        then: Range<usize>,
    ) {
        let Some(area) = element::<HtmlTextAreaElement>(node) else {
            return;
        };
        let units = |byte| super::utf16_at(text, byte) as u32;
        let (start, end) = (units(range.start), units(range.end));
        wasm_bindgen_futures::spawn_local(async move {
            let document = area
                .owner_document()
                .and_then(|document| document.dyn_into::<HtmlDocument>().ok());
            let _ = area.focus();
            let _ = area.set_selection_range(start, end);
            let typed = document.is_some_and(|document| {
                let command = if new.is_empty() {
                    "delete"
                } else {
                    "insertText"
                };
                document
                    .exec_command_with_show_ui_and_value(command, false, &new)
                    .unwrap_or(false)
            });
            if !typed {
                let _ = area.set_range_text_with_start_and_end(&new, start, end);
                let init = web_sys::EventInit::new();
                init.set_bubbles(true);
                if let Ok(event) = web_sys::Event::new_with_event_init_dict("input", &init) {
                    let _ = area.dispatch_event(&event);
                }
            }
            let after = area.value();
            let units = |byte| super::utf16_at(&after, byte) as u32;
            let _ = area.set_selection_range(units(then.start), units(then.end));
        });
    }

    /// The marked text in the lines of a viewer.
    pub(crate) fn marked_lines(host: &MountedData) -> Option<CodeSelection> {
        fn row(node: Option<Node>) -> Option<HtmlElement> {
            let node = node?;
            let element = match node.dyn_ref::<Element>() {
                Some(element) => element.clone(),
                None => node.parent_element()?,
            };
            element.closest("[data-line]").ok()??.dyn_into().ok()
        }
        let host: Element = element(host)?;
        let marked = web_sys::window()?.get_selection().ok()??;
        if marked.is_collapsed() {
            return None;
        }
        let (from, to) = (row(marked.anchor_node())?, row(marked.focus_node())?);
        if !host.contains(Some(&from)) || !host.contains(Some(&to)) {
            return None;
        }
        let line = |row: &HtmlElement| row.get_attribute("data-line")?.parse::<u32>().ok();
        let (from, to) = (line(&from)?, line(&to)?);
        let part = marked.get_range_at(0).ok()?.clone_contents().ok()?;
        let numbers = part.query_selector_all(".dxhighlight-number").ok()?;
        for number in (0..numbers.length()).filter_map(|index| numbers.item(index)) {
            if let Some(parent) = number.parent_node() {
                let _ = parent.remove_child(&number);
            }
        }
        Some(CodeSelection {
            start_line: from.min(to),
            end_line: from.max(to),
            text: part.text_content().unwrap_or_default(),
        })
    }
}

#[cfg(not(all(feature = "web", target_arch = "wasm32")))]
mod imp {
    use super::*;

    pub(crate) const HERE: bool = false;

    pub(crate) fn marked(_: &MountedData, _: &str) -> Option<Range<usize>> {
        None
    }
    pub(crate) fn mark(_: &MountedData, _: &str, _: Range<usize>) {}
    pub(crate) fn type_over(_: &MountedData, _: &str, _: Range<usize>, _: String, _: Range<usize>) {
    }
    pub(crate) fn marked_lines(_: &MountedData) -> Option<CodeSelection> {
        None
    }
}

pub(crate) use imp::*;

/// The byte where this UTF-16 unit of a text starts.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn byte_at(text: &str, unit: usize) -> usize {
    let mut units = 0;
    for (byte, char) in text.char_indices() {
        if units >= unit {
            return byte;
        }
        units += char.len_utf16();
    }
    text.len()
}

/// The UTF-16 unit that starts at this byte of a text.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn utf16_at(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_of_the_browser_and_bytes_agree() {
        let text = "é😀x";
        for (unit, byte) in [(0, 0), (1, 2), (3, 6), (4, 7)] {
            assert_eq!(byte_at(text, unit), byte);
            assert_eq!(utf16_at(text, byte), unit);
        }
        // Within a pair, and behind the end.
        assert_eq!(byte_at(text, 2), 6);
        assert_eq!(byte_at(text, 9), 7);
    }
}
