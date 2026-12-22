//! What the editor needs to know about blocks beyond their attributes: how
//! islands behave, and which slash menu entries insert a block. Built-in kinds
//! and those an application registers with
//! [`crate::EditorCatalog::register_block`] are described alike.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{AttributeMap, ComponentId, ComponentNode, component_spec::InsertSpec};

/// What a block is to the arrangement of the blocks inside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ContainerRole {
    /// Arranges its parts.
    Container(ContainerSpec),
    /// One part of a container, holding ordinary blocks.
    Part,
}

/// A block without content of its own that arranges parts side by side or as
/// tabs. The blocks in each part are edited in place. Their text never joins
/// with text outside the part.
///
/// A container never sits inside another one of its kind, at any depth. The
/// editor repairs documents that break this or the limits below, without
/// dropping content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ContainerSpec {
    pub layout: ContainerLayout,
    /// The kind of the parts, made with [`crate::ComponentSpec::part`].
    pub part: ComponentId,
    /// With fewer parts, the container dissolves into the blocks it holds.
    pub min: usize,
    pub max: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ContainerLayout {
    /// Side by side. The number attribute `width` of a part is its share of
    /// the width, relative to the others.
    Columns,
    /// One at a time. The string attribute `label` of a part names its tab.
    Tabs,
}

impl ContainerLayout {
    /// The attribute of a part this layout reads.
    pub fn part_attribute(self) -> &'static str {
        match self {
            Self::Columns => "width",
            Self::Tabs => "label",
        }
    }
}

impl ContainerSpec {
    /// Two to four columns.
    pub fn columns(part: impl Into<ComponentId>) -> Self {
        Self {
            layout: ContainerLayout::Columns,
            part: part.into(),
            min: 2,
            max: 4,
        }
    }

    /// One to twelve tabs.
    pub fn tabs(part: impl Into<ComponentId>) -> Self {
        Self {
            layout: ContainerLayout::Tabs,
            part: part.into(),
            min: 1,
            max: 12,
        }
    }

    pub fn limits(mut self, min: usize, max: usize) -> Self {
        self.min = min;
        self.max = max;
        self
    }
}

/// Editing behavior of an island: an atomic block drawn by the application.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct IslandSpec {
    /// Where the attributes hold identities. A copy of the island gets fresh
    /// ones. Nothing else is ever treated as an identity, so an attribute that
    /// is merely named `id` stays as it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub identities: Vec<IslandIdentity>,
    /// Leaves a new block selected, for islands with an editing surface of
    /// their own. Otherwise writing continues in the paragraph below.
    #[serde(default)]
    pub select_on_insert: bool,
}

impl IslandSpec {
    pub fn identity(mut self, identity: IslandIdentity) -> Self {
        self.identities.push(identity);
        self
    }

    pub fn select_on_insert(mut self) -> Self {
        self.select_on_insert = true;
        self
    }
}

/// A slash menu entry that inserts a block with given attributes and children.
/// One kind can offer several.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BlockInsert {
    /// Distinguishes the entries of one kind, also among recently used ones.
    pub id: String,
    pub entry: InsertSpec,
    /// Initial attributes, in addition to the defaults of the kind.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub attrs: AttributeMap,
    /// Blocks the new block starts with, if its kind takes children.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ComponentNode>,
}

impl BlockInsert {
    /// Identities in the attributes and children are replaced on every
    /// insertion. Child blocks need none.
    pub fn new(id: impl Into<String>, entry: InsertSpec) -> Self {
        Self {
            id: id.into(),
            entry,
            attrs: Map::new(),
            children: Vec::new(),
        }
    }

    pub fn attributes(mut self, attrs: AttributeMap) -> Self {
        self.attrs = attrs;
        self
    }

    pub fn children(mut self, children: Vec<ComponentNode>) -> Self {
        self.children = children;
        self
    }
}

/// An identity in an island's attributes. Identities are UUID strings; other
/// values at these paths are left alone. When one is replaced, every string in
/// the island's attributes that equals it follows, so references stay intact.
/// Object keys are not rewritten.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(tag = "type", content = "path", rename_all = "snake_case")]
pub enum IslandIdentity {
    /// Something the island owns.
    Owned(AttributePath),
    /// The identity of the island's own block, repeated in its attributes. It
    /// always follows the block.
    Block(AttributePath),
    /// An embedded [`crate::ComponentNode`] or a list of them. Their identities
    /// are found with the same catalog. The identity of a node may be any
    /// string; one that is no UUID is replaced without looking for references.
    Nodes(AttributePath),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PathStep {
    Key(String),
    /// Every item of a list or value of an object.
    Each,
}

/// The exact place of values within a block's attributes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AttributePath(Vec<PathStep>);

impl AttributePath {
    /// Parses steps separated by `/`, where `*` stands for every item:
    /// `nodes/*/uid`. Build a path from steps if a key contains either.
    pub fn new(path: &str) -> Self {
        path.split('/')
            .map(|step| match step {
                "*" => PathStep::Each,
                key => PathStep::Key(key.into()),
            })
            .collect()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn values<'a>(&self, attrs: &'a AttributeMap) -> Vec<&'a Value> {
        fn step_into<'a>(value: &'a Value, steps: &[PathStep], found: &mut Vec<&'a Value>) {
            match (steps, value) {
                ([], value) => found.push(value),
                ([PathStep::Key(key), rest @ ..], Value::Object(object)) => {
                    if let Some(value) = object.get(key) {
                        step_into(value, rest, found);
                    }
                }
                ([PathStep::Each, rest @ ..], Value::Array(values)) => {
                    for value in values {
                        step_into(value, rest, found);
                    }
                }
                ([PathStep::Each, rest @ ..], Value::Object(object)) => {
                    for value in object.values() {
                        step_into(value, rest, found);
                    }
                }
                _ => {}
            }
        }
        let mut found = Vec::new();
        match self.0.split_first() {
            Some((PathStep::Key(key), rest)) => {
                if let Some(value) = attrs.get(key) {
                    step_into(value, rest, &mut found);
                }
            }
            Some((PathStep::Each, rest)) => {
                for value in attrs.values() {
                    step_into(value, rest, &mut found);
                }
            }
            None => {}
        }
        found
    }
}

impl AttributePath {
    pub(crate) fn for_each_mut(&self, attrs: &mut AttributeMap, visit: &mut dyn FnMut(&mut Value)) {
        fn step_into(value: &mut Value, steps: &[PathStep], visit: &mut dyn FnMut(&mut Value)) {
            match (steps, value) {
                ([], value) => visit(value),
                ([PathStep::Key(key), rest @ ..], Value::Object(object)) => {
                    if let Some(value) = object.get_mut(key) {
                        step_into(value, rest, visit);
                    }
                }
                ([PathStep::Each, rest @ ..], Value::Array(values)) => {
                    for value in values {
                        step_into(value, rest, visit);
                    }
                }
                ([PathStep::Each, rest @ ..], Value::Object(object)) => {
                    for value in object.values_mut() {
                        step_into(value, rest, visit);
                    }
                }
                _ => {}
            }
        }
        match self.0.split_first() {
            Some((PathStep::Key(key), rest)) => {
                if let Some(value) = attrs.get_mut(key) {
                    step_into(value, rest, visit);
                }
            }
            Some((PathStep::Each, rest)) => {
                for value in attrs.values_mut() {
                    step_into(value, rest, visit);
                }
            }
            None => {}
        }
    }
}

impl FromIterator<PathStep> for AttributePath {
    fn from_iter<T: IntoIterator<Item = PathStep>>(steps: T) -> Self {
        Self(steps.into_iter().collect())
    }
}

impl From<&str> for AttributePath {
    fn from(path: &str) -> Self {
        Self::new(path)
    }
}
