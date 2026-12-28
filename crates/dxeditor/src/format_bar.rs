//! Formats a text from buttons that stand outside of its editor, such as in the foot of a dialog.
use crate::{
    AttributeMap, ComponentMark,
    component_editor::ComponentEditorHandle,
    engine::{Command, ui_state::EditorUiState},
};
use dioxus::prelude::*;

/// What a button of a [`FormatBar`] does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFormat {
    Bold,
    Italic,
    Code,
    BulletedList,
    Todo,
    /// Asks for the address of the marked text.
    Link,
}

enum Kind {
    Mark(&'static str),
    Block(&'static str),
    Menu(&'static str),
}

impl TextFormat {
    const fn kind(self) -> Kind {
        match self {
            Self::Bold => Kind::Mark("bold"),
            Self::Italic => Kind::Mark("italic"),
            Self::Code => Kind::Mark("code"),
            Self::BulletedList => Kind::Block("bulleted_list_item"),
            Self::Todo => Kind::Block("todo"),
            Self::Link => Kind::Menu("link"),
        }
    }

    fn is_on(self, ui: &EditorUiState) -> bool {
        let selection = &ui.selection;
        match self.kind() {
            Kind::Mark(kind) => selection
                .active_marks
                .iter()
                .any(|mark| mark.kind.0 == kind),
            Kind::Block(kind) => selection.kind.as_deref() == Some(kind),
            Kind::Menu(_) => selection.link.is_some(),
        }
    }

    /// A second time takes it back.
    fn command(self, ui: &EditorUiState) -> Command {
        match self.kind() {
            Kind::Mark(kind) => Command::ToggleMark(ComponentMark::new(kind)),
            Kind::Menu(menu) => Command::OpenMenu(menu.into()),
            Kind::Block(_) if self.is_on(ui) => Command::TurnInto {
                kind: "paragraph".into(),
                attrs: AttributeMap::new(),
            },
            Kind::Block(kind) => Command::TurnInto {
                kind: kind.into(),
                attrs: match self {
                    Self::Todo => AttributeMap::from_iter([("checked".into(), false.into())]),
                    _ => AttributeMap::new(),
                },
            },
        }
    }
}

#[derive(Clone, PartialEq)]
struct Connected {
    ui: Signal<EditorUiState>,
    editor: ComponentEditorHandle,
}

/// Connects buttons with the editor below the same provider. The host draws the buttons; let a
/// press on them leave the focus where it is.
#[derive(Clone, Copy, PartialEq)]
pub struct FormatBar {
    connected: Signal<Option<Connected>>,
    shown: Memo<bool>,
}

/// Provides a [`FormatBar`] to the one editor that stands below this component. `shown`: whether
/// the host draws the buttons. For a finger the editor then has no bar of its own.
pub fn use_format_bar(shown: bool) -> FormatBar {
    let bar = FormatBar {
        connected: use_signal(|| None),
        shown: use_memo(use_reactive!(|shown| shown)),
    };
    use_context_provider(|| bar)
}

/// Whether buttons of the host around the editor format its text.
#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub(crate) fn use_is_formatted_outside() -> bool {
    use_hook(try_consume_context::<FormatBar>).is_some_and(|bar| (bar.shown)())
}

impl FormatBar {
    /// Whether an editor is there. A text that is shown as its source has none.
    pub fn is_ready(self) -> bool {
        self.connected.read().is_some()
    }

    /// Whether the text at the caret has it.
    pub fn is_on(self, format: TextFormat) -> bool {
        let connected = self.connected.read();
        connected.as_ref().is_some_and(|connected| {
            let ui = connected.ui.read();
            ui.focused && format.is_on(&ui)
        })
    }

    /// Whether it does something now: a link needs a marked text.
    pub fn is_enabled(self, format: TextFormat) -> bool {
        let connected = self.connected.read();
        connected.as_ref().is_some_and(|connected| {
            let ui = connected.ui.read();
            let has_text = !ui.selection.collapsed || ui.selection.link.is_some();
            !ui.read_only && (format != TextFormat::Link || has_text)
        })
    }

    /// Gives it to the marked text or takes it back. The editor gets the focus.
    pub fn toggle(self, format: TextFormat) {
        let Some(connected) = self.connected.peek().clone() else {
            return;
        };
        let (command, focused) = {
            let ui = connected.ui.peek();
            (format.command(&ui), ui.focused)
        };
        if !focused {
            connected.editor.run(Command::Focus);
        }
        connected.editor.run(command);
    }
}

/// Tells the bar around the editor, if there is one, about it.
pub(crate) fn use_connection(ui: Signal<EditorUiState>, editor: &ComponentEditorHandle) {
    let bar = use_hook(try_consume_context::<FormatBar>);
    let own = Connected {
        ui,
        editor: editor.clone(),
    };
    let connected = own.clone();
    use_effect(move || {
        if let Some(mut bar) = bar {
            bar.connected.set(Some(connected.clone()));
        }
    });
    use_drop(move || {
        let Some(FormatBar {
            connected: mut bar, ..
        }) = bar
        else {
            return;
        };
        // Another editor may have come in its place already.
        if bar.try_peek().is_ok_and(|now| now.as_ref() == Some(&own)) {
            bar.set(None);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        EditorCatalog,
        engine::{EditorEngine, EngineInput, EngineOptions, Profile, model},
    };

    #[test]
    fn a_second_press_takes_the_format_back() {
        let mut block = crate::ComponentNode::new("paragraph");
        block.content = vec![crate::ComponentNode::text("Order a line")];
        let mut engine = EditorEngine::new(
            model::document(vec![model::block_node(block)]),
            &EditorCatalog::markdown_notes(),
            Profile::MarkdownNotes,
            EngineOptions::default(),
        )
        .unwrap();
        engine.handle(EngineInput::Command(Command::SelectAll));
        for format in [
            TextFormat::Bold,
            TextFormat::Italic,
            TextFormat::Code,
            TextFormat::BulletedList,
            TextFormat::Todo,
        ] {
            for on in [true, false] {
                let command = format.command(&engine.ui_state());
                engine.handle(EngineInput::Command(command));
                assert_eq!(format.is_on(&engine.ui_state()), on, "{format:?}");
            }
        }
    }
}
