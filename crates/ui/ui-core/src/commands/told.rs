//! What a tool is told of the keys of a surface: what became of each press, said where it is decided, and the commands a press would find now. In a build without `panels` nothing is told, and what would be said is not even worked out.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use layout_core::NodeId;
use platform_core::{Chord, Event, KeyPress, KeySequence, keyboard_convention};
use reactive_core::{in_surface_world, untrack};
use renderer_core::Role;
use ui_tree::Kept;

use super::{
    Answer, Found, KeysInForce, Place, bound_boxes, commands_of, in_document_order, resolve,
    with_bindings_ref,
};
use crate::focus::{self, Barrier};
use crate::keyboard;

/// A command where it is bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandAt {
    /// What it is called. See [`DeclaredCommand::name`](crate::DeclaredCommand::name).
    pub name: Cow<'static, str>,
    /// The box its table is bound to.
    pub at: NodeId,
}

/// Why a command bound on the keys pressed was not asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandBarrier {
    /// A modal is up, and its box stands outside.
    Modal,
    /// Its box, or one around it, is hidden, disabled or inert.
    Shut,
    /// Its table answers only within its box, and the focus is elsewhere.
    Focus,
}

/// What became of a key press: who took it, or why nobody did.
#[derive(Clone, Debug, PartialEq)]
pub enum PressOutcome {
    /// It ran the command.
    Ran(CommandAt),
    /// It names the command, which cannot run now and keeps it.
    CannotRun(CommandAt),
    /// It names the command, which a held key does not run again.
    Repeated(CommandAt),
    /// It is a step of a sequence, which waits for the rest of it: what was pressed so far.
    WentOn(KeySequence),
    /// It is the repeat of a key a sequence took.
    RepeatedStep,
    /// A sequence took it and goes on from it to nothing, so the sequence ended.
    WentNowhere,
    /// A text entry has the keyboard, and takes it as text, as a move of its caret or to leave it.
    Typed,
    /// The focused control took it.
    TakenByFocus(Role),
    /// Something else on the page or over it took it.
    TakenByPage,
    /// It canceled the drag under way.
    CanceledDrag,
    /// It closed the layer on top.
    ClosedLayer,
    /// It confirmed the layer on top.
    ConfirmedLayer,
    /// It moved the focus.
    MovedFocus,
    /// The text selected outside a field took it.
    SelectedText,
    /// Nobody took it, and it names a command that was not asked.
    KeptBack(CommandAt, CommandBarrier),
    /// Nobody took it, and no command is bound on it.
    Unbound,
}

/// A key press a surface was offered, and what became of it.
#[derive(Clone, Debug, PartialEq)]
pub struct PressReport {
    /// What the press was read as, the surest first. None of one typed into a field, which is told of and never which it was.
    pub readings: Vec<Chord>,
    /// Whether the key was held down and the system repeated it.
    pub is_repeat: bool,
    /// What became of it.
    pub outcome: PressOutcome,
}

impl PressOutcome {
    /// Whether the press did something it may be told for though a field has the keyboard.
    fn is_no_text(&self) -> bool {
        matches!(
            self,
            Self::Ran(_)
                | Self::CannotRun(_)
                | Self::Repeated(_)
                | Self::WentOn(_)
                | Self::MovedFocus
        )
    }
}

/// Hears what became of every press of one surface.
pub type PressWitness = Rc<dyn Fn(PressReport)>;

/// Makes the witness of a surface, with the surface's own world in force.
pub type MakePressWitness = fn() -> PressWitness;

reactive_core::dropless_thread_local! {
    static MAKE_WITNESS: Kept<Cell<Option<MakePressWitness>>> = Kept::default();
}

/// Has every surface of the thread have a witness, from when a command is first bound on it or a key pressed.
#[cfg(feature = "panels")]
pub fn witness_presses(make: MakePressWitness) {
    MAKE_WITNESS.with(|witness| witness.read(|witness| witness.set(Some(make))));
}

/// Keeps the active surface from having a witness, for one a tool draws for itself. Said before anything is built on it.
#[cfg(feature = "panels")]
pub fn leave_keys_untold() {
    with_bindings_ref(|bindings| {
        bindings.told.read(|watch| watch.is_left_out.set(true));
    });
}

/// Who is told of the keys of one surface.
#[derive(Default)]
pub(super) struct Watch {
    is_left_out: Cell<bool>,
    witness: RefCell<Option<PressWitness>>,
    /// What was told last, which the repeats of a key held down say again many times a second.
    last: RefCell<Option<PressReport>>,
}

impl Watch {
    fn of_surface() -> Option<Rc<Self>> {
        let mut of_surface = None;
        with_bindings_ref(|bindings| {
            bindings
                .told
                .read(|watch| of_surface = Some(Rc::clone(watch)));
        });
        of_surface.filter(|watch| !watch.is_left_out.get())
    }

    /// Who hears of the surface, made as it is first asked for.
    fn witness(&self) -> Option<PressWitness> {
        let made = self.witness.borrow().clone();
        if made.is_some() {
            return made;
        }
        let mut make = None;
        MAKE_WITNESS.with(|witness| witness.read(|witness| make = witness.get()));
        let witness = in_surface_world(make?);
        self.witness.replace(Some(Rc::clone(&witness)));
        Some(witness)
    }

    fn tell(&self, report: PressReport) {
        let Some(witness) = self.witness() else {
            return;
        };
        let is_said = report.is_repeat && self.last.borrow().as_ref() == Some(&report);
        if !is_said {
            self.last.replace(Some(report.clone()));
            witness(report);
        }
    }
}

/// Gives the active surface its witness, as something is bound on it.
pub(super) fn begin() {
    if let Some(watch) = Watch::of_surface() {
        watch.witness();
    }
}

/// A press being dispatched, told of as this goes out of scope once something [`ended`](Self::ended) it: the last of what is said stands.
pub(crate) struct Telling(Kept<Option<Told>>);

struct Told {
    press: KeyPress,
    /// Whether a text entry has the keyboard and would take the press, asked before anything hears it and may take the field away.
    is_text: bool,
    offered_to: Option<Role>,
    outcome: RefCell<Option<PressOutcome>>,
}

impl Telling {
    /// What is to be told of `event`, which is nothing unless it is a key press.
    pub(crate) fn of(event: &Event) -> Self {
        Self(Kept::new(|| {
            let Event::KeyPressed(press) = event else {
                return None;
            };
            Some(untrack(|| Told {
                is_text: focus::text_entry_takes_key(&press.key, press.modifiers),
                offered_to: focus::role_offered(press),
                press: press.clone(),
                outcome: RefCell::default(),
            }))
        }))
    }

    /// Says what became of the press, in place of what was said before.
    pub(crate) fn ended(&self, outcome: impl FnOnce() -> PressOutcome) {
        self.0.read(|told| {
            if let Some(told) = told {
                told.outcome.replace(Some(untrack(outcome)));
            }
        });
    }

    /// Says that something other than a command took the press.
    pub(crate) fn taken(&self) {
        self.0.read(|told| {
            if let Some(told) = told {
                let taken = match &told.offered_to {
                    _ if told.is_text => PressOutcome::Typed,
                    Some(role) => PressOutcome::TakenByFocus(role.clone()),
                    None => PressOutcome::TakenByPage,
                };
                told.outcome.replace(Some(taken));
            }
        });
    }
}

impl Drop for Telling {
    fn drop(&mut self) {
        self.0.read(|told| {
            let Some(told) = told else { return };
            let Some(outcome) = told.outcome.take() else {
                return;
            };
            let key = &told.press.key;
            // A field of a surface drawn inside this one says so first, and nothing else tells this one of it.
            let is_private = (told.is_text || keyboard::is_withheld(key)) && !outcome.is_no_text();
            if is_private {
                keyboard::withhold(key);
            }
            let Some(watch) = Watch::of_surface() else {
                return;
            };
            let convention = keyboard_convention();
            let readings = match is_private {
                true => Vec::new(),
                false => told
                    .press
                    .readings(convention)
                    .map(|reading| reading.chord(convention))
                    .collect(),
            };
            watch.tell(PressReport {
                readings,
                is_repeat: told.press.is_repeat,
                outcome,
            });
        });
    }
}

impl Found {
    pub(super) fn told(&self) -> CommandAt {
        CommandAt {
            name: self.command.name.clone(),
            at: self.at,
        }
    }
}

/// Why nothing answered `press`: the command that would have, asked of the tables no press reaches now as of those one does, or that there is none.
pub(super) fn unanswered(press: &KeyPress) -> PressOutcome {
    let way = focus::way_from_key_target();
    let out_of_reach = bound_boxes().into_iter().filter_map(|(node, tables)| {
        let barrier = match focus::barrier(node) {
            Some(Barrier::Modal) => CommandBarrier::Modal,
            Some(Barrier::Shut) => CommandBarrier::Shut,
            None if way.contains(&node) => return None,
            None => CommandBarrier::Focus,
        };
        let asked =
            |table: &&super::CommandTable| barrier != CommandBarrier::Focus || !table.is_anywhere();
        let tables: Place = tables
            .iter()
            .filter(asked)
            .map(|table| (node, table.clone()))
            .collect();
        Some((node, (barrier, tables)))
    });
    let (barriers, places): (Vec<CommandBarrier>, Vec<Place>) =
        in_document_order(out_of_reach).unzip();
    let in_force = KeysInForce::read();
    let mut outcome = PressOutcome::Unbound;
    match resolve(&commands_of(places), &in_force, press, &[]) {
        Some(Answer::Runs(found)) => {
            outcome = PressOutcome::KeptBack(found.told(), barriers[found.place]);
        }
        Some(Answer::GoesOn { towards, .. }) => towards.read(|found| {
            outcome = PressOutcome::KeptBack(found.told(), barriers[found.place]);
        }),
        None => {}
    }
    outcome
}

#[cfg(feature = "panels")]
pub use live::{KeyConflict, LiveCommand, LiveKeys, ToldBox, peek_box, peek_live_keys};

#[cfg(feature = "panels")]
mod live;

#[cfg(test)]
#[path = "told.test.rs"]
mod tests;
