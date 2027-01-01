use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::Duration;

use geometry_core::Size;
use layout_core::LayoutStyle;
use reactive_core::{
    OwnerId, Task, advance_clock, current_surface, dispose_owner, drain_tasks, hold_tasks,
    owner_scope, run_held_tasks, spawn_future, spawn_stream, spawn_task, wait, with_owner,
};
use ui_core::{Container, NestedCanvas, Surface, box_item, set_page_title};
use ui_tree::{PanelAsk, PanelBlock, PanelControl, PanelCourse, PanelEntry, PanelKey, PanelRow};

use super::*;
use crate::panels::registry::{PanelRead, read_panels, read_panels_in};

/// A surface whose background work runs when a test says, on its own thread.
struct Held(Rc<Surface>);

impl Held {
    fn new() -> Self {
        let surface = Surface::new();
        hold_tasks(surface.handle());
        Self(surface)
    }

    fn within<R>(&self, f: impl FnOnce() -> R) -> R {
        self.0.with_entered(f)
    }

    /// Runs the work held and hands over what it answers, answering whether any of it panicked.
    fn finish(&self) -> bool {
        let worked = catch_unwind(AssertUnwindSafe(|| run_held_tasks(self.0.handle())));
        let handed = catch_unwind(AssertUnwindSafe(drain_tasks));
        worked.is_err() || handed.is_err()
    }
}

/// An owner below another, as a component's is.
fn component() -> OwnerId {
    owner_scope().id()
}

fn listed() -> Vec<(String, PanelKey)> {
    let panels = read_panels(&PanelAsk::default()).answer.panels;
    panels
        .into_iter()
        .map(|panel| (panel.title, panel.key))
        .collect()
}

/// The panel of every task, with the row under `open` opened.
fn read(open: Option<&str>) -> PanelRead {
    let (title, key) = listed().swap_remove(0);
    assert_eq!(title, "Background tasks");
    read_panels(&PanelAsk {
        shown: Some(key),
        open_row: open.map(str::to_owned),
    })
}

fn rows_of(read: &PanelRead) -> Vec<PanelRow> {
    let report = read.answer.shown.as_ref().expect("it is registered");
    let tables = report.blocks.iter().filter_map(|block| match block {
        PanelBlock::Table(table) => Some(table.rows.clone()),
        _ => None,
    });
    tables.flatten().collect()
}

fn rows() -> Vec<PanelRow> {
    rows_of(&read(None))
}

fn words(cell: &PanelCell) -> String {
    match cell {
        PanelCell::Text(text) => text.shown.clone(),
        PanelCell::State(name, _) => name.clone(),
        other => panic!("it is told in words: {other:?}"),
    }
}

/// What each row is called, and how it stands.
fn states() -> Vec<[String; 2]> {
    let told = |row: &PanelRow| [words(&row.cells[0]), words(&row.cells[2])];
    rows().iter().map(told).collect()
}

fn history() -> Vec<PanelEntry> {
    read(None).answer.shown.expect("registered").history.entries
}

/// What the last thing that ended is called, how it is said to have ended, how long it took and its tone.
fn last_ending() -> (String, String, Duration, PanelTone) {
    let entry = history().pop().expect("something was told");
    let PanelCourse::Ended { lasted, tone } = entry.course else {
        panic!("it has not ended: {entry:?}");
    };
    (entry.what, entry.with.expect("how it ended"), lasted, tone)
}

/// Presses the one button of the row called `name`.
fn cancel(name: &str) {
    let read = read(None);
    let row = rows_of(&read)
        .into_iter()
        .find(|row| words(&row.cells[0]) == name)
        .expect("it is listed");
    let [PanelControl::Button { action, label, .. }] = &row.controls[..] else {
        panic!("it can be canceled and nothing else: {row:?}");
    };
    assert!(label.starts_with("Cancel"), "{label}");
    assert!(read.actions.run(*action));
}

fn work() -> Task {
    spawn_task(|| (), |()| {})
}

#[test]
fn the_panel_comes_with_the_first_task_and_says_what_started_it_and_how_long_ago() {
    watch();
    watch();
    assert!(listed().is_empty());
    let held = Held::new();
    held.within(|| spawn_task(|| (), |()| {}));
    let at = format!("{}:{}", file!(), line!() - 1);
    held.within(|| with_owner(Some(component()), work).named("save"));
    held.within(|| detached(work).named("sync"));
    advance_clock(Duration::from_secs(3));

    assert_eq!(listed().len(), 1);
    let told: Vec<_> = rows().into_iter().map(|row| row.cells).collect();
    let cells = |name: String, lasts_as_long_as: &str| {
        vec![
            name.into(),
            "task".into(),
            PanelCell::state("running", PanelTone::Info),
            Duration::from_secs(3).into(),
            0u64.into(),
            lasts_as_long_as.into(),
        ]
    };
    assert_eq!(
        told,
        [
            cells(at, "its surface"),
            cells("save".into(), "a component"),
            cells("sync".into(), "the application"),
        ]
    );

    held.finish();
    let blocks = read(None).answer.shown.expect("it stays").blocks;
    assert_eq!(
        blocks,
        [PanelBlock::Text("No background task is running.".into())]
    );
}

#[test]
fn a_named_task_says_in_its_detail_and_in_its_history_where_it_started() {
    watch();
    let held = Held::new();
    held.within(|| set_page_title(Some("Notes".into())));
    let task = held.within(|| spawn_task(|| (), |()| {}).named("save"));
    let at = format!("{}:{}", file!(), line!() - 1);
    let entry = history().swap_remove(0);
    assert_eq!(
        (entry.what, entry.with),
        ("save".into(), Some(format!("{at} · task")))
    );
    assert_eq!(entry.course, PanelCourse::Running);

    let key = rows()[0].key.clone();
    assert_eq!(entry.about.as_ref(), Some(&key));
    let detail = read(Some(&key)).answer.shown.expect("registered").detail;
    let [PanelBlock::Facts(facts)] = &detail.expect("it opens").blocks[..] else {
        panic!("it opens to facts alone");
    };
    assert_eq!(
        (facts[0].label.as_str(), &facts[0].value),
        ("Started at", &at.into())
    );
    assert_eq!(
        (facts[1].label.as_str(), &facts[1].value),
        ("Delivers in", &"Notes".into())
    );
    task.cancel();
}

#[test]
fn a_task_canceled_from_its_row_delivers_nothing_and_stays_until_its_work_ends() {
    watch();
    let held = Held::new();
    let delivered = Rc::new(Cell::new(false));
    let told = Rc::clone(&delivered);
    held.within(|| spawn_task(|| (), move |()| told.set(true)).named("save"));
    held.within(|| work().named("other"));
    advance_clock(Duration::from_secs(2));
    cancel("save");
    assert_eq!(Rc::strong_count(&delivered), 1, "its callback is let go of");
    assert_eq!(
        states(),
        [["save", "canceled, still working"], ["other", "running"]]
    );
    assert!(
        rows()[0].controls.is_empty(),
        "nothing more can be done to it"
    );

    held.finish();
    assert!(!delivered.get());
    assert!(rows().is_empty());
    let canceled = history().swap_remove(0);
    assert_eq!(canceled.what, "save");
    assert_eq!(
        canceled.course,
        PanelCourse::Ended {
            lasted: Duration::from_secs(2),
            tone: PanelTone::Neutral,
        }
    );
}

#[test]
fn work_that_outlives_the_component_that_started_it_is_listed_until_it_ends() {
    watch();
    let held = Held::new();
    let page = held.within(component);
    held.within(|| with_owner(Some(page), work).named("save"));
    held.within(|| dispose_owner(page));
    let gone = "never answered, what it belonged to is gone";
    assert_eq!(
        states(),
        [["save".to_owned(), format!("{gone}, still working")]]
    );
    let (_, how, _, tone) = last_ending();
    assert!(how.ends_with(gone), "{how}");
    assert_eq!(tone, PanelTone::Warning);
    held.finish();
    assert!(rows().is_empty());
}

#[test]
fn a_canceled_future_goes_at_once() {
    watch();
    let held = Held::new();
    held.within(|| spawn_future(wait(Duration::from_secs(60)), |()| {}).named("pause"));
    cancel("pause");
    assert!(rows().is_empty());
    assert_eq!(last_ending().3, PanelTone::Neutral);
}

#[test]
fn a_stream_says_how_much_it_has_delivered() {
    watch();
    let held = Held::new();
    let (send, kept) = std::sync::mpsc::channel();
    held.within(|| {
        spawn_stream(
            move |out| {
                out.emit(1);
                out.emit(2);
                send.send(out).ok();
            },
            |_| {},
            || {},
        )
    });
    held.finish();
    let _open = kept.recv().expect("it is still open");
    assert_eq!(rows()[0].cells[1], "stream".into());
    assert_eq!(rows()[0].cells[4], 2u64.into());
}

/// A panic may say what the application keeps private, so the panel says that there was one and never which.
#[test]
fn each_ending_reaches_the_history_with_its_tone_and_nothing_of_a_panic() {
    watch();
    let held = Held::new();
    let ends = |start: &dyn Fn() -> Task| {
        held.within(|| start().named("it"));
        advance_clock(Duration::from_secs(1));
        held.finish();
        assert!(rows().is_empty());
        let (what, how, lasted, tone) = last_ending();
        assert_eq!((what.as_str(), lasted), ("it", Duration::from_secs(1)));
        let (place, how) = how.split_once(" · ").expect("where, and how");
        assert!(place.starts_with(file!()), "{place}");
        (how.to_owned(), tone)
    };
    let told = |how: &str, tone| (how.to_owned(), tone);
    assert_eq!(ends(&work), told("delivered", PanelTone::Success));
    assert_eq!(
        ends(&|| spawn_future(async {}, |()| {})),
        told("delivered", PanelTone::Success)
    );
    assert_eq!(
        ends(&|| spawn_task(|| panic!("secret"), |()| {})),
        told("its work panicked", PanelTone::Danger)
    );
    assert_eq!(
        ends(&|| spawn_task(|| (), |()| panic!("secret"))),
        told("its callback panicked", PanelTone::Danger)
    );
}

#[test]
fn a_task_that_ran_before_the_panels_were_kept_is_in_it() {
    let held = Held::new();
    held.within(|| work().named("setup"));
    watch();
    assert_eq!(states(), [["setup", "running"]]);
    held.finish();
    assert_eq!(last_ending().3, PanelTone::Success);
}

#[test]
fn a_canvas_lists_its_own_tasks_and_none_of_its_neighbor_s() {
    let canvas = |name: &'static str| {
        NestedCanvas::new(Size::new(100.0, 100.0), move || {
            open_canvas();
            hold_tasks(current_surface().expect("a canvas is a surface"));
            work().named(name);
            Ok(box_item(Container::new(LayoutStyle::new(), Vec::new())?))
        })
        .expect("a canvas")
    };
    let listed_in = |canvas: &NestedCanvas| -> Vec<String> {
        let surface = canvas.surface().handle();
        let panels = read_panels_in(surface, &PanelAsk::default()).answer.panels;
        assert_eq!(panels.len(), 1);
        let read = read_panels_in(
            surface,
            &PanelAsk {
                shown: Some(panels[0].key),
                open_row: None,
            },
        );
        let rows = rows_of(&read);
        rows.iter().map(|row| words(&row.cells[0])).collect()
    };
    let (first, second) = (canvas("first"), canvas("second"));
    let inner = first.with_entered(Surface::new);
    hold_tasks(inner.handle());
    inner.with_entered(|| work().named("inner"));
    assert_eq!(listed_in(&first), ["first", "inner"]);
    assert_eq!(listed_in(&second), ["second"]);
    let all: Vec<_> = states().into_iter().map(|[name, _]| name).collect();
    assert_eq!(all, ["first", "second", "inner"]);

    drop(second);
    let titles: Vec<_> = listed().into_iter().map(|(title, _)| title).collect();
    assert_eq!(titles, ["Background tasks", "Background tasks (canvas)"]);
}

#[test]
fn rust_generated_from_a_rsx_is_told_as_that_file() {
    assert_eq!(
        rsx_of("apps/shop/src/.telar/../../.telar/build/__modules/../ui/home.rs").as_deref(),
        Some("ui/home.rsx")
    );
    assert_eq!(
        rsx_of("/home/ada/shop/.telar/build-hot/app.rs").as_deref(),
        Some("app.rsx")
    );
    assert_eq!(
        rsx_of(r"C:\shop\src\.telar\..\..\.telar\build\ui\home.rs").as_deref(),
        Some("ui/home.rsx")
    );
    assert_eq!(rsx_of("apps/shop/src/main.rs"), None);
    assert_eq!(rsx_of("../shop/src/build/main.rs"), None);
}

#[test]
fn a_task_somebody_cancels_as_it_is_told_of_is_not_left_as_running() {
    let _canceling = observe_tasks(|event| {
        if let TaskEvent::Started(task) = event {
            cancel_task(task.id);
        }
    });
    watch();
    let held = Held::new();
    held.within(work);
    assert_eq!(
        rows()[0].cells[2],
        PanelCell::state("canceled, still working", PanelTone::Neutral)
    );
    held.finish();
    assert!(rows().is_empty());
}
