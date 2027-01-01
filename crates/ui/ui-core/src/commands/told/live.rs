//! The commands a press would find now, in the order it asks them.

use std::rc::Rc;
use std::sync::Arc;

use geometry_core::Rect;
use layout_core::NodeId;
use platform_core::{KeySequence, keyboard_convention};
use reactive_core::untrack;
use renderer_core::Role;

use super::CommandAt;
use crate::commands::{
    BoundCommand, CommandScope, FoundCommand, KeysInForce, live_in_order, taken_by,
};
use crate::{annotation, focus, input_region};

/// A command a key press would find now.
#[derive(Clone)]
pub struct LiveCommand {
    /// Which command, and where it is bound.
    pub command: CommandAt,
    /// What it is shown by, in the language in force.
    pub label: String,
    /// The keys that run it, those shown nowhere else among them; none where no key does.
    pub keys: Vec<KeySequence>,
    /// Where the focus has to be for its keys to run it.
    pub scope: CommandScope,
    /// Whether its box reads those keys by itself, as a field does those that edit it, so that they never run it here.
    pub is_read_by_box: bool,
    /// Whether a held key runs it again and again.
    pub repeats: bool,
    /// Whether it can run now.
    pub is_enabled: bool,
    /// What runs it, as a control that found it does.
    pub found: FoundCommand,
}

/// Two commands bound in the same place, one of which takes the keys of the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyConflict {
    /// What is pressed.
    pub keys: KeySequence,
    /// The command it runs.
    pub runs: CommandAt,
    /// The keys it leaves the other without: the same, or a sequence they begin.
    pub lost: KeySequence,
    /// The other.
    pub instead_of: CommandAt,
}

/// What a key press would find on a surface.
#[derive(Clone, Default)]
pub struct LiveKeys {
    /// The commands, in the order a press asks them.
    pub commands: Vec<LiveCommand>,
    /// Those that share keys where only one of them can have them.
    pub conflicts: Vec<KeyConflict>,
}

/// What tells one box from another to a person.
#[derive(Clone, Debug, PartialEq)]
pub struct ToldBox {
    /// What a reader hears it is, `None` for a plain box.
    pub role: Option<Role>,
    /// The name it was given for a reader.
    pub label: Option<Arc<str>>,
    /// Where it is shown, `None` before it is laid out.
    pub rect: Option<Rect>,
}

/// What is to be said of the box `node` now.
pub fn peek_box(node: NodeId) -> ToldBox {
    let said = annotation::peek(node).unwrap_or_default();
    ToldBox {
        role: said.role.or_else(|| focus::role_on(node)),
        label: said.label,
        rect: input_region::visible_rect(node),
    }
}

/// What a key press would find on the active surface now.
pub fn peek_live_keys() -> LiveKeys {
    untrack(|| {
        let in_force = KeysInForce::read();
        let mut live = LiveKeys::default();
        for place in live_in_order() {
            let bound: Vec<(CommandScope, CommandAt, BoundCommand)> = place
                .iter()
                .flat_map(|(node, table)| {
                    let commands = (table.commands)();
                    let bound = commands.iter().map(|command| {
                        let at = CommandAt {
                            name: command.name.clone(),
                            at: *node,
                        };
                        (table.scope, at, command.clone())
                    });
                    bound.collect::<Vec<_>>()
                })
                .collect();
            live.conflicts.extend(conflicts_in(&bound, &in_force));
            let commands = bound.into_iter().map(|(scope, at, command)| LiveCommand {
                label: (command.label)(),
                keys: in_force
                    .of(&command.name, &command.declared)
                    .cloned()
                    .collect(),
                scope,
                is_read_by_box: !command.answers_keys,
                repeats: command.repeats,
                is_enabled: (command.is_enabled)(),
                found: FoundCommand {
                    is_enabled: Rc::clone(&command.is_enabled),
                    run: Rc::clone(&command.run),
                    acts_on: None,
                },
                command: at,
            });
            live.commands.extend(commands);
        }
        live
    })
}

/// The conflicts among the commands `bound` in one place, in the order a press asks them.
fn conflicts_in(
    bound: &[(CommandScope, CommandAt, BoundCommand)],
    in_force: &KeysInForce,
) -> Vec<KeyConflict> {
    let convention = keyboard_convention();
    let mut conflicts = Vec::new();
    for (nth, (_, runs, command)) in bound.iter().enumerate() {
        for keys in command.keys(in_force) {
            for (other_nth, (_, instead_of, other)) in bound.iter().enumerate() {
                if other.name == command.name {
                    continue;
                }
                let lost = taken_by(keys, other, in_force, convention)
                    .filter(|lost| nth < other_nth || !lost.begins(keys, convention));
                conflicts.extend(lost.map(|lost| KeyConflict {
                    keys: keys.clone(),
                    runs: runs.clone(),
                    lost: lost.clone(),
                    instead_of: instead_of.clone(),
                }));
            }
        }
    }
    conflicts
}
