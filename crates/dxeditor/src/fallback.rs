//! Native components retain useful viewing/editing without browser editor APIs.
use crate::{
    ComponentCatalog, ComponentDocumentV2, ComponentNode, EditorCatalog, EntityLinkExtension,
    PlainTextFallback,
};
use dioxus::prelude::*;

#[component]
pub(crate) fn BlockDocumentFallback(
    document: ComponentDocumentV2,
    catalog: EditorCatalog,
    entity_links: Option<EntityLinkExtension>,
    read_only: bool,
) -> Element {
    let mut document = document;
    for group in &mut document.root.content {
        group.content = crate::engine::containers::flatten(
            std::mem::take(&mut group.content),
            catalog.component_specs(),
        );
    }
    let mut standard = crate::engine::markdown_blocks::to_standard(&document);
    describe_islands(&mut standard.root, catalog.component_specs());
    rsx! {
        crate::render_v2::ReadOnlyDocumentV2 {document: standard, entity_links}
        if !read_only { p { class: "dxeditor__native-notice", role: "note", "Editing requires the web build." } }
    }
}

fn describe_islands(node: &mut ComponentNode, catalog: &ComponentCatalog) {
    if let Some(spec) = catalog
        .spec(&node.kind)
        .filter(|spec| spec.island.is_some())
    {
        let declared = match &spec.plain_text {
            PlainTextFallback::Attribute(name) => node.attrs.get(name),
            _ => None,
        };
        let label = declared
            .or_else(|| node.attrs.get("title"))
            .or_else(|| node.attrs.get("url"))
            .or_else(|| node.attrs.get("entity"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or(match &spec.plain_text {
                PlainTextFallback::Fixed(text) => text,
                _ => &spec.label,
            })
            .to_string();
        node.attrs
            .insert("fallback".into(), serde_json::Value::String(label));
    }
    for child in &mut node.content {
        describe_islands(child, catalog);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AttributeSpec, AttributeType, ComponentSpec, IslandSpec};

    #[test]
    fn application_blocks_are_named_where_they_cannot_be_drawn() {
        for (fallback, expected) in [
            (PlainTextFallback::Attribute("summary".into()), "Sales"),
            (PlainTextFallback::Fixed("A chart".into()), "A chart"),
            (PlainTextFallback::None, "Chart"),
        ] {
            let mut catalog = EditorCatalog::block_document();
            let mut spec = ComponentSpec::island("chart", "Chart", IslandSpec::default())
                .attribute("summary", AttributeSpec::optional(AttributeType::String));
            spec.plain_text = fallback;
            catalog.register_block(spec).unwrap();
            let mut node = ComponentNode::new("chart");
            node.attrs.insert("summary".into(), "Sales".into());
            let document =
                crate::engine::model::document(vec![crate::engine::model::block_node(node)]);
            let mut dom = VirtualDom::new_with_props(
                BlockDocumentFallback,
                BlockDocumentFallbackProps {
                    document,
                    catalog,
                    entity_links: None,
                    read_only: true,
                },
            );
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            assert!(html.contains(expected), "{html}");
        }
    }
}
