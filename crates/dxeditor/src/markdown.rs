use std::collections::VecDeque;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde_json::{Map, Value};

use crate::document::{
    BlockNode, COMPONENT_CODE, COMPONENT_DIVIDER, COMPONENT_LINK, COMPONENT_LIST,
    COMPONENT_LIST_ITEM, COMPONENT_QUOTE, COMPONENT_TABLE, EditorDocument, InlineNode, Mark,
    NodeContent, TableCell, TableNode, TableRow,
};
use crate::markdown_events::with_item_paragraphs;

const COMPONENT_IMAGE: &str = "image";
const COMPONENT_RAW_HTML: &str = "raw_html";
const COMPONENT_HARD_BREAK: &str = "hard_break";
const COMPONENT_TASK_MARKER: &str = "task_marker";
const MARK_STRIKETHROUGH: &str = "strikethrough";

struct MarkdownParser {
    events: VecDeque<Event<'static>>,
    block_index: usize,
    inline_index: usize,
}

impl MarkdownParser {
    fn new(markdown: &str) -> Self {
        let options =
            Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
        Self {
            events: with_item_paragraphs(
                Parser::new_ext(markdown, options)
                    .into_offset_iter()
                    .map(|(event, range)| (event.into_static(), range)),
            )
            .into_iter()
            .map(|(event, _)| event)
            .collect(),
            block_index: 1,
            inline_index: 1,
        }
    }

    fn block_id(&mut self) -> String {
        let id = format!("block-{}", self.block_index);
        self.block_index += 1;
        id
    }

    fn inline_node(&mut self, component: &str, text: impl Into<String>) -> InlineNode {
        let node = InlineNode {
            id: format!("text-{}", self.inline_index).into(),
            component: component.to_string(),
            attrs: Map::new(),
            text: text.into(),
            marks: Vec::new(),
        };
        self.inline_index += 1;
        node
    }

    fn parse_blocks(&mut self, end: Option<TagEnd>) -> Vec<BlockNode> {
        let mut blocks = Vec::new();
        loop {
            if matches!(self.events.front(), Some(Event::End(found)) if Some(*found) == end) {
                self.events.pop_front();
                break;
            }
            let Some(event) = self.events.pop_front() else {
                break;
            };
            match event {
                Event::Start(Tag::Paragraph) => {
                    let inline = self.parse_inlines(TagEnd::Paragraph);
                    let id = self.block_id();
                    blocks.push(BlockNode::paragraph(id, inline));
                }
                Event::Start(Tag::Heading { level, .. }) => {
                    let inline = self.parse_inlines(TagEnd::Heading(level));
                    let id = self.block_id();
                    blocks.push(BlockNode::heading(id, heading_level(level), inline));
                }
                Event::Start(Tag::BlockQuote(kind)) => {
                    let content = self.parse_blocks(Some(TagEnd::BlockQuote(kind)));
                    let id = self.block_id();
                    blocks.push(BlockNode::new(
                        id,
                        COMPONENT_QUOTE,
                        Map::new(),
                        NodeContent::Blocks(content),
                    ));
                }
                Event::Start(Tag::CodeBlock(kind)) => blocks.push(self.parse_code_block(kind)),
                Event::Start(Tag::List(start)) => blocks.push(self.parse_list(start)),
                Event::Start(Tag::Table(alignments)) => {
                    blocks.push(self.parse_table(alignments));
                }
                Event::Start(Tag::HtmlBlock) => blocks.push(self.parse_html_block()),
                Event::Rule => {
                    let id = self.block_id();
                    blocks.push(BlockNode::new(
                        id,
                        COMPONENT_DIVIDER,
                        Map::new(),
                        NodeContent::Void,
                    ));
                }
                Event::Text(text) | Event::Code(text) => {
                    let node = self.inline_node("text", text.into_string());
                    let id = self.block_id();
                    blocks.push(BlockNode::paragraph(id, vec![node]));
                }
                Event::Html(html) | Event::InlineHtml(html) => {
                    let node = self.inline_node(COMPONENT_RAW_HTML, html.into_string());
                    let id = self.block_id();
                    blocks.push(BlockNode::new(
                        id,
                        COMPONENT_RAW_HTML,
                        Map::new(),
                        NodeContent::Inline(vec![node]),
                    ));
                }
                Event::InlineMath(math) => {
                    let node = self.inline_node("text", format!("${math}$"));
                    let id = self.block_id();
                    blocks.push(BlockNode::paragraph(id, vec![node]));
                }
                Event::DisplayMath(math) => {
                    let node = self.inline_node("text", format!("$$\n{math}\n$$"));
                    let id = self.block_id();
                    blocks.push(BlockNode::paragraph(id, vec![node]));
                }
                Event::FootnoteReference(label) => {
                    let node = self.inline_node("text", format!("[^{label}]"));
                    let id = self.block_id();
                    blocks.push(BlockNode::paragraph(id, vec![node]));
                }
                Event::SoftBreak | Event::HardBreak => {
                    let node = self.inline_node("text", "\n");
                    let id = self.block_id();
                    blocks.push(BlockNode::paragraph(id, vec![node]));
                }
                Event::TaskListMarker(checked) => {
                    let mut node = self.inline_node(COMPONENT_TASK_MARKER, "");
                    node.attrs
                        .insert("checked".to_string(), Value::Bool(checked));
                    let id = self.block_id();
                    blocks.push(BlockNode::paragraph(id, vec![node]));
                }
                Event::Start(tag) => blocks.push(self.preserve_unknown_block(tag)),
                Event::End(_) => break,
            }
        }
        blocks
    }

    fn parse_inlines(&mut self, end: TagEnd) -> Vec<InlineNode> {
        let mut inline = Vec::new();
        let mut marks = Vec::new();
        while let Some(event) = self.events.pop_front() {
            match event {
                Event::End(found) if found == end => break,
                Event::Start(Tag::Strong) => marks.push(Mark::new("bold")),
                Event::End(TagEnd::Strong) => remove_mark(&mut marks, "bold"),
                Event::Start(Tag::Emphasis) => marks.push(Mark::new("italic")),
                Event::End(TagEnd::Emphasis) => remove_mark(&mut marks, "italic"),
                Event::Start(Tag::Strikethrough) => marks.push(Mark::new(MARK_STRIKETHROUGH)),
                Event::End(TagEnd::Strikethrough) => {
                    remove_mark(&mut marks, MARK_STRIKETHROUGH);
                }
                Event::Start(Tag::Link {
                    dest_url, title, ..
                }) => {
                    let mut mark = Mark::link(dest_url.into_string());
                    if !title.is_empty() {
                        mark.attrs
                            .insert("title".to_string(), Value::String(title.into_string()));
                    }
                    marks.push(mark);
                }
                Event::End(TagEnd::Link) => remove_mark(&mut marks, COMPONENT_LINK),
                Event::Start(Tag::Image {
                    dest_url, title, ..
                }) => {
                    let alt = self
                        .parse_inlines(TagEnd::Image)
                        .into_iter()
                        .map(|node| node.text)
                        .collect::<String>();
                    let mut node = self.inline_node(COMPONENT_IMAGE, alt);
                    node.attrs
                        .insert("src".to_string(), Value::String(dest_url.into_string()));
                    if !title.is_empty() {
                        node.attrs
                            .insert("title".to_string(), Value::String(title.into_string()));
                    }
                    node.marks.clone_from(&marks);
                    inline.push(node);
                }
                Event::Text(text) => self.push_marked_text(&mut inline, &marks, &text),
                Event::Code(text) => {
                    let mut code_marks = marks.clone();
                    code_marks.push(Mark::new("code"));
                    self.push_marked_text(&mut inline, &code_marks, &text);
                }
                Event::Html(html) | Event::InlineHtml(html) => {
                    let mut node = self.inline_node(COMPONENT_RAW_HTML, html.into_string());
                    node.marks.clone_from(&marks);
                    inline.push(node);
                }
                Event::SoftBreak => self.push_marked_text(&mut inline, &marks, "\n"),
                Event::HardBreak => {
                    let mut node = self.inline_node(COMPONENT_HARD_BREAK, "\n");
                    node.marks.clone_from(&marks);
                    inline.push(node);
                }
                Event::TaskListMarker(checked) => {
                    let mut node = self.inline_node(COMPONENT_TASK_MARKER, "");
                    node.attrs
                        .insert("checked".to_string(), Value::Bool(checked));
                    inline.push(node);
                }
                Event::InlineMath(math) => {
                    self.push_marked_text(&mut inline, &marks, &format!("${math}$"));
                }
                Event::DisplayMath(math) => {
                    self.push_marked_text(&mut inline, &marks, &format!("$$\n{math}\n$$"));
                }
                Event::FootnoteReference(label) => {
                    self.push_marked_text(&mut inline, &marks, &format!("[^{label}]"));
                }
                Event::Rule => self.push_marked_text(&mut inline, &marks, "---"),
                Event::Start(Tag::Superscript) => marks.push(Mark::new("superscript")),
                Event::End(TagEnd::Superscript) => remove_mark(&mut marks, "superscript"),
                Event::Start(Tag::Subscript) => marks.push(Mark::new("subscript")),
                Event::End(TagEnd::Subscript) => remove_mark(&mut marks, "subscript"),
                Event::Start(_) | Event::End(_) => {}
            }
        }
        inline
    }

    fn push_marked_text(&mut self, inline: &mut Vec<InlineNode>, marks: &[Mark], text: &str) {
        if text.is_empty() {
            return;
        }
        let link = marks
            .iter()
            .find(|mark| mark.component == COMPONENT_LINK)
            .and_then(|mark| mark.attrs.get("href"))
            .and_then(Value::as_str);
        if let Some(entity_id) = link.and_then(|href| href.strip_prefix("semantic:entity:"))
            && let Some(label) = text.strip_prefix('@')
        {
            let mut node =
                InlineNode::mention(format!("mention-{}", self.inline_index), entity_id, label);
            self.inline_index += 1;
            node.marks.extend(
                marks
                    .iter()
                    .filter(|mark| mark.component != COMPONENT_LINK)
                    .cloned(),
            );
            inline.push(node);
            return;
        }

        let mut node = self.inline_node("text", text);
        node.marks.extend_from_slice(marks);
        inline.push(node);
    }

    fn parse_code_block(&mut self, kind: CodeBlockKind<'static>) -> BlockNode {
        let mut text = String::new();
        while let Some(event) = self.events.pop_front() {
            match event {
                Event::End(TagEnd::CodeBlock) => break,
                Event::Text(value)
                | Event::Code(value)
                | Event::Html(value)
                | Event::InlineHtml(value) => text.push_str(&value),
                Event::SoftBreak | Event::HardBreak => text.push('\n'),
                Event::InlineMath(value) | Event::DisplayMath(value) => text.push_str(&value),
                Event::FootnoteReference(value) => {
                    text.push_str("[^");
                    text.push_str(&value);
                    text.push(']');
                }
                Event::TaskListMarker(checked) => {
                    text.push_str(if checked { "[x] " } else { "[ ] " });
                }
                Event::Rule => text.push_str("---"),
                Event::Start(_) | Event::End(_) => {}
            }
        }
        let text = text.strip_suffix('\n').unwrap_or(&text).to_string();
        let mut attrs = Map::new();
        if let CodeBlockKind::Fenced(info) = kind
            && let Some(language) = info
                .split_whitespace()
                .next()
                .filter(|value| !value.is_empty())
        {
            attrs.insert("language".to_string(), Value::String(language.to_string()));
        }
        let node = self.inline_node("text", text);
        let id = self.block_id();
        BlockNode::new(id, COMPONENT_CODE, attrs, NodeContent::Inline(vec![node]))
    }

    fn parse_html_block(&mut self) -> BlockNode {
        let mut html = String::new();
        while let Some(event) = self.events.pop_front() {
            match event {
                Event::End(TagEnd::HtmlBlock) => break,
                Event::Html(value) | Event::InlineHtml(value) | Event::Text(value) => {
                    html.push_str(&value);
                }
                Event::SoftBreak | Event::HardBreak => html.push('\n'),
                Event::Code(value) | Event::InlineMath(value) | Event::DisplayMath(value) => {
                    html.push_str(&value);
                }
                Event::FootnoteReference(value) => html.push_str(&format!("[^{value}]")),
                Event::TaskListMarker(checked) => {
                    html.push_str(if checked { "[x] " } else { "[ ] " });
                }
                Event::Rule => html.push_str("---"),
                Event::Start(_) | Event::End(_) => {}
            }
        }
        let node = self.inline_node(COMPONENT_RAW_HTML, html);
        let id = self.block_id();
        BlockNode::new(
            id,
            COMPONENT_RAW_HTML,
            Map::new(),
            NodeContent::Inline(vec![node]),
        )
    }

    fn parse_list(&mut self, start: Option<u64>) -> BlockNode {
        let mut items = Vec::new();
        loop {
            match self.events.front() {
                Some(Event::End(TagEnd::List(_))) => {
                    self.events.pop_front();
                    break;
                }
                Some(Event::Start(Tag::Item)) => {
                    self.events.pop_front();
                    let mut blocks = self.parse_blocks(Some(TagEnd::Item));
                    let checked = take_task_marker(&mut blocks);
                    let mut attrs = Map::new();
                    if let Some(checked) = checked {
                        attrs.insert("checked".to_string(), Value::Bool(checked));
                    }
                    let id = self.block_id();
                    items.push(BlockNode::new(
                        id,
                        COMPONENT_LIST_ITEM,
                        attrs,
                        NodeContent::Blocks(blocks),
                    ));
                }
                None => break,
                _ => {
                    self.events.pop_front();
                }
            }
        }
        let mut attrs = Map::new();
        attrs.insert("ordered".to_string(), Value::Bool(start.is_some()));
        if let Some(start) = start {
            attrs.insert("start".to_string(), Value::from(start));
        }
        let id = self.block_id();
        BlockNode::new(id, COMPONENT_LIST, attrs, NodeContent::Blocks(items))
    }

    fn parse_table(&mut self, alignments: Vec<Alignment>) -> BlockNode {
        let mut rows = Vec::new();
        let mut in_header = false;
        loop {
            match self.events.pop_front() {
                Some(Event::Start(Tag::TableHead)) => {
                    rows.push(self.parse_table_cells(TagEnd::TableHead, true, &alignments));
                    in_header = false;
                }
                Some(Event::End(TagEnd::TableHead)) => in_header = false,
                Some(Event::Start(Tag::TableRow)) => {
                    rows.push(self.parse_table_cells(TagEnd::TableRow, in_header, &alignments));
                }
                Some(Event::End(TagEnd::Table)) | None => break,
                Some(_) => {}
            }
        }
        let mut attrs = Map::new();
        attrs.insert(
            "alignments".to_string(),
            Value::Array(
                alignments
                    .iter()
                    .map(|alignment| Value::String(alignment_name(*alignment).to_string()))
                    .collect(),
            ),
        );
        let id = self.block_id();
        BlockNode::new(
            id,
            COMPONENT_TABLE,
            attrs,
            NodeContent::Table(TableNode { rows }),
        )
    }

    fn parse_table_cells(
        &mut self,
        end: TagEnd,
        header: bool,
        alignments: &[Alignment],
    ) -> TableRow {
        let mut cells = Vec::new();
        loop {
            match self.events.pop_front() {
                Some(Event::Start(Tag::TableCell)) => {
                    let inline = self.parse_inlines(TagEnd::TableCell);
                    let column = cells.len();
                    let mut attrs = Map::new();
                    attrs.insert("header".to_string(), Value::Bool(header));
                    if let Some(alignment) = alignments.get(column) {
                        attrs.insert(
                            "alignment".to_string(),
                            Value::String(alignment_name(*alignment).to_string()),
                        );
                    }
                    let paragraph_id = self.block_id();
                    cells.push(TableCell {
                        id: format!("cell-{}-{}", self.block_index, column + 1).into(),
                        attrs,
                        blocks: vec![BlockNode::paragraph(paragraph_id, inline)],
                    });
                }
                Some(Event::End(found)) if found == end => break,
                None => break,
                Some(_) => {}
            }
        }
        let mut attrs = Map::new();
        attrs.insert("header".to_string(), Value::Bool(header));
        TableRow {
            id: format!("row-{}", self.block_index).into(),
            attrs,
            cells,
        }
    }

    fn preserve_unknown_block(&mut self, tag: Tag<'static>) -> BlockNode {
        let end = tag.to_end();
        let inline = self.parse_inlines(end);
        let id = self.block_id();
        BlockNode::new(
            id,
            "markdown_unknown",
            Map::new(),
            NodeContent::Inline(inline),
        )
    }
}

pub fn parse_markdown(markdown: &str) -> EditorDocument {
    let mut parser = MarkdownParser::new(markdown);
    let blocks = parser.parse_blocks(None);
    EditorDocument::new(blocks)
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn alignment_name(alignment: Alignment) -> &'static str {
    match alignment {
        Alignment::None => "none",
        Alignment::Left => "left",
        Alignment::Center => "center",
        Alignment::Right => "right",
    }
}

fn remove_mark(marks: &mut Vec<Mark>, component: &str) {
    if let Some(index) = marks.iter().rposition(|mark| mark.component == component) {
        marks.remove(index);
    }
}

fn take_task_marker(blocks: &mut Vec<BlockNode>) -> Option<bool> {
    let NodeContent::Inline(inline) = &mut blocks.first_mut()?.content else {
        return None;
    };
    let marker = inline.first()?;
    if marker.component != COMPONENT_TASK_MARKER {
        return None;
    }
    let checked = marker.attrs.get("checked").and_then(Value::as_bool)?;
    inline.remove(0);
    if inline.is_empty() {
        blocks.remove(0);
    }
    Some(checked)
}

/// Turns bare `http(s)://` and `www.` addresses in plain text into links, as
/// GitHub-flavoured Markdown renders them. Text that is already a link or code
/// is left alone. This is for displaying Markdown (such as an agent's reply);
/// it changes the document, so it is not part of [`parse_markdown`].
pub fn link_bare_urls(document: &mut EditorDocument) {
    fn link_blocks(blocks: &mut [BlockNode]) {
        for block in blocks {
            if block.component == COMPONENT_CODE {
                continue;
            }
            match &mut block.content {
                NodeContent::Inline(nodes) => *nodes = inlines(std::mem::take(nodes)),
                NodeContent::Blocks(children) => link_blocks(children),
                NodeContent::Table(table) => {
                    for row in &mut table.rows {
                        for cell in &mut row.cells {
                            link_blocks(&mut cell.blocks);
                        }
                    }
                }
                NodeContent::Void | NodeContent::Custom(_) => {}
            }
        }
    }
    fn inlines(nodes: Vec<InlineNode>) -> Vec<InlineNode> {
        // The parser splits text at possible delimiters (`a_(b)`), so equally
        // marked text is joined first to see whole addresses.
        let mut joined: Vec<InlineNode> = Vec::with_capacity(nodes.len());
        for node in nodes {
            match joined.last_mut() {
                Some(previous)
                    if previous.component == crate::document::COMPONENT_TEXT
                        && node.component == crate::document::COMPONENT_TEXT
                        && previous.marks == node.marks
                        && previous.attrs == node.attrs =>
                {
                    previous.text.push_str(&node.text);
                }
                _ => joined.push(node),
            }
        }
        let mut linked = Vec::with_capacity(joined.len());
        for node in joined {
            let plain = node.component == crate::document::COMPONENT_TEXT
                && !node
                    .marks
                    .iter()
                    .any(|mark| mark.component == COMPONENT_LINK || mark.component == "code");
            let urls = if plain {
                bare_urls(&node.text)
            } else {
                Vec::new()
            };
            if urls.is_empty() {
                linked.push(node);
                continue;
            }
            let mut start = 0;
            let mut part = 0;
            let mut piece = |text: &str, link: Option<String>| {
                let mut piece = node.clone();
                piece.id = crate::document::NodeId::new(format!("{}-{part}", node.id.0));
                piece.text = text.to_string();
                piece.marks.extend(link.map(Mark::link));
                part += 1;
                piece
            };
            for (from, to) in urls {
                if from > start {
                    linked.push(piece(&node.text[start..from], None));
                }
                let url = &node.text[from..to];
                let href = if url.starts_with("www.") {
                    format!("https://{url}")
                } else {
                    url.to_string()
                };
                linked.push(piece(url, Some(href)));
                start = to;
            }
            if start < node.text.len() {
                linked.push(piece(&node.text[start..], None));
            }
        }
        linked
    }
    link_blocks(&mut document.blocks);
}

/// Byte ranges of the bare web addresses in `text`.
fn bare_urls(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let Some(offset) = ["https://", "http://", "www."]
            .iter()
            .filter_map(|prefix| rest.find(prefix))
            .min()
        else {
            break;
        };
        let start = at + offset;
        let boundary = text[..start]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '*' | '_' | '~' | '"' | '\''));
        let mut end = text[start..]
            .find(|c: char| c.is_whitespace() || c == '<')
            .map_or(text.len(), |length| start + length);
        // Trailing punctuation ends the sentence rather than the address, as
        // does a closing parenthesis without its opening one.
        loop {
            let url = &text[start..end];
            let Some(last) = url.chars().next_back() else {
                break;
            };
            let unbalanced = last == ')' && url.matches(')').count() > url.matches('(').count();
            if matches!(
                last,
                '.' | ',' | ':' | ';' | '!' | '?' | '"' | '\'' | '*' | '_' | '~'
            ) || unbalanced
            {
                end -= last.len_utf8();
            } else {
                break;
            }
        }
        let url = &text[start..end];
        let address = if url.starts_with("www.") {
            url::Url::parse(&format!("https://{url}"))
        } else {
            url::Url::parse(url)
        };
        let domain = address.as_ref().ok().and_then(url::Url::host_str);
        if boundary
            && domain.is_some_and(|host| {
                let host = if url.starts_with("www.") {
                    host.strip_prefix("www.").unwrap_or(host)
                } else {
                    host
                };
                host.contains('.') && host.split('.').all(|label| !label.is_empty())
            })
        {
            found.push((start, end));
            at = end.max(start + 1);
        } else {
            at = start + 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_web_addresses_become_links_outside_code_and_links() {
        // (markdown, linked text and href pairs)
        let cases: [(&str, &[(&str, &str)]); 7] = [
            (
                "See https://example.com/a_(b), www.rust-lang.org. and `https://code.dev` or [docs](https://docs.rs) http://x",
                &[
                    ("https://example.com/a_(b)", "https://example.com/a_(b)"),
                    ("www.rust-lang.org", "https://www.rust-lang.org"),
                    ("docs", "https://docs.rs"),
                ],
            ),
            (
                "(see https://example.com/x)",
                &[("https://example.com/x", "https://example.com/x")],
            ),
            ("Go to www.example", &[]),
            ("```text\nhttps://code.example/\n```", &[]),
            (
                "**https://bold.example/path**",
                &[("https://bold.example/path", "https://bold.example/path")],
            ),
            ("prefixhttps://example.com", &[]),
            (
                "Ends with https://example.com/end?",
                &[("https://example.com/end", "https://example.com/end")],
            ),
        ];
        for (markdown, expected) in cases {
            let mut document = parse_markdown(markdown);
            let original = document.text_content();
            link_bare_urls(&mut document);
            let NodeContent::Inline(nodes) = &document.blocks[0].content else {
                panic!("paragraph");
            };
            let links: Vec<(&str, &str)> = nodes
                .iter()
                .filter_map(|node| {
                    let mark = node.marks.iter().find(|m| m.component == COMPONENT_LINK)?;
                    Some((node.text.as_str(), mark.attrs["href"].as_str()?))
                })
                .collect();
            assert_eq!(links, expected, "{markdown}");
            assert_eq!(document.text_content(), original, "{markdown}");
        }
    }

    #[test]
    fn groups_multiline_paragraph_and_quote_blocks() {
        let document = parse_markdown("first\nsecond\n\n> one\n> two");
        assert_eq!(document.blocks.len(), 2);
        assert_eq!(document.blocks[0].text_content(), "first\nsecond");
        assert_eq!(document.blocks[1].component, COMPONENT_QUOTE);
        assert_eq!(document.blocks[1].text_content(), "one\ntwo");
    }

    #[test]
    fn lists_keep_their_start_and_what_is_done() {
        let markdown = "- [x] done\n- [ ] pending\n  - nested\n\n3. third\n4. fourth";
        let document = parse_markdown(markdown);
        assert_eq!(document.blocks.len(), 2);
        assert_eq!(document.blocks[0].component, COMPONENT_LIST);
        assert_eq!(document.blocks[1].attrs.get("start"), Some(&Value::from(3)));
        let NodeContent::Blocks(items) = &document.blocks[0].content else {
            panic!("list items");
        };
        let done = items.iter().map(|item| item.attrs.get("checked").cloned());
        assert_eq!(
            done.collect::<Vec<_>>(),
            [Some(Value::from(true)), Some(Value::from(false))]
        );
    }
}
