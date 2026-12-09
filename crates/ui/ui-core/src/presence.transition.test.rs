use std::time::Duration;

use crate::test_support::tick_at;
use geometry_core::{Point, Transform};
use layout_core::AvailableSpace;
use reactive_core::{RwSignal, signal};
use renderer_core::{DrawCommand, RectStyle};
use ui_tree::ComponentList;
use web_time::Instant;

use super::*;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime};
use crate::layout_item::box_item;
use crate::styled_container::StyledContainer;

const MS: u64 = 200;
const WIDTH: f32 = 100.0;
const HEIGHT: f32 = 40.0;

/// A box `WIDTH` by `HEIGHT` at the top-left of the window, which `shown` brings in and takes out as `transition` says.
struct Shown {
    tree: ComponentList,
    shown: RwSignal<bool>,
    clock: Instant,
}

impl Shown {
    fn new(transition: Transition) -> Self {
        reset_layout_runtime();
        motion_core::reset();
        let shown = signal(false);
        let presence = Presence::new(
            move || shown.get(),
            move || {
                Ok(box_item(
                    StyledContainer::new(
                        LayoutStyle::new().width(WIDTH).height(HEIGHT),
                        |_| RectStyle::default(),
                        Vec::new(),
                    )?
                    .presence(transition),
                ))
            },
        )
        .unwrap();
        compute_layout(
            presence.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        Self {
            tree: ComponentList::new(presence),
            shown,
            clock: reactive_core::thread_clock_now(),
        }
    }

    fn set_shown(&mut self, shown: bool) {
        self.shown.set(shown);
        relayout_if_dirty();
    }

    fn play(&mut self, ms: u64) {
        tick_at(self.clock);
        self.clock += Duration::from_millis(ms);
        tick_at(self.clock);
        relayout_if_dirty();
    }

    /// Where the box's top-left and bottom-right corners are drawn, and how opaque it is.
    fn drawn(&self) -> (Point, Point, f32) {
        let commands = self.tree.commands();
        let matrix = commands
            .iter()
            .find_map(|command| match command {
                DrawCommand::PushMatrix { transform } => Some(*transform),
                _ => None,
            })
            .unwrap_or(Transform::IDENTITY);
        let opacity = commands
            .iter()
            .find_map(|command| match command {
                DrawCommand::PushLayer { opacity, .. } => Some(*opacity),
                _ => None,
            })
            .unwrap_or(1.0);
        (
            matrix.apply(Point::new(0.0, 0.0)),
            matrix.apply(Point::new(WIDTH, HEIGHT)),
            opacity,
        )
    }
}

fn linear() -> Tween {
    tween(Duration::from_millis(MS), Easing::Linear)
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

/// A zooming box is drawn smaller about its middle as it enters, fading in, and at its full size once in.
#[test]
fn a_zooming_box_grows_about_its_middle_as_it_enters() {
    let mut shown = Shown::new(Transition::zoom(0.9, linear()));
    shown.set_shown(true);
    shown.play(MS / 2);
    let (top_left, bottom_right, opacity) = shown.drawn();
    assert!(
        near(bottom_right.x - top_left.x, WIDTH * 0.95),
        "{top_left:?} {bottom_right:?}"
    );
    assert!(near(top_left.x + bottom_right.x, WIDTH), "centered across");
    assert!(near(top_left.y + bottom_right.y, HEIGHT), "and down");
    assert!(near(opacity, 0.5));

    shown.play(MS);
    assert_eq!(
        shown.drawn(),
        (Point::new(0.0, 0.0), Point::new(WIDTH, HEIGHT), 1.0)
    );
}

/// A box crossing in from an edge starts wholly past it and travels its own width in, and goes back out over it as it leaves.
#[test]
fn a_crossing_box_travels_its_own_width_in_and_out() {
    let mut shown = Shown::new(Transition::cross(Side::End, linear()));
    shown.set_shown(true);
    shown.play(MS / 2);
    let (top_left, _, _) = shown.drawn();
    assert!(near(top_left.x, WIDTH / 2.0), "halfway in: {top_left:?}");

    shown.play(MS);
    assert_eq!(shown.drawn().0, Point::new(0.0, 0.0));

    shown.set_shown(false);
    shown.play(MS / 4);
    assert!(near(shown.drawn().0.x, WIDTH / 4.0), "on its way back out");
}

/// A box that leaves fading arrives the way its transition says, and leaves where it stands, only fading.
#[test]
fn a_box_that_leaves_fading_fades_where_it_stands() {
    let mut shown = Shown::new(Transition::cross(Side::Below, linear()).leaves_fading());
    shown.set_shown(true);
    shown.play(MS / 2);
    assert!(near(shown.drawn().0.y, HEIGHT / 2.0), "it arrives crossing");
    shown.play(MS);

    shown.set_shown(false);
    shown.play(MS / 2);
    let (top_left, _, opacity) = shown.drawn();
    assert_eq!(top_left, Point::new(0.0, 0.0), "it leaves where it stands");
    assert!(near(opacity, 0.5), "fading");
}
