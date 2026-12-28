//! Writes blocks as Markdown.
use serde_json::{Map, Value, json};

use super::{
    inline::{InlineText, Place},
    longest_backtick_run, required_source, unsupported,
};
use crate::{
    ComponentDocumentV2, ComponentNode, FORMAT_MARKDOWN, FormatError,
    document_v2::{
        COMPONENT_BLOCKQUOTE, COMPONENT_BULLET_LIST, COMPONENT_CODE_BLOCK, COMPONENT_HEADING_V2,
        COMPONENT_IMAGE, COMPONENT_LIST_ITEM_V2, COMPONENT_OPAQUE_MARKDOWN_BLOCK,
        COMPONENT_OPAQUE_MARKDOWN_INLINE, COMPONENT_ORDERED_LIST, COMPONENT_PARAGRAPH_V2,
        COMPONENT_TABLE_CELL_V2, COMPONENT_TABLE_HEADER, COMPONENT_TABLE_ROW_V2,
        COMPONENT_TABLE_V2, COMPONENT_TASK_ITEM, COMPONENT_TASK_LIST, COMPONENT_THEMATIC_BREAK,
    },
};

pub(super) const PARAGRAPH: Place = Place::Paragraph { begins_item: false };

pub(super) fn document(document: &ComponentDocumentV2) -> Result<String, FormatError> {
    blocks(&document.root.content, PARAGRAPH)
}

/// `first` is the place of the text of the first block.
fn blocks(nodes: &[ComponentNode], first: Place) -> Result<String, FormatError> {
    let mut result = String::new();
    let mut previous: Option<(&ComponentNode, ListSign)> = None;
    for (index, node) in nodes.iter().enumerate() {
        let sign = ListSign::after(previous, node);
        let text = block(node, if index == 0 { first } else { PARAGRAPH }, sign)?;
        // The place where somebody has not written yet has no Markdown.
        if text.is_empty() {
            continue;
        }
        if !result.is_empty() {
            let is_same_list = previous.is_some_and(|(previous, _)| {
                is_unordered(previous) && is_unordered(node) && previous.kind != node.kind
            });
            let is_nested_list = matches!(first, Place::Paragraph { begins_item: true })
                && can_follow_text(node, &text)
                && previous.map_or(Ok(false), |(previous, _)| is_text(previous))?;
            result.push_str(if is_same_list || is_nested_list {
                "\n"
            } else {
                "\n\n"
            });
        }
        result.push_str(&text);
        previous = Some((node, sign));
    }
    Ok(result)
}

/// Whether a line below the block ends it, which HTML goes on over.
fn is_text(node: &ComponentNode) -> Result<bool, FormatError> {
    let said = meaning(std::slice::from_ref(node))?;
    Ok(said
        .last()
        .is_some_and(|node| node.kind.0 == COMPONENT_PARAGRAPH_V2))
}

fn is_unordered(node: &ComponentNode) -> bool {
    matches!(
        node.kind.0.as_str(),
        COMPONENT_BULLET_LIST | COMPONENT_TASK_LIST
    )
}

/// Whether a list is seen as one directly below a line of text.
fn can_follow_text(list: &ComponentNode, text: &str) -> bool {
    let first_line = text.lines().next().unwrap_or_default();
    let has_text = first_line.trim_end().contains(' ');
    let starts_at_one = list.attrs.get("start").and_then(Value::as_u64).unwrap_or(1) == 1;
    has_text && (is_unordered(list) || list.kind.0 == COMPONENT_ORDERED_LIST && starts_at_one)
}

/// Two lists of one kind below each other need different signs to stay two lists.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ListSign {
    Usual,
    Other,
}

impl ListSign {
    fn after(previous: Option<(&ComponentNode, Self)>, node: &ComponentNode) -> Self {
        match previous {
            Some((previous, sign)) if previous.kind == node.kind => match sign {
                Self::Usual => Self::Other,
                Self::Other => Self::Usual,
            },
            Some((previous, sign)) if is_unordered(previous) && is_unordered(node) => sign,
            _ => Self::Usual,
        }
    }
}

fn block(node: &ComponentNode, place: Place, sign: ListSign) -> Result<String, FormatError> {
    Ok(match node.kind.0.as_str() {
        COMPONENT_PARAGRAPH_V2 => InlineText::new(&node.content, place)?.write(),
        COMPONENT_HEADING_V2 => {
            let text = InlineText::new(&node.content, Place::Heading)?.write();
            format!("{} {text}", "#".repeat(heading_level(node)))
                .trim_end_matches(' ')
                .to_owned()
        }
        COMPONENT_BLOCKQUOTE => prefix_lines(&blocks(&node.content, PARAGRAPH)?, "> ", "> "),
        COMPONENT_CODE_BLOCK => code_block(node),
        COMPONENT_THEMATIC_BREAK => "---".to_owned(),
        COMPONENT_BULLET_LIST | COMPONENT_ORDERED_LIST | COMPONENT_TASK_LIST => list(node, sign)?,
        COMPONENT_TABLE_V2 => table(node)?,
        COMPONENT_OPAQUE_MARKDOWN_BLOCK => required_source(node)?.trim_end().to_owned(),
        other => return Err(unsupported(other, node)),
    })
}

fn heading_level(node: &ComponentNode) -> usize {
    let level = node.attrs.get("level").and_then(Value::as_u64);
    level.unwrap_or(1).clamp(1, 6) as usize
}

fn code_block(node: &ComponentNode) -> String {
    let code = node.text_content();
    let info = node
        .attrs
        .get("info")
        .and_then(Value::as_str)
        .unwrap_or_default();
    // An info with backticks cannot stand after backticks.
    let (sign, longest) = if info.contains('`') {
        (
            "~",
            code.split(|c| c != '~').map(str::len).max().unwrap_or(0),
        )
    } else {
        ("`", longest_backtick_run(&code))
    };
    let fence = sign.repeat((longest + 1).max(3));
    let info = super::inline::escape_verbatim(info.trim(), &[]);
    format!("{fence}{info}\n{code}\n{fence}")
}

/// Puts `first` before the first line and `others` before the others, without spaces at the end.
fn prefix_lines(text: &str, first: &str, others: &str) -> String {
    let mut lines = text.split('\n');
    let mut result = format!("{first}{}", lines.next().unwrap_or_default());
    if text.is_empty() {
        result.truncate(result.trim_end().len());
    }
    for line in lines {
        result.push('\n');
        result.push_str(if line.is_empty() {
            others.trim_end()
        } else {
            others
        });
        result.push_str(line);
    }
    result
}

fn list(node: &ComponentNode, sign: ListSign) -> Result<String, FormatError> {
    let start = node.attrs.get("start").and_then(Value::as_u64).unwrap_or(1);
    let mut items = Vec::new();
    for (index, item) in node.content.iter().enumerate() {
        let task = match item.kind.0.as_str() {
            COMPONENT_LIST_ITEM_V2 => "",
            COMPONENT_TASK_ITEM if is_checked(item) => "[x] ",
            COMPONENT_TASK_ITEM => "[ ] ",
            other => return Err(unsupported(other, item)),
        };
        let marker = match (node.kind.0 == COMPONENT_ORDERED_LIST, sign) {
            (true, ListSign::Usual) => format!("{}. ", start + index as u64),
            (true, ListSign::Other) => format!("{}) ", start + index as u64),
            (false, ListSign::Usual) => "- ".to_owned(),
            (false, ListSign::Other) => "* ".to_owned(),
        };
        let indent = " ".repeat(marker.len());
        let place = Place::Paragraph {
            begins_item: task.is_empty(),
        };
        let mut content = item.content.clone();
        if let Some((_, inner)) = content.split_last_mut() {
            for quote in inner
                .iter_mut()
                .filter(|block| block.kind.0 == COMPONENT_BLOCKQUOTE)
            {
                fill_empty_end(quote)?;
            }
        }
        let body = blocks(&content, place)?;
        items.push(if body.is_empty() && !task.is_empty() {
            // A task is one only with the space after it.
            format!("{marker}{task}")
        } else if body.is_empty() || begins_beside_marker(item, place, !task.is_empty()) {
            prefix_lines(&body, &format!("{marker}{task}"), &indent)
        } else {
            let first = format!("{marker}{task}");
            format!(
                "{}\n{}",
                first.trim_end(),
                prefix_lines(&body, &indent, &indent)
            )
        });
    }
    Ok(items.join("\n"))
}

/// The parser (pulldown-cmark 0.13.4) ends the items around a quote whose last line is an empty
/// item, so such an item gets a space that is written as a sign.
fn fill_empty_end(node: &mut ComponentNode) -> Result<(), FormatError> {
    if !matches!(
        node.kind.0.as_str(),
        COMPONENT_BLOCKQUOTE
            | COMPONENT_BULLET_LIST
            | COMPONENT_ORDERED_LIST
            | COMPONENT_TASK_LIST
            | COMPONENT_LIST_ITEM_V2
            | COMPONENT_TASK_ITEM
    ) {
        return Ok(());
    }
    let is_item = matches!(
        node.kind.0.as_str(),
        COMPONENT_LIST_ITEM_V2 | COMPONENT_TASK_ITEM
    );
    if is_item && meaning(&node.content)?.is_empty() {
        let mut space = ComponentNode::new(COMPONENT_OPAQUE_MARKDOWN_INLINE);
        space.attrs.insert("source".to_owned(), json!("&#32;"));
        node.content = vec![ComponentNode::container(
            COMPONENT_PARAGRAPH_V2,
            None,
            vec![space],
        )];
        return Ok(());
    }
    node.content.last_mut().map_or(Ok(()), fill_empty_end)
}

/// Whether the first block of an item can stand in the line of its marker. `- ---` is a line and
/// `- - -` too, and behind the box of a task everything is text.
fn begins_beside_marker(item: &ComponentNode, place: Place, is_task: bool) -> bool {
    item.content.first().is_some_and(|first| {
        let is_possible = match first.kind.0.as_str() {
            COMPONENT_PARAGRAPH_V2 => true,
            COMPONENT_THEMATIC_BREAK
            | COMPONENT_BULLET_LIST
            | COMPONENT_ORDERED_LIST
            | COMPONENT_TASK_LIST => false,
            _ => !is_task,
        };
        is_possible && block(first, place, ListSign::Usual).is_ok_and(|text| !text.is_empty())
    })
}

fn is_checked(item: &ComponentNode) -> bool {
    item.attrs
        .get("checked")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn table(node: &ComponentNode) -> Result<String, FormatError> {
    let Some(header) = node.content.first() else {
        return Ok(String::new());
    };
    let invalid = |message: String| FormatError::InvalidPayload {
        format: FORMAT_MARKDOWN.to_string(),
        message,
    };
    if header
        .content
        .iter()
        .any(|cell| cell.kind.0 != COMPONENT_TABLE_HEADER)
    {
        return Err(invalid("Markdown tables require a header row".to_string()));
    }
    for cell in node.content.iter().flat_map(|row| &row.content) {
        let span = |name: &str| cell.attrs.get(name).and_then(Value::as_u64).unwrap_or(1);
        if span("colspan") != 1 || span("rowspan") != 1 || cell.attrs.contains_key("colwidth") {
            let id = cell.id.as_ref().map_or("<missing>", |id| id.0.as_str());
            return Err(invalid(format!(
                "table cell '{id}' uses spans or widths that Markdown cannot persist"
            )));
        }
    }
    let line = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
    let alignments = header.content.iter().map(|cell| {
        match cell.attrs.get("alignment").and_then(Value::as_str) {
            Some("left") => ":---",
            Some("center") => ":---:",
            Some("right") => "---:",
            _ => "---",
        }
        .to_owned()
    });
    let mut lines = Vec::new();
    for row in &node.content {
        let cells = row
            .content
            .iter()
            .map(|cell| Ok(InlineText::new(&cell_text(cell), Place::Cell)?.write()));
        lines.push(line(cells.collect::<Result<_, FormatError>>()?));
    }
    lines.insert(1, line(alignments.collect()));
    Ok(lines.join("\n"))
}

/// The text of all paragraphs of a cell, which is one line in Markdown.
fn cell_text(cell: &ComponentNode) -> Vec<ComponentNode> {
    let paragraphs = cell
        .content
        .iter()
        .map(|paragraph| paragraph.content.clone());
    let paragraphs = paragraphs.collect::<Vec<_>>();
    paragraphs.join(&ComponentNode::new(
        crate::document_v2::COMPONENT_HARD_BREAK,
    ))
}

/// What Markdown says about the blocks: without identities, attributes of other formats, empty
/// paragraphs and spaces that no reader sees. Two texts mean the same if this is equal.
pub(super) fn meaning(nodes: &[ComponentNode]) -> Result<Vec<ComponentNode>, FormatError> {
    let mut result = Vec::new();
    for node in nodes {
        let kind = node.kind.0.as_str();
        let mut meaning = ComponentNode::new(kind);
        let mut keep = |name: &str, value: Value| {
            meaning.attrs.insert(name.to_owned(), value);
        };
        match kind {
            COMPONENT_PARAGRAPH_V2 | COMPONENT_HEADING_V2 => {
                text_blocks(node, &mut result)?;
                continue;
            }
            COMPONENT_CODE_BLOCK => {
                let info = node
                    .attrs
                    .get("info")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                keep("info", json!(info.trim()));
                meaning.content = vec![ComponentNode::text(node.text_content())];
            }
            COMPONENT_OPAQUE_MARKDOWN_BLOCK => {
                keep("source", json!(required_source(node)?.trim_end()))
            }
            COMPONENT_TABLE_V2 | COMPONENT_TABLE_ROW_V2 => {
                meaning.content = self::meaning(&node.content)?
            }
            COMPONENT_TABLE_HEADER | COMPONENT_TABLE_CELL_V2 => {
                keep(
                    "alignment",
                    node.attrs.get("alignment").cloned().unwrap_or_default(),
                );
                meaning.content = InlineText::new(&cell_text(node), Place::Cell)?.into_nodes();
            }
            _ => {
                if kind == COMPONENT_ORDERED_LIST {
                    keep(
                        "start",
                        node.attrs.get("start").cloned().unwrap_or(json!(1)),
                    );
                }
                if kind == COMPONENT_TASK_ITEM {
                    keep("checked", json!(is_checked(node)));
                }
                meaning.content = self::meaning(&node.content)?;
            }
        }
        result.push(meaning);
    }
    Ok(result)
}

/// A paragraph with images is the same as the paragraphs and images that the editor makes of it.
fn text_blocks(node: &ComponentNode, result: &mut Vec<ComponentNode>) -> Result<(), FormatError> {
    let place = if node.kind.0 == COMPONENT_HEADING_V2 {
        Place::Heading
    } else {
        PARAGRAPH
    };
    let attrs = match place {
        Place::Heading => Map::from_iter([("level".to_owned(), json!(heading_level(node)))]),
        _ => Map::new(),
    };
    let is_image = |node: &ComponentNode| node.kind.0 == COMPONENT_IMAGE;
    let is_alone = node.content.len() < 2;
    let count_before = result.len();
    for part in node
        .content
        .chunk_by(|one, other| !is_image(one) && !is_image(other))
    {
        let mut text = if part.iter().any(is_image) && !is_alone {
            ComponentNode::new(COMPONENT_PARAGRAPH_V2)
        } else {
            let mut text = ComponentNode::new(node.kind.clone());
            text.attrs.clone_from(&attrs);
            text
        };
        let inline = InlineText::new(part, place)?;
        if !inline.is_empty() {
            text.content = inline.into_nodes();
            result.push(html_block(&text)?.unwrap_or(text));
        }
    }
    if result.len() == count_before && place == Place::Heading {
        let mut empty = ComponentNode::new(node.kind.clone());
        empty.attrs = attrs;
        result.push(empty);
    }
    Ok(())
}

/// A paragraph of nothing but HTML is the same text as a block of it.
fn html_block(node: &ComponentNode) -> Result<Option<ComponentNode>, FormatError> {
    let is_html = |node: &ComponentNode| {
        node.kind.0 == COMPONENT_OPAQUE_MARKDOWN_INLINE && node.marks.is_empty()
    };
    if node.kind.0 != COMPONENT_PARAGRAPH_V2 || !node.content.iter().all(is_html) {
        return Ok(None);
    }
    let source = node.content.iter().map(required_source);
    let source = source.collect::<Result<String, _>>()?;
    let mut block = ComponentNode::new(COMPONENT_OPAQUE_MARKDOWN_BLOCK);
    block.attrs.insert("source".to_owned(), json!(source));
    Ok(Some(block))
}
