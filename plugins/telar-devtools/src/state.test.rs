use std::cell::Cell;

use telar::backend::{PanelBlock, PanelControl, PanelCourse, PanelEntry, PanelFact, PanelReport};
use telar::panels::{self, Panel, View};
use telar::{Size, box_item, owner_scope};

use super::*;

/// A panel that shows how often its button was pressed.
struct Presses {
    title: &'static str,
    pressed: RwSignal<u32>,
}

impl Panel for Presses {
    fn title(&self) -> String {
        self.title.into()
    }

    fn describe(&self, view: &mut View) {
        let pressed = self.pressed;
        view.fact("Pressed", pressed.get());
        view.button("Press", move || pressed.set(pressed.peek() + 1));
    }
}

fn register(title: &'static str) {
    panels::register(|| Presses {
        title,
        pressed: signal(0),
    });
}

/// A canvas on which `titles` are registered.
fn canvas_of(titles: &'static [&'static str]) -> SurfaceCanvas {
    SurfaceCanvas::new(Size::new(100.0, 100.0), move || {
        titles.iter().copied().for_each(register);
        Ok(box_item(telar::StyledContainer::new(
            telar::LayoutStyle::default(),
            |_| telar::RectStyle::default(),
            Vec::new(),
        )?))
    })
    .expect("a canvas")
}

/// A model with a state panel over it, as one mounted counts itself.
fn mounted() -> Panels {
    let panels = Panels::new();
    panels.mounted.set(1);
    panels
}

/// Reads `source` again once it is due.
fn read_later(panels: Panels, source: &dyn PanelSource) {
    telar::testing::advance_time(READ_EVERY);
    panels.refresh(source);
}

fn titles(panels: Panels) -> Vec<String> {
    let choices = panels.choices().into_iter();
    choices.map(|panel| panel.title).collect()
}

fn key_of(panels: Panels, title: &str) -> PanelKey {
    let mut choices = panels.choices().into_iter();
    let panel = choices.find(|panel| panel.title == title);
    panel.expect("a panel of that title").key
}

fn facts(panels: Panels) -> Vec<PanelFact> {
    let blocks = panels.blocks.get();
    let facts = blocks.iter().filter_map(|block| match &**block {
        PanelBlock::Facts(facts) => Some(facts.clone()),
        _ => None,
    });
    facts.flatten().collect()
}

fn action(panels: Panels) -> u32 {
    let blocks = panels.blocks.get();
    let mut controls = blocks.iter().filter_map(|block| match &**block {
        PanelBlock::Controls(controls) => controls.first().cloned(),
        _ => None,
    });
    match controls.next() {
        Some(PanelControl::Button { action, .. }) => action,
        other => panic!("not a button: {other:?}"),
    }
}

#[test]
fn a_canvas_shows_the_panels_on_it_and_none_of_its_neighbors() {
    let first = canvas_of(&["Sync", "Cache"]);
    let second = canvas_of(&["Router"]);
    let panels = mounted();
    panels.refresh(&CanvasPanels::of(&first));
    assert_eq!(titles(panels), ["Sync", "Cache"]);
    assert_eq!(panels.title(), "Sync", "the first is shown");
    assert_eq!(panels.shown(), Shown::Panel);
    assert_eq!(facts(panels).len(), 1, "and described at once");

    let other = mounted();
    other.refresh(&CanvasPanels::of(&second));
    assert_eq!(titles(other), ["Router"]);
}

#[test]
fn a_control_runs_in_the_canvas_it_was_read_from() {
    let canvas = canvas_of(&["Sync"]);
    let source = CanvasPanels::of(&canvas);
    let panels = mounted();
    panels.refresh(&source);
    panels.press(action(panels));
    panels.refresh(&source);
    assert_eq!(facts(panels)[0].value, 1.into(), "pressed, and read again");
    read_later(panels, &source);
    assert_eq!(facts(panels)[0].value, 1.into(), "once");
}

#[test]
fn a_choice_stands_while_its_panel_is_gone_and_shows_it_again_when_it_is_back() {
    let canvas = canvas_of(&["Router"]);
    let source = CanvasPanels::of(&canvas);
    let page = || {
        canvas.with_entered(|| {
            let page = owner_scope();
            register("Sync");
            page.id()
        })
    };
    let first = page();
    let panels = mounted();
    panels.refresh(&source);
    panels.choose(Some(key_of(panels, "Sync")));
    panels.refresh(&source);
    panels.opened.set(Some(Opened::Row("7".into())));

    canvas.with_entered(|| telar::dispose_owner(first));
    read_later(panels, &source);
    assert_eq!(panels.shown(), Shown::Gone);
    assert_eq!(panels.title(), "Sync", "it is still said which it was");
    assert_eq!(titles(panels), ["Router", "Sync"], "and still a choice");

    page();
    read_later(panels, &source);
    assert_eq!(panels.shown(), Shown::Panel);
    assert_eq!(panels.title(), "Sync");
    assert_eq!(
        panels.opened.get(),
        Some(Opened::Row("7".into())),
        "open where it was"
    );
}

/// A source that answers what it is told to, and counts how often it is read.
#[derive(Default)]
struct Given {
    answer: RefCell<Option<PanelAnswer>>,
    reads: Cell<u32>,
}

impl PanelSource for Rc<Given> {
    fn read(&self, _ask: &PanelAsk) -> Option<PanelAnswer> {
        self.reads.set(self.reads.get() + 1);
        self.answer.borrow().clone()
    }

    fn press(&self, _action: u32) {}
}

const KEY: PanelKey = PanelKey { kind: 1, nth: 0 };

fn answer(blocks: Vec<PanelBlock>) -> PanelAnswer {
    let entry = PanelEntry {
        what: "Received".into(),
        with: None,
        about: None,
        at: Duration::ZERO,
        course: PanelCourse::Moment,
    };
    PanelAnswer {
        panels: vec![PanelInfo {
            key: KEY,
            title: "Sync".into(),
        }],
        shown: Some(PanelReport {
            key: KEY,
            blocks,
            detail: None,
            history: PanelHistory {
                entries: vec![entry],
                dropped: 0,
            },
        }),
        elapsed: Duration::ZERO,
    }
}

#[test]
fn nothing_is_read_while_no_panel_shows_it() {
    let source = Rc::new(Given::default());
    let panels = Panels::new();
    panels.refresh(&source);
    assert_eq!(source.reads.get(), 0);
}

#[test]
fn a_source_followed_is_read_ten_times_a_second_while_a_panel_shows_it() {
    let source = Rc::new(Given::default());
    source.answer.replace(Some(answer(Vec::new())));
    let panels = Panels::new();
    let _following = panels.follow(Rc::clone(&source));
    assert_eq!(panels.count(), 1, "its panels are listed all the same");
    let listed = source.reads.get();
    telar::testing::advance_time(Duration::from_secs(1));
    assert_eq!(source.reads.get(), listed, "and none is read again");

    panels.mounted.set(1);
    let opened = source.reads.get();
    assert!(opened > listed, "it is read as it is shown");
    for _ in 0..10 {
        telar::testing::advance_time(READ_EVERY);
    }
    assert_eq!(source.reads.get(), opened + 10);

    panels.mounted.set(0);
    telar::testing::advance_time(READ_EVERY);
    let closed = source.reads.get();
    telar::testing::advance_time(Duration::from_secs(1));
    assert_eq!(source.reads.get(), closed);
}

#[test]
fn panels_that_cannot_be_read_are_told_from_there_being_none() {
    let source = Rc::new(Given::default());
    let panels = mounted();
    panels.refresh(&source);
    assert_eq!(panels.shown(), Shown::Unreadable);
    source.answer.replace(Some(PanelAnswer::default()));
    panels.forget();
    panels.refresh(&source);
    assert_eq!(panels.shown(), Shown::NoPanels);
}

#[test]
fn only_the_part_that_changed_reaches_whoever_draws_it() {
    let source = Rc::new(Given::default());
    let panels = mounted();
    let told = |text: &str| {
        answer(vec![
            PanelBlock::Heading("Queue".into()),
            PanelBlock::Text(text.into()),
        ])
    };
    source.answer.replace(Some(told("empty")));
    panels.refresh(&source);
    let before = panels.blocks.get();
    let history = panels.history.get();

    source.answer.replace(Some(told("full")));
    read_later(panels, &source);
    let after = panels.blocks.get();
    assert!(before[0] == after[0], "the heading is the one there was");
    assert!(before[1] != after[1]);
    assert!(history == panels.history.get());
}

#[test]
fn a_control_let_go_of_with_its_build_is_not_pressed_until_it_is_read_again() {
    let source = Rc::new(Given::default());
    source.answer.replace(Some(answer(Vec::new())));
    let panels = mounted();
    panels.refresh(&source);
    panels.forget();
    panels.press(0);
    assert_eq!(panels.take_pressed(), None);
    assert_eq!(panels.shown(), Shown::Panel, "what was read is still shown");

    panels.refresh(&source);
    panels.press(0);
    assert_eq!(panels.take_pressed(), Some(0));
    assert_eq!(panels.take_pressed(), None, "once");
}

#[test]
fn another_source_shows_the_first_of_its_own_unless_it_has_the_one_chosen() {
    let first = canvas_of(&["Sync", "Cache"]);
    let second = canvas_of(&["Router", "Drafts", "Files"]);
    let panels = mounted();
    let following = panels.follow(CanvasPanels::of(&first));
    panels.choose(Some(key_of(panels, "Cache")));
    drop(following);

    let following = panels.follow(CanvasPanels::of(&second));
    assert_eq!(panels.title(), "Router");
    panels.choose(Some(key_of(panels, "Files")));
    drop(following);

    let _following = panels.follow(CanvasPanels::of(&second));
    assert_eq!(panels.title(), "Files");
}
