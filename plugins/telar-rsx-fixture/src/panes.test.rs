use std::cell::Cell;
use std::rc::Rc;

use telar::testing::{reset_runtime, scoped, texts};
use telar::{
    Children, Color, ComponentList, LayoutStyle, Text, TextStyle, box_item, reset_layout_runtime,
    signal,
};

use super::{PanesProps, panes};

/// What an `outlet` shows moves from one arm to the other as it is: built once, however often the arms change.
#[test]
fn what_a_component_was_handed_moves_between_two_layouts_without_being_built_again() {
    reset_runtime();
    reset_layout_runtime();
    let narrow = signal(false);
    let built = Rc::new(Cell::new(0));
    let children = Children::one({
        let built = Rc::clone(&built);
        move || {
            built.set(built.get() + 1);
            Ok(box_item(Text::new(
                || "Held".to_string(),
                LayoutStyle::new(),
                || TextStyle::new(14.0, Color::BLACK),
            )?))
        }
    });
    let tree = scoped(|| {
        ComponentList::new(
            panes(
                PanesProps::props()
                    .children(children)
                    .narrow(narrow)
                    .build(),
            )
            .expect("the component builds"),
        )
    });
    assert_eq!(texts(&tree), ["Beside", "Held"]);
    for _ in 0..3 {
        narrow.set(true);
        assert_eq!(texts(&tree), ["Over", "Held"]);
        narrow.set(false);
        assert_eq!(texts(&tree), ["Beside", "Held"]);
    }
    assert_eq!(built.get(), 1);
}
