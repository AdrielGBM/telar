//! What the state panel shows, the panels a plugin or the application registered through [`telar::panels`], and the one model both tools keep it in.
//!
//! A [`Panels`] is asked what it wants to know with [`Panels::ask`] and handed the answer with [`Panels::show`], which is how the overlay fills it from what the runner reads; [`Panels::follow`] does both from a [`PanelSource`], a canvas a workshop shows ([`CanvasPanels`]) among them.

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;
use std::time::Duration;

use telar::backend::{
    PanelActions, PanelAnswer, PanelAsk, PanelBlock, PanelHistory, PanelInfo, PanelKey,
    SurfaceHandle, read_panels_in,
};
use telar::{
    AtDisposal, Binding, Pace, Paced, RelayoutHook, RwSignal, SurfaceCanvas, effect, on_relayout,
    signal, untrack,
};

/// Somewhere panels are registered that can be read, and whose controls can be pressed.
pub trait PanelSource {
    /// The panels as they stand, and the one `ask` names described; `None` where they cannot be read, which the panel says.
    fn read(&self, ask: &PanelAsk) -> Option<PanelAnswer>;

    /// Does what the control numbered `action` does, in the panel last [`read`](Self::read).
    fn press(&self, action: u32);
}

/// The panels registered on one canvas and on the surfaces inside it, none of its neighbors'. Keeps the canvas no longer than its own holder does.
pub struct CanvasPanels {
    surface: SurfaceHandle,
    actions: RefCell<PanelActions>,
}

impl CanvasPanels {
    /// The panels of `canvas`.
    pub fn of(canvas: &SurfaceCanvas) -> Self {
        Self {
            surface: canvas.surface().handle(),
            actions: RefCell::default(),
        }
    }
}

impl PanelSource for CanvasPanels {
    fn read(&self, ask: &PanelAsk) -> Option<PanelAnswer> {
        let read = read_panels_in(self.surface, ask);
        self.actions.replace(read.actions);
        Some(read.answer)
    }

    fn press(&self, action: u32) {
        let actions = self.actions.take();
        actions.run(action);
        self.actions.replace(actions);
    }
}

/// A part of what was read, equal only to itself: [`Panels::show`] keeps the one it has while a reading says the same, so whoever draws it compares no rows.
#[derive(Debug)]
pub(crate) struct Kept<T>(Rc<T>);

impl<T> Kept<T> {
    pub(crate) fn new(value: T) -> Self {
        Self(Rc::new(value))
    }
}

impl<T> Clone for Kept<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T> PartialEq for Kept<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> Deref for Kept<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

/// How the last ask went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    /// Nothing has been answered since the panels were asked for or let go of, so no control in them can be pressed.
    Unread,
    Unreadable,
    Read,
}

/// What a person opened, to see whole.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Opened {
    /// A row of a table, by its key.
    Row(String),
    /// Something that happened, by how many came before it.
    Entry(usize),
}

/// Which of the things a state panel can show it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Shown {
    /// Nothing yet.
    Nothing,
    /// That panels cannot be read here.
    Unreadable,
    /// That nothing registers one.
    NoPanels,
    /// That the one chosen is not running now.
    Gone,
    /// The panel chosen.
    Panel,
}

/// What the open row of the panel shown says, with the row it is of.
#[derive(Clone, PartialEq)]
pub(crate) struct RowDetail {
    pub row: String,
    pub blocks: Vec<Kept<PanelBlock>>,
}

/// The panels a plugin or the application registered, the one a person chose among them and what they opened and searched for in it, as signals owned by the tree the panel is built in. A cheap `Copy` handle.
#[derive(Clone, Copy)]
pub struct Panels {
    standing: RwSignal<Standing>,
    listed: RwSignal<Vec<PanelInfo>>,
    pub(crate) chosen: RwSignal<Option<PanelKey>>,
    /// What the panel chosen was last called, kept while it is not running.
    title: RwSignal<String>,
    /// Whether the choice is this source's own, and so stands when its panel goes.
    settled: RwSignal<bool>,
    pub(crate) blocks: RwSignal<Vec<Kept<PanelBlock>>>,
    pub(crate) detail: RwSignal<Option<RowDetail>>,
    pub(crate) history: RwSignal<Kept<PanelHistory>>,
    pub(crate) elapsed: RwSignal<Duration>,
    pub(crate) opened: RwSignal<Option<Opened>>,
    pub(crate) search: RwSignal<String>,
    pressed: RwSignal<Option<u32>>,
    /// What was last asked, until it is due to be read again.
    read: RwSignal<Option<PanelAsk>>,
    /// Makes it due, [`READ_EVERY`] after it was read, waking an idle application's loop for it.
    read_again: Paced<()>,
    /// How many state panels are mounted: panels are read only while one is.
    pub(crate) mounted: RwSignal<u32>,
    pub(crate) details_shut: RwSignal<bool>,
    pub(crate) details_height: RwSignal<f32>,
    /// The details' width while they stand beside the rest, kept apart from their height below it so turning the panel keeps each.
    pub(crate) details_width: RwSignal<f32>,
}

const DETAILS_HEIGHT: f32 = 240.0;
const DETAILS_WIDTH: f32 = 320.0;
/// How often the panel shown is read again while nothing is pressed or chosen in it.
const READ_EVERY: Duration = Duration::from_millis(100);

impl Panels {
    /// A handle that has read nothing yet, with no panel chosen: the first one read is.
    pub fn new() -> Self {
        let read = signal(None);
        Self {
            standing: signal(Standing::Unread),
            listed: signal(Vec::new()),
            chosen: signal(None),
            title: signal(String::new()),
            settled: signal(false),
            blocks: signal(Vec::new()),
            detail: signal(None),
            history: signal(Kept::new(PanelHistory::default())),
            elapsed: signal(Duration::ZERO),
            opened: signal(None),
            search: signal(String::new()),
            pressed: signal(None),
            read,
            read_again: Pace::debounce(READ_EVERY)
                .run(AtDisposal::Cancel, move |()| read.set(None)),
            mounted: signal(0),
            details_shut: signal(true),
            details_height: signal(DETAILS_HEIGHT),
            details_width: signal(DETAILS_WIDTH),
        }
    }

    /// What to read now for the panel to show, following nothing: the panel chosen, open at the row chosen in it. `None` while no [`state_panel`](crate::state_panel) is mounted and while what it asks was read less than a tenth of a second ago, or could not be: a change of what is asked, a press and a rebuild are read at once.
    pub fn ask(&self) -> Option<PanelAsk> {
        let ask = (self.mounted.peek() > 0).then(|| self.wanted())?;
        let is_fresh = self.read.peek_with(|read| read.as_ref() == Some(&ask));
        (!is_fresh).then_some(ask)
    }

    fn wanted(&self) -> PanelAsk {
        PanelAsk {
            shown: self.chosen.peek(),
            open_row: match self.opened.peek() {
                Some(Opened::Row(key)) => Some(key),
                _ => None,
            },
        }
    }

    /// Shows what was read for an [`ask`](Self::ask), `None` where panels cannot be read. Only what differs from the last answer reaches the panel, so a row that says what it said keeps its place and its focus.
    ///
    /// The panel chosen stays so when it is not in the answer, to come back by itself.
    pub fn show(&self, answer: Option<PanelAnswer>) {
        telar::batch(|| {
            self.read.set(Some(self.wanted()));
            let Some(answer) = answer else {
                self.standing.set_if_changed(Standing::Unreadable);
                return;
            };
            self.read_again.call(());
            self.standing.set_if_changed(Standing::Read);
            self.settle_on_one_of(&answer.panels);
            self.listed.set_if_changed(answer.panels);
            self.elapsed.set_if_changed(answer.elapsed);
            let Some(report) = answer
                .shown
                .filter(|shown| Some(shown.key) == self.chosen.peek())
            else {
                return;
            };
            let blocks = self.blocks.peek_with(|kept| merged(kept, report.blocks));
            self.blocks.set_if_changed(blocks);
            let detail = report.detail.map(|detail| RowDetail {
                blocks: self.detail.peek_with(|kept| {
                    let kept = kept.as_ref().filter(|kept| kept.row == detail.row);
                    merged(kept.map_or(&[], |kept| &kept.blocks), detail.blocks)
                }),
                row: detail.row,
            });
            self.detail.set_if_changed(detail);
            if self.history.peek_with(|kept| **kept != report.history) {
                self.history.set(Kept::new(report.history));
            }
        });
    }

    /// The number of the control a person pressed since this was last called, for whoever reads the panels to run, once.
    pub fn take_pressed(&self) -> Option<u32> {
        let pressed = self.pressed.peek()?;
        self.pressed.set(None);
        self.read.set(None);
        Some(pressed)
    }

    /// Runs in `source` the control pressed since the last refresh, and reads it where there is something to [`ask`](Self::ask).
    pub fn refresh(&self, source: &dyn PanelSource) {
        if let Some(action) = self.take_pressed() {
            source.press(action);
        }
        while let Some(ask) = self.ask() {
            self.show(source.read(&ask));
        }
    }

    /// Lists the panels of `source` by name while no [`state_panel`](crate::state_panel) is there to show one.
    fn list(&self, source: &dyn PanelSource) {
        if self.mounted.peek() > 0 {
            return;
        }
        if let Some(answer) = source.read(&PanelAsk::default()) {
            self.read.set_if_changed(None);
            self.listed.set_if_changed(answer.panels);
        }
    }

    /// Keeps reading `source` for as long as the returned hook lives: ten times a second at most while a [`state_panel`](crate::state_panel) shows it, and at once after a control or a change of what is asked. While none does, only the names of its panels are read, after each layout pass of the tree this is called in, for [`count`](Self::count).
    ///
    /// A panel chosen in the last source stays chosen where `source` has it, and gives way to the first of its own where it has not.
    pub fn follow(self, source: impl PanelSource + 'static) -> RelayoutHook {
        self.forget();
        self.settled.set(false);
        let source = Rc::new(source);
        let asked = Rc::downgrade(&source);
        effect(move || {
            self.pressed.get();
            self.chosen.get();
            self.opened.get();
            self.mounted.get();
            self.read.get();
            if let Some(source) = asked.upgrade() {
                untrack(|| self.refresh(&*source));
            }
        });
        self.list(&*source);
        on_relayout(move || self.list(&*source))
    }

    /// Chooses the panel shown, or none, with nothing opened in it.
    pub fn choose(&self, key: Option<PanelKey>) {
        telar::batch(|| {
            if self.chosen.set_if_changed(key) {
                self.leave_the_last();
            }
        });
    }

    /// Lets go of the controls last read, whose numbers name nothing in the next build, keeping what is chosen and opened, and what is shown until it is read again.
    pub(crate) fn forget(&self) {
        self.standing.set_if_changed(Standing::Unread);
        self.pressed.set_if_changed(None);
        self.read.set_if_changed(None);
    }

    /// Presses the control numbered `action` in what was read last, for [`take_pressed`](Self::take_pressed) to hand on; nothing while that is not known to stand, as after a rebuild.
    pub fn press(&self, action: u32) {
        if self.standing.peek() == Standing::Read {
            self.pressed.set(Some(action));
        }
    }

    /// Opens a row or something that happened in the panel chosen, or shuts what is open.
    pub(crate) fn open(&self, opened: Option<Opened>) {
        self.opening().set(opened);
    }

    /// What is open, as a table's own selection holds it.
    pub(crate) fn opening(&self) -> Binding<Option<Opened>> {
        let shut = self.details_shut;
        Binding::from(self.opened).on_set(move |opened| {
            shut.set_if_changed(opened.is_none());
        })
    }

    /// The panel chosen, as a field that chooses it holds it.
    pub(crate) fn choice(&self) -> Binding<Option<PanelKey>> {
        let panels = *self;
        Binding::from(self.chosen).on_set(move |_| panels.leave_the_last())
    }

    /// The panels there are to choose from, the one chosen among them though it is not running.
    pub fn choices(&self) -> Vec<PanelInfo> {
        let mut choices = self.listed.get();
        if let Some(key) = self.chosen.get()
            && !choices.iter().any(|panel| panel.key == key)
        {
            choices.push(PanelInfo {
                key,
                title: self.title.get(),
            });
        }
        choices
    }

    /// How many panels there are, whether or not one is shown.
    pub fn count(&self) -> usize {
        self.listed.with(Vec::len)
    }

    /// What the panel chosen is called.
    pub fn title(&self) -> String {
        let chosen = self.chosen.get();
        let listed = self.listed.with(|listed| {
            let mut listed = listed.iter();
            let chosen = listed.find(|panel| Some(panel.key) == chosen);
            chosen.map(|panel| panel.title.clone())
        });
        listed.unwrap_or_else(|| self.title.get())
    }

    pub(crate) fn shown(&self) -> Shown {
        let is_listed = |key| {
            self.listed
                .with(|listed| listed.iter().any(|panel| panel.key == key))
        };
        match (self.standing.get(), self.chosen.get()) {
            (Standing::Unreadable, _) => Shown::Unreadable,
            (_, Some(key)) if is_listed(key) => Shown::Panel,
            (_, Some(_)) => Shown::Gone,
            (Standing::Unread, None) => Shown::Nothing,
            (Standing::Read, None) => Shown::NoPanels,
        }
    }

    fn settle_on_one_of(&self, panels: &[PanelInfo]) {
        let chosen = self.chosen.peek();
        let found = panels.iter().find(|panel| Some(panel.key) == chosen);
        let settled = self.settled.peek() && chosen.is_some();
        let next = match (found, panels.first()) {
            (Some(found), _) => found,
            (None, Some(first)) if !settled => first,
            (None, None) if !settled => {
                self.choose(None);
                return;
            }
            _ => return,
        };
        self.choose(Some(next.key));
        self.title.set_if_changed(next.title.clone());
        self.settled.set_if_changed(true);
    }

    fn leave_the_last(&self) {
        self.blocks.set(Vec::new());
        self.detail.set(None);
        self.history.set(Kept::new(PanelHistory::default()));
        self.opened.set(None);
        self.details_shut.set(true);
        self.search.set(String::new());
    }
}

impl Default for Panels {
    fn default() -> Self {
        Self::new()
    }
}

/// `read`, each block that says what the one kept in its place does being that one.
fn merged(kept: &[Kept<PanelBlock>], read: Vec<PanelBlock>) -> Vec<Kept<PanelBlock>> {
    let mut kept = kept.iter();
    read.into_iter()
        .map(|block| match kept.next() {
            Some(same) if **same == block => same.clone(),
            _ => Kept::new(block),
        })
        .collect()
}

#[cfg(test)]
#[path = "state.test.rs"]
mod tests;
