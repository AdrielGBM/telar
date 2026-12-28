//! [`DeclaredCommand`] and [`CommandSet`]: what an application can do, said once, for every place that names it, shows its keys or runs it.

use std::borrow::Cow;

use platform_core::KeySequence;

/// Something an application does: what it is called, how it is shown, and the keys that run it.
///
/// Derived with [`Commands`](https://docs.rs/telar/latest/telar/derive.Commands.html) for commands known as the program is written, whose keys are then checked as it is compiled. Written by hand for commands only known as it runs, those of a plugin or a script, where each value is one command.
///
/// ```
/// use std::borrow::Cow;
/// use platform_core::KeySequence;
/// use telar_ui_core::DeclaredCommand;
///
/// #[derive(Clone, PartialEq)]
/// struct Script {
///     file: String,
///     title: String,
///     keys: Option<KeySequence>,
/// }
///
/// impl DeclaredCommand for Script {
///     fn name(&self) -> Cow<'static, str> {
///         format!("script.{}", self.file).into()
///     }
///
///     fn label(&self) -> String {
///         self.title.clone()
///     }
///
///     fn keys(&self) -> Vec<KeySequence> {
///         self.keys.iter().cloned().collect()
///     }
/// }
/// ```
pub trait DeclaredCommand: Clone + PartialEq + 'static {
    /// What the command is called by a file of settings, a log or a test: unique in the application, such as `editor.save`, and never translated.
    fn name(&self) -> Cow<'static, str>;

    /// What the command is shown and announced by, in the language in force: whoever shows it reads it again as that changes.
    fn label(&self) -> String;

    /// The heading the command is listed under, `None` for one listed under none.
    fn group(&self) -> Option<String> {
        None
    }

    /// The keys that run the command, the first of them the ones a control that runs it shows.
    fn keys(&self) -> Vec<KeySequence> {
        Vec::new()
    }

    /// Keys that run the command too and are shown nowhere, as the keypad's twin of a key.
    fn unlisted_keys(&self) -> Vec<KeySequence> {
        Vec::new()
    }

    /// Whether a key held down runs the command again and again, as one that zooms or steps does; otherwise it runs once for each press.
    fn repeats(&self) -> bool {
        false
    }
}

/// Every command of a kind, known as the program is written: what a table of shortcuts binds, and a menu or a page of help lists, without naming them one by one. Derived with [`Commands`](https://docs.rs/telar/latest/telar/derive.Commands.html).
pub trait CommandSet: DeclaredCommand {
    /// The commands, in the order they are listed.
    fn all() -> Vec<Self>;
}
