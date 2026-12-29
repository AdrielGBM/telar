use super::*;
use crate::{memo, signal};

/// The items `source` lends, and whether they can be kept without copying them.
fn lent<Item: Clone>(source: impl RowSource<Item>) -> (Vec<Item>, Rc<Vec<Item>>) {
    source.lend(|rows| (rows.to_vec(), rows.kept()))
}

#[test]
fn every_handle_on_a_shared_list_lends_the_very_list() {
    let shared = Rc::new(vec!["draft", "send"]);
    let held = signal(Rc::clone(&shared));

    for (read, kept) in [
        lent(held),
        lent(held.read_only()),
        lent(memo(move || held.get())),
        lent(Reactive::<Rc<Vec<&str>>>::of(move || held.get())),
        lent(Binding::from(held)),
    ] {
        assert_eq!(read, ["draft", "send"]);
        assert!(Rc::ptr_eq(&kept, &shared));
    }
}

#[test]
fn a_handle_on_a_list_of_its_own_keeps_it() {
    let held = signal(vec!["draft"]);
    let (_, kept) = lent(held);
    held.update(|names| names.push("send"));
    assert_eq!(*kept, ["draft"]);
    assert_eq!(held.get(), ["draft", "send"]);
}
