//! The text inside of a block: what Markdown can say about it, and how to write it.
//!
//! [`InlineText::new`] keeps what survives a file: no spaces around lines, no marks around spaces
//! only. [`InlineText::write`] puts a backslash only where the parser would read the character as
//! Markdown at that place, so that ordinary text stays as it was typed.
use std::{cmp::Reverse, rc::Rc};

use pulldown_cmark::{Event, Parser, Tag};
use serde_json::{Map, Value, json};

use super::{required_source, unsupported};
use crate::{
    ComponentMark, ComponentNode, FormatError,
    document_v2::{
        COMPONENT_HARD_BREAK, COMPONENT_IMAGE, COMPONENT_MENTION_V2,
        COMPONENT_OPAQUE_MARKDOWN_INLINE, COMPONENT_TEXT_V2,
    },
};

/// Where the text stands. It decides what the start of a line means and how a line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// A paragraph. The first one of a list item could begin with the box of a task.
    Paragraph {
        begins_item: bool,
    },
    Heading,
    Cell,
}

impl Place {
    fn is_one_line(self) -> bool {
        !matches!(self, Self::Paragraph { .. })
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Unit {
    Char(char),
    Code(String),
    Break,
    Atom(Box<ComponentNode>),
}

impl Unit {
    fn ends_line(&self) -> bool {
        matches!(self, Self::Break | Self::Char('\n'))
    }
}

/// The marks around a unit, in one order. Shared, since most neighbours have the same.
type Marks = Rc<Vec<ComponentMark>>;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct InlineText {
    units: Vec<(Unit, Marks)>,
    place: Place,
}

/// The order of marks from the outside to the inside, where nothing else decides it.
const MARKS: [&str; 4] = ["link", "bold", "italic", "strike"];

impl InlineText {
    pub(super) fn new(nodes: &[ComponentNode], place: Place) -> Result<Self, FormatError> {
        let mut units = Vec::new();
        for node in nodes {
            let marks = Rc::new(known_marks(node)?);
            match node.kind.0.as_str() {
                COMPONENT_TEXT_V2 => {
                    let text = node
                        .text
                        .as_deref()
                        .unwrap_or_default()
                        .replace("\r\n", "\n");
                    if node.marks.iter().any(|mark| mark.kind.0 == "code") {
                        push_code(&mut units, text.replace('\n', " "), marks);
                    } else {
                        units.extend(text.chars().map(|character| match character {
                            '\n' | '\r' if place.is_one_line() => (Unit::Char(' '), marks.clone()),
                            '\r' => (Unit::Char('\n'), marks.clone()),
                            _ => (Unit::Char(character), marks.clone()),
                        }));
                    }
                }
                COMPONENT_HARD_BREAK => units.push((Unit::Break, marks)),
                // The reader has no marks on images.
                COMPONENT_IMAGE => {
                    units.push((Unit::Atom(Box::new(image(node))), Marks::default()))
                }
                // It is a link in a file, and there is no link inside of another.
                COMPONENT_MENTION_V2 => {
                    let around = marks.iter().filter(|mark| mark.kind.0 != "link");
                    units.push((
                        Unit::Atom(Box::new(known_attrs(node, &["entity_id", "label"]))),
                        Rc::new(around.cloned().collect()),
                    ))
                }
                COMPONENT_OPAQUE_MARKDOWN_INLINE => {
                    required_source(node)?;
                    units.push((Unit::Atom(Box::new(known_attrs(node, &["source"]))), marks))
                }
                other => return Err(unsupported(other, node)),
            }
        }
        let mut text = Self { units, place };
        text.trim_lines();
        text.unmark_spaces();
        Ok(text)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// The nodes again, with equal neighbours joined and without identities. The end of a line has
    /// no marks: nobody sees them.
    pub(super) fn into_nodes(self) -> Vec<ComponentNode> {
        let mut nodes: Vec<ComponentNode> = Vec::new();
        for (unit, marks) in self.units {
            let marks = if unit.ends_line() {
                Marks::default()
            } else {
                marks
            };
            let mut node = match unit {
                Unit::Char(character) => {
                    if let Some(last) = nodes.last_mut()
                        && last.kind.0 == COMPONENT_TEXT_V2
                        && last.marks == *marks
                        && let Some(text) = &mut last.text
                    {
                        text.push(character);
                        continue;
                    }
                    ComponentNode::text(character)
                }
                Unit::Code(text) => {
                    let mut node = ComponentNode::text(text);
                    node.marks = marks.to_vec();
                    node.marks.push(ComponentMark::new("code"));
                    nodes.push(node);
                    continue;
                }
                Unit::Break => ComponentNode::new(COMPONENT_HARD_BREAK),
                Unit::Atom(node) => *node,
            };
            node.marks = marks.to_vec();
            nodes.push(node);
        }
        nodes
    }

    /// Drops what the parser drops: spaces around a line, empty lines, breaks at the end.
    fn trim_lines(&mut self) {
        let mut kept: Vec<(Unit, Marks)> = Vec::new();
        for (unit, marks) in std::mem::take(&mut self.units) {
            let at_start = kept.last().is_none_or(|(last, _)| last.ends_line());
            match unit {
                Unit::Char(' ' | '\t' | '\n' | '\x0b' | '\x0c') if at_start => continue,
                Unit::Char('\n') | Unit::Break => trim_end(&mut kept),
                _ => {}
            }
            // A break ends the line by itself.
            if unit == Unit::Break && matches!(kept.last(), Some((Unit::Char('\n'), _))) {
                kept.pop();
            }
            kept.push((unit, marks));
        }
        while kept.last().is_some_and(|(last, _)| last.ends_line()) {
            kept.pop();
            trim_end(&mut kept);
        }
        trim_end(&mut kept);
        self.units = kept;
    }

    /// Bold and the like cannot begin or end with a space: `**a **` is no bold text. So all the
    /// spaces between two words have the same marks, those of both words.
    fn unmark_spaces(&mut self) {
        let is_space = |unit: &Unit| match unit {
            Unit::Char(character) => character.is_whitespace(),
            Unit::Break => true,
            _ => false,
        };
        let mut start = 0;
        while start < self.units.len() {
            if !is_space(&self.units[start].0) {
                start += 1;
                continue;
            }
            let end = self.units[start..]
                .iter()
                .position(|(unit, _)| !is_space(unit))
                .map_or(self.units.len(), |length| start + length);
            let before = start
                .checked_sub(1)
                .map(|index| self.units[index].1.clone());
            let after = self.units.get(end).map(|(_, marks)| marks.clone());
            let mut shared = before.zip(after).map_or_else(Vec::new, |(before, after)| {
                let both = before.iter().filter(|mark| after.contains(mark));
                both.cloned().collect()
            });
            shared.retain(|mark| {
                let mut spaces = self.units[start..end].iter();
                spaces.all(|(_, marks)| marks.contains(mark))
            });
            let shared = Rc::new(shared);
            for (_, marks) in &mut self.units[start..end] {
                *marks = shared.clone();
            }
            start = end;
        }
    }

    pub(super) fn write(&self) -> String {
        let mut line = Line {
            tokens: self.tokens(),
            place: self.place,
        };
        line.part_marks_from_letters();
        line.escape_line_starts();
        line.escape_emphasis();
        line.escape_code();
        line.escape_brackets();
        line.escape_tags_and_entities();
        line.escape_ends();
        // Last, since it looks at what follows the backslash in the result.
        line.escape_backslashes();
        line.render()
    }

    /// The address that begins here, if it is a link whose text is that address: `<address>` says
    /// it once.
    fn address_at(&self, index: usize) -> Option<&str> {
        let (_, marks) = &self.units[index];
        let link = marks.iter().find(|mark| is_link(mark))?;
        let begins = index == 0 || !self.units[index - 1].1.contains(link);
        if !begins || link.attrs.keys().any(|name| name != "href") {
            return None;
        }
        let address = link.attrs.get("href")?.as_str()?;
        let units = self.units[index..].iter();
        let mut linked = units.take_while(|(_, of_unit)| of_unit.contains(link));
        let is_its_text = address.chars().all(|character| {
            let unit = linked.next();
            unit.is_some_and(|(unit, of_unit)| *unit == Unit::Char(character) && of_unit == marks)
        }) && linked.next().is_none();
        let read = format!("<{address}>");
        let is_read = || {
            starts_with(
                &read,
                |event| matches!(event, Event::Start(Tag::Link { dest_url, .. }) if **dest_url == *address),
            )
        };
        (is_its_text && is_read()).then_some(address)
    }

    /// Opens and closes the marks, those outside that go on the longest.
    fn tokens(&self) -> Vec<Token> {
        let mut tokens = Vec::new();
        let mut open: Vec<(ComponentMark, char)> = Vec::new();
        // Up to here an address has said it all.
        let mut written = 0;
        for (index, (unit, marks)) in self.units.iter().enumerate() {
            if index < written {
                continue;
            }
            let address = self.address_at(index);
            // Its sign is the `<` of the address itself, not a mark around it.
            let marks = &match &address {
                Some(_) => Rc::new(
                    marks
                        .iter()
                        .filter(|mark| !is_link(mark))
                        .cloned()
                        .collect(),
                ),
                None => marks.clone(),
            };
            let kept = open
                .iter()
                .take_while(|(mark, _)| marks.contains(mark))
                .count();
            for (mark, sign) in open.drain(kept..).rev() {
                tokens.push(match mark.kind.0.as_str() {
                    "link" => Token::LinkEnd(link_end(&mark.attrs, "href")),
                    kind => Token::Close(sign, sign_count(kind)),
                });
            }
            let mut new = marks
                .iter()
                // A mark that opens before the end of a line is none.
                .filter(|_| !unit.ends_line())
                .filter(|mark| !open.iter().any(|(opened, _)| opened == *mark))
                .map(|mark| {
                    let rest = &self.units[index..];
                    let length = rest
                        .iter()
                        .take_while(|(_, marks)| marks.contains(mark))
                        .count();
                    (Reverse(length), mark)
                })
                .collect::<Vec<_>>();
            new.sort_by_key(|(length, _)| *length);
            // `***a**b**c***` ends in the middle, `_**a**b**c**_` does not.
            let emphasis = new.iter().filter(|(_, mark)| is_emphasis(mark));
            let around = emphasis.clone().map(|(Reverse(length), _)| *length).max();
            let opens_again = emphasis.clone().any(|(Reverse(length), mark)| {
                let rest = &self.units[index + length..index + around.unwrap_or(*length)];
                rest.iter().any(|(_, marks)| marks.contains(mark))
            });
            for (_, mark) in new {
                let sign = match (mark.kind.0.as_str(), tokens.last()) {
                    ("link", _) => {
                        tokens.push(Token::LinkStart("["));
                        open.push((mark.clone(), '['));
                        continue;
                    }
                    ("strike", _) => '~',
                    // `*a***b**` could be read in two ways, `*a*__b__` in one.
                    (_, Some(Token::Close('*', _))) => '_',
                    (_, Some(Token::Open('_', _))) => '*',
                    _ if opens_again && open.iter().all(|(_, sign)| *sign != '_') => '_',
                    _ => '*',
                };
                tokens.push(Token::Open(sign, sign_count(&mark.kind.0)));
                open.push((mark.clone(), sign));
            }
            if let Some(address) = address {
                written = index + address.chars().count();
                tokens.push(Token::Raw(format!("<{address}>")));
                continue;
            }
            match unit {
                Unit::Char(character) => tokens.push(Token::Char(*character, Form::Plain)),
                Unit::Code(text) => tokens.push(Token::Raw(code_span(text))),
                Unit::Break => tokens.push(Token::Break),
                Unit::Atom(node) => atom_tokens(node, &mut tokens),
            }
        }
        for (mark, sign) in open.into_iter().rev() {
            tokens.push(match mark.kind.0.as_str() {
                "link" => Token::LinkEnd(link_end(&mark.attrs, "href")),
                kind => Token::Close(sign, sign_count(kind)),
            });
        }
        tokens
    }
}

fn trim_end(units: &mut Vec<(Unit, Marks)>) {
    while matches!(
        units.last(),
        Some((Unit::Char(' ' | '\t' | '\x0b' | '\x0c'), _))
    ) {
        units.pop();
    }
}

fn push_code(units: &mut Vec<(Unit, Marks)>, text: String, marks: Marks) {
    match units.last_mut() {
        _ if text.is_empty() => {}
        Some((Unit::Code(last), around)) if *around == marks => last.push_str(&text),
        _ => units.push((Unit::Code(text), marks)),
    }
}

/// The marks besides code, sorted, with the attributes that a file has.
fn known_marks(node: &ComponentNode) -> Result<Vec<ComponentMark>, FormatError> {
    let mut marks = Vec::new();
    for mark in &node.marks {
        match mark.kind.0.as_str() {
            "bold" | "italic" | "strike" => marks.push(ComponentMark::new(mark.kind.clone())),
            "link" if mark.attrs.contains_key("href") => marks.push(ComponentMark {
                kind: mark.kind.clone(),
                attrs: attrs(&mark.attrs, &["href", "title"]),
            }),
            "link" | "code" => {}
            other => return Err(unsupported(other, node)),
        }
    }
    let rank = |mark: &ComponentMark| MARKS.iter().position(|kind| *kind == mark.kind.0);
    marks.sort_by_key(rank);
    marks.dedup_by_key(|mark| mark.kind.clone());
    Ok(marks)
}

fn attrs(all: &Map<String, Value>, names: &[&str]) -> Map<String, Value> {
    names
        .iter()
        .filter_map(|name| Some((*name, all.get(*name)?.as_str()?)))
        .filter(|(name, value)| *name != "title" || !value.is_empty())
        .map(|(name, value)| (name.to_owned(), json!(value.replace(['\n', '\r'], " "))))
        .collect()
}

fn known_attrs(node: &ComponentNode, names: &[&str]) -> ComponentNode {
    let mut known = ComponentNode::new(node.kind.clone());
    known.attrs = attrs(&node.attrs, names);
    known
}

fn image(node: &ComponentNode) -> ComponentNode {
    let mut image = known_attrs(node, &["src", "alt", "title"]);
    for name in ["src", "alt"] {
        image.attrs.entry(name).or_insert_with(|| json!(""));
    }
    image
}

fn is_emphasis(mark: &ComponentMark) -> bool {
    matches!(mark.kind.0.as_str(), "bold" | "italic")
}

fn sign_count(kind: &str) -> usize {
    if kind == "italic" { 1 } else { 2 }
}

fn atom_tokens(node: &ComponentNode, tokens: &mut Vec<Token>) {
    let text = |name: &str| {
        node.attrs
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
    };
    let chars = |text: &str| {
        text.chars()
            .map(|character| Token::Char(character, Form::Plain))
            .collect::<Vec<_>>()
    };
    match node.kind.0.as_str() {
        COMPONENT_IMAGE => {
            tokens.push(Token::LinkStart("!["));
            tokens.extend(chars(text("alt")));
            tokens.push(Token::LinkEnd(link_end(&node.attrs, "src")));
        }
        COMPONENT_MENTION_V2 => {
            tokens.push(Token::LinkStart("[@"));
            tokens.extend(chars(text("label")));
            let target = crate::entity_url(text("entity_id"));
            tokens.push(Token::LinkEnd(format!("]({})", destination(&target))));
        }
        _ => tokens.push(Token::Raw(text("source").to_owned())),
    }
}

fn link_end(attrs: &Map<String, Value>, target: &str) -> String {
    let text = |name: &str| attrs.get(name).and_then(Value::as_str);
    let title = text("title").map_or_else(String::new, |title| {
        format!(" \"{}\"", escape_verbatim(title, &['"']))
    });
    format!(
        "]({}{title})",
        destination(text(target).unwrap_or_default())
    )
}

fn destination(target: &str) -> String {
    let mut depth = 0_i32;
    let is_balanced = target.chars().all(|character| {
        depth += i32::from(character == '(') - i32::from(character == ')');
        depth >= 0
    }) && depth == 0;
    let is_plain = !target.is_empty()
        && is_balanced
        && !target.starts_with('<')
        && !target.chars().any(|c| c.is_whitespace() || c.is_control());
    if is_plain {
        escape_verbatim(target, &[])
    } else {
        format!("<{}>", escape_verbatim(target, &['<', '>']))
    }
}

/// Text in which only backslashes, entities and the `signs` have a meaning.
pub(super) fn escape_verbatim(text: &str, signs: &[char]) -> String {
    let mut result = String::new();
    for (index, character) in text.char_indices() {
        let rest = &text[index..];
        let is_read = match character {
            '\\' => rest[1..]
                .chars()
                .next()
                .is_none_or(|next| next.is_ascii_punctuation()),
            '&' => is_entity(rest),
            _ => signs.contains(&character),
        };
        if is_read {
            result.push('\\');
        }
        result.push(character);
    }
    result
}

fn code_span(text: &str) -> String {
    let fence = "`".repeat(super::longest_backtick_run(text) + 1);
    // One space on both sides belongs to the fences.
    let looks_padded =
        text.starts_with(' ') && text.ends_with(' ') && !text.trim_matches(' ').is_empty();
    let padding = if text.starts_with('`') || text.ends_with('`') || looks_padded {
        " "
    } else {
        ""
    };
    format!("{fence}{padding}{text}{padding}{fence}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Plain,
    Backslash,
    /// As its number, for a letter or a space that must not touch a mark.
    Entity,
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Char(char, Form),
    Break,
    Open(char, usize),
    Close(char, usize),
    LinkStart(&'static str),
    LinkEnd(String),
    /// Code and Markdown that the editor does not know.
    Raw(String),
}

struct Line {
    tokens: Vec<Token>,
    place: Place,
}

/// A run of one sign in the text, such as `**`.
struct Run {
    sign: char,
    tokens: std::ops::Range<usize>,
    can_open: bool,
    can_close: bool,
    touches_mark: bool,
}

impl Line {
    fn plain(&self, index: usize) -> Option<char> {
        match self.tokens.get(index) {
            Some(Token::Char(character, _)) => Some(*character),
            _ => None,
        }
    }

    fn escape(&mut self, index: usize) {
        if let Some(Token::Char(_, form @ Form::Plain)) = self.tokens.get_mut(index) {
            *form = Form::Backslash;
        }
    }

    /// The character of the result before the token.
    fn before(&self, index: usize) -> Option<char> {
        match self.tokens.get(index.checked_sub(1)?)? {
            Token::Char(_, Form::Entity) => Some(';'),
            Token::Char(character, _) => Some(*character),
            Token::Break => Some(if self.place.is_one_line() { '>' } else { '\n' }),
            Token::Open(sign, _) | Token::Close(sign, _) => Some(*sign),
            Token::LinkStart(text) => text.chars().last(),
            Token::LinkEnd(text) | Token::Raw(text) => text.chars().last(),
        }
    }

    /// The first character of the result at the token.
    fn at(&self, index: usize) -> Option<char> {
        match self.tokens.get(index)? {
            Token::Char(_, Form::Entity) => Some('&'),
            Token::Char(_, Form::Backslash) => Some('\\'),
            Token::Char(character, Form::Plain) => Some(*character),
            Token::Break => Some(if self.place.is_one_line() { '<' } else { ' ' }),
            Token::Open(sign, _) | Token::Close(sign, _) => Some(*sign),
            Token::LinkStart(text) => text.chars().next(),
            Token::LinkEnd(text) | Token::Raw(text) => text.chars().next(),
        }
    }

    /// The text from the token on, as far as nothing else than text follows.
    fn text_from(&self, index: usize) -> String {
        (index..).map_while(|index| self.plain(index)).collect()
    }

    /// `(a)**b**` and `**(a)**b` have no bold text: between a letter and a bracket, the parser
    /// does not see where the mark belongs. With the letter as an entity it does.
    fn part_marks_from_letters(&mut self) {
        for index in 0..self.tokens.len() {
            let (neighbour, needs_part) = match self.tokens[index] {
                Token::Open(sign, _) => {
                    // The marks that open together are one run to the parser.
                    let first = (0..index)
                        .rev()
                        .take_while(|index| matches!(self.tokens[*index], Token::Open(other, _) if other == sign))
                        .last()
                        .unwrap_or(index);
                    let end = (index..)
                        .find(|index| !matches!(self.tokens.get(*index), Some(Token::Open(other, _)) if *other == sign))
                        .unwrap_or(index);
                    // Marks that cross can open before a space, which would make them text.
                    if let Some(Token::Char(character, form)) = self.tokens.get_mut(end)
                        && character.is_whitespace()
                    {
                        *form = Form::Entity;
                    }
                    let inside = self.at(end).is_some_and(is_punctuation);
                    (first.checked_sub(1), sign == '_' || sign == '*' && inside)
                }
                Token::Close(sign, _) => {
                    let first = (0..index)
                        .rev()
                        .take_while(|index| matches!(self.tokens[*index], Token::Close(other, _) if other == sign))
                        .last()
                        .unwrap_or(index);
                    let end = (index..)
                        .find(|index| !matches!(self.tokens.get(*index), Some(Token::Close(other, _)) if *other == sign))
                        .unwrap_or(index);
                    let inside = self.before(first).is_some_and(is_punctuation);
                    (Some(end), sign == '_' || inside)
                }
                _ => continue,
            };
            if needs_part
                && let Some(Token::Char(character, form)) =
                    neighbour.and_then(|index| self.tokens.get_mut(index))
                && !character.is_whitespace()
                && !is_punctuation(*character)
            {
                *form = Form::Entity;
            }
        }
    }

    fn escape_line_starts(&mut self) {
        let Place::Paragraph { begins_item } = self.place else {
            return;
        };
        for start in 0..self.tokens.len() {
            let is_start =
                start == 0 || matches!(self.tokens[start - 1], Token::Break | Token::Char('\n', _));
            if !is_start {
                continue;
            }
            let line = self.line_from(start);
            let is_first = start == 0;
            let is_read = is_first && self.begins_definition()
                || is_first && begins_item && begins_task(&line);
            let signs = if is_read {
                Some(0..1)
            } else {
                read_at_line_start(&line, is_first)
            };
            if let Some(signs) = signs {
                for index in start + signs.start..start + signs.end {
                    self.escape(index);
                }
            }
        }
    }

    /// `[name]: address`, which would be no text at all.
    fn begins_definition(&self) -> bool {
        let text = self.text_from(0);
        text.starts_with('[')
            && text
                .find(']')
                .is_some_and(|end| text[end + 1..].starts_with(':'))
    }

    /// The text at the start of a line. What is no text ends it with a character that has no
    /// meaning there, so that the line does not look like one of marks only.
    fn line_from(&self, start: usize) -> String {
        let mut line = String::new();
        for (index, token) in self.tokens.iter().enumerate().skip(start) {
            match token {
                Token::Break | Token::Char('\n', _) => break,
                Token::Char(character, Form::Plain) => line.push(*character),
                Token::Open(sign, count) | Token::Close(sign, count) if index > start => {
                    line.extend(std::iter::repeat_n(*sign, *count));
                }
                _ => {
                    line.push('x');
                    if index == start {
                        break;
                    }
                }
            }
        }
        line
    }

    /// `*`, `_` and `~` that would mark the text between them.
    fn escape_emphasis(&mut self) {
        let mut runs: Vec<Run> = Vec::new();
        let mut index = 0;
        while index < self.tokens.len() {
            let Some(sign @ ('*' | '_' | '~')) = self.plain(index) else {
                index += 1;
                continue;
            };
            let start = index;
            while self.plain(index) == Some(sign) {
                index += 1;
            }
            let (before, after) = (self.before(start), self.at(index));
            let length = index - start;
            runs.push(Run {
                sign,
                can_open: can_open(sign, length, before, after),
                can_close: can_open(sign, length, after, before),
                touches_mark: before == Some(sign) || after == Some(sign),
                tokens: start..index,
            });
        }
        let is_used = |sign| {
            let is_sign = |token: &Token| matches!(token, Token::Open(other, _) | Token::Close(other, _) if *other == sign);
            self.tokens.iter().any(is_sign)
        };
        let used = ['*', '_', '~'].map(|sign| (sign, is_used(sign)));
        let is_read = |index: usize| {
            let run = &runs[index];
            let matches = |other: &Run| {
                other.sign == run.sign
                    && (run.sign != '~' || other.tokens.len() == run.tokens.len())
            };
            run.touches_mark
                || (run.can_open || run.can_close) && used.contains(&(run.sign, true))
                || run.can_open
                    && runs[index + 1..]
                        .iter()
                        .any(|other| matches(other) && other.can_close)
                || run.can_close
                    && runs[..index]
                        .iter()
                        .any(|other| matches(other) && other.can_open)
        };
        let read = (0..runs.len())
            .filter(|index| is_read(*index))
            .collect::<Vec<_>>();
        for token in read
            .into_iter()
            .flat_map(|index| runs[index].tokens.clone())
        {
            self.escape(token);
        }
    }

    /// Backticks, as soon as there is a second group of them.
    fn escape_code(&mut self) {
        let is_tick = |index: usize| self.plain(index) == Some('`');
        let ticks = (0..self.tokens.len())
            .filter(|index| is_tick(*index))
            .collect::<Vec<_>>();
        let groups = ticks
            .iter()
            .filter(|index| **index == 0 || !is_tick(**index - 1))
            .count();
        let others = self.tokens.iter().any(|token| match token {
            Token::Raw(text) | Token::LinkEnd(text) => text.contains('`'),
            _ => false,
        });
        if groups > 1 || others {
            for index in ticks {
                self.escape(index);
            }
        }
    }

    fn escape_brackets(&mut self) {
        // The brackets in the text of a link have to be pairs.
        let mut start = None;
        for index in 0..self.tokens.len() {
            match self.tokens[index] {
                Token::LinkStart(_) => start = Some(index + 1),
                Token::LinkEnd(_) => {
                    let inside = start.take().unwrap_or(index)..index;
                    // One that is escaped leaves the other of its pair alone.
                    let has_link = inside.clone().any(|index| {
                        self.plain(index) == Some(']') && self.plain(index + 1) == Some('(')
                    });
                    if has_link || !self.has_bracket_pairs(inside.clone()) {
                        for index in inside {
                            if matches!(self.plain(index), Some('[' | ']')) {
                                self.escape(index);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let mut has_start = false;
        for index in 0..self.tokens.len() {
            match self.plain(index) {
                Some('[') => has_start = true,
                Some(']') if has_start && self.at(index + 1) == Some('(') => {
                    // Whether an address follows, or only words in brackets.
                    let rest = self.text_from(index + 1);
                    let is_cut =
                        !rest.contains(')') && index + 1 + rest.chars().count() < self.tokens.len();
                    if is_cut
                        || starts_with(&format!("[x]{rest}"), |event| {
                            matches!(event, Event::Start(Tag::Link { .. }))
                        })
                    {
                        self.escape(index);
                    }
                }
                Some('!') if matches!(self.tokens.get(index + 1), Some(Token::LinkStart(text)) if text.starts_with('[')) =>
                {
                    self.escape(index);
                }
                _ => {}
            }
        }
    }

    fn has_bracket_pairs(&self, range: std::ops::Range<usize>) -> bool {
        let mut depth = 0_i32;
        range.into_iter().all(|index| {
            depth += match self.plain(index) {
                Some('[') => 1,
                Some(']') => -1,
                _ => 0,
            };
            depth >= 0
        }) && depth == 0
    }

    fn escape_tags_and_entities(&mut self) {
        for index in 0..self.tokens.len() {
            let is_read = match self.plain(index) {
                Some('<')
                    if self
                        .at(index + 1)
                        .is_some_and(|c| c.is_ascii_alphabetic() || "/!?".contains(c)) =>
                {
                    let rest = self.text_from(index);
                    let end = index + rest.chars().count();
                    let ends_later = self.tokens[end..].iter().any(|token| match token {
                        Token::Char(character, _) => *character == '>',
                        Token::Raw(text) | Token::LinkEnd(text) => text.contains('>'),
                        _ => false,
                    });
                    ends_later
                        || starts_with(&format!("x{rest}"), |event| {
                            matches!(event, Event::InlineHtml(_) | Event::Start(Tag::Link { .. }))
                        })
                }
                Some('&') => is_entity(&self.text_from(index)),
                _ => false,
            };
            if is_read {
                self.escape(index);
            }
        }
    }

    /// The signs that end a heading or a cell.
    fn escape_ends(&mut self) {
        match self.place {
            Place::Heading => {
                let end = self.tokens.len();
                let count = (0..end)
                    .rev()
                    .take_while(|index| self.plain(*index) == Some('#'))
                    .count();
                let start = end - count;
                if count > 0 && self.before(start).is_none_or(char::is_whitespace) {
                    self.escape(start);
                }
            }
            Place::Cell => {
                for index in 0..self.tokens.len() {
                    if self.plain(index) == Some('|') {
                        self.escape(index);
                    }
                }
            }
            Place::Paragraph { .. } => {}
        }
    }

    fn escape_backslashes(&mut self) {
        for index in (0..self.tokens.len()).rev() {
            if self.plain(index) == Some('\\')
                && self
                    .at(index + 1)
                    .is_some_and(|next| next == '\n' || next.is_ascii_punctuation())
            {
                self.escape(index);
            }
        }
    }

    fn render(&self) -> String {
        let verbatim = |text: &str| match self.place {
            Place::Cell => text.replace('|', "\\|"),
            _ => text.to_owned(),
        };
        let mut result = String::new();
        for (index, token) in self.tokens.iter().enumerate() {
            // A tag alone in the first line would make HTML of the whole paragraph.
            let ends_tag = !self.place.is_one_line()
                && result.starts_with('<')
                && self.tokens[..index]
                    .iter()
                    .all(|token| matches!(token, Token::Raw(_)));
            match token {
                Token::Char('\n', _) if ends_tag => result.push_str("&#32;\n"),
                Token::Break if ends_tag => result.push_str("\\\n"),
                Token::Char(character, form) => match form {
                    Form::Plain => result.push(*character),
                    Form::Backslash => result.extend(['\\', *character]),
                    Form::Entity => result.push_str(&format!("&#{};", u32::from(*character))),
                },
                Token::Break if self.place.is_one_line() => result.push_str("<br>"),
                // Two spaces on an empty line would end the paragraph.
                Token::Break if result.is_empty() || result.ends_with('\n') => {
                    result.push_str("\\\n")
                }
                Token::Break => result.push_str("  \n"),
                Token::Open(sign, count) | Token::Close(sign, count) => {
                    result.extend(std::iter::repeat_n(*sign, *count));
                }
                Token::LinkStart(text) => result.push_str(text),
                Token::LinkEnd(text) | Token::Raw(text) => result.push_str(&verbatim(text)),
            }
        }
        result
    }
}

fn ends_word(rest: &str) -> bool {
    rest.is_empty() || rest.starts_with([' ', '\t'])
}

fn is_link(mark: &ComponentMark) -> bool {
    mark.kind.0 == "link"
}

/// The box of a task at the start of a list item.
fn begins_task(line: &str) -> bool {
    ["[ ]", "[\t]", "[x]", "[X]"]
        .iter()
        .any(|task| line.strip_prefix(task).is_some_and(ends_word))
}

/// The characters at the start of `line` that would make another block of it.
fn read_at_line_start(line: &str, is_first: bool) -> Option<std::ops::Range<usize>> {
    let first = line.chars().next()?;
    let length = line
        .chars()
        .take_while(|character| *character == first)
        .count();
    // An empty item cannot interrupt a paragraph.
    let starts_item =
        |rest: &str| ends_word(rest) && (is_first || !rest.trim_matches([' ', '\t']).is_empty());
    let has_only = |signs: &[char]| {
        line.chars()
            .all(|c| signs.contains(&c) || c == ' ' || c == '\t')
    };
    let is_rule =
        matches!(first, '-' | '*' | '_') && has_only(&[first]) && line.matches(first).count() > 2;
    // Under a line of text: a heading, or the second line of a table.
    let is_underline = !is_first
        && (first == '=' && has_only(&['=']) || line.contains('-') && has_only(&['-', ':', '|']));
    let is_block = is_rule
        || is_underline
        || match first {
            '#' => length <= 6 && ends_word(&line[length..]),
            '>' => true,
            '-' | '+' | '*' => starts_item(&line[1..]),
            '<' => starts_with(line, |event| matches!(event, Event::Start(Tag::HtmlBlock))),
            _ => false,
        };
    if is_block {
        return Some(0..1);
    }
    if first == '~' && length > 2 || first == '`' && length > 2 && !line[length..].contains('`') {
        return Some(0..length);
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let number = line[..digits].parse::<u32>().ok().filter(|_| digits < 10)?;
    let rest = line[digits..].strip_prefix(['.', ')'])?;
    (starts_item(rest) && (is_first || number == 1)).then_some(digits..digits + 1)
}

/// Whether a run of signs can open marks, with the neighbours swapped whether it can close them.
/// The rules of the parser, see `delim_run_can_open` in pulldown-cmark.
fn can_open(sign: char, length: usize, before: Option<char>, after: Option<char>) -> bool {
    let Some(after) = after.filter(|after| !after.is_whitespace()) else {
        return false;
    };
    let is_part_of_word = sign == '*' && !is_punctuation(after) || sign == '~' && length > 1;
    is_part_of_word || before.is_none_or(|before| before.is_whitespace() || is_punctuation(before))
}

/// The parser has its own table of punctuation, so ask it about characters outside of ASCII.
fn is_punctuation(character: char) -> bool {
    if character.is_ascii() || character.is_alphanumeric() || character.is_whitespace() {
        return character.is_ascii_punctuation();
    }
    !Parser::new(&format!("a*{character}*"))
        .any(|event| matches!(event, Event::Start(Tag::Emphasis)))
}

fn is_entity(text: &str) -> bool {
    let Some(end) = text.find(';') else {
        return false;
    };
    let typed = &text[..=end];
    let is_name = |character: char| character.is_ascii_alphanumeric() || character == '#';
    typed[1..end].chars().all(is_name) && {
        let read = Parser::new(typed).filter_map(|event| match event {
            Event::Text(text) => Some(text.into_string()),
            _ => None,
        });
        read.collect::<String>() != typed
    }
}

/// Whether the parser finds such a thing in the text before it finds other text.
fn starts_with(text: &str, is_found: impl Fn(&Event) -> bool) -> bool {
    // Links and tags read a line end as a space. As one line, no later line makes a heading of it.
    Parser::new(&text.replace('\n', " "))
        .skip_while(|event| {
            matches!(event, Event::Start(Tag::Paragraph))
                || matches!(event, Event::Text(text) if &**text == "x")
        })
        .next()
        .is_some_and(|event| is_found(&event))
}
