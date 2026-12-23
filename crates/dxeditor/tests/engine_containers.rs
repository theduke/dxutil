//! Columns and tabs: borders between their parts, commands and repair.
//!
//! Documents are written as outlines. A `|` is the caret, a `*` marks a
//! selected block.
use dxeditor::engine::{
    Command, EditorEngine, EditorSelection, EngineInput, EngineOptions, EngineOutput,
    InlineContainerRef, KeyChord, Profile, TextPoint, TextRange, clipboard,
    commands::{BlockPlacement, ContainerCommand},
    model,
    text::{DeleteUnit, Direction},
};
use dxeditor::{
    AttributeSpec, AttributeType, BlockInsert, ComponentDocumentV2, ComponentNode, ComponentSpec,
    ContainerSpec, EditorCatalog, HistoryPolicy, InsertAt, InsertGroup, InsertSpec, NodeId,
    UnknownComponentPolicy, ValidationLimits, validate_component_document,
};
use serde_json::json;

fn catalog() -> EditorCatalog {
    let entry = |label: &str| {
        BlockInsert::new(
            "new",
            InsertSpec {
                label: label.into(),
                description: String::new(),
                icon: String::new(),
                keywords: Vec::new(),
                group: InsertGroup::Advanced,
                shortcut: None,
            },
        )
    };
    let mut catalog = EditorCatalog::block_document();
    for spec in [
        ComponentSpec::part("column", "Column")
            .attribute("width", AttributeSpec::optional(AttributeType::Number)),
        ComponentSpec::container("columns", "Columns", ContainerSpec::columns("column"))
            .insert(entry("Columns")),
        ComponentSpec::part("tab", "Tab").attribute(
            "label",
            AttributeSpec::required(AttributeType::String).with_default(json!("")),
        ),
        ComponentSpec::container("tabs", "Tabs", ContainerSpec::tabs("tab")).insert(entry("Tabs")),
    ] {
        catalog.register_block(spec).unwrap();
    }
    catalog
}

struct Outline {
    document: ComponentDocumentV2,
    selection: Option<EditorSelection>,
}

/// `p`, `h`, `li`, `toggle` and `quote` with text; `hr`; `columns`; `column [width]`; `tabs`; `tab [label]`.
fn outline(source: &str) -> Outline {
    let mut selection = None;
    let mut selected = Vec::new();
    let mut stack: Vec<(usize, ComponentNode)> = Vec::new();
    let mut roots = Vec::new();
    fn close(stack: &mut Vec<(usize, ComponentNode)>, roots: &mut Vec<ComponentNode>, to: usize) {
        while stack.last().is_some_and(|(indent, _)| *indent >= to) {
            let (_, block) = stack.pop().unwrap();
            let siblings = match stack.last_mut() {
                Some((_, parent)) => {
                    if parent.content.len() == 1 {
                        parent.content.push(ComponentNode::container(
                            "block_children",
                            None,
                            Vec::new(),
                        ));
                    }
                    &mut parent.content[1].content
                }
                None => &mut *roots,
            };
            siblings.push(block);
        }
    }
    let lines = source.lines().filter(|line| !line.trim().is_empty());
    let margin = lines
        .clone()
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    for line in lines {
        let indent = line.len() - line.trim_start().len() - margin;
        let line = line.trim_start();
        let (line, marked) = match line.strip_prefix('*') {
            Some(line) => (line, true),
            None => (line, false),
        };
        let (name, text) = line.split_once(' ').unwrap_or((line, ""));
        let mut content = ComponentNode::new(match name {
            "p" => "paragraph",
            "h" => "heading",
            "li" => "bulleted_list_item",
            "hr" => "divider",
            other => other,
        });
        match name {
            "h" => drop(content.attrs.insert("level".into(), json!(3))),
            "tab" => drop(content.attrs.insert("label".into(), json!(text))),
            "column" if !text.is_empty() => {
                drop(
                    content
                        .attrs
                        .insert("width".into(), serde_json::from_str(text).unwrap()),
                );
            }
            "table" => {
                let cell = ComponentNode::new("table_cell");
                content.attrs.insert("header_row".into(), json!(false));
                content.attrs.insert("header_column".into(), json!(false));
                content.content = vec![ComponentNode::container(
                    "table_row",
                    Some(NodeId::new(format!("row-{}", roots.len()))),
                    vec![cell],
                )];
            }
            _ => {
                let plain = text.replace('|', "");
                if !plain.is_empty() {
                    content.content = vec![ComponentNode::text(plain)];
                }
            }
        }
        let block = model::block_node(content);
        let uid = block.id.as_ref().unwrap().0.clone();
        if let Some(offset) = text.find('|') {
            selection = Some(EditorSelection::caret(
                InlineContainerRef::Block(uid.clone()),
                offset,
            ));
        }
        if marked {
            selected.push(uid);
        }
        close(&mut stack, &mut roots, indent);
        stack.push((indent, block));
    }
    close(&mut stack, &mut roots, 0);
    if let (Some(anchor), Some(head)) = (selected.first(), selected.last()) {
        selection = Some(EditorSelection::Blocks {
            anchor: anchor.clone(),
            head: head.clone(),
        });
    }
    Outline {
        document: model::document(roots),
        selection,
    }
}

fn write_outline(engine: &EditorEngine) -> String {
    let selected = match engine.selection() {
        EditorSelection::Blocks { anchor, head } => engine.blocks_between(anchor, head),
        EditorSelection::Node(uid) => vec![uid.clone()],
        _ => Vec::new(),
    };
    fn visit(
        blocks: &[ComponentNode],
        engine: &EditorEngine,
        selected: &[String],
        indent: usize,
        out: &mut String,
    ) {
        for block in blocks {
            let content = &block.content[0];
            let uid = &block.id.as_ref().unwrap().0;
            let mut text = model::inline_text(&content.content);
            match engine.selection() {
                EditorSelection::Text(range)
                    if range.head.container == InlineContainerRef::Block(uid.clone()) =>
                {
                    text.insert(range.head.offset, '|');
                }
                _ => {}
            }
            for name in ["label", "width"] {
                if let Some(value) = content.attrs.get(name) {
                    text = value.as_str().map_or(value.to_string(), str::to_owned);
                }
            }
            let kind = match content.kind.0.as_str() {
                "paragraph" => "p",
                "heading" => "h",
                "bulleted_list_item" => "li",
                "divider" => "hr",
                other => other,
            };
            let mark = if selected.contains(uid) { "*" } else { "" };
            let line = format!("{}{mark}{kind} {text}", " ".repeat(indent));
            out.push_str(line.trim_end());
            out.push('\n');
            if let Some(children) = block.content.get(1) {
                visit(&children.content, engine, selected, indent + 2, out);
            }
        }
    }
    let mut out = String::new();
    let roots = model::children(engine.document(), None).unwrap();
    visit(roots, engine, &selected, 0, &mut out);
    out
}

fn tidy(source: &str) -> String {
    let lines = source.lines().filter(|line| !line.trim().is_empty());
    let margin = lines
        .clone()
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    lines
        .map(|line| format!("{}\n", line[margin..].trim_end()))
        .collect()
}

fn engine(source: &str) -> EditorEngine {
    let outline = outline(source);
    let mut engine = EditorEngine::new(
        outline.document,
        &catalog(),
        Profile::BlockDocument,
        EngineOptions::default(),
    )
    .unwrap();
    if let Some(selection) = outline.selection {
        engine.run(Command::SetSelection(selection));
    }
    engine
}

fn assert_valid(document: &ComponentDocumentV2) {
    validate_component_document(
        document,
        catalog().component_specs(),
        &ValidationLimits::default(),
        UnknownComponentPolicy::Reject,
    )
    .unwrap();
}

/// The block with this text or label.
fn find(engine: &EditorEngine, text: &str) -> String {
    fn visit(node: &ComponentNode, text: &str) -> Option<String> {
        if node.kind.0 == "block" {
            let content = &node.content[0];
            if model::inline_text(&content.content) == text && !text.is_empty()
                || content
                    .attrs
                    .get("label")
                    .is_some_and(|label| label == text)
                || content.kind.0 == text
            {
                return node.id.as_ref().map(|id| id.0.clone());
            }
        }
        node.content.iter().find_map(|node| visit(node, text))
    }
    visit(&engine.document().root, text).unwrap_or_else(|| panic!("no block {text}"))
}

/// Runs one action and compares the outline, with the selection if the
/// expected one shows it. Undo and redo must be exact and
/// take one step.
fn check(name: &str, before: &str, action: impl FnOnce(&mut EditorEngine), after: &str) {
    let mut engine = engine(before);
    let document = engine.document().clone();
    let revision = engine.revision();
    action(&mut engine);
    let mut result = write_outline(&engine);
    if !after.contains(['|', '*']) {
        result = tidy(&result.replace(['|', '*'], ""));
    }
    assert_eq!(result, tidy(after), "{name}");
    assert_valid(engine.document());
    let changed = engine.document().clone();
    if engine.revision() != revision {
        engine.run(Command::Undo);
        assert_eq!(engine.document(), &document, "{name}: undo");
        engine.run(Command::Redo);
        assert_eq!(engine.document(), &changed, "{name}: redo");
    } else {
        assert_eq!(changed, document, "{name}: change without a step");
    }
}

fn press(key: &str) -> impl FnOnce(&mut EditorEngine) {
    let input = match key {
        "Backspace" => EngineInput::Delete {
            direction: Direction::Backward,
            unit: DeleteUnit::Grapheme,
        },
        "Delete" => EngineInput::Delete {
            direction: Direction::Forward,
            unit: DeleteUnit::Grapheme,
        },
        "Enter" => EngineInput::InsertParagraph,
        "Mod+a" => EngineInput::Command(Command::SelectAll),
        "Mod+Shift+Down" => EngineInput::Command(Command::MoveDown),
        "Mod+Shift+Up" => EngineInput::Command(Command::MoveUp),
        key => {
            let mut chord = KeyChord::new(key.trim_start_matches("Shift+"));
            chord.shift = key.starts_with("Shift+");
            EngineInput::Key(chord)
        }
    };
    move |engine| drop(engine.handle(input))
}

const COLUMNS: &str = "
    p Before
    columns
      column
        p One
        p Two
      column
        p Three
    p After";

#[test]
fn text_does_not_join_across_a_border() {
    let caret = |text: &str, with: &str| COLUMNS.replace(text, with);
    let selected_columns = "
        p Before
        *columns
          column
            p One
            p Two
          column
            p Three
        p After";
    for (name, before, key, after) in [
        (
            "start of the first column",
            caret("One", "|One"),
            "Backspace",
            caret("One", "|One"),
        ),
        (
            "start of the second column",
            caret("Three", "|Three"),
            "Backspace",
            caret("Three", "|Three"),
        ),
        (
            "end of a column",
            caret("Two", "Two|"),
            "Delete",
            caret("Two", "Two|"),
        ),
        (
            "end of the last column",
            caret("Three", "Three|"),
            "Delete",
            caret("Three", "Three|"),
        ),
        (
            "after the container",
            caret("After", "|After"),
            "Backspace",
            selected_columns.into(),
        ),
        (
            "before the container",
            caret("Before", "Before|"),
            "Delete",
            selected_columns.into(),
        ),
        (
            "inside a column",
            caret("Two", "|Two"),
            "Backspace",
            "
            p Before
            columns
              column
                p One|Two
              column
                p Three
            p After"
                .into(),
        ),
    ] {
        check(name, &before, press(key), &after);
    }
}

#[test]
fn blocks_stay_in_their_part() {
    for (name, before, key, after) in [
        (
            "enter in an empty last paragraph",
            "
            columns
              column
                p One
                p |
              column
                p Two
            p",
            "Enter",
            "
            columns
              column
                p One
                p
                p |
              column
                p Two
            p",
        ),
        (
            "enter in an empty list item",
            "
            columns
              column
                li |
              column
                p Two
            p",
            "Enter",
            "
            columns
              column
                p |
              column
                p Two
            p",
        ),
        (
            "unnesting ends at the part",
            "
            columns
              column
                li One
                  li Nested|
              column
                li Two
            p",
            "Shift+Tab",
            "
            columns
              column
                li One
                li Nested|
              column
                li Two
            p",
        ),
        (
            "unnesting in a part",
            "
            columns
              column
                li One|
              column
                li Two
            p",
            "Shift+Tab",
            "
            columns
              column
                li One|
              column
                li Two
            p",
        ),
        (
            "nesting ignores the part before",
            "
            columns
              column
                li One
              column
                li |Two
            p",
            "Tab",
            "
            columns
              column
                li One
              column
                li |Two
            p",
        ),
        (
            "deleting all blocks of a column",
            "
            columns
              column
                *p One
                *p Two
              column
                p Three
            p",
            "Backspace",
            "
            columns
              column
                p |
              column
                p Three
            p",
        ),
    ] {
        check(name, before, press(key), after);
    }
}

#[test]
fn selections_across_a_border_select_blocks() {
    let text = |anchor: &'static str, head: &'static str| {
        move |engine: &mut EditorEngine| {
            let point = |text| TextPoint::new(InlineContainerRef::Block(find(engine, text)), 1);
            let range = TextRange {
                anchor: point(anchor),
                head: point(head),
            };
            engine.handle(EngineInput::SelectionChanged(EditorSelection::Text(range)));
        }
    };
    check(
        "from one column to the next",
        COLUMNS,
        text("Two", "Three"),
        "
        p Before
        columns
          column
            p One
            *p Two
          column
            *p Three
        p After",
    );
    check(
        "from outside into a column",
        COLUMNS,
        text("Before", "One"),
        "
        *p Before
        columns
          column
            *p One
            p Two
          column
            p Three
        p After",
    );
    // A range that spans a whole container stays text, as around a table.
    let mut engine = engine(COLUMNS);
    text("Before", "After")(&mut engine);
    assert!(matches!(engine.selection(), EditorSelection::Text(_)));
    engine.handle(EngineInput::InsertText { text: "-".into() });
    assert_eq!(write_outline(&engine), "p B-|fter\n");
}

#[test]
fn deleting_a_selection_removes_exactly_what_it_marks() {
    check(
        "part of two columns",
        "
        columns
          column
            p One
            *p Two
          column
            *p Three
            p Four
        p",
        press("Backspace"),
        "
        columns
          column
            p One|
          column
            p Four
        p",
    );
    check(
        "all of a column leaves it empty",
        "
        *p Before
        columns
          column
            *p One
          column
            p Two
        p",
        press("Backspace"),
        "
        columns
          column
            p
          column
            p Two
        p |",
    );
    check(
        "a whole container",
        "
        *p Before
        columns
          column
            p One
          column
            *p Two
        p",
        press("Backspace"),
        "
        p |",
    );
    check(
        "typing over a selection",
        "
        columns
          column
            p One
            *p Two
          column
            *p Three
            p Four
        p",
        |engine| drop(engine.handle(EngineInput::Key(KeyChord::new("x")))),
        "
        columns
          column
            p One
            p x|
          column
            p Four
        p",
    );
}

/// A tab in the middle is open; the selection starts or ends in it.
#[test]
fn what_a_selection_passes_over_in_hidden_tabs_is_left_alone() {
    const TABS: &str = "
        p Before
        tabs
          tab A
            p One
          tab B
            p Two
            p Three
          tab C
            p Four
        p After
        p";
    let select = |anchor: &'static str, head: &'static str| {
        move |engine: &mut EditorEngine| {
            engine.run(Command::Container(ContainerCommand::ShowPart(find(
                engine, "B",
            ))));
            let [anchor, head] = [anchor, head].map(|text| find(engine, text));
            engine.run(Command::SetSelection(EditorSelection::Blocks {
                anchor,
                head,
            }));
        }
    };
    for (name, ends, input, after) in [
        (
            "deleting to below",
            ("Three", "After"),
            EngineInput::Command(Command::DeleteBlocks),
            TABS.replace("            p Three\n", "")
                .replace("        p After\n", ""),
        ),
        (
            "deleting from above",
            ("Before", "Two"),
            EngineInput::Command(Command::DeleteBlocks),
            TABS.replace("        p Before\n", "")
                .replace("            p Two\n", ""),
        ),
        (
            "deleting upwards",
            ("Two", "Before"),
            EngineInput::Command(Command::DeleteBlocks),
            TABS.replace("        p Before\n", "")
                .replace("            p Two\n", ""),
        ),
        (
            "typing",
            ("Three", "After"),
            EngineInput::InsertText { text: "x".into() },
            TABS.replace("            p Three\n", "            p x\n")
                .replace("        p After\n", ""),
        ),
        (
            "turning into a list",
            ("Three", "After"),
            EngineInput::Command(Command::TurnInto {
                kind: "bulleted_list_item".into(),
                attrs: Default::default(),
            }),
            TABS.replace("p Three", "li Three")
                .replace("p After", "li After"),
        ),
        (
            "duplicating",
            ("Three", "After"),
            EngineInput::Command(Command::Duplicate),
            TABS.replace(
                "            p Three\n",
                "            p Three\n            p Three\n",
            )
            .replace("        p After\n", "        p After\n        p After\n"),
        ),
        (
            "everything",
            ("Before", "After"),
            EngineInput::Command(Command::DeleteBlocks),
            "p".into(),
        ),
    ] {
        let action = |engine: &mut EditorEngine| {
            select(ends.0, ends.1)(engine);
            engine.handle(input);
        };
        check(name, TABS, action, &after);
    }
    // Copying takes what is marked, moving leaves the rest behind.
    let mut source = engine(TABS);
    select("Three", "After")(&mut source);
    let slice = clipboard::selected(&source).unwrap();
    let external = clipboard::external_blocks(&slice, &source.schema().catalog);
    assert_eq!(clipboard::blocks_to_plain_text(&external), "Three\nAfter");
    check(
        "moving",
        TABS,
        |engine| {
            select("Three", "After")(engine);
            let uids = ["Three", "After"].map(|text| find(engine, text)).to_vec();
            let target = find(engine, "Before");
            engine.run(Command::MoveBlocks {
                uids,
                target,
                placement: BlockPlacement::Before,
            });
        },
        &TABS
            .replace("            p Three\n", "")
            .replace("        p After\n", "")
            .replace(
                "        p Before\n",
                "        p Three\n        p After\n        p Before\n",
            ),
    );
}

/// Which tab is open makes no difference. Selecting around the tabs, or all of what holds them,
/// takes everything.
#[test]
fn a_selection_that_ends_in_the_last_tab_leaves_the_others_alone() {
    const TABS: &str = "
        p Before
        columns
          column
            p One
          column
            p Two
            tabs
              tab A
                p Three
              tab B
                p Four
        p";
    let kept = "
        columns
          column
            p
          column
            tabs
              tab A
                p Three
              tab B
                p
        p";
    let nothing = "
        p Before
        columns
          column
            p One
          column
            p
        p";
    let blocks = |anchor: &'static str, head: &'static str| {
        move |engine: &mut EditorEngine| {
            let [anchor, head] = [anchor, head].map(|name| find(engine, name));
            engine.run(Command::SetSelection(EditorSelection::Blocks {
                anchor,
                head,
            }));
        }
    };
    type Select = Box<dyn FnOnce(&mut EditorEngine)>;
    let cases: [(&str, Select, &str); 4] = [
        ("from above", Box::new(blocks("Before", "Four")), kept),
        ("upwards", Box::new(blocks("Four", "Before")), kept),
        ("to the tabs", Box::new(blocks("Two", "tabs")), nothing),
        (
            "all of the column",
            Box::new(|engine| {
                let two = InlineContainerRef::Block(find(engine, "Two"));
                engine.run(Command::SetSelection(EditorSelection::caret(two, 0)));
                engine.run(Command::SelectAll);
                engine.run(Command::SelectAll);
            }),
            nothing,
        ),
    ];
    for (name, select, after) in cases {
        let action = |engine: &mut EditorEngine| {
            engine.run(Command::Container(ContainerCommand::ShowPart(find(
                engine, "B",
            ))));
            select(engine);
            engine.run(Command::DeleteBlocks);
        };
        check(name, TABS, action, after);
    }
}

/// Composition replaces a selection like typing, and always ends.
#[test]
fn an_input_method_replaces_selected_blocks() {
    for (name, before, after) in [
        (
            "across columns",
            "
            columns
              column
                p One
                *p Two
              column
                *p Three
                p Four
            p",
            "
            columns
              column
                p One
                p x|
              column
                p Four
            p",
        ),
        ("a divider", "*hr\np", "p x|\np"),
    ] {
        let compose = |engine: &mut EditorEngine| {
            engine.handle(EngineInput::CompositionStart);
            let range = engine.selection().text_range().expect("a caret").clone();
            assert!(range.is_collapsed(), "{name}");
            engine.handle(EngineInput::CompositionEnd {
                container: range.head.container,
                dom_text: "x".into(),
                dom_caret: Some(1),
            });
        };
        let mut edited = engine(before);
        let original = edited.document().clone();
        compose(&mut edited);
        assert_eq!(write_outline(&edited), tidy(after), "{name}");
        edited.run(Command::Undo);
        assert_eq!(edited.document(), &original, "{name}: one step");
    }
}

/// A change from elsewhere leaves readers and writers where they are.
#[test]
fn replacing_the_document_keeps_the_open_tab() {
    let before = "
        p Before
        tabs
          tab A
            p One|
          tab B
            p Two
        p";
    let mut editor = engine(before);
    let (tabs, a) = (find(&editor, "tabs"), find(&editor, "A"));
    let one = editor.document().clone();
    // Someone else moves the other tab to the front.
    let mut changed = one.clone();
    changed.root.content[0].content[1].content[1]
        .content
        .reverse();
    editor.replace_document(changed, HistoryPolicy::Preserve);
    assert_eq!(editor.active_part(&tabs), Some(a.clone()));
    assert!(write_outline(&editor).contains("One|"));
    editor.handle(EngineInput::InsertText { text: "!".into() });
    assert!(write_outline(&editor).contains("One!|"));
    editor.run(Command::Undo);
    assert_eq!(editor.active_part(&tabs), Some(a.clone()));

    // The open tab is removed, its block moved to a new one: the caret goes on being shown.
    let mut changed = editor.document().clone();
    let parts = &mut changed.root.content[0].content[1].content[1].content;
    let blocks = parts
        .iter_mut()
        .find(|part| part.id.as_ref().is_some_and(|id| id.0 == a))
        .and_then(|part| part.content.pop())
        .unwrap();
    parts.retain(|part| part.id.as_ref().is_some_and(|id| id.0 != a));
    let mut added = ComponentNode::new("tab");
    added.attrs.insert("label".into(), json!("New"));
    let mut added = model::block_node(added);
    added.content.push(blocks);
    parts.push(added);
    editor.replace_document(changed, HistoryPolicy::Preserve);
    assert_eq!(editor.active_part(&tabs), Some(find(&editor, "New")));
    assert!(write_outline(&editor).contains("One|"));

    // The block with the caret is removed: the caret goes to text that is shown.
    let mut editor = engine(
        "
        tabs
          tab A
            p One
          tab B
            p Two
        p Below|
        p",
    );
    let (tabs, b) = (find(&editor, "tabs"), find(&editor, "B"));
    editor.run(Command::Container(ContainerCommand::ShowPart(b.clone())));
    let mut changed = editor.document().clone();
    changed.root.content[0].content.remove(1);
    editor.replace_document(changed, HistoryPolicy::Preserve);
    assert_eq!(editor.active_part(&tabs), Some(b));
    assert!(write_outline(&editor).contains("p |Two"));
}

#[test]
fn parts_that_repair_could_not_create_are_refused() {
    let mut catalog = EditorCatalog::block_document();
    catalog
        .register_block(
            ComponentSpec::part("tab", "Tab")
                .attribute("label", AttributeSpec::required(AttributeType::String)),
        )
        .unwrap();
    let tabs = ComponentSpec::container("tabs", "Tabs", ContainerSpec::tabs("tab"));
    assert!(catalog.register_block(tabs).is_err());
}

#[test]
fn tabs_open_from_the_keyboard() {
    let source = "
        tabs
          tab A
            p One|
            columns
              column
                p Inner
              column
                p
          tab B
            p Two
          tab C
            p Three
        p After";
    let alt = |key: &str| {
        let mut chord = KeyChord::new(key);
        chord.alt = true;
        EngineInput::Key(chord)
    };
    let mut editor = engine(source);
    for (key, caret) in [
        ("PageDown", "p |Two"),
        ("PageDown", "p |Three"),
        ("PageDown", "p |One"),
        ("PageUp", "p |Three"),
    ] {
        editor.handle(alt(key));
        assert!(write_outline(&editor).contains(caret), "{key} {caret}");
    }
    // From within columns inside a tab, and with the tabs selected.
    editor.run(Command::SetSelection(EditorSelection::caret(
        InlineContainerRef::Block(find(&editor, "Inner")),
        0,
    )));
    editor.handle(alt("PageDown"));
    assert!(write_outline(&editor).contains("p |Two"));
    let tabs = find(&editor, "tabs");
    for _ in 0..2 {
        press("Escape")(&mut editor);
    }
    let selected = editor.selection().clone();
    assert!(write_outline(&editor).contains("*tabs"));
    editor.handle(EngineInput::Key(KeyChord::new("ArrowRight")));
    assert_eq!(editor.active_part(&tabs), Some(find(&editor, "C")));
    assert_eq!(editor.selection(), &selected);
    editor.handle(EngineInput::Key(KeyChord::new("ArrowLeft")));
    assert_eq!(editor.active_part(&tabs), Some(find(&editor, "B")));
    assert_eq!(editor.revision(), 0);
    // Elsewhere the keys do nothing.
    editor.run(Command::SetSelection(EditorSelection::caret(
        InlineContainerRef::Block(find(&editor, "After")),
        0,
    )));
    editor.handle(alt("PageDown"));
    assert_eq!(editor.active_part(&tabs), Some(find(&editor, "B")));
}

#[test]
fn select_all_grows_from_the_block_to_the_document() {
    let mut engine = engine(
        "
        p Before
        tabs
          tab Notes
            columns
              column
                p O|ne
                p Two
              column
                p Three
            p Four
        p After",
    );
    let mut sizes = Vec::new();
    for _ in 0..5 {
        engine.run(Command::SelectAll);
        sizes.push(match engine.selection() {
            EditorSelection::Text(range) => format!("{}", range.head.offset - range.anchor.offset),
            _ => write_outline(&engine).matches('*').count().to_string(),
        });
    }
    assert_eq!(sizes, ["3", "2", "7", "11", "11"]);
}

#[test]
fn a_block_selection_moves_over_containers_and_through_parts() {
    for (name, start, key, end) in [
        ("onto the container", "Before", "ArrowDown", "columns"),
        ("past the container", "columns", "ArrowDown", "After"),
        ("back onto the container", "After", "ArrowUp", "columns"),
        ("into the next column", "Two", "ArrowDown", "Three"),
        ("out of the last column", "Three", "ArrowDown", "After"),
        ("into the column before", "Three", "ArrowUp", "Two"),
        ("out of the first column", "One", "ArrowUp", "Before"),
        ("to the container around", "Two", "Escape", "columns"),
    ] {
        let mut engine = engine(COLUMNS);
        let uid = find(&engine, start);
        engine.run(Command::SetSelection(EditorSelection::Blocks {
            anchor: uid.clone(),
            head: uid,
        }));
        press(key)(&mut engine);
        let expected = find(&engine, end);
        assert_eq!(
            engine.selection(),
            &EditorSelection::Blocks {
                anchor: expected.clone(),
                head: expected
            },
            "{name}"
        );
    }
    let mut engine = engine(COLUMNS);
    engine.run(Command::SelectNode(find(&engine, "columns")));
    press("Enter")(&mut engine);
    assert!(write_outline(&engine).contains("p |One"));
}

#[test]
fn keys_move_blocks_from_part_to_part() {
    let mut engine = engine(
        "
        p Before
        columns
          column
            p One
            p Two|
          column
            p Three
        p After",
    );
    let place = |engine: &EditorEngine| {
        let (parent, index) = engine.location(&find(engine, "Two")).unwrap();
        let column = parent.map(|parent| engine.location(&parent).unwrap().1);
        (column, index)
    };
    let mut places = Vec::new();
    for key in ["Down", "Down", "Down", "Up", "Up", "Up", "Up", "Up"] {
        press(&format!("Mod+Shift+{key}"))(&mut engine);
        assert_valid(engine.document());
        places.push(place(&engine));
    }
    assert_eq!(
        places,
        [
            (Some(1), 0),
            (Some(1), 1),
            (None, 2),
            // Upwards a container is passed over like any other block.
            (None, 1),
            (None, 0),
            (None, 0),
            (None, 0),
            (None, 0),
        ]
    );
}

#[test]
fn dropping_moves_blocks_between_parts_and_makes_columns() {
    let drop_at = |block: &'static str, target: &'static str, placement| {
        move |engine: &mut EditorEngine| {
            engine.run(Command::MoveBlocks {
                uids: vec![find(engine, block)],
                target: find(engine, target),
                placement,
            });
        }
    };
    use BlockPlacement::*;
    for (name, before, action, after) in [
        (
            "into another column",
            COLUMNS,
            ("Two", "Three", Before),
            "
            p Before
            columns
              column
                p One
              column
                p Two
                p Three
            p After",
        ),
        (
            "the only block of a column",
            COLUMNS,
            ("Three", "Before", After),
            "
            p Before
            p Three
            columns
              column
                p One
                p Two
              column
                p
            p After",
        ),
        (
            "beside a block",
            "
            p One
            p Two
            p Three",
            ("Three", "One", Right),
            "
            columns
              column
                p One
              column
                p Three
            p Two",
        ),
        (
            "before a block of the same row",
            "
            p One
            p Two
            p Three",
            ("One", "Two", Left),
            "
            columns
              column
                p One
              column
                p Two
            p Three",
        ),
        (
            "beside a column",
            COLUMNS,
            ("After", "Three", Left),
            "
            p Before
            columns
              column
                p One
                p Two
              column
                p After
              column
                p Three
            p",
        ),
        (
            "columns do not go into columns",
            "
            columns
              column
                p One
              column
                p Two
            tabs
              tab Notes
                columns
                  column
                    p Three
                  column
                    p Four
            p",
            ("tabs", "One", Before),
            "
            columns
              column
                p One
              column
                p Two
            tabs
              tab Notes
                columns
                  column
                    p Three
                  column
                    p Four
            p",
        ),
    ] {
        let (block, target, placement) = action;
        check(
            name,
            &format!("{before}\n"),
            drop_at(block, target, placement),
            after,
        );
    }
}

#[test]
fn commands_arrange_blocks() {
    let run = |command: fn(&EditorEngine) -> ContainerCommand| {
        move |engine: &mut EditorEngine| {
            let command = command(engine);
            engine.run(Command::Container(command));
        }
    };
    use ContainerCommand::*;
    for (name, before, action, after) in [
        (
            "one block becomes the first of two columns",
            "
            p O|ne
            p Two",
            run(|_| Wrap {
                kind: "columns".into(),
            }),
            "
            columns
              column
                p O|ne
              column
                p
            p Two",
        ),
        (
            "three blocks become three columns",
            "
            *p One
            *p Two
            *p Three
            p",
            run(|_| Wrap {
                kind: "columns".into(),
            }),
            "
            columns
              column
                *p One
              column
                *p Two
              column
                *p Three
            p",
        ),
        (
            "blocks become a tab",
            "
            *p One
            *p Two
            p",
            run(|_| Wrap {
                kind: "tabs".into(),
            }),
            "
            tabs
              tab Tab 1
                *p One
                *p Two
            p",
        ),
        (
            "columns do not nest",
            &COLUMNS.replace("One", "One|"),
            run(|_| Wrap {
                kind: "columns".into(),
            }),
            &COLUMNS.replace("One", "One|"),
        ),
        (
            "a new column",
            COLUMNS,
            run(|engine| AddPart {
                container: find(engine, "columns"),
                after: engine.part_around(&find(engine, "One")),
            }),
            "
            p Before
            columns
              column
                p One
                p Two
              column
                p |
              column
                p Three
            p After",
        ),
        (
            "removing the first of two columns",
            &COLUMNS.replace("One", "One|"),
            run(|engine| RemovePart(engine.part_around(&find(engine, "One")).unwrap())),
            "
            p Before
            p One|
            p Two
            p Three
            p After",
        ),
        (
            "removing a middle column",
            "
            columns
              column
                p One
              column
                p Two|
              column
                p Three
            p",
            run(|engine| RemovePart(engine.part_around(&find(engine, "Two")).unwrap())),
            "
            columns
              column
                p One
                p Two|
              column
                p Three
            p",
        ),
        (
            "removing a tab",
            "
            tabs
              tab A
                p One
              tab B
                p Tw|o
            p",
            run(|engine| RemovePart(find(engine, "B"))),
            "
            tabs
              tab A
                p |One
            p",
        ),
        (
            "renaming a tab",
            "
            tabs
              tab A
                p One|
            p",
            run(|engine| Rename {
                part: find(engine, "A"),
                label: " Notes ".into(),
            }),
            "
            tabs
              tab Notes
                p One|
            p",
        ),
        (
            "moving a tab",
            "
            tabs
              tab A
                p One|
              tab B
                p Two
            p",
            run(|engine| MovePart {
                part: find(engine, "A"),
                forward: true,
            }),
            "
            tabs
              tab B
                p Two
              tab A
                p One|
            p",
        ),
        (
            "dissolving tabs keeps the names people chose",
            "
            tabs
              tab A
                p One|
              tab B
                p Two
              tab Tab 3
                p Three
              tab Tab two
                p Four
            p",
            run(|engine| Dissolve(find(engine, "tabs"))),
            "
            h A
            p One|
            h B
            p Two
            p Three
            h Tab two
            p Four
            p",
        ),
        (
            "resizing",
            COLUMNS,
            run(|engine| Resize {
                container: find(engine, "columns"),
                shares: vec![2., 1.],
            }),
            "
            p Before
            columns
              column 66.7
                p One
                p Two
              column 33.3
                p Three
            p After",
        ),
    ] {
        check(name, before, action, after);
    }
}

#[test]
fn columns_without_a_width_share_what_is_left() {
    for (widths, expected) in [
        (vec!["", ""], vec![50, 50]),
        (vec!["60", ""], vec![60, 40]),
        (vec!["20", "", ""], vec![20, 40, 40]),
        // A column added to a full row, whose widths are rounded.
        (vec!["33.3", "33.3", "33.3", ""], vec![25, 25, 25, 25]),
        (vec!["100", ""], vec![50, 50]),
    ] {
        let columns = widths
            .iter()
            .map(|width| format!("  column {width}\n    p Text\n"))
            .collect::<String>();
        let engine = engine(&format!("columns\n{columns}p"));
        let shares = engine
            .column_shares(&find(&engine, "columns"))
            .iter()
            .map(|share| share.round() as i32)
            .collect::<Vec<_>>();
        assert_eq!(shares, expected, "{widths:?}");
    }
}

#[test]
fn opening_a_document_repairs_its_arrangement_without_losing_content() {
    for (name, before, after) in [
        (
            "one column",
            "
            columns
              column
                p One
            p",
            "
            p |One
            p",
        ),
        (
            "too many columns",
            "
            columns
              column
                p 1
              column
                p 2
              column
                p 3
              column
                p 4
              column
                p 5
            p",
            "
            columns
              column
                p |1
              column
                p 2
              column
                p 3
              column
                p 4
                p 5
            p",
        ),
        (
            "blocks between columns, an empty column and a stray tab",
            "
            columns
              p One
              p Two
              column
              tab Notes
                p Three
            p",
            "
            columns
              column
                p |One
                p Two
              column
                p
              column
                h Notes
                p Three
            p",
        ),
        (
            "columns in columns",
            "
            columns
              column
                toggle One
                  columns
                    column
                      p Two
                    column
                      p Three
              column
                p Four
            p",
            "
            columns
              column
                toggle |One
                  p Two
                  p Three
              column
                p Four
            p",
        ),
        ("no part at all", "columns\np Text", "p |Text"),
    ] {
        let engine = engine(before);
        assert_eq!(write_outline(&engine), tidy(after), "{name}");
        assert_valid(engine.document());
    }
}

#[test]
fn arrow_keys_leave_tables_and_dividers_across_borders() {
    for (name, key, from, expected) in [
        ("down out of a table", "ArrowDown", "table", "After"),
        ("up out of a table", "ArrowUp", "table", "One"),
        // The second tab is hidden and stays so.
        ("up from a divider", "ArrowUp", "divider", "One"),
    ] {
        let mut engine = engine(
            "
            tabs
              tab A
                p One
              tab B
                p Two
            hr
            columns
              column
                hr
              column
                table
            p After",
        );
        if from == "table" {
            // Leaves only the table in a column by itself.
            let table = engine.block(&find(&engine, "table")).unwrap();
            let row = table.content[0].content[0].id.as_ref().unwrap().0.clone();
            engine.run(Command::SetSelection(EditorSelection::caret(
                InlineContainerRef::Cell { row, col: 0 },
                0,
            )));
        } else {
            let divider = find(&engine, from);
            engine.run(Command::SetSelection(EditorSelection::Node(divider)));
        }
        press(key)(&mut engine);
        let caret = engine.selection().text_range().unwrap().head.clone();
        let InlineContainerRef::Block(uid) = caret.container else {
            panic!("{name}: still in the table");
        };
        assert_eq!(uid, find(&engine, expected), "{name}");
        assert_eq!(engine.revision(), 0, "{name}");
    }
}

#[test]
fn copies_keep_whole_containers_and_otherwise_only_blocks() {
    // What is selected, what other applications get, where it is pasted, and the result.
    for (name, before, plain, target, after) in [
        (
            "whole columns",
            "
            *columns
              column 60
                p One
              column 40
                p Two
            p",
            "One\nTwo",
            "
            p Here|
            p",
            "
            p Here
            columns
              column 60
                p One
              column 40
                p Two
            p",
        ),
        (
            "tabs give headings elsewhere",
            "
            toggle More
              *tabs
                tab A
                  p One
                tab B
                  p Two
            p",
            "A\nOne\nB\nTwo",
            "
            p Here|
            p",
            "
            p Here
            tabs
              tab A
                p One
              tab B
                p Two
            p",
        ),
        (
            "columns pasted into a column lose their arrangement",
            "
            *columns
              column
                p One
              column
                p Two
            p",
            "One\nTwo",
            "
            columns
              column
                p Here|
              column
                p There
            p",
            "
            columns
              column
                p Here
                p One
                p Two
              column
                p There
            p",
        ),
        (
            "blocks across a border",
            "
            p Before
            columns
              column
                p One
                *p Two
              column
                p Three
            *p After",
            "Two\nThree\nAfter",
            "
            p Here|
            p",
            "
            p Here
            p Two
            p Three
            p After
            p",
        ),
        (
            "one tab",
            "
            tabs
              *tab A
                p One
              tab B
                p Two
            p",
            "A\nOne",
            "
            p Here|
            p",
            "
            p Here
            h A
            p One
            p",
        ),
    ] {
        let source = engine(before);
        let slice = clipboard::selected(&source).unwrap();
        let external = clipboard::external_blocks(&slice, &source.schema().catalog);
        assert_eq!(clipboard::blocks_to_plain_text(&external), plain, "{name}");
        let raw = clipboard::encode_slice(&slice, source.schema()).unwrap();
        let paste = |engine: &mut EditorEngine| {
            let internal = clipboard::decode_slice(&raw, engine.schema());
            assert!(internal.is_some(), "{name}");
            engine.handle(EngineInput::Paste(clipboard::PasteContent {
                internal,
                ..Default::default()
            }));
        };
        check(name, target, paste, after);
    }
    // Text from before to after a container takes it along.
    let mut source = engine(COLUMNS);
    let [anchor, head] = [("Before", 3), ("After", 2)].map(|(text, offset)| {
        TextPoint::new(InlineContainerRef::Block(find(&source, text)), offset)
    });
    source.run(Command::SetSelection(EditorSelection::Text(TextRange {
        anchor,
        head,
    })));
    let slice = clipboard::selected(&source).unwrap();
    let external = clipboard::external_blocks(&slice, &source.schema().catalog);
    assert_eq!(
        clipboard::blocks_to_plain_text(&external),
        "ore\nOne\nTwo\nThree\nAf"
    );
}

#[test]
fn hidden_tabs_show_what_is_touched() {
    let source = "
        p Before|
        tabs
          tab A
            p One
          tab B
            p Two
        p After";
    let mut engine = engine(source);
    let (tabs, a, b) = (
        find(&engine, "tabs"),
        find(&engine, "A"),
        find(&engine, "B"),
    );
    let two = find(&engine, "Two");
    let document = engine.document().clone();
    assert_eq!(engine.active_part(&tabs), Some(a.clone()));

    engine.run(Command::Container(ContainerCommand::ShowPart(b.clone())));
    assert_eq!(engine.active_part(&tabs), Some(b.clone()));
    assert!(
        write_outline(&engine).contains("Before|"),
        "a caret elsewhere stays"
    );
    assert_eq!((engine.document(), engine.revision()), (&document, 0));

    // A caret in the tab that disappears goes to the new one.
    engine.run(Command::SetSelection(EditorSelection::caret(
        InlineContainerRef::Block(two.clone()),
        3,
    )));
    engine.handle(EngineInput::InsertText { text: "!".into() });
    engine.run(Command::Container(ContainerCommand::ShowPart(a.clone())));
    assert!(write_outline(&engine).contains("p |One"));

    // Undo returns to where it changes something.
    let outputs = engine.run(Command::Undo);
    assert_eq!(engine.active_part(&tabs), Some(b.clone()));
    assert!(
        outputs.iter().any(
            |output| matches!(output, EngineOutput::Render(plan) if plan.dirty.contains(&tabs))
        )
    );

    // So do a link to a block and a selection.
    engine.run(Command::Container(ContainerCommand::ShowPart(a.clone())));
    engine.run(Command::ScrollToBlock {
        uid: two.clone(),
        highlight: true,
    });
    assert_eq!(engine.active_part(&tabs), Some(b.clone()));
    engine.run(Command::SelectNode(find(&engine, "One")));
    assert_eq!(engine.active_part(&tabs), Some(a.clone()));

    // A tab that is gone gives way to the first one.
    engine.run(Command::Container(ContainerCommand::ShowPart(b.clone())));
    engine.replace_document(
        outline("tabs\n  tab C\n    p Three\np").document,
        HistoryPolicy::Reset,
    );
    let tabs = find(&engine, "tabs");
    assert_eq!(engine.active_part(&tabs), Some(find(&engine, "C")));
}

#[test]
fn entries_insert_complete_containers_where_they_fit() {
    let mut document = engine("p |");
    let labels = |engine: &EditorEngine| {
        engine
            .slash_items("")
            .into_iter()
            .map(|item| item.label)
            .filter(|label| ["Columns", "Tabs"].contains(&label.as_str()))
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(&document), ["Columns", "Tabs"]);
    document.handle(EngineInput::InsertText {
        text: "/columns".into(),
    });
    document.run(Command::AcceptSuggestion);
    assert_eq!(
        write_outline(&document),
        tidy(
            "
            columns
              column
                p |
              column
                p
            p"
        )
    );
    assert_eq!(labels(&document), ["Tabs"]);
}

/// The blocks in each hidden tab in which the selection neither begins nor
/// ends, with the container.
fn passed_over(engine: &EditorEngine) -> Vec<(String, Vec<String>)> {
    let ends = match engine.selection() {
        EditorSelection::Text(range) => [&range.anchor, &range.head]
            .into_iter()
            .filter_map(|point| engine.container_owner(&point.container))
            .collect(),
        EditorSelection::Blocks { anchor, head } => vec![anchor.clone(), head.clone()],
        EditorSelection::Node(uid) | EditorSelection::Cells { table: uid, .. } => {
            vec![uid.clone()]
        }
    };
    let mut found = Vec::new();
    for tabs in model::block_order(engine.document()) {
        let Some(open) = engine.active_part(&tabs) else {
            continue;
        };
        for tab in model::children(engine.document(), Some(&tabs)).unwrap() {
            let uid = &tab.id.as_ref().unwrap().0;
            if *uid != open && !ends.iter().any(|end| model::find(tab, end).is_some()) {
                let blocks = model::block_order(&model::document(vec![tab.clone()]));
                found.push((tabs.clone(), blocks));
            }
        }
    }
    found
}

/// Any sequence of commands leaves a valid document whose selection can be
/// used, and undoing all of it gives back the first document exactly.
#[test]
fn random_edits_stay_valid_and_undo_exactly() {
    struct Random(u64);
    impl Random {
        fn below(&mut self, bound: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % bound as u64) as usize
        }
        fn pick(&mut self, uids: &[String]) -> String {
            uids[self.below(uids.len())].clone()
        }
    }
    let source = "
        p Before
        columns
          column 60
            p One
            toggle Two
              li Three
          column 40
            tabs
              tab A
                p Four
                hr
              tab B
                p
        tabs
          tab C
            columns
              column
                quote Five
              column
                p Six
        p After";
    for seed in 1..=200u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut engine = engine(source);
        let first = engine.document().clone();
        let mut trace = Vec::new();
        for _ in 0..60 {
            let uids = model::block_order(engine.document());
            let texts = uids
                .iter()
                .filter(|uid| {
                    model::content(engine.document(), uid)
                        .is_some_and(|content| model::is_text_kind(&content.kind.0))
                })
                .cloned()
                .collect::<Vec<_>>();
            let point = |random: &mut Random| {
                let container = InlineContainerRef::Block(random.pick(&texts));
                let length = engine
                    .inline(&container)
                    .map_or(0, |nodes| model::inline_len(nodes));
                TextPoint::new(container, random.below(length + 1))
            };
            let selection = match random.below(5) {
                0 => Some(EditorSelection::Blocks {
                    anchor: random.pick(&uids),
                    head: random.pick(&uids),
                }),
                1 => Some(EditorSelection::Node(random.pick(&uids))),
                2 => Some(EditorSelection::Text(TextRange {
                    anchor: point(&mut random),
                    head: point(&mut random),
                })),
                3 => Some(EditorSelection::Text(TextRange::caret(point(&mut random)))),
                _ => None,
            };
            let direction = [Direction::Backward, Direction::Forward][random.below(2)];
            let forward = random.below(2) == 0;
            let uid = random.pick(&uids);
            let command = match random.below(26) {
                0 => Command::SplitBlock,
                1 | 2 => Command::Delete {
                    direction,
                    unit: DeleteUnit::Grapheme,
                },
                3 => Command::InsertText("x".into()),
                4 => Command::Indent,
                5 => Command::Outdent,
                6 => Command::MoveUp,
                7 => Command::MoveDown,
                8 => Command::Duplicate,
                9 => Command::DeleteBlocks,
                10..=14 => Command::MoveBlocks {
                    uids: vec![uid],
                    target: random.pick(&uids),
                    placement: [
                        BlockPlacement::Before,
                        BlockPlacement::After,
                        BlockPlacement::Inside,
                        BlockPlacement::Left,
                        BlockPlacement::Right,
                    ][random.below(5)],
                },
                15 => Command::SelectAll,
                16 => Command::MoveSelection {
                    direction,
                    extend: forward,
                },
                17 => Command::EditSelected,
                18 => Command::Container(ContainerCommand::Wrap {
                    kind: ["columns", "tabs"][random.below(2)].into(),
                }),
                19 => Command::Container(ContainerCommand::AddPart {
                    container: uid,
                    after: None,
                }),
                20 => Command::Container(ContainerCommand::RemovePart(uid)),
                21 => Command::Container(ContainerCommand::MovePart { part: uid, forward }),
                22 => Command::Container(ContainerCommand::ShowPart(uid)),
                23 => Command::Container(ContainerCommand::Dissolve(uid)),
                24 => {
                    // A copy of any block, containers and parts included.
                    let block = engine.block(&uid).unwrap().clone();
                    Command::InsertBlocks {
                        at: InsertAt::Selection,
                        nodes: vec![block],
                    }
                }
                _ => Command::FocusAfterBlock(uid),
            };
            trace.push(format!("{selection:?}\n  {command:?}"));
            if let Some(selection) = selection {
                engine.handle(EngineInput::SelectionChanged(selection));
            }
            let removes = matches!(
                command,
                Command::SplitBlock
                    | Command::Delete { .. }
                    | Command::InsertText(_)
                    | Command::DeleteBlocks
            );
            let unseen = if removes {
                passed_over(&engine)
            } else {
                Vec::new()
            };
            let outputs = engine.run(command);
            let context = || {
                format!(
                    "seed {seed}\n{}",
                    trace[trace.len().saturating_sub(3)..].join("\n")
                )
            };
            for (tabs, blocks) in &unseen {
                assert!(
                    engine.block(tabs).is_none()
                        || blocks.iter().all(|uid| engine.block(uid).is_some()),
                    "lost unseen: {}",
                    context()
                );
            }
            for output in &outputs {
                assert!(
                    !format!("{output:?}").starts_with("Request(Error"),
                    "{output:?} {}",
                    context()
                );
            }
            if let Err(error) = validate_component_document(
                engine.document(),
                &engine.schema().catalog,
                &ValidationLimits::default(),
                UnknownComponentPolicy::Reject,
            ) {
                panic!("{error}: {}", context());
            }
            let selected = match engine.selection() {
                EditorSelection::Text(range) => {
                    assert_eq!(
                        engine
                            .container_owner(&range.anchor.container)
                            .map(|uid| engine.part_around(&uid)),
                        engine
                            .container_owner(&range.head.container)
                            .map(|uid| engine.part_around(&uid)),
                        "text across a border: {}",
                        context()
                    );
                    engine.container_owner(&range.head.container)
                }
                EditorSelection::Blocks { head, .. } | EditorSelection::Node(head) => {
                    Some(head.clone())
                }
                EditorSelection::Cells { table, .. } => Some(table.clone()),
            };
            assert!(
                selected.is_some_and(|uid| engine.block(&uid).is_some()),
                "{}",
                context()
            );
        }
        let last = engine.document().clone();
        while engine.can_undo() {
            engine.run(Command::Undo);
        }
        assert_eq!(engine.document(), &first, "seed {seed}: undo");
        while engine.can_redo() {
            engine.run(Command::Redo);
        }
        assert_eq!(engine.document(), &last, "seed {seed}: redo");
    }
}
