use std::cell::Cell;

use super::*;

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
