use std::time::Duration;

use crate::test_support::tick_at;
use geometry_core::{Color, Point, Rect, Transform};
use layout_core::AvailableSpace;
use motion_core::{Easing, tween};
use renderer_core::{DrawCommand, Paint, RectStyle, ShapeStyle};
use ui_tree::ComponentList;
use web_time::Instant;

use super::*;
use crate::OwnedBuild;
use crate::accessibility::snapshot;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::focus;
use crate::layout_item::box_item;
use crate::presence::exits_in_flight_signal;
use crate::scroll_area::LayoutScrollArea;
use crate::styled_container::StyledContainer;

const ROW: f32 = 20.0;
const VIEW: f32 = 200.0;
const PLAY_MS: u64 = 200;

/// The rows put in or taken out together: three of them.
const RUN: [usize; 3] = [100, 101, 102];

struct Mounted {
    tree: ComponentList,
    viewport: ScrollViewport,
    items: RwSignal<Vec<usize>>,
    clock: Cell<Instant>,
    _built: OwnedBuild,
}

impl Mounted {
    /// Rows of `items`, each painted a color of its own, in a view ten rows tall, whose runs open and shut evenly over [`PLAY_MS`]: measured, or of one fixed height.
    fn new(measured: bool, items: Vec<usize>) -> Self {
        reset_layout_runtime();
        focus::clear();
        set_surface_size(geometry_core::Size::new(VIEW, VIEW));
        let items = signal(items);
        let ((tree, viewport), built) = OwnedBuild::run(|| {
            let mut handed = None;
            let motion = RunMotion::Unfold(tween(Duration::from_millis(PLAY_MS), Easing::Linear));
            let scroll = LayoutScrollArea::new_with(
                LayoutStyle::new().width(VIEW).height(VIEW),
                |viewport| {
                    handed = Some(viewport.clone());
                    let source = move || items.get();
                    let row = |_, item: ReadSignal<usize>| {
                        let item = item.peek();
                        let row = StyledContainer::new(
                            LayoutStyle::new().height(ROW).shrink(0.0),
                            move |_: Rect| RectStyle::default().with_fill(painted(item)),
                            Vec::new(),
                        )?
                        .presented(Role::Option, || {})
                        .a11y_label(move || format!("Row {item}"));
                        Ok(box_item(row))
                    };
                    let rows = match measured {
                        false => VirtualRows::fixed(viewport, ROW),
                        true => VirtualRows::measured(viewport, ROW),
                    };
                    let list = VirtualList::grouped(
                        LayoutStyle::column(),
                        rows,
                        0.0,
                        source,
                        |item: &usize| *item,
                        |_| None,
                        motion,
                        row,
                    )?;
                    Ok(box_item(list))
                },
            )
            .unwrap()
            .stop(Role::ListBox)
            .a11y_label(|| "Things");
            compute_layout(
                scroll.layout_node(),
                AvailableSpace::Definite(VIEW),
                AvailableSpace::Definite(VIEW),
            )
            .unwrap();
            (
                ComponentList::new(scroll),
                handed.expect("the scroll built its content"),
            )
        });
        let mounted = Self {
            tree,
            viewport,
            items,
            clock: Cell::new(reactive_core::thread_clock_now()),
            _built: built,
        };
        mounted.play(PLAY_MS + 50);
        mounted
    }

    /// Sixty rows numbered 0 to 59.
    fn sixty(measured: bool) -> Self {
        Self::new(measured, (0..60).collect())
    }

    fn settle(&self) {
        for _ in 0..16 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    /// Plays whatever is animating for `ms`, as the runner's frames would.
    fn play(&self, ms: u64) {
        let start = self.clock.get();
        tick_at(start);
        let end = start + Duration::from_millis(ms);
        tick_at(end);
        self.clock.set(end);
        self.settle();
    }

    /// Puts the run in after the row `after`.
    fn open_after(&self, after: usize) {
        self.items.update(|items| {
            let at = items.iter().position(|&item| item == after).unwrap() + 1;
            items.splice(at..at, RUN);
        });
        self.settle();
    }

    fn shut(&self) {
        self.items
            .update(|items| items.retain(|item| !RUN.contains(item)));
        self.settle();
    }

    /// Where the row `item` stands, as a reader is pointed at it.
    fn top(&self, item: usize) -> f32 {
        let name = format!("Row {item}");
        snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.name == name)
            .unwrap_or_else(|| panic!("{name} is not heard"))
            .rect
            .y
    }

    /// The rows a reader hears.
    fn heard(&self) -> Vec<String> {
        snapshot(&self.tree.commands())
            .into_iter()
            .filter(|node| node.role == Role::Option)
            .map(|node| node.name)
            .collect()
    }

    /// How much of the row `item`'s paint shows: what of it is left uncut by every clip around it.
    fn shown(&self, item: usize) -> f32 {
        let fill = Some(Paint::from(painted(item)));
        let mut matrices = vec![Transform::IDENTITY];
        let mut clips: Vec<Rect> = Vec::new();
        let place = |matrix: &Transform, rect: Rect| {
            let from = matrix.apply(Point::new(rect.x, rect.y));
            let to = matrix.apply(Point::new(rect.x + rect.width, rect.y + rect.height));
            Rect::new(from.x, from.y, to.x - from.x, to.y - from.y)
        };
        for command in self.tree.commands().iter() {
            let matrix = *matrices.last().unwrap();
            match command {
                DrawCommand::PushMatrix { transform } => matrices.push(transform.then(matrix)),
                DrawCommand::PopMatrix => {
                    matrices.pop();
                }
                DrawCommand::PushClip { rect, .. } => clips.push(place(&matrix, *rect)),
                DrawCommand::PopClip => {
                    clips.pop();
                }
                DrawCommand::Rect { rect, style } if style.fill == fill => {
                    let seen = clips
                        .iter()
                        .try_fold(place(&matrix, *rect), |seen, clip| seen.intersect(*clip));
                    return seen.map_or(0.0, |seen| seen.height);
                }
                _ => {}
            }
        }
        0.0
    }
}

fn painted(item: usize) -> Color {
    Color::rgb(item as f32 / 1000.0, 0.5, 0.5)
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

/// A run put in takes no room at first and opens over the motion, the rows after it moving down along with it, in a list of fixed rows and in a measured one alike.
#[test]
fn a_run_put_in_opens_from_nothing_moving_the_rows_after_it_along() {
    for measured in [false, true] {
        let list = Mounted::sixty(measured);
        let before = list.top(3);

        list.open_after(2);
        assert!(close(list.top(3), before), "nothing moves at once");
        assert_eq!(list.shown(100), 0.0, "the run takes no room yet");
        assert!(
            list.heard().contains(&"Row 100".to_string()),
            "a reader hears its rows at once"
        );

        list.play(PLAY_MS / 2);
        let halfway = list.top(3);
        assert!(
            close(halfway, before + 1.5 * ROW),
            "the row after moves halfway along: {halfway} from {before}"
        );
        assert_eq!(list.shown(100), ROW, "the run's top row is whole");
        assert!(close(list.shown(101), ROW / 2.0), "the next is cut halfway");
        assert_eq!(list.shown(102), 0.0, "and the last is not open yet");

        list.play(PLAY_MS);
        assert!(close(list.top(3), before + 3.0 * ROW));
        assert_eq!(list.shown(102), ROW, "once played every row is whole");
    }
}

/// A run taken out stays drawn, unheard, while it shuts, the rows after it moving up over it, and is gone once it has shut.
#[test]
fn a_run_taken_out_shuts_unheard_while_the_rows_after_it_close_over_it() {
    for measured in [false, true] {
        let list = Mounted::new(measured, [0, 1, 2, 100, 101, 102, 3, 4, 5, 6].into());
        let before = list.top(3);

        list.shut();
        assert!(close(list.top(3), before), "nothing moves at once");
        assert!(
            !list.heard().contains(&"Row 100".to_string()),
            "a reader no longer hears it"
        );
        assert_eq!(list.shown(100), ROW, "but it is still drawn");
        assert_eq!(exits_in_flight_signal().get(), 3, "each of its rows plays");

        list.play(PLAY_MS / 2);
        assert!(close(list.top(3), before - 1.5 * ROW));

        list.play(PLAY_MS);
        assert!(close(list.top(3), before - 3.0 * ROW));
        assert_eq!(list.shown(100), 0.0, "gone once it has shut");
        assert_eq!(exits_in_flight_signal().get(), 0);
    }
}

/// A run shut while it is still opening turns back from where it got to, and opened again while it shuts turns back once more, with no jump either way.
#[test]
fn a_run_turned_back_partway_plays_back_from_where_it_got_to() {
    for measured in [false, true] {
        let list = Mounted::sixty(measured);
        let before = list.top(3);

        list.open_after(2);
        list.play(PLAY_MS / 4);
        let opened = list.top(3);
        list.shut();
        assert!(
            close(list.top(3), opened),
            "it turns back from where it got to: {} from {opened}",
            list.top(3)
        );
        assert!(!list.heard().contains(&"Row 100".to_string()));
        list.play(PLAY_MS / 8);
        let shutting = list.top(3);
        assert!(shutting < opened && shutting > before);

        list.open_after(2);
        assert!(close(list.top(3), shutting), "and back again, as it stood");
        assert!(list.heard().contains(&"Row 100".to_string()));
        list.play(PLAY_MS);
        assert!(close(list.top(3), before + 3.0 * ROW));
        assert_eq!(exits_in_flight_signal().get(), 0);
    }
}

/// Opening and shutting a run on screen leaves the scroll where it was.
#[test]
fn the_scroll_holds_while_a_run_opens_and_shuts() {
    for measured in [false, true] {
        let list = Mounted::sixty(measured);
        list.viewport.scroll_to(0.0, 10.0 * ROW);
        list.settle();
        let before = list.top(13);

        list.open_after(12);
        list.play(PLAY_MS / 2);
        assert_eq!(list.viewport.peek_offset().1, 10.0 * ROW);
        list.play(PLAY_MS);
        list.shut();
        list.play(PLAY_MS / 2);
        assert_eq!(list.viewport.peek_offset().1, 10.0 * ROW);
        list.play(PLAY_MS);
        assert!(close(list.top(13), before));
    }
}

/// A run opening under a row the top edge of the view cuts pushes the rows after it down, that row staying where it is.
#[test]
fn a_run_opening_under_the_row_across_the_top_edge_is_seen() {
    for measured in [false, true] {
        let list = Mounted::sixty(measured);
        list.viewport.scroll_to(0.0, 10.5 * ROW);
        list.settle();
        let (cut, after) = (list.top(10), list.top(11));

        list.open_after(10);
        list.play(PLAY_MS + 50);
        assert!(close(list.top(10), cut));
        assert!(close(list.top(100), after), "the run is on screen");
        assert!(close(list.top(11), after + 3.0 * ROW));

        list.shut();
        list.play(PLAY_MS + 50);
        assert!(close(list.top(10), cut));
        assert!(close(list.top(11), after));
    }
}

/// A run opening near the bottom of the view opens as far as the bottom edge over the whole motion, the rest of it coming at once below the view.
#[test]
fn a_run_running_past_the_view_plays_only_as_far_as_its_bottom_edge() {
    for measured in [false, true] {
        let list = Mounted::sixty(measured);
        list.items.update(|items| {
            items.splice(8..8, [100, 101, 102, 103, 104, 105]);
        });
        list.settle();

        list.play(PLAY_MS / 2);
        assert_eq!(
            list.shown(100),
            ROW,
            "half of the two rows' room left on screen"
        );
        assert_eq!(list.shown(101), 0.0);

        list.play(PLAY_MS);
        assert_eq!(list.shown(101), ROW);
    }
}

/// A change taller than the view, a run of more rows than it shows, comes at once.
#[test]
fn a_run_taller_than_the_view_comes_at_once() {
    for measured in [false, true] {
        let list = Mounted::sixty(measured);
        list.items.update(|items| {
            items.splice(1..1, 100..112);
        });
        list.settle();
        assert_eq!(list.shown(100), ROW);
        assert_eq!(list.shown(108), ROW);

        list.items.update(|items| items.retain(|item| *item < 100));
        list.settle();
        assert_eq!(list.shown(100), 0.0);
        assert_eq!(exits_in_flight_signal().get(), 0, "nothing plays its exit");
    }
}

/// Under reduced motion a run opens and shuts at once.
#[test]
fn with_reduced_motion_a_run_comes_and_goes_at_once() {
    let list = Mounted::sixty(false);
    let before = list.top(3);
    preferences_core::set_system_preferences(preferences_core::SystemPreferences {
        reduced_motion: Some(true),
        ..preferences_core::SystemPreferences::default()
    });
    list.open_after(2);
    let opened = (list.top(3), list.shown(102));
    list.shut();
    let shut = (list.top(3), list.shown(100), exits_in_flight_signal().get());
    preferences_core::set_system_preferences(preferences_core::SystemPreferences::default());
    assert!(close(opened.0, before + 3.0 * ROW));
    assert_eq!(opened.1, ROW);
    assert!(close(shut.0, before));
    assert_eq!((shut.1, shut.2), (0.0, 0));
}

/// A row that keeps its key follows what its item now says, while the rows around it neither open nor shut.
#[test]
fn a_row_that_keeps_its_key_shows_its_new_words_and_opens_nothing() {
    reset_layout_runtime();
    focus::clear();
    set_surface_size(geometry_core::Size::new(VIEW, VIEW));
    let labels = signal(vec![(0usize, "a"), (1, "b"), (2, "c")]);
    let scroll =
        LayoutScrollArea::new_with(LayoutStyle::new().width(VIEW).height(VIEW), |viewport| {
            let list = VirtualList::grouped(
                LayoutStyle::column(),
                VirtualRows::fixed(viewport, ROW),
                0.0,
                move || labels.get(),
                |(id, _): &(usize, &str)| *id,
                |_| None,
                RunMotion::Unfold(tween(Duration::from_millis(PLAY_MS), Easing::Linear)),
                |_, row: ReadSignal<(usize, &'static str)>| {
                    let (id, _) = row.peek();
                    let row = StyledContainer::new(
                        LayoutStyle::new().height(ROW).shrink(0.0),
                        move |_: Rect| RectStyle::default().with_fill(painted(id)),
                        Vec::new(),
                    )?
                    .presented(Role::Option, || {})
                    .a11y_label(move || row.with(|(_, label)| label.to_string()));
                    Ok(box_item(row))
                },
            )?;
            Ok(box_item(list))
        })
        .unwrap();
    compute_layout(
        scroll.layout_node(),
        AvailableSpace::Definite(VIEW),
        AvailableSpace::Definite(VIEW),
    )
    .unwrap();
    let tree = ComponentList::new(scroll);
    let heard = || {
        relayout_if_dirty();
        snapshot(&tree.commands())
            .into_iter()
            .filter(|node| node.role == Role::Option)
            .map(|node| node.name)
            .collect::<Vec<_>>()
    };
    let _ = heard();

    labels.update(|labels| labels[1].1 = "renamed");
    assert_eq!(heard(), ["a", "renamed", "c"]);
    assert_eq!(
        exits_in_flight_signal().get(),
        0,
        "the row it was does not shut"
    );
}
