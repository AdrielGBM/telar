[logic]
use crate::strings;
use crate::view::drawing::link_ink;
use telar::ControlSize;
use telar_components::{Mark, MarkProps, mark, metrics};

/// What follows the words of a link that leaves the application: the catalog's mark of one, heard as the words that say so and left out of a copy.
pub(crate) struct Props;

[view]
row align:center pad_start:(metrics::gap_sm(ControlSize::Small)) a11y_label:(strings::text(strings::EXTERNAL_LINK)) copies:""
        color:(link_ink())
    mark name:Mark::External size:ControlSize::Small
