//! Public Markdown/payload editors and the retained read-only v1 document view.
use crate::styles::{self, Style};
use crate::{
    ComponentDocumentV2, EditorCatalog, EditorPayload,
    document::{
        BlockNode, COMPONENT_CODE, COMPONENT_DIVIDER, COMPONENT_HEADING, COMPONENT_LIST,
        COMPONENT_LIST_ITEM, COMPONENT_MENTION, COMPONENT_PARAGRAPH, COMPONENT_QUOTE,
        COMPONENT_TABLE, EditorDocument, InlineNode, Mark, NodeContent,
    },
    format::{DecodeOptions, DecodedDocument, FormatSourceState},
};
use dioxus::prelude::*;
use serde_json::Value;

#[component]
pub fn Editor(
    value: EditorPayload,
    output_format: String,
    catalog: EditorCatalog,
    on_change: EventHandler<EditorPayload>,
    #[props(default)] onfocus: Option<EventHandler<FocusEvent>>,
    #[props(default)] onblur: Option<EventHandler<FocusEvent>>,
    #[props(default)] readonly: bool,
    #[props(default)] external_revision: Option<u64>,
    #[props(default = "Document editor".to_string())] aria_label: String,
    #[props(default)] entity_links: Option<crate::EntityLinkExtension>,
    /// Shows images as links instead of loading them. Applies when `readonly`.
    #[props(default)]
    images_as_links: bool,
) -> Element {
    let input_catalog = catalog.clone();
    let decoded = use_memo(use_reactive((&value,), move |(value,)| {
        decode_editor_payload(&input_catalog, &value)
    }));
    let decoded = decoded.read().clone();
    let source_document = decoded
        .as_ref()
        .map(|decoded| decoded.document.clone())
        .unwrap_or_default();
    let projection = use_memo(use_reactive((&source_document,), move |(document,)| {
        crate::engine::markdown_blocks::to_blocks(&document)
    }));
    #[allow(unused_mut, unused_variables)]
    let mut error = use_signal(String::new);
    #[allow(unused_mut)]
    let mut last_emitted = use_signal(|| None::<EditorPayload>);
    let edited = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(None::<Edited>)));
    let Some(standard) = decoded.as_ref().ok() else {
        // The text itself is never hidden, and can be repaired.
        return rsx! {
            Style { css: styles::EDITOR }
            p { role: "status", class: "dxeditor__error", "This text can't be shown with its formatting." }
            if value.value.is_string() {
                SourceText { value, output_format, readonly, aria_label, on_change, onfocus, onblur }
            }
        };
    };
    if readonly {
        let mut document = standard.document.clone();
        if images_as_links {
            crate::image_links::link_component_images(&mut document);
        }
        return rsx! {
            Style { css: styles::READER }
            div { class: "dxeditor dxeditor--read-only", crate::render_v2::ReadOnlyDocumentV2 { document, entity_links } }
        };
    }
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    {
        let _ = (
            external_revision,
            entity_links,
            last_emitted,
            standard,
            projection,
            edited,
        );
        return rsx! {
            Style { css: styles::EDITOR }
            SourceText { value, output_format, readonly, aria_label, on_change, onfocus, onblur }
        };
    }
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    {
        // The editor's own value came back: go on with the document it was made of.
        let own = edited
            .borrow()
            .clone()
            .filter(|_| last_emitted.peek().as_ref() == Some(&value));
        let Edited {
            blocks,
            source_state,
        } = own.unwrap_or_else(|| Edited {
            blocks: projection.read().clone(),
            source_state: standard.source_state.clone(),
        });
        // The input catalog describes persisted standard nodes. The editing
        // schema has block containers and permits only persistable commands.
        let mut editing_catalog = EditorCatalog::markdown_notes();
        *editing_catalog.suggestions_mut() = catalog.suggestions().clone();
        let writing = catalog.clone();
        let write = std::rc::Rc::new(move |blocks: ComponentDocumentV2| {
            let (mut error, mut last_emitted) = (error, last_emitted);
            let standard = crate::engine::markdown_blocks::to_standard(&blocks);
            match encode_editor_payload(&writing, &standard, &output_format, source_state.clone()) {
                Ok(payload) => {
                    *edited.borrow_mut() = Some(Edited {
                        blocks,
                        source_state: source_state.clone(),
                    });
                    if last_emitted.peek().as_ref() != Some(&payload) {
                        last_emitted.set(Some(payload.clone()));
                        on_change.call(payload);
                    }
                    if !error.peek().is_empty() {
                        error.set(String::new());
                    }
                }
                Err(_) => error.set(crate::component_editor::NOT_SAVED.to_owned()),
            }
        });
        let keep = write.clone();
        rsx! {
            crate::ComponentEditor {
                document: blocks,
                catalog: editing_catalog,
                external_revision,
                read_only: readonly,
                aria_label,
                entity_links,
                onfocus,
                onblur,
                // The format decides what it can say: a text is not lost for a rule of the editor.
                on_invalid_change: move |change: crate::InvalidChange| match change {
                    crate::InvalidChange::Edit { document, .. } => keep(*document),
                    crate::InvalidChange::Replacement { .. } => error.set(change.to_string()),
                },
                on_change: move |change: crate::ComponentChange| write(change.document),
            }
            if !error().is_empty() { p { role: "status", class: "dxeditor__error", "{error}" } }
        }
    }
}

/// The text as it is stored, without formatting.
#[component]
fn SourceText(
    value: EditorPayload,
    output_format: String,
    readonly: bool,
    aria_label: String,
    on_change: EventHandler<EditorPayload>,
    onfocus: Option<EventHandler<FocusEvent>>,
    onblur: Option<EventHandler<FocusEvent>>,
) -> Element {
    let raw = value
        .value
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| value.value.to_string());
    rsx! {
        textarea {
            class: "dxeditor__textarea", aria_label, readonly, value: raw,
            onfocus: move |event| { if let Some(callback) = onfocus { callback.call(event); } },
            onblur: move |event| { if let Some(callback) = onblur { callback.call(event); } },
            oninput: move |event| {
                let payload = EditorPayload::new(output_format.clone(), Value::String(event.value()));
                on_change.call(payload);
            },
        }
    }
}

/// What the editor shows, and what it was read from: blocks that nobody changed keep that text.
#[derive(Clone)]
#[cfg_attr(not(all(feature = "web", target_arch = "wasm32")), allow(dead_code))]
struct Edited {
    blocks: ComponentDocumentV2,
    source_state: Option<FormatSourceState>,
}

fn decode_editor_payload(
    catalog: &EditorCatalog,
    payload: &EditorPayload,
) -> Result<DecodedDocument, String> {
    catalog
        .document_formats()
        .decode(
            payload,
            catalog.component_specs(),
            DecodeOptions {
                unknown_components: crate::UnknownComponentPolicy::PreserveOpaque,
                ..DecodeOptions::default()
            },
        )
        .map_err(|error| error.to_string())
}

#[cfg(any(test, all(feature = "web", target_arch = "wasm32")))]
fn encode_editor_payload(
    catalog: &EditorCatalog,
    document: &ComponentDocumentV2,
    format: &str,
    source_state: Option<FormatSourceState>,
) -> Result<EditorPayload, String> {
    catalog
        .document_formats()
        .encode(
            document,
            format,
            catalog.component_specs(),
            crate::EncodeOptions {
                source_state,
                ..Default::default()
            },
        )
        .map(|encoded| encoded.payload)
        .map_err(|error| error.to_string())
}

#[component]
pub fn MarkdownEditor(
    value: String,
    on_change: EventHandler<String>,
    #[props(default)] onfocus: Option<EventHandler<FocusEvent>>,
    #[props(default)] onblur: Option<EventHandler<FocusEvent>>,
    #[props(default)] catalog: EditorCatalog,
    #[props(default)] readonly: bool,
    #[props(default)] external_revision: Option<u64>,
    #[props(default)] entity_links: Option<crate::EntityLinkExtension>,
    /// Shows images as links instead of loading them. Applies when `readonly`.
    #[props(default)]
    images_as_links: bool,
) -> Element {
    rsx! { Editor {
        value: EditorPayload::new("markdown", Value::String(value)),
        output_format: "markdown".to_string(), catalog, readonly, external_revision,
        entity_links, images_as_links, onfocus, onblur,
        on_change: move |payload: EditorPayload| {
            if let Some(value) = payload.value.as_str() { on_change.call(value.to_string()); }
        },
    } }
}

#[component]
pub fn DocumentView(
    document: EditorDocument,
    #[props(default)] catalog: EditorCatalog,
    /// Shows images as links. Otherwise only their description is shown.
    #[props(default)]
    images_as_links: bool,
) -> Element {
    let _ = catalog;
    let mut document = document;
    if images_as_links {
        crate::image_links::link_images(&mut document);
    }
    rsx! { ReadOnlyDocument { document } }
}

#[component]
fn ReadOnlyDocument(document: EditorDocument) -> Element {
    rsx! {
        article { class: "dxeditor__document dxeditor__read-only",
            for block in document.blocks {
                ReadOnlyBlock { block }
            }
        }
    }
}

#[component]
fn ReadOnlyBlock(block: BlockNode) -> Element {
    let component = block.component.as_str();
    let level = block
        .attrs
        .get("level")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .clamp(1, 6);
    match component {
        COMPONENT_HEADING => match level {
            1 => rsx! { h1 { ReadOnlyContent { content: block.content } } },
            2 => rsx! { h2 { ReadOnlyContent { content: block.content } } },
            3 => rsx! { h3 { ReadOnlyContent { content: block.content } } },
            4 => rsx! { h4 { ReadOnlyContent { content: block.content } } },
            5 => rsx! { h5 { ReadOnlyContent { content: block.content } } },
            _ => rsx! { h6 { ReadOnlyContent { content: block.content } } },
        },
        COMPONENT_QUOTE => rsx! { blockquote { ReadOnlyContent { content: block.content } } },
        COMPONENT_CODE => rsx! { pre { code { "{block.text_content()}" } } },
        COMPONENT_DIVIDER => rsx! { hr {} },
        COMPONENT_LIST => {
            let ordered = block
                .attrs
                .get("ordered")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let task = block
                .attrs
                .get("task")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let NodeContent::Blocks(items) = block.content else {
                return rsx! {};
            };
            if ordered {
                rsx! { ol { for item in items { ReadOnlyListItem { block: item } } } }
            } else {
                rsx! { ul {
                    class: if task { "dxeditor__task-list" } else { "" },
                    for item in items { ReadOnlyListItem { block: item } }
                } }
            }
        }
        COMPONENT_TABLE => {
            let NodeContent::Table(table) = block.content else {
                return rsx! {};
            };
            rsx! {
                div { class: "dx-table-wrapper",
                    table {
                        tbody {
                            for row in table.rows {
                                tr {
                                    for cell in row.cells {
                                        td {
                                            for cell_block in cell.blocks {
                                                ReadOnlyBlock { block: cell_block }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        "opaque_markdown" | "opaque_markdown_block" => {
            let source = block
                .attrs
                .get("source")
                .and_then(Value::as_str)
                .unwrap_or_default();
            rsx! { pre { class: "dxeditor-engine__opaque", code { "{source}" } } }
        }
        COMPONENT_PARAGRAPH | COMPONENT_LIST_ITEM => {
            rsx! { p { ReadOnlyContent { content: block.content } } }
        }
        _ => rsx! { div { class: "dxeditor__fallback", "{block.text_content()}" } },
    }
}

#[component]
fn ReadOnlyListItem(block: BlockNode) -> Element {
    let checked = block.attrs.get("checked").and_then(Value::as_bool);
    rsx! {
        li {
            class: if checked.is_some() { "dxeditor__task-item" } else { "" },
            if let Some(checked) = checked {
                input { r#type: "checkbox", checked, disabled: true, aria_label: "Task complete" }
                div { class: "dxeditor__task-item-content",
                    ReadOnlyContent { content: block.content }
                }
            } else {
                ReadOnlyContent { content: block.content }
            }
        }
    }
}

#[component]
fn ReadOnlyContent(content: NodeContent) -> Element {
    match content {
        NodeContent::Inline(inline) => rsx! {
            for node in inline { ReadOnlyInline { node } }
        },
        NodeContent::Blocks(blocks) => rsx! {
            for block in blocks { ReadOnlyBlock { block } }
        },
        NodeContent::Table(_) | NodeContent::Void | NodeContent::Custom(_) => rsx! {},
    }
}

#[component]
fn ReadOnlyInline(node: InlineNode) -> Element {
    if node.component == COMPONENT_MENTION {
        return rsx! { span { class: "dxeditor-engine__mention", "@{node.text}" } };
    }
    render_marked_text(node.text, &node.marks, 0)
}

fn render_marked_text(text: String, marks: &[Mark], index: usize) -> Element {
    let Some(mark) = marks.get(index) else {
        return rsx! { "{text}" };
    };
    let child = render_marked_text(text, marks, index + 1);
    match mark.component.as_str() {
        "bold" => rsx! { strong { {child} } },
        "italic" => rsx! { em { {child} } },
        "strike" => rsx! { del { {child} } },
        "code" => rsx! { code { {child} } },
        "link" => {
            let href = mark
                .attrs
                .get("href")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if safe_link_url(href) {
                rsx! { a { href, rel: "noopener noreferrer", {child} } }
            } else {
                child
            }
        }
        _ => child,
    }
}

fn safe_link_url(url: &str) -> bool {
    crate::is_browser_url(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_payloads_remain_decodable_through_the_format_registry() {
        let payload = EditorPayload::new(
            crate::document::DOCUMENT_SCHEMA_V1,
            serde_json::to_value(EditorDocument::plain_text("hello")).unwrap(),
        );
        let catalog = EditorCatalog::default();
        let document = decode_editor_payload(&catalog, &payload).unwrap().document;
        assert_eq!(document.text_content(), "hello");
        let encoded = encode_editor_payload(
            &catalog,
            &document,
            crate::document::DOCUMENT_SCHEMA_V1,
            None,
        )
        .unwrap();
        let restored: EditorDocument = serde_json::from_value(encoded.value).unwrap();
        assert_eq!(restored.text_content(), "hello");
    }
}
