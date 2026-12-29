use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::time::Duration;

use reactive_core::{RwSignal, detached, effect, signal};
use serde::Serialize;
use ui_tree::{PanelBlock, PanelCell, PanelControl, PanelData, PanelTable};

use super::*;
use crate::panels::{Log, Rows, register};
use crate::{Size, SurfaceCanvas, SurfaceEnv};

type Fill = Rc<dyn Fn(&mut View)>;

/// A panel that says what `fill` does.
struct Saying {
    title: String,
    fill: Fill,
}

impl Panel for Saying {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn describe(&self, view: &mut View) {
        (self.fill)(view);
    }
}

/// A panel of another type.
struct Other;

impl Panel for Other {
    fn title(&self) -> String {
        "other".into()
    }

    fn describe(&self, _view: &mut View) {}
}

fn say(title: &str, fill: impl Fn(&mut View) + 'static) -> Log {
    register(|| Saying {
        title: title.into(),
        fill: Rc::new(fill),
    })
}

/// Registers what `register` does under an owner of its own, answering it.
fn owned<R>(register: impl FnOnce() -> R) -> OwnerId {
    let scope = owner_scope();
    register();
    scope.id()
}

fn content() -> Result<impl crate::LayoutItem, crate::LayoutError> {
    crate::StyledContainer::new(
        crate::LayoutStyle::default(),
        |_| crate::RectStyle::default(),
        Vec::new(),
    )
}

fn listed() -> Vec<(String, u32)> {
    read_panels(&PanelAsk::default())
        .answer
        .panels
        .into_iter()
        .map(|panel| (panel.title, panel.key.nth))
        .collect()
}

fn key_of(title: &str) -> PanelKey {
    read_panels(&PanelAsk::default())
        .answer
        .panels
        .into_iter()
        .find(|panel| panel.title == title)
        .expect("a panel of that title")
        .key
}

fn read(title: &str, open_row: Option<&str>) -> (PanelReport, PanelActions) {
    let read = read_panels(&PanelAsk {
        shown: Some(key_of(title)),
        open_row: open_row.map(str::to_owned),
    });
    (
        read.answer.shown.expect("the panel asked for"),
        read.actions,
    )
}

/// The number of the control called `label`, among the panel's own, its rows' and those of the open row.
fn action_of(report: &PanelReport, label: &str) -> u32 {
    let blocks = report
        .blocks
        .iter()
        .chain(report.detail.iter().flat_map(|detail| &detail.blocks));
    blocks
        .flat_map(|block| match block {
            PanelBlock::Controls(controls) => controls.clone(),
            PanelBlock::Table(table) => table
                .rows
                .iter()
                .flat_map(|row| row.controls.clone())
                .collect(),
            _ => Vec::new(),
        })
        .find_map(|control| match control {
            PanelControl::Button {
                action,
                label: said,
                ..
            }
            | PanelControl::Switch {
                action,
                label: said,
                ..
            } => (said == label).then_some(action),
        })
        .unwrap_or_else(|| panic!("no control called {label}"))
}

fn table_of(report: &PanelReport) -> &PanelTable {
    match report.blocks.as_slice() {
        [PanelBlock::Table(table)] => table,
        blocks => panic!("not one table: {blocks:?}"),
    }
}

fn data_of(value: &(impl Serialize + Clone + 'static)) -> PanelData {
    let value = value.clone();
    say("data", move |view| view.data("Value", &value));
    match read("data", None).0.blocks.remove(0) {
        PanelBlock::Data(data) => data,
        block => panic!("not a value: {block:?}"),
    }
}

/// A value's parts as they are read, each indented under what holds it.
fn parts_of(value: &(impl Serialize + Clone + 'static)) -> Vec<String> {
    data_of(value)
        .nodes
        .into_iter()
        .map(|node| {
            let indent = "  ".repeat(node.depth);
            match node.name.is_empty() {
                true => format!("{indent}{}", node.value.shown),
                false => format!("{indent}{}: {}", node.name, node.value.shown),
            }
        })
        .collect()
}

#[test]
fn a_registered_panel_is_listed_and_described_when_it_is_asked_for() {
    let attempts = signal(3);
    say("connection", move |view| {
        view.heading("Socket");
        view.fact("State", PanelCell::state("open", PanelTone::Success));
        view.fact("Attempts", attempts.get());
        view.text("nothing wrong");
    });
    assert_eq!(listed(), [("connection".to_owned(), 0)]);
    assert!(read_panels(&PanelAsk::default()).answer.shown.is_none());

    attempts.set(4);
    let (report, _) = read("connection", None);
    let fact = |label: &str, value| ui_tree::PanelFact {
        label: label.into(),
        value,
    };
    assert_eq!(
        report.blocks,
        [
            PanelBlock::Heading("Socket".into()),
            PanelBlock::Facts(vec![
                fact("State", PanelCell::State("open".into(), PanelTone::Success)),
                fact("Attempts", PanelCell::Number(4.0)),
            ]),
            PanelBlock::Text("nothing wrong".into()),
        ]
    );
}

#[test]
fn a_panel_goes_with_the_owner_it_was_registered_under() {
    let owner = owned(|| say("page", |_| {}));
    let key = key_of("page");
    dispose_owner(owner);
    let read = read_panels(&PanelAsk {
        shown: Some(key),
        open_row: None,
    });
    assert!(read.answer.panels.is_empty());
    assert!(read.answer.shown.is_none(), "and is not described");
}

#[test]
fn a_panel_goes_with_its_surface_and_one_detached_stays() {
    let canvas = SurfaceCanvas::new_in(Size::new(100.0, 100.0), &SurfaceEnv::default(), || {
        say("canvas", |_| {});
        detached(|| say("run", |_| {}));
        Ok(crate::box_item(content()?))
    })
    .expect("a canvas");
    assert_eq!(listed(), [("canvas".to_owned(), 0), ("run".to_owned(), 1)]);
    drop(canvas);
    assert_eq!(listed(), [("run".to_owned(), 1)]);
}

#[test]
fn the_panels_of_a_surface_are_its_own_and_those_of_the_surfaces_inside_it() {
    let canvas = |title: &'static str| {
        SurfaceCanvas::new(Size::new(100.0, 100.0), move || {
            say(title, |_| {});
            Ok(crate::box_item(content()?))
        })
        .expect("a canvas")
    };
    let outer = canvas("outer");
    let inner = outer.with_entered(|| canvas("inner"));
    let beside = canvas("beside");
    say("run", |_| {});
    let listed_in = |canvas: &SurfaceCanvas| -> Vec<String> {
        read_panels_in(canvas.surface().handle(), &PanelAsk::default())
            .answer
            .panels
            .into_iter()
            .map(|panel| panel.title)
            .collect()
    };
    assert_eq!(listed_in(&outer), ["outer", "inner"]);
    assert_eq!(listed_in(&inner), ["inner"]);
    assert_eq!(listed_in(&beside), ["beside"]);

    let beside = read_panels_in(
        outer.surface().handle(),
        &PanelAsk {
            shown: Some(key_of("beside")),
            open_row: None,
        },
    );
    assert!(
        beside.answer.shown.is_none(),
        "nor is a neighbor's described"
    );
}

#[test]
fn a_panel_is_read_and_acted_on_in_its_own_surface() {
    let canvas = SurfaceCanvas::new_in(Size::new(320.0, 100.0), &SurfaceEnv::default(), || {
        let pressed = signal(0.0);
        say("canvas", move |view| {
            view.fact("Width", crate::peek_surface_size().width);
            view.fact("Pressed", pressed.get());
            view.button("Press", move || {
                pressed.set(crate::peek_surface_size().width)
            });
        });
        Ok(crate::box_item(content()?))
    })
    .expect("a canvas");
    let (report, actions) = read("canvas", None);
    assert!(actions.run(action_of(&report, "Press")));
    let PanelBlock::Facts(facts) = &read("canvas", None).0.blocks[0] else {
        panic!("facts first")
    };
    assert!(
        facts
            .iter()
            .all(|fact| fact.value == PanelCell::Number(320.0)),
        "{facts:?}"
    );
    drop(canvas);
}

#[test]
fn two_of_a_kind_are_told_apart_and_keep_their_numbers() {
    register(|| Other);
    let first = owned(|| say("first", |_| {}));
    say("second", |_| {});
    let second = key_of("second");
    assert_eq!(second.kind, key_of("first").kind);
    assert_ne!(second.kind, key_of("other").kind);
    assert_eq!((key_of("first").nth, second.nth), (0, 1));

    dispose_owner(first);
    assert_eq!(key_of("second"), second);
    say("back", |_| {});
    assert_eq!(
        key_of("back").nth,
        0,
        "one that comes back is the one it was"
    );
}

#[test]
fn reading_a_panel_follows_nothing() {
    let shown = signal(1);
    let ran = Rc::new(Cell::new(0));
    say("panel", move |view| view.fact("Shown", shown.get()));
    let counting = Rc::clone(&ran);
    effect(move || {
        counting.set(counting.get() + 1);
        drop(read("panel", None));
    });
    shown.set(2);
    assert_eq!(ran.get(), 1);
}

#[test]
fn only_the_panel_asked_for_is_described_and_only_its_open_row_opens() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let writing = Rc::clone(&log);
    say("other", move |_| writing.borrow_mut().push("other".into()));
    let writing = Rc::clone(&log);
    say("rows", move |view| {
        view.table(["Name"], |rows| {
            for name in ["a", "b"] {
                let writing = Rc::clone(&writing);
                rows.row(name, [name.into()]).detail(move |view| {
                    writing.borrow_mut().push(name.into());
                    view.text(format!("all of {name}"));
                });
            }
            rows.row("c", ["c".into()]);
        });
    });
    let (report, _) = read("rows", None);
    let opens: Vec<_> = table_of(&report).rows.iter().map(|row| row.opens).collect();
    assert_eq!(opens, [true, true, false]);
    assert!(report.detail.is_none());
    assert!(log.borrow().is_empty(), "nothing opened: {log:?}");

    let detail = read("rows", Some("b")).0.detail.expect("the open row");
    assert_eq!(detail.row, "b");
    assert_eq!(detail.blocks, [PanelBlock::Text("all of b".into())]);
    assert_eq!(*log.borrow(), ["b"]);
    assert!(read("rows", Some("c")).0.detail.is_none());
}

#[test]
fn a_row_in_a_detail_opens_to_nothing() {
    fn row(rows: &mut Rows<'_, 1>, fill: impl FnOnce(&mut View)) {
        rows.row("a", ["a".into()]).detail(fill);
    }
    say("rows", |view| {
        view.table(["Name"], |rows| {
            row(rows, |view| {
                view.table(["Name"], |rows| row(rows, |_| panic!("opened again")));
            });
        });
    });
    let detail = read("rows", Some("a")).0.detail.expect("the open row");
    let [PanelBlock::Table(inside)] = detail.blocks.as_slice() else {
        panic!("not one table: {detail:?}")
    };
    assert!(!inside.rows[0].opens);
}

#[test]
fn a_control_changes_the_state_it_stands_for() {
    let (count, offline) = (signal(0), signal(false));
    let settled = Rc::new(Cell::new(0));
    let counting = Rc::clone(&settled);
    effect(move || {
        count.get();
        counting.set(counting.get() + 1);
    });
    say("controls", move |view| {
        view.button("Add two", move || {
            count.set(count.get() + 1);
            count.set(count.get() + 1);
        });
        view.switch("Offline", offline.get(), move |on| offline.set(on));
        view.table(["Row"], |rows| {
            let mut row = rows.row("row", ["row".into()]);
            row.button("Clear", move || count.set(0));
            row.detail(move |view| {
                view.button("Set ten", move || count.set(10));
            });
        });
    });
    let (report, actions) = read("controls", Some("row"));
    settled.set(0);
    assert!(actions.run(action_of(&report, "Add two")));
    assert_eq!((count.peek(), settled.get()), (2, 1), "as one batch");
    actions.run(action_of(&report, "Set ten"));
    assert_eq!(count.peek(), 10);
    actions.run(action_of(&report, "Clear"));
    assert_eq!(count.peek(), 0);

    actions.run(action_of(&report, "Offline"));
    assert!(offline.peek());
    let (report, actions) = read("controls", None);
    actions.run(action_of(&report, "Offline"));
    assert!(!offline.peek(), "it turns over what it was read as");
    assert!(!actions.run(99), "a number nobody was given does nothing");
}

#[test]
fn what_a_button_means_and_whether_it_can_be_pressed_is_told() {
    say("controls", |view| {
        view.button("Drop", || {})
            .tone(PanelTone::Danger)
            .disabled(true);
        view.button("Reload", || {});
    });
    let button = |action, label: &str, tone, disabled| PanelControl::Button {
        action,
        label: label.into(),
        tone,
        disabled,
    };
    assert_eq!(
        read("controls", None).0.blocks,
        [PanelBlock::Controls(vec![
            button(0, "Drop", PanelTone::Danger, true),
            button(1, "Reload", PanelTone::Neutral, false),
        ])]
    );
}

#[test]
fn a_control_of_a_panel_that_went_does_nothing() {
    let pressed = signal(0);
    let owner = owned(|| {
        let inner: RwSignal<i32> = signal(1);
        say("page", move |view| {
            view.button("Press", move || pressed.set(inner.get()));
        });
    });
    let (report, actions) = read("page", None);
    dispose_owner(owner);
    assert!(!actions.run(action_of(&report, "Press")));
    assert_eq!(pressed.peek(), 0);
}

#[test]
fn what_a_panel_makes_as_it_describes_itself_lasts_as_long_as_its_reading() {
    say("making", move |view| {
        let made = signal(1);
        view.button("Read", move || made.set(made.get() + 1));
    });
    drop(read("making", None));
    let before = reactive_core::live_signal_count();
    let (report, actions) = read("making", None);
    assert!(actions.run(action_of(&report, "Read")));
    drop(actions);
    assert_eq!(reactive_core::live_signal_count(), before);
}

#[test]
fn a_long_table_keeps_its_first_rows_and_says_how_many_more_there_are() {
    say("rows", |view| {
        view.table(["Nth"], |rows| {
            for nth in 0..2_412 {
                rows.row(nth, [nth.into()]).button("Drop", || {});
            }
        });
    });
    let (report, _) = read("rows", None);
    let table = table_of(&report);
    assert_eq!((table.rows.len(), table.omitted), (2_000, 412));
    assert_eq!(table.rows[1_999].cells, [PanelCell::Number(1_999.0)]);
}

#[test]
fn a_long_text_keeps_its_start_whole_and_says_how_much_more_there_is() {
    say("text", |view| view.text("é".repeat(40_000)));
    let (report, _) = read("text", None);
    let [PanelBlock::Text(text)] = report.blocks.as_slice() else {
        panic!("not one text")
    };
    assert_eq!((text.shown.len(), text.omitted), (65_536, 14_464));
}

#[test]
fn a_large_value_keeps_its_first_parts_and_says_how_many_more_there_are() {
    let data = data_of(&vec![0_u8; 5_000]);
    assert_eq!((data.nodes.len(), data.omitted), (2_000, 3_001));
    assert_eq!(data.nodes[0].value.shown, "[5000]", "and counts them all");
}

#[derive(Clone, Serialize)]
struct Settings {
    zone: Option<String>,
    accent: Accent,
    scale: f32,
    ports: BTreeMap<(u8, &'static str), u16>,
    spare: Option<u8>,
}

#[derive(Clone, Serialize)]
enum Accent {
    Named(&'static str),
    Mixed { red: u8 },
    Plain,
}

#[test]
fn a_value_is_folded_into_its_fields_in_the_order_they_are_declared() {
    let settings = Settings {
        zone: Some("America/Santiago".into()),
        accent: Accent::Mixed { red: 7 },
        scale: 0.1,
        ports: BTreeMap::from([((1, "web"), 80)]),
        spare: None,
    };
    assert_eq!(
        parts_of(&settings),
        [
            "Settings",
            "  zone: \"America/Santiago\"",
            "  accent: Mixed",
            "    red: 7",
            "  scale: 0.1",
            "  ports: {1}",
            "    1, web: 80",
            "  spare: None",
        ]
    );
}

#[test]
fn a_value_made_of_one_kind_says_which_it_is() {
    assert_eq!(parts_of(&Accent::Plain), ["Plain"]);
}

#[test]
fn a_value_that_wraps_another_shows_it_inside() {
    assert_eq!(
        parts_of(&(Accent::Named("teal"), true)),
        ["[2]", "  0: Named", "    0: \"teal\"", "  1: true"]
    );
}

#[derive(Clone)]
struct Refusing;

impl Serialize for Refusing {
    fn serialize<S: serde::Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("a lock is held"))
    }
}

#[test]
fn a_value_that_will_not_be_read_says_why() {
    assert_eq!(
        parts_of(&vec![Refusing]),
        ["cannot be shown: a lock is held"]
    );
}

#[test]
fn how_long_the_panels_have_been_kept_is_counted_from_the_first() {
    assert_eq!(
        read_panels(&PanelAsk::default()).answer.elapsed,
        Duration::ZERO
    );
    reactive_core::advance_clock(Duration::from_secs(5));
    register(|| Other);
    reactive_core::advance_clock(Duration::from_secs(3));
    register(|| Other);
    assert_eq!(
        read_panels(&PanelAsk::default()).answer.elapsed,
        Duration::from_secs(3)
    );
}

fn seconds(seconds: u64) {
    reactive_core::advance_clock(Duration::from_secs(seconds));
}

/// A panel's history as it reads: when, what, and how it went.
fn history_of(title: &str) -> Vec<String> {
    let history = read(title, None).0.history;
    let mut lines: Vec<_> = history.entries.iter().map(line_of).collect();
    if history.dropped > 0 {
        lines.insert(0, format!("{} more", history.dropped));
    }
    lines
}

fn line_of(entry: &PanelEntry) -> String {
    let PanelEntry {
        what,
        with,
        about,
        at,
        course,
    } = entry;
    let with = with.iter().map(|with| format!(" {with}"));
    let about = about.iter().map(|row| format!(" [{row}]"));
    let said: String = with.chain(about).collect();
    let course = match course {
        PanelCourse::Moment => String::new(),
        PanelCourse::Running => ", running".into(),
        PanelCourse::Ended { lasted, tone } => format!(", {}s {tone:?}", lasted.as_secs()),
    };
    format!("{}s {what}{said}{course}", at.as_secs())
}

#[test]
fn what_happens_is_told_in_order_with_when_it_did() {
    let log = say("pages", |_| {});
    seconds(2);
    log.record(|| Entry::new("Pushed").with("Settings"));
    seconds(3);
    log.record(|| Entry::new("Popped").about(7));
    assert_eq!(history_of("pages"), ["2s Pushed Settings", "5s Popped [7]"]);
}

#[test]
fn work_is_told_as_running_and_then_by_how_long_it_took_and_how_it_went() {
    let log = say("loads", |_| {});
    let load = log.begin(|| Entry::new("Load"));
    let canceled = log.begin(|| Entry::new("Search"));
    seconds(4);
    assert_eq!(
        history_of("loads"),
        ["0s Load, running", "0s Search, running"]
    );
    load.finish(PanelTone::Success);
    seconds(1);
    drop(canceled);
    seconds(1);
    assert_eq!(
        history_of("loads"),
        ["0s Load, 4s Success", "0s Search, 5s Neutral"]
    );
}

#[test]
fn a_history_lets_go_of_its_oldest_entries_and_says_how_many() {
    let log = say("moves", |_| {});
    let work = log.begin(|| Entry::new("Work"));
    for nth in 1..=257 {
        log.record(|| Entry::new(format!("Move {nth}")));
    }
    let history = history_of("moves");
    assert_eq!(history.len(), 257);
    assert_eq!(history[..2], ["2 more", "0s Move 2"]);
    work.finish(PanelTone::Success);
    assert_eq!(history_of("moves"), history, "its work is let go of too");
}

#[test]
fn each_panel_has_a_history_of_its_own() {
    let (first, second) = (say("first", |_| {}), say("second", |_| {}));
    first.record(|| Entry::new("One"));
    second.record(|| Entry::new("Two"));
    assert_eq!(history_of("first"), ["0s One"]);
    assert_eq!(history_of("second"), ["0s Two"]);
}

#[test]
fn writing_down_what_happens_follows_nothing() {
    let log = say("loads", |_| {});
    let name = signal("todos");
    let ran = Rc::new(Cell::new(0));
    let counting = Rc::clone(&ran);
    effect(move || {
        counting.set(counting.get() + 1);
        log.record(|| Entry::new("Load").with(name.get()));
        log.begin(|| Entry::new("Load").with(name.get()))
            .finish(PanelTone::Success);
    });
    name.set("notes");
    assert_eq!(ran.get(), 1);
}

#[test]
fn nothing_is_written_to_a_panel_that_went() {
    let kept: Rc<Cell<Option<Log>>> = Rc::default();
    let keeping = Rc::clone(&kept);
    let owner = owned(move || keeping.set(Some(say("page", |_| {}))));
    let log = kept.get().expect("the panel's log");
    let work = log.begin(|| Entry::new("Load"));
    dispose_owner(owner);
    log.record(|| panic!("nobody is left to read it"));
    work.finish(PanelTone::Success);
    say("page", |_| {});
    assert!(history_of("page").is_empty(), "nor to the one after it");
}

/// Hands what this build kept to the next one, which `next` is: a thread has a registry of its own, as a library does.
#[cfg(feature = "dev")]
fn swapped(next: impl FnOnce(&dyn Fn()) + Send + 'static) {
    let snapshot = crate::hot_snapshot_json();
    std::thread::spawn(move || next(&|| crate::hot_restore_json(&snapshot)))
        .join()
        .expect("the next build runs");
}

#[cfg(feature = "dev")]
#[test]
fn a_history_goes_on_in_the_build_swapped_in() {
    let log = say("loads", |_| {});
    seconds(1);
    log.record(|| Entry::new("Pushed").with("Settings").about("a"));
    let done = log.begin(|| Entry::new("Load"));
    let _running = log.begin(|| Entry::new("Search"));
    seconds(2);
    done.finish(PanelTone::Danger);
    seconds(1);
    swapped(|restore| {
        restore();
        seconds(6);
        let log = say("loads", |_| {});
        log.record(|| Entry::new("Back"));
        assert_eq!(
            history_of("loads"),
            [
                "1s Pushed Settings [a]",
                "1s Load, 2s Danger",
                "1s Search, 3s Neutral",
                "10s Back"
            ]
        );
    });
}

/// An application's setup runs before the snapshot is handed over, and a panel registered there stays for the run.
#[cfg(feature = "dev")]
#[test]
fn a_panel_registered_before_the_snapshot_arrives_goes_on_from_it_too() {
    let log = say("run", |_| {});
    seconds(5);
    for nth in 0..200 {
        log.record(|| Entry::new(format!("Old {nth}")));
    }
    swapped(|restore| {
        let log = say("run", |_| {});
        let work = log.begin(|| Entry::new("Start"));
        for nth in 0..99 {
            log.record(|| Entry::new(format!("New {nth}")));
        }
        seconds(1);
        restore();
        seconds(1);
        work.finish(PanelTone::Success);
        let history = history_of("run");
        assert_eq!(history[..2], ["44 more", "5s Old 44"]);
        assert_eq!(
            history[156..159],
            ["5s Old 199", "5s Start, 2s Success", "5s New 0"]
        );
        assert_eq!(history.len(), 257);
    });
}

#[cfg(feature = "dev")]
#[test]
fn a_panel_that_does_not_come_back_has_its_history_dropped_with_the_next_build() {
    say("gone", |_| {}).record(|| Entry::new("Old"));
    swapped(|restore| {
        restore();
        swapped(|restore| {
            restore();
            say("gone", |_| {});
            assert!(history_of("gone").is_empty());
        });
    });
}
