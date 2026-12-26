use super::edit;
use crate::{
    FindQuery, HighlightSession, find_matches,
    lines::{self, Marks, RenderedLine},
};
use std::ops::Range;

/// Longer texts have no colours, so that a key never waits.
const COLOURED: usize = 512 * 1024;

/// All that is computed from the text. It is brought up to date while the field is drawn, so
/// a key only costs what has changed.
#[derive(Default)]
pub(super) struct Buffer {
    language: String,
    text: String,
    session: Option<HighlightSession>,
    pub lines: Vec<Range<usize>>,
    /// Of the longest line.
    pub cells: usize,
    query: Option<FindQuery>,
    pub found: Vec<Range<usize>>,
    pub capped: bool,
}

impl Buffer {
    pub fn update(&mut self, text: &str, language: &str, query: Option<&FindQuery>) {
        let new_text = self.lines.is_empty() || self.text != text;
        if new_text || self.language != language {
            self.colour(text, language);
            self.language = language.to_owned();
        }
        if new_text {
            self.text = text.to_owned();
            self.lines = lines::index(text);
            let cells = |line: &Range<usize>| edit::cells(&text[line.clone()]);
            self.cells = self.lines.iter().map(cells).max().unwrap_or(0);
        }
        if new_text || self.query.as_ref() != query {
            self.query = query.cloned();
            (self.found, self.capped) =
                query.map_or_else(Default::default, |query| find_matches(text, query));
        }
    }

    fn colour(&mut self, text: &str, language: &str) {
        if text.len() > COLOURED {
            self.session = None;
            return;
        }
        if self.language == language
            && let Some(session) = &mut self.session
        {
            let edit = edit::change(session.text(), text);
            if session.apply_edit(edit).is_ok() {
                return;
            }
        }
        self.session = HighlightSession::new(language, text).ok();
    }

    /// The index of the line with this byte.
    pub fn line_of(&self, byte: usize) -> usize {
        let after = self.lines.partition_point(|line| line.start <= byte);
        after.saturating_sub(1)
    }

    pub fn rows(&self, range: Range<usize>, active: Option<usize>) -> Vec<RenderedLine> {
        if range.is_empty() {
            return Vec::new();
        }
        let shown = &self.lines[range.clone()];
        let bytes = shown[0].start..shown[shown.len() - 1].end;
        let spans = self
            .session
            .as_ref()
            .and_then(|session| session.highlight(bytes).ok())
            .unwrap_or_default();
        let marks = Marks {
            matches: &self.found,
            active,
        };
        lines::render(&self.text, shown, range.start, &spans, marks)
    }
}
