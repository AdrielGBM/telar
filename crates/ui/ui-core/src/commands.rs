//! The commands bound to the boxes of a surface: which of them a key press runs, and the keys they keep from the host the surface shares the keyboard with.
//!
//! A box binds a table of commands ([`StyledContainer::commands`](crate::StyledContainer::commands)), and the surface keeps every table bound on it. A press the focused control left runs the first live command it names: of the tables on the way from the focus up, the innermost first and over the box an overlay is owned by, then of the other tables that answer anywhere on the surface, in document order. A table is live only where Tab could reach its box, so a hidden, disabled or inert one answers nothing, nor one outside the modal that is up.
//!
//! What a table keeps from the host is worked out from the same tables, so the two cannot disagree.

mod told;

use std::borrow::Cow;
use std::rc::Rc;

use layout_core::NodeId;
use platform_core::{
    Chord, ConsumedKeys, KeyPress, KeyReading, KeySequence, KeyboardConvention,
    SurfaceConsumedKeys, keyboard_convention,
};
use reactive_core::{RwSignal, signal, untrack};
use rustc_hash::FxHashSet;
use ui_tree::Kept;

pub(crate) use self::told::Telling;
pub use self::told::{CommandAt, CommandBarrier, PressOutcome, PressReport};
#[cfg(feature = "panels")]
pub use self::told::{
    KeyConflict, LiveCommand, LiveKeys, MakePressWitness, PressWitness, ToldBox, leave_keys_untold,
    peek_box, peek_live_keys, witness_presses,
};
use crate::focus::FocusId;
use crate::rebound_keys::KeysInForce;
use crate::roster::Roster;
use crate::{
    AnyCommand, CommandSet, DeclaredCommand, EditCommand, KeptHandler, PressedBy, focus,
    host_reserves, input_region, pending_keys, text_selection,
};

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
#[derive(Clone)]
struct BoundCommand {
    name: Cow<'static, str>,
    #[cfg(feature = "panels")]
    label: Rc<dyn Fn() -> String>,
    declared: Vec<KeySequence>,
    /// Whether its keys run it here, rather than the box reading them itself.
    answers_keys: bool,
    repeats: bool,
    is_enabled: Rc<dyn Fn() -> bool>,
    run: Rc<dyn Fn()>,
}

impl BoundCommand {
    /// The keys that run it, of those `in_force`.
    fn keys<'a>(&'a self, in_force: &'a KeysInForce) -> impl Iterator<Item = &'a KeySequence> {
        in_force
            .of(&self.name, &self.declared)
            .filter(|_| self.answers_keys)
    }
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
            #[cfg(feature = "panels")]
            label: {
                let command = command.clone();
                Rc::new(move || command.label())
            },
            declared: [command.keys(), command.unlisted_keys()].concat(),
            answers_keys: true,
            repeats: command.repeats(),
            is_enabled: match enabled.clone() {
                Some(enabled) => {
                    let command = command.clone();
                    Rc::new(move || enabled.run(command.clone()))
                }
                None => Rc::new(|| true),
            },
            run: {
                let run = run.clone();
                Rc::new(move || run.run(command.clone()))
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

impl CommandTable {
    /// Whether its keys run it wherever the focus is.
    fn is_anywhere(&self) -> bool {
        self.scope == CommandScope::Surface
    }

    /// The same commands for the controls that run them alone, their keys left to the box that reads them itself.
    pub(crate) fn for_controls_alone(self) -> Self {
        let Self { scope, commands } = self;
        let keyless = |bound: &BoundCommand| BoundCommand {
            answers_keys: false,
            ..bound.clone()
        };
        Self {
            scope,
            commands: Rc::new(move || commands().iter().map(keyless).collect()),
        }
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

struct Bindings {
    next: u64,
    boxes: Roster<u64, BoxCommands>,
    /// Bumped as a box binds commands or withdraws them, so a control that runs one looks it up again.
    revision: RwSignal<u64>,
    /// The controls that run a command, each by the box it stands on, for a build with debug assertions to check that something binds it.
    controls: Roster<u64, (NodeId, AnyCommand)>,
    /// The revision [`report_unusable_commands`] last looked at the controls of, `None` while one was added since.
    checked_at: Option<u64>,
    /// The commands already said to be of no use as they stand.
    unusable: FxHashSet<String>,
    /// The pairs of commands already said to share a key.
    reported: FxHashSet<[String; 2]>,
    told: Kept<Rc<told::Watch>>,
}

impl Bindings {
    fn new() -> Self {
        Self {
            next: 0,
            boxes: Roster::default(),
            revision: signal(0),
            controls: Roster::default(),
            checked_at: None,
            unusable: FxHashSet::default(),
            reported: FxHashSet::default(),
            told: Kept::new(Rc::default),
        }
    }
}

reactive_core::surface_local! {
    /// The commands bound to the boxes of the active surface.
    slot BINDINGS: Bindings = Bindings::new();
    access with_bindings, with_bindings_ref;
    context CommandBindingsContext;
}

/// The commands of one box as bound, withdrawn with [`release`] when the box goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BindingId(u64);

/// Binds `tables` to the box `node`, in the active surface.
pub(crate) fn bind(node: NodeId, tables: CommandTables) -> BindingId {
    let id = with_bindings(|bindings| {
        bindings.next += 1;
        let id = bindings.next;
        let tables = tables.0.into();
        bindings.boxes.push(id, BoxCommands { node, tables });
        BindingId(id)
    });
    told::begin();
    bound_changed();
    id
}

fn bound_changed() {
    let revision = with_bindings_ref(|bindings| bindings.revision);
    if revision.is_alive() {
        revision.set(revision.peek().wrapping_add(1));
    }
}

/// Withdraws the commands `id` names.
pub(crate) fn release(id: BindingId) {
    let released = with_bindings(|bindings| bindings.boxes.remove(id.0));
    bound_changed();
    // Outside the borrow: what a command's closure holds may bind or release others as it drops.
    drop(released);
}

/// The tables that share a place in the order a key asks them, each with its box.
type Place = Vec<(NodeId, CommandTable)>;

/// The live tables of the active surface in the order a key asks them, those that share a place in it together: a box on the way from the focus, or all that answer anywhere.
fn live_in_order() -> Vec<Place> {
    let Live {
        mut on_the_way,
        elsewhere,
    } = live();
    on_the_way.sort_by_key(|(depth, _)| *depth);
    let mut steps: Vec<Place> = on_the_way
        .chunk_by(|(one, _), (other, _)| one == other)
        .map(|step| step.iter().flat_map(|(_, tables)| tables.clone()).collect())
        .collect();
    let elsewhere = elsewhere.into_iter().filter_map(|tables| {
        let (node, _) = tables.first()?;
        Some((*node, tables))
    });
    steps.push(in_document_order(elsewhere).flatten().collect());
    steps
}

/// What stands on each of `boxes`, as a reader meets them; those under one root before those under the next.
fn in_document_order<T>(boxes: impl IntoIterator<Item = (NodeId, T)>) -> impl Iterator<Item = T> {
    let mut roots: Vec<NodeId> = Vec::new();
    let mut placed: Vec<_> = boxes
        .into_iter()
        .map(|(node, held)| {
            let position = input_region::document_position(node);
            let root = roots
                .iter()
                .position(|root| *root == position.root)
                .unwrap_or_else(|| {
                    roots.push(position.root);
                    roots.len() - 1
                });
            ((root, position.path), held)
        })
        .collect();
    placed.sort_by(|(one, _), (other, _)| one.cmp(other));
    placed.into_iter().map(|(_, held)| held)
}

/// The live tables of a surface.
#[derive(Default)]
struct Live {
    /// Those on the way from the focus, each with how far up its box is.
    on_the_way: Vec<(usize, Place)>,
    /// The others that answer anywhere, those of one box together.
    elsewhere: Vec<Place>,
}

fn live() -> Live {
    let way = focus::way_from_key_target();
    let mut live = Live::default();
    for (node, tables) in bound_boxes() {
        if !focus::reachable(Some(node)) {
            continue;
        }
        let tables = tables.iter().map(|table| (node, table.clone()));
        match way.iter().position(|at| *at == node) {
            Some(depth) => live.on_the_way.push((depth, tables.collect())),
            None => live
                .elsewhere
                .push(tables.filter(|(_, table)| table.is_anywhere()).collect()),
        }
    }
    live
}

/// Every box commands are bound to, with its tables.
fn bound_boxes() -> Vec<(NodeId, Rc<[CommandTable]>)> {
    let tables = |bound: &BoxCommands| (bound.node, Rc::clone(&bound.tables));
    with_bindings_ref(|bindings| bindings.boxes.iter().map(tables).collect())
}

/// A command as a control finds it bound: what says whether it can run now, and what runs it. See [`use_command`].
#[derive(Clone)]
pub struct FoundCommand {
    is_enabled: Rc<dyn Fn() -> bool>,
    run: Rc<dyn Fn()>,
    acts_on: Option<FocusId>,
}

impl FoundCommand {
    /// Whether the command can run now, read reactively.
    pub fn use_enabled(&self) -> bool {
        (self.is_enabled)()
    }

    /// Runs the command, unless it cannot run now. The keyboard goes back first to the control the command acts on, where it was found from one: Copy picked from a menu leaves the caret in the field it copied from.
    pub fn run(&self) {
        if !untrack(|| self.use_enabled()) {
            return;
        }
        if let Some(control) = self.acts_on {
            focus::pass_to(control);
        }
        (self.run)();
    }

    /// [`run`](Self::run) from a control that keeps the keyboard, as one pressed with a key does.
    pub(crate) fn run_in_place(&self) {
        if untrack(|| self.use_enabled()) {
            (self.run)();
        }
    }
}

/// What `command` runs for a control on the box `from`, read reactively: the caller runs again as a box binds it or withdraws it, and as the keyboard moves to another control. `None` while nothing that could answer the control binds it.
///
/// Looked up around the control first, as far as the boxes that hold what it acts on too: the control that has the keyboard, or that had it before a toolbar or a menu took it ([`focus::mark_aside`]). Then from that one up, the innermost first, so Copy in a menu over two fields acts on the one being typed into. Then among the other tables that answer anywhere on the surface, in document order. The first that binds it answers, one that cannot run it now included, but for the [`EditCommand`]s the text selected outside a field can still answer. A table is asked only while its box is shown and enabled, and from a control in a modal only one bound inside that modal is.
pub fn use_command(command: &AnyCommand, from: Option<NodeId>) -> Option<FoundCommand> {
    with_bindings_ref(|bindings| bindings.revision).get();
    let acted_on = focus::use_acted_on();
    let before = acted_on
        .and_then(focus::node_of)
        .map(focus::use_way_from)
        .unwrap_or_default();
    let around = from.map(focus::use_way_from).unwrap_or_default();
    let bound = |scope: Option<CommandScope>, tables: &[CommandTable]| {
        let name = command.name();
        tables
            .iter()
            .filter(|table| scope.is_none_or(|scope| table.scope == scope))
            .find_map(|table| {
                let commands = (table.commands)();
                let found = commands.iter().find(|bound| bound.name == name)?;
                Some((Rc::clone(&found.is_enabled), Rc::clone(&found.run)))
            })
    };
    let mut on_the_way = Vec::new();
    let mut elsewhere = Vec::new();
    for (node, tables) in bound_boxes() {
        let up_from_it = around.iter().position(|at| *at == node);
        let up_from_before = before.iter().position(|at| *at == node);
        let place = match (up_from_it, up_from_before) {
            (_, Some(up)) => Some((true, up)),
            (Some(up), None) => Some((false, up)),
            (None, None) => None,
        };
        let scope = place.is_none().then_some(CommandScope::Surface);
        let Some(found) = bound(scope, &tables) else {
            continue;
        };
        if !focus::use_reaches(&around, node) {
            continue;
        }
        match place {
            Some(place) => on_the_way.push((place, found)),
            None => elsewhere.push((node, found)),
        }
    }
    let found = |(is_enabled, run), acts_on| FoundCommand {
        is_enabled,
        run,
        acts_on,
    };
    let nearest = on_the_way
        .into_iter()
        .min_by_key(|(place, _)| *place)
        .map(|((is_acted_on, _), bound)| found(bound, acted_on.filter(|_| is_acted_on)));
    if !nearest.as_ref().is_some_and(FoundCommand::use_enabled)
        && let Some(run) = on_selected_text(command, acted_on)
    {
        return Some(found((Rc::new(|| true), run), acted_on));
    }
    nearest.or_else(|| Some(found(in_document_order(elsewhere).next()?, None)))
}

/// What does `command` to the text selected outside a field, as the keys of Copy and Select all do that no control and no table took; `None` for any other command, and while there is nothing to do it to.
fn on_selected_text(command: &AnyCommand, acted_on: Option<FocusId>) -> Option<Rc<dyn Fn()>> {
    match EditCommand::named(&command.name())? {
        EditCommand::Copy if text_selection::use_text_selected() => Some(Rc::new(|| {
            text_selection::copy();
        })),
        EditCommand::SelectAll if text_selection::use_selects_all(acted_on) => {
            Some(Rc::new(|| {
                text_selection::select_all();
            }))
        }
        _ => None,
    }
}

/// Runs `command` for a control on the box `from` that `by` pressed, unless it cannot run now or nothing binds it: what a control does that has more to do on a press than run it. The keyboard goes back to what the command acts on after a press by a pointer ([`FoundCommand::run`]), and stays on the control otherwise.
pub fn run_command(command: &AnyCommand, from: Option<NodeId>, by: PressedBy) {
    let Some(found) = untrack(|| use_command(command, from)) else {
        return;
    };
    match by {
        PressedBy::Mouse | PressedBy::Touch => found.run(),
        PressedBy::Key | PressedBy::Reader | PressedBy::App => found.run_in_place(),
    }
}

/// A control that runs a command, withdrawn with [`release_control`] when its box goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ControlId(u64);

/// Notes that the control on `node` runs `command`, for [`report_unusable_commands`].
pub(crate) fn note_control(node: NodeId, command: AnyCommand) -> ControlId {
    with_bindings(|bindings| {
        bindings.next += 1;
        bindings.controls.push(bindings.next, (node, command));
        bindings.checked_at = None;
        ControlId(bindings.next)
    })
}

/// Withdraws the control `id` names.
pub(crate) fn release_control(id: ControlId) {
    let released = with_bindings(|bindings| bindings.controls.remove(id.0));
    // Outside the borrow: what a command holds may release others as it drops.
    drop(released);
}

/// Logs, once for each, the commands of the active surface that cannot be used as they stand: nothing in a build without debug assertions. A command on a control that nothing binds leaves the control disabled, but for the [`EditCommand`]s, which a field binds while it has the keyboard; a command whose every key what shows the surface [keeps for itself](host_reserves) runs from no key. The runner asks after every frame, once the boxes around a control are built, and it looks again only as a control or what is bound has changed since.
pub fn report_unusable_commands() {
    if !cfg!(debug_assertions) {
        return;
    }
    let revision = with_bindings_ref(|bindings| bindings.revision).peek();
    if with_bindings(|bindings| bindings.checked_at.replace(revision)) == Some(revision) {
        return;
    }
    let (controls, tables): (Vec<(NodeId, AnyCommand)>, Vec<CommandTable>) =
        with_bindings_ref(|bindings| {
            let tables = bindings.boxes.iter().flat_map(|bound| bound.tables.iter());
            (
                bindings.controls.iter().cloned().collect(),
                tables.cloned().collect(),
            )
        });
    for (node, command) in controls {
        let name = command.name().into_owned();
        if EditCommand::named(&name).is_none()
            && untrack(|| use_command(&command, Some(node))).is_none()
            && is_news(&name)
        {
            tracing::warn!(
                "`{name}` is on a control and bound nowhere it reaches, so the control is disabled: bind it with `commands:` on a box around the control, or anywhere on the surface with `CommandScope::Surface`"
            );
        }
    }
    let in_force = untrack(KeysInForce::read);
    for table in tables {
        for command in untrack(|| (table.commands)()).iter() {
            let keys: Vec<&KeySequence> = command.keys(&in_force).collect();
            if !keys.is_empty()
                && keys.iter().all(|keys| host_reserves(keys))
                && is_news(&command.name)
            {
                let keys: Vec<String> = keys
                    .iter()
                    .map(|keys| keys.text(keyboard_convention()))
                    .collect();
                tracing::warn!(
                    "no key runs `{}` here: what shows the surface keeps {} for itself. Give it a key more",
                    command.name,
                    keys.join(" and ")
                );
            }
        }
    }
}

/// Whether nothing was said of the command called `name` yet.
fn is_news(name: &str) -> bool {
    with_bindings(|bindings| bindings.unusable.insert(name.to_owned()))
}

/// What a press does after the chords pressed before it.
enum Answer {
    Runs(Found),
    /// The press is one more step of a sequence, read so.
    GoesOn {
        reading: KeyReading,
        so_far: KeySequence,
        /// The first command it leads to.
        towards: Kept<Found>,
    },
}

/// The command a press names, and where.
struct Found {
    command: BoundCommand,
    at: NodeId,
    /// Which of its keys the press is the last step of, or one on the way.
    keys: KeySequence,
    /// Which of the places asked it is bound in.
    place: usize,
}

/// The commands bound in one place, those of each table together and with its box.
type PlacedCommands = Vec<(NodeId, Rc<[BoundCommand]>)>;

fn commands_of(places: Vec<Place>) -> Vec<PlacedCommands> {
    let listed = |(node, table): &(NodeId, CommandTable)| (*node, (table.commands)());
    places
        .iter()
        .map(|place| place.iter().map(listed).collect())
        .collect()
}

/// The step of `keys` that comes after what `pressed` reads, `None` where they do not begin so or end there.
fn next_step<'a>(
    keys: &'a KeySequence,
    pressed: &[KeyReading],
    convention: KeyboardConvention,
) -> Option<&'a Chord> {
    let mut steps = keys.steps();
    pressed
        .iter()
        .all(|reading| {
            steps
                .next()
                .is_some_and(|step| step.names(reading, convention))
        })
        .then(|| steps.next())?
}

/// What `press` does once `pressed` was, as the live commands [answer](resolve) it.
fn answer(press: &KeyPress, pressed: &[KeyReading]) -> Option<Answer> {
    let in_force = KeysInForce::read();
    let places = commands_of(live_in_order());
    let answer = resolve(&places, &in_force, press, pressed)?;
    if cfg!(debug_assertions)
        && let Answer::Runs(found) = &answer
    {
        let same_place = places[found.place]
            .iter()
            .flat_map(|(_, commands)| commands.iter());
        report_conflicts(&found.command, &found.keys, same_place, &in_force);
    }
    Some(answer)
}

/// What `press` does once `pressed` was, of the commands bound in `places`, asked in that order: the first it completes the keys of in the nearest place anything goes on from it, or a step more where it only leads to one. Every command is tried on one reading of the press before any is on the next, so a key that prints what a farther command names never runs a nearer one it only stands for.
fn resolve(
    places: &[PlacedCommands],
    in_force: &KeysInForce,
    press: &KeyPress,
    pressed: &[KeyReading],
) -> Option<Answer> {
    struct Candidate<'a> {
        place: usize,
        at: NodeId,
        command: &'a BoundCommand,
        keys: &'a KeySequence,
        chord: &'a Chord,
    }
    impl Candidate<'_> {
        fn found(&self) -> Found {
            Found {
                command: self.command.clone(),
                at: self.at,
                keys: self.keys.clone(),
                place: self.place,
            }
        }
    }
    let convention = keyboard_convention();
    let candidates: Vec<Candidate> = places
        .iter()
        .enumerate()
        .flat_map(|(place, tables)| tables.iter().map(move |table| (place, table)))
        .flat_map(|(place, (at, commands))| {
            commands.iter().map(move |command| (place, *at, command))
        })
        .flat_map(|(place, at, command)| {
            let keys = command.keys(in_force);
            keys.map(move |keys| (place, at, command, keys))
        })
        .filter_map(|(place, at, command, keys)| {
            let chord = next_step(keys, pressed, convention)?;
            Some(Candidate {
                place,
                at,
                command,
                keys,
                chord,
            })
        })
        .collect();
    let (reading, first) = press.readings(convention).find_map(|reading| {
        let named = |candidate: &&Candidate| candidate.chord.names(&reading, convention);
        let first = candidates.iter().find(named)?;
        Some((reading, first))
    })?;
    let steps = pressed.len() + 1;
    let completed = candidates.iter().find(|candidate| {
        candidate.place == first.place
            && candidate.chord.names(&reading, convention)
            && candidate.keys.steps().count() == steps
    });
    if let Some(completed) = completed {
        return Some(Answer::Runs(completed.found()));
    }
    let mut so_far = first.keys.steps().take(steps).cloned();
    let start = KeySequence::from(so_far.next()?);
    Some(Answer::GoesOn {
        reading,
        so_far: so_far.fold(start, KeySequence::then),
        towards: Kept::new(|| first.found()),
    })
}

/// Runs the command `found` for `press`, unless it cannot run now or the press is a repeat it does not answer.
fn run_for(press: &KeyPress, found: &Found, telling: &Telling) {
    let command = &found.command;
    if press.is_repeat && !command.repeats {
        telling.ended(|| PressOutcome::Repeated(found.told()));
    } else if !(command.is_enabled)() {
        telling.ended(|| PressOutcome::CannotRun(found.told()));
    } else {
        telling.ended(|| PressOutcome::Ran(found.told()));
        (command.run)();
    }
}

/// Runs the live command `press` names or begins a sequence with it, and says whether it did or keeps the press all the same.
///
/// A key held down runs only a command that [repeats](DeclaredCommand::repeats), and any other keeps its repeats all the same. None hears what a focused text entry takes as text, so a shortcut on `3` does not run while somebody types `3` into a field.
pub(crate) fn answers(press: &KeyPress, telling: &Telling) -> bool {
    if focus::text_entry_takes_key(&press.key, press.modifiers) {
        telling.ended(|| PressOutcome::Typed);
        return false;
    }
    match answer(press, &[]) {
        Some(Answer::Runs(found)) => run_for(press, &found, telling),
        Some(Answer::GoesOn { .. }) if press.is_repeat => {
            telling.ended(|| PressOutcome::RepeatedStep);
        }
        Some(Answer::GoesOn {
            reading, so_far, ..
        }) => {
            telling.ended(|| PressOutcome::WentOn(so_far.clone()));
            pending_keys::take(&press.key, Vec::new());
            pending_keys::wait_after(vec![reading], so_far);
        }
        None => {
            telling.ended(|| told::unanswered(press));
            return false;
        }
    }
    true
}

/// Hands `press` to the sequence the active surface is in the middle of, ahead of everything else that would hear it, and says whether there was one: it runs a command, leads a step further or, going on from nothing, ends the sequence. The repeats of a key a sequence took are its own too, until the key comes up.
pub(crate) fn continues(press: &KeyPress, telling: &Telling) -> bool {
    if focus::is_modifier_or_lock(&press.key) {
        return false;
    }
    if press.is_repeat {
        let Some(pressed) = pending_keys::taken_after(&press.key) else {
            return false;
        };
        telling.ended(|| PressOutcome::RepeatedStep);
        if !pressed.is_empty()
            && let Some(Answer::Runs(found)) = answer(press, &pressed)
        {
            run_for(press, &found, telling);
        }
        return true;
    }
    let Some(mut pressed) = pending_keys::pressed() else {
        return false;
    };
    pending_keys::end();
    pending_keys::take(&press.key, pressed.clone());
    match answer(press, &pressed) {
        Some(Answer::Runs(found)) => run_for(press, &found, telling),
        Some(Answer::GoesOn {
            reading, so_far, ..
        }) => {
            telling.ended(|| PressOutcome::WentOn(so_far.clone()));
            pressed.push(reading);
            pending_keys::wait_after(pressed, so_far);
        }
        None => telling.ended(|| PressOutcome::WentNowhere),
    }
    true
}

/// The keys of `other` that a command bound in its place on `keys` leaves it without, as both are pressed at once: the same ones, or ones that go on from them and so can never be pressed.
fn taken_by<'a>(
    keys: &'a KeySequence,
    other: &'a BoundCommand,
    in_force: &'a KeysInForce,
    convention: KeyboardConvention,
) -> impl Iterator<Item = &'a KeySequence> {
    other
        .keys(in_force)
        .filter(move |own| keys.begins(own, convention))
}

/// Logs, once for each pair, the commands bound in the place of `ran` that share `keys` with it, which ran it: on the same keys, or on ones that go on from them and so can never be pressed.
fn report_conflicts<'a>(
    ran: &BoundCommand,
    keys: &'a KeySequence,
    place: impl Iterator<Item = &'a BoundCommand>,
    in_force: &'a KeysInForce,
) {
    let convention = keyboard_convention();
    for other in place.filter(|other| other.name != ran.name) {
        let Some(shared) = taken_by(keys, other, in_force, convention).next() else {
            continue;
        };
        let pair = [ran.name.to_string(), other.name.to_string()];
        if !with_bindings(|bindings| bindings.reported.insert(pair)) {
            continue;
        }
        if shared.begins(keys, convention) {
            tracing::warn!(
                "`{}` runs two commands bound in the same place: `{}`, which ran, and `{}`. Give one of them other keys, or bind it to a box nearer the focus or within one",
                keys.text(convention),
                ran.name,
                other.name
            );
        } else {
            tracing::warn!(
                "`{}` runs `{}` and begins `{}`, the keys of `{}` bound in the same place, which can never be pressed: give one of them other keys",
                keys.text(convention),
                ran.name,
                shared.text(convention),
                other.name
            );
        }
    }
}

/// The keys and chords that run a command of the active surface now, wherever the keyboard is: those of every live table, a command that cannot run now among them, with those of the surface a focused frame holds the keyboard for, less what a focused text entry takes as text, which no command hears.
///
/// In the middle of a sequence they are the chords that go on from it, with every key that types or edits text: the sequence takes the next key whatever it is, so one that goes on from nothing scrolls no page and is typed nowhere.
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
            .chain(elsewhere)
            .flatten();
        let in_force = KeysInForce::read();
        let pressed = pending_keys::pressed();
        let so_far = pressed.as_deref().unwrap_or_default();
        let mut keys = focus::command_keys_inside();
        for (_, table) in tables {
            for command in (table.commands)().iter() {
                let next = command
                    .keys(&in_force)
                    .filter_map(|keys| next_step(keys, so_far, convention));
                for chord in next {
                    keys = keys | chord.consumed_keys(convention);
                }
            }
        }
        match (pressed, focus::text_entry_focused()) {
            (Some(_), _) => keys | focus::text_edits(convention),
            (None, true) => keys.without(focus::text_edits(convention)),
            (None, false) => keys,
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
#[path = "commands.sequence.test.rs"]
mod sequence_tests;
#[cfg(test)]
#[path = "commands.test.rs"]
mod tests;
