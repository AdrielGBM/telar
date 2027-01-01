//! The panels registered on this thread, and what reading one answers.

use std::any::type_name;
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::time::Duration;

use reactive_core::{
    Home, OwnerId, SurfaceHandle, batch, dispose_owner, on_cleanup, owner_scope, thread_clock_now,
    untrack,
};
use ui_tree::{
    PanelAnswer, PanelAsk, PanelCourse, PanelEntry, PanelHistory, PanelInfo, PanelKey, PanelReport,
    PanelTone,
};
use web_time::Instant;

use super::history::History;
use super::view::Act;
use super::{Entry, Panel, View};

/// A panel's own among every one there has been, where a key is given again once its panel goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PanelId(u64);

/// An entry of a panel's history, `None` for one of a panel that was gone.
#[derive(Clone, Copy)]
pub(super) struct EntryId(Option<(PanelId, u64)>);

#[derive(Clone)]
struct Registered {
    id: PanelId,
    key: PanelKey,
    home: Home,
    panel: Rc<dyn Panel>,
    history: Rc<RefCell<History>>,
}

#[derive(Default)]
struct Registry {
    last_id: u64,
    /// When the panels began to be kept here, with the first of them.
    began: Option<Instant>,
    /// How long the builds before this one had kept them.
    before: Duration,
    panels: Vec<Registered>,
    /// What the build before this one kept of panels not registered here yet.
    returning: Vec<(PanelKey, PanelHistory)>,
}

impl Registry {
    fn begin(&mut self) {
        self.began.get_or_insert_with(thread_clock_now);
    }

    /// How long the panels have been kept, which every time of a history counts on.
    fn elapsed(&self) -> Duration {
        let here = self.began.map(|began| thread_clock_now() - began);
        self.before + here.unwrap_or_default()
    }

    fn history_of(&self, id: PanelId) -> Option<&RefCell<History>> {
        let panel = self.panels.iter().find(|panel| panel.id == id)?;
        Some(&panel.history)
    }

    /// Takes out what the build before this one kept of the panel under `key`.
    fn returned(&mut self, key: PanelKey) -> PanelHistory {
        match self.returning.iter().position(|(of, _)| *of == key) {
            Some(at) => self.returning.swap_remove(at).1,
            None => PanelHistory::default(),
        }
    }

    /// The key of one more panel of `kind`: the lowest number free, so a page left and come back to gives its panel the key it had.
    fn free_key(&self, kind: u64) -> PanelKey {
        let is_taken = |key: PanelKey| self.panels.iter().any(|panel| panel.key == key);
        (0..)
            .map(|nth| PanelKey { kind, nth })
            .find(|key| !is_taken(*key))
            .expect("fewer panels than a u32 counts")
    }
}

reactive_core::dropless_thread_local! {
    static PANELS: released Registry = Registry::default();
}

/// Hashed from the name, as a type's id is another in every build of a library.
fn kind_of<P: Panel>() -> u64 {
    let mut hasher = DefaultHasher::new();
    type_name::<P>().hash(&mut hasher);
    hasher.finish()
}

pub(super) fn register<P: Panel>(make: impl FnOnce() -> P) -> PanelId {
    let panel = Rc::new(make());
    let home = Home::here();
    let id = PANELS.with(|panels| {
        let mut registry = panels.borrow_mut();
        registry.begin();
        registry.last_id += 1;
        let id = PanelId(registry.last_id);
        let key = registry.free_key(kind_of::<P>());
        let history = History::after(registry.returned(key));
        registry.panels.push(Registered {
            id,
            key,
            home,
            panel,
            history: Rc::new(RefCell::new(history)),
        });
        id
    });
    on_cleanup(move || drop(withdraw(id)));
    id
}

pub(super) fn record(panel: PanelId, entry: impl FnOnce() -> Entry) {
    write(panel, PanelCourse::Moment, entry);
}

pub(super) fn begin(panel: PanelId, entry: impl FnOnce() -> Entry) -> EntryId {
    let entry = write(panel, PanelCourse::Running, entry);
    EntryId(entry.map(|entry| (panel, entry)))
}

/// Runs `entry` with the registry free, as it is the application's own code.
fn write(panel: PanelId, course: PanelCourse, entry: impl FnOnce() -> Entry) -> Option<u64> {
    if !is_registered(panel) {
        return None;
    }
    let Entry(entry) = untrack(entry);
    PANELS.with(|panels| {
        let registry = panels.borrow();
        let entry = PanelEntry {
            at: registry.elapsed(),
            course,
            ..entry
        };
        let history = registry.history_of(panel)?;
        Some(history.borrow_mut().add(entry))
    })
}

pub(super) fn end(entry: EntryId, tone: PanelTone) {
    let Some((panel, entry)) = entry.0 else {
        return;
    };
    PANELS.with(|panels| {
        let registry = panels.borrow();
        if let Some(history) = registry.history_of(panel) {
            history.borrow_mut().end(entry, registry.elapsed(), tone);
        }
    });
}

/// Runs `said` with the registry free, as [`write`] does.
pub(super) fn retell(entry: EntryId, said: impl FnOnce() -> Entry) {
    let Some((panel, entry)) = entry.0 else {
        return;
    };
    let Entry(said) = untrack(said);
    PANELS.with(|panels| {
        if let Some(history) = panels.borrow().history_of(panel) {
            history.borrow_mut().retell(entry, said);
        }
    });
}

/// What a build hands the one swapped in for it: how long the panels have been kept, and what has happened in each, spelled from the types a library lends its answer in, so the contract between them refuses one that spells a history otherwise.
#[cfg(feature = "dev")]
type Carried = (Duration, Vec<(PanelKey, PanelHistory)>);

/// What the next build is to go on from, `None` where no panel was ever kept. Work still running has ended there, as what would finish it goes with this build.
#[cfg(feature = "dev")]
pub(crate) fn carried() -> Option<Vec<u8>> {
    PANELS.with(|panels| {
        let registry = panels.borrow();
        registry.began?;
        let elapsed = registry.elapsed();
        let histories = registry
            .panels
            .iter()
            .map(|panel| (panel.key, panel.history.borrow().settled(elapsed)))
            .collect();
        let carried: Carried = (elapsed, histories);
        Some(wire_core::encode(&carried))
    })
}

/// Goes on from what the build before this one [`carried`], in the panels its setup has already registered and in each of the others as it is.
#[cfg(feature = "dev")]
pub(crate) fn go_on_from(carried: &[u8]) {
    let (before, returning) = match wire_core::decode::<Carried>(carried) {
        Ok(carried) => carried,
        Err(error) => {
            tracing::warn!("the history of the panels cannot be read, so it starts over: {error}");
            return;
        }
    };
    PANELS.with(|panels| {
        let mut registry = panels.borrow_mut();
        registry.begin();
        registry.before += before;
        registry.returning = returning;
        for at in 0..registry.panels.len() {
            let key = registry.panels[at].key;
            let earlier = registry.returned(key);
            let mut history = registry.panels[at].history.borrow_mut();
            history.go_on_from(earlier, before);
        }
    });
}

/// Answers the panel taken out, for its state to be dropped with the registry free to be asked again.
fn withdraw(id: PanelId) -> Option<Registered> {
    PANELS.with(|panels| {
        let panels = &mut panels.borrow_mut().panels;
        let at = panels.iter().position(|panel| panel.id == id)?;
        Some(panels.remove(at))
    })
}

fn is_registered(id: PanelId) -> bool {
    PANELS.with(|panels| panels.borrow().panels.iter().any(|panel| panel.id == id))
}

/// Runs `f` where the panel is at home, following nothing it reads, and answers the owner of what it made, which is the caller's to dispose of.
fn aside<R>(home: Home, f: impl FnOnce() -> R) -> (R, OwnerId) {
    home.run(|| {
        let scope = owner_scope();
        (untrack(f), scope.id())
    })
}

/// What [`read_panels`] answers: the panels as they stand, and what their controls do.
pub struct PanelRead {
    /// How things stand, which is plain data.
    pub answer: PanelAnswer,
    /// What the controls in it do, kept by whoever asked: two readers of one panel each press their own.
    pub actions: PanelActions,
}

/// What the controls of one reading of a panel do, by the number each was given.
#[derive(Default)]
pub struct PanelActions {
    of: Option<Described>,
}

struct Described {
    panel: PanelId,
    home: Home,
    acts: Vec<Act>,
    /// Holds what the panel made as it described itself, which an act may read.
    made: OwnerId,
}

impl PanelActions {
    /// Does what the control numbered `action` does, in its panel's surface and as one batch, answering whether there was one: none once the panel is gone.
    pub fn run(&self, action: u32) -> bool {
        let Some(described) = self.of.as_ref().filter(|of| is_registered(of.panel)) else {
            return false;
        };
        let Some(act) = described.acts.get(action as usize) else {
            return false;
        };
        described.home.run(|| batch(act));
        true
    }
}

impl Drop for PanelActions {
    fn drop(&mut self) {
        if let Some(described) = self.of.take() {
            dispose_owner(described.made);
        }
    }
}

/// Reads every panel registered on this thread, whichever surface it is on, and describes the one `ask` names. Subscribes to nothing, and runs nothing of the panels but their titles and the description asked for.
pub fn read_panels(ask: &PanelAsk) -> PanelRead {
    let registered = PANELS.with(|panels| panels.borrow().panels.clone());
    read(ask, registered)
}

/// [`read_panels`] of only the panels registered on `surface` and on the surfaces inside it.
pub fn read_panels_in(surface: SurfaceHandle, ask: &PanelAsk) -> PanelRead {
    let mut registered = PANELS.with(|panels| panels.borrow().panels.clone());
    registered.retain(|panel| panel.home.is_within(surface));
    read(ask, registered)
}

fn read(ask: &PanelAsk, registered: Vec<Registered>) -> PanelRead {
    let panels = registered.iter().map(info_of).collect();
    let shown = ask
        .shown
        .and_then(|key| registered.iter().find(|panel| panel.key == key));
    let (shown, actions) = match shown {
        Some(panel) => {
            let (report, actions) = describe(panel, ask.open_row.clone());
            (Some(report), actions)
        }
        None => (None, PanelActions::default()),
    };
    PanelRead {
        answer: PanelAnswer {
            panels,
            shown,
            elapsed: PANELS.with(|panels| panels.borrow().elapsed()),
        },
        actions,
    }
}

fn info_of(registered: &Registered) -> PanelInfo {
    let (title, made) = aside(registered.home, || registered.panel.title());
    dispose_owner(made);
    PanelInfo {
        key: registered.key,
        title,
    }
}

fn describe(registered: &Registered, open_row: Option<String>) -> (PanelReport, PanelActions) {
    let mut view = View::new(open_row);
    let ((), made) = aside(registered.home, || registered.panel.describe(&mut view));
    let report = PanelReport {
        key: registered.key,
        blocks: view.blocks,
        detail: view.detail,
        history: registered.history.borrow().told(),
    };
    let actions = PanelActions {
        of: Some(Described {
            panel: registered.id,
            home: registered.home,
            acts: view.acts,
            made,
        }),
    };
    (report, actions)
}

#[cfg(test)]
#[path = "registry.test.rs"]
mod tests;
