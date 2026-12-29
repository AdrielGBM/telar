//! The panels registered on this thread, and what reading one answers.

use std::any::type_name;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use reactive_core::{
    Home, OwnerId, batch, dispose_owner, on_cleanup, owner_scope, thread_clock_now, untrack,
};
use ui_tree::{PanelAnswer, PanelAsk, PanelHistory, PanelInfo, PanelKey, PanelReport};
use web_time::Instant;

use super::view::Act;
use super::{Panel, View};

#[derive(Clone)]
struct Registered {
    /// Its own among every panel there has been, where a key is given again once its panel goes.
    id: u64,
    key: PanelKey,
    home: Home,
    panel: Rc<dyn Panel>,
}

#[derive(Default)]
struct Registry {
    last_id: u64,
    /// When the first panel was registered.
    began: Option<Instant>,
    panels: Vec<Registered>,
}

impl Registry {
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

pub(super) fn register<P: Panel>(panel: P) {
    let home = Home::here();
    let id = PANELS.with(|panels| {
        let mut registry = panels.borrow_mut();
        registry.began.get_or_insert_with(thread_clock_now);
        registry.last_id += 1;
        let registered = Registered {
            id: registry.last_id,
            key: registry.free_key(kind_of::<P>()),
            home,
            panel: Rc::new(panel),
        };
        registry.panels.push(registered);
        registry.last_id
    });
    on_cleanup(move || drop(withdraw(id)));
}

/// Answers the panel taken out, for its state to be dropped with the registry free to be asked again.
fn withdraw(id: u64) -> Option<Registered> {
    PANELS.with(|panels| {
        let panels = &mut panels.borrow_mut().panels;
        let at = panels.iter().position(|panel| panel.id == id)?;
        Some(panels.remove(at))
    })
}

fn is_registered(id: u64) -> bool {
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
    panel: u64,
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
    let (registered, began) = PANELS.with(|panels| {
        let registry = panels.borrow();
        (registry.panels.clone(), registry.began)
    });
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
            elapsed: began
                .map(|began| thread_clock_now() - began)
                .unwrap_or_default(),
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
        history: PanelHistory::default(),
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
