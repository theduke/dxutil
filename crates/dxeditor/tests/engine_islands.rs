//! Islands of an application: identities by exact path, clipboard, insertion.
use dxeditor::engine::{
    Command, EditorEngine, EditorSelection, EngineInput, EngineOptions, Profile,
    clipboard::{self, ClipboardSlice, PasteContent},
    model,
    schema::EditingSchema,
};
use dxeditor::{
    AttributeSpec, AttributeType, BlockInsert, ClipboardPolicy, ComponentNode, ComponentSpec,
    EditorCatalog, InsertGroup, InsertSpec, IslandIdentity, IslandSpec, PlainTextFallback,
};
use serde_json::{Value, json};

const FIRST: &str = "019a5555-5555-7555-8555-000000000001";
const SECOND: &str = "019a5555-5555-7555-8555-000000000002";
const ENTITY: &str = "019a5555-5555-7555-8555-0000000000ee";

fn entry(id: &str, label: &str, attrs: Value) -> BlockInsert {
    BlockInsert::new(
        id,
        InsertSpec {
            label: label.into(),
            description: String::new(),
            icon: "graph".into(),
            keywords: Vec::new(),
            group: InsertGroup::Media,
            shortcut: None,
        },
    )
    .attributes(attrs.as_object().unwrap().clone())
}

/// A tree of parts stored flat in one attribute, each with an identity.
fn widget() -> ComponentSpec {
    ComponentSpec::island(
        "widget",
        "Widget",
        IslandSpec::default()
            .identity(IslandIdentity::Block("self".into()))
            .identity(IslandIdentity::Owned("parts/*/uid".into())),
    )
    .insert(entry(
        "gallery",
        "Picture gallery",
        json!({"parts": [{"uid": FIRST, "children": []}]}),
    ))
    .insert(entry("chart", "Bar chart", json!({})))
    .attribute("self", AttributeSpec::optional(AttributeType::String))
    .attribute("parts", AttributeSpec::optional(AttributeType::Array))
    .attribute("summary", AttributeSpec::optional(AttributeType::String))
    .attribute(
        "layout",
        AttributeSpec::optional(AttributeType::String).with_default(json!("slider")),
    )
}

fn catalog() -> EditorCatalog {
    let mut catalog = EditorCatalog::block_document();
    catalog.register_block(widget()).unwrap();
    catalog
}

fn engine(catalog: &EditorCatalog, blocks: Vec<ComponentNode>) -> EditorEngine {
    EditorEngine::new(
        model::document(blocks),
        catalog,
        Profile::BlockDocument,
        EngineOptions::default(),
    )
    .unwrap()
}

fn island(kind: &str, attrs: Value) -> ComponentNode {
    let mut node = ComponentNode::new(kind);
    node.attrs = attrs.as_object().unwrap().clone();
    model::block_node(node)
}

fn uid(block: &ComponentNode) -> String {
    block.id.as_ref().unwrap().0.clone()
}

/// A widget whose second part refers to the first and carries a parameter that
/// is called `id` but belongs to someone else.
fn sample() -> ComponentNode {
    let mut block = island(
        "widget",
        json!({
            "parts": [
                {"uid": FIRST, "children": [SECOND]},
                {"uid": SECOND, "parent": FIRST, "params": {"id": ENTITY}},
            ],
            "summary": "Two parts",
        }),
    );
    let id = uid(&block);
    block.content[0].attrs.insert("self".into(), json!(id));
    block
}

fn islands<'a>(engine: &'a EditorEngine, kind: &str) -> Vec<&'a ComponentNode> {
    model::children(engine.document(), None)
        .unwrap()
        .iter()
        .filter(|block| block.content[0].kind.0 == kind)
        .collect()
}

fn assert_independent_copy(original: &ComponentNode, copy: &ComponentNode) {
    let (before, after) = (&original.content[0].attrs, &copy.content[0].attrs);
    assert_ne!(uid(original), uid(copy));
    assert_eq!(after["self"], json!(uid(copy)));
    for part in 0..2 {
        assert_ne!(before["parts"][part]["uid"], after["parts"][part]["uid"]);
    }
    assert_eq!(
        after["parts"][0]["children"][0], after["parts"][1]["uid"],
        "references follow"
    );
    assert_eq!(after["parts"][1]["parent"], after["parts"][0]["uid"]);
    assert_eq!(after["parts"][1]["params"]["id"], json!(ENTITY));
    assert_eq!(after["summary"], before["summary"]);
}

#[test]
fn duplicates_are_independent_and_undo_restores_the_document() {
    let source = sample();
    let mut e = engine(&catalog(), vec![source.clone()]);
    let before = e.document().clone();
    e.run(Command::SetSelection(EditorSelection::Node(uid(&source))));
    e.run(Command::Duplicate);
    let copies = islands(&e, "widget");
    assert_eq!(copies.len(), 2);
    assert_eq!(copies[0], &source, "the original keeps its identities");
    assert_independent_copy(copies[0], copies[1]);
    let after = e.document().clone();
    e.run(Command::Undo);
    assert_eq!(e.document(), &before);
    e.run(Command::Redo);
    assert_eq!(e.document(), &after);
}

#[test]
fn copying_keeps_attributes_and_pasting_makes_independent_islands() {
    let catalog = catalog();
    let schema = EditingSchema::new(&catalog);
    let source = sample();
    let slice = ClipboardSlice {
        content: vec![source.clone()],
        ..Default::default()
    };
    let encoded = clipboard::encode_slice(&slice, &schema).unwrap();
    let decoded = clipboard::decode_slice(&encoded, &schema).unwrap();
    assert_eq!(decoded.content[0].content[0].attrs, source.content[0].attrs);

    let mut e = engine(&catalog, vec![source.clone(), model::paragraph()]);
    let before = e.document().clone();
    for _ in 0..2 {
        e.handle(EngineInput::Paste(PasteContent {
            internal: Some(decoded.clone()),
            ..Default::default()
        }));
    }
    let all = islands(&e, "widget");
    assert_eq!(all.len(), 3);
    let original = all
        .iter()
        .find(|block| uid(block) == uid(&source))
        .expect("the source stays");
    assert_eq!(*original, &source);
    for copy in all.iter().filter(|block| uid(block) != uid(&source)) {
        assert_independent_copy(&source, copy);
    }
    let after = e.document().clone();
    for (command, expected) in [(Command::Undo, &before), (Command::Redo, &after)] {
        for _ in 0..2 {
            e.run(command.clone());
        }
        assert_eq!(e.document(), expected);
    }

    // An editor without the kind refuses the slice and uses the text instead.
    let plain = EditingSchema::new(&EditorCatalog::block_document());
    assert!(clipboard::decode_slice(&encoded, &plain).is_none());
    assert!(clipboard::encode_slice(&slice, &plain).is_err());
}

#[test]
fn only_catalogs_that_admit_other_documents_refuse_a_slice() {
    let other = || {
        ComponentSpec::island("other", "Other", IslandSpec::default()).insert(entry(
            "one",
            "Other",
            json!({}),
        ))
    };
    let fingerprint = |specs: Vec<ComponentSpec>| {
        let mut catalog = EditorCatalog::block_document();
        for spec in specs {
            catalog.register_block(spec).unwrap();
        }
        catalog.schema_fingerprint()
    };
    let original = fingerprint(vec![widget(), other()]);

    let mut offered = widget();
    offered.label = "Gadget".into();
    offered.plain_text = PlainTextFallback::Fixed("Gadget".into());
    offered.insert = Some(offered.inserts[0].entry.clone());
    offered.inserts.remove(0);
    offered.island = offered.island.map(IslandSpec::select_on_insert);
    assert_eq!(fingerprint(vec![other(), offered]), original);

    let attribute = widget().attribute("new", AttributeSpec::optional(AttributeType::String));
    let mut identity = widget();
    identity.island = identity
        .island
        .map(|island| island.identity(IslandIdentity::Owned("summary".into())));
    for changed in [attribute, identity] {
        assert_ne!(fingerprint(vec![changed, other()]), original);
    }
    assert_ne!(fingerprint(vec![widget()]), original);
}

#[test]
fn clipboard_policy_and_text_decide_what_leaves_the_document() {
    for (policy, text, internal, external) in [
        (
            ClipboardPolicy::Structured,
            PlainTextFallback::Attribute("summary".into()),
            "widget",
            "Two parts",
        ),
        (
            ClipboardPolicy::TextOnly,
            PlainTextFallback::Attribute("missing".into()),
            "paragraph",
            "Widget",
        ),
        (
            ClipboardPolicy::Structured,
            PlainTextFallback::None,
            "widget",
            "",
        ),
    ] {
        let mut catalog = EditorCatalog::block_document();
        let mut spec = widget();
        spec.clipboard = policy;
        spec.plain_text = text;
        catalog.register_block(spec).unwrap();
        let schema = EditingSchema::new(&catalog);
        let slice = ClipboardSlice {
            content: vec![sample()],
            ..Default::default()
        };
        let encoded = clipboard::encode_slice(&slice, &schema).unwrap();
        let decoded = clipboard::decode_slice(&encoded, &schema).unwrap();
        assert_eq!(decoded.content[0].content[0].kind.0, internal);
        let blocks = clipboard::external_blocks(&slice, &schema.catalog);
        assert_eq!(clipboard::blocks_to_plain_text(&blocks), external);
        assert_eq!(
            clipboard::blocks_to_html(&blocks),
            format!("<p>{external}</p>")
        );
    }
}

#[test]
fn built_in_islands_can_be_copied_as_text() {
    for (attrs, text) in [
        (
            json!({"url": "https://example.com/"}),
            "https://example.com/",
        ),
        (json!({"url": ""}), "Web bookmark"),
    ] {
        let slice = ClipboardSlice {
            content: vec![island("bookmark", attrs)],
            ..Default::default()
        };
        let mut catalog = EditorCatalog::block_document();
        for (policy, kind) in [
            (ClipboardPolicy::Structured, "bookmark"),
            (ClipboardPolicy::TextOnly, "paragraph"),
        ] {
            catalog
                .update_block("bookmark", |spec| spec.clipboard = policy)
                .unwrap();
            let schema = EditingSchema::new(&catalog);
            let encoded = clipboard::encode_slice(&slice, &schema).unwrap();
            let decoded = clipboard::decode_slice(&encoded, &schema).unwrap();
            assert_eq!(decoded.content[0].content[0].kind.0, kind);
            if policy == ClipboardPolicy::TextOnly {
                assert_eq!(decoded.content[0].text_content(), text);
                let blocks = clipboard::external_blocks(&slice, &schema.catalog);
                assert_eq!(clipboard::blocks_to_plain_text(&blocks), text);
            }
        }
    }
}

/// A standard document may name its nodes freely. Two with one name could not
/// be saved.
#[test]
fn copies_of_unsupported_markdown_nodes_get_names_of_their_own() {
    let catalog = EditorCatalog::markdown_notes();
    let schema = EditingSchema::new(&catalog);
    let source = island(
        "unsupported",
        json!({"raw": {
            "kind": "unknown_component", "id": "widget-1",
            "attrs": {
                "fallback": "widget-1",
                "original_kind": "widget",
                "payload": {"kind": "widget", "id": "widget-1", "content": [{"kind": "part", "id": SECOND}]},
            },
            "content": [{"kind": "text", "id": FIRST, "text": "part"}],
        }}),
    );
    let mut e = EditorEngine::new(
        model::document(vec![source.clone(), model::paragraph()]),
        &catalog,
        Profile::MarkdownNotes,
        EngineOptions::default(),
    )
    .unwrap();
    e.run(Command::SetSelection(EditorSelection::Node(uid(&source))));
    e.run(Command::Duplicate);
    let slice = ClipboardSlice {
        content: vec![source.clone()],
        ..Default::default()
    };
    let encoded = clipboard::encode_slice(&slice, &schema).unwrap();
    e.handle(EngineInput::Paste(PasteContent {
        internal: clipboard::decode_slice(&encoded, &schema),
        ..Default::default()
    }));
    let all = islands(&e, "unsupported");
    assert_eq!(all.len(), 3);
    for path in [
        "/raw/id",
        "/raw/content/0/id",
        "/raw/attrs/payload/id",
        "/raw/attrs/payload/content/0/id",
    ] {
        let names = all
            .iter()
            .map(|block| {
                let attrs = Value::Object(block.content[0].attrs.clone());
                attrs.pointer(path).unwrap().as_str().unwrap().to_string()
            })
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(names.len(), 3, "{path}");
    }
    assert!(all.contains(&&source), "the original keeps its names");
    assert!(
        all.iter().all(|block| {
            block.content[0].attrs["raw"]["attrs"]["fallback"] == json!("widget-1")
        })
    );
}

#[test]
fn declared_unsupported_content_follows_its_block() {
    let mut catalog = EditorCatalog::block_document();
    catalog
        .update_block("unsupported", |spec| {
            spec.island = Some(IslandSpec::default().identity(IslandIdentity::Block(
                "raw/object/semantic:uid/string".into(),
            )));
        })
        .unwrap();
    let mut source = island("unsupported", json!({}));
    let id = uid(&source);
    source.content[0].attrs.insert(
        "raw".into(),
        json!({"object": {"semantic:uid": {"string": id}, "id": {"string": ENTITY}, "uid": ENTITY}}),
    );
    let mut e = engine(&catalog, vec![source.clone()]);
    e.run(Command::SetSelection(EditorSelection::Node(id)));
    e.run(Command::Duplicate);
    let copies = islands(&e, "unsupported");
    assert_eq!(copies[0], &source);
    let mut expected = source.content[0].attrs.clone();
    expected["raw"]["object"]["semantic:uid"]["string"] = json!(uid(copies[1]));
    assert_eq!(copies[1].content[0].attrs, expected);
}

#[test]
fn nodes_embedded_in_a_graph_get_fresh_identities() {
    let nested = json!([{
        "kind": "block", "id": FIRST,
        "content": [{"kind": "file", "attrs": {"media": {"type": "asset", "id": ENTITY}}}],
    }]);
    let source = island(
        "graph",
        json!({
            "nodes": [{"uid": SECOND, "content": nested}],
            "edges": [{"uid": "019a5555-5555-7555-8555-000000000003", "from": SECOND, "to": SECOND}],
            "child_order": [SECOND],
        }),
    );
    let mut e = engine(&catalog(), vec![source.clone()]);
    e.run(Command::SetSelection(EditorSelection::Node(uid(&source))));
    e.run(Command::Duplicate);
    let copies = islands(&e, "graph");
    let (before, after) = (&copies[0].content[0].attrs, &copies[1].content[0].attrs);
    assert_eq!(copies[0], &source);
    for path in ["/nodes/0/uid", "/nodes/0/content/0/id", "/edges/0/uid"] {
        let value = |attrs: &serde_json::Map<String, Value>| {
            Value::Object(attrs.clone()).pointer(path).unwrap().clone()
        };
        assert_ne!(value(before), value(after), "{path}");
    }
    assert_eq!(after["edges"][0]["from"], after["nodes"][0]["uid"]);
    assert_eq!(after["child_order"][0], after["nodes"][0]["uid"]);
    assert_eq!(
        after["nodes"][0]["content"][0]["content"][0]["attrs"]["media"]["id"],
        json!(ENTITY),
        "a stored file is not owned by the block"
    );
}

#[test]
fn islands_within_a_graph_node_are_copied_with_it() {
    let mut nodes = EditorCatalog::graph_node();
    nodes.register_block(widget()).unwrap();
    engine(&nodes, vec![sample()]);

    let nested = serde_json::to_value(sample()).unwrap();
    let source = island(
        "graph",
        json!({"nodes": [{"uid": ENTITY, "content": [nested]}]}),
    );
    let mut e = engine(&catalog(), vec![source.clone()]);
    e.run(Command::SetSelection(EditorSelection::Node(uid(&source))));
    e.run(Command::Duplicate);
    let copies = islands(&e, "graph");
    assert_eq!(copies[0], &source);
    let widget = |graph: &ComponentNode| -> Value {
        Value::Object(graph.content[0].attrs.clone())
            .pointer("/nodes/0/content/0")
            .unwrap()
            .clone()
    };
    let (before, after) = (widget(copies[0]), widget(copies[1]));
    let parts = |block: &Value| block["content"][0]["attrs"]["parts"].clone();
    assert_ne!(before["id"], after["id"]);
    assert_eq!(after["content"][0]["attrs"]["self"], after["id"]);
    for part in 0..2 {
        assert_ne!(parts(&before)[part]["uid"], parts(&after)[part]["uid"]);
    }
    assert_eq!(parts(&after)[1]["parent"], parts(&after)[0]["uid"]);
}

#[test]
fn attribute_changes_of_an_island_can_be_undone() {
    let source = sample();
    let mut e = engine(&catalog(), vec![source.clone()]);
    let before = e.document().clone();
    let mut attrs = source.content[0].attrs.clone();
    attrs["parts"][0]["children"] = json!([]);
    attrs.insert("summary".into(), json!("Changed"));
    e.run(Command::UpdateNodeAttrs {
        uid: uid(&source),
        attrs: attrs.clone(),
        add_to_history: true,
    });
    assert_eq!(islands(&e, "widget")[0].content[0].attrs, attrs);
    let after = e.document().clone();
    e.run(Command::Undo);
    assert_eq!(e.document(), &before);
    e.run(Command::Redo);
    assert_eq!(e.document(), &after);
}

/// Chooses the first slash menu entry for `query` in an empty document.
fn insert(catalog: &EditorCatalog, query: &str, expected: &str) -> EditorEngine {
    let mut e = engine(catalog, vec![model::paragraph()]);
    e.handle(EngineInput::InsertText {
        text: format!("/{query}"),
    });
    assert_eq!(e.suggestion().items[0].id, expected);
    let before = e.document().clone();
    e.run(Command::AcceptSuggestion);
    let after = e.document().clone();
    e.run(Command::Undo);
    assert_eq!(e.document(), &before);
    e.run(Command::Redo);
    assert_eq!(e.document(), &after);
    e
}

#[test]
fn an_inserted_island_with_its_own_surface_stays_selected() {
    let mut catalog = EditorCatalog::block_document();
    let mut spec = widget();
    spec.island = spec.island.map(IslandSpec::select_on_insert);
    catalog.register_block(spec).unwrap();
    let e = insert(&catalog, "picture", "widget/gallery");
    let block = uid(islands(&e, "widget")[0]);
    assert_eq!(e.selection(), &EditorSelection::Node(block));
}

#[test]
fn entries_of_built_in_blocks_bring_attributes_and_children() {
    let child = |text: &str| {
        let mut block = model::paragraph();
        block.id = None;
        block.content[0].content = vec![ComponentNode::text(text)];
        block
    };
    let mut catalog = EditorCatalog::block_document();
    for (kind, insert) in [
        (
            "toggle",
            entry("faq", "Zquestion", json!({})).children(vec![child("Answer"), child("Another")]),
        ),
        (
            "bookmark",
            entry("home", "Zhomepage", json!({"url": "https://example.com/"})),
        ),
        (
            "entity_embed",
            entry("me", "Zprofile", json!({"entity": ENTITY})),
        ),
    ] {
        catalog
            .update_block(kind, |spec| spec.inserts.push(insert))
            .unwrap();
    }
    let e = insert(&catalog, "zquestion", "toggle/faq");
    let toggle = islands(&e, "toggle")[0];
    let texts = toggle.content[1]
        .content
        .iter()
        .map(ComponentNode::text_content)
        .collect::<Vec<_>>();
    assert_eq!(texts, ["Answer", "Another"]);
    assert_eq!(
        e.selection(),
        &EditorSelection::caret(dxeditor::engine::InlineContainerRef::Block(uid(toggle)), 0)
    );
    let e = insert(&catalog, "zhomepage", "bookmark/home");
    assert_eq!(
        islands(&e, "bookmark")[0].content[0].attrs["url"],
        json!("https://example.com/")
    );
    let e = insert(&catalog, "zprofile", "entity_embed/me");
    assert_eq!(
        islands(&e, "entity_embed")[0].content[0].attrs["entity"],
        json!(ENTITY)
    );
}

#[test]
fn insert_entries_create_islands_with_their_attributes() {
    let catalog = catalog();
    let mut e = engine(&catalog, vec![model::paragraph()]);
    let first = uid(&model::children(e.document(), None).unwrap()[0]);
    e.run(Command::SetSelection(EditorSelection::caret(
        dxeditor::engine::InlineContainerRef::Block(first),
        0,
    )));
    for _ in 0..2 {
        e.handle(EngineInput::InsertText {
            text: "/picture".into(),
        });
        assert_eq!(e.suggestion().items[0].id, "widget/gallery");
        e.run(Command::AcceptSuggestion);
        assert!(
            matches!(e.selection(), EditorSelection::Text(_)),
            "writing continues below"
        );
    }
    let inserted = islands(&e, "widget");
    assert_eq!(inserted.len(), 2);
    let part = |block: &ComponentNode| block.content[0].attrs["parts"][0]["uid"].clone();
    assert_ne!(part(inserted[0]), part(inserted[1]));
    assert!(inserted.iter().all(|block| part(block) != json!(FIRST)));
    assert_eq!(inserted[0].content[0].attrs["layout"], json!("slider"));
    assert!(
        e.slash_items("chart")
            .iter()
            .any(|item| item.id == "widget/chart")
    );
}

#[test]
fn only_known_kinds_open_and_only_free_names_register() {
    assert!(
        EditorEngine::new(
            model::document(vec![sample()]),
            &EditorCatalog::block_document(),
            Profile::BlockDocument,
            EngineOptions::default(),
        )
        .is_err()
    );
    let mut bad_attribute = sample();
    bad_attribute.content[0]
        .attrs
        .insert("parts".into(), json!("text"));
    assert!(
        EditorEngine::new(
            model::document(vec![bad_attribute]),
            &catalog(),
            Profile::BlockDocument,
            EngineOptions::default(),
        )
        .is_err()
    );
    for kind in ["graph", "paragraph", "page", "widget", ""] {
        let spec = ComponentSpec::island(kind, "Taken", IslandSpec::default());
        assert!(catalog().register_block(spec).is_err(), "{kind}");
    }
    for mut catalog in [EditorCatalog::markdown_notes(), EditorCatalog::composer()] {
        assert!(catalog.register_block(widget()).is_err());
    }
}

#[test]
fn entries_that_would_insert_an_invalid_block_are_refused() {
    let plain = entry("plain", "Plain", json!({}));
    let required =
        |spec: ComponentSpec| spec.attribute("url", AttributeSpec::required(AttributeType::String));
    let mut offered = required(widget());
    offered.inserts.clear();
    offered.insert = Some(plain.entry.clone());
    for (case, spec) in [
        (
            "undeclared",
            widget().insert(entry("x", "X", json!({"other": 1}))),
        ),
        (
            "wrong type",
            widget().insert(entry("x", "X", json!({"parts": "a"}))),
        ),
        ("required", required(widget())),
        ("required by the plain entry", offered),
        (
            "children of an island",
            widget().insert(plain.clone().children(vec![model::paragraph()])),
        ),
        ("same name", widget().insert(entry("chart", "X", json!({})))),
    ] {
        let mut catalog = EditorCatalog::block_document();
        assert!(catalog.register_block(spec).is_err(), "{case}");
        // A refused kind leaves no trace.
        assert!(catalog.component_specs().spec_by_id("widget").is_none());
        catalog.register_block(widget()).unwrap();
    }

    let mut catalog = EditorCatalog::block_document();
    let add = |insert: BlockInsert| move |spec: &mut ComponentSpec| spec.inserts.push(insert);
    assert!(
        catalog
            .update_block("bookmark", add(plain.clone()))
            .is_err()
    );
    let unknown = ComponentNode::new("missing");
    assert!(
        catalog
            .update_block("toggle", add(plain.clone().children(vec![unknown])))
            .is_err()
    );
    assert!(catalog.update_block("text", add(plain.clone())).is_err());
    assert!(
        catalog
            .update_block("paragraph", |spec| spec.attributes.clear())
            .is_err(),
        "the editor relies on its own blocks"
    );
    catalog.update_block("paragraph", add(plain)).unwrap();

    // The plain entry of a kind of the application has to stay usable as well.
    catalog.register_block(widget()).unwrap();
    let with_entry = |required: bool| {
        move |spec: &mut ComponentSpec| {
            spec.insert = Some(entry("", "Widget", json!({})).entry);
            if required {
                spec.attributes.insert(
                    "source".into(),
                    AttributeSpec::required(AttributeType::String),
                );
            }
        }
    };
    assert!(catalog.update_block("widget", with_entry(true)).is_err());
    catalog.update_block("widget", with_entry(false)).unwrap();
}

#[test]
fn an_open_editor_follows_the_entries_of_its_kinds() {
    let offered = |e: &EditorEngine| {
        let items = e.slash_items("chart");
        let ids = items.into_iter().map(|item| item.id);
        ids.filter(|id| id.starts_with("widget/"))
            .collect::<Vec<_>>()
    };
    let mut e = engine(&catalog(), vec![model::paragraph()]);
    assert_eq!(offered(&e), ["widget/chart"]);

    let mut more = catalog();
    let line = entry("line", "Line chart", json!({"summary": "line"}));
    more.update_block("widget", |spec| spec.inserts.push(line))
        .unwrap();
    e.set_inserts(&more);
    assert_eq!(offered(&e), ["widget/chart", "widget/line"]);
    e.handle(EngineInput::InsertText {
        text: "/line".into(),
    });
    e.run(Command::AcceptSuggestion);
    let added = &islands(&e, "widget")[0].content[0];
    assert_eq!(added.attrs["summary"], "line");

    // An open menu loses what is no longer offered.
    e.handle(EngineInput::InsertText {
        text: "/line".into(),
    });
    assert!(
        e.suggestion()
            .items
            .iter()
            .any(|item| item.id == "widget/line")
    );
    e.set_inserts(&catalog());
    assert!(
        !e.suggestion()
            .items
            .iter()
            .any(|item| item.id == "widget/line")
    );
    e.set_inserts(&more);

    // Without the kind, the block above would not be valid any more.
    e.set_inserts(&EditorCatalog::block_document());
    assert_eq!(offered(&e), ["widget/chart", "widget/line"]);
}
