//! Read-only documents that name their images instead of loading them, for text
//! from authors who must not make a reader's browser contact an address.
use serde_json::{Value, json};

use crate::{
    BlockNode, ComponentDocumentV2, ComponentMark, ComponentNode, EditorDocument, InlineNode, Mark,
    NodeContent, document_v2::COMPONENT_IMAGE,
};

fn source(attrs: &crate::AttributeMap) -> &str {
    attrs.get("src").and_then(Value::as_str).unwrap_or_default()
}

/// The visible text of an image without a description is its address.
fn label<'a>(description: &'a str, source: &'a str) -> &'a str {
    if description.trim().is_empty() {
        source
    } else {
        description
    }
}

/// Replaces every image by a link to it. An image that is itself linked keeps
/// that link.
pub(crate) fn link_images(document: &mut EditorDocument) {
    fn inline(node: &mut InlineNode) {
        if node.component != COMPONENT_IMAGE {
            return;
        }
        let source = source(&node.attrs).to_string();
        let mut text = InlineNode::text(node.id.clone(), label(&node.text, &source));
        text.marks = std::mem::take(&mut node.marks);
        if !text.marks.iter().any(|mark| mark.component == "link") {
            text.marks.push(Mark::link(source));
        }
        *node = text;
    }
    fn block(node: &mut BlockNode) {
        match &mut node.content {
            NodeContent::Inline(nodes) => nodes.iter_mut().for_each(inline),
            NodeContent::Blocks(blocks) => blocks.iter_mut().for_each(block),
            NodeContent::Table(table) => {
                for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                    cell.blocks.iter_mut().for_each(block);
                }
            }
            NodeContent::Void | NodeContent::Custom(_) => {}
        }
    }
    document.blocks.iter_mut().for_each(block);
}

/// The same for component documents.
pub(crate) fn link_component_images(document: &mut ComponentDocumentV2) {
    fn visit(node: &mut ComponentNode) {
        if node.kind.0 == COMPONENT_IMAGE {
            let source = source(&node.attrs).to_string();
            let alt = node
                .attrs
                .get("alt")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let mut text = ComponentNode::text(label(alt, &source));
            text.marks = std::mem::take(&mut node.marks);
            if !text.marks.iter().any(|mark| mark.kind.0 == "link") {
                let mut link = ComponentMark::new("link");
                link.attrs.insert("href".into(), json!(source));
                text.marks.push(link);
            }
            *node = text;
            return;
        }
        node.content.iter_mut().for_each(visit);
    }
    visit(&mut document.root);
}

#[cfg(all(test, feature = "markdown"))]
mod tests {
    use crate::{DocumentView, MarkdownEditor, markdown::parse_markdown};
    use dioxus::prelude::*;

    const TEXT: &str = "Before ![plan](https://example.com/a.png) \
        ![](https://example.com/b.png) \
        [![badge](https://example.com/c.png)](https://example.com/build)\n\n\
        | h |\n| --- |\n| ![cell](https://example.com/d.png) |";

    fn view() -> Element {
        rsx! {
            DocumentView { document: parse_markdown(TEXT), images_as_links: true }
        }
    }

    fn editor() -> Element {
        rsx! {
            MarkdownEditor { value: TEXT, readonly: true, images_as_links: true, on_change: |_| {} }
        }
    }

    #[test]
    fn linked_images_are_named_but_never_loaded() {
        // The parser of the editor drops the link around an image, so its own address stays.
        for (app, badge) in [
            (view as fn() -> Element, "https://example.com/build"),
            (editor, "https://example.com/c.png"),
        ] {
            let mut dom = VirtualDom::new(app);
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            assert!(!html.contains("<img"), "{html}");
            for (address, text) in [
                ("https://example.com/a.png", "plan"),
                ("https://example.com/b.png", "https://example.com/b.png"),
                (badge, "badge"),
                ("https://example.com/d.png", "cell"),
            ] {
                let link = html
                    .split("<a ")
                    .find(|link| link.contains(&format!("href=\"{address}\"")))
                    .unwrap_or_else(|| panic!("no link to {address}: {html}"));
                assert!(link.split("</a>").next().unwrap().contains(text), "{link}");
            }
        }
    }
}
