use std::cell::Cell;
use std::rc::Rc;

use super::*;

/// A panel that does nothing but count how often it is made.
struct Counted;

impl Panel for Counted {
    fn title(&self) -> String {
        "Counted".into()
    }

    fn describe(&self, view: &mut View) {
        view.text("counted");
    }
}

#[test]
fn a_panel_is_made_only_in_a_build_that_can_show_it() {
    let made = Rc::new(Cell::new(0));
    let counting = Rc::clone(&made);
    register(move || {
        counting.set(counting.get() + 1);
        Counted
    });
    assert_eq!(made.get(), u32::from(cfg!(feature = "panels")));
}
