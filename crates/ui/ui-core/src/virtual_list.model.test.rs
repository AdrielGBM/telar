use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use geometry_core::{Rect, Size};
use layout_core::{AvailableSpace, LayoutStyle, NodeId};
use reactive_core::{RwSignal, on_cleanup, signal};
use test_generated::{Strategy, collection, law, prop_oneof};

use super::*;
use crate::container::Container;
use crate::context::{
    compute_layout, layout_signal, relayout_if_dirty, reset_layout_runtime, set_layout_style,
    set_surface_size,
};
use crate::disposal::OwnedBuild;
use crate::keyed_rows::{Built, Edit, Item, edits, items, told_apart};
use crate::layout_item::box_item;
use crate::scroll_area::LayoutScrollArea;

const CASES: u32 = 500;
const MOST: usize = 60;
const WIDTH: f32 = 100.0;

/// A row stands as tall as its value says, in whole pixels.
fn height(item: Item) -> f32 {
    f32::from(item.1 % 50) + 5.0
}

#[derive(Clone, Debug)]
enum Step {
    Edit(Edit),
    Scroll(u16),
    Resize(u8),
}

struct Shown {
    at: ReadSignal<usize>,
    node: NodeId,
    row: usize,
}

struct Listed {
    scroll: LayoutScrollArea,
    viewport: ScrollViewport,
    rows: VirtualRows<u8>,
    items: RwSignal<Vec<Item>>,
    built: Built,
    live: Rc<RefCell<Vec<Shown>>>,
    _owned: OwnedBuild,
}

impl Listed {
    fn new(first: Vec<Item>, view: f32) -> Self {
        reset_layout_runtime();
        set_surface_size(Size::new(WIDTH, view));
        let (listed, owned) = OwnedBuild::run(|| Self::build(first, view));
        let listed = listed(owned);
        listed.lay_out(view);
        listed
    }

    fn build(first: Vec<Item>, view: f32) -> impl FnOnce(OwnedBuild) -> Self {
        let (items, built) = (signal(first), Built::default());
        let live: Rc<RefCell<Vec<Shown>>> = Rc::default();
        let mut handed = None;
        let scroll = {
            let (built, live) = (built.clone(), Rc::clone(&live));
            LayoutScrollArea::new_with(sized(view), |viewport| {
                let rows = VirtualRows::measured(viewport.clone(), 20.0);
                handed = Some((viewport, rows.clone()));
                let list = VirtualList::new(
                    LayoutStyle::new().flex_column(),
                    rows,
                    0.0,
                    move || items.get(),
                    |item: &Item| item.0,
                    move |at, item: ReadSignal<Item>| {
                        let style = move || LayoutStyle::new().height(height(item.get()));
                        let boxed = Container::new(style(), vec![])?.styled_by(style);
                        let (node, row) = (boxed.layout_node(), built.record(item));
                        live.borrow_mut().push(Shown { at, node, row });
                        let live = Rc::clone(&live);
                        on_cleanup(move || live.borrow_mut().retain(|shown| shown.row != row));
                        Ok(box_item(boxed))
                    },
                )?;
                Ok(box_item(list))
            })
            .expect("the scroll is built")
        };
        let (viewport, rows) = handed.expect("the scroll built its content");
        move |owned| Self {
            scroll,
            viewport,
            rows,
            items,
            built,
            live,
            _owned: owned,
        }
    }

    fn lay_out(&self, view: f32) {
        compute_layout(
            self.scroll.layout_node(),
            AvailableSpace::Definite(WIDTH),
            AvailableSpace::Definite(view),
        )
        .expect("the scroll is laid out");
        self.settle();
    }

    fn settle(&self) {
        for _ in 0..24 {
            relayout_if_dirty();
        }
    }

    fn resize(&self, view: f32) {
        set_surface_size(Size::new(WIDTH, view));
        set_layout_style(self.scroll.layout_node(), sized(view));
        self.lay_out(view);
    }

    /// The rows built, by place: which one it is and where it is laid out.
    fn standing(&self) -> Vec<(usize, usize, Rect)> {
        let live = self.live.borrow();
        let mut standing: Vec<(usize, usize, Rect)> = live
            .iter()
            .map(|shown| {
                let rect = layout_signal(shown.node).expect("a built row is tracked");
                (shown.at.peek(), shown.row, rect.peek())
            })
            .collect();
        standing.sort_unstable_by_key(|&(at, row, _)| (at, row));
        standing
    }

    fn assert_shows(&self, items: &[Item], view: f32) {
        let standing = self.standing();
        let rows: Vec<usize> = standing.iter().map(|&(_, row, _)| row).collect();
        self.built.assert_only_alive(&rows);
        assert_eq!(self.rows.len(), items.len());
        for &(at, row, rect) in &standing {
            let shown = self.built.with(row, |row| row.item.peek());
            assert_eq!(shown, items[at], "row {at}");
            assert_eq!(rect.height, height(items[at]), "row {at} height");
            assert_eq!(rect.y, self.rows.offset_of(at), "row {at} stands");
        }

        let top = self.viewport.peek_offset().1;
        let end = (top + view).min(self.rows.total_height());
        let mut reached = top;
        for (_, _, rect) in standing {
            assert!(rect.y <= reached || rect.y >= end, "nothing at {reached}");
            reached = reached.max(rect.y + rect.height);
        }
        assert!(reached >= end, "nothing from {reached} to {end}");
    }
}

fn sized(view: f32) -> LayoutStyle {
    LayoutStyle::new().width(WIDTH).height(view)
}

fn lists() -> impl Strategy<Value = (Vec<Item>, Vec<Step>)> {
    let step = prop_oneof![
        3 => edits(MOST).prop_map(Step::Edit),
        3 => (0..2_000u16).prop_map(Step::Scroll),
        1 => (20..250u8).prop_map(Step::Resize),
    ];
    (items(MOST), collection::vec(step, 1..8))
}

#[test]
fn a_virtual_list_fills_its_view_with_the_items_that_stand_there() {
    law(CASES, lists(), |(mut model, steps)| {
        let mut view = 100.0;
        let listed = Listed::new(model.clone(), view);
        listed.assert_shows(&model, view);
        for step in steps {
            let was: HashMap<_, _> = {
                let named = told_apart(&model);
                let row = |&(at, row, _): &(usize, usize, Rect)| {
                    let (name, item) = named[at];
                    (name, (item, row, listed.built.woken(row)))
                };
                listed.standing().iter().map(row).collect()
            };
            match step {
                Step::Edit(edit) => {
                    edit.apply(&mut model);
                    listed.items.set(model.clone());
                    listed.settle();
                }
                Step::Scroll(to) => {
                    listed.viewport.scroll_to(0.0, f32::from(to));
                    listed.settle();
                }
                Step::Resize(to) => {
                    view = f32::from(to);
                    listed.resize(view);
                }
            }
            listed.assert_shows(&model, view);
            let named = told_apart(&model);
            for (at, row, _) in listed.standing() {
                let (name, item) = named[at];
                let Some(&(held, kept, woken)) = was.get(&name) else {
                    continue;
                };
                if row == kept {
                    let expected = woken + usize::from(held != item);
                    assert_eq!(listed.built.woken(row), expected, "{name:?} woken");
                }
            }
        }
    });
}

#[test]
#[should_panic(expected = "does not hold for this input")]
fn a_model_that_builds_every_item_is_refuted() {
    law(CASES, items(MOST), |items| {
        let listed = Listed::new(items.clone(), 100.0);
        assert_eq!(listed.standing().len(), items.len());
    });
}

#[test]
fn the_steps_generated_leave_rows_out_and_scroll_away_from_the_top() {
    let (short, away) = (Cell::new(0), Cell::new(0));
    law(CASES, lists(), |(items, steps)| {
        let listed = Listed::new(items.clone(), 100.0);
        short.set(short.get() + u32::from(listed.standing().len() < items.len()));
        for step in steps {
            if let Step::Scroll(to) = step {
                listed.viewport.scroll_to(0.0, f32::from(to));
            }
        }
        away.set(away.get() + u32::from(listed.viewport.peek_offset().1 > 0.0));
    });
    assert!(short.get() > CASES / 2, "{} left rows out", short.get());
    assert!(away.get() > CASES / 4, "{} scrolled", away.get());
}
