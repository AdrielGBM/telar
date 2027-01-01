use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::{
    Adoption, Destination, Event, HistoryFollower, HistoryFollowerId, Key, KeyPress, Location,
    LocationFormat, NamedKey, PointerButton, PointerSource, external, follow_location_history,
    page_anchor, receive_location_history, unfollow_location_history,
};
use reactive_core::{advance_clock, fire_timers, signal};
use renderer_core::{Color, RectStyle, TextStyle};
use ui_tree::ComponentList;

use crate::context::reset_layout_runtime;
use crate::focus_mode::FocusMode;
use crate::layout_item::{LayoutItem, box_item};
use crate::window_root::WindowRoot;
use crate::{
    Container, LinkCatcher, LinkFollowing, LinkTarget, OwnedBuild, StyledContainer, SurfaceCanvas,
    SurfaceEnv, Text, TextRun, focus,
};

/// Goes wherever it is sent, and writes down each page it is asked to prepare.
#[derive(Default)]
struct Pages {
    prepared: RefCell<Vec<Location>>,
}

impl HistoryFollower for Pages {
    fn adopt(&self, _: &[Location]) -> Adoption {
        Adoption::Shown
    }

    fn push(&self, _: &Location) -> bool {
        true
    }

    fn replace(&self, _: &Location) -> bool {
        true
    }

    fn back(&self) -> bool {
        false
    }

    fn can_back(&self) -> bool {
        false
    }

    fn prepare(&self, location: &Location) {
        self.prepared.borrow_mut().push(location.clone());
    }
}

/// A page of links, 40 tall each, in an app at its root.
struct Shown {
    tree: ComponentList,
    _built: OwnedBuild,
    pages: Rc<Pages>,
    follower: HistoryFollowerId,
}

impl Drop for Shown {
    fn drop(&mut self) {
        unfollow_location_history(self.follower);
    }
}

fn shown(links: impl FnOnce() -> Vec<Box<dyn LayoutItem>>) -> Shown {
    reset_layout_runtime();
    focus::clear();
    receive_location_history(vec![Location::root()]);
    let pages = Rc::new(Pages::default());
    let follower = follow_location_history(pages.clone());
    let (column, built) =
        OwnedBuild::run(|| Container::new(LayoutStyle::new().flex_column(), links()).unwrap());
    let tree = ComponentList::new(WindowRoot::new(box_item(column)));
    let mut shown = Shown {
        tree,
        _built: built,
        pages,
        follower,
    };
    shown.send(Event::WindowResized {
        width: 320,
        height: 240,
    });
    for _ in 0..4 {
        crate::relayout_if_dirty();
    }
    shown
}

impl Shown {
    fn send(&mut self, event: Event) {
        crate::observe_keyboard(&event);
        crate::pointer::observe_pointer(&event);
        let tree = &mut self.tree;
        reactive_core::batch(|| {
            FocusMode::Standalone.dispatch(&event, |event| tree.on_event(event))
        });
    }

    fn move_to(&mut self, y: f64) {
        self.send(Event::PointerMoved {
            x: 10.0,
            y,
            source: PointerSource::Mouse,
        });
    }

    fn press(&mut self, y: f64, source: PointerSource) {
        self.send(Event::PointerPressed {
            x: 10.0,
            y,
            button: PointerButton::Primary,
            source,
            count: None,
        });
    }

    fn tab(&mut self) {
        self.send(Event::KeyPressed(KeyPress::typed(Key::Named(
            NamedKey::Tab,
        ))));
    }

    /// The pages prepared since this was asked last.
    fn prepared(&self) -> Vec<String> {
        let prepared = self.pages.prepared.take();
        let format = LocationFormat::root();
        let named = |page: &Location| format.format(page).trim_start_matches('/').to_owned();
        prepared.iter().map(named).collect()
    }
}

const ROWS: [f64; 2] = [20.0, 60.0];
const NOWHERE: f64 = 200.0;
const FINGER: PointerSource = PointerSource::Touch { id: 0 };

fn page(name: &str) -> Destination {
    Destination::Route(Location::root().segment(name))
}

fn row() -> StyledContainer {
    let style = LayoutStyle::new().width(100.0).height(40.0);
    StyledContainer::new(style, |_| RectStyle::default(), vec![]).unwrap()
}

fn link(name: &'static str) -> StyledContainer {
    row().to(move || page(name))
}

fn two_links() -> Shown {
    shown(|| vec![box_item(link("first")), box_item(link("second"))])
}

fn wait(milliseconds: u64) {
    advance_clock(Duration::from_millis(milliseconds));
    fire_timers();
}

#[test]
fn a_link_the_mouse_rests_on_has_its_page_prepared_once() {
    let mut shown = two_links();
    shown.move_to(ROWS[0]);
    wait(20);
    shown.move_to(ROWS[0] + 1.0);
    assert!(shown.prepared().is_empty());
    wait(40);
    assert_eq!(shown.prepared(), ["first"]);
    shown.move_to(ROWS[0]);
    wait(500);
    assert!(shown.prepared().is_empty());
}

#[test]
fn a_mouse_that_crosses_links_prepares_none() {
    let mut shown = two_links();
    for y in [ROWS[0], ROWS[1], NOWHERE] {
        shown.move_to(y);
        wait(30);
    }
    wait(500);
    assert!(shown.prepared().is_empty());
}

#[test]
fn a_press_after_a_rest_prepares_nothing_more() {
    let mut shown = two_links();
    shown.move_to(ROWS[1]);
    wait(60);
    assert_eq!(shown.prepared(), ["second"]);
    shown.press(ROWS[1], PointerSource::Mouse);
    wait(60);
    assert!(shown.prepared().is_empty());
}

#[test]
fn a_link_come_back_to_is_prepared_again() {
    let mut shown = two_links();
    for y in [ROWS[0], ROWS[1], ROWS[0]] {
        shown.move_to(y);
        wait(60);
    }
    assert_eq!(shown.prepared(), ["first", "second", "first"]);
}

#[test]
fn a_link_that_takes_the_keyboard_is_prepared_at_once() {
    let mut shown = two_links();
    shown.tab();
    assert_eq!(shown.prepared(), ["first"]);
    shown.tab();
    assert_eq!(shown.prepared(), ["second"]);
}

#[test]
fn a_finger_that_presses_a_link_prepares_it_once_at_once() {
    let mut shown = two_links();
    shown.press(ROWS[1], FINGER);
    assert_eq!(shown.prepared(), ["second"]);
}

#[test]
fn a_link_told_not_to_is_not_prepared_until_it_reads_otherwise() {
    let prefetches = signal(false);
    let mut shown = shown(|| {
        let target = LinkTarget::of(|| page("second")).prefetch(|| false);
        vec![
            box_item(link("first").prefetch(move || prefetches.get())),
            box_item(row().maybe_to(target)),
        ]
    });
    for y in ROWS {
        shown.move_to(y);
        wait(60);
        shown.press(y, FINGER);
    }
    assert!(shown.prepared().is_empty());
    shown.move_to(ROWS[0]);
    wait(60);
    prefetches.set(true);
    assert_eq!(shown.prepared(), ["first"]);
}

#[test]
fn only_a_link_to_another_page_of_the_app_is_prepared() {
    let mut shown = shown(|| {
        vec![
            box_item(row().to(|| external("https://telar.dev/").unwrap())),
            box_item(row().to(|| page_anchor("end"))),
            box_item(row().to(|| Destination::Route(Location::root()))),
            box_item(row().on_press(|_| ())),
        ]
    });
    for y in [20.0, 60.0, 100.0, 140.0] {
        shown.move_to(y);
        wait(60);
    }
    assert!(shown.prepared().is_empty());
}

#[test]
fn a_link_that_comes_to_lead_elsewhere_while_it_is_rested_on_is_prepared_again() {
    let leads = signal("first");
    let mut shown = shown(|| vec![box_item(row().to(move || page(leads.get())))]);
    shown.move_to(ROWS[0]);
    wait(60);
    leads.set("second");
    assert_eq!(shown.prepared(), ["first", "second"]);
}

#[test]
fn a_link_among_words_is_prepared_as_a_box_is() {
    let style = || TextStyle::new(16.0, Color::BLACK);
    let words = |words: &'static str| TextRun::new(move || words.to_string());
    let paragraphs = move || {
        let paragraphs = ["first", "second"].map(|name| {
            let run = words("a link of some length").to(move || page(name));
            let run = run.prefetch(move || name == "first");
            let text = Text::runs(
                vec![run, words(" and more")],
                LayoutStyle::new().height(40.0),
                move |_| style(),
            );
            box_item(text.unwrap())
        });
        paragraphs.into()
    };
    let mut pointed = shown(paragraphs);
    for y in ROWS {
        pointed.move_to(y);
        wait(60);
    }
    assert_eq!(pointed.prepared(), ["first"]);
    drop(pointed);

    let mut pressed = shown(paragraphs);
    for y in ROWS {
        pressed.press(y, FINGER);
    }
    assert_eq!(pressed.prepared(), ["first"]);
    drop(pressed);

    let mut walked = shown(paragraphs);
    for _ in ROWS {
        walked.tab();
    }
    assert_eq!(walked.prepared(), ["first"]);
}

#[test]
fn a_surface_that_keeps_its_links_prepares_none() {
    let env = SurfaceEnv {
        links: LinkFollowing::Caught(LinkCatcher::new(|_| ())),
        ..SurfaceEnv::default()
    };
    let shown = shown(Vec::new);
    let size = Size::new(100.0, 40.0);
    let canvas = SurfaceCanvas::new_in(size, &env, || Ok(box_item(link("first")))).unwrap();
    canvas.lay_out(size);
    let (x, y) = (10.0, 10.0);
    canvas.dispatch(&Event::PointerMoved {
        x,
        y,
        source: PointerSource::Mouse,
    });
    wait(60);
    canvas.dispatch(&Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: FINGER,
        count: None,
    });
    assert!(shown.prepared().is_empty());
}
