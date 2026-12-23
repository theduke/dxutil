//! What others changed in a text while someone composed in it.
use super::text::common_ends;
use unicode_segmentation::UnicodeSegmentation;

/// A run in which two versions of a text differ: `start..end` of the first
/// became `inserted`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    pub start: usize,
    pub end: usize,
    pub inserted: Vec<char>,
}
impl Change {
    /// Everything between the first and the last difference.
    pub fn between(before: &[char], after: &[char]) -> Self {
        let (start, kept) = common_ends(before, after);
        Self {
            start,
            end: before.len() - kept,
            inserted: after[start..after.len() - kept].to_vec(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.start == self.end && self.inserted.is_empty()
    }
    fn overlaps(&self, other: &Self) -> bool {
        self.start < other.end && self.end > other.start
    }
}

/// All runs that others changed, found word by word and in order.
pub(crate) struct Changes<'a> {
    before: &'a [char],
    runs: Vec<Change>,
    whole: Change,
}
impl<'a> Changes<'a> {
    pub fn between(before: &'a [char], after: &[char]) -> Self {
        let (old, new) = (words(before), words(after));
        let (first, kept) = common_ends(&old, &new);
        let old_rest = &old[first..old.len() - kept];
        let new_rest = &new[first..new.len() - kept];
        let runs = if old_rest.len().saturating_mul(new_rest.len()) > MAX_WORD_COMPARISONS {
            vec![Change::between(before, after)]
        } else {
            let start = old[..first].iter().map(Vec::len).sum();
            word_changes(start, old_rest, new_rest)
        };
        Self {
            before,
            runs,
            whole: Change::between(before, after),
        }
    }
    /// Where a place in the text is once these changes are made. A place
    /// within what they replaced moves behind it.
    fn moved(&self, at: usize) -> usize {
        self.runs.iter().fold(at, |moved, run| {
            if at >= run.end {
                moved + run.inserted.len() - (run.end - run.start)
            } else if at > run.start {
                moved + run.inserted.len() - (at - run.start)
            } else {
                moved
            }
        })
    }
    /// `change` for the text that these changes made. Where both changed the
    /// same words, the words of both are kept whole.
    pub fn rebase(&self, change: &Change) -> Change {
        // The same edit may look like one change here and like several there.
        if self.whole == *change || self.runs.contains(change) {
            let start = self.moved(change.end);
            return Change {
                start,
                end: start,
                inserted: Vec::new(),
            };
        }
        let Some(run) = self.runs.iter().rfind(|run| change.overlaps(run)) else {
            let start = self.moved(change.start);
            return Change {
                start,
                end: start + change.end - change.start,
                inserted: change.inserted.clone(),
            };
        };
        let (from, to) = self.whole_words(change);
        let start = self.moved(self.word_end(run.end).max(to));
        let mut inserted = self.before[from..change.start].to_vec();
        inserted.extend(&change.inserted);
        inserted.extend(&self.before[change.end..to]);
        Change {
            start,
            end: start,
            inserted,
        }
    }
    /// Where a caret goes that stood at `caret` in the text `change` made.
    pub fn caret_after(&self, change: &Change, caret: usize) -> usize {
        let made = self.rebase(change);
        let written = change.start + change.inserted.len();
        if caret < change.start {
            self.moved(caret)
        } else if caret > written {
            let behind = self.moved(caret - written + change.end);
            behind + made.inserted.len() - (made.end - made.start)
        } else if made.inserted.len() > change.inserted.len() {
            let completed = change.start - self.whole_words(change).0;
            made.start + completed + caret - change.start
        } else {
            made.start + made.inserted.len().min(caret - change.start)
        }
    }
    /// What `change` replaces, extended to whole words. Text that was only
    /// added is whole already.
    fn whole_words(&self, change: &Change) -> (usize, usize) {
        if change.start == change.end || change.inserted.is_empty() {
            return (change.start, change.end);
        }
        let start = word_bounds(self.before)
            .take_while(|bound| *bound <= change.start)
            .last();
        (start.unwrap_or(change.start), self.word_end(change.end))
    }
    fn word_end(&self, at: usize) -> usize {
        word_bounds(self.before)
            .find(|bound| *bound >= at)
            .unwrap_or(at)
    }
}

/// Comparing takes as many steps as one text has words times those of the
/// other. Beyond this, everything between the first and the last difference
/// counts as changed.
const MAX_WORD_COMPARISONS: usize = 1_000_000;

fn words(text: &[char]) -> Vec<Vec<char>> {
    let text: String = text.iter().collect();
    text.split_word_bounds()
        .map(|word| word.chars().collect())
        .collect()
}
fn word_bounds(text: &[char]) -> impl Iterator<Item = usize> {
    let ends = words(text).into_iter().scan(0, |at, word| {
        *at += word.len();
        Some(*at)
    });
    std::iter::once(0).chain(ends)
}

/// The runs between the words both lists have in common. The first word
/// begins at `at`.
fn word_changes(mut at: usize, old: &[Vec<char>], new: &[Vec<char>]) -> Vec<Change> {
    // How many words the rests from here on have in common.
    let width = new.len() + 1;
    let mut common = vec![0u32; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i * width + j] = if old[i] == new[j] {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let mut runs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        let (from_i, from_j) = (i, j);
        while (i < old.len() || j < new.len()) && old.get(i) != new.get(j) {
            let skip_old = j == new.len()
                || i < old.len() && common[(i + 1) * width + j] >= common[i * width + j + 1];
            if skip_old {
                i += 1;
            } else {
                j += 1;
            }
        }
        let replaced = old[from_i..i].concat();
        let run = Change::between(&replaced, &new[from_j..j].concat());
        if !run.is_empty() {
            runs.push(Change {
                start: at + run.start,
                end: at + run.end,
                inserted: run.inserted,
            });
        }
        at += replaced.len();
        while i < old.len() && old.get(i) == new.get(j) {
            at += old[i].len();
            i += 1;
            j += 1;
        }
    }
    runs
}
