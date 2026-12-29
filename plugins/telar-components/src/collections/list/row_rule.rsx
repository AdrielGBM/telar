[logic]
use crate::shared::declared_rows::ShownRow;
use crate::shared::rows::RowKey;
use telar::ReadSignal;

/// A rule between two rows of a list or a menu, as its markup declares it, drawn only while it divides rows shown.
pub(crate) struct Props<K: RowKey> {
    /// The rule.
    pub row: ReadSignal<ShownRow<K>>,
}

let shown = props.row;
let rule = Children::new(move || shown.peek().row.build());

[view]
col shown:(shown.with(|row| row.drawn))
    children rule
