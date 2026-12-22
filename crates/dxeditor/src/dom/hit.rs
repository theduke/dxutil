//! Finds blocks by position. Side by side, several blocks lie at the same
//! height, so the part of a container under the pointer is found first and
//! only blocks directly in it are candidates.
use super::{DomHost, render::content_element};
use crate::engine::Uid;
use wasm_bindgen::JsCast;
use web_sys::{DomRect, Element};

/// How far the block controls reach into the space left of a block.
pub(super) const GUTTER: f64 = 56.;

pub(super) struct Hit {
    pub uid: Uid,
    pub block: Element,
    /// The block's own content, or all of a container.
    pub rect: DomRect,
    /// The vertical distance from the point.
    pub distance: f64,
}

/// The parts of a container that are laid out, in order.
pub(super) fn parts(container: &Element) -> Vec<Element> {
    container
        .query_selector_all(":scope > [data-children] > [data-part]:not([hidden])")
        .map(|parts| {
            (0..parts.length())
                .filter_map(|index| parts.item(index)?.dyn_into::<Element>().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Whether columns stand side by side rather than stacked on a narrow screen.
pub(super) fn side_by_side(parts: &[Element]) -> bool {
    parts.windows(2).all(|pair| {
        pair[0].get_bounding_client_rect().right() <= pair[1].get_bounding_client_rect().left()
    })
}

/// The narrowest container in which columns stand side by side. The container
/// query in `block_document.css` has the same number.
const COLUMNS_FROM: f64 = 560.;

/// Whether a column added beside this block would stand there, rather than
/// above or below it.
pub(super) fn has_side(block: &Element) -> bool {
    let around = block
        .closest("[data-part]")
        .ok()
        .flatten()
        .filter(|part| part.get_attribute("data-part").as_deref() == Some("column"))
        .and_then(|column| column.closest("[data-container]").ok().flatten());
    around
        .as_ref()
        .unwrap_or(block)
        .get_bounding_client_rect()
        .width()
        >= COLUMNS_FROM
}

/// Where the area begins that a block lies in, a part or the document. Blocks
/// inside others are indented from there.
pub(super) fn area_left(block: &Element) -> f64 {
    let mut outermost = block.clone();
    while let Some(parent) = outermost
        .parent_element()
        .and_then(|parent| parent.closest(".dx-block[data-uid]").ok().flatten())
        .filter(|parent| !parent.has_attribute("data-part"))
    {
        outermost = parent;
    }
    outermost.get_bounding_client_rect().left()
}

/// The innermost part around a point. The space beside columns belongs to them.
fn part_at(host: &DomHost, x: f64, y: f64) -> Option<Uid> {
    let containers = host.root.query_selector_all("[data-container]").ok()?;
    let mut found = None;
    for index in 0..containers.length() {
        let Some(container) = containers
            .item(index)
            .and_then(|node| node.dyn_into::<Element>().ok())
        else {
            continue;
        };
        if !owns(host, &container) {
            continue;
        }
        let around = container.get_bounding_client_rect();
        let parts = parts(&container);
        let columns = parts.len() > 1 && side_by_side(&parts);
        for (index, part) in parts.iter().enumerate() {
            let rect = part.get_bounding_client_rect();
            // Columns end at different heights but share those of their row.
            let (top, bottom) = if columns {
                (around.top(), around.bottom())
            } else {
                (rect.top(), rect.bottom())
            };
            let left = match index.checked_sub(1).and_then(|before| parts.get(before)) {
                Some(before) if columns => {
                    (before.get_bounding_client_rect().right() + rect.left()) / 2.
                }
                _ => rect.left() - GUTTER,
            };
            let right = match parts.get(index + 1) {
                Some(after) if columns => {
                    (rect.right() + after.get_bounding_client_rect().left()) / 2.
                }
                _ => rect.right() + GUTTER / 2.,
            };
            if x >= left && x <= right && y >= top && y <= bottom {
                // Inner containers come later in the document.
                found = part.get_attribute("data-uid");
            }
        }
    }
    found
}

/// A nested editor owns its own blocks.
fn owns(host: &DomHost, block: &Element) -> bool {
    block
        .get_attribute("data-uid")
        .is_some_and(|uid| host.renderer.blocks.get(&uid) == Some(block))
}

/// The block nearest to a point: within the part around it if there is one,
/// by height only.
pub(super) fn nearest(host: &DomHost, x: f64, y: f64) -> Option<Hit> {
    let engine = host.engine.borrow();
    let arranged = engine.schema().catalog.has_containers();
    let part = arranged.then(|| part_at(host, x, y)).flatten();
    let blocks = host.root.query_selector_all(".dx-block[data-uid]").ok()?;
    (0..blocks.length())
        .filter_map(|index| {
            let block = blocks.item(index)?.dyn_into::<Element>().ok()?;
            let uid = block.get_attribute("data-uid")?;
            if !owns(host, &block)
                || arranged && (engine.is_part(&uid) || engine.part_around(&uid) != part)
            {
                return None;
            }
            // Measure each block's own content, rather than its entire
            // subtree, so parents do not swallow the hit areas of their children.
            let rect = content_element(&block)
                .unwrap_or_else(|| block.clone())
                .get_bounding_client_rect();
            if rect.height() <= 0. || rect.width() <= 0. {
                return None; // Collapsed descendants are not drop targets.
            }
            let distance = (rect.top() - y).max(y - rect.bottom()).max(0.);
            Some(Hit {
                uid,
                block,
                rect,
                distance,
            })
        })
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
}

/// Whether two points at this height lie in the same part.
pub(super) fn in_part(host: &DomHost, uid: &str, x: f64, y: f64) -> bool {
    let engine = host.engine.borrow();
    !engine.schema().catalog.has_containers()
        || !engine.is_part(uid) && engine.part_around(uid) == part_at(host, x, y)
}
