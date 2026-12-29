//! [`DeclaredCommand`] and [`CommandSet`]: what an application can do, said once, for every place that names it, shows its keys or runs it.

use std::borrow::Cow;
use std::fmt;
use std::rc::Rc;

use platform_core::{KeySequence, keyboard_convention};
use reactive_core::Reactive;

use crate::rebound_keys::KeysInForce;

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

    /// The keys that run the command until a person gives it others ([`rebind_command`](crate::rebind_command)), the first of them the ones a control that runs it shows. [`AnyCommand::keys`] says which are in force.
    fn keys(&self) -> Vec<KeySequence> {
        Vec::new()
    }

    /// Keys that run the command too and are shown nowhere, as the keypad's twin of a key. They go with the ones it is declared with: a command given others runs on those alone.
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

/// A command with its kind left out, as a control that runs one takes it: `command:Edit::Save` on a `button`, a menu's `item` or a `tab` holds one of any kind. A cheap handle, equal to another of the same [name](DeclaredCommand::name).
#[derive(Clone)]
pub struct AnyCommand(Rc<dyn Described>);

/// What any command says of itself, whatever kind it is of.
trait Described {
    fn name(&self) -> Cow<'static, str>;
    fn label(&self) -> String;
    fn group(&self) -> Option<String>;
    fn keys(&self) -> Vec<KeySequence>;
}

impl<C: DeclaredCommand> Described for C {
    fn name(&self) -> Cow<'static, str> {
        DeclaredCommand::name(self)
    }

    fn label(&self) -> String {
        DeclaredCommand::label(self)
    }

    fn group(&self) -> Option<String> {
        DeclaredCommand::group(self)
    }

    fn keys(&self) -> Vec<KeySequence> {
        DeclaredCommand::keys(self)
    }
}

impl AnyCommand {
    /// The commands of the set `C`, in its order: what a command menu or a list of shortcuts is written from, joined to another set's or thinned as any list is.
    pub fn all_of<C: CommandSet>() -> Vec<Self> {
        C::all().into_iter().map(Self::from).collect()
    }

    /// What names it. See [`DeclaredCommand::name`].
    pub fn name(&self) -> Cow<'static, str> {
        self.0.name()
    }

    /// What it is shown and announced by, in the language in force. See [`DeclaredCommand::label`].
    pub fn label(&self) -> String {
        self.0.label()
    }

    /// The heading it is listed under. See [`DeclaredCommand::group`].
    pub fn group(&self) -> Option<String> {
        self.0.group()
    }

    /// The keys that run it now, read reactively, the first of them the ones a control shows: those a person gave it ([`rebind_command`](crate::rebind_command)), or else the ones it is [declared with](Self::declared_keys), less those of characters alone while [they are off](crate::set_character_shortcuts).
    pub fn keys(&self) -> Vec<KeySequence> {
        let declared = self.declared_keys();
        KeysInForce::read()
            .of(&self.name(), &declared)
            .cloned()
            .collect()
    }

    /// The keys it is declared with, whatever a person gave it since. See [`DeclaredCommand::keys`].
    pub fn declared_keys(&self) -> Vec<KeySequence> {
        self.0.keys()
    }

    /// The other commands of `among` that `keys` cannot be given to this one beside: those that run on the same keys, on keys that begin them, or on ones they begin, which could then never be pressed. Commands bound to boxes that are never live together may share keys all the same.
    pub fn conflicts(&self, keys: &KeySequence, among: &[AnyCommand]) -> Vec<AnyCommand> {
        let convention = keyboard_convention();
        let clashes =
            |own: &KeySequence| own.begins(keys, convention) || keys.begins(own, convention);
        among
            .iter()
            .filter(|other| *other != self && other.keys().iter().any(clashes))
            .cloned()
            .collect()
    }

    /// The keys a control that runs it shows, `None` for one no key runs.
    pub fn shown_keys(&self) -> Option<KeySequence> {
        self.keys().into_iter().next()
    }
}

impl<C: DeclaredCommand> From<C> for AnyCommand {
    fn from(command: C) -> Self {
        Self(Rc::new(command))
    }
}

impl PartialEq for AnyCommand {
    fn eq(&self, other: &Self) -> bool {
        self.name() == other.name()
    }
}

impl Eq for AnyCommand {}

impl fmt::Debug for AnyCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("AnyCommand").field(&self.name()).finish()
    }
}

/// The label of a control that runs the command, read again as the language changes.
impl From<&AnyCommand> for Reactive<String> {
    fn from(command: &AnyCommand) -> Self {
        let command = command.clone();
        Reactive::of(move || command.label())
    }
}
