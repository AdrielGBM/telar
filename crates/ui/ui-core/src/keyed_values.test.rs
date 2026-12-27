use std::time::Duration;

use layout_core::{AvailableSpace, LayoutError, LayoutStyle};
use motion_core::{Easing, tween};
use reactive_core::{clock_now, live_signal_count, reset_runtime};
use renderer_core::{Color, DrawCommand, RectStyle, TextStyle};
use ui_tree::ComponentList;

use super::*;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::layout_item::{LayoutItem, box_item};
use crate::scroll_area::LayoutScrollArea;
use crate::test_support::tick_at;
use crate::{
    Container, OwnedBuild, ReactiveList, RunMotion, StyledContainer, Text, Transition, VirtualList,
    VirtualRows, fragment, fragment_positional,
};

type Note = (u32, &'static str);

const ROW: f32 = 20.0;
const VIEW: f32 = 200.0;
const EXIT: Duration = Duration::from_millis(200);

/// Every way a list holds its rows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    List,
    ListByPlace,
    Fragment,
    FragmentByPlace,
    Fixed,
    FixedByPlace,
    Measured,
    MeasuredByPlace,
    Unfolding,
}

const EVERY_WAY: [Held; 9] = [
    Held::List,
    Held::ListByPlace,
    Held::Fragment,
    Held::FragmentByPlace,
    Held::Fixed,
    Held::FixedByPlace,
    Held::Measured,
    Held::MeasuredByPlace,
    Held::Unfolding,
];

/// Notes held one of the ways, each drawn as its text and a tail every row reads, and fading as it goes.
struct Notes {
    tree: ComponentList,
    notes: RwSignal<Vec<Note>>,
    tail: RwSignal<&'static str>,
    builds: Rc<Cell<usize>>,
    _built: OwnedBuild,
}

impl Notes {
    fn new(held: Held, first: &[Note]) -> Self {
        reset_layout_runtime();
        motion_core::reset();
        set_surface_size(geometry_core::Size::new(VIEW, VIEW));
        let notes = signal(first.to_vec());
        let tail = signal("");
        let builds: Rc<Cell<usize>> = Rc::default();
        let counted = Rc::clone(&builds);
        let (tree, built) = OwnedBuild::run(|| {
            let scroll = LayoutScrollArea::new_with(
                LayoutStyle::new().width(VIEW).height(VIEW),
                |viewport| list(held, viewport, notes, tail, counted),
            )
            .unwrap();
            compute_layout(
                scroll.layout_node(),
                AvailableSpace::Definite(VIEW),
                AvailableSpace::Definite(VIEW),
            )
            .unwrap();
            ComponentList::new(scroll)
        });
        let notes = Self {
            tree,
            notes,
            tail,
            builds,
            _built: built,
        };
        notes.play(2 * EXIT);
        notes
    }

    fn settle(&self) {
        for _ in 0..8 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    /// Lets whatever plays run for `time`, as the runner's frames would.
    fn play(&self, time: Duration) {
        let start = clock_now();
        tick_at(start);
        tick_at(start + time);
        self.settle();
    }

    fn drawn(&self) -> Vec<String> {
        self.settle();
        let commands = self.tree.commands();
        let texts = commands.iter().filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        });
        texts.collect()
    }
}

fn list(
    held: Held,
    viewport: crate::ScrollViewport,
    notes: RwSignal<Vec<Note>>,
    tail: RwSignal<&'static str>,
    builds: Rc<Cell<usize>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let source = move || notes.get();
    let key = |note: &Note| note.0;
    let row = move |note: ReadSignal<Note>| {
        builds.set(builds.get() + 1);
        let text = Text::new(
            move || format!("{}{}", note.get().1, tail.get()),
            LayoutStyle::new().height(ROW),
            || TextStyle::new(12.0, Color::BLACK),
        )?;
        let row = StyledContainer::new(
            LayoutStyle::new().height(ROW).shrink(0.0),
            |_| RectStyle::default(),
            vec![box_item(text)],
        )?;
        Ok(box_item(
            row.presence(Transition::fade(tween(EXIT, Easing::Linear))),
        ))
    };
    let column = LayoutStyle::column;
    let place = {
        let row = row.clone();
        move |_, note| row(note)
    };
    Ok(match held {
        Held::List => box_item(ReactiveList::new(column(), source, key, row)?),
        Held::ListByPlace => box_item(ReactiveList::positional(column(), source, row)?),
        Held::Fragment => {
            let region = fragment(source, key, move |note| Ok(vec![row(note)?]), 0.0);
            box_item(Container::from_slots(column(), vec![region])?)
        }
        Held::FragmentByPlace => {
            let region = fragment_positional(source, move |note| Ok(vec![row(note)?]), 0.0);
            box_item(Container::from_slots(column(), vec![region])?)
        }
        Held::Fixed => box_item(VirtualList::new(
            column(),
            VirtualRows::fixed(viewport, ROW),
            0.0,
            source,
            key,
            place,
        )?),
        Held::FixedByPlace => box_item(VirtualList::positional(
            column(),
            VirtualRows::fixed(viewport, ROW),
            0.0,
            source,
            place,
        )?),
        Held::Measured => box_item(VirtualList::new(
            column(),
            VirtualRows::measured(viewport, ROW),
            0.0,
            source,
            key,
            place,
        )?),
        Held::MeasuredByPlace => box_item(VirtualList::positional(
            column(),
            VirtualRows::measured(viewport, ROW),
            0.0,
            source,
            place,
        )?),
        Held::Unfolding => box_item(VirtualList::grouped(
            column(),
            VirtualRows::measured(viewport, ROW),
            0.0,
            source,
            key,
            |_| None,
            RunMotion::Unfold(tween(EXIT, Easing::Linear)),
            place,
        )?),
    })
}

#[test]
fn a_row_shows_the_new_text_of_its_item_without_being_built_again() {
    for held in EVERY_WAY {
        let list = Notes::new(held, &[(1, "before"), (2, "other")]);
        assert_eq!(list.drawn(), ["before", "other"], "{held:?}");
        list.builds.set(0);

        list.notes.set(vec![(1, "after"), (2, "other")]);

        assert_eq!(list.drawn(), ["after", "other"], "{held:?}");
        assert_eq!(list.builds.get(), 0, "{held:?}");
    }
}

#[test]
fn a_row_on_its_way_out_draws_the_last_text_its_item_had() {
    for held in EVERY_WAY {
        let list = Notes::new(held, &[(1, "first"), (2, "last")]);

        list.notes.set(vec![(1, "first")]);
        list.play(EXIT / 4);
        list.tail.set("!");

        assert_eq!(list.drawn(), ["first!", "last!"], "{held:?}");
        list.play(2 * EXIT);
        assert_eq!(list.drawn(), ["first!"], "{held:?}");
    }
}

#[test]
fn a_row_whose_item_is_back_before_it_has_gone_is_the_same_one_showing_the_new_text() {
    for held in EVERY_WAY {
        let list = Notes::new(held, &[(1, "first"), (2, "last")]);
        list.builds.set(0);

        list.notes.set(vec![(1, "first")]);
        list.play(EXIT / 4);
        list.notes.set(vec![(1, "first"), (2, "back")]);
        list.play(2 * EXIT);

        assert_eq!(list.drawn(), ["first", "back"], "{held:?}");
        assert_eq!(list.builds.get(), 0, "{held:?}");
    }
}

#[test]
fn a_row_that_has_gone_leaves_no_signal_behind() {
    for held in EVERY_WAY {
        let list = Notes::new(held, &[(1, "first")]);
        let mut after = Vec::new();
        for _ in 0..3 {
            list.notes.set(vec![(1, "first"), (2, "a"), (3, "b")]);
            list.play(2 * EXIT);
            list.notes.set(vec![(1, "first")]);
            list.play(2 * EXIT);
            after.push(live_signal_count());
        }
        assert_eq!(after[1], after[0], "{held:?}");
        assert_eq!(after[2], after[0], "{held:?}");
    }
    reset_runtime();
}
