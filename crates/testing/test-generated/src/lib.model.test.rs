use std::cell::Cell;
use std::collections::VecDeque;

use super::*;

#[derive(Clone, Debug)]
enum Edit {
    Insert(usize, u8),
    Remove(usize),
    Reverse,
}

fn edits() -> impl Strategy<Value = Vec<Edit>> {
    collection::vec(
        prop_oneof![
            3 => (any::<usize>(), any::<u8>()).prop_map(|(at, value)| Edit::Insert(at, value)),
            2 => any::<usize>().prop_map(Edit::Remove),
            1 => Just(Edit::Reverse),
        ],
        0..40,
    )
}

fn agrees_with(edits: Vec<Edit>, remove_from_model: impl Fn(&mut Vec<u8>, usize)) {
    let mut queue = VecDeque::new();
    let mut model = Vec::new();
    for edit in edits {
        match edit {
            Edit::Insert(at, value) => {
                let at = at % (model.len() + 1);
                queue.insert(at, value);
                model.insert(at, value);
            }
            Edit::Remove(at) if !model.is_empty() => {
                let at = at % model.len();
                queue.remove(at);
                remove_from_model(&mut model, at);
            }
            Edit::Remove(_) => {}
            Edit::Reverse => {
                queue.make_contiguous().reverse();
                model.reverse();
            }
        }
        assert_eq!(queue, model);
    }
}

#[test]
fn a_queue_edited_anywhere_holds_what_a_plain_list_does() {
    let removed_from_the_middle = Cell::new(0);
    law(256, edits(), |edits| {
        agrees_with(edits, |model, at| {
            if at > 0 && at + 1 < model.len() {
                removed_from_the_middle.set(removed_from_the_middle.get() + 1);
            }
            model.remove(at);
        })
    });
    assert!(removed_from_the_middle.get() > 0);
}

#[test]
#[should_panic(expected = "does not hold for this input")]
fn a_model_that_fills_a_gap_with_its_last_value_is_refuted() {
    law(256, edits(), |edits| {
        agrees_with(edits, |model, at| {
            model.swap_remove(at);
        })
    });
}
