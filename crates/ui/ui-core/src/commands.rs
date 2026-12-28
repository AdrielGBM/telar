//! The commands bound to the boxes of a surface: which of them a key press runs, and the keys they keep from the host the surface shares the keyboard with.
//!
//! A box binds a table of commands ([`StyledContainer::commands`](crate::StyledContainer::commands)), and the surface keeps every table bound on it. A press the focused control left runs the first live command it names: of the tables on the way from the focus up, the innermost first and over the box an overlay is owned by, then of the other tables that answer anywhere on the surface, in document order. A table is live only where Tab could reach its box, so a hidden, disabled or inert one answers nothing, nor one outside the modal that is up.
//!
//! What a table keeps from the host is worked out from the same tables, so the two cannot disagree.

use std::borrow::Cow;
use std::rc::Rc;

use layout_core::NodeId;
use platform_core::{
    Chord, ConsumedKeys, KeyPress, KeySequence, KeyboardConvention, SurfaceConsumedKeys,
    keyboard_convention,
};
use reactive_core::untrack;
use rustc_hash::FxHashSet;

use crate::roster::Roster;
use crate::{CommandSet, DeclaredCommand, KeptHandler, focus, input_region};

/// Where the focus has to be for the keys of a table of commands to run them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandScope {
    /// Anywhere on the surface, or nowhere: the commands of an application, or of a page of it.
    Surface,
    /// Inside the box the table is bound to: the commands of one panel among others, which share keys without meeting.
    Within,
}

/// Binds every command of the set `C` to `run`, for a box to take with [`StyledContainer::commands`](crate::StyledContainer::commands) or `commands:` in a view. `scope` says where the focus has to be for their keys to run them.
///
/// ```ignore
/// let table = commands(CommandScope::Surface, move |edit: Edit| match edit {
///     Edit::Save => save(),
///     Edit::ZoomIn => zoom.update(|zoom| *zoom *= 1.1),
/// })
/// .enabled(move |edit| edit != Edit::Save || changed.get());
/// ```
pub fn commands<C: CommandSet>(
    scope: CommandScope,
    run: impl Fn(C) + 'static,
) -> CommandBinding<C> {
    CommandBinding {
        scope,
        listed: Listed::Set(C::all()),
        run: KeptHandler::from(run),
        enabled: None,
    }
}

/// [`commands`] for a list only known as the program runs, such as the commands of the plugins it loaded or a shortcut a reader chose: `list` is read again for every key press and every frame, so a command it leaves out answers nothing and keeps no key.
pub fn commands_from<C: DeclaredCommand>(
    scope: CommandScope,
    list: impl Fn() -> Vec<C> + 'static,
    run: impl Fn(C) + 'static,
) -> CommandBinding<C> {
    CommandBinding {
        scope,
        listed: Listed::Read(KeptHandler::from(list)),
        run: KeptHandler::from(run),
        enabled: None,
    }
}

#[derive(Clone)]
enum Listed<C: DeclaredCommand> {
    Set(Vec<C>),
    Read(KeptHandler<fn() -> Vec<C>>),
}

/// The commands of one kind bound to what runs them, as [`commands`] and [`commands_from`] make it, for a box to take.
#[derive(Clone)]
pub struct CommandBinding<C: DeclaredCommand> {
    scope: CommandScope,
    listed: Listed<C>,
    run: KeptHandler<fn(C)>,
    enabled: Option<KeptHandler<fn(C) -> bool>>,
}

impl<C: DeclaredCommand> CommandBinding<C> {
    /// Says which commands can run now, asked for each as its keys are pressed. One that cannot still keeps its keys: pressing them runs nothing, and nothing outside the box nor the host hears them, so Save with nothing to save does not open the browser's dialog.
    pub fn enabled(mut self, enabled: impl Fn(C) -> bool + 'static) -> Self {
        self.enabled = Some(KeptHandler::from(enabled));
        self
    }
}

/// One command of a table with its keys, whatever kind it is of.
struct BoundCommand {
    name: Cow<'static, str>,
    chords: Vec<Chord>,
    repeats: bool,
    is_enabled: Box<dyn Fn() -> bool>,
    run: Box<dyn Fn()>,
}

/// A [`CommandBinding`] with the kind of its commands left out, so that one box takes the commands of several kinds: `commands:([CommandTable::from(files), CommandTable::from(edits)])`. A cheap handle: clones are the same table.
#[derive(Clone)]
pub struct CommandTable {
    scope: CommandScope,
    commands: Rc<dyn Fn() -> Rc<[BoundCommand]>>,
}

impl<C: DeclaredCommand> From<CommandBinding<C>> for CommandTable {
    fn from(binding: CommandBinding<C>) -> Self {
        let CommandBinding {
            scope,
            listed,
            run,
            enabled,
        } = binding;
        let bound = move |command: C| BoundCommand {
            name: command.name(),
            chords: command
                .keys()
                .iter()
                .chain(&command.unlisted_keys())
                .filter_map(KeySequence::chord)
                .cloned()
                .collect(),
            repeats: command.repeats(),
            is_enabled: match enabled.clone() {
                Some(enabled) => {
                    let command = command.clone();
                    Box::new(move || enabled.run(command.clone()))
                }
                None => Box::new(|| true),
            },
            run: {
                let run = run.clone();
                Box::new(move || run.run(command.clone()))
            },
        };
        let commands: Rc<dyn Fn() -> Rc<[BoundCommand]>> = match listed {
            Listed::Set(commands) => {
                let bound: Rc<[BoundCommand]> = commands.into_iter().map(bound).collect();
                Rc::new(move || Rc::clone(&bound))
            }
            Listed::Read(list) => Rc::new(move || list.run().into_iter().map(&bound).collect()),
        };
        Self { scope, commands }
    }
}

/// What a box takes as its commands: one table, several of them in an array or a `Vec`, the first of two that share a key running, or an `Option` of either, `None` binding nothing.
pub struct CommandTables(Vec<CommandTable>);

impl<C: DeclaredCommand> From<CommandBinding<C>> for CommandTables {
    fn from(binding: CommandBinding<C>) -> Self {
        Self(vec![binding.into()])
    }
}

impl From<CommandTable> for CommandTables {
    fn from(table: CommandTable) -> Self {
        Self(vec![table])
    }
}

impl<T: Into<CommandTable>> From<Vec<T>> for CommandTables {
    fn from(tables: Vec<T>) -> Self {
        Self(tables.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<CommandTable>, const N: usize> From<[T; N]> for CommandTables {
    fn from(tables: [T; N]) -> Self {
        Self(tables.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<CommandTables>> From<Option<T>> for CommandTables {
    fn from(tables: Option<T>) -> Self {
        tables.map_or_else(|| Self(Vec::new()), Into::into)
    }
}

struct BoxCommands {
    node: NodeId,
    tables: Rc<[CommandTable]>,
}

#[derive(Default)]
struct Bindings {
    next: u64,
    boxes: Roster<u64, BoxCommands>,
    /// The pairs of commands already said to share a key.
    reported: FxHashSet<[String; 2]>,
}

reactive_core::surface_local! {
    /// The commands bound to the boxes of the active surface.
    slot BINDINGS: Bindings = Bindings::default();
    access with_bindings, with_bindings_ref;
    context CommandBindingsContext;
}

/// The commands of one box as bound, withdrawn with [`release`] when the box goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BindingId(u64);

/// Binds `tables` to the box `node`, in the active surface.
pub(crate) fn bind(node: NodeId, tables: CommandTables) -> BindingId {
    with_bindings(|bindings| {
        bindings.next += 1;
        let id = bindings.next;
        let tables = tables.0.into();
        bindings.boxes.push(id, BoxCommands { node, tables });
        BindingId(id)
    })
}

/// Withdraws the commands `id` names.
pub(crate) fn release(id: BindingId) {
    let released = with_bindings(|bindings| bindings.boxes.remove(id.0));
    // Outside the borrow: what a command's closure holds may bind or release others as it drops.
    drop(released);
}

/// The live tables of the active surface in the order a key asks them, those that share a place in it together: a box on the way from the focus, or all that answer anywhere.
fn live_in_order() -> Vec<Vec<CommandTable>> {
    let Live {
        mut on_the_way,
        elsewhere,
    } = live();
    on_the_way.sort_by_key(|(depth, _)| *depth);
    let mut steps: Vec<Vec<CommandTable>> = on_the_way
        .chunk_by(|(one, _), (other, _)| one == other)
        .map(|step| step.iter().flat_map(|(_, tables)| tables.clone()).collect())
        .collect();
    let mut roots: Vec<NodeId> = Vec::new();
    let mut placed: Vec<_> = elsewhere
        .into_iter()
        .map(|(node, tables)| {
            let position = input_region::document_position(node);
            let root = roots
                .iter()
                .position(|root| *root == position.root)
                .unwrap_or_else(|| {
                    roots.push(position.root);
                    roots.len() - 1
                });
            ((root, position.path), tables)
        })
        .collect();
    placed.sort_by(|(one, _), (other, _)| one.cmp(other));
    steps.push(placed.into_iter().flat_map(|(_, tables)| tables).collect());
    steps
}

/// The live tables of a surface.
#[derive(Default)]
struct Live {
    /// Those on the way from the focus, each with how far up its box is.
    on_the_way: Vec<(usize, Vec<CommandTable>)>,
    /// The others that answer anywhere, each with its box.
    elsewhere: Vec<(NodeId, Vec<CommandTable>)>,
}

fn live() -> Live {
    let way = focus::way_from_key_target();
    let bound: Vec<(NodeId, Rc<[CommandTable]>)> = with_bindings_ref(|bindings| {
        bindings
            .boxes
            .iter()
            .map(|bound| (bound.node, Rc::clone(&bound.tables)))
            .collect()
    });
    let mut live = Live::default();
    for (node, tables) in bound {
        if !focus::reachable(Some(node)) {
            continue;
        }
        match way.iter().position(|at| *at == node) {
            Some(depth) => live.on_the_way.push((depth, tables.to_vec())),
            None => {
                let anywhere = tables
                    .iter()
                    .filter(|table| table.scope == CommandScope::Surface);
                live.elsewhere.push((node, anywhere.cloned().collect()));
            }
        }
    }
    live
}

/// Runs the first live command `press` names, and says whether one did or keeps the press all the same. Every command is tried on one reading of the press before any is on the next, so a key that prints what a farther command names never runs a nearer one it only stands for.
///
/// A key held down runs only a command that [repeats](DeclaredCommand::repeats), and any other keeps its repeats all the same. None hears what a focused text entry takes as text, so a shortcut on `3` does not run while somebody types `3` into a field.
pub(crate) fn answers(press: &KeyPress) -> bool {
    if focus::text_entry_takes_key(&press.key, press.modifiers) {
        return false;
    }
    let convention = keyboard_convention();
    let steps: Vec<Vec<Rc<[BoundCommand]>>> = live_in_order()
        .into_iter()
        .map(|step| step.iter().map(|table| (table.commands)()).collect())
        .collect();
    let bindings = steps.iter().enumerate().flat_map(|(step, tables)| {
        tables
            .iter()
            .flat_map(|commands| commands.iter())
            .flat_map(move |command| {
                let chords = command.chords.iter().cloned();
                chords.map(move |chord| (chord.clone(), (step, chord, command)))
            })
    });
    let Some((step, chord, command)) = press.first_match(bindings, convention) else {
        return false;
    };
    if cfg!(debug_assertions) {
        let same_step = steps[step].iter().flat_map(|commands| commands.iter());
        report_conflicts(command, &chord, same_step, convention);
    }
    if (!press.is_repeat || command.repeats) && (command.is_enabled)() {
        (command.run)();
    }
    true
}

/// Logs, once for each pair, the commands of `step` other than `ran` that `chord` would run too.
fn report_conflicts<'a>(
    ran: &BoundCommand,
    chord: &Chord,
    step: impl Iterator<Item = &'a BoundCommand>,
    convention: KeyboardConvention,
) {
    let pressed = |chord: &Chord| (chord.key().clone(), chord.modifiers(convention));
    for other in step {
        let shares = other.name != ran.name
            && other
                .chords
                .iter()
                .any(|own| pressed(own) == pressed(chord));
        let pair = [ran.name.to_string(), other.name.to_string()];
        if shares && with_bindings(|bindings| bindings.reported.insert(pair)) {
            tracing::warn!(
                "`{}` runs two commands bound in the same place: `{}`, which ran, and `{}`. Give one of them other keys, or bind it to a box nearer the focus or within one",
                chord.text(convention),
                ran.name,
                other.name
            );
        }
    }
}

/// The keys and chords that run a command of the active surface now, wherever the keyboard is: those of every live table, a command that cannot run now among them, with those of the surface a focused frame holds the keyboard for, less what a focused text entry takes as text, which no command hears.
pub fn peek_command_keys() -> ConsumedKeys {
    untrack(|| {
        let convention = keyboard_convention();
        let Live {
            on_the_way,
            elsewhere,
        } = live();
        let tables = on_the_way
            .into_iter()
            .map(|(_, tables)| tables)
            .chain(elsewhere.into_iter().map(|(_, tables)| tables))
            .flatten();
        let mut keys = focus::command_keys_inside();
        for table in tables {
            for command in (table.commands)().iter() {
                for chord in &command.chords {
                    keys = keys | chord.consumed_keys(convention);
                }
            }
        }
        match focus::text_entry_focused() {
            true => keys.without(focus::text_edits(convention)),
            false => keys,
        }
    })
}

/// What the active surface keeps from the host it shares the keyboard with now: what the focused control keeps ([`focus::focused_consumed_keys`]) and what runs a command wherever the keyboard is ([`peek_command_keys`]). The runner reports it after every frame.
pub fn peek_surface_consumed_keys() -> SurfaceConsumedKeys {
    SurfaceConsumedKeys {
        focused: focus::focused_consumed_keys(),
        commands: peek_command_keys(),
    }
}

#[cfg(test)]
#[path = "commands.test.rs"]
mod tests;
