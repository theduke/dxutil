//! Identity maintenance belongs to editing, never serialization.
use super::transaction::Op;
use crate::{
    AttributeMap, BlockInsert, ComponentCatalog, ComponentDocumentV2, ComponentNode, ComponentSpec,
    IslandIdentity, IslandSpec, NodeId,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

pub fn new_uid() -> String {
    uuid::Uuid::now_v7().to_string()
}

fn uuid_string(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|id| uuid::Uuid::parse_str(id).is_ok())
}

/// The built-in kinds, for the functions that take no catalog.
pub(super) static BUILT_IN: LazyLock<ComponentCatalog> = LazyLock::new(|| {
    let mut catalog = crate::EditorCatalog::block_document();
    catalog
        .update_block("unsupported", |spec| {
            spec.island = Some(IslandSpec::default().identity(IslandIdentity::Nodes("raw".into())));
        })
        .expect("the built-in kind exists");
    catalog.component_specs().clone()
});

/// Whether a built-in kind is an island. A catalog also knows those of the
/// application, see [`ComponentCatalog::island`].
pub fn is_island_kind(kind: &str) -> bool {
    BUILT_IN.island(kind).is_some()
}

/// Every UUID under a key `uid` or `id`. This guesses; the identities of an
/// island are those its specification declares.
pub fn owned_uids(value: &Value) -> BTreeSet<String> {
    fn visit(value: &Value, ids: &mut BTreeSet<String>) {
        match value {
            Value::Array(values) => values.iter().for_each(|value| visit(value, ids)),
            Value::Object(values) => {
                for (key, value) in values {
                    match uuid_string(value).filter(|_| matches!(key.as_str(), "uid" | "id")) {
                        Some(id) => {
                            ids.insert(id.to_string());
                        }
                        None => visit(value, ids),
                    }
                }
            }
            _ => {}
        }
    }
    let mut ids = BTreeSet::new();
    visit(value, &mut ids);
    ids
}

/// Replaces the given identities and every string that equals one of them.
pub fn rekey_owned(value: &mut Value, ids: &BTreeSet<String>) {
    let fresh = ids.iter().map(|id| (id.clone(), new_uid())).collect();
    replace_id(value, &fresh);
}

/// The UUIDs an island owns: those its specification names, and those of the
/// component nodes embedded in it.
fn declared_uids(
    attrs: &AttributeMap,
    island: &IslandSpec,
    catalog: &ComponentCatalog,
) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    collect_owned(attrs, island, catalog, &mut ids);
    ids
}

fn collect_owned(
    attrs: &AttributeMap,
    island: &IslandSpec,
    catalog: &ComponentCatalog,
    ids: &mut BTreeSet<String>,
) {
    fn embedded(value: &Value, catalog: &ComponentCatalog, ids: &mut BTreeSet<String>) {
        match value {
            Value::Array(nodes) => {
                for node in nodes {
                    embedded(node, catalog, ids);
                }
            }
            Value::Object(node) => {
                ids.extend(node.get("id").and_then(uuid_string).map(str::to_string));
                if let Some(island) = node
                    .get("kind")
                    .and_then(Value::as_str)
                    .and_then(|kind| catalog.island(kind))
                    && let Some(attrs) = node.get("attrs").and_then(Value::as_object)
                {
                    collect_owned(attrs, island, catalog, ids);
                }
                if let Some(content) = node.get("content") {
                    embedded(content, catalog, ids);
                }
            }
            _ => {}
        }
    }
    for identity in &island.identities {
        match identity {
            IslandIdentity::Owned(path) => ids.extend(
                path.values(attrs)
                    .into_iter()
                    .filter_map(uuid_string)
                    .map(str::to_string),
            ),
            IslandIdentity::Nodes(path) => {
                for value in path.values(attrs) {
                    embedded(value, catalog, ids);
                }
            }
            IslandIdentity::Block(_) => {}
        }
    }
}

/// Gives an island fresh identities. References to them within the island, and
/// repetitions of its block's identity, follow.
fn rekey_island(
    attrs: &mut AttributeMap,
    island: &IslandSpec,
    catalog: &ComponentCatalog,
    block: Option<&str>,
) {
    let mut fresh = declared_uids(attrs, island, catalog)
        .into_iter()
        .map(|id| (id, new_uid()))
        .collect::<BTreeMap<_, _>>();
    if let Some(block) = block {
        fresh.extend(
            repeated_block_ids(attrs, island).map(|id| (id.to_string(), block.to_string())),
        );
    }
    replace_ids(attrs, &fresh);
    rekey_named_nodes(attrs, island, catalog);
}

/// Standard documents may name their nodes freely, such as `widget-1`. These
/// names are replaced in place only: an equal string elsewhere may be content.
fn rekey_named_nodes(attrs: &mut AttributeMap, island: &IslandSpec, catalog: &ComponentCatalog) {
    fn visit(value: &mut Value, catalog: &ComponentCatalog) {
        match value {
            Value::Array(nodes) => {
                for node in nodes {
                    visit(node, catalog);
                }
            }
            Value::Object(node) => {
                if let Some(Value::String(id)) = node.get_mut("id")
                    && uuid::Uuid::parse_str(id).is_err()
                {
                    *id = new_uid();
                }
                if let Some(island) = node
                    .get("kind")
                    .and_then(Value::as_str)
                    .and_then(|kind| catalog.island(kind))
                    && let Some(Value::Object(attrs)) = node.get_mut("attrs")
                {
                    rekey_named_nodes(attrs, island, catalog);
                }
                if let Some(content) = node.get_mut("content") {
                    visit(content, catalog);
                }
            }
            _ => {}
        }
    }
    for identity in &island.identities {
        if let IslandIdentity::Nodes(path) = identity {
            path.for_each_mut(attrs, &mut |value| visit(value, catalog));
        }
    }
}

fn replace_ids(attrs: &mut AttributeMap, fresh: &BTreeMap<String, String>) {
    if !fresh.is_empty() {
        for value in attrs.values_mut() {
            replace_id(value, fresh);
        }
    }
}

fn replace_id(value: &mut Value, fresh: &BTreeMap<String, String>) {
    match value {
        Value::String(id) => {
            if let Some(fresh) = fresh.get(id) {
                *id = fresh.clone();
            }
        }
        Value::Array(values) => {
            for value in values {
                replace_id(value, fresh);
            }
        }
        Value::Object(values) => {
            for value in values.values_mut() {
                replace_id(value, fresh);
            }
        }
        _ => {}
    }
}

/// Where the island repeats the identity of its own block.
fn repeated_block_ids<'a>(
    attrs: &'a AttributeMap,
    island: &IslandSpec,
) -> impl Iterator<Item = &'a str> {
    island
        .identities
        .iter()
        .filter_map(|identity| match identity {
            IslandIdentity::Block(path) => Some(path.values(attrs)),
            _ => None,
        })
        .flatten()
        .filter_map(uuid_string)
        .collect::<Vec<_>>()
        .into_iter()
}

/// Every identity in an island's attributes, for noticing changes to them.
pub(super) fn island_identities(
    attrs: &AttributeMap,
    island: &IslandSpec,
    catalog: &ComponentCatalog,
) -> BTreeSet<String> {
    let mut ids = declared_uids(attrs, island, catalog);
    ids.extend(repeated_block_ids(attrs, island).map(str::to_string));
    ids
}

/// A new block as described by an insert entry, with identities of its own.
pub(crate) fn inserted_block(
    spec: &ComponentSpec,
    insert: &BlockInsert,
    catalog: &ComponentCatalog,
) -> ComponentNode {
    let mut content = ComponentNode::new(spec.id.clone());
    content.attrs = spec.default_attributes();
    content.attrs.extend(insert.attrs.clone());
    let mut block = super::model::block_node(content);
    if !insert.children.is_empty() {
        block.content.push(ComponentNode::container(
            "block_children",
            None,
            insert.children.clone(),
        ));
    }
    rekey_in(&mut block, catalog);
    let mut doc = super::model::document(vec![block]);
    // A container inserted with fewer parts than it needs gets empty ones.
    super::containers::complete(&mut doc.root, catalog);
    doc.root.content.remove(0).content.remove(0)
}

/// [`rekey_in`] for documents with built-in kinds only.
pub fn rekey(node: &mut ComponentNode) {
    rekey_in(node, &BUILT_IN);
}

/// A copied subtree receives fresh block/row IDs and all island-owned identities.
pub fn rekey_in(node: &mut ComponentNode, catalog: &ComponentCatalog) {
    fn visit(node: &mut ComponentNode, block: Option<&str>, catalog: &ComponentCatalog) {
        if node.id.is_some() || matches!(node.kind.0.as_str(), "block" | "table_row") {
            node.id = Some(NodeId::new(new_uid()));
        }
        if let Some(island) = catalog.island(&node.kind.0) {
            rekey_island(&mut node.attrs, island, catalog, block);
        }
        let block = (node.kind.0 == "block")
            .then(|| node.id.as_ref().map(|id| id.0.clone()))
            .flatten();
        for child in &mut node.content {
            visit(child, block.as_deref(), catalog);
        }
    }
    visit(node, None, catalog);
}

/// [`repairs_in`] for documents with built-in kinds only.
pub fn repairs(
    doc: &ComponentDocumentV2,
    existing_islands: &BTreeMap<String, AttributeMap>,
) -> Vec<Op> {
    repairs_in(doc, existing_islands, &BUILT_IN)
}

/// Returns invertible repairs. Existing islands claim their owned IDs before newly inserted copies.
pub fn repairs_in(
    doc: &ComponentDocumentV2,
    existing_islands: &BTreeMap<String, AttributeMap>,
    catalog: &ComponentCatalog,
) -> Vec<Op> {
    fn ids(
        node: &ComponentNode,
        path: &mut Vec<usize>,
        seen: &mut BTreeSet<String>,
        ops: &mut Vec<Op>,
    ) {
        if node.id.is_some() || matches!(node.kind.0.as_str(), "block" | "table_row") {
            let required_uuid = matches!(node.kind.0.as_str(), "block" | "table_row");
            let valid = node.id.as_ref().is_some_and(|id| {
                !id.0.trim().is_empty()
                    && (!required_uuid || uuid::Uuid::parse_str(&id.0).is_ok())
                    && seen.insert(id.0.clone())
            });
            if !valid {
                let id = new_uid();
                seen.insert(id.clone());
                ops.push(Op::SetNodeId {
                    path: path.clone(),
                    before: node.id.clone(),
                    after: Some(NodeId::new(id)),
                });
            }
        }
        for (i, child) in node.content.iter().enumerate() {
            path.push(i);
            ids(child, path, seen, ops);
            path.pop();
        }
    }
    let mut ops = Vec::new();
    ids(&doc.root, &mut Vec::new(), &mut BTreeSet::new(), &mut ops);
    let repaired = ops
        .iter()
        .filter_map(|op| {
            if let Op::SetNodeId {
                path,
                after: Some(id),
                ..
            } = op
            {
                Some((path.clone(), id.0.clone()))
            } else {
                None
            }
        })
        .collect::<BTreeMap<_, _>>();
    fn collect_islands(
        node: &ComponentNode,
        path: &mut Vec<usize>,
        repaired: &BTreeMap<Vec<usize>, String>,
        catalog: &ComponentCatalog,
        islands: &mut Vec<(String, ComponentNode)>,
    ) {
        if node.kind.0 == "block"
            && let Some(uid) = repaired
                .get(path)
                .cloned()
                .or_else(|| node.id.as_ref().map(|id| id.0.clone()))
            && let Some(content) = node.content.first()
            && catalog.island(&content.kind.0).is_some()
        {
            islands.push((uid, content.clone()));
        }
        for (i, child) in node.content.iter().enumerate() {
            path.push(i);
            collect_islands(child, path, repaired, catalog, islands);
            path.pop();
        }
    }
    let mut islands = Vec::new();
    collect_islands(&doc.root, &mut Vec::new(), &repaired, catalog, &mut islands);
    islands.sort_by_key(|(uid, content)| {
        !existing_islands
            .get(uid)
            .is_some_and(|attrs| attrs == &content.attrs)
    });
    let mut claimed = BTreeSet::new();
    for (uid, content) in islands {
        let Some(island) = catalog.island(&content.kind.0) else {
            continue;
        };
        let mut after = content.clone();
        let owned = declared_uids(&content.attrs, island, catalog);
        if !owned.is_disjoint(&claimed) {
            rekey_island(&mut after.attrs, island, catalog, Some(&uid));
            claimed.extend(declared_uids(&after.attrs, island, catalog));
        } else {
            claimed.extend(owned);
            let moved = repeated_block_ids(&content.attrs, island)
                .filter(|id| *id != uid)
                .map(|id| (id.to_string(), uid.clone()))
                .collect();
            replace_ids(&mut after.attrs, &moved);
        }
        if after != content {
            ops.push(Op::SetContent {
                uid,
                before: content,
                after,
            });
        }
    }
    ops
}

/// [`prepare_insertions_in`] for documents with built-in kinds only.
pub fn prepare_insertions(doc: &ComponentDocumentV2, ops: &mut [Op]) -> BTreeMap<String, String> {
    prepare_insertions_in(doc, ops, &BUILT_IN)
}

/// New subtrees are copies when their declared IDs are already owned by the
/// live document. Repair them before insertion, so a copy placed before its
/// source can never take the source's block or embedded graph identities.
pub fn prepare_insertions_in(
    doc: &ComponentDocumentV2,
    ops: &mut [Op],
    catalog: &ComponentCatalog,
) -> BTreeMap<String, String> {
    if !ops.iter().any(|op| matches!(op, Op::InsertBlocks { .. })) {
        return BTreeMap::new();
    }
    fn ids(node: &ComponentNode, seen: &mut BTreeSet<String>) {
        if let Some(id) = &node.id {
            seen.insert(id.0.clone());
        }
        for child in &node.content {
            ids(child, seen);
        }
    }
    let mut seen = BTreeSet::new();
    ids(&doc.root, &mut seen);
    let mut removed = BTreeSet::new();
    let mut retained = BTreeSet::new();
    for op in ops.iter() {
        match op {
            Op::RemoveBlocks { blocks, .. } => {
                for block in blocks {
                    ids(block, &mut removed);
                }
            }
            Op::SetContent { before, after, .. } => {
                ids(before, &mut removed);
                ids(after, &mut retained);
            }
            Op::SetChildren { before, after, .. } => {
                if let Some(before) = before {
                    ids(before, &mut removed);
                }
                if let Some(after) = after {
                    ids(after, &mut retained);
                }
            }
            _ => {}
        }
    }
    seen.retain(|id| !removed.contains(id));
    seen.extend(retained);
    fn collision(
        node: &ComponentNode,
        seen: &BTreeSet<String>,
        local: &mut BTreeSet<String>,
    ) -> bool {
        let here = node
            .id
            .as_ref()
            .is_some_and(|id| seen.contains(&id.0) || !local.insert(id.0.clone()));
        here || node
            .content
            .iter()
            .any(|child| collision(child, seen, local))
    }
    fn mapping(
        before: &ComponentNode,
        after: &ComponentNode,
        result: &mut BTreeMap<String, String>,
    ) {
        if let (Some(before), Some(after)) = (&before.id, &after.id) {
            result.insert(before.0.clone(), after.0.clone());
        }
        for (before, after) in before.content.iter().zip(&after.content) {
            mapping(before, after, result);
        }
    }
    let mut remap = BTreeMap::new();
    for op in ops {
        if let Op::InsertBlocks { blocks, .. } = op {
            for block in blocks {
                if collision(block, &seen, &mut BTreeSet::new()) {
                    let before = block.clone();
                    rekey_in(block, catalog);
                    mapping(&before, block, &mut remap);
                }
                ids(block, &mut seen);
            }
        }
    }
    remap
}
