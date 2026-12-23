//! Blocks that arrange other blocks, such as columns and tabs.
//!
//! A container is a block without content of its own. Its children are its
//! parts, and the children of a part are ordinary blocks. What follows from
//! that lives here: which arrangements are valid, how others are repaired
//! without dropping content, and where the borders are that text, carets and
//! deletions do not cross.
use super::{
    EditorEngine, Op, model,
    selection::{EditorSelection, Uid},
};
use std::collections::BTreeSet;

use crate::{
    ComponentCatalog, ComponentDocumentV2, ComponentNode, ContainerLayout, ContainerSpec,
    ValidationIssue,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    /// A part outside its container.
    StrayPart,
    /// A child of a container that is not one of its parts.
    NotAPart,
    /// A container inside another one of its kind.
    Nested,
    TooFewParts,
    TooManyParts,
    EmptyPart,
}

struct Found {
    problem: Problem,
    parent: Option<Uid>,
    index: usize,
}

pub(crate) fn kind(block: &ComponentNode) -> &str {
    block
        .content
        .first()
        .map(|content| content.kind.0.as_str())
        .unwrap_or_default()
}

pub(crate) fn child_blocks(block: &ComponentNode) -> &[ComponentNode] {
    block
        .content
        .iter()
        .find(|node| node.kind.0 == "block_children")
        .map(|group| group.content.as_slice())
        .unwrap_or_default()
}

/// Visits every problem in reading order until `report` returns false.
fn inspect(
    root: &ComponentNode,
    catalog: &ComponentCatalog,
    report: &mut dyn FnMut(Found, &str) -> bool,
) {
    struct Walk<'a> {
        catalog: &'a ComponentCatalog,
        report: &'a mut dyn FnMut(Found, &str) -> bool,
    }
    impl Walk<'_> {
        fn blocks(
            &mut self,
            owner: &ComponentNode,
            container: Option<&ContainerSpec>,
            around: &mut Vec<String>,
            path: &str,
        ) -> bool {
            let Some(group) = owner
                .content
                .iter()
                .position(|node| node.kind.0 == "block_children")
            else {
                return true;
            };
            let parent = (owner.kind.0 == "block")
                .then(|| owner.id.as_ref().map(|id| id.0.clone()))
                .flatten();
            for (index, block) in owner.content[group].content.iter().enumerate() {
                let kind = kind(block);
                let path = format!("{path}.content[{group}].content[{index}]");
                let own = self.catalog.container(kind);
                let mut check = |failed: bool, problem| {
                    !failed
                        || (self.report)(
                            Found {
                                problem,
                                parent: parent.clone(),
                                index,
                            },
                            &path,
                        )
                };
                let is_part = self.catalog.is_part(kind);
                let blocks = child_blocks(block);
                let sound = match container {
                    Some(container) => check(container.part.0 != kind, Problem::NotAPart),
                    None => check(is_part, Problem::StrayPart),
                } && check(is_part && blocks.is_empty(), Problem::EmptyPart)
                    && check(
                        own.is_some() && around.iter().any(|outer| outer == kind),
                        Problem::Nested,
                    )
                    && check(
                        own.is_some_and(|own| blocks.len() < own.min),
                        Problem::TooFewParts,
                    )
                    && check(
                        own.is_some_and(|own| blocks.len() > own.max),
                        Problem::TooManyParts,
                    );
                if !sound {
                    return false;
                }
                if own.is_some() {
                    around.push(kind.to_owned());
                }
                let go_on = self.blocks(block, own, around, &path);
                if own.is_some() {
                    around.pop();
                }
                if !go_on {
                    return false;
                }
            }
            true
        }
    }
    Walk { catalog, report }.blocks(root, None, &mut Vec::new(), "$.root");
}

pub(crate) fn issues(root: &ComponentNode, catalog: &ComponentCatalog) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if catalog.has_containers() {
        inspect(root, catalog, &mut |found, path| {
            issues.push(ValidationIssue {
                code: "invalid_container",
                path: path.into(),
                message: match found.problem {
                    Problem::StrayPart => "this part is outside its container",
                    Problem::NotAPart => "this block is not a part of the container around it",
                    Problem::Nested => "this container is inside another one of its kind",
                    Problem::TooFewParts => "this container has too few parts",
                    Problem::TooManyParts => "this container has too many parts",
                    Problem::EmptyPart => "this part holds no block",
                }
                .into(),
            });
            true
        });
    }
    issues
}

/// The operations that make every arrangement valid. All content stays, in
/// reading order; the label of a tab that dissolves becomes a heading.
pub(crate) fn repairs(doc: &ComponentDocumentV2, catalog: &ComponentCatalog) -> Vec<Op> {
    fn first(doc: &ComponentDocumentV2, catalog: &ComponentCatalog) -> Option<Found> {
        let mut first = None;
        inspect(&doc.root, catalog, &mut |found, _| {
            first = Some(found);
            false
        });
        first
    }
    let mut ops = Vec::new();
    if !catalog.has_containers() {
        return ops;
    }
    let Some(mut found) = first(doc, catalog) else {
        return ops;
    };
    let mut doc = doc.clone();
    loop {
        let Some(repair) = repair(&doc, &found, catalog) else {
            return ops;
        };
        for op in repair {
            if op.apply(&mut doc).is_err() {
                return ops;
            }
            ops.push(op);
        }
        match first(&doc, catalog) {
            Some(next) => found = next,
            None => return ops,
        }
    }
}

fn repair(doc: &ComponentDocumentV2, found: &Found, catalog: &ComponentCatalog) -> Option<Vec<Op>> {
    let parent = &found.parent;
    let index = found.index;
    let siblings = model::children(doc, parent.as_deref())?;
    let block = siblings.get(index)?;
    Some(match found.problem {
        Problem::StrayPart | Problem::Nested | Problem::TooFewParts => {
            dissolve_ops(parent, index, block, catalog)
        }
        Problem::NotAPart => {
            let part = &catalog
                .container(kind(model::block(doc, parent.as_deref()?)?))?
                .part;
            let run = siblings[index..]
                .iter()
                .take_while(|sibling| kind(sibling) != part.0)
                .cloned()
                .collect::<Vec<_>>();
            replace_ops(
                parent,
                index,
                run.clone(),
                vec![new_part(catalog, &part.0, run)],
            )
        }
        Problem::TooManyParts => {
            let container = catalog.container(kind(block))?;
            let parts = child_blocks(block);
            let uid = block.id.as_ref()?.0.clone();
            let kept = parts.get(container.max - 1)?;
            vec![
                Op::RemoveBlocks {
                    parent: Some(uid),
                    index: container.max,
                    blocks: parts[container.max..].to_vec(),
                },
                Op::InsertBlocks {
                    parent: Some(kept.id.as_ref()?.0.clone()),
                    index: child_blocks(kept).len(),
                    blocks: parts[container.max..]
                        .iter()
                        .flat_map(|part| content_of(part, catalog))
                        .collect(),
                },
            ]
        }
        Problem::EmptyPart => vec![Op::InsertBlocks {
            parent: Some(block.id.as_ref()?.0.clone()),
            index: 0,
            blocks: vec![model::paragraph()],
        }],
    })
}

fn replace_ops(
    parent: &Option<Uid>,
    index: usize,
    before: Vec<ComponentNode>,
    after: Vec<ComponentNode>,
) -> Vec<Op> {
    let mut ops = vec![Op::RemoveBlocks {
        parent: parent.clone(),
        index,
        blocks: before,
    }];
    if !after.is_empty() {
        ops.push(Op::InsertBlocks {
            parent: parent.clone(),
            index,
            blocks: after,
        });
    }
    ops
}

/// Replaces a container or part with the blocks it holds.
pub(crate) fn dissolve_ops(
    parent: &Option<Uid>,
    index: usize,
    block: &ComponentNode,
    catalog: &ComponentCatalog,
) -> Vec<Op> {
    replace_ops(
        parent,
        index,
        vec![block.clone()],
        content_of(block, catalog),
    )
}

/// The ordinary blocks a container or part holds, in reading order.
pub(crate) fn content_of(block: &ComponentNode, catalog: &ComponentCatalog) -> Vec<ComponentNode> {
    if catalog.container(kind(block)).is_some() {
        return child_blocks(block)
            .iter()
            .flat_map(|part| content_of(part, catalog))
            .collect();
    }
    if !catalog.is_part(kind(block)) {
        return vec![block.clone()];
    }
    label(block)
        .filter(|label| !is_untouched(label, block, catalog))
        .map(|label| heading(label, catalog))
        .into_iter()
        .chain(child_blocks(block).iter().cloned())
        .collect()
}

/// The name of a new tab. Tabs are numbered, so that they can be told apart.
pub(crate) fn numbered_label(number: usize) -> String {
    format!("Tab {number}")
}

/// Whether nobody named a tab, so that its label says nothing. Labels are
/// trimmed before.
fn is_untouched(label: &str, part: &ComponentNode, catalog: &ComponentCatalog) -> bool {
    let number = label.strip_prefix("Tab ");
    label == "Tab"
        || number.is_some_and(|number| {
            !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit())
        })
        || catalog
            .spec_by_id(kind(part))
            .and_then(|spec| {
                let labels = spec
                    .attributes
                    .get(ContainerLayout::Tabs.part_attribute())?;
                labels.default.as_ref()?.as_str()
            })
            .is_some_and(|default| default.trim() == label)
}

/// The label of a tab.
pub(crate) fn label(part: &ComponentNode) -> Option<&str> {
    part.content
        .first()?
        .attrs
        .get(ContainerLayout::Tabs.part_attribute())?
        .as_str()
        .map(str::trim)
        .filter(|label| !label.is_empty())
}

fn heading(label: &str, catalog: &ComponentCatalog) -> ComponentNode {
    let mut node = if catalog.spec_by_id("heading").is_some() {
        let mut node = ComponentNode::new("heading");
        node.attrs.insert("level".into(), 3.into());
        node
    } else {
        ComponentNode::new("paragraph")
    };
    node.content = vec![ComponentNode::text(label)];
    model::block_node(node)
}

/// A part with the given blocks, or an empty paragraph.
pub(crate) fn new_part(
    catalog: &ComponentCatalog,
    kind: &str,
    mut blocks: Vec<ComponentNode>,
) -> ComponentNode {
    if blocks.is_empty() {
        blocks.push(model::paragraph());
    }
    let mut content = ComponentNode::new(kind);
    if let Some(spec) = catalog.spec_by_id(kind) {
        content.attrs = spec.default_attributes();
    }
    let mut block = model::block_node(content);
    block
        .content
        .push(ComponentNode::container("block_children", None, blocks));
    block
}

/// Gives the containers in new blocks the parts and paragraphs they lack.
pub(crate) fn complete(node: &mut ComponentNode, catalog: &ComponentCatalog) {
    if node.kind.0 == "block" {
        let wanted = catalog.container(kind(node)).cloned();
        let is_part = catalog.is_part(kind(node));
        if (wanted.is_some() || is_part)
            && !node
                .content
                .iter()
                .any(|child| child.kind.0 == "block_children")
        {
            node.content
                .push(ComponentNode::container("block_children", None, Vec::new()));
        }
        if let Some(group) = node.content.get_mut(1) {
            if let Some(container) = &wanted {
                while group.content.len() < container.min {
                    group
                        .content
                        .push(new_part(catalog, &container.part.0, Vec::new()));
                }
            } else if is_part && group.content.is_empty() {
                group.content.push(model::paragraph());
            }
        }
    }
    for child in &mut node.content {
        complete(child, catalog);
    }
}

/// Replaces containers at any depth with what they hold, for places without
/// arrangements.
pub(crate) fn flatten(
    blocks: Vec<ComponentNode>,
    catalog: &ComponentCatalog,
) -> Vec<ComponentNode> {
    blocks
        .into_iter()
        .flat_map(|mut block| {
            if catalog.container(kind(&block)).is_some() || catalog.is_part(kind(&block)) {
                return flatten(content_of(&block, catalog), catalog);
            }
            for group in &mut block.content {
                if group.kind.0 == "block_children" {
                    group.content = flatten(std::mem::take(&mut group.content), catalog);
                }
            }
            vec![block]
        })
        .collect()
}

/// Whether a container has as many parts as it can.
pub(crate) fn is_full(engine: &EditorEngine, container: &str) -> bool {
    engine
        .container(container)
        .zip(engine.block(container))
        .is_some_and(|(spec, block)| child_blocks(block).len() >= spec.max)
}

impl EditorEngine {
    /// Whether a block arranges other blocks and so has no caret of its own.
    pub(crate) fn is_structural(&self, uid: &str) -> bool {
        self.content(uid).is_some_and(|content| {
            let catalog = &self.schema.catalog;
            catalog.container(&content.kind.0).is_some() || catalog.is_part(&content.kind.0)
        })
    }

    pub fn is_part(&self, uid: &str) -> bool {
        self.content(uid)
            .is_some_and(|content| self.schema.catalog.is_part(&content.kind.0))
    }

    pub fn container(&self, uid: &str) -> Option<&ContainerSpec> {
        self.schema.catalog.container(&self.content(uid)?.kind.0)
    }

    pub(crate) fn ancestors<'a>(&'a self, uid: &str) -> impl Iterator<Item = Uid> + 'a {
        std::iter::successors(self.parent(uid), |uid| self.parent(uid))
    }

    pub(crate) fn parent(&self, uid: &str) -> Option<Uid> {
        self.location(uid)?.0
    }

    /// The innermost part around a block. Two blocks without a border between
    /// them have the same one, or none.
    pub fn part_around(&self, uid: &str) -> Option<Uid> {
        self.ancestors(uid).find(|uid| self.is_part(uid))
    }

    /// The parent a block is nested in, unless that is a part, which its
    /// blocks do not leave by unnesting.
    pub(crate) fn nested_in(&self, uid: &str) -> Option<Uid> {
        self.parent(uid)
            .filter(|parent| !self.is_structural(parent))
    }

    /// `uid`, or the container around it that is on the same side of every
    /// border as `beside`. `None` if `uid` is outside the part `beside` is in.
    pub(crate) fn across_border(&self, uid: &str, beside: &str) -> Option<Uid> {
        let part = self.part_around(beside);
        let mut at = uid.to_owned();
        loop {
            if self.is_part(&at) {
                at = self.parent(&at)?;
                continue;
            }
            let around = self.part_around(&at);
            if around == part {
                return Some(at);
            }
            at = around?;
        }
    }

    /// The part a container of tabs shows; it is view state, not content.
    pub fn active_part(&self, container: &str) -> Option<Uid> {
        if self.container(container)?.layout != ContainerLayout::Tabs {
            return None;
        }
        let parts = child_blocks(self.block(container)?);
        self.active_parts
            .get(container)
            .filter(|active| {
                parts
                    .iter()
                    .any(|part| part.id.as_ref().is_some_and(|id| &id.0 == *active))
            })
            .cloned()
            .or_else(|| Some(parts.first()?.id.as_ref()?.0.clone()))
    }

    /// The widths of a container's columns in percent, adding up to 100.
    /// Columns without a width share what the others leave. If that is too little,
    /// as for a column added to a full row, they get the average of the others.
    pub fn column_shares(&self, container: &str) -> Vec<f64> {
        let Some(block) = self.block(container) else {
            return Vec::new();
        };
        let widths = child_blocks(block)
            .iter()
            .map(|part| {
                part.content
                    .first()?
                    .attrs
                    .get(ContainerLayout::Columns.part_attribute())?
                    .as_f64()
                    .filter(|width| width.is_finite() && *width > 0.)
            })
            .collect::<Vec<_>>();
        let given = widths.iter().flatten().copied().collect::<Vec<_>>();
        let sum = given.iter().sum::<f64>();
        let open = widths.len() - given.len();
        let left = (100. - sum) / open.max(1) as f64;
        let rest = if given.is_empty() || left >= super::ui_state::MIN_SHARE {
            left
        } else {
            sum / given.len() as f64
        };
        let widths = widths
            .iter()
            .map(|width| width.unwrap_or(rest))
            .collect::<Vec<_>>();
        let sum = widths.iter().sum::<f64>();
        widths.iter().map(|width| width / sum * 100.).collect()
    }

    pub fn column_share(&self, container: &str, column: &str) -> Option<f64> {
        let (_, index) = self.location(column)?;
        self.column_shares(container).get(index).copied()
    }

    /// Whether a block's children are not shown: in a collapsed toggle or in a
    /// tab other than the active one.
    pub fn hides_children(&self, uid: &str) -> bool {
        self.is_collapsed(uid)
            || self.is_part(uid)
                && self
                    .parent(uid)
                    .and_then(|container| self.active_part(&container))
                    .is_some_and(|active| active != uid)
    }

    pub(crate) fn is_visible(&self, uid: &str) -> bool {
        !self.ancestors(uid).any(|uid| self.hides_children(&uid))
    }

    /// Makes the tabs around a block active. Returns the parts that changed.
    pub(crate) fn show_tabs_around(&mut self, uid: &str) -> Vec<Uid> {
        let hidden = std::iter::once(uid.to_owned())
            .chain(self.ancestors(uid))
            .filter(|uid| self.is_part(uid) && self.hides_children(uid))
            .collect::<Vec<_>>();
        let mut changed = Vec::new();
        for part in hidden {
            if let Some(container) = self.parent(&part) {
                changed.extend(self.active_part(&container));
                changed.push(part.clone());
                changed.push(container.clone());
                self.active_parts.insert(container, part);
            }
        }
        changed
    }

    /// Whether a new block of this kind can be inserted beside the selected one.
    pub(crate) fn can_insert(&self, kind: &str) -> bool {
        if self.schema.catalog.container(kind).is_none() {
            return !self.schema.catalog.is_part(kind);
        }
        let selected = super::commands::blocks::current_uid(self);
        !selected
            .iter()
            .flat_map(|uid| self.ancestors(uid))
            .any(|uid| {
                self.content(&uid)
                    .is_some_and(|content| content.kind.0 == kind)
            })
    }

    /// Whether `block` may become a child of `parent`.
    pub(crate) fn can_hold(&self, parent: Option<&str>, block: &ComponentNode) -> bool {
        fn kinds<'a>(
            block: &'a ComponentNode,
            catalog: &ComponentCatalog,
            found: &mut Vec<&'a str>,
        ) {
            if catalog.container(kind(block)).is_some() {
                found.push(kind(block));
            }
            for child in child_blocks(block) {
                kinds(child, catalog, found);
            }
        }
        let catalog = &self.schema.catalog;
        let part = parent
            .and_then(|parent| self.container(parent))
            .map(|container| container.part.0.as_str());
        match part {
            Some(part) if part != kind(block) => return false,
            None if catalog.is_part(kind(block)) => return false,
            _ => {}
        }
        let mut inside = Vec::new();
        kinds(block, catalog, &mut inside);
        inside.is_empty()
            || !parent
                .map(str::to_owned)
                .into_iter()
                .chain(parent.into_iter().flat_map(|uid| self.ancestors(uid)))
                .any(|uid| {
                    self.content(&uid)
                        .is_some_and(|content| inside.contains(&content.kind.0.as_str()))
                })
    }

    /// The blocks between and including two blocks, in reading order. A
    /// container belongs to them only if everything in it does, and then with
    /// its parts. So deleting what a selection passed over empties a column
    /// rather than removing it. A container or part at either end stands for
    /// all it holds. What hidden tabs hold belongs only to their whole
    /// container, and that only to a selection which ends outside of it or at
    /// the container itself: nobody sees that it would be selected.
    pub fn blocks_between(&self, anchor: &str, head: &str) -> Vec<Uid> {
        let order = &self.index.order;
        let position = |uid: &str| order.iter().position(|other| other == uid);
        let (Some(a), Some(b)) = (position(anchor), position(head)) else {
            return Vec::new();
        };
        let end_of = |at: usize| {
            if self.is_structural(&order[at]) {
                self.last_within(at)
            } else {
                at
            }
        };
        let start = a.min(b);
        let end = end_of(a).max(end_of(b));
        let ends = [anchor, head]
            .into_iter()
            .filter(|uid| self.is_part(uid))
            .filter_map(|uid| self.parent(uid))
            .collect::<Vec<_>>();
        // A hidden tab counts if it is selected itself or holds both ends.
        let passed_over = |at: usize| {
            let holds = |end: usize| (at..=self.last_within(at)).contains(&end);
            self.is_part(&order[at])
                && self.hides_children(&order[at])
                && at != a
                && at != b
                && !(holds(a) && holds(b))
        };
        // Tabs the selection ends in, with others hidden.
        let ends_inside = [a, b]
            .into_iter()
            .flat_map(|end| self.ancestors(&order[end]))
            .filter(|uid| {
                self.active_part(uid).is_some()
                    && self
                        .block(uid)
                        .is_some_and(|tabs| child_blocks(tabs).len() > 1)
            })
            .filter_map(|uid| position(&uid))
            .filter(|at| *at != a && *at != b)
            .collect::<Vec<_>>();
        let mut whole = BTreeSet::new();
        let mut found = Vec::new();
        let hidden_around = self
            .ancestors(&order[start])
            .filter_map(|uid| position(&uid))
            .filter(|at| passed_over(*at))
            .last();
        let mut at = hidden_around.map_or(start, |part| self.last_within(part) + 1);
        while at <= end {
            let uid = &order[at];
            let last = if self.is_structural(uid) {
                self.last_within(at)
            } else {
                at
            };
            let in_whole = self
                .parent(uid)
                .is_some_and(|parent| whole.contains(&parent));
            if !in_whole && passed_over(at) {
                at = last + 1;
                continue;
            }
            let included = !self.is_structural(uid)
                || last <= end
                    && !ends_inside.iter().any(|tabs| (at..=last).contains(tabs))
                    && (!self.is_part(uid)
                        || in_whole
                        || self
                            .parent(uid)
                            .is_some_and(|parent| ends.contains(&parent)));
            if included {
                if self.is_structural(uid) {
                    whole.insert(uid.clone());
                }
                found.push(uid.clone());
            }
            at += 1;
        }
        found
    }

    /// The end of a selection of all blocks up to the last one, `last`, in a
    /// part or in the document: the container that ends with it, if there is one.
    pub(crate) fn whole_end(&self, last: &str, part: Option<&str>) -> Uid {
        self.ancestors(last)
            .take_while(|uid| Some(uid.as_str()) != part)
            .filter(|uid| self.container(uid).is_some())
            .last()
            .unwrap_or_else(|| last.into())
    }

    /// The tabs around the selection, or the selected tabs themselves.
    pub(crate) fn tabs_at_selection(&self) -> Option<Uid> {
        let current = super::commands::blocks::current_uid(self)?;
        std::iter::once(current.clone())
            .chain(self.ancestors(&current))
            .find(|uid| self.active_part(uid).is_some())
    }

    /// Notes which tab is open wherever nobody chose one, so that it stays
    /// open when others are put before it.
    pub(crate) fn keep_open_tabs(&mut self) {
        if !self.schema.catalog.has_containers() {
            return;
        }
        self.active_parts = self
            .index
            .order
            .iter()
            .filter_map(|uid| Some((uid.clone(), self.active_part(uid)?)))
            .collect();
    }

    /// The position in reading order of the last block inside the one at `at`.
    fn last_within(&self, at: usize) -> usize {
        let order = &self.index.order;
        let Some(path) = self.index.paths.get(&order[at]) else {
            return at;
        };
        order[at + 1..]
            .iter()
            .position(|uid| {
                !self
                    .index
                    .paths
                    .get(uid)
                    .is_some_and(|other| other.starts_with(path))
            })
            .map_or(order.len() - 1, |offset| at + offset)
    }

    /// The block that is selected next when a block selection moves. It enters
    /// no container from outside, but goes from one part to the next.
    pub(crate) fn next_selectable(&self, uid: &str, forward: bool) -> Option<Uid> {
        let order = &self.index.order;
        let at = order.iter().position(|other| other == uid)?;
        if forward {
            let from = if self.is_structural(uid) {
                self.last_within(at)
            } else {
                at
            };
            return order[from + 1..]
                .iter()
                .find(|uid| !self.is_part(uid) && self.is_shown(uid))
                .cloned();
        }
        let ancestors = self.ancestors(uid).collect::<Vec<_>>();
        order[..at]
            .iter()
            .rev()
            .filter(|uid| !self.is_part(uid) && self.is_shown(uid))
            .find(|uid| self.container(uid).is_none() || !ancestors.contains(uid))
            .map(|previous| {
                // Coming from outside, a container is selected as a whole.
                self.ancestors(previous)
                    .filter(|uid| self.container(uid).is_some() && !ancestors.contains(uid))
                    .last()
                    .unwrap_or_else(|| previous.clone())
            })
    }

    /// Whether a block is in the active one of the tabs around it.
    pub(crate) fn is_shown(&self, uid: &str) -> bool {
        !self
            .ancestors(uid)
            .any(|uid| self.is_part(&uid) && self.hides_children(&uid))
    }

    /// A text selection cannot cross a border; it selects the blocks instead.
    pub(crate) fn respect_borders(&self, selection: EditorSelection) -> EditorSelection {
        let EditorSelection::Text(range) = &selection else {
            return selection;
        };
        if range.anchor.container == range.head.container || !self.schema.catalog.has_containers() {
            return selection;
        }
        let (Some(anchor), Some(head)) = (
            self.container_owner(&range.anchor.container),
            self.container_owner(&range.head.container),
        ) else {
            return selection;
        };
        if self.part_around(&anchor) == self.part_around(&head) {
            return selection;
        }
        EditorSelection::Blocks { anchor, head }
    }
}
