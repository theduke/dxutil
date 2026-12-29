//! Links and images with an address that an editor may not use, such as `ftp:` or a path to an
//! image. The text around them stays editable, and they stay in the file as they were.
use serde_json::Value;

use super::{
    MarkdownV2Parser,
    inline::{InlineText, Place},
};
use crate::{
    ComponentMark, ComponentNode, FormatError,
    component_spec::{is_safe_media_url, is_safe_url},
    document_v2::{
        COMPONENT_HEADING_V2, COMPONENT_IMAGE, COMPONENT_OPAQUE_MARKDOWN_INLINE,
        COMPONENT_TABLE_CELL_V2, COMPONENT_TABLE_HEADER,
    },
};

pub(super) fn keep_as_source(
    node: &mut ComponentNode,
    parser: &mut MarkdownV2Parser<'_>,
) -> Result<(), FormatError> {
    let place = match node.kind.0.as_str() {
        // What stands in a cell is written into its line by the cell.
        COMPONENT_HEADING_V2 | COMPONENT_TABLE_CELL_V2 | COMPONENT_TABLE_HEADER => Place::Heading,
        _ => Place::Paragraph { begins_item: false },
    };
    let mut rest = std::mem::take(&mut node.content).into_iter().peekable();
    while let Some(mut child) = rest.next() {
        let Some(refused) = Refused::of(&child) else {
            keep_as_source(&mut child, parser)?;
            node.content.push(child);
            continue;
        };
        let mut run = vec![child];
        if let Refused::Link(_) = refused {
            while let Some(next) = rest.next_if(|next| Refused::of(next).as_ref() == Some(&refused))
            {
                run.push(next);
            }
        }
        let source = InlineText::new(&run, place)?.write();
        if source.is_empty() {
            continue;
        }
        node.content
            .push(parser.opaque(COMPONENT_OPAQUE_MARKDOWN_INLINE, source, "address"));
    }
    Ok(())
}

#[derive(PartialEq)]
enum Refused {
    Image,
    Link(ComponentMark),
}

impl Refused {
    fn of(node: &ComponentNode) -> Option<Self> {
        let address = |attrs: &crate::AttributeMap, name: &str| {
            let address = attrs.get(name).and_then(Value::as_str);
            address.unwrap_or_default().to_owned()
        };
        let mut links = node.marks.iter().filter(|mark| mark.kind.0 == "link");
        if let Some(link) = links.find(|mark| !is_safe_url(&address(&mark.attrs, "href"))) {
            return Some(Self::Link(link.clone()));
        }
        let is_image = node.kind.0 == COMPONENT_IMAGE;
        (is_image && !is_safe_media_url(&address(&node.attrs, "src"))).then_some(Self::Image)
    }
}
