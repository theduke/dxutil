use dxeditor::engine::{
    Command, EditorEngine, EditorSelection, EngineInput, EngineOptions, EngineOutput,
    InlineContainerRef, Profile, TextPoint, TextRange, model,
};
use dxeditor::{
    EditorCatalog, SuggestionAnswer, SuggestionItem, SuggestionUpdate, profiles::composer::*,
};
use futures::{
    FutureExt, StreamExt,
    channel::{mpsc, oneshot},
    executor::LocalPool,
    future,
    task::LocalSpawnExt,
};
use serde_json::json;
use std::{cell::RefCell, rc::Rc};

fn fixture() -> ComposerValue {
    ComposerValue {
        segments: vec![
            ComposerSegment::Text("Hello 🌍 ".into()),
            ComposerSegment::Chip(ComposerChip {
                kind: "entity".into(),
                label: "A person".into(),
                payload: json!({"id":"entity-one","extra":[1,2]}),
            }),
            ComposerSegment::Text("\nsecond\n".into()),
        ],
    }
}
fn engine(value: &ComposerValue) -> EditorEngine {
    EditorEngine::new(
        composer_to_blocks(value),
        &EditorCatalog::composer(),
        Profile::Composer,
        EngineOptions::default(),
    )
    .unwrap()
}
#[test]
fn composer_round_trips_chips_newlines_and_unicode() {
    let value = fixture();
    let doc = composer_to_blocks(&value);
    assert_eq!(blocks_to_composer(&doc), value);
    assert_eq!(composer_plain_text(&value), "Hello 🌍 A person\nsecond\n");
    assert_eq!(model::children(&doc, None).unwrap().len(), 3);
    assert_eq!(
        blocks_to_composer(&composer_to_blocks(&ComposerValue::default())),
        ComposerValue::default()
    );
}
#[test]
fn composer_text_segments_canonicalize_without_extra_newlines() {
    let value = ComposerValue {
        segments: vec![
            ComposerSegment::Text("a".into()),
            ComposerSegment::Text("b\r\nc".into()),
            ComposerSegment::Text("".into()),
        ],
    };
    assert_eq!(
        blocks_to_composer(&composer_to_blocks(&value)),
        ComposerValue {
            segments: vec![ComposerSegment::Text("ab\nc".into())]
        }
    );
}
#[test]
fn controlled_update_keeps_ids_maps_selection_and_emits_no_change() {
    let value = fixture();
    let mut engine = engine(&value);
    let uid = model::children(engine.document(), None).unwrap()[0]
        .id
        .as_ref()
        .unwrap()
        .0
        .clone();
    engine.run(Command::SetSelection(EditorSelection::Text(TextRange {
        anchor: TextPoint::new(InlineContainerRef::Block(uid.clone()), 2),
        head: TextPoint::new(InlineContainerRef::Block(uid.clone()), 7),
    })));
    let mut changed = value.clone();
    changed.segments[0] = ComposerSegment::Text("Hey Hello 🌍 ".into());
    let output = apply_composer_value(&mut engine, &changed);
    assert!(
        !output
            .iter()
            .any(|output| matches!(output, EngineOutput::Changed { .. }))
    );
    assert_eq!(blocks_to_composer(engine.document()), changed);
    assert_eq!(
        model::children(engine.document(), None).unwrap()[0]
            .id
            .as_ref()
            .unwrap()
            .0,
        uid
    );
    let range = engine.selection().text_range().unwrap();
    assert_eq!(range.anchor.offset, 6);
    assert_eq!(range.head.offset, 11);
    assert!(apply_composer_value(&mut engine, &changed).is_empty());
}
#[test]
fn controlled_update_does_not_split_or_count_chip_label_as_characters() {
    let value = fixture();
    let mut engine = engine(&value);
    let uid = model::children(engine.document(), None).unwrap()[0]
        .id
        .as_ref()
        .unwrap()
        .0
        .clone();
    engine.run(Command::SetSelection(EditorSelection::caret(
        InlineContainerRef::Block(uid),
        9,
    )));
    let mut changed = value.clone();
    changed
        .segments
        .insert(0, ComposerSegment::Text("prefix ".into()));
    apply_composer_value(&mut engine, &changed);
    assert_eq!(engine.selection().text_range().unwrap().head.offset, 16);
    assert_eq!(
        blocks_to_composer(engine.document()),
        ComposerValue {
            segments: vec![
                ComposerSegment::Text("prefix Hello 🌍 ".into()),
                value.segments[1].clone(),
                value.segments[2].clone()
            ]
        }
    );
}

#[test]
fn select_all_includes_every_paragraph_and_chips_on_every_press() {
    let mut e = engine(&fixture());
    let order = model::block_order(e.document());
    let first = order.first().unwrap().clone();
    let last = order.last().unwrap().clone();
    let expected = EditorSelection::Text(TextRange {
        anchor: TextPoint::new(InlineContainerRef::Block(first), 0),
        head: TextPoint::new(InlineContainerRef::Block(last), 0),
    });
    for _ in 0..3 {
        e.run(Command::SelectAll);
        assert_eq!(e.selection(), &expected);
    }
    e.run(Command::InsertText("replacement".into()));
    assert_eq!(
        composer_plain_text(&blocks_to_composer(e.document())),
        "replacement"
    );
}

fn lines(text: &str) -> ComposerValue {
    ComposerValue {
        segments: vec![ComposerSegment::Text(text.into())],
    }
}
#[test]
fn composed_text_stays_in_its_line_when_the_host_adds_others() {
    for (name, next, expected) in [
        ("above", "zero\none\ntwo", "zero\none日本\ntwo"),
        ("below", "one\ntwo\nthree", "one日本\ntwo\nthree"),
        ("in place of the next", "one\n2", "one日本\n2"),
    ] {
        let mut engine = engine(&lines("one\ntwo"));
        let line = model::children(engine.document(), None).unwrap()[0]
            .id
            .as_ref()
            .unwrap()
            .0
            .clone();
        engine.handle(EngineInput::CompositionStart);
        apply_composer_value(&mut engine, &lines(next));
        engine.handle(EngineInput::CompositionEnd {
            container: InlineContainerRef::Block(line),
            dom_text: "one日本".into(),
            dom_caret: Some(5),
        });
        let value = blocks_to_composer(engine.document());
        assert_eq!(composer_plain_text(&value), expected, "{name}");
    }
}

fn suggestion(id: &str) -> SuggestionItem {
    SuggestionItem {
        id: id.into(),
        label: id.into(),
        description: None,
        icon: None,
        data: json!({}),
        priority: 0,
    }
}

fn ids(e: &EditorEngine) -> Vec<&str> {
    e.suggestion().items.iter().map(|i| i.id.as_str()).collect()
}

#[test]
fn an_answer_at_hand_needs_no_timer() {
    let shown = Rc::new(RefCell::new(Vec::new()));
    let log = shown.clone();
    let search = SuggestionAnswer::Now(vec![suggestion("a")])
        .deliver(future::pending(), move |update| {
            log.borrow_mut().push(update)
        });
    assert!(search.is_none());
    assert_eq!(
        *shown.borrow(),
        vec![SuggestionUpdate::All(vec![suggestion("a")])]
    );
}

/// The debounce is the test's to end, so no time passes.
#[test]
fn each_list_is_shown_as_it_comes_and_an_older_query_takes_none() {
    let mut pool = LocalPool::new();
    let engine = Rc::new(RefCell::new(engine(&ComposerValue::default())));
    engine.borrow_mut().set_suggestion_triggers(vec!['@']);
    let type_text = |text: &str| {
        engine
            .borrow_mut()
            .handle(EngineInput::InsertText { text: text.into() });
        engine.borrow().suggestion().generation
    };
    let ask = |generation: u64| {
        let (debounce, waited) = oneshot::channel::<()>();
        let (lists, rest) = mpsc::unbounded();
        let shown = engine.clone();
        let search = SuggestionAnswer::Later {
            at_hand: Vec::new(),
            rest: rest.boxed_local(),
        }
        .deliver(waited.map(|_| ()), move |update| {
            shown.borrow_mut().update_suggestions(generation, update);
        })
        .unwrap();
        (debounce, lists, search)
    };

    let generation = type_text("@a");
    let (debounce, lists, search) = ask(generation);
    pool.spawner().spawn_local(search).unwrap();
    debounce.send(()).unwrap();
    lists.unbounded_send(vec![suggestion("ab")]).unwrap();
    pool.run_until_stalled();
    assert_eq!(ids(&engine.borrow()), ["ab"]);
    assert!(engine.borrow().suggestion().searching);

    // Typed on: the row that still matches stays, and the old search has no say.
    type_text("b");
    assert_eq!(ids(&engine.borrow()), ["ab"]);
    lists.unbounded_send(vec![suggestion("ax")]).unwrap();
    pool.run_until_stalled();
    assert_eq!(ids(&engine.borrow()), ["ab"]);

    let generation = engine.borrow().suggestion().generation;
    let (debounce, lists, search) = ask(generation);
    pool.spawner().spawn_local(search).unwrap();
    debounce.send(()).unwrap();
    lists.unbounded_send(vec![suggestion("ab")]).unwrap();
    pool.run_until_stalled();
    // A list that comes later does not move the chosen row to another one.
    lists
        .unbounded_send(vec![suggestion("abc"), suggestion("ab")])
        .unwrap();
    drop(lists);
    pool.run_until_stalled();
    let engine = engine.borrow();
    assert_eq!(engine.suggestion().selected().unwrap().id, "ab");
    assert!(!engine.suggestion().searching);
}
