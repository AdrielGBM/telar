[logic]
use crate::collections::list::list_heading::{ListHeadingProps, list_heading};
use crate::collections::list::option_row::{OptionRowProps, option_row};
use crate::collections::list::options::Options;
use crate::collections::list::row_rule::{RowRuleProps, row_rule};
use crate::shared::declared_rows::RowKind;
use crate::shared::rows::RowKey;

/// The rows of a list box shown as options, windowed in the scroll they are built in: only those on screen, and the cursor's wherever the view is, each run of rows of one group heard as that group.
pub(crate) struct Props<K: RowKey> {
    /// The rows, over the state that walks them.
    pub options: Options<K>,
}

let options = props.options;
let places = options.state.places();
let size = places.size();
let lead = Reactive::of(move || options.lead(size));
let listed = Reactive::of(move || options.listed());

[view]
for shown in $listed key shown.key() virtual over:(places.keyed()) overscan:(places.overscan()) group:(options.group_of(&shown)) keep:(options.cursor_row())
    match shown.peek().row.kind
        RowKind::Heading
            list_heading row:shown size:size lead:lead
        RowKind::Rule
            col a11y:hidden
                row_rule row:shown
        RowKind::Item | RowKind::Branch
            option_row options:options row:shown
