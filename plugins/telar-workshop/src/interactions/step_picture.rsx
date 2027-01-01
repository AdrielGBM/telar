[logic]
use telar::Role;
use telar::preview::Frame;

use crate::interactions::frame::drawn;
use crate::strings::{self, STEP_FRAME};

/// The frame a step left, drawn whole in the box it is placed in and announced as the picture it is rather than as the controls it shows.
pub(crate) struct Props {
    pub frame: Frame,
    /// Which step left it, from 0.
    pub index: usize,
}

let frame = props.frame;
let number = (props.index + 1).to_string();

[view]
col role:(Role::Drawing) a11y_label:(strings::text_with(STEP_FRAME, &number))
    canvas absolute:fill paint:(move |rect| drawn(&frame, rect))
