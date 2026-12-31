use std::time::Duration;

use reactive_core::{advance_clock, drain_tasks, fire_timers};
use remote_core::{Changed, Failure, Fetch, Keep, Mutate, Policy, Retry, RunId, mutation, remote};
use serde::{Deserialize, Serialize};
use ui_tree::{PanelAsk, PanelBlock, PanelControl, PanelReport, PanelRow};

use super::*;
use crate::panels::registry::{PanelRead, read_panels};

#[derive(Clone, Debug, PartialEq)]
struct Missing;

impl Failure for Missing {
    fn retry(&self) -> Retry {
        Retry::Never
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Todos {
    page: u32,
}

impl Fetch for Todos {
    type Data = Vec<String>;
    type Error = Missing;

    async fn fetch(self) -> Result<Vec<String>, Missing> {
        match self.page {
            1 => Ok(vec!["Milk".to_owned()]),
            _ => Err(Missing),
        }
    }

    fn policy() -> Policy<Self> {
        Policy::new().keep(Keep::named("todos", 1))
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Weather(&'static str);

impl Fetch for Weather {
    type Data = u32;
    type Error = Missing;

    async fn fetch(self) -> Result<u32, Missing> {
        Ok(21)
    }
}

#[derive(Clone)]
struct Rename;

impl Mutate for Rename {
    type Output = ();
    type Error = Missing;

    async fn send(self, _: RunId) -> Result<(), Missing> {
        Ok(())
    }

    fn changes(&self, _: Result<&(), &Missing>, _: &mut Changed) {}
}

fn turn() {
    fire_timers();
    drain_tasks();
}

/// The one panel there is, with the row under `open` opened.
fn read(open: Option<&str>) -> (PanelReport, PanelRead) {
    let panels = read_panels(&PanelAsk::default()).answer.panels;
    assert_eq!(panels.len(), 1);
    let mut read = read_panels(&PanelAsk {
        shown: Some(panels[0].key),
        open_row: open.map(str::to_owned),
    });
    let report = read.answer.shown.take().expect("it is registered");
    (report, read)
}

fn rows(report: &PanelReport) -> Vec<PanelRow> {
    let tables = report.blocks.iter().filter_map(|block| match block {
        PanelBlock::Table(table) => Some(table.rows.clone()),
        _ => None,
    });
    tables.flatten().collect()
}

/// The name and the state of every row, resources first.
fn states() -> Vec<[String; 2]> {
    let told = |cell: &PanelCell| match cell {
        PanelCell::Text(text) => text.shown.clone(),
        PanelCell::State(name, _) => name.clone(),
        other => panic!("a name and a state are words: {other:?}"),
    };
    rows(&read(None).0)
        .iter()
        .map(|row| [told(&row.cells[0]), told(&row.cells[1])])
        .collect()
}

/// Presses the control `named` of the panel, or of the row `of`.
fn press(named: &str, of: Option<&str>) {
    let (report, read) = read(None);
    let controls: Vec<_> = match of {
        Some(key) => rows(&report)
            .into_iter()
            .filter(|row| row.key == key)
            .flat_map(|row| row.controls)
            .collect(),
        None => report
            .blocks
            .into_iter()
            .flat_map(|block| match block {
                PanelBlock::Controls(controls) => controls,
                _ => Vec::new(),
            })
            .collect(),
    };
    let action = controls.iter().find_map(|control| match control {
        PanelControl::Button {
            action,
            label,
            disabled: false,
            ..
        }
        | PanelControl::Switch { action, label, .. }
            if label == named =>
        {
            Some(*action)
        }
        _ => None,
    });
    assert!(read.actions.run(action.expect("it can be pressed")));
}

const FIRST: &str = r#"Todos {"page":1}"#;

#[test]
fn a_cache_has_a_panel_once_something_is_asked_through_it() {
    watch();
    assert!(read_panels(&PanelAsk::default()).answer.panels.is_empty());
    let _todos = remote(|| Todos { page: 1 });
    assert_eq!(states(), [[FIRST, "loading"]]);
    turn();
    assert_eq!(states(), [[FIRST, "fresh"]]);
    advance_clock(Duration::from_secs(60));
    assert_eq!(states(), [[FIRST, "stale"]]);
}

#[test]
fn a_cache_that_was_used_before_anybody_watched_has_one_too() {
    remote_core::remote_cache().prefetch(Weather("Punta Arenas"));
    watch();
    assert_eq!(states(), [[r#"Weather("Punta Arenas")"#, "loading"]]);
}

#[test]
fn a_resource_is_asked_for_again_and_its_loads_are_written_down() {
    watch();
    let (first, other) = (remote(|| Todos { page: 1 }), remote(|| Todos { page: 2 }));
    turn();
    assert!(first.get().is_ready() && other.get().as_failed().is_some());
    let second = r#"Todos {"page":2}"#;
    assert_eq!(states(), [[FIRST, "fresh"], [second, "failed"]]);
    press("Mark stale", Some(FIRST));
    assert_eq!(states()[0], [FIRST, "loading again"]);
    turn();
    press("Let go", Some(FIRST));
    assert!(first.get().is_loading());
    turn();

    let history = read(None).0.history.entries;
    let tones: Vec<_> = history
        .iter()
        .filter(|entry| entry.about.as_deref() == Some(FIRST))
        .map(|entry| {
            (
                entry.what.as_str(),
                format!("{:?}", entry.course).contains("Success"),
            )
        })
        .collect();
    assert_eq!(tones, [("Load", true); 3]);
}

#[test]
fn a_row_opens_to_the_data_its_policy_can_write_and_to_the_last_error() {
    watch();
    let _held = (
        remote(|| Todos { page: 1 }),
        remote(|| Todos { page: 2 }),
        remote(|| Weather("Arica")),
    );
    turn();
    let detail = |key: &str| {
        let detail = read(Some(key)).0.detail.expect("the row opens");
        format!("{:?}", detail.blocks)
    };
    assert!(detail(FIRST).contains("Milk"));
    assert!(detail(r#"Todos {"page":2}"#).contains("Missing"));
    assert!(detail(r#"Weather("Arica")"#).contains("nothing says how to write it"));
}

#[test]
fn the_network_is_taken_away_and_given_back() {
    watch();
    let rename = mutation::<Rename>();
    let _todos = remote(|| Todos { page: 1 });
    turn();
    press("No network", None);
    rename.run(Rename);
    turn();
    assert_eq!(states()[1], ["Rename", "held back, no network"]);
    press("No network", None);
    assert_eq!(states()[1], ["Rename", "being sent"]);
    turn();
    assert_eq!(states().len(), 1, "it was sent");
}
