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

#[test]
fn what_happens_is_put_in_words_only_in_a_build_that_can_show_it() {
    let written = Rc::new(Cell::new(0));
    let entry = || {
        written.set(written.get() + 1);
        Entry::new("Load").with("todos").about(1)
    };
    let log = register(|| Counted);
    log.record(entry);
    log.begin(entry).finish(PanelTone::Success);
    drop(log.begin(entry));
    assert_eq!(written.get(), 3 * u32::from(cfg!(feature = "panels")));
}

#[test]
fn what_is_made_for_a_panel_alone_is_made_only_where_panels_are_kept() {
    let kept = usize::from(cfg!(feature = "panels"));
    let (made, read) = (Cell::new(0), Cell::new(0));
    let before = Kept::new(|| {
        made.set(made.get() + 1);
        String::from("Inbox")
    });
    before.read(|page| read.set(page.len()));
    assert_eq!((made.get(), read.get()), (kept, 5 * kept));
    assert_eq!(size_of_val(&before), size_of::<String>() * kept);
}
