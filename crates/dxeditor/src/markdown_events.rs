//! Repairs the event stream of the parser before the documents are built from it.
use pulldown_cmark::{Event, Tag, TagEnd};
use std::collections::VecDeque;
use std::ops::Range;

pub(crate) type RangedEvent = (Event<'static>, Range<usize>);

/// Gives the text of tight list items its paragraph.
///
/// `- a **b** c` arrives as loose inline events inside of the item, while a loose item has a
/// paragraph around them. With one in both, all of the text and its marks stay together.
pub(crate) fn with_item_paragraphs(
    events: impl Iterator<Item = RangedEvent>,
) -> VecDeque<RangedEvent> {
    let mut result = VecDeque::new();
    // The blocks around the current event, `true` for list items.
    let mut around = Vec::<bool>::new();
    let mut inline_depth = 0_usize;
    let mut open = None::<Range<usize>>;
    for (event, range) in events {
        let is_inline = match &event {
            Event::Start(tag) => is_inline_end(tag.to_end()),
            Event::End(end) => is_inline_end(*end),
            // The marker belongs to the item and stands before its text.
            Event::TaskListMarker(_) | Event::Rule | Event::Html(_) => false,
            _ => true,
        };
        if is_inline && inline_depth == 0 && around.last() == Some(&true) && open.is_none() {
            result.push_back((Event::Start(Tag::Paragraph), range.clone()));
            open = Some(range.clone());
        }
        if is_inline {
            if let Some(open) = &mut open {
                open.end = open.end.max(range.end);
            }
            match &event {
                Event::Start(_) => inline_depth += 1,
                Event::End(_) => inline_depth = inline_depth.saturating_sub(1),
                _ => {}
            }
        } else {
            if let Some(open) = open.take() {
                result.push_back((Event::End(TagEnd::Paragraph), open));
            }
            match &event {
                Event::Start(tag) => around.push(matches!(tag, Tag::Item)),
                Event::End(_) => {
                    around.pop();
                }
                _ => {}
            }
        }
        result.push_back((event, range));
    }
    result
}

fn is_inline_end(end: TagEnd) -> bool {
    matches!(
        end,
        TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::Link
            | TagEnd::Image
    )
}
