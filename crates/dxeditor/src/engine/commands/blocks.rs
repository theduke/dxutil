use super::{BlockPlacement, Command};
use crate::engine::{
    EditorEngine, EngineOutput, FocusTarget, containers, model,
    selection::{EditorSelection, InlineContainerRef, TextPoint, TextRange, Uid},
    text::{self, DeleteUnit, Direction},
    transaction::{Op, Transaction, TxKind},
};
use crate::{AttributeMap, ComponentMark, ComponentNode, InsertAt};

pub fn select(e: &mut EditorEngine, s: EditorSelection) -> Vec<EngineOutput> {
    let s = e.respect_borders(s);
    e.selection = s.clone();
    vec![EngineOutput::ApplySelection(s)]
}
pub fn current_uid(e: &EditorEngine) -> Option<Uid> {
    match &e.selection {
        EditorSelection::Text(r) => owner(e, &r.head.container),
        EditorSelection::Blocks { head, .. } | EditorSelection::Node(head) => Some(head.clone()),
        EditorSelection::Cells { table, .. } => Some(table.clone()),
    }
}
pub fn owner(e: &EditorEngine, c: &InlineContainerRef) -> Option<Uid> {
    e.container_owner(c)
}

pub fn selected_uids(e: &EditorEngine) -> Vec<Uid> {
    if let EditorSelection::Blocks { anchor, head } = &e.selection {
        let uids = e.blocks_between(anchor, head);
        if !uids.is_empty() {
            return uids;
        }
    }
    current_uid(e).into_iter().collect()
}
/// The selected blocks, without those that move along with another one.
pub fn selected_blocks(e: &EditorEngine) -> Vec<Uid> {
    top_level_selection(e, &selected_uids(e))
}
pub(super) fn tx(
    e: &mut EditorEngine,
    ops: Vec<Op>,
    selection: EditorSelection,
    kind: TxKind,
) -> Vec<EngineOutput> {
    let t = Transaction::new(ops, e.selection.clone(), selection, kind);
    e.transact(t).unwrap_or_else(|error| {
        vec![EngineOutput::Request(crate::EngineEvent::Error {
            code: "command".into(),
            message: error.to_string(),
            recoverable: true,
        })]
    })
}
pub fn set_content(
    e: &mut EditorEngine,
    uid: &str,
    after: ComponentNode,
    selection: EditorSelection,
    kind: TxKind,
) -> Vec<EngineOutput> {
    let Some(before) = e.content(uid).cloned() else {
        return vec![];
    };
    if before == after {
        return vec![];
    }
    tx(
        e,
        vec![Op::SetContent {
            uid: uid.into(),
            before,
            after,
        }],
        selection,
        kind,
    )
}
fn set_inline(
    e: &mut EditorEngine,
    c: &InlineContainerRef,
    nodes: Vec<ComponentNode>,
    selection: EditorSelection,
    kind: TxKind,
) -> Vec<EngineOutput> {
    let Some(uid) = owner(e, c) else {
        return vec![];
    };
    let Some(mut after) = e.content(&uid).cloned() else {
        return vec![];
    };
    match c {
        InlineContainerRef::Block(_) | InlineContainerRef::Caption(_) => after.content = nodes,
        InlineContainerRef::Cell { row, col } => {
            let Some(r) = model::find_mut(&mut after, row) else {
                return vec![];
            };
            let Some(cell) = r.content.get_mut(*col) else {
                return vec![];
            };
            cell.content = nodes;
        }
    }
    set_content(e, &uid, after, selection, kind)
}
fn selected_text(e: &EditorEngine) -> Option<(InlineContainerRef, usize, usize)> {
    let r = e.selection.text_range()?;
    if r.anchor.container != r.head.container {
        return None;
    }
    Some((
        r.head.container.clone(),
        r.anchor.offset.min(r.head.offset),
        r.anchor.offset.max(r.head.offset),
    ))
}
fn is_children_kind(kind: &str) -> bool {
    matches!(
        kind,
        "paragraph"
            | "heading"
            | "bulleted_list_item"
            | "numbered_list_item"
            | "todo"
            | "toggle"
            | "quote"
            | "callout"
    )
}

pub fn run(e: &mut EditorEngine, cmd: Command) -> Vec<EngineOutput> {
    match cmd {
        Command::InsertText(value) => {
            let mut n = ComponentNode::text(value);
            n.marks = e.stored_marks.clone();
            if !e.stored_marks_explicit {
                if let Some((c, start, _)) = selected_text(e) {
                    let nodes = e.inline(&c).map(Vec::as_slice).unwrap_or_default();
                    n.marks = text::marks_at(nodes, start);
                    // Text typed at the end of a link does not join the link.
                    let next = text::marks_at(nodes, start + 1);
                    let at_end = start >= text::len(nodes);
                    n.marks.retain(|mark| {
                        !matches!(mark.kind.0.as_str(), "link" | "entity_link")
                            || (!at_end && next.contains(mark))
                    });
                }
            }
            insert_inline(e, vec![n], TxKind::Typing)
        }
        Command::InsertInline(nodes) => insert_inline(e, nodes, TxKind::Typing),
        Command::ReplaceRange { range, text } => {
            e.selection = e.respect_borders(EditorSelection::Text(range));
            run(e, Command::InsertText(text))
        }
        Command::HardBreak => {
            insert_inline(e, vec![ComponentNode::new("hard_break")], TxKind::Typing)
        }
        Command::Delete { direction, unit } => delete(e, direction, unit),
        Command::SplitBlock => split_block(e),
        Command::ToggleMark(mark) => mark_command(e, mark, None),
        Command::SetMark(mark) => mark_command(e, mark, Some(false)),
        Command::UnsetMark(kind) => mark_command(e, ComponentMark::new(kind), Some(true)),
        Command::TurnInto { kind, attrs } => turn_into(e, &kind, attrs),
        Command::SetColor { key, color } => {
            if !matches!(key.as_str(), "text_color" | "background_color") {
                return vec![];
            }
            let Some(uid) = current_uid(e) else {
                return vec![];
            };
            let Some(mut after) = e.content(&uid).cloned() else {
                return vec![];
            };
            if let Some(color) = color {
                if !crate::profiles::block_document::COLOR_TOKENS.contains(&color.as_str()) {
                    return vec![];
                }
                after.attrs.insert(key, color.into());
            } else {
                after.attrs.remove(&key);
            }
            set_content(e, &uid, after, e.selection.clone(), TxKind::Structural)
        }
        Command::ToggleChecked => {
            let Some(uid) = current_uid(e) else {
                return vec![];
            };
            let Some(mut after) = e.content(&uid).cloned() else {
                return vec![];
            };
            if after.kind.0 != "todo" {
                return vec![];
            }
            let checked = after
                .attrs
                .get("checked")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            after.attrs.insert("checked".into(), (!checked).into());
            set_content(e, &uid, after, e.selection.clone(), TxKind::Structural)
        }
        Command::Indent => reparent(e, true),
        Command::Outdent => reparent(e, false),
        Command::MoveUp => move_relative(e, false),
        Command::MoveDown => move_relative(e, true),
        Command::Duplicate => duplicate(e),
        Command::DeleteBlocks => delete_blocks(e),
        Command::InsertBlocks { at, nodes } => insert_blocks(e, at, nodes),
        Command::MoveBlocks {
            uids,
            target,
            placement,
        } => move_blocks(e, uids, target, placement),
        Command::ExitCode => exit(e, "code_block"),
        Command::ExitQuote => exit(e, "quote"),
        Command::ExitTrailingQuote => {
            let Some(uid) = current_uid(e) else {
                return vec![];
            };
            if model::block_order(&e.doc).last() != Some(&uid)
                || model::children(&e.doc, Some(&uid)).is_some_and(|n| !n.is_empty())
            {
                return vec![];
            }
            let Some((c, _, end)) = selected_text(e) else {
                return vec![];
            };
            if end != e.inline(&c).map_or(0, |n| text::len(n)) {
                return vec![];
            }
            exit(e, "quote")
        }
        Command::SelectBlocks => {
            let Some(mut uid) = current_uid(e) else {
                return vec![];
            };
            // From a selected block in a part, the selection grows to the container.
            if matches!(
                e.selection,
                EditorSelection::Blocks { .. } | EditorSelection::Node(_)
            ) && let Some(container) = e.part_around(&uid).and_then(|part| e.parent(&part))
            {
                uid = container;
            }
            select(
                e,
                EditorSelection::Blocks {
                    anchor: uid.clone(),
                    head: uid,
                },
            )
        }
        Command::SelectAll => select_all(e),
        Command::MoveSelection { direction, extend } => move_selection(e, direction, extend),
        Command::SetSelection(s) => select(e, s),
        Command::EditSelected => edit_selected(e),
        Command::Focus => vec![EngineOutput::Focus {
            target: FocusTarget::Editor,
        }],
        Command::FocusAfterBlock(uid) => focus_after(e, uid, false),
        Command::FocusBeforeBlock(uid) => focus_before(e, uid),
        _ => vec![],
    }
}

pub fn insert_inline(
    e: &mut EditorEngine,
    nodes: Vec<ComponentNode>,
    kind: TxKind,
) -> Vec<EngineOutput> {
    let nodes = text::compact(nodes);
    if let Some((c, start, end)) = selected_text(e) {
        let Some(inline) = e.inline(&c) else {
            return vec![];
        };
        let at = start + text::len(&nodes);
        let after = text::replace(inline, start, end, nodes);
        return set_inline(e, &c, after, EditorSelection::caret(c.clone(), at), kind);
    }
    // Cross-container text ranges collapse at the join before insertion.
    if matches!(&e.selection, EditorSelection::Text(_)) {
        return e.batch_commands(
            vec![
                Command::Delete {
                    direction: Direction::Backward,
                    unit: DeleteUnit::Selection,
                },
                Command::InsertInline(nodes),
            ],
            kind,
        );
    }
    // Overwrite the rectangle and continue in its upper-left cell.
    if let EditorSelection::Cells {
        table,
        anchor,
        head,
    } = &e.selection
    {
        let (top, left) = (anchor.0.min(head.0), anchor.1.min(head.1));
        let Some(row) = e
            .content(table)
            .and_then(|content| content.content.get(top))
            .and_then(|row| row.id.as_ref())
            .map(|id| id.0.clone())
        else {
            return vec![];
        };
        let container = InlineContainerRef::Cell { row, col: left };
        return e.batch_commands(
            vec![
                Command::Table(super::TableCommand::Clear),
                Command::SetSelection(EditorSelection::caret(container, 0)),
                Command::InsertInline(nodes),
            ],
            kind,
        );
    }
    let uids = selected_uids(e);
    let Some(first) = uids.first() else {
        return vec![];
    };
    let Some((parent, index)) = e.location(first) else {
        return vec![];
    };
    let roots = top_level_selection(e, &uids);
    let mut ops = Vec::new();
    for uid in roots.iter().rev() {
        if let Some((p, i)) = e.location(uid) {
            ops.push(Op::RemoveBlocks {
                parent: p,
                index: i,
                blocks: vec![e.block(uid).unwrap().clone()],
            });
        }
    }
    let mut node = model::paragraph();
    node.content[0].content = nodes;
    let uid = node.id.as_ref().unwrap().0.clone();
    let at = text::len(&node.content[0].content);
    ops.push(Op::InsertBlocks {
        parent,
        index,
        blocks: vec![node],
    });
    tx(
        e,
        ops,
        EditorSelection::caret(InlineContainerRef::Block(uid), at),
        kind,
    )
}
fn delete(e: &mut EditorEngine, direction: Direction, unit: DeleteUnit) -> Vec<EngineOutput> {
    // Deleting selected cells clears their contents; the table stays.
    if matches!(e.selection, EditorSelection::Cells { .. }) {
        return run(e, Command::Table(super::TableCommand::Clear));
    }
    if let DeleteUnit::TargetRange(range) = unit {
        // A word or line before the caret can end in another part.
        let range = match e.respect_borders(EditorSelection::Text(range)) {
            EditorSelection::Text(range) => range,
            _ => return vec![],
        };
        e.selection = EditorSelection::Text(range);
        return delete(e, direction, DeleteUnit::Selection);
    }
    if let Some((c, start, end)) = selected_text(e) {
        if start != end {
            return set_inline(
                e,
                &c,
                text::replace(e.inline(&c).unwrap(), start, end, vec![]),
                EditorSelection::caret(c.clone(), start),
                TxKind::Deleting,
            );
        }
        if matches!(unit, DeleteUnit::Selection) {
            return vec![];
        }
        let inline = e.inline(&c).unwrap();
        let boundary = text::deletion_boundary(inline, start, direction, &unit);
        if start != boundary {
            return set_inline(
                e,
                &c,
                text::replace(inline, start.min(boundary), start.max(boundary), vec![]),
                EditorSelection::caret(c.clone(), start.min(boundary)),
                TxKind::Deleting,
            );
        }
        if matches!(c, InlineContainerRef::Block(_)) {
            return merge(e, direction);
        }
        return vec![];
    }
    if matches!(&e.selection, EditorSelection::Text(_)) {
        return delete_cross_range(e);
    }
    delete_blocks(e)
}
fn delete_cross_range(e: &mut EditorEngine) -> Vec<EngineOutput> {
    let Some(range) = e.selection.text_range().cloned() else {
        return vec![];
    };
    let (Some(a), Some(b)) = (
        owner(e, &range.anchor.container),
        owner(e, &range.head.container),
    ) else {
        return vec![];
    };
    let order = model::block_order(&e.doc);
    let (Some(ai), Some(bi)) = (
        order.iter().position(|x| x == &a),
        order.iter().position(|x| x == &b),
    ) else {
        return vec![];
    };
    let cell = |point: &TextPoint| e.content(&a).and_then(|table| cell_position(table, point));
    let forwards = ai < bi || ai == bi && cell(&range.anchor) <= cell(&range.head);
    let (start, end, kept, last, si, ei) = if forwards {
        (range.anchor, range.head, a, b, ai, bi)
    } else {
        (range.head, range.anchor, b, a, bi, ai)
    };
    let (Some(first), Some(tail)) = (
        e.content(&kept),
        e.inline(&end.container)
            .map(|inline| text::split(inline, end.offset).1),
    ) else {
        return vec![];
    };
    // A table keeps its cells: they lose what is selected of their text, and the text on
    // the other side of the table's edge does not join them.
    let from_cell = cell_position(first, &start).is_some();
    let to_cell = e
        .content(&last)
        .is_some_and(|content| cell_position(content, &end).is_some());
    // Code and other text do not join: what is left of the last block stays what it was.
    let apart = !from_cell
        && !to_cell
        && e.content(&last)
            .is_some_and(|last| is_code(last) != is_code(first));
    let mut edits = Vec::new();
    if from_cell {
        let to = (kept == last).then_some(&end);
        edits.push((kept.clone(), without_cell_text(first, Some(&start), to)));
    } else {
        let mut after = first.clone();
        after.content = text::split(&first.content, start.offset).0;
        if !to_cell && !apart {
            after.content.extend(tail.iter().cloned());
        }
        after.content = text::compact(after.content);
        edits.push((kept.clone(), after));
    }
    let mut removed = order[si + 1..=ei].to_vec();
    if kept != last && (to_cell || (from_cell || apart) && !tail.is_empty()) {
        let Some(before) = e.content(&last) else {
            return vec![];
        };
        let after = if to_cell {
            without_cell_text(before, None, Some(&end))
        } else {
            ComponentNode {
                content: tail,
                ..before.clone()
            }
        };
        edits.push((last.clone(), after));
        let around = e.ancestors(&last).collect::<Vec<_>>();
        removed.retain(|uid| *uid != last && !around.contains(uid));
    }
    let mut ops = Vec::new();
    for (uid, after) in edits {
        if let Some(before) = e.content(&uid).cloned() {
            ops.push(Op::SetContent { uid, before, after });
        }
    }
    for uid in top_level_selection(e, &removed).iter().rev() {
        if let Some((parent, index)) = e.location(uid) {
            ops.push(Op::RemoveBlocks {
                parent,
                index,
                blocks: vec![e.block(uid).unwrap().clone()],
            });
        }
    }
    tx(
        e,
        ops,
        EditorSelection::caret(start.container, start.offset),
        TxKind::Deleting,
    )
}
/// Whether the text of a block is code, with lines of its own.
fn is_code(content: &ComponentNode) -> bool {
    content.kind.0 == "code_block"
}
/// The row and column of a point in a cell of `table`.
fn cell_position(table: &ComponentNode, point: &TextPoint) -> Option<(usize, usize)> {
    let InlineContainerRef::Cell { row, col } = &point.container else {
        return None;
    };
    let at = |node: &ComponentNode| node.id.as_ref().is_some_and(|id| id.0 == *row);
    Some((table.content.iter().position(at)?, *col))
}
/// `table` without the text of its cells between two points, in the order one reads them.
/// Without a point it is the text from the first or up to the last cell.
fn without_cell_text(
    table: &ComponentNode,
    from: Option<&TextPoint>,
    to: Option<&TextPoint>,
) -> ComponentNode {
    let place = |point: Option<&TextPoint>| {
        point.and_then(|point| Some((cell_position(table, point)?, point.offset)))
    };
    let (from, to) = (place(from), place(to));
    let mut left = table.clone();
    for (row, cells) in left.content.iter_mut().enumerate() {
        for (col, cell) in cells.content.iter_mut().enumerate() {
            let at = (row, col);
            if from.is_some_and(|(from, _)| at < from) || to.is_some_and(|(to, _)| at > to) {
                continue;
            }
            // What the first and the last cell keep.
            let part = |edge: Option<((usize, usize), usize)>| {
                edge.filter(|(place, _)| *place == at)
                    .map(|(_, offset)| text::split(&cell.content, offset))
            };
            let before = part(from).map(|(before, _)| before).unwrap_or_default();
            let after = part(to).map(|(_, after)| after).unwrap_or_default();
            cell.content = text::compact(before.into_iter().chain(after).collect());
        }
    }
    left
}
fn mark_command(
    e: &mut EditorEngine,
    mark: ComponentMark,
    remove: Option<bool>,
) -> Vec<EngineOutput> {
    if !e.schema.allows_mark(&mark.kind.0) {
        return vec![];
    }
    if let Some(uid) = current_uid(e) {
        if e.content(&uid).is_some_and(|n| n.kind.0 == "code_block") {
            return vec![];
        }
    }
    let Some((c, mut start, mut end)) = selected_text(e) else {
        return mark_cross_range(e, mark, remove);
    };
    let inline = e.inline(&c).unwrap();
    if start == end && matches!(mark.kind.0.as_str(), "link" | "entity_link") {
        let active = text::marks_at(inline, start);
        if let Some(existing) = active.iter().find(|m| m.kind == mark.kind) {
            let mut position = 0;
            let mut first = None;
            for node in inline {
                let next = position + text::node_len(node);
                if node.marks.contains(existing) {
                    if first.is_none() {
                        first = Some(position);
                    }
                } else if let Some(from) = first.take() {
                    if start >= from && start <= position {
                        start = from;
                        end = position;
                        break;
                    }
                }
                position = next;
            }
            if let Some(from) = first {
                if start >= from && start <= position {
                    start = from;
                    end = position;
                }
            }
        }
    }
    if start == end {
        let mut marks = if e.stored_marks_explicit {
            e.stored_marks.clone()
        } else {
            text::marks_at(inline, start)
        };
        let remove = remove.unwrap_or_else(|| marks.iter().any(|m| m.kind == mark.kind));
        marks.retain(|m| m.kind != mark.kind);
        if !remove {
            marks.push(mark);
        }
        e.stored_marks = marks;
        e.stored_marks_explicit = true;
        return vec![];
    }
    let remove = remove.unwrap_or_else(|| {
        text::slice(inline, start, end)
            .iter()
            .filter(|n| n.kind.0 == "text")
            .all(|n| n.marks.iter().any(|m| m.kind == mark.kind))
    });
    let nodes = text::change_mark(inline, start, end, &mark, remove);
    set_inline(e, &c, nodes, e.selection.clone(), TxKind::Structural)
}
fn mark_cross_range(
    e: &mut EditorEngine,
    mark: ComponentMark,
    remove: Option<bool>,
) -> Vec<EngineOutput> {
    let Some(range) = e.selection.text_range().cloned() else {
        return vec![];
    };
    let (Some(a), Some(b)) = (
        owner(e, &range.anchor.container),
        owner(e, &range.head.container),
    ) else {
        return vec![];
    };
    let order = model::block_order(&e.doc);
    let (Some(ai), Some(bi)) = (
        order.iter().position(|u| u == &a),
        order.iter().position(|u| u == &b),
    ) else {
        return vec![];
    };
    let (start, end, from, to) = if ai <= bi {
        (range.anchor, range.head, ai, bi)
    } else {
        (range.head, range.anchor, bi, ai)
    };
    let mut ranges = Vec::new();
    for (i, uid) in order[from..=to].iter().enumerate() {
        if let Some(content) = e
            .content(uid)
            .filter(|n| model::is_text_kind(&n.kind.0) && n.kind.0 != "code_block")
        {
            let a = if i == 0 { start.offset } else { 0 };
            let b = if from + i == to {
                end.offset
            } else {
                text::len(&content.content)
            };
            ranges.push((uid.clone(), content.clone(), a, b));
        }
    }
    let remove = remove.unwrap_or_else(|| {
        ranges.iter().all(|(_, n, a, b)| {
            text::slice(&n.content, *a, *b)
                .iter()
                .filter(|n| n.kind.0 == "text")
                .all(|n| n.marks.iter().any(|m| m.kind == mark.kind))
        })
    });
    let ops = ranges
        .into_iter()
        .map(|(uid, before, a, b)| {
            let mut after = before.clone();
            after.content = text::change_mark(&before.content, a, b, &mark, remove);
            Op::SetContent { uid, before, after }
        })
        .collect();
    tx(e, ops, e.selection.clone(), TxKind::Structural)
}
fn split_block(e: &mut EditorEngine) -> Vec<EngineOutput> {
    if matches!(
        e.selection,
        EditorSelection::Node(_) | EditorSelection::Blocks { .. }
    ) {
        return edit_selected(e);
    }
    let Some((c, start, end)) = selected_text(e) else {
        return vec![];
    };
    if start != end {
        return e.batch_commands(
            vec![
                Command::Delete {
                    direction: Direction::Backward,
                    unit: DeleteUnit::Selection,
                },
                Command::SplitBlock,
            ],
            TxKind::Structural,
        );
    }
    if matches!(c, InlineContainerRef::Cell { .. }) {
        return run(e, Command::HardBreak);
    }
    // Enter in an image caption continues below the image.
    if let InlineContainerRef::Caption(uid) = c {
        return focus_after(e, uid, false);
    }
    let Some(uid) = current_uid(e) else {
        return vec![];
    };
    let Some(before) = e.content(&uid).cloned() else {
        return vec![];
    };
    if before.kind.0 == "code_block" {
        let plain = text::plain(&before.content);
        if start == plain.chars().count() && plain.ends_with("\n\n") {
            return exit(e, "code_block");
        }
        return run(e, Command::InsertText("\n".into()));
    }
    if !model::is_text_kind(&before.kind.0) {
        return vec![];
    }
    if before.content.is_empty()
        && matches!(
            before.kind.0.as_str(),
            "bulleted_list_item" | "numbered_list_item" | "todo" | "quote" | "callout"
        )
    {
        if e.nested_in(&uid).is_some() {
            return reparent(e, false);
        }
        return turn_into(e, "paragraph", AttributeMap::new());
    }
    // Enter at the start of a block opens an empty block above it; the block
    // keeps its type, attributes and text.
    if start == 0 && !before.content.is_empty() {
        let Some((parent, index)) = e.location(&uid) else {
            return vec![];
        };
        let mut above = ComponentNode::new(before.kind.0.clone());
        above.attrs = before.attrs.clone();
        let mut ops = Vec::new();
        if matches!(
            above.kind.0.as_str(),
            "bulleted_list_item" | "numbered_list_item" | "todo"
        ) {
            if above.kind.0 == "todo" {
                above.attrs.insert("checked".into(), false.into());
            }
            // A list's start number moves to its new first item.
            if before.attrs.contains_key("start") {
                let mut after = before.clone();
                after.attrs.remove("start");
                ops.push(Op::SetContent {
                    uid: uid.clone(),
                    before: before.clone(),
                    after,
                });
            }
        } else {
            above = ComponentNode::new("paragraph");
        }
        ops.push(Op::InsertBlocks {
            parent,
            index,
            blocks: vec![model::block_node(above)],
        });
        return tx(
            e,
            ops,
            EditorSelection::caret(InlineContainerRef::Block(uid), 0),
            TxKind::Structural,
        );
    }
    // An empty nested paragraph steps out of its parent, ending the nesting.
    if before.content.is_empty()
        && before.kind.0 == "paragraph"
        && e.nested_in(&uid).is_some()
        && !model::children(&e.doc, Some(&uid)).is_some_and(|c| !c.is_empty())
    {
        return reparent(e, false);
    }
    let (head, tail) = text::split(&before.content, start);
    let mut after = before.clone();
    after.content = head;
    let mut next = before.clone();
    next.content = tail;
    if matches!(
        next.kind.0.as_str(),
        "heading" | "quote" | "callout" | "toggle"
    ) {
        next.kind = "paragraph".into();
        next.attrs.clear();
    }
    if next.kind.0 == "todo" {
        next.attrs.insert("checked".into(), false.into());
    }
    // The new item continues the list rather than restarting its numbering.
    next.attrs.remove("start");
    let next = model::block_node(next);
    let next_uid = next.id.as_ref().unwrap().0.clone();
    let Some((mut parent, mut index)) = e.location(&uid) else {
        return vec![];
    };
    index += 1;
    if !e.collapsed.contains(&uid)
        && (before.kind.0 == "toggle"
            || model::children(&e.doc, Some(&uid)).is_some_and(|x| !x.is_empty()))
    {
        parent = Some(uid.clone());
        index = 0;
    }
    tx(
        e,
        vec![
            Op::SetContent { uid, before, after },
            Op::InsertBlocks {
                parent,
                index,
                blocks: vec![next],
            },
        ],
        EditorSelection::caret(InlineContainerRef::Block(next_uid), 0),
        TxKind::Structural,
    )
}
fn turn_into(e: &mut EditorEngine, kind: &str, attrs: AttributeMap) -> Vec<EngineOutput> {
    if !e.schema.allows_kind(kind) || !model::is_text_kind(kind) {
        return vec![];
    }
    let uids = selected_uids(e);
    let mut ops = vec![];
    for uid in uids {
        let Some(before) = e.content(&uid).cloned() else {
            continue;
        };
        if !model::is_text_kind(&before.kind.0) {
            continue;
        }
        let mut after = ComponentNode::new(kind);
        after.attrs = attrs.clone();
        if kind == "heading" {
            after.attrs.entry("level".to_string()).or_insert(1.into());
        }
        if kind == "todo" {
            after
                .attrs
                .entry("checked".to_string())
                .or_insert(false.into());
        }
        if let Some(spec) = e.schema.kinds.get(kind) {
            for (key, value) in &spec.attributes {
                if let Some(default) = &value.default {
                    after
                        .attrs
                        .entry(key.clone())
                        .or_insert_with(|| default.clone());
                }
            }
        }
        after.content = if kind == "code_block" {
            let value = text::plain(&before.content);
            if value.is_empty() {
                vec![]
            } else {
                vec![ComponentNode::text(value)]
            }
        } else {
            before.content.clone()
        };
        ops.push(Op::SetContent {
            uid: uid.clone(),
            before,
            after,
        });
        if !is_children_kind(kind) {
            let kids = model::children(&e.doc, Some(&uid))
                .cloned()
                .unwrap_or_default();
            if !kids.is_empty() {
                let (parent, index) = e.location(&uid).unwrap();
                ops.push(Op::RemoveBlocks {
                    parent: Some(uid),
                    index: 0,
                    blocks: kids.clone(),
                });
                ops.push(Op::InsertBlocks {
                    parent,
                    index: index + 1,
                    blocks: kids,
                });
            }
        }
    }
    tx(e, ops, e.selection.clone(), TxKind::Structural)
}
fn merge(e: &mut EditorEngine, direction: Direction) -> Vec<EngineOutput> {
    let Some(uid) = current_uid(e) else {
        return vec![];
    };
    let Some(before) = e.content(&uid).cloned() else {
        return vec![];
    };
    if direction == Direction::Backward {
        let (parent, index) = e.location(&uid).unwrap();
        if index > 0 {
            let prev = &model::children(&e.doc, parent.as_deref()).unwrap()[index - 1];
            if prev
                .content
                .first()
                .is_some_and(|c| c.kind.0 == "details_break")
            {
                return tx(
                    e,
                    vec![Op::RemoveBlocks {
                        parent,
                        index: index - 1,
                        blocks: vec![prev.clone()],
                    }],
                    e.selection.clone(),
                    TxKind::Deleting,
                );
            }
        }
        if before.kind.0 != "paragraph" {
            return turn_into(e, "paragraph", AttributeMap::new());
        }
        if e.nested_in(&uid).is_some() {
            return reparent(e, false);
        }
    }
    let order = model::block_order(&e.doc);
    let Some(index) = order.iter().position(|x| x == &uid) else {
        return vec![];
    };
    let adjacent = match direction {
        Direction::Backward => index.checked_sub(1),
        Direction::Forward => Some(index + 1),
    }
    .and_then(|i| order.get(i))
    // Text does not join across a border. A container is selected as a whole.
    .and_then(|adjacent| e.across_border(adjacent, &uid));
    let Some(adjacent) = adjacent else {
        return vec![];
    };
    let Some(other) = e.content(&adjacent).cloned() else {
        return vec![];
    };
    if !model::is_text_kind(&other.kind.0) {
        return select(e, EditorSelection::Node(adjacent));
    }
    // Code and other text do not join either: the caret only goes there.
    let own_empty = before.content.is_empty();
    let other_empty = other.content.is_empty();
    if is_code(&before) != is_code(&other) && !own_empty && !other_empty {
        let at = if direction == Direction::Backward {
            text::len(&other.content)
        } else {
            0
        };
        let caret = EditorSelection::caret(InlineContainerRef::Block(adjacent), at);
        return select(e, caret);
    }
    let (keep, remove, mut after, append) = if direction == Direction::Backward {
        (adjacent.clone(), uid.clone(), other.clone(), before.content)
    } else {
        (uid.clone(), adjacent.clone(), before.clone(), other.content)
    };
    let offset = text::len(&after.content);
    after.content.extend(append);
    after.content = text::compact(after.content);
    let kept_before = e.content(&keep).unwrap().clone();
    let mut ops = vec![Op::SetContent {
        uid: keep.clone(),
        before: kept_before,
        after,
    }];
    let kids = model::children(&e.doc, Some(&remove))
        .cloned()
        .unwrap_or_default();
    // Detach descendant before removing its parent; this prevents Delete-forward duplicating children.
    if !kids.is_empty() {
        ops.push(Op::RemoveBlocks {
            parent: Some(remove.clone()),
            index: 0,
            blocks: kids.clone(),
        });
        let count = model::children(&e.doc, Some(&keep)).map_or(0, Vec::len);
        ops.push(Op::InsertBlocks {
            parent: Some(keep.clone()),
            index: count,
            blocks: kids.clone(),
        });
    }
    let (parent, index) = e.location(&remove).unwrap();
    let mut removed = e.block(&remove).unwrap().clone();
    if !kids.is_empty() {
        removed.content.retain(|n| n.kind.0 != "block_children");
    }
    ops.push(Op::RemoveBlocks {
        parent,
        index,
        blocks: vec![removed],
    });
    tx(
        e,
        ops,
        EditorSelection::caret(InlineContainerRef::Block(keep), offset),
        TxKind::Deleting,
    )
}
pub(super) fn top_level_selection(e: &EditorEngine, uids: &[Uid]) -> Vec<Uid> {
    uids.iter()
        .filter(|uid| {
            let mut at = e.location(uid).and_then(|(p, _)| p);
            while let Some(parent) = at {
                if uids.contains(&parent) {
                    return false;
                }
                at = e.location(&parent).and_then(|(p, _)| p);
            }
            true
        })
        .cloned()
        .collect()
}
fn delete_blocks(e: &mut EditorEngine) -> Vec<EngineOutput> {
    let uids = top_level_selection(e, &selected_uids(e));
    let emptied = emptied_part(e, &uids);
    let mut ops = vec![];
    for uid in uids.iter().rev() {
        if let Some((parent, index)) = e.location(uid) {
            ops.push(Op::RemoveBlocks {
                parent,
                index,
                blocks: vec![e.block(uid).unwrap().clone()],
            });
        }
    }
    let selection = if let Some(part) = emptied {
        // Writing continues in the part whose blocks are gone.
        let block = model::paragraph();
        let caret = model::first_caret_in(&block);
        ops.push(Op::InsertBlocks {
            parent: Some(part),
            index: 0,
            blocks: vec![block],
        });
        caret
    } else {
        caret_beside(e, &uids)
    }
    .unwrap_or_else(|| e.selection.clone());
    tx(e, ops, selection, TxKind::Structural)
}
/// The part that holds the first of the blocks to remove and nothing else.
fn emptied_part(e: &EditorEngine, removed: &[Uid]) -> Option<Uid> {
    let part = e.parent(removed.first()?).filter(|uid| e.is_part(uid))?;
    model::children(&e.doc, Some(&part))?
        .iter()
        .all(|block| block.id.as_ref().is_some_and(|id| removed.contains(&id.0)))
        .then_some(part)
}
/// Where writing continues once blocks `removed` (and their children) are
/// gone: the end of the nearest visible text block before them, else the
/// start of the next visible block.
pub(crate) fn caret_beside(e: &EditorEngine, removed: &[Uid]) -> Option<EditorSelection> {
    let order = &e.index.order;
    fn collect<'a>(node: &'a ComponentNode, uids: &mut std::collections::BTreeSet<&'a str>) {
        if node.kind.0 == "block"
            && let Some(id) = &node.id
        {
            uids.insert(id.0.as_str());
        }
        for child in &node.content {
            collect(child, uids);
        }
    }
    let mut gone = std::collections::BTreeSet::new();
    for block in removed.iter().filter_map(|root| e.block(root)) {
        collect(block, &mut gone);
    }
    let first = order.iter().position(|uid| gone.contains(uid.as_str()))?;
    let last = order.iter().rposition(|uid| gone.contains(uid.as_str()))?;
    let part = e.part_around(&order[first]);
    let writable = |uid: &Uid| {
        e.content(uid)
            .is_some_and(|content| model::is_text_kind(&content.kind.0))
            && e.is_visible(uid)
    };
    let end = |uid: &Uid| {
        let container = InlineContainerRef::Block(uid.clone());
        let length = e.inline(&container).map_or(0, |nodes| text::len(nodes));
        EditorSelection::caret(container, length)
    };
    let start = |uid: &Uid| EditorSelection::caret(InlineContainerRef::Block(uid.clone()), 0);
    // Within the same part first, else wherever writing is possible.
    [true, false].into_iter().find_map(|same_part| {
        let here = |uid: &&Uid| writable(uid) && (!same_part || e.part_around(uid) == part);
        order[..first]
            .iter()
            .rev()
            .find(here)
            .map(end)
            .or_else(|| order[last + 1..].iter().find(here).map(start))
    })
}
/// Where somebody who left the editor continues to write: at the caret, or beside what is selected
/// as a whole. A document without text keeps its selection.
pub(crate) fn resting_caret(e: &EditorEngine) -> EditorSelection {
    if let EditorSelection::Text(range) = &e.selection {
        return EditorSelection::caret(range.head.container.clone(), range.head.offset);
    }
    let Some(uid) = current_uid(e) else {
        return e.selection.clone();
    };
    if let Some(content) = e.content(&uid)
        && model::is_text_kind(&content.kind.0)
    {
        let end = text::len(&content.content);
        return EditorSelection::caret(InlineContainerRef::Block(uid), end);
    }
    caret_beside(e, &[uid]).unwrap_or_else(|| e.selection.clone())
}
/// Structural selections are planned against a temporary tree and committed once.
pub(super) fn plan_op(doc: &mut crate::ComponentDocumentV2, ops: &mut Vec<Op>, op: Op) -> bool {
    if op.apply(doc).is_ok() {
        ops.push(op);
        true
    } else {
        false
    }
}
fn reparent(e: &mut EditorEngine, indent: bool) -> Vec<EngineOutput> {
    let mut uids = top_level_selection(e, &selected_uids(e));
    if !indent {
        uids.reverse();
    }
    let mut doc = e.doc.clone();
    let mut ops = Vec::new();
    for uid in uids {
        let Some((parent, index)) = model::location(&doc, &uid) else {
            continue;
        };
        if indent {
            if index == 0 {
                continue;
            }
            let prev = &model::children(&doc, parent.as_deref()).unwrap()[index - 1];
            if !prev
                .content
                .first()
                .is_some_and(|c| is_children_kind(&c.kind.0))
            {
                continue;
            }
            let target = prev.id.as_ref().unwrap().0.clone();
            let count = model::children(&doc, Some(&target)).map_or(0, Vec::len);
            plan_op(
                &mut doc,
                &mut ops,
                Op::MoveBlocks {
                    from: (parent, index, 1),
                    to: (Some(target), count),
                },
            );
        } else if let Some(parent_uid) = parent {
            // Blocks do not leave the part of a container by unnesting.
            if e.is_structural(&parent_uid) {
                continue;
            }
            let Some((grand, pi)) = model::location(&doc, &parent_uid) else {
                continue;
            };
            let following = model::children(&doc, Some(&parent_uid)).unwrap().len() - index - 1;
            if following > 0
                && !model::content(&doc, &uid).is_some_and(|c| is_children_kind(&c.kind.0))
            {
                continue;
            }
            if following > 0 {
                let count = model::children(&doc, Some(&uid)).map_or(0, Vec::len);
                plan_op(
                    &mut doc,
                    &mut ops,
                    Op::MoveBlocks {
                        from: (Some(parent_uid.clone()), index + 1, following),
                        to: (Some(uid.clone()), count),
                    },
                );
            }
            plan_op(
                &mut doc,
                &mut ops,
                Op::MoveBlocks {
                    from: (Some(parent_uid), index, 1),
                    to: (grand, pi + 1),
                },
            );
        }
    }
    tx(e, ops, e.selection.clone(), TxKind::Structural)
}
fn move_relative(e: &mut EditorEngine, down: bool) -> Vec<EngineOutput> {
    let mut uids = top_level_selection(e, &selected_uids(e));
    if down {
        uids.reverse();
    }
    let mut doc = e.doc.clone();
    let mut ops = vec![];
    for uid in uids {
        let Some((parent, index)) = model::location(&doc, &uid) else {
            continue;
        };
        let siblings = model::children(&doc, parent.as_deref()).unwrap();
        let to = if down && index + 1 < siblings.len() {
            Some((parent.clone(), index + 1))
        } else if !down && index > 0 {
            Some((parent.clone(), index - 1))
        } else if e.is_part(&uid) {
            None
        } else if let Some(part) = parent.as_ref().filter(|uid| e.is_part(uid)) {
            beside_part(&doc, part, down)
        } else {
            parent
                .as_ref()
                .and_then(|p| model::location(&doc, p))
                .map(|(p, i)| (p, i + usize::from(down)))
        };
        if let Some(to) = to {
            plan_op(
                &mut doc,
                &mut ops,
                Op::MoveBlocks {
                    from: (parent, index, 1),
                    to,
                },
            );
        }
    }
    tx(e, ops, e.selection.clone(), TxKind::Structural)
}
/// Where a block goes that moves past the start or end of a part: into the
/// next part in that direction, else out of the container.
fn beside_part(
    doc: &crate::ComponentDocumentV2,
    part: &str,
    down: bool,
) -> Option<(Option<Uid>, usize)> {
    let (container, index) = model::location(doc, part)?;
    let parts = model::children(doc, container.as_deref())?;
    let next = if down {
        parts.get(index + 1)
    } else {
        index.checked_sub(1).and_then(|index| parts.get(index))
    };
    match next.and_then(|part| part.id.as_ref()) {
        Some(id) => Some((
            Some(id.0.clone()),
            if down {
                0
            } else {
                model::children(doc, Some(&id.0)).map_or(0, Vec::len)
            },
        )),
        None => model::location(doc, &container?).map(|(p, i)| (p, i + usize::from(down))),
    }
}
fn duplicate(e: &mut EditorEngine) -> Vec<EngineOutput> {
    let uids = top_level_selection(e, &selected_uids(e));
    let mut ops = vec![];
    for uid in uids.iter().rev() {
        let Some((parent, index)) = e.location(uid) else {
            continue;
        };
        // A full container takes no more parts.
        if parent
            .as_deref()
            .is_some_and(|parent| containers::is_full(e, parent))
        {
            continue;
        }
        let mut node = e.block(uid).unwrap().clone();
        crate::engine::identity::rekey_in(&mut node, &e.schema().catalog);
        ops.push(Op::InsertBlocks {
            parent,
            index: index + 1,
            blocks: vec![node],
        });
    }
    tx(e, ops, e.selection.clone(), TxKind::Structural)
}
pub fn insert_blocks(
    e: &mut EditorEngine,
    at: InsertAt,
    mut nodes: Vec<ComponentNode>,
) -> Vec<EngineOutput> {
    if nodes.is_empty() {
        return vec![];
    }
    for node in &mut nodes {
        if node.kind.0 != "block" {
            *node = model::block_node(node.clone());
        } else if node.id.is_none() {
            node.id = Some(crate::NodeId::new(crate::engine::identity::new_uid()));
        }
    }
    let target = match at {
        InsertAt::AfterBlock { uid } => Some((uid, false)),
        _ => current_uid(e).map(|u| (u, true)),
    };
    let (parent, index, replace) = if let Some((uid, selection)) = target {
        let place = if e.is_part(&uid) {
            // Blocks go into a selected part, not beside it.
            model::children(&e.doc, Some(&uid)).map(|blocks| (Some(uid.clone()), blocks.len() - 1))
        } else {
            e.location(&uid)
        };
        let Some((p, i)) = place else {
            return vec![];
        };
        // An empty paragraph (where the slash menu or a paste started) is
        // replaced rather than left behind.
        let empty = selection
            && e.content(&uid)
                .is_some_and(|c| c.kind.0 == "paragraph" && c.content.is_empty())
            && !model::children(&e.doc, Some(&uid)).is_some_and(|c| !c.is_empty());
        (
            p,
            i + usize::from(!empty),
            if empty { e.block(&uid).cloned() } else { None },
        )
    } else {
        (
            None,
            model::children(&e.doc, None).map_or(0, Vec::len),
            None,
        )
    };
    let last = nodes
        .last()
        .and_then(|n| n.id.as_ref())
        .map(|id| id.0.clone())
        .unwrap();
    let mut ops = vec![];
    if let Some(node) = replace {
        ops.push(Op::RemoveBlocks {
            parent: parent.clone(),
            index,
            blocks: vec![node],
        });
    }
    ops.push(Op::InsertBlocks {
        parent,
        index,
        blocks: nodes,
    });
    tx(e, ops, EditorSelection::Node(last), TxKind::Structural)
}
fn move_blocks(
    e: &mut EditorEngine,
    uids: Vec<Uid>,
    target: Uid,
    placement: BlockPlacement,
) -> Vec<EngineOutput> {
    if !can_move(e, &uids, &target, placement) {
        return vec![];
    }
    if matches!(placement, BlockPlacement::Left | BlockPlacement::Right) {
        let roots = top_level_selection(e, &uids);
        return super::containers::move_beside(
            e,
            roots,
            &target,
            placement == BlockPlacement::Right,
        );
    }
    let roots = top_level_selection(e, &uids);
    let iter: Vec<_> = if placement == BlockPlacement::Before {
        roots
    } else {
        roots.into_iter().rev().collect()
    };
    let mut doc = e.doc.clone();
    let mut ops = vec![];
    // What goes into a column or tab by itself joins the end.
    let end = e
        .is_part(&target)
        .then(|| model::children(&e.doc, Some(&target)).map_or(0, Vec::len));
    for uid in iter {
        let Some((from, index)) = model::location(&doc, &uid) else {
            continue;
        };
        let to = if let Some(end) = end.filter(|_| placement == BlockPlacement::Inside) {
            Some((Some(target.clone()), end))
        } else if placement == BlockPlacement::Inside {
            if !model::content(&doc, &target).is_some_and(|c| is_children_kind(&c.kind.0)) {
                continue;
            }
            Some((Some(target.clone()), 0))
        } else {
            model::location(&doc, &target)
                .map(|(p, i)| (p, i + usize::from(placement == BlockPlacement::After)))
        };
        if let Some(mut to) = to {
            if to.0 == from && to.1 > index {
                to.1 -= 1;
            }
            plan_op(
                &mut doc,
                &mut ops,
                Op::MoveBlocks {
                    from: (from, index, 1),
                    to,
                },
            );
        }
    }
    tx(e, ops, e.selection.clone(), TxKind::Structural)
}
/// Whether blocks can go to a place: not into themselves, and not where their
/// containers would be nested in one of their kind.
pub(crate) fn can_move(
    e: &EditorEngine,
    uids: &[Uid],
    target: &str,
    placement: BlockPlacement,
) -> bool {
    let roots = top_level_selection(e, uids);
    let blocks = roots
        .iter()
        .filter_map(|uid| e.block(uid))
        .collect::<Vec<_>>();
    if blocks
        .iter()
        .any(|block| model::find(block, target).is_some())
    {
        return false;
    }
    match placement {
        BlockPlacement::Before | BlockPlacement::After | BlockPlacement::Inside => {
            let parent = if placement == BlockPlacement::Inside {
                Some(target.to_owned())
            } else {
                e.parent(target)
            };
            blocks
                .iter()
                .all(|block| e.can_hold(parent.as_deref(), block))
        }
        BlockPlacement::Left | BlockPlacement::Right => {
            super::containers::place_beside(e, &blocks, target, placement == BlockPlacement::Right)
                .is_some()
        }
    }
}
fn exit(e: &mut EditorEngine, kind: &str) -> Vec<EngineOutput> {
    let Some(uid) = current_uid(e) else {
        return vec![];
    };
    let Some(before) = e.content(&uid).cloned() else {
        return vec![];
    };
    if before.kind.0 != kind {
        return vec![];
    }
    let mut ops = vec![];
    if kind == "code_block" {
        let value = text::plain(&before.content);
        if let Some(value) = value.strip_suffix("\n\n") {
            let mut after = before.clone();
            after.content = if value.is_empty() {
                vec![]
            } else {
                vec![ComponentNode::text(value)]
            };
            ops.push(Op::SetContent {
                uid: uid.clone(),
                before,
                after,
            });
        }
    }
    let (parent, index) = e.location(&uid).unwrap();
    let node = model::paragraph();
    let next = node.id.as_ref().unwrap().0.clone();
    ops.push(Op::InsertBlocks {
        parent,
        index: index + 1,
        blocks: vec![node],
    });
    tx(
        e,
        ops,
        EditorSelection::caret(InlineContainerRef::Block(next), 0),
        TxKind::Structural,
    )
}
/// In a part of a container, the selection first grows from the text of the
/// block to all blocks of the part, then outwards.
fn grown_selection(e: &EditorEngine) -> Option<EditorSelection> {
    let uid = current_uid(e)?;
    let mut part = Some(uid.clone()).filter(|_| e.is_part(&uid));
    if part.is_none() {
        part = e.part_around(&uid);
    }
    part.as_ref()?;
    if let Some((container, start, end)) = selected_text(e) {
        let length = e.inline(&container).map_or(0, |nodes| text::len(nodes));
        if end - start < length {
            return Some(EditorSelection::Text(TextRange {
                anchor: TextPoint::new(container.clone(), 0),
                head: TextPoint::new(container, length),
            }));
        }
    }
    let selected = match &e.selection {
        EditorSelection::Text(_) => Vec::new(),
        _ => selected_uids(e),
    };
    while let Some(uid) = part {
        let blocks = e.blocks_between(&uid, &uid);
        if let (Some(first), Some(last)) = (blocks.get(1), blocks.last())
            && !blocks[1..].iter().all(|uid| selected.contains(uid))
        {
            return Some(EditorSelection::Blocks {
                anchor: first.clone(),
                head: e.whole_end(last, Some(&uid)),
            });
        }
        part = e.part_around(&uid);
    }
    None
}
fn select_all(e: &mut EditorEngine) -> Vec<EngineOutput> {
    if let Some(selection) = grown_selection(e) {
        return select(e, selection);
    }
    let order = model::block_order(&e.doc);
    // Cross-block text clipboard slices flatten nested children. Preserve whole
    // blocks for trees and nontext content, including collapsed descendants.
    if let (Some(first), Some(last)) = (order.first(), order.last())
        && model::children(&e.doc, None).is_some_and(|blocks| blocks.len() == order.len())
        && order.iter().all(|uid| {
            e.content(uid)
                .is_some_and(|content| model::is_text_kind(&content.kind.0))
        })
    {
        let container = InlineContainerRef::Block(last.clone());
        let length = e.inline(&container).map_or(0, |nodes| text::len(nodes));
        return select(
            e,
            EditorSelection::Text(TextRange {
                anchor: TextPoint::new(InlineContainerRef::Block(first.clone()), 0),
                head: TextPoint::new(container, length),
            }),
        );
    }
    let (Some(first), Some(last)) = (order.first(), order.last()) else {
        return vec![];
    };
    select(
        e,
        EditorSelection::Blocks {
            anchor: first.clone(),
            head: e.whole_end(last, None),
        },
    )
}
fn move_selection(e: &mut EditorEngine, direction: Direction, extend: bool) -> Vec<EngineOutput> {
    let Some(uid) = current_uid(e) else {
        return vec![];
    };
    let Some(head) = e.next_selectable(&uid, direction == Direction::Forward) else {
        return vec![];
    };
    let anchor = if extend {
        if let EditorSelection::Blocks { anchor, .. } = &e.selection {
            anchor.clone()
        } else {
            uid
        }
    } else {
        head.clone()
    };
    select(e, EditorSelection::Blocks { anchor, head })
}
fn edit_selected(e: &mut EditorEngine) -> Vec<EngineOutput> {
    let Some(uid) = current_uid(e) else {
        return vec![];
    };
    let Some(node) = e.content(&uid) else {
        return vec![];
    };
    if model::is_text_kind(&node.kind.0) {
        return select(
            e,
            EditorSelection::caret(InlineContainerRef::Block(uid), text::len(&node.content)),
        );
    }
    if node.kind.0 == "image" && e.profile != crate::engine::Profile::MarkdownNotes {
        return select(
            e,
            EditorSelection::caret(InlineContainerRef::Caption(uid), text::len(&node.content)),
        );
    }
    if e.is_structural(&uid) {
        let shown = e.active_part(&uid).unwrap_or(uid);
        return match e.block(&shown).and_then(model::first_caret_in) {
            Some(caret) => select(e, caret),
            None => vec![],
        };
    }
    if e.schema().is_island(&node.kind.0) {
        vec![EngineOutput::Focus {
            target: FocusTarget::Island(uid),
        }]
    } else {
        focus_after(e, uid, false)
    }
}
pub(crate) fn focus_after(
    e: &mut EditorEngine,
    uid: Uid,
    paragraph_only: bool,
) -> Vec<EngineOutput> {
    let Some((parent, index)) = e.location(&uid) else {
        return vec![];
    };
    if let Some(next) = model::children(&e.doc, parent.as_deref())
        .and_then(|siblings| siblings.get(index + 1))
        .filter(|block| {
            block.content.first().is_some_and(|content| {
                if paragraph_only {
                    content.kind.0 == "paragraph"
                } else {
                    model::is_text_kind(&content.kind.0)
                }
            })
        })
        .and_then(|block| block.id.as_ref())
    {
        let mut out = select(
            e,
            EditorSelection::caret(InlineContainerRef::Block(next.0.clone()), 0),
        );
        out.push(EngineOutput::Focus {
            target: FocusTarget::Editor,
        });
        return out;
    }
    let mut out = insert_blocks(e, InsertAt::AfterBlock { uid }, vec![model::paragraph()]);
    out.extend(edit_selected(e));
    out.push(EngineOutput::Focus {
        target: FocusTarget::Editor,
    });
    out
}

fn focus_before(e: &mut EditorEngine, uid: Uid) -> Vec<EngineOutput> {
    let order = model::block_order(&e.doc);
    if let Some(previous) = order.iter().position(|x| x == &uid).and_then(|i| {
        order[..i]
            .iter()
            .rev()
            .find(|uid| e.is_shown(uid) && !(e.is_part(uid) && e.hides_children(uid)))
    }) {
        if let Some(content) = e.content(previous) {
            if model::is_text_kind(&content.kind.0) {
                let offset = text::len(&content.content);
                let mut out = select(
                    e,
                    EditorSelection::caret(InlineContainerRef::Block(previous.clone()), offset),
                );
                out.push(EngineOutput::Focus {
                    target: FocusTarget::Editor,
                });
                return out;
            }
        }
    }
    let Some((parent, index)) = e.location(&uid) else {
        return vec![];
    };
    let node = model::paragraph();
    let next = node.id.as_ref().unwrap().0.clone();
    let mut out = tx(
        e,
        vec![Op::InsertBlocks {
            parent,
            index,
            blocks: vec![node],
        }],
        EditorSelection::caret(InlineContainerRef::Block(next), 0),
        TxKind::Structural,
    );
    out.push(EngineOutput::Focus {
        target: FocusTarget::Editor,
    });
    out
}
