use telar::Transaction;

/// If `transaction` is already open (a drag or popover in progress), previews `next` on it instead of starting a new commit, so a concurrent transaction on the same signal rebases onto it.
pub(crate) fn write_through<T: Clone + PartialEq + 'static>(transaction: Transaction<T>, next: T) {
    if transaction.target().peek() == next {
        return;
    }
    edit_through(transaction, |value| *value = next);
}

/// [`write_through`] for a change made in place, such as one field of what the transaction holds: previewed into an open transaction, committed as one of its own otherwise, and written straight through when another transaction on the same signal holds it.
pub(crate) fn edit_through<T: Clone + PartialEq + 'static>(
    transaction: Transaction<T>,
    edit: impl FnOnce(&mut T),
) {
    if transaction.is_open() {
        let _ = transaction.preview(edit);
        return;
    }
    if transaction.begin().is_ok() {
        let _ = transaction.preview(edit);
        let _ = transaction.commit();
        return;
    }
    let target = transaction.target();
    let mut value = target.peek();
    edit(&mut value);
    target.set(value);
}
