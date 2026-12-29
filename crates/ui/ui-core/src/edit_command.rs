//! [`EditCommand`]: what a person does to the text of the field they are in, or to what is selected, as commands a menu, a toolbar or a button runs.

use std::borrow::Cow;

use i18n_core::{Catalog, Entry, Message, locale_tag, translate_with_override};
use platform_core::KeySequence;

use crate::{CommandSet, DeclaredCommand};

/// The commands of an Edit menu: `item command:EditCommand::Copy` works, shows its keys and is disabled while there is nothing to copy without the application binding anything.
///
/// The field that has the keyboard answers `Cut`, `Copy`, `Paste` and `SelectAll`, or the one that had it before the menu or the toolbar took it; `Copy` and `SelectAll` act on the text selected outside every field where the field has nothing to copy. A box of the application's that [binds](crate::commands_from) one nearer than that answers it instead, as a canvas does whose shapes are cut and copied. `Paste` is disabled where the clipboard is read only as the person pastes ([`Clipboard::reads_on_demand`](services_core::Clipboard::reads_on_demand)), in a browser and a terminal.
///
/// A field keeps no history, so `Undo` and `Redo` are the application's to bind, and disabled while it does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditCommand {
    /// Takes the last change back.
    Undo,
    /// Makes again the change last taken back.
    Redo,
    /// Puts what is selected on the clipboard and takes it out.
    Cut,
    /// Puts what is selected on the clipboard.
    Copy,
    /// Puts what the clipboard holds in place of the selection, or at the caret.
    Paste,
    /// Selects everything.
    SelectAll,
}

impl DeclaredCommand for EditCommand {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Undo => "edit.undo",
            Self::Redo => "edit.redo",
            Self::Cut => "edit.cut",
            Self::Copy => "edit.copy",
            Self::Paste => "edit.paste",
            Self::SelectAll => "edit.select_all",
        })
    }

    fn label(&self) -> String {
        let key = match self {
            Self::Undo => UNDO,
            Self::Redo => REDO,
            Self::Cut => CUT,
            Self::Copy => COPY,
            Self::Paste => PASTE,
            Self::SelectAll => SELECT_ALL,
        };
        translate_with_override(NAMESPACE, &CATALOG, key, &[])
    }

    fn keys(&self) -> Vec<KeySequence> {
        vec![shortcut(match self {
            Self::Undo => "Mod+Z",
            Self::Redo => "Mod+Shift+Z",
            Self::Cut => "Mod+X",
            Self::Copy => "Mod+C",
            Self::Paste => "Mod+V",
            Self::SelectAll => "Mod+A",
        })]
    }

    fn unlisted_keys(&self) -> Vec<KeySequence> {
        match self {
            Self::Redo => vec![shortcut("Ctrl+Y")],
            _ => Vec::new(),
        }
    }

    fn repeats(&self) -> bool {
        matches!(self, Self::Undo | Self::Redo | Self::Paste)
    }
}

impl CommandSet for EditCommand {
    fn all() -> Vec<Self> {
        vec![
            Self::Undo,
            Self::Redo,
            Self::Cut,
            Self::Copy,
            Self::Paste,
            Self::SelectAll,
        ]
    }
}

impl EditCommand {
    /// The command of this set `name` names.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::all()
            .into_iter()
            .find(|command| command.name() == name)
    }
}

fn shortcut(text: &str) -> KeySequence {
    KeySequence::parse(text).expect("the keys of an edit command are written right")
}

/// What the application's catalog says these words under: `[telar] copy = "…"`.
const NAMESPACE: &str = "telar";
const UNDO: &str = "undo";
const REDO: &str = "redo";
const CUT: &str = "cut";
const COPY: &str = "copy";
const PASTE: &str = "paste";
const SELECT_ALL: &str = "select_all";

static CATALOG: Catalog = Catalog {
    locales: &[locale_tag!("ar"), locale_tag!("en"), locale_tag!("es")],
    default_locale: locale_tag!("en"),
    entries: &[
        Entry {
            key: COPY,
            messages: &[
                (locale_tag!("ar"), Message::Plain("نسخ")),
                (locale_tag!("en"), Message::Plain("Copy")),
                (locale_tag!("es"), Message::Plain("Copiar")),
            ],
        },
        Entry {
            key: CUT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("قص")),
                (locale_tag!("en"), Message::Plain("Cut")),
                (locale_tag!("es"), Message::Plain("Cortar")),
            ],
        },
        Entry {
            key: PASTE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("لصق")),
                (locale_tag!("en"), Message::Plain("Paste")),
                (locale_tag!("es"), Message::Plain("Pegar")),
            ],
        },
        Entry {
            key: REDO,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إعادة")),
                (locale_tag!("en"), Message::Plain("Redo")),
                (locale_tag!("es"), Message::Plain("Rehacer")),
            ],
        },
        Entry {
            key: SELECT_ALL,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تحديد الكل")),
                (locale_tag!("en"), Message::Plain("Select all")),
                (locale_tag!("es"), Message::Plain("Seleccionar todo")),
            ],
        },
        Entry {
            key: UNDO,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تراجع")),
                (locale_tag!("en"), Message::Plain("Undo")),
                (locale_tag!("es"), Message::Plain("Deshacer")),
            ],
        },
    ],
};

#[cfg(test)]
#[path = "edit_command.test.rs"]
mod tests;
