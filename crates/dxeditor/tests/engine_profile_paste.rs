use dxeditor::engine::{
    Command, EditorEngine, EditorSelection, EngineInput, EngineOptions, InlineContainerRef,
    Profile, TextPoint, TextRange,
    clipboard::{ClipboardSlice, PasteContent},
    html::HtmlNode,
    markdown_blocks, model,
};
use dxeditor::{
    ComponentCatalog, ComponentMark, ComponentNode, DecodeOptions, DocumentFormat, EditorCatalog,
    EditorPayload, MarkdownDocumentFormat, UnknownComponentPolicy, ValidationLimits,
    validate_component_document,
};
use serde_json::json;
fn new_engine(profile: Profile, text: &str) -> (EditorEngine, EditorCatalog) {
    let catalog = match profile {
        Profile::Composer => EditorCatalog::composer(),
        Profile::MarkdownNotes => EditorCatalog::markdown_notes(),
        _ => EditorCatalog::block_document(),
    };
    let block = model::block_node(ComponentNode::container(
        "paragraph",
        None,
        if text.is_empty() {
            vec![]
        } else {
            vec![ComponentNode::text(text)]
        },
    ));
    let engine = EditorEngine::new(
        model::document(vec![block]),
        &catalog,
        profile,
        EngineOptions {
            origin: Some("https://app.example".into()),
            ..Default::default()
        },
    )
    .unwrap();
    (engine, catalog)
}
fn range(engine: &mut EditorEngine) {
    let uid = model::block_order(engine.document())[0].clone();
    engine.run(Command::SetSelection(EditorSelection::Text(TextRange {
        anchor: TextPoint::new(InlineContainerRef::Block(uid.clone()), 0),
        head: TextPoint::new(InlineContainerRef::Block(uid), 5),
    })));
}
fn assert_valid(engine: &EditorEngine, catalog: &EditorCatalog) {
    validate_component_document(
        engine.document(),
        catalog.component_specs(),
        &ValidationLimits::default(),
        UnknownComponentPolicy::Reject,
    )
    .unwrap();
}
fn text_node(engine: &EditorEngine) -> &ComponentNode {
    &model::children(engine.document(), None).unwrap()[0].content[0].content[0]
}
fn paste_text(engine: &mut EditorEngine, text: &str) {
    engine.handle(EngineInput::Paste(PasteContent {
        text: Some(text.into()),
        ..Default::default()
    }));
}
#[test]
fn explicit_urls_link_selected_text_and_entities_use_semantic_marks() {
    for (url, kind, value) in [
        ("semantic:entity:person", "entity_link", "person"),
        ("/entities/person", "entity_link", "person"),
        ("https://app.example/documents/page", "entity_link", "page"),
        ("tel:+43123", "link", "tel:+43123"),
        ("mailto:a@example.com", "link", "mailto:a@example.com"),
        (
            "https://other.example/entities/person",
            "link",
            "https://other.example/entities/person",
        ),
    ] {
        let (mut engine, catalog) = new_engine(Profile::BlockDocument, "label");
        range(&mut engine);
        paste_text(&mut engine, url);
        assert_eq!(text_node(&engine).text.as_deref(), Some("label"), "{url}");
        let mark = &text_node(&engine).marks[0];
        assert_eq!(mark.kind.0, kind, "{url}");
        assert_eq!(
            mark.attrs[if kind == "entity_link" {
                "entity_id"
            } else {
                "href"
            }],
            value
        );
        assert_valid(&engine, &catalog);
    }
}
#[test]
fn collapsed_urls_insert_linked_text_while_plain_words_and_unsafe_urls_remain_text() {
    for url in [
        "tel:+43123",
        "semantic:entity:person",
        "#section",
        "../relative",
    ] {
        let (mut engine, catalog) = new_engine(Profile::BlockDocument, "");
        paste_text(&mut engine, url);
        assert!(!text_node(&engine).marks.is_empty());
        assert_valid(&engine, &catalog);
    }
    for text in ["ordinary", "javascript:alert(1)", "data:text/html,x"] {
        let (mut engine, catalog) = new_engine(Profile::BlockDocument, "label");
        range(&mut engine);
        paste_text(&mut engine, text);
        assert_eq!(text_node(&engine).text.as_deref(), Some(text));
        assert!(text_node(&engine).marks.is_empty());
        assert_valid(&engine, &catalog);
    }
}
#[test]
fn composer_html_and_urls_remain_unmarked_paragraphs() {
    for text in ["https://example.com", "semantic:entity:person", "tel:+123"] {
        let (mut engine, catalog) = new_engine(Profile::Composer, "");
        paste_text(&mut engine, text);
        assert!(text_node(&engine).marks.is_empty());
        assert_valid(&engine, &catalog);
    }
    let (mut engine, catalog) = new_engine(Profile::Composer, "");
    let html = HtmlNode::element(
        "body",
        vec![
            HtmlNode::element(
                "h2",
                vec![HtmlNode::element("strong", vec![HtmlNode::text("Heading")])],
            ),
            HtmlNode::element("p", vec![HtmlNode::text("body")]),
        ],
    );
    engine.handle(EngineInput::Paste(PasteContent {
        html: Some(html),
        ..Default::default()
    }));
    let blocks = model::children(engine.document(), None).unwrap();
    assert_eq!(blocks.len(), 2);
    assert!(blocks.iter().all(|block| {
        block.content[0].kind.0 == "paragraph"
            && block.content[0]
                .content
                .iter()
                .all(|node| node.marks.is_empty())
    }));
    assert_valid(&engine, &catalog);
}
#[test]
fn composer_structured_chip_paste_is_preserved_but_rich_marks_are_removed() {
    let (mut engine, catalog) = new_engine(Profile::Composer, "");
    let chip =
        dxeditor::profiles::composer::chip_node(&dxeditor::profiles::composer::ComposerChip {
            kind: "entity".into(),
            label: "Ada".into(),
            payload: json!({"id":"person"}),
        });
    let mut marked = ComponentNode::text("text");
    marked.marks.push(ComponentMark::new("underline"));
    let block = model::block_node(ComponentNode::container(
        "heading",
        None,
        vec![chip, marked],
    ));
    engine.handle(EngineInput::Paste(PasteContent {
        internal: Some(ClipboardSlice {
            content: vec![block],
            open_start: 1,
            open_end: 1,
        }),
        ..Default::default()
    }));
    assert_valid(&engine, &catalog);
    let paragraph = &model::children(engine.document(), None).unwrap()[0].content[0];
    assert_eq!(paragraph.kind.0, "paragraph");
    // Custom composer envelopes contain paragraph blocks. An unsupported rich
    // block is deliberately reduced to its readable text.
    assert!(paragraph.content.iter().all(|node| node.marks.is_empty()));
    let (mut engine, catalog) = new_engine(Profile::Composer, "");
    let value = dxeditor::profiles::composer::ComposerValue {
        segments: vec![dxeditor::profiles::composer::ComposerSegment::Chip(
            dxeditor::profiles::composer::ComposerChip {
                kind: "entity".into(),
                label: "Ada".into(),
                payload: json!("person"),
            },
        )],
    };
    let doc = dxeditor::profiles::composer::composer_to_blocks(&value);
    engine.handle(EngineInput::Paste(PasteContent {
        internal: Some(ClipboardSlice {
            content: model::children(&doc, None).unwrap().clone(),
            open_start: 1,
            open_end: 1,
        }),
        ..Default::default()
    }));
    assert_eq!(
        dxeditor::profiles::composer::blocks_to_composer(engine.document()),
        value
    );
    assert_valid(&engine, &catalog);
}
#[test]
fn notes_html_strips_unrepresentable_marks_and_table_attributes() {
    let (mut engine, catalog) = new_engine(Profile::MarkdownNotes, "");
    let html = HtmlNode::element(
        "body",
        vec![
            HtmlNode::element(
                "p",
                vec![
                    HtmlNode::element(
                        "u",
                        vec![HtmlNode::element("strong", vec![HtmlNode::text("Bold")])],
                    ),
                    HtmlNode::element("span", vec![HtmlNode::text("colored")])
                        .with_attr("data-color", "red"),
                ],
            ),
            HtmlNode::element(
                "table",
                vec![HtmlNode::element(
                    "tr",
                    vec![
                        HtmlNode::element(
                            "th",
                            vec![HtmlNode::element("mark", vec![HtmlNode::text("Header")])],
                        )
                        .with_attr("data-background-color", "blue"),
                    ],
                )],
            ),
        ],
    );
    engine.handle(EngineInput::Paste(PasteContent {
        html: Some(html),
        ..Default::default()
    }));
    assert_valid(&engine, &catalog);
    let serialized = serde_json::to_string(engine.document()).unwrap();
    for unsupported in [
        "underline",
        "highlight",
        "text_color",
        "background_color",
        "header_column",
    ] {
        assert!(
            !serialized.contains(unsupported),
            "{unsupported}: {serialized}"
        );
    }
    assert!(serialized.contains("bold"));
}

#[test]
fn one_undo_after_pasted_markdown_gives_its_text() {
    let source = "Intro \\* line\n\n- one\n- two";
    let opened = "alpha one\n\nbeta two\n\n- gamma three\n- delta four\n\n\
                  | cell | other |\n|---|---|\n| x | y |\n\n```\ncode five\n```\n\nomega six";
    let pasted = [
        "paragraph Intro * line",
        "bulleted_list_item one",
        "bulleted_list_item two",
    ];
    let shown = |engine: &EditorEngine| {
        let blocks = model::children(engine.document(), None).unwrap();
        let own = blocks.iter().map(|block| &block.content[0]);
        own.map(|own| {
            let text = match own.kind.0.as_str() {
                "table" => {
                    let cells = own.content.iter().flat_map(|row| &row.content);
                    let texts = cells.map(|cell| dxeditor::engine::text::plain(&cell.content));
                    texts.collect::<Vec<_>>().join("|")
                }
                _ => dxeditor::engine::text::plain(&own.content),
            };
            format!("{} {text}", own.kind.0)
        })
        .collect::<Vec<_>>()
    };
    // Text from one block and offset to another, or blocks as a whole. In the table, block
    // 4, it is the number of a cell, and the place is after its second letter.
    type Place = (usize, usize);
    enum Selected {
        Text(Place, Place),
        Blocks(usize, usize),
    }
    use Selected::{Blocks, Text};
    // What is selected, how many blocks stay before it, what is left of the selected ones
    // before and after the pasted blocks, and where the blocks after them start.
    let cases = [
        (
            "caret",
            Text((0, 9), (0, 9)),
            0,
            "joins paragraph alpha one",
            "",
            1,
        ),
        (
            "part of a block",
            Text((0, 0), (0, 5)),
            0,
            "",
            "paragraph  one",
            1,
        ),
        ("text of a block", Text((1, 0), (1, 8)), 1, "", "", 2),
        ("two paragraphs", Text((0, 0), (1, 8)), 0, "", "", 2),
        ("backwards", Text((1, 8), (0, 0)), 0, "", "", 2),
        (
            "parts of two",
            Text((0, 5), (1, 4)),
            0,
            "joins paragraph alpha",
            "paragraph  two",
            2,
        ),
        ("into a list", Text((1, 0), (3, 10)), 1, "", "", 4),
        ("list", Text((2, 0), (3, 10)), 2, "", "", 4),
        (
            "into code",
            Text((3, 0), (5, 4)),
            3,
            "",
            "code_block  five",
            6,
        ),
        (
            "out of code",
            Text((5, 4), (6, 9)),
            5,
            "code_block code",
            "",
            7,
        ),
        ("over a table", Text((3, 0), (6, 9)), 3, "", "", 7),
        ("all text", Text((0, 0), (6, 9)), 0, "", "", 7),
        ("a block", Blocks(1, 1), 1, "", "", 2),
        ("first blocks", Blocks(0, 1), 0, "", "", 2),
        ("blocks backwards", Blocks(3, 1), 1, "", "", 4),
        ("a table as a block", Blocks(4, 4), 4, "", "", 5),
        ("a code block", Blocks(5, 5), 5, "", "", 6),
        ("all blocks", Blocks(0, 6), 0, "", "", 7),
        (
            "into a table",
            Text((1, 0), (4, 1)),
            1,
            "",
            "table |her|x|y",
            5,
        ),
        (
            "out of a table",
            Text((4, 1), (5, 4)),
            4,
            "table cell|ot||",
            "code_block  five",
            6,
        ),
        (
            "a table to the end",
            Text((4, 1), (6, 9)),
            4,
            "table cell|ot||",
            "",
            7,
        ),
    ];
    for (name, selected, start, left, right, end) in cases {
        let decoded = MarkdownDocumentFormat::new()
            .decode(
                &EditorPayload::new("markdown", json!(opened)),
                &ComponentCatalog::standard().unwrap(),
                DecodeOptions::default(),
            )
            .unwrap();
        let catalog = EditorCatalog::markdown_notes();
        let mut engine = EditorEngine::new(
            markdown_blocks::to_blocks(&decoded.document),
            &catalog,
            Profile::MarkdownNotes,
            EngineOptions::default(),
        )
        .unwrap();
        let before = engine.document().clone();
        let opened = shown(&engine);
        let uids = model::block_order(&before);
        let selection = match selected {
            Text(anchor, head) => {
                let [anchor, head] = [anchor, head].map(|(block, offset)| {
                    let own = model::content(&before, &uids[block]).unwrap();
                    if own.kind.0 != "table" {
                        let block = InlineContainerRef::Block(uids[block].clone());
                        return TextPoint::new(block, offset);
                    }
                    let row = own.content[offset / 2].id.as_ref().unwrap().0.clone();
                    TextPoint::new(
                        InlineContainerRef::Cell {
                            row,
                            col: offset % 2,
                        },
                        2,
                    )
                });
                EditorSelection::Text(TextRange { anchor, head })
            }
            Blocks(anchor, head) => EditorSelection::Blocks {
                anchor: uids[anchor].clone(),
                head: uids[head].clone(),
            },
        };
        engine.run(Command::SetSelection(selection));
        paste_text(&mut engine, source);
        let read = shown(&engine);
        let mut expected = opened[..start].to_vec();
        // The first pasted paragraph may join what is left before it.
        match left.strip_prefix("joins ") {
            Some(head) => {
                expected.push(format!("{head}Intro * line"));
                expected.extend(pasted[1..].iter().map(|block| block.to_string()));
            }
            None => {
                expected.extend((!left.is_empty()).then(|| left.to_string()));
                expected.extend(pasted.map(String::from));
            }
        }
        expected.extend((!right.is_empty()).then(|| right.to_string()));
        expected.extend_from_slice(&opened[end..]);
        assert_eq!(read, expected, "{name}");
        assert_valid(&engine, &catalog);
        engine.undo();
        let literal = shown(&engine).join("\n");
        for line in ["Intro \\* line", "paragraph - one", "paragraph - two"] {
            assert!(literal.contains(line), "{name}: {literal}");
        }
        engine.redo();
        assert_eq!(shown(&engine), read, "{name}");
        engine.undo();
        engine.undo();
        assert_eq!(engine.document(), &before, "{name}");
    }
}

#[test]
fn pasting_and_deleting_split_blocks_where_the_selection_is() {
    let block = |(kind, text): (&str, &str)| {
        let content = match text {
            "" => vec![],
            text => vec![ComponentNode::text(text)],
        };
        model::block_node(ComponentNode::container(kind, None, content))
    };
    let shown = |engine: &EditorEngine| {
        let blocks = model::children(engine.document(), None).unwrap();
        let own = blocks.iter().map(|block| &block.content[0]);
        own.map(|own| {
            let text = dxeditor::engine::text::plain(&own.content);
            format!("{} {text}", own.kind.0)
        })
        .collect::<Vec<_>>()
    };
    let p = "paragraph";
    // Elements by tag and text; an `li` stands in a list.
    let element = |(tag, text): &(&str, &str)| {
        let own = HtmlNode::element(*tag, vec![HtmlNode::text(*text)]);
        match *tag {
            "li" => HtmlNode::element("ul", vec![own]),
            _ => own,
        }
    };
    let list = &[("h2", "A"), ("li", "b")][..];
    let code = ("code_block", "one\ntwo\nthree");
    // Blocks, selection from block and offset to block and offset, HTML to paste or none to
    // delete, and what is there then.
    let cases = [
        (
            &[(p, "headtail")][..],
            ((0, 4), (0, 4)),
            Some(list),
            &[
                "paragraph head",
                "heading A",
                "bulleted_list_item b",
                "paragraph tail",
            ][..],
        ),
        (
            &[(p, "tail")],
            ((0, 0), (0, 0)),
            Some(list),
            &["heading A", "bulleted_list_item b", "paragraph tail"],
        ),
        (
            &[(p, "head")],
            ((0, 4), (0, 4)),
            Some(list),
            &["paragraph head", "heading A", "bulleted_list_item b"],
        ),
        (
            &[(p, "head-tail")],
            ((0, 4), (0, 5)),
            Some(&[("p", "one"), ("h2", "A"), ("p", "two")][..]),
            &["paragraph headone", "heading A", "paragraph twotail"],
        ),
        (
            &[(p, "headgone"), code],
            ((0, 4), (1, 4)),
            None,
            &["paragraph head", "code_block two\nthree"],
        ),
        (
            &[code, (p, "gonetail")],
            ((0, 4), (1, 4)),
            None,
            &["code_block one\n", "paragraph tail"],
        ),
        (
            &[(p, "headgone"), code],
            ((0, 4), (1, 4)),
            Some(&[("p", "new")][..]),
            &["paragraph headnew", "code_block two\nthree"],
        ),
        (
            &[(p, "headgone"), (p, "gonetail")],
            ((0, 4), (1, 4)),
            None,
            &["paragraph headtail"],
        ),
    ];
    for (blocks, (from, to), html, expected) in cases {
        let catalog = EditorCatalog::block_document();
        let document = model::document(blocks.iter().copied().map(block).collect());
        let mut engine = EditorEngine::new(
            document,
            &catalog,
            Profile::BlockDocument,
            EngineOptions::default(),
        )
        .unwrap();
        let before = shown(&engine);
        let order = model::block_order(engine.document());
        let point = |(at, offset): (usize, usize)| {
            TextPoint::new(InlineContainerRef::Block(order[at].clone()), offset)
        };
        engine.run(Command::SetSelection(EditorSelection::Text(TextRange {
            anchor: point(from),
            head: point(to),
        })));
        match html {
            Some(html) => engine.handle(EngineInput::Paste(PasteContent {
                html: Some(HtmlNode::element("div", html.iter().map(element).collect())),
                ..Default::default()
            })),
            None => engine.run(Command::Delete {
                direction: dxeditor::engine::text::Direction::Backward,
                unit: dxeditor::engine::text::DeleteUnit::Selection,
            }),
        };
        assert_eq!(shown(&engine), expected, "{blocks:?} {html:?}");
        assert_valid(&engine, &catalog);
        engine.run(Command::Undo);
        assert_eq!(shown(&engine), before, "{blocks:?} {html:?}");
    }
}
