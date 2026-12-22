//! Commands on containers: columns and tabs. Each is one undo step. What they
//! leave behind, such as a single column, is put right with the same step by
//! the engine's normalization.
use super::{ContainerCommand, blocks};
use crate::engine::{
    EditorEngine, EngineOutput, containers,
    containers::{child_blocks, content_of, is_full, kind, new_part},
    model,
    selection::{EditorSelection, Uid},
    transaction::{Op, TxKind},
};
use crate::{ComponentNode, ContainerLayout, ContainerSpec};

pub fn run(e: &mut EditorEngine, command: ContainerCommand) -> Vec<EngineOutput> {
    match command {
        ContainerCommand::Wrap { kind } => wrap(e, &kind),
        ContainerCommand::AddPart { container, after } => add_part(e, &container, after),
        ContainerCommand::RemovePart(part) => remove_part(e, &part),
        ContainerCommand::MovePart { part, forward } => move_part(e, &part, forward),
        ContainerCommand::Dissolve(container) => dissolve(e, &container),
        ContainerCommand::ShowPart(part) => show_part(e, &part),
        ContainerCommand::ShowNext { container, forward } => {
            let tabs = parts(e, &container).iter().map(uid_of).collect::<Vec<_>>();
            let active = e.active_part(&container);
            let at = tabs.iter().position(|tab| Some(tab) == active.as_ref());
            match at {
                Some(at) => {
                    let step = if forward { 1 } else { tabs.len() - 1 };
                    show_part(e, &tabs[(at + step) % tabs.len()])
                }
                None => vec![],
            }
        }
        ContainerCommand::Rename { part, label } => {
            let attribute = ContainerLayout::Tabs.part_attribute();
            let part = Some(part).filter(|part| layout_of(e, part) == Some(ContainerLayout::Tabs));
            let ops = part
                .and_then(|part| set_attribute(e, &part, attribute, label.trim().into()))
                .into_iter()
                .collect();
            blocks::tx(e, ops, e.selection.clone(), TxKind::Structural)
        }
        ContainerCommand::Resize { container, shares } => resize(e, &container, &shares),
    }
}

/// The container around a part, with the part's place in it.
fn place_of(e: &EditorEngine, part: &str) -> Option<(Uid, ContainerSpec, usize)> {
    let (container, index) = e.location(part)?;
    let container = container?;
    let spec = e.container(&container)?.clone();
    Some((container, spec, index))
}

fn layout_of(e: &EditorEngine, part: &str) -> Option<ContainerLayout> {
    place_of(e, part).map(|(_, spec, _)| spec.layout)
}

fn parts<'a>(e: &'a EditorEngine, container: &str) -> &'a [ComponentNode] {
    e.block(container).map(child_blocks).unwrap_or_default()
}

fn uid_of(block: &ComponentNode) -> Uid {
    block.id.as_ref().map(|id| id.0.clone()).unwrap_or_default()
}

fn caret_in(block: &ComponentNode, fallback: &EditorSelection) -> EditorSelection {
    model::first_caret_in(block).unwrap_or_else(|| fallback.clone())
}

/// An empty part.
fn empty_part(e: &EditorEngine, spec: &ContainerSpec, number: usize) -> ComponentNode {
    part_with(e, spec, number, Vec::new())
}

fn part_with(
    e: &EditorEngine,
    spec: &ContainerSpec,
    number: usize,
    blocks: Vec<ComponentNode>,
) -> ComponentNode {
    let mut part = new_part(&e.schema().catalog, &spec.part.0, blocks);
    if spec.layout == ContainerLayout::Tabs {
        part.content[0].attrs.insert(
            spec.layout.part_attribute().into(),
            containers::numbered_label(number).into(),
        );
    }
    part
}

fn container_with(kind: &str, e: &EditorEngine, parts: Vec<ComponentNode>) -> ComponentNode {
    let mut content = ComponentNode::new(kind);
    if let Some(spec) = e.schema().kinds.get(kind) {
        content.attrs = spec.default_attributes();
    }
    let mut block = model::block_node(content);
    block
        .content
        .push(ComponentNode::container("block_children", None, parts));
    block
}

/// Whether [`ContainerCommand::Wrap`] can put the selected blocks into a container.
pub fn can_wrap(e: &EditorEngine, kind: &str) -> bool {
    let roots = blocks::top_level_selection(e, &blocks::selected_uids(e));
    e.schema().catalog.container(kind).is_some()
        && !roots.is_empty()
        && roots.iter().all(|uid| {
            e.block(uid)
                .is_some_and(|block| fits_new_container(e, uid, block, kind))
        })
}

/// Whether a block can go into a new container of this kind beside `at`.
fn fits_new_container(e: &EditorEngine, at: &str, block: &ComponentNode, container: &str) -> bool {
    fn contains(block: &ComponentNode, wanted: &str) -> bool {
        kind(block) == wanted
            || child_blocks(block)
                .iter()
                .any(|child| contains(child, wanted))
    }
    !e.schema().catalog.is_part(kind(block))
        && !contains(block, container)
        && !e.ancestors(at).any(|uid| {
            e.content(&uid)
                .is_some_and(|content| content.kind.0 == container)
        })
}

fn wrap(e: &mut EditorEngine, kind: &str) -> Vec<EngineOutput> {
    if !can_wrap(e, kind) {
        return vec![];
    }
    let Some(spec) = e.schema().catalog.container(kind).cloned() else {
        return vec![];
    };
    let roots = blocks::top_level_selection(e, &blocks::selected_uids(e));
    let nodes = roots
        .iter()
        .filter_map(|uid| e.block(uid).cloned())
        .collect::<Vec<_>>();
    // Columns take one block each if there are not too many, else halves.
    let size = match spec.layout {
        ContainerLayout::Tabs => nodes.len(),
        ContainerLayout::Columns if nodes.len() <= spec.max => 1,
        ContainerLayout::Columns => nodes.len().div_ceil(spec.min.max(2)),
    };
    let mut parts = nodes
        .chunks(size.max(1))
        .enumerate()
        .map(|(index, blocks)| part_with(e, &spec, index + 1, blocks.to_vec()))
        .collect::<Vec<_>>();
    while parts.len() < spec.min {
        parts.push(empty_part(e, &spec, parts.len() + 1));
    }
    let block = container_with(kind, e, parts);
    let Some((mut doc, mut ops)) = removal(e, &roots[1..]) else {
        return vec![];
    };
    let Some((parent, index)) = model::location(&doc, &roots[0]) else {
        return vec![];
    };
    for op in [
        Op::RemoveBlocks {
            parent: parent.clone(),
            index,
            blocks: vec![nodes[0].clone()],
        },
        Op::InsertBlocks {
            parent,
            index,
            blocks: vec![block],
        },
    ] {
        blocks::plan_op(&mut doc, &mut ops, op);
    }
    blocks::tx(e, ops, e.selection.clone(), TxKind::Structural)
}

/// Plans the removal of blocks on a copy of the document.
fn removal(e: &EditorEngine, uids: &[Uid]) -> Option<(crate::ComponentDocumentV2, Vec<Op>)> {
    let mut doc = e.document().clone();
    let mut ops = Vec::new();
    for uid in uids.iter().rev() {
        let (parent, index) = model::location(&doc, uid)?;
        let block = model::block(&doc, uid)?.clone();
        blocks::plan_op(
            &mut doc,
            &mut ops,
            Op::RemoveBlocks {
                parent,
                index,
                blocks: vec![block],
            },
        );
    }
    Some((doc, ops))
}

fn add_part(e: &mut EditorEngine, container: &str, after: Option<Uid>) -> Vec<EngineOutput> {
    let Some(spec) = e.container(container).cloned() else {
        return vec![];
    };
    if is_full(e, container) {
        return vec![];
    }
    let count = parts(e, container).len();
    let index = after
        .and_then(|part| e.location(&part))
        .filter(|(parent, _)| parent.as_deref() == Some(container))
        .map_or(count, |(_, index)| index + 1);
    let part = empty_part(e, &spec, count + 1);
    let caret = caret_in(&part, &e.selection);
    blocks::tx(
        e,
        vec![Op::InsertBlocks {
            parent: Some(container.into()),
            index,
            blocks: vec![part],
        }],
        caret,
        TxKind::Structural,
    )
}

fn remove_part(e: &mut EditorEngine, part: &str) -> Vec<EngineOutput> {
    let Some((container, spec, index)) = place_of(e, part) else {
        return vec![];
    };
    let Some(block) = e.block(part).cloned() else {
        return vec![];
    };
    let siblings = parts(e, &container);
    let mut selection = blocks::caret_beside(e, &[part.to_owned()]);
    let mut ops = Vec::new();
    if spec.layout == ContainerLayout::Tabs
        && let Some(next) = index
            .checked_sub(1)
            .map_or_else(|| siblings.get(1), |before| siblings.get(before))
    {
        selection = model::first_caret_in(next);
        let next = uid_of(next);
        if e.active_part(&container).as_deref() == Some(part) {
            e.active_parts.insert(container.clone(), next);
        }
    } else if spec.layout == ContainerLayout::Columns && !holds_nothing(&block) {
        // The blocks join the column before, or the one after the first.
        let (neighbour, at) = match index.checked_sub(1).and_then(|index| siblings.get(index)) {
            Some(before) => (Some(before), child_blocks(before).len()),
            None => (siblings.get(1), 0),
        };
        if let Some(neighbour) = neighbour {
            let blank = holds_nothing(neighbour);
            let neighbour_blocks = child_blocks(neighbour).to_vec();
            ops.push(Op::RemoveBlocks {
                parent: Some(part.into()),
                index: 0,
                blocks: child_blocks(&block).to_vec(),
            });
            ops.push(Op::InsertBlocks {
                parent: Some(uid_of(neighbour)),
                index: at,
                blocks: child_blocks(&block).to_vec(),
            });
            if blank {
                ops.push(Op::RemoveBlocks {
                    parent: Some(uid_of(neighbour)),
                    index: if at == 0 {
                        child_blocks(&block).len()
                    } else {
                        0
                    },
                    blocks: neighbour_blocks,
                });
            }
            selection = Some(e.selection.clone());
        }
    }
    let mut removed = block;
    if !ops.is_empty() {
        removed.content.truncate(1);
    }
    ops.push(Op::RemoveBlocks {
        parent: Some(container),
        index,
        blocks: vec![removed],
    });
    // A caret elsewhere stays where it is.
    let inside = blocks::current_uid(e)
        .is_some_and(|uid| uid == part || e.ancestors(&uid).any(|uid| uid == part));
    let selection = selection
        .filter(|_| inside)
        .unwrap_or_else(|| e.selection.clone());
    blocks::tx(e, ops, selection, TxKind::Structural)
}

/// Whether a part has only an empty paragraph.
pub fn is_blank(e: &EditorEngine, part: &str) -> bool {
    e.block(part).is_none_or(holds_nothing)
}

fn holds_nothing(part: &ComponentNode) -> bool {
    match child_blocks(part) {
        [] => true,
        [block] => {
            kind(block) == "paragraph"
                && child_blocks(block).is_empty()
                && block
                    .content
                    .first()
                    .is_none_or(|text| text.content.is_empty())
        }
        _ => false,
    }
}

fn move_part(e: &mut EditorEngine, part: &str, forward: bool) -> Vec<EngineOutput> {
    let Some((container, _, index)) = place_of(e, part) else {
        return vec![];
    };
    let to = if forward {
        Some(index + 1).filter(|to| *to < parts(e, &container).len())
    } else {
        index.checked_sub(1)
    };
    let Some(to) = to else {
        return vec![];
    };
    // Without a stored choice the first tab is active, whichever it is.
    if let Some(active) = e.active_part(&container) {
        e.active_parts.insert(container.clone(), active);
    }
    blocks::tx(
        e,
        vec![Op::MoveBlocks {
            from: (Some(container.clone()), index, 1),
            to: (Some(container), to),
        }],
        e.selection.clone(),
        TxKind::Structural,
    )
}

fn dissolve(e: &mut EditorEngine, container: &str) -> Vec<EngineOutput> {
    let (Some(block), Some((parent, index))) = (
        e.block(container)
            .filter(|_| e.container(container).is_some())
            .cloned(),
        e.location(container),
    ) else {
        return vec![];
    };
    let ops = containers::dissolve_ops(&parent, index, &block, &e.schema().catalog);
    let selection = match &e.selection {
        EditorSelection::Text(_) => e.selection.clone(),
        _ => content_of(&block, &e.schema().catalog)
            .iter()
            .find_map(model::first_caret_in)
            .unwrap_or_else(|| e.selection.clone()),
    };
    blocks::tx(e, ops, selection, TxKind::Structural)
}

fn show_part(e: &mut EditorEngine, part: &str) -> Vec<EngineOutput> {
    let Some((container, _, _)) = place_of(e, part) else {
        return vec![];
    };
    let previous = e.active_part(&container);
    if previous.as_deref() == Some(part) || previous.is_none() {
        return vec![];
    }
    let shown = e.reveal(part);
    shown
        .into_iter()
        .chain([EngineOutput::ApplySelection(e.selection.clone())])
        .collect()
}

fn set_attribute(e: &EditorEngine, uid: &str, name: &str, value: serde_json::Value) -> Option<Op> {
    let before = e.content(uid)?.clone();
    let mut after = before.clone();
    after.attrs.insert(name.into(), value);
    (before != after).then(|| Op::SetContent {
        uid: uid.into(),
        before,
        after,
    })
}

fn resize(e: &mut EditorEngine, container: &str, shares: &[f64]) -> Vec<EngineOutput> {
    let columns = parts(e, container).iter().map(uid_of).collect::<Vec<_>>();
    if e.container(container).map(|spec| spec.layout) != Some(ContainerLayout::Columns)
        || columns.len() != shares.len()
        || shares
            .iter()
            .any(|share| !share.is_finite() || *share <= 0.)
    {
        return vec![];
    }
    let sum = shares.iter().sum::<f64>();
    let attribute = ContainerLayout::Columns.part_attribute();
    let ops = columns
        .iter()
        .zip(shares)
        .filter_map(|(column, share)| {
            let percent = (share / sum * 1000.).round() / 10.;
            set_attribute(e, column, attribute, percent.into())
        })
        .collect();
    blocks::tx(e, ops, e.selection.clone(), TxKind::Structural)
}

/// Where blocks dropped beside a block go.
pub(super) enum Beside {
    /// Into a new column of the columns around the block.
    Column { container: Uid, index: usize },
    /// With the block into new columns of this kind.
    Wrap { kind: String },
}

pub(super) fn place_beside(
    e: &EditorEngine,
    moved: &[&ComponentNode],
    target: &str,
    right: bool,
) -> Option<Beside> {
    let is_columns = |uid: &str| {
        e.container(uid)
            .is_some_and(|spec| spec.layout == ContainerLayout::Columns)
    };
    let existing = if is_columns(target) {
        Some((
            target.to_owned(),
            if right { parts(e, target).len() } else { 0 },
        ))
    } else {
        e.part_around(target)
            .and_then(|part| e.location(&part))
            .and_then(|(container, index)| Some((container?, index + usize::from(right))))
            .filter(|(container, _)| is_columns(container))
    };
    if let Some((container, index)) = existing {
        let part = uid_of(parts(e, &container).first()?);
        return (!is_full(e, &container)
            && moved.iter().all(|block| e.can_hold(Some(&part), block)))
        .then_some(Beside::Column { container, index });
    }
    let kind = e
        .schema()
        .catalog
        .specs()
        .find(|spec| {
            e.schema()
                .catalog
                .container(&spec.id.0)
                .is_some_and(|container| container.layout == ContainerLayout::Columns)
        })?
        .id
        .0
        .clone();
    moved
        .iter()
        .copied()
        .chain(e.block(target))
        .all(|block| fits_new_container(e, target, block, &kind))
        .then_some(Beside::Wrap { kind })
}

pub(super) fn move_beside(
    e: &mut EditorEngine,
    roots: Vec<Uid>,
    target: &str,
    right: bool,
) -> Vec<EngineOutput> {
    let moved = roots
        .iter()
        .filter_map(|uid| e.block(uid))
        .collect::<Vec<_>>();
    let Some(place) = place_beside(e, &moved, target, right) else {
        return vec![];
    };
    let moved = moved.into_iter().cloned().collect::<Vec<_>>();
    let Some((mut doc, mut ops)) = removal(e, &roots) else {
        return vec![];
    };
    match place {
        Beside::Column { container, index } => {
            let Some(spec) = e.container(&container).cloned() else {
                return vec![];
            };
            let column = part_with(e, &spec, 0, moved);
            blocks::plan_op(
                &mut doc,
                &mut ops,
                Op::InsertBlocks {
                    parent: Some(container),
                    index,
                    blocks: vec![column],
                },
            );
        }
        Beside::Wrap { kind } => {
            let (Some(spec), Some((parent, index)), Some(block)) = (
                e.schema().catalog.container(&kind).cloned(),
                model::location(&doc, target),
                model::block(&doc, target).cloned(),
            ) else {
                return vec![];
            };
            let mut columns = vec![vec![block.clone()], moved];
            if !right {
                columns.reverse();
            }
            let columns = columns
                .into_iter()
                .map(|blocks| part_with(e, &spec, 0, blocks))
                .collect();
            let columns = container_with(&kind, e, columns);
            for op in [
                Op::RemoveBlocks {
                    parent: parent.clone(),
                    index,
                    blocks: vec![block],
                },
                Op::InsertBlocks {
                    parent,
                    index,
                    blocks: vec![columns],
                },
            ] {
                blocks::plan_op(&mut doc, &mut ops, op);
            }
        }
    }
    blocks::tx(e, ops, e.selection.clone(), TxKind::Structural)
}
