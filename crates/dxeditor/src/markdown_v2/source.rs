//! Writes a document that was read from Markdown and changed since: blocks that say the same as
//! before keep their text, with the spaces and signs that somebody chose for it.
use std::ops::Range;

use super::{parse, write};
use crate::{ComponentDocumentV2, ComponentNode, FormatError};

/// The spaces of Markdown. Others, such as the one that keeps two words together, are text.
const SPACES: [char; 6] = [' ', '\t', '\n', '\r', '\x0b', '\x0c'];

fn is_blank(text: &str) -> bool {
    text.trim_matches(SPACES).is_empty()
}

/// A piece of the source without the empty lines around it.
struct Piece<'a> {
    text: &'a str,
    range: Range<usize>,
    /// What it says. Nothing for the addresses of links, which are kept in any case.
    meaning: Vec<ComponentNode>,
}

/// A part of the changed document.
struct Part {
    /// The piece it came from.
    piece: Option<usize>,
    /// Written anew, else the piece says the same.
    new: Option<String>,
}

pub(super) fn write(source: &str, document: &ComponentDocumentV2) -> Result<String, FormatError> {
    let before = write::meaning(&parse(source).document.root.content)?;
    if before == write::meaning(&document.root.content)? {
        return Ok(source.to_owned());
    }
    let anew = write::document(document)?;
    let pieces = pieces(source)?;
    let expected = write::meaning(&parse(&anew).document.root.content)?;
    let parts = parts(&pieces, document)?;
    // A block can lean on its neighbours, such as a list that ends at a paragraph. So take the
    // text only if it is read as the document, first with the empty lines as they were.
    for keeps_gaps in [true, false] {
        let text = join(source, &pieces, &parts, keeps_gaps);
        if write::meaning(&parse(&text).document.root.content)? == expected {
            return Ok(text);
        }
    }
    Ok(anew)
}

fn pieces(source: &str) -> Result<Vec<Piece<'_>>, FormatError> {
    let parsed = parse(source);
    let mut pieces = Vec::new();
    let mut end = 0;
    for block in &parsed.blocks {
        // Spaces before the first line belong to the block: the others are measured by them.
        let line = source[..block.text.start]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        let start = if is_blank(&source[line..block.text.start]) {
            line.max(end)
        } else {
            block.text.start.max(end)
        };
        pieces.extend(piece(source, end..start, Vec::new()));
        let nodes = &parsed.document.root.content[block.nodes.clone()];
        end = block.text.end.max(start);
        pieces.extend(piece(source, start..end, write::meaning(nodes)?));
    }
    pieces.extend(piece(source, end..source.len(), Vec::new()));
    Ok(pieces)
}

fn piece(source: &str, range: Range<usize>, meaning: Vec<ComponentNode>) -> Option<Piece<'_>> {
    let text = &source[range.clone()];
    let mut start = range.start;
    // Whole empty lines only, the spaces of the first line stay.
    for line in text.split_inclusive('\n') {
        if !is_blank(line) {
            break;
        }
        start += line.len();
    }
    let end = range.start + text.trim_end_matches(SPACES).len();
    (start < end).then(|| Piece {
        text: &source[start..end],
        range: start..end,
        meaning,
    })
}

/// Finds the pieces that the blocks of the document came from.
fn parts(pieces: &[Piece<'_>], document: &ComponentDocumentV2) -> Result<Vec<Part>, FormatError> {
    let blocks = document
        .root
        .content
        .iter()
        .map(|node| Ok((node, write::meaning(std::slice::from_ref(node))?)));
    let blocks = blocks.collect::<Result<Vec<_>, FormatError>>()?;
    let mut is_used = vec![false; pieces.len()];
    let mut parts: Vec<Part> = Vec::new();
    let mut next = 0;
    let mut index = 0;
    while index < blocks.len() {
        if blocks[index].1.is_empty() {
            index += 1;
            continue;
        }
        let length = |piece: &Piece| {
            let mut rest = piece.meaning.as_slice();
            let mut count = 0;
            for (_, meaning) in &blocks[index..] {
                if rest.is_empty() {
                    break;
                }
                rest = rest.strip_prefix(meaning.as_slice())?;
                count += 1;
            }
            (rest.is_empty() && count > 0).then_some(count)
        };
        // The next one first, so that equal blocks keep their order.
        let order = (next..pieces.len()).chain(0..next);
        let found = order
            .filter(|index| !is_used[*index])
            .find_map(|index| Some((index, length(&pieces[index])?)));
        if let Some((piece, count)) = found {
            is_used[piece] = true;
            next = piece + 1;
            parts.push(Part {
                piece: Some(piece),
                new: None,
            });
            index += count;
        } else {
            let text = write::document(&ComponentDocumentV2::new(vec![blocks[index].0.clone()]))?;
            parts.push(Part {
                piece: None,
                new: Some(text),
            });
            index += 1;
        }
    }
    find_places(&mut parts, pieces, &is_used);
    Ok(parts)
}

/// Gives a changed block the place of the block it was, and the addresses of links theirs.
fn find_places(parts: &mut Vec<Part>, pieces: &[Piece<'_>], is_used: &[bool]) {
    let mut start = 0;
    while start < parts.len() {
        let end = (start..parts.len()).find(|index| parts[*index].piece.is_some());
        let first = start
            .checked_sub(1)
            .and_then(|index| parts[index].piece)
            .map_or(0, |piece| piece + 1);
        let last = end
            .and_then(|index| parts[index].piece)
            .unwrap_or(pieces.len());
        let end = end.unwrap_or(parts.len());
        let free = (first..last)
            .filter(|index| !is_used[*index] && !pieces[*index].meaning.is_empty())
            .collect::<Vec<_>>();
        if free.len() == end - start {
            for (part, piece) in parts[start..end].iter_mut().zip(free) {
                part.piece = Some(piece);
            }
        }
        start = end + 1;
    }
    for (index, _) in pieces
        .iter()
        .enumerate()
        .filter(|(_, piece)| piece.meaning.is_empty())
    {
        let before = parts
            .iter()
            .enumerate()
            .filter(|(_, part)| part.piece.is_some_and(|piece| piece < index))
            .max_by_key(|(_, part)| part.piece);
        let place = before.map_or(0, |(place, _)| place + 1);
        parts.insert(
            place,
            Part {
                piece: Some(index),
                new: None,
            },
        );
    }
}

fn join(source: &str, pieces: &[Piece<'_>], parts: &[Part], keeps_gaps: bool) -> String {
    let (Some(first), Some(last)) = (pieces.first(), pieces.last()) else {
        // Only spaces and empty lines, which nothing was written into, or something was.
        let texts = parts.iter().filter_map(|part| part.new.as_deref());
        let texts = texts.collect::<Vec<_>>();
        return match texts.is_empty() {
            true => source.to_owned(),
            false => texts.join("\n\n"),
        };
    };
    if parts.is_empty() {
        return String::new();
    }
    let mut result = source[..first.range.start].to_owned();
    for (index, part) in parts.iter().enumerate() {
        if let Some(before) = index.checked_sub(1).map(|index| &parts[index]) {
            let gap = match (before.piece, part.piece) {
                (Some(before), Some(piece)) if piece == before + 1 => {
                    &source[pieces[before].range.end..pieces[piece].range.start]
                }
                _ => "",
            };
            let is_old = before.new.is_none() && part.new.is_none() && !gap.is_empty();
            let is_kept =
                is_old || keeps_gaps && gap.contains('\n') || gap.matches('\n').count() > 1;
            result.push_str(if is_kept { gap } else { "\n\n" });
        }
        match (&part.new, part.piece) {
            (Some(text), _) => result.push_str(text),
            (None, Some(piece)) => result.push_str(pieces[piece].text),
            (None, None) => {}
        }
    }
    result.push_str(&source[last.range.end..]);
    result
}
