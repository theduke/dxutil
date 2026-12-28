//! The writer against the parser, over documents that nobody would write by hand.
use serde_json::json;

use super::{parse, read, source, write};
use crate::{ComponentDocumentV2, ComponentMark, ComponentNode};

/// The same numbers in each run, so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % limit
    }

    fn pick<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.below(all.len())]
    }
}

const PIECES: &[&str] = &[
    "a",
    "b",
    "word",
    "1",
    "12",
    "ä",
    "„",
    "“",
    "👍",
    "–",
    "\u{a0}",
    " ",
    " ",
    " ",
    "  ",
    "\t",
    "\n",
    "\n",
    "*",
    "**",
    "***",
    "_",
    "__",
    "~",
    "~~",
    "~~~",
    "`",
    "``",
    "```",
    "#",
    "##",
    "#",
    ">",
    "<",
    "<b>",
    "</b",
    "<div",
    "<!--",
    "<https://a.b>",
    "-",
    "- ",
    "--",
    "---",
    "+ ",
    "=",
    "===",
    "1. ",
    "1) ",
    "2. ",
    "19. ",
    ".",
    ")",
    "(",
    "[",
    "]",
    "](",
    "[a](b)",
    "[x] ",
    "[ ] ",
    "[a]: b",
    "!",
    "![",
    "|",
    "|-|",
    ":-:",
    "\\",
    "\\\\",
    "&",
    "&amp;",
    "&copy;",
    "&#65;",
    ";",
    ":",
    "@",
    "\"",
    "'",
    "/",
    "%",
    "$",
    "^",
    "{",
    "}",
    ",",
    "?",
    "https://a.b/c_d_e",
];

fn text(random: &mut Random, length: usize) -> String {
    let count = 1 + random.below(length);
    (0..count).map(|_| random.pick(PIECES)).collect()
}

fn one_line(random: &mut Random, length: usize) -> String {
    text(random, length).replace('\n', " ")
}

fn marks(random: &mut Random) -> Vec<ComponentMark> {
    let mut marks = Vec::new();
    for kind in ["bold", "italic", "strike"] {
        if random.below(4) == 0 {
            marks.push(ComponentMark::new(kind));
        }
    }
    if random.below(8) == 0 {
        let mut link = ComponentMark::new("link");
        let target = random.pick(&["https://a.b/c_(d)", "a b", "x)", "<y", "a\\*b&amp;c", ""]);
        link.attrs.insert("href".into(), json!(target));
        if random.below(2) == 0 {
            link.attrs.insert("title".into(), json!("a \"b\" \\ c"));
        }
        marks.push(link);
    }
    marks
}

fn inlines(random: &mut Random) -> Vec<ComponentNode> {
    let count = 1 + random.below(4);
    let mut nodes = Vec::new();
    for _ in 0..count {
        let mut node = match random.below(12) {
            0 => ComponentNode::new("hard_break"),
            1 => {
                let mut node = ComponentNode::new("mention");
                node.attrs.insert("entity_id".into(), json!("task-1"));
                node.attrs
                    .insert("label".into(), json!(format!("A{}", one_line(random, 3))));
                node
            }
            2 => {
                let mut node = ComponentNode::new("opaque_markdown_inline");
                node.attrs.insert("source".into(), json!("<kbd>"));
                node
            }
            3 => {
                let mut node =
                    ComponentNode::text(random.pick(&["code", "a`b", "``", " a ", "*x*", "<b>"]));
                node.marks.push(ComponentMark::new("code"));
                node
            }
            _ => ComponentNode::text(text(random, 5)),
        };
        node.marks.extend(marks(random));
        nodes.push(node);
    }
    nodes
}

fn blocks(random: &mut Random, depth: usize) -> Vec<ComponentNode> {
    let count = 1 + random.below(3);
    let node = |kind: &str, content| ComponentNode::container(kind, None, content);
    let mut result = Vec::new();
    for _ in 0..count {
        result.push(match random.below(if depth == 0 { 5 } else { 9 }) {
            0 => {
                let mut heading = node("heading", inlines(random));
                heading
                    .attrs
                    .insert("level".into(), json!(1 + random.below(6)));
                heading
            }
            1 => node("thematic_break", Vec::new()),
            2 => {
                let mut code = node("code_block", vec![ComponentNode::text(text(random, 8))]);
                code.attrs.insert(
                    "info".into(),
                    json!(random.pick(&["", "rust", "a`b", "c\\*"])),
                );
                code
            }
            5 | 6 => {
                let (list, item) = [
                    ("bullet_list", "list_item"),
                    ("ordered_list", "list_item"),
                    ("task_list", "task_item"),
                ][random.below(3)];
                let items = (0..1 + random.below(3)).map(|_| {
                    let mut item = node(item, blocks(random, depth - 1));
                    if item.kind.0 == "task_item" {
                        item.attrs
                            .insert("checked".into(), json!(random.below(2) == 0));
                    }
                    item
                });
                let mut list = node(list, items.collect());
                if list.kind.0 == "ordered_list" {
                    list.attrs.insert("start".into(), json!(random.below(12)));
                }
                list
            }
            7 => node("blockquote", blocks(random, depth - 1)),
            8 => {
                let width = 1 + random.below(3);
                let rows = (0..1 + random.below(3)).map(|row| {
                    let kind = if row == 0 {
                        "table_header"
                    } else {
                        "table_cell"
                    };
                    let cells =
                        (0..width).map(|_| node(kind, vec![node("paragraph", inlines(random))]));
                    node("table_row", cells.collect())
                });
                node("table", rows.collect())
            }
            _ => node("paragraph", inlines(random)),
        });
    }
    result
}

/// Shows a few failures at once, each as small as it gets.
#[derive(Default)]
struct Failures(Vec<String>);

impl Failures {
    const MOST: usize = 6;

    fn check(&mut self, nodes: Vec<ComponentNode>) {
        if self.0.len() == Self::MOST || reads_back(&nodes) {
            return;
        }
        let mut smallest = nodes;
        while let Some(smaller) = (smaller(&smallest).into_iter()).find(|nodes| !reads_back(nodes))
        {
            smallest = smaller;
        }
        let written = write::document(&ComponentDocumentV2::new(smallest.clone())).unwrap();
        let read = write::meaning(&parse(&written).document.root.content).unwrap();
        let [read, expected] = [read, write::meaning(&smallest).unwrap()]
            .map(|nodes| serde_json::to_string(&nodes).unwrap());
        self.0.push(format!(
            "{written:?}\n  is read as {read}\n  and not as {expected}"
        ));
    }

    fn assert_none(self) {
        assert!(self.0.is_empty(), "written as\n{}", self.0.join("\n"));
    }
}

fn reads_back(nodes: &[ComponentNode]) -> bool {
    let written = write::document(&ComponentDocumentV2::new(nodes.to_vec())).unwrap();
    let read = write::meaning(&parse(&written).document.root.content).unwrap();
    read == write::meaning(nodes).unwrap()
}

/// The same with one thing less, so that a failure shows only what it needs.
fn smaller(nodes: &[ComponentNode]) -> Vec<Vec<ComponentNode>> {
    let mut result = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        let mut without = nodes.to_vec();
        without.remove(index);
        // A row with fewer cells than the others is another failure.
        let is_cell = matches!(node.kind.0.as_str(), "table_header" | "table_cell");
        let is_first_row = index == 0 && node.kind.0 == "table_row";
        if !without.is_empty() && !is_cell && !is_first_row {
            result.push(without);
        }
        let mut with = |node: ComponentNode| {
            let mut nodes = nodes.to_vec();
            nodes[index] = node;
            result.push(nodes);
        };
        for content in smaller(&node.content) {
            with(ComponentNode {
                content,
                ..node.clone()
            });
        }
        for mark in 0..node.marks.len() {
            let mut node = node.clone();
            node.marks.remove(mark);
            with(node);
        }
        let text = node.text.as_deref().unwrap_or_default();
        for (start, character) in text.char_indices() {
            let mut node = node.clone();
            let rest = &text[start + character.len_utf8()..];
            node.text = Some(format!("{}{rest}", &text[..start]));
            with(node);
        }
    }
    result
}

#[test]
fn text_with_many_signs_is_read_as_it_was_typed() {
    let mut random = Random(0x5eed);
    let mut failures = Failures::default();
    for _ in 0..20_000 {
        let paragraph = ComponentNode::container(
            "paragraph",
            None,
            vec![ComponentNode::text(text(&mut random, 9))],
        );
        failures.check(vec![paragraph]);
    }
    failures.assert_none();
}

#[test]
fn marked_text_and_nested_blocks_are_read_as_they_were_written() {
    let mut random = Random(0xb10c);
    let mut failures = Failures::default();
    for round in 0..20_000 {
        failures.check(blocks(&mut random, round % 4));
    }
    failures.assert_none();
}

#[test]
fn a_change_of_one_block_reads_back_whatever_the_source_was() {
    let mut random = Random(0xed17);
    let mut failures = Vec::new();
    for round in 0..15_000 {
        let source = match round % 2 {
            0 => text(&mut random, 30),
            _ => write::document(&ComponentDocumentV2::new(blocks(&mut random, 2))).unwrap(),
        };
        let mut document = read(&source).unwrap().document;
        let unchanged = source::write(&source, &document).unwrap();
        if unchanged != source {
            failures.push(format!("{source:?} became {unchanged:?} without a change"));
        }

        if document.root.content.is_empty() {
            continue;
        }
        let index = random.below(document.root.content.len());
        match random.below(3) {
            0 => {
                document.root.content.remove(index);
            }
            1 => document
                .root
                .content
                .splice(index..=index, blocks(&mut random, 1))
                .for_each(drop),
            _ => document
                .root
                .content
                .splice(index..index, blocks(&mut random, 1))
                .for_each(drop),
        }
        let written = source::write(&source, &document).unwrap();
        let anew = write::document(&document).unwrap();
        let meaning =
            |text: &str| write::meaning(&read(text).unwrap().document.root.content).unwrap();
        if meaning(&written) != meaning(&anew) {
            failures.push(format!("{source:?} became {written:?}"));
        }
    }
    // The shortest say the most.
    failures.sort_by_key(String::len);
    failures.truncate(Failures::MOST);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
