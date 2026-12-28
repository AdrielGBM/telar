use std::cell::Cell;
use std::collections::HashMap;

use layout_core::{LayoutStyle, NodeId};
use reactive_core::{RwSignal, signal};
use test_generated::{Strategy, collection, law};

use super::*;
use crate::container::Container;
use crate::context::reset_layout_runtime;
use crate::disposal::OwnedBuild;
use crate::keyed_rows::{Built, Edit, Item, edits, items, told_apart};
use crate::layout_item::box_item;

const CASES: u32 = 2_000;
const MOST: usize = 12;

struct Listed {
    list: ReactiveList,
    items: RwSignal<Vec<Item>>,
    built: Built,
    nodes: Rc<RefCell<HashMap<NodeId, usize>>>,
    _owned: OwnedBuild,
}

impl Listed {
    fn new(first: Vec<Item>) -> Self {
        reset_layout_runtime();
        let (listed, owned) = OwnedBuild::run(|| Self::build(first));
        listed(owned)
    }

    fn build(first: Vec<Item>) -> impl FnOnce(OwnedBuild) -> Self {
        let (items, built) = (signal(first), Built::default());
        let nodes: Rc<RefCell<HashMap<NodeId, usize>>> = Rc::default();
        let (rows, named) = (built.clone(), Rc::clone(&nodes));
        let list = ReactiveList::new(
            LayoutStyle::column(),
            move || items.get(),
            |item: &Item| item.0,
            move |item| {
                let row = Container::new(LayoutStyle::new(), vec![])?;
                named
                    .borrow_mut()
                    .insert(row.layout_node(), rows.record(item));
                Ok(box_item(row))
            },
        )
        .expect("the list is built");
        move |owned| Self {
            list,
            items,
            built,
            nodes,
            _owned: owned,
        }
    }

    /// The rows shown, from the first to the last.
    fn standing(&self) -> Vec<usize> {
        let nodes = self.nodes.borrow();
        let state = self.list.state.borrow();
        state
            .children
            .iter()
            .map(|row| nodes[&row.node()])
            .collect()
    }
}

fn lists() -> impl Strategy<Value = (Vec<Item>, Vec<Edit>)> {
    (items(MOST), collection::vec(edits(MOST), 1..8))
}

#[test]
fn a_list_shows_its_items_and_keeps_the_row_of_every_one_that_stays() {
    law(CASES, lists(), |(first, edits)| {
        let mut model = first.clone();
        let listed = Listed::new(first);
        for edit in edits {
            let was: HashMap<_, _> = told_apart(&model)
                .into_iter()
                .zip(listed.standing())
                .map(|((name, item), row)| (name, (item, row, listed.built.woken(row))))
                .collect();
            edit.apply(&mut model);
            listed.items.set(model.clone());

            let standing = listed.standing();
            let shown = |&row: &usize| listed.built.with(row, |row| row.item.peek());
            let shown: Vec<Item> = standing.iter().map(shown).collect();
            assert_eq!(shown, model, "what it shows");
            listed.built.assert_only_alive(&standing);
            for ((name, item), &row) in told_apart(&model).iter().zip(&standing) {
                let Some(&(held, kept, woken)) = was.get(name) else {
                    continue;
                };
                assert_eq!(row, kept, "{name:?} keeps its row");
                let expected = woken + usize::from(held != *item);
                assert_eq!(listed.built.woken(row), expected, "{name:?} woken");
            }
        }
    });
}

#[test]
#[should_panic(expected = "does not hold for this input")]
fn a_model_that_shows_one_item_for_each_key_is_refuted() {
    law(CASES, items(MOST), |items| {
        let listed = Listed::new(items.clone());
        let keys: HashSet<u8> = items.iter().map(|item| item.0).collect();
        assert_eq!(listed.standing().len(), keys.len());
    });
}

#[test]
fn the_edits_generated_keep_rows_and_repeat_keys() {
    let (kept, repeated) = (Cell::new(0), Cell::new(0));
    law(CASES, lists(), |(mut items, edits)| {
        for edit in edits {
            let before = told_apart(&items);
            edit.apply(&mut items);
            let after = told_apart(&items);
            let stays = |(name, _): &(_, Item)| after.iter().any(|(now, _)| now == name);
            kept.set(kept.get() + u32::from(before.iter().any(stays)));
            repeated.set(repeated.get() + u32::from(after.iter().any(|((_, nth), _)| *nth > 1)));
        }
    });
    assert!(kept.get() > CASES, "{} kept a row", kept.get());
    assert!(repeated.get() > CASES / 4, "{} repeat", repeated.get());
}
