use std::time::Duration;

use crate::test_support::tick_at;
use layout_core::AvailableSpace;
use motion_core::{Easing, tween};
use ui_tree::ComponentList;
use web_time::Instant;

use super::*;
use crate::OwnedBuild;
use crate::accessibility::snapshot;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::focus;
use crate::layout_item::box_item;
use crate::presence::{Transition, exits_in_flight_signal};
use crate::scroll_area::LayoutScrollArea;

const ROW: f32 = 20.0;
const VIEW: f32 = 200.0;
const EXIT_MS: u64 = 200;

struct Mounted {
    tree: ComponentList,
    viewport: ScrollViewport,
    items: RwSignal<Vec<usize>>,
    clock: std::cell::Cell<Instant>,
    _built: OwnedBuild,
}

impl Mounted {
    /// Sixty rows that fade as they come and go, in a view ten rows tall, measured or of one fixed height.
    fn new(measured: bool) -> Self {
        reset_layout_runtime();
        focus::clear();
        set_surface_size(geometry_core::Size::new(VIEW, VIEW));
        let items = signal((0..60).collect::<Vec<usize>>());
        let ((tree, viewport), built) = OwnedBuild::run(|| {
            let mut handed = None;
            let scroll = LayoutScrollArea::new_with(
                LayoutStyle::new().width(VIEW).height(VIEW),
                |viewport| {
                    handed = Some(viewport.clone());
                    let source = move || items.get();
                    let row = |_, at: ReadSignal<usize>| {
                        let at = at.peek();
                        let row = StyledContainer::new(
                            LayoutStyle::new().height(ROW).shrink(0.0),
                            |_: Rect| RectStyle::default(),
                            Vec::new(),
                        )?
                        .presented(Role::Option, || {})
                        .a11y_label(move || format!("Row {at}"))
                        .presence(Transition::fade(tween(
                            Duration::from_millis(EXIT_MS),
                            Easing::Linear,
                        )));
                        Ok(box_item(row))
                    };
                    let list = match measured {
                        false => VirtualList::new(
                            LayoutStyle::column(),
                            viewport,
                            ROW,
                            0,
                            source,
                            |at: &usize| *at,
                            row,
                        )?,
                        true => VirtualList::measured(
                            LayoutStyle::column(),
                            VirtualRows::new(viewport, ROW),
                            0.0,
                            source,
                            |at: &usize| *at,
                            row,
                        )?,
                    };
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
            clock: std::cell::Cell::new(reactive_core::thread_clock_now()),
            _built: built,
        };
        mounted.settle();
        mounted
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

    /// How many boxes are drawn partly faded, as a row is while it enters or leaves.
    fn fading(&self) -> usize {
        self.tree
            .commands()
            .iter()
            .filter(|command| {
                matches!(command, renderer_core::DrawCommand::PushLayer { opacity, .. } if *opacity < 1.0)
            })
            .count()
    }

    /// The rows a reader hears, in reading order.
    fn heard(&self) -> Vec<String> {
        snapshot(&self.tree.commands())
            .into_iter()
            .filter(|node| node.role == Role::Option)
            .map(|node| node.name)
            .collect()
    }
}

/// Rows scrolled out of the window go at once and rows scrolled into it are drawn whole at once, with no exit holding the surface up, in a list of fixed rows and in a measured one alike.
#[test]
fn rows_scrolled_out_of_or_into_the_window_go_and_come_at_once() {
    for measured in [false, true] {
        let list = Mounted::new(measured);
        list.play(EXIT_MS + 50);
        assert!(list.heard().contains(&"Row 0".to_string()));

        list.viewport.scroll_to(0.0, 30.0 * ROW);
        list.settle();
        assert_eq!(exits_in_flight_signal().get(), 0, "nothing plays an exit");
        assert!(
            !list.heard().contains(&"Row 0".to_string()),
            "the row is gone from the window at once"
        );
        list.play(EXIT_MS / 2);
        assert!(list.heard().contains(&"Row 30".to_string()));
        assert_eq!(list.fading(), 0, "the rows scrolled in are drawn whole");
    }
}

/// A row whose item is taken out of the list plays its exit, unheard meanwhile, while the rows after it, which only moved up a place, neither leave nor enter.
#[test]
fn a_row_taken_out_of_the_list_plays_its_exit() {
    for measured in [false, true] {
        let list = Mounted::new(measured);
        list.play(EXIT_MS + 50);

        list.items.update(|items| items.retain(|&at| at != 3));
        list.settle();
        assert_eq!(
            exits_in_flight_signal().get(),
            1,
            "only the row taken out leaves"
        );
        assert!(
            !list.heard().contains(&"Row 3".to_string()),
            "a reader no longer hears it"
        );
        assert!(list.heard().contains(&"Row 4".to_string()));
        list.play(EXIT_MS / 2);
        assert_eq!(list.fading(), 1, "only the leaving row is drawn fading");

        list.play(EXIT_MS);
        assert_eq!(
            exits_in_flight_signal().get(),
            0,
            "once it has played, it is gone"
        );
        assert_eq!(list.fading(), 0);
    }
}

/// A row whose item comes into the list plays its entrance, while the rows after it, which only moved down a place, are drawn whole.
#[test]
fn a_row_put_into_the_list_plays_its_entrance() {
    for measured in [false, true] {
        let list = Mounted::new(measured);
        list.play(EXIT_MS + 50);

        list.items.update(|items| items.insert(2, 100));
        list.settle();
        assert!(list.heard().contains(&"Row 100".to_string()));
        list.play(EXIT_MS / 2);
        assert_eq!(list.fading(), 1, "only the new row is drawn fading in");

        list.play(EXIT_MS);
        assert_eq!(
            list.fading(),
            0,
            "and once it has entered it is drawn whole"
        );
    }
}
