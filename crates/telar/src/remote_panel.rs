//! The panel of remote data: what a cache holds and what it is sending, how old each is and who reads it, with buttons to act on them.

use std::cell::Cell;
use std::rc::Rc;

use lifecycle_core::{Connection, peek_connection, set_connection};
use remote_core::engine::{
    Held, Resource, Standing, Witness, Write, WriteStanding, witness_caches,
};
use remote_core::{Activity, RemoteCache};

use crate::panels::place::place_of;
use crate::panels::{self, Entry, Log, Panel, PanelCell, PanelTone, View};

/// Has every cache of the thread have a panel, from when something is first asked through it.
pub(crate) fn watch() {
    witness_caches(|cache| {
        let log = panels::register(|| RemotePanel {
            cache,
            connection: Rc::default(),
        });
        Rc::new(Told(log))
    });
}

/// Writes what a cache does in the history of its panel.
struct Told(Log);

impl Witness for Told {
    fn begin(&self, what: &'static str, with: String, about: String) -> Box<dyn FnOnce(bool)> {
        let work = self.0.begin(|| Entry::new(what).with(with).about(about));
        Box::new(move |went_well| {
            work.finish(match went_well {
                true => PanelTone::Success,
                false => PanelTone::Danger,
            });
        })
    }
}

struct RemotePanel {
    cache: RemoteCache,
    /// What the system said of the network before the panel took it away.
    connection: Rc<Cell<Option<Connection>>>,
}

impl Panel for RemotePanel {
    fn title(&self) -> String {
        "Remote data".into()
    }

    fn describe(&self, view: &mut View) {
        let before = Rc::clone(&self.connection);
        view.switch(
            "No network",
            !peek_connection().may_answer(),
            move |is_off| match is_off {
                true => {
                    before.set(Some(peek_connection()));
                    set_connection(Connection::Offline);
                }
                false => set_connection(before.take().unwrap_or(Connection::Online)),
            },
        );
        let told = self.cache.told();
        view.heading("Resources");
        view.table(["Resource", "State", "Age", "Read by", "Edits"], |rows| {
            for resource in told.resources {
                let Resource {
                    name,
                    readers,
                    edits,
                    ..
                } = &resource;
                let cells = [
                    name.as_str().into(),
                    state_of(&resource),
                    resource.age.map_or_else(|| "".into(), PanelCell::from),
                    (*readers).into(),
                    (*edits).into(),
                ];
                let mut row = rows.row(name, cells);
                let [refresh, invalidate, forget] =
                    [&resource.refresh, &resource.invalidate, &resource.forget].map(Rc::clone);
                row.button("Load again", move || refresh())
                    .disabled(*readers == 0);
                row.button("Mark stale", move || invalidate());
                row.button("Let go", move || forget())
                    .tone(PanelTone::Danger);
                row.detail(|view| tell_resource(view, &resource));
            }
        });
        if told.writes.is_empty() {
            return;
        }
        view.heading("Writes");
        view.table(["Write", "State", "Run"], |rows| {
            for write in told.writes {
                let id = write.id.to_string();
                let mut row = rows.row(
                    &id,
                    [
                        write.name.as_str().into(),
                        standing_of(&write),
                        id.as_str().into(),
                    ],
                );
                if let Some([again, gone]) = write.again.clone() {
                    row.button("Run again", move || again());
                    row.button("Let go", move || gone()).tone(PanelTone::Danger);
                }
                if let Some(input) = write.input {
                    row.detail(move |view| tell_json(view, "Given", &input));
                }
            }
        });
    }
}

fn tell_resource(view: &mut View, resource: &Resource) {
    view.fact("First asked for at", place_of(resource.asked_at));
    if let Some(error) = &resource.error {
        view.fact("Last error", PanelCell::state(error, PanelTone::Danger));
    }
    match (resource.held)() {
        Held::Nothing => {}
        Held::Json(json) => tell_json(view, "Data", &json),
        Held::Untold => view.text(
            "It holds data, and its policy keeps none of it, so nothing says how to write it here.",
        ),
    }
}

fn tell_json(view: &mut View, label: &str, json: &str) {
    match serde_json::from_str::<serde_json::Value>(json) {
        Ok(value) => view.data(label, &value),
        Err(_) => view.text(json),
    }
}

fn state_of(resource: &Resource) -> PanelCell {
    match (resource.activity, resource.standing) {
        (Activity::Waiting, _) => PanelCell::state("held back, no network", PanelTone::Warning),
        (Activity::Retrying { failures }, _) => PanelCell::state(
            format!("failed {failures} times, trying again"),
            PanelTone::Warning,
        ),
        (Activity::Fetching, Standing::Fresh | Standing::Stale) => {
            PanelCell::state("loading again", PanelTone::Info)
        }
        (Activity::Fetching, _) | (_, Standing::Loading) => {
            PanelCell::state("loading", PanelTone::Info)
        }
        (_, Standing::Fresh) => PanelCell::state("fresh", PanelTone::Success),
        (_, Standing::Stale) => PanelCell::state("stale", PanelTone::Warning),
        (_, Standing::Failed) => PanelCell::state("failed", PanelTone::Danger),
    }
}

fn standing_of(write: &Write) -> PanelCell {
    match write.standing {
        WriteStanding::First(Activity::Waiting) => {
            PanelCell::state("held back, no network", PanelTone::Warning)
        }
        WriteStanding::First(Activity::Retrying { failures }) => PanelCell::state(
            format!("failed {failures} times, trying again"),
            PanelTone::Warning,
        ),
        WriteStanding::First(_) => PanelCell::state("being sent", PanelTone::Info),
        WriteStanding::Behind => PanelCell::state("behind another", PanelTone::Neutral),
        WriteStanding::Refused => PanelCell::state("refused", PanelTone::Danger),
        WriteStanding::Unresumed => {
            PanelCell::state("left, and nothing resumes it", PanelTone::Warning)
        }
    }
}

#[cfg(test)]
#[path = "remote_panel.test.rs"]
mod tests;
