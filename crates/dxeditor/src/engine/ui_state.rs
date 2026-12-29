use super::{
    EditorEngine, EditorSelection, InlineContainerRef, Uid, containers, suggestion::TriggerMatch,
    text,
};
use crate::{AttributeMap, ComponentMark, ContainerLayout, SuggestionItem};
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    pub selection: Option<Rect>,
    pub caret: Option<Rect>,
    /// The mention whose preview is shown.
    pub mention: Option<Rect>,
    /// The start of the trigger range, independent of its changing query.
    pub suggestion_anchor: Option<Rect>,
    pub link_selection: Vec<Rect>,
    pub block: Option<Rect>,
    /// The first line of the block's content, where its gutter controls align.
    pub block_line: Option<Rect>,
    pub table: Option<Rect>,
    pub table_rows: Vec<Rect>,
    pub table_columns: Vec<Rect>,
    pub hovered_cell: Option<(usize, usize)>,
    pub cell: Option<Rect>,
    pub column_borders: Vec<ColumnBorder>,
    /// The tab the caret is in, while its menu is open.
    pub tab: Option<Rect>,
    /// The part of the editor's surroundings that is in sight: the window without what the
    /// scrolling and clipping boxes around the editor hide.
    pub viewport: Rect,
    /// The same in coordinates of the window.
    pub screen: Rect,
    /// The window itself, without the keyboard of the screen, in its own coordinates. Menus float
    /// over every box, so only this limits them.
    pub window: Rect,
    pub scale_x: f64,
    pub scale_y: f64,
}
impl Geometry {
    /// The horizontal and vertical scale the editor is shown at, 1 before it was measured.
    pub fn scale(&self) -> (f64, f64) {
        let of = |scale: f64| if scale > 0. { scale } else { 1. };
        (of(self.scale_x), of(self.scale_y))
    }
    /// A place in the editor, in coordinates of the window.
    pub fn in_window(&self, local: Rect) -> Rect {
        let (sx, sy) = self.scale();
        Rect {
            x: self.screen.x + (local.x - self.viewport.x) * sx,
            y: self.screen.y + (local.y - self.viewport.y) * sy,
            width: local.width * sx,
            height: local.height * sy,
        }
    }
    /// Whether the boxes around the editor hide a place in the window: it was scrolled away.
    pub fn is_hidden(&self, place: Rect) -> bool {
        self.window.width > 0.
            && (place.y + place.height < self.screen.y
                || place.y > self.screen.y + self.screen.height)
    }
}
/// The border between two columns that stand side by side.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ColumnBorder {
    pub container: Uid,
    /// The column before the border.
    pub index: usize,
    pub rect: Rect,
    /// The widths of all columns of the container, in percent.
    pub shares: Vec<f64>,
}
/// The narrowest a column gets when it is resized, in percent of all columns.
pub const MIN_SHARE: f64 = 10.;

/// The widths after moving the border behind column `index` by `delta` percent.
pub fn moved_border(shares: &[f64], index: usize, delta: f64) -> Vec<f64> {
    let mut shares = shares.to_vec();
    if let Some([left, right]) = shares.get_mut(index..index + 2) {
        let delta = delta
            .max((MIN_SHARE - *left).min(0.))
            .min((*right - MIN_SHARE).max(0.));
        *left += delta;
        *right -= delta;
    }
    shares
}

#[derive(Clone, Debug, PartialEq)]
pub struct SelectionSummary {
    pub selection: EditorSelection,
    pub collapsed: bool,
    pub container: Option<InlineContainerRef>,
    pub uid: Option<Uid>,
    /// The blocks that are selected as wholes, without those inside of others among them.
    pub blocks: Vec<Uid>,
    pub kind: Option<String>,
    pub attrs: AttributeMap,
    pub active_marks: Vec<ComponentMark>,
    pub link: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SuggestionUi {
    pub manual: bool,
    pub matched: TriggerMatch,
    pub items: Vec<SuggestionItem>,
    pub active_index: usize,
    pub generation: u64,
    pub searching: bool,
    pub error: Option<String>,
    pub listbox_id: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct TableUi {
    pub uid: Uid,
    pub rows: usize,
    pub cols: usize,
    pub anchor: (usize, usize),
    pub head: (usize, usize),
    pub header_row: bool,
    pub header_column: bool,
}
/// A container around the current block, or the current block itself.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ContainerUi {
    pub uid: Uid,
    pub layout: ContainerLayout,
    pub parts: Vec<PartUi>,
    /// The part the current block is in. None if the container itself is selected.
    pub current: Option<usize>,
    /// Whether it has as many parts as it may have.
    pub full: bool,
    /// The widths of columns in percent.
    pub shares: Vec<f64>,
}
impl ContainerUi {
    pub fn current_part(&self) -> Option<&PartUi> {
        self.parts.get(self.current?)
    }
}
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PartUi {
    pub uid: Uid,
    pub label: String,
    /// Whether removing it loses nothing.
    pub blank: bool,
}
/// A kind of container the selected blocks can be put into.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct WrapUi {
    pub kind: String,
    pub label: String,
    pub layout: ContainerLayout,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ImageUi {
    pub uid: Uid,
    pub attrs: AttributeMap,
    pub transient: AttributeMap,
}
#[derive(Clone, Debug, PartialEq)]
pub struct EntityPreviewUi {
    pub entity_id: String,
    pub preview: Option<crate::EntityLinkPreview>,
    pub loading: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct EditorUiState {
    pub profile: super::Profile,
    pub entity_preview: Option<EntityPreviewUi>,
    pub read_only: bool,
    pub composing: bool,
    pub focused: bool,
    pub selection: SelectionSummary,
    pub suggestion: Option<SuggestionUi>,
    pub table: Option<TableUi>,
    pub image: Option<ImageUi>,
    /// The containers around the current block, innermost first.
    pub containers: Vec<ContainerUi>,
    /// Filled while the block menu is open.
    pub wraps: Vec<WrapUi>,
    pub hover_block: Option<Uid>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub geometry: Geometry,
    pub open_menu: Option<String>,
    /// The host can create an entity out of a text.
    pub creates_entities: bool,
}
fn containers_around(engine: &EditorEngine, uid: &str) -> Vec<ContainerUi> {
    if !engine.schema().catalog.has_containers() {
        return Vec::new();
    }
    let around = std::iter::once(uid.to_owned())
        .chain(engine.ancestors(uid))
        .collect::<Vec<_>>();
    around
        .iter()
        .enumerate()
        .filter_map(|(depth, uid)| {
            let spec = engine.container(uid)?;
            let parts = containers::child_blocks(engine.block(uid)?)
                .iter()
                .filter_map(|part| {
                    let uid = part.id.as_ref()?.0.clone();
                    Some(PartUi {
                        label: containers::label(part).unwrap_or_default().to_owned(),
                        blank: super::commands::containers::is_blank(engine, &uid),
                        uid,
                    })
                })
                .collect::<Vec<_>>();
            Some(ContainerUi {
                uid: uid.clone(),
                layout: spec.layout,
                current: depth
                    .checked_sub(1)
                    .and_then(|inner| parts.iter().position(|part| part.uid == around[inner])),
                full: containers::is_full(engine, uid),
                shares: if spec.layout == ContainerLayout::Columns {
                    engine.column_shares(uid)
                } else {
                    Vec::new()
                },
                parts,
            })
        })
        .collect()
}
fn wraps(engine: &EditorEngine) -> Vec<WrapUi> {
    let catalog = &engine.schema().catalog;
    catalog
        .specs()
        .filter_map(|spec| {
            let container = catalog.container(&spec.id.0)?;
            super::commands::containers::can_wrap(engine, &spec.id.0).then(|| WrapUi {
                kind: spec.id.0.clone(),
                label: spec.label.clone(),
                layout: container.layout,
            })
        })
        .collect()
}
impl EditorUiState {
    pub fn derive(engine: &EditorEngine) -> Self {
        let uid = super::commands::blocks::current_uid(engine);
        let node = uid.as_ref().and_then(|id| engine.content(id));
        let range = engine.selection.text_range();
        let container = range.map(|range| range.head.container.clone());
        let active_marks = if engine.stored_marks_explicit {
            engine.stored_marks.clone()
        } else {
            range
                .and_then(|r| {
                    // A text selection reports the marks of its first selected
                    // character, so a selected link or bold word shows as such
                    // whichever way it was selected.
                    let offset = if r.anchor.container == r.head.container && !r.is_collapsed() {
                        r.anchor.offset.min(r.head.offset) + 1
                    } else {
                        r.head.offset
                    };
                    engine
                        .inline(&r.head.container)
                        .map(|n| text::marks_at(n, offset))
                })
                .unwrap_or_default()
        };
        let link = active_marks
            .iter()
            .find(|m| m.kind.0 == "link")
            .and_then(|m| m.attrs.get("href"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let table = node.filter(|n| n.kind.0 == "table").and_then(|n| {
            let uid = uid.clone()?;
            let (anchor, head) = match &engine.selection {
                EditorSelection::Cells { anchor, head, .. } => (*anchor, *head),
                EditorSelection::Text(range) => {
                    if let InlineContainerRef::Cell { row, col } = &range.head.container {
                        let r = n
                            .content
                            .iter()
                            .position(|r| r.id.as_ref().is_some_and(|id| id.0 == *row))?;
                        ((r, *col), (r, *col))
                    } else {
                        return None;
                    }
                }
                _ => return None,
            };
            Some(TableUi {
                uid,
                rows: n.content.len(),
                cols: n.content.first().map_or(0, |r| r.content.len()),
                anchor,
                head,
                header_row: n
                    .attrs
                    .get("header_row")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
                header_column: n
                    .attrs
                    .get("header_column")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            })
        });
        let image = node.filter(|n| n.kind.0 == "image").and_then(|n| {
            Some(ImageUi {
                uid: uid.clone()?,
                attrs: n.attrs.clone(),
                transient: uid
                    .as_ref()
                    .and_then(|id| engine.transient.get(id))
                    .cloned()
                    .unwrap_or_default(),
            })
        });
        let around = uid
            .as_ref()
            .map(|uid| containers_around(engine, uid))
            .unwrap_or_default();
        Self {
            profile: engine.profile,
            entity_preview: engine.entity_preview.clone(),
            read_only: engine.options.read_only,
            composing: engine.composing,
            focused: engine.focused,
            selection: SelectionSummary {
                selection: engine.selection.clone(),
                collapsed: engine.selection.is_collapsed(),
                container,
                uid,
                kind: node.map(|n| n.kind.0.clone()),
                attrs: node.map(|n| n.attrs.clone()).unwrap_or_default(),
                blocks: match &engine.selection {
                    EditorSelection::Blocks { .. } | EditorSelection::Node(_) => {
                        super::commands::blocks::selected_blocks(engine)
                    }
                    _ => Vec::new(),
                },
                active_marks,
                link,
            },
            suggestion: engine
                .suggestion
                .active
                .as_ref()
                .map(|matched| SuggestionUi {
                    manual: engine.manual_suggestion,
                    matched: matched.clone(),
                    items: engine.suggestion.items.clone(),
                    active_index: engine.suggestion.active_index,
                    generation: engine.suggestion.generation,
                    searching: engine.suggestion.searching,
                    error: engine.suggestion.error.clone(),
                    listbox_id: engine.listbox_id.clone(),
                }),
            table,
            image,
            containers: around,
            wraps: if engine.open_menu.as_deref() == Some("block") {
                wraps(engine)
            } else {
                Vec::new()
            },
            hover_block: engine.hover_block.clone(),
            can_undo: engine.can_undo(),
            can_redo: engine.can_redo(),
            geometry: Geometry::default(),
            open_menu: engine.open_menu.clone(),
            creates_entities: engine.options.host_entity_create,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::moved_border;

    #[test]
    fn a_border_moves_within_its_two_columns() {
        for (shares, index, delta, expected) in [
            (vec![50., 50.], 0, 10., vec![60., 40.]),
            (vec![40., 30., 30.], 1, -5., vec![40., 25., 35.]),
            (vec![50., 50.], 0, 90., vec![90., 10.]),
            (vec![50., 50.], 0, -90., vec![10., 90.]),
            // A column that is narrower already does not grow by itself.
            (vec![5., 95.], 0, -3., vec![5., 95.]),
        ] {
            assert_eq!(moved_border(&shares, index, delta), expected);
        }
    }
}
