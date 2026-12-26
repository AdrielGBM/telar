use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use crate::test_support::tick_at;
use motion_core::{Easing, tween};
use platform_core::{AccessNode, PointerSource};
use reactive_core::{RwSignal, signal};
use renderer_core::{Color, DrawCommand, RectStyle, Role, ShapeStyle, TextStyle};
use web_time::Instant;

use super::*;
use crate::child_host::{ChildSlot, Outgoing, fragment_branches};
use crate::context::{relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::focus::{self, FocusId};
use crate::layout_item::box_item;
use crate::{ComponentList, Container, StyledContainer, Text, Transition, WindowRoot};

const MS: u64 = 200;
const SCRIM: Color = Color::BLACK;

fn fade() -> Transition {
    Transition::fade(tween(Duration::from_millis(MS), Easing::Linear))
}

fn words(caption: &'static str) -> Text {
    Text::new(
        move || caption.to_string(),
        LayoutStyle::new().width(80.0).height(20.0),
        || TextStyle::new(12.0, Color::WHITE),
    )
    .unwrap()
}

fn button(caption: &'static str) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().pad(5.0),
        |_| RectStyle::default(),
        vec![box_item(words(caption))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {})
}

/// A page holding a button that opens a dialog, which fades in and out over a black scrim filling the window.
struct Page {
    tree: ComponentList,
    open: RwSignal<bool>,
    opener: FocusId,
    inside: Rc<Cell<Option<FocusId>>>,
    clock: Instant,
}

impl Page {
    fn new() -> Self {
        reset_layout_runtime();
        focus::clear();
        motion_core::reset();
        let open = signal(false);
        let inside: Rc<Cell<Option<FocusId>>> = Rc::default();
        let opener = button("Open");
        let opener_id = opener.focus_id().expect("a button is a stop");
        let dialog = {
            let inside = Rc::clone(&inside);
            fragment_branches(
                Outgoing::PlayingTheirExits,
                move || (open.get(), open.get()),
                move |shown| {
                    let shown = shown.peek();
                    if !shown {
                        return Ok(Vec::new());
                    }
                    let inside = Rc::clone(&inside);
                    let overlay = Overlay::dismissable(
                        LayoutStyle::new(),
                        move |_: crate::CloseRequest| open.set(false),
                        Modality::Modal,
                        PressAway::DismissesOnRelease,
                        move || {
                            let answer = button("Inside");
                            inside.set(answer.focus_id());
                            let scrim = StyledContainer::new(
                                LayoutStyle::new().flex_column().grow(1.0),
                                |_| RectStyle::default().with_fill(SCRIM),
                                vec![box_item(words("Dialog body")), box_item(answer)],
                            )?
                            .presence(fade());
                            Ok(vec![box_item(scrim)])
                        },
                    )?;
                    Ok(vec![ChildSlot::stat(box_item(overlay))])
                },
            )
        };
        let root = Container::from_slots(
            LayoutStyle::new().flex_column().grow(1.0),
            vec![ChildSlot::stat(box_item(opener)), dialog],
        )
        .unwrap();
        set_surface_size(geometry_core::Size::new(400.0, 300.0));
        let mut tree = ComponentList::new(WindowRoot::new(Box::new(root)));
        tree.on_event(&Event::WindowResized {
            width: 400,
            height: 300,
        });
        relayout_if_dirty();
        focus::request(opener_id);
        let clock = reactive_core::thread_clock_now();
        tick_at(clock);
        Self {
            tree,
            open,
            opener: opener_id,
            inside,
            clock,
        }
    }

    /// Lets `ms` pass, as the runner's frames would.
    fn play(&mut self, ms: u64) {
        tick_at(self.clock);
        self.clock += Duration::from_millis(ms);
        tick_at(self.clock);
        relayout_if_dirty();
    }

    fn set_open(&mut self, open: bool) {
        self.open.set(open);
        relayout_if_dirty();
    }

    /// How many scrims the frame draws.
    fn scrims(&self) -> usize {
        self.tree
            .commands()
            .iter()
            .filter(|command| matches!(command, DrawCommand::Rect { style, .. } if style.fill == Some(SCRIM.into())))
            .count()
    }

    fn read(&self) -> Vec<AccessNode> {
        crate::accessibility::snapshot(&self.tree.commands())
    }

    fn heard(&self, name: &str) -> usize {
        self.read().iter().filter(|node| node.name == name).count()
    }

    fn inside(&self) -> Option<FocusId> {
        self.inside.get()
    }

    /// Whether the pointer moving over the middle of the window is taken by an overlay rather than reaching the page. A move rather than a press, which would dismiss the dialog.
    fn pointer_is_held(&self) -> bool {
        crate::dispatch_overlays(&Event::PointerMoved {
            x: 200.0,
            y: 250.0,
            source: PointerSource::Mouse,
        }) == EventResult::Handled
    }
}

#[test]
fn a_closed_overlay_is_drawn_until_its_exit_has_played_and_is_out_of_reach_meanwhile() {
    let mut page = Page::new();
    page.set_open(true);
    page.play(MS + 50);
    assert_eq!(page.scrims(), 1);
    assert_eq!(
        focus::current(),
        page.inside(),
        "the dialog takes the keyboard"
    );
    assert_eq!(page.heard("Inside"), 1);
    assert!(page.pointer_is_held(), "the open dialog holds the page");

    page.set_open(false);
    assert_eq!(page.scrims(), 1, "still drawn while it fades out");
    assert_eq!(
        focus::current(),
        Some(page.opener),
        "the keyboard is back on the opener at once"
    );
    assert_eq!(page.heard("Inside"), 0, "a reader no longer hears it");
    assert_eq!(page.heard("Dialog body"), 0);
    assert_eq!(page.heard("Open"), 1, "and hears the page again");
    focus::focus_next();
    assert_ne!(focus::current(), page.inside(), "Tab passes over it");
    assert!(!page.pointer_is_held(), "the pointer reaches the page");

    page.play(MS / 2);
    assert_eq!(page.scrims(), 1, "halfway through its exit");
    page.play(MS);
    assert_eq!(page.scrims(), 0, "gone once its exit has played");
}

#[test]
fn with_reduced_motion_a_closed_overlay_goes_at_once() {
    let mut page = Page::new();
    preferences_core::set_system_preferences(preferences_core::SystemPreferences {
        reduced_motion: Some(true),
        ..preferences_core::SystemPreferences::default()
    });
    page.set_open(true);
    assert_eq!(
        page.scrims(),
        1,
        "drawn as it opens, with no entrance to wait for"
    );

    page.set_open(false);
    let gone = page.scrims();
    preferences_core::set_system_preferences(preferences_core::SystemPreferences::default());
    assert_eq!(gone, 0, "taken out with no frame of exit");
    assert_eq!(focus::current(), Some(page.opener));
}

#[test]
fn reopened_mid_exit_it_turns_back_as_the_one_live_overlay() {
    let mut page = Page::new();
    page.set_open(true);
    page.play(MS + 50);
    let first = page.inside();

    page.set_open(false);
    page.play(MS / 2);
    page.set_open(true);
    assert_eq!(page.scrims(), 1, "one dialog, turning back");
    assert_eq!(page.inside(), first, "the same dialog, not a second one");
    assert_eq!(focus::current(), first, "which takes the keyboard again");
    assert_eq!(page.heard("Inside"), 1, "and is heard again");
    assert!(page.pointer_is_held(), "and holds the page again");

    page.play(MS * 2);
    assert_eq!(page.scrims(), 1, "it stays once settled");
    assert_eq!(page.heard("Inside"), 1);
}

/// A row of a page holding a hint drawn over it in an overlay, which fades in and out.
fn row_with_hint(row: RwSignal<bool>, hint: RwSignal<bool>) -> ChildSlot {
    fragment_branches(
        Outgoing::PlayingTheirExits,
        move || (row.get(), row.get()),
        move |shown| {
            let shown = shown.peek();
            if !shown {
                return Ok(Vec::new());
            }
            let bubble = fragment_branches(
                Outgoing::PlayingTheirExits,
                move || (hint.get(), hint.get()),
                move |shown| {
                    let shown = shown.peek();
                    if !shown {
                        return Ok(Vec::new());
                    }
                    let overlay = Overlay::click_through(LayoutStyle::new(), || {
                        let bubble = StyledContainer::new(
                            LayoutStyle::new(),
                            |_| RectStyle::default().with_fill(SCRIM),
                            vec![box_item(words("Hint"))],
                        )?
                        .presence(fade());
                        Ok(vec![box_item(bubble)])
                    })?;
                    Ok(vec![ChildSlot::stat(box_item(overlay))])
                },
            );
            Ok(vec![ChildSlot::stat(box_item(words("Row"))), bubble])
        },
    )
}

#[test]
fn a_row_taken_out_goes_at_once_rather_than_wait_on_the_hint_over_it() {
    reset_layout_runtime();
    motion_core::reset();
    let (row, hint) = (signal(true), signal(false));
    let root = Container::from_slots(
        LayoutStyle::new().flex_column().grow(1.0),
        vec![row_with_hint(row, hint)],
    )
    .unwrap();
    set_surface_size(geometry_core::Size::new(400.0, 300.0));
    let tree = ComponentList::new(WindowRoot::new(Box::new(root)));
    relayout_if_dirty();
    let mut clock = reactive_core::thread_clock_now();
    let mut play = |ms: u64| {
        tick_at(clock);
        clock += Duration::from_millis(ms);
        tick_at(clock);
        relayout_if_dirty();
    };
    let drawn = |caption: &str| {
        tree.commands()
            .iter()
            .any(|command| matches!(command, DrawCommand::Text { text, .. } if &**text == caption))
    };
    hint.set(true);
    play(MS + 50);
    assert!(drawn("Hint"));

    hint.set(false);
    play(MS / 2);
    assert!(drawn("Hint"), "a hint closed on its own fades out");
    hint.set(true);
    play(MS + 50);

    row.set(false);
    relayout_if_dirty();
    assert!(!drawn("Row"), "the row goes at once");
    assert!(!drawn("Hint"), "and the hint with it");
}
