//! A field for code: a text area of the platform, with the colours painted behind it.
mod buffer;
mod edit;

use crate::{
    CodeFind, FindSummary, LineTarget, browser, editor::byte_of, lines::Mark, styles::Style,
};
use buffer::Buffer;
use dioxus::html::geometry::PixelsVector2D;
use dioxus::prelude::*;
use edit::{Typed, cells};
use std::{cell::RefCell, ops::Range, rc::Rc};

const LINE_HEIGHT: usize = 20;
const OVERSCAN: usize = 12;
/// Above the first line and below the last one.
const PADDING: usize = 6;

/// A line with a problem.
#[derive(Clone, Debug, PartialEq)]
pub struct LineMark {
    /// Where, from 1. With a column, the word there is underlined.
    pub at: LineTarget,
    pub message: String,
}

/// A place in a text. Line and column count from 1, the column in letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub byte: usize,
    pub line: u32,
    pub column: u32,
}

/// Asks and moves the caret of a [`CodeInput`]. Ranges are bytes of its text.
///
/// In a browser (feature `web`) the caret is that of the element. Elsewhere nobody tells it,
/// and the end of the last change stands in for it.
#[derive(Clone, Copy, PartialEq)]
pub struct CodeInputHandle {
    area: Signal<Option<Rc<MountedData>>>,
    scroller: Signal<Option<Rc<MountedData>>>,
    text: CopyValue<String>,
    changed: CopyValue<usize>,
    on_input: CopyValue<Option<EventHandler<String>>>,
    /// Line and cell of `at_caret`.
    slot: Signal<(usize, usize)>,
}

/// A handle that lives as long as the calling component.
pub fn use_code_input() -> CodeInputHandle {
    CodeInputHandle {
        area: use_signal(|| None),
        scroller: use_signal(|| None),
        text: use_hook(|| CopyValue::new(String::new())),
        changed: use_hook(|| CopyValue::new(0)),
        on_input: use_hook(|| CopyValue::new(None)),
        slot: use_signal(|| (0, 0)),
    }
}

impl CodeInputHandle {
    /// The marked part, empty at the caret.
    pub fn marked(&self) -> Range<usize> {
        let text = self.text.peek();
        let area = self.area.peek().clone();
        area.and_then(|area| browser::marked(&area, &text))
            .unwrap_or_else(|| {
                let mut at = (*self.changed.peek()).min(text.len());
                while !text.is_char_boundary(at) {
                    at -= 1;
                }
                at..at
            })
    }

    pub fn caret(&self) -> Place {
        let byte = self.marked().end;
        let text = self.text.peek();
        let line = text[..byte].rfind('\n').map_or(0, |at| at + 1);
        Place {
            byte,
            line: text[..byte].matches('\n').count() as u32 + 1,
            column: text[line..byte].chars().count() as u32 + 1,
        }
    }

    pub fn text_before_caret(&self) -> String {
        let end = self.marked().end;
        self.text.peek()[..end].to_owned()
    }

    /// Puts `at_caret` of the field where the caret is now.
    pub fn mark_caret(mut self) {
        let before = self.text_before_caret();
        let line = before.rfind('\n').map_or(0, |at| at + 1);
        self.slot
            .set((before.matches('\n').count(), cells(&before[line..])));
    }

    /// Types `new` over a part, with the caret behind it. It can be undone like typing.
    pub fn type_over(self, range: Range<usize>, new: impl Into<String>) {
        self.apply(Typed::new(range, new.into()));
    }

    fn apply(mut self, typed: Typed) {
        let text = self.text.peek().clone();
        if browser::HERE {
            if let Some(area) = self.area.peek().clone() {
                browser::type_over(&area, &text, typed.range, typed.text, typed.then);
            }
            return;
        }
        let handler = *self.on_input.peek();
        if let Some(handler) = handler {
            let next = typed.apply(&text);
            self.changed.set(typed.then.end);
            self.text.set(next.clone());
            handler.call(next);
        }
    }

    /// Focus there, with the line in the middle.
    pub fn go_to(self, target: LineTarget) {
        spawn(async move {
            let byte = byte_of(&self.text.peek(), &target);
            self.show_line(self.text.peek()[..byte].matches('\n').count())
                .await;
            let area = self.area.peek().clone();
            if let Some(area) = area {
                if browser::HERE {
                    browser::mark(&area, &self.text.peek(), byte..byte);
                } else {
                    let _ = area.set_focus(true).await;
                }
            }
        });
    }

    pub fn focus(self) {
        let area = self.area.peek().clone();
        if let Some(area) = area {
            spawn(async move {
                let _ = area.set_focus(true).await;
            });
        }
    }

    async fn show_line(self, line: usize) {
        let Some(view) = self.scroller.peek().clone() else {
            return;
        };
        let height = match view.get_client_rect().await {
            Ok(rect) => rect.size.height,
            Err(_) => return,
        };
        let top = (PADDING + line * LINE_HEIGHT) as f64;
        let offset = view.get_scroll_offset().await.map_or(0.0, |at| at.y);
        if top >= offset && top + LINE_HEIGHT as f64 <= offset + height {
            return;
        }
        let top = (top - height / 2.0).max(0.0);
        let _ = view
            .scroll(PixelsVector2D::new(0.0, top), ScrollBehavior::Instant)
            .await;
    }
}

/// A text area for code, with line numbers, colours, marks at lines and find.
///
/// In a browser Tab and Shift+Tab move lines in and out, and after Escape they move the focus;
/// elsewhere they always move the focus. It is as high as its text, within `lines`, and draws
/// only the lines that are in view.
#[component]
pub fn CodeInput(
    value: String,
    /// Without it the text can only be read.
    #[props(default)]
    on_input: Option<EventHandler<String>>,
    /// A name of [`crate::languages`]. Others stay without colours.
    #[props(default)]
    language: String,
    #[props(default)] label: Option<String>,
    #[props(default)] marks: Vec<LineMark>,
    #[props(default)] find: Option<CodeFind>,
    #[props(default)] on_find: Option<EventHandler<FindSummary>>,
    #[props(default)] handle: Option<CodeInputHandle>,
    /// Gets each key first. Whoever uses one prevents its default.
    #[props(default)]
    onkeydown: Option<EventHandler<KeyboardEvent>>,
    /// The pointer has moved the caret, or the focus has left.
    #[props(default)]
    on_leave: Option<EventHandler<()>>,
    #[props(default)] read_only: bool,
    /// It has at least and at most the height of this many lines.
    #[props(default = (6, 24))]
    lines: (usize, usize),
    /// Drawn without a size where [`CodeInputHandle::mark_caret`] has seen the caret, to hang
    /// a list of suggestions on.
    #[props(default)]
    at_caret: Option<Element>,
    /// The id of that list, while it is open, and of its active row.
    #[props(default)]
    controls: Option<String>,
    #[props(default)] active_descendant: Option<String>,
) -> Element {
    let own = use_code_input();
    let mut handle = handle.unwrap_or(own);
    let read_only = read_only || on_input.is_none();
    if *handle.text.peek() != value {
        handle.text.set(value.clone());
    }
    handle.on_input.set(on_input);

    let buffer = use_hook(|| Rc::new(RefCell::new(Buffer::default())));
    let query = find.as_ref().map(|find| &find.query);
    buffer.borrow_mut().update(&value, &language, query);
    let buffer = buffer.borrow();

    let summary = FindSummary {
        count: buffer.found.len(),
        capped: buffer.capped,
    };
    use_effect(use_reactive((&summary,), move |(summary,)| {
        if let Some(on_find) = on_find {
            on_find.call(summary);
        }
    }));
    let active = find
        .as_ref()
        .filter(|_| summary.count > 0)
        .map(|find| find.active % summary.count);
    let active_line = active.map(|active| buffer.line_of(buffer.found[active].start));
    // Another query or step, not a change of the text, brings its place into view.
    let mut shown = use_hook(|| CopyValue::new(None::<CodeFind>));
    use_effect(use_reactive((&find, &active_line), move |(find, line)| {
        if *shown.peek() == find {
            return;
        }
        shown.set(find);
        if let Some(line) = line {
            spawn(async move { handle.show_line(line).await });
        }
    }));

    let mut top = use_signal(|| 0usize);
    let mut rows_in_view = use_signal(|| lines.1);
    let count = buffer.lines.len();
    let first = top().min(count - 1).saturating_sub(OVERSCAN);
    let last = (first + rows_in_view() + OVERSCAN * 2).min(count);
    let rows = buffer.rows(first..last, active);
    let marked: Vec<(usize, String, Option<(usize, usize)>)> = marks
        .iter()
        .map(|mark| {
            let line = (mark.at.line.max(1) as usize - 1).min(count - 1);
            let word = mark.at.column.map(|column| {
                let text = &value[buffer.lines[line].clone()];
                word_cells(text, column.max(1) as usize - 1)
            });
            (line, mark.message.clone(), word)
        })
        .collect();
    let digits = count.to_string().len().max(2);
    let height = count * LINE_HEIGHT + PADDING * 2;
    let limits = |lines: usize| lines.max(1) * LINE_HEIGHT + PADDING * 2;
    let (slot_line, slot_cell) = (handle.slot)();

    let mut leaving = use_hook(|| CopyValue::new(false));
    let keydown = move |event: KeyboardEvent| {
        if let Some(onkeydown) = onkeydown {
            onkeydown.call(event.clone());
            if !event.default_action_enabled() {
                return;
            }
        }
        let modifiers = event.modifiers();
        let plain = !modifiers.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::META);
        let was_leaving = leaving.replace(event.key() == Key::Escape);
        if !browser::HERE || read_only || !plain || event.is_composing() {
            return;
        }
        let text = handle.text.peek();
        let typed = match event.key() {
            Key::Tab if was_leaving => return,
            Key::Tab if modifiers.shift() => {
                event.prevent_default();
                edit::outdent(&text, handle.marked())
            }
            Key::Tab => Some(edit::indent(&text, handle.marked())),
            Key::Enter if !modifiers.shift() => edit::new_line(&text, handle.marked()),
            // Shift comes before the Tab it belongs to.
            Key::Shift => {
                leaving.set(was_leaving);
                None
            }
            _ => None,
        };
        drop(text);
        if let Some(typed) = typed {
            event.prevent_default();
            handle.apply(typed);
        }
    };
    rsx! {
        Style {}
        div {
            class: "dxhighlight dxhighlight-field",
            style: "min-height:{limits(lines.0)}px;max-height:{limits(lines.1.max(lines.0))}px",
            "data-read-only": read_only,
            "data-line-count": "{count}",
            onmounted: move |event| handle.scroller.set(Some(event.data())),
            onscroll: move |event| {
                let line = event.scroll_top().max(0.0) as usize / LINE_HEIGHT;
                if *top.peek() != line {
                    top.set(line);
                }
                let rows = (event.client_height().max(0) as usize).div_ceil(LINE_HEIGHT).max(lines.1);
                if *rows_in_view.peek() != rows {
                    rows_in_view.set(rows);
                }
            },
            div {
                class: "dxhighlight-sheet",
                style: "height:{height}px;min-width:calc({digits + buffer.cells + 6}ch + 24px)",
                div {
                    class: "dxhighlight-gutter", aria_hidden: "true", style: "width:calc({digits}ch + 24px)",
                    div { class: "dxhighlight-window", style: "top:{PADDING + first * LINE_HEIGHT}px",
                        for number in first + 1..=last {
                            div {
                                key: "{number}", class: "dxhighlight-count",
                                "data-marked": marked.iter().any(|(line, ..)| line + 1 == number),
                                title: marked.iter().find(|(line, ..)| line + 1 == number).map(|(_, message, _)| message.clone()),
                                "{number}"
                            }
                        }
                    }
                }
                div { class: "dxhighlight-ground",
                    pre { class: "dxhighlight-window", aria_hidden: "true", style: "top:{PADDING + first * LINE_HEIGHT}px",
                        for row in rows {
                            div {
                                key: "{row.number}", class: "dxhighlight-line",
                                "data-marked": marked.iter().any(|(line, ..)| line + 1 == row.number),
                                for part in row.parts {
                                    if part.mark == Mark::None {
                                        span { class: part.class, "{part.text}" }
                                    } else {
                                        span {
                                            class: "{part.class} dxhighlight-match",
                                            "data-active": if part.mark == Mark::Active { "true" } else { "false" },
                                            "{part.text}"
                                        }
                                    }
                                }
                                for (_, _, word) in marked.iter().filter(|(line, ..)| line + 1 == row.number) {
                                    if let Some((start, length)) = word {
                                        span { class: "dxhighlight-wrong", style: "left:{start}ch;width:{length}ch" }
                                    }
                                }
                            }
                        }
                    }
                    textarea {
                        class: "dxhighlight-area",
                        style: "padding:{PADDING}px 0",
                        aria_label: label.unwrap_or_else(|| "Code".into()),
                        aria_controls: controls.clone(),
                        aria_autocomplete: controls.map(|_| "list"),
                        aria_activedescendant: active_descendant,
                        aria_invalid: (!marks.is_empty()).then_some("true"),
                        spellcheck: false, autocapitalize: "off", autocomplete: "off", "autocorrect": "off",
                        wrap: "off",
                        readonly: read_only,
                        value,
                        onmounted: move |event| handle.area.set(Some(event.data())),
                        oninput: move |event| {
                            let next = event.value();
                            let edit = edit::change(&handle.text.peek(), &next);
                            handle.changed.set(edit.range.start + edit.replacement.len());
                            handle.text.set(next.clone());
                            if let Some(on_input) = on_input {
                                on_input.call(next);
                            }
                        },
                        onkeydown: keydown,
                        onmousedown: move |_| if let Some(on_leave) = on_leave { on_leave.call(()) },
                        onblur: move |_| {
                            leaving.set(false);
                            if let Some(on_leave) = on_leave {
                                on_leave.call(());
                            }
                        },
                    }
                    if let Some(at_caret) = at_caret {
                        div {
                            class: "dxhighlight-caret",
                            style: "top:{PADDING + slot_line * LINE_HEIGHT}px;left:{slot_cell}ch",
                            {at_caret}
                        }
                    }
                }
            }
        }
    }
}

/// The cells of the word at a letter of a line, at least one: `(start, length)`.
fn word_cells(line: &str, letter: usize) -> (usize, usize) {
    let start = line
        .char_indices()
        .nth(letter)
        .map_or(line.len(), |(at, _)| at);
    let word = |char: char| char.is_alphanumeric() || char == '_';
    let rest = &line[start..];
    let length = rest.find(|char| !word(char)).unwrap_or(rest.len());
    let from = cells(&line[..start]);
    (from, (cells(&line[..start + length]) - from).max(1))
}
