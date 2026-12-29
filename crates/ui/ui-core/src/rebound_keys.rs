//! [`ReboundKeys`]: the keys a person gave the commands of an application in place of those they are declared with, one map for every window of it.

use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use platform_core::{Key, KeySequence, keyboard_convention};
use reactive_core::{RwSignal, detached, signal};

use crate::AnyCommand;

/// The keys a person gave commands in place of those they are declared with, each under the command's [name](crate::DeclaredCommand::name): none for a command they left without any. A command it does not name keeps its own.
///
/// Its text, a line for each command with its name and then each of its sequences after a tab, is what a store or a file of settings holds, and [`parse`](Self::parse) reads it back. A name nothing declares is kept all the same, since the plugin that declares it may load later.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReboundKeys(Rc<BTreeMap<String, Vec<KeySequence>>>);

impl ReboundKeys {
    /// The keys `text` holds, as [`Display`](fmt::Display) writes them. A sequence that cannot be read is logged and left out, and a command left with none that could be is not read, so it keeps its own.
    pub fn parse(text: &str) -> Self {
        let bound = text.lines().filter_map(|line| {
            let mut fields = line.split('\t');
            let name = fields.next().filter(|name| !name.is_empty())?;
            let written: Vec<&str> = fields.collect();
            let read: Vec<KeySequence> = written
                .iter()
                .filter_map(|keys| {
                    keys.parse()
                        .inspect_err(|error| {
                            tracing::warn!(
                                "the keys `{keys}` kept for `{name}` are not read: {error}"
                            )
                        })
                        .ok()
                })
                .collect();
            let is_readable = written.is_empty() || !read.is_empty();
            is_readable.then(|| (name.to_owned(), read))
        });
        Self(Rc::new(bound.collect()))
    }

    /// The keys kept for the command called `name`, `None` for one that has its own.
    pub fn get(&self, name: &str) -> Option<&[KeySequence]> {
        self.0.get(name).map(Vec::as_slice)
    }

    /// Whether every command has its own keys.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Display for ReboundKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, bound) in self.0.iter() {
            f.write_str(name)?;
            for keys in bound {
                write!(f, "\t{keys}")?;
            }
            f.write_str("\n")?;
        }
        Ok(())
    }
}

reactive_core::dropless_thread_local! {
    static REBOUND: RwSignal<ReboundKeys> = detached(|| signal(ReboundKeys::default()));
    static CHARACTER_SHORTCUTS: RwSignal<bool> = detached(|| signal(true));
}

/// The keys a person gave commands in place of their own, read reactively.
pub fn use_rebound_keys() -> ReboundKeys {
    REBOUND.with(|rebound| rebound.get())
}

/// [`use_rebound_keys`] without subscribing.
pub fn peek_rebound_keys() -> ReboundKeys {
    REBOUND.with(|rebound| rebound.peek())
}

/// Puts `keys` in the place of every key a person gave a command, as a file of settings does; `ReboundKeys::default()` gives each command its own back.
pub fn set_rebound_keys(keys: ReboundKeys) {
    REBOUND.with(|rebound| {
        rebound.set_if_changed(keys);
    });
}

/// Gives `command` the `keys` a person chose, in every window at once: the shortcut that runs it, a menu's row, a tooltip and what a reader hears. None leaves it without any. Given the ones it is declared with, it is as if it had never been changed.
///
/// Two commands may be given the same keys: [`AnyCommand::conflicts`] says which others have them, for the caller to decide.
pub fn rebind_command(command: &AnyCommand, keys: Vec<KeySequence>) {
    let name = command.name().into_owned();
    let is_its_own = keys == command.declared_keys();
    let mut rebound = peek_rebound_keys();
    let by_name = Rc::make_mut(&mut rebound.0);
    match is_its_own {
        true => by_name.remove(&name),
        false => by_name.insert(name, keys),
    };
    set_rebound_keys(rebound);
}

/// Gives `command` back the keys it is declared with.
pub fn restore_command_keys(command: &AnyCommand) {
    rebind_command(command, command.declared_keys());
}

/// Whether a shortcut of characters alone runs its command, such as `/` or `G I`, read reactively. See [`set_character_shortcuts`].
pub fn use_character_shortcuts() -> bool {
    CHARACTER_SHORTCUTS.with(|on| on.get())
}

/// [`use_character_shortcuts`] without subscribing.
pub fn peek_character_shortcuts() -> bool {
    CHARACTER_SHORTCUTS.with(|on| on.peek())
}

/// Turns on or off every shortcut that begins with a character typed alone, `/` or `G I`: on until this is called. For a setting: a person who speaks to the computer runs one with each word it hears outside a field. A command turned off so is as one with no keys, and a menu still runs it.
pub fn set_character_shortcuts(on: bool) {
    CHARACTER_SHORTCUTS.with(|current| {
        current.set_if_changed(on);
    });
}

/// Which keys run each command now: those a person gave them, and whether one of characters alone does.
pub(crate) struct KeysInForce {
    rebound: ReboundKeys,
    characters_run: bool,
}

impl KeysInForce {
    /// What is in force now, read reactively.
    pub(crate) fn read() -> Self {
        Self {
            rebound: use_rebound_keys(),
            characters_run: use_character_shortcuts(),
        }
    }

    /// The keys that run the command called `name`, given those it is `declared` with.
    pub(crate) fn of<'a>(
        &'a self,
        name: &str,
        declared: &'a [KeySequence],
    ) -> impl Iterator<Item = &'a KeySequence> + use<'a> {
        self.rebound
            .get(name)
            .unwrap_or(declared)
            .iter()
            .filter(|keys| self.characters_run || !begins_with_a_character(keys))
    }
}

fn begins_with_a_character(keys: &KeySequence) -> bool {
    keys.steps().next().is_some_and(|step| {
        let held = step.modifiers(keyboard_convention());
        matches!(step.key(), Key::Char(_)) && !held.is_ctrl && !held.is_alt && !held.is_meta
    })
}

#[cfg(test)]
#[path = "rebound_keys.test.rs"]
mod tests;
