use std::cell::Cell;

use telar::testing::{drawn_where, lay_out, reset_runtime, scoped, texts};
use telar::{ComponentList, DrawCommand, Rect, reset_layout_runtime, signal};

use super::{NestingProps, nesting};

/// Where the tree draws the `nth` text that is `word`.
fn drawn(tree: &ComponentList, word: &str, nth: usize) -> Option<Rect> {
    let before = Cell::new(nth);
    let found = drawn_where(tree, |command| match command {
        DrawCommand::Text { rect, text, .. } if &**text == word => match before.get() {
            0 => Some(*rect),
            left => {
                before.set(left - 1);
                None
            }
        },
        _ => None,
    });
    found.map(|drawn| drawn.rect)
}

/// A box that fills what holds it fills it however many conditions it is written in, in a container and in a `lazy` alike, and what a loop in one of them holds stands where it is written.
#[test]
fn what_stands_in_conditions_of_conditions_is_laid_out_by_the_box_written_around_it() {
    reset_runtime();
    reset_layout_runtime();
    let (filled, said) = (signal(true), signal(Vec::new()));
    let tree = scoped(|| {
        let built = nesting(NestingProps::props().filled(filled).said(said).build())
            .expect("the component builds");
        lay_out(built.layout_node(), 200.0, 400.0);
        ComponentList::new(built)
    });
    let heights = || {
        telar::relayout_if_dirty();
        (0..2)
            .filter_map(|nth| Some((drawn(&tree, "Top", nth)?, drawn(&tree, "Bottom", nth)?)))
            .map(|(top, bottom)| (bottom.y + bottom.height - top.y).round())
            .collect::<Vec<_>>()
    };
    assert_eq!(heights(), [100.0, 100.0], "one box deep in each");

    said.set(vec!["One", "", "Two"]);
    assert_eq!(heights(), [100.0, 100.0], "after the rows of a loop");
    assert_eq!(
        texts(&tree),
        [
            "Top", "One", "Two", "Bottom", "Top", "One", "Two", "Bottom", "One held", " held",
            "Two held",
        ]
    );

    filled.set(false);
    assert!(heights().iter().all(|height| *height < 100.0));
    assert_eq!(texts(&tree), ["Top", "Bottom"]);
}
