//! What names a node of a form for as long as it exists.
//!
//! A [`FieldPath`] says where something is, and that changes when items of a list are moved,
//! inserted or removed. Everything a form remembers is therefore kept under a [`NodeId`], which
//! names an item by its key. Paths are only used towards the outside.

use std::{collections::BTreeMap, rc::Rc};

use crate::{FieldPath, FormError, ListItemKey};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Named(Rc<str>),
    Item(ListItemKey),
}

/// Sorted so that a node comes directly before everything below it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NodeId(Rc<[Step]>);

impl NodeId {
    pub fn root() -> Self {
        Self(Rc::new([]))
    }

    pub fn child(&self, name: &str) -> Self {
        self.with(Step::Named(name.into()))
    }

    pub fn item(&self, key: ListItemKey) -> Self {
        self.with(Step::Item(key))
    }

    fn with(&self, step: Step) -> Self {
        Self(self.0.iter().cloned().chain([step]).collect())
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether this is `node` or lies below it.
    pub fn is_within(&self, node: &NodeId) -> bool {
        self.0.starts_with(&node.0)
    }

    /// The key of the item of `list` that this is or lies in.
    pub fn item_of(&self, list: &NodeId) -> Option<ListItemKey> {
        match self.0.strip_prefix(&*list.0)?.first()? {
            Step::Item(key) => Some(*key),
            Step::Named(_) => None,
        }
    }

    /// The lists this lies in, with the key of the item in each.
    pub fn enclosing_items(&self) -> impl Iterator<Item = (NodeId, ListItemKey)> {
        self.0
            .iter()
            .enumerate()
            .filter_map(|(depth, step)| match step {
                Step::Item(key) => Some((NodeId(self.0[..depth].into()), *key)),
                Step::Named(_) => None,
            })
    }
}

/// Where every node was at one time. A path from that time can be understood with it later, when
/// something else may be in its place.
pub(crate) struct Places {
    nodes: BTreeMap<FieldPath, NodeId>,
    /// The state of the form's lists this belongs to.
    pub version: u64,
}

/// An error together with the node it is about.
pub(crate) struct LocatedError {
    pub error: FormError,
    /// The nearest node and what the path of the error adds to the node's path.
    pub node: Option<(NodeId, String)>,
    /// The state of the form's lists when it was located.
    pub version: u64,
}

impl Places {
    pub fn new<'a>(nodes: impl Iterator<Item = (&'a FieldPath, &'a NodeId)>, version: u64) -> Self {
        let mut places = BTreeMap::new();
        for (path, id) in nodes {
            // Of two nodes with the same path, the outer one comes first.
            places.entry(path.clone()).or_insert_with(|| id.clone());
        }
        Self {
            nodes: places,
            version,
        }
    }

    pub fn locate(&self, error: FormError) -> LocatedError {
        let node = error.path.as_ref().and_then(|path| {
            path.and_above().find_map(|place| {
                let id = self.nodes.get(&place)?;
                let rest = path.as_str()[place.as_str().len()..].to_string();
                Some((id.clone(), rest))
            })
        });
        LocatedError {
            error,
            node,
            version: self.version,
        }
    }
}
