/// Where something sits along a length it does not fill, the start and the end read in the writing direction: a cell across its column, a panel along the edge it opens at, an item in the view of a scroll that snaps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    /// Its start at the start: a column of words, a menu under its button.
    #[default]
    Start,
    /// Its middle at the middle: a tooltip under what it says.
    Center,
    /// Its end at the end: a column of figures, a menu under a button that closes a toolbar.
    End,
}
