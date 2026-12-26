[logic]
use telar::preview::BuiltinTag;
use telar_markdown::{MarkdownProps, markdown};

use super::{DOC_COLUMN, NAME_WIDTH, TYPE_WIDTH, prose};
use crate::strings::{self, COLUMN_DESCRIPTION, COLUMN_NAME, COLUMN_TAKES};

/// The attributes table: one row per attribute a built-in tag takes, with what its value is written as and what it does.
pub struct Props {
    pub tag: &'static BuiltinTag,
}

[style]
use crate::styles::{line, mono};

[view]
col selectable
    row @line align:start
        text "{strings::text(COLUMN_NAME)}" width:NAME_WIDTH shrink:0 color:$theme.muted
        text "{strings::text(COLUMN_TAKES)}" width:TYPE_WIDTH shrink:0 color:$theme.muted
        text "{strings::text(COLUMN_DESCRIPTION)}" grow:1 basis:0 min_width:DOC_COLUMN color:$theme.muted
    for attribute in props.tag.attributes
        row @line align:start
            text @mono "{attribute.name}" width:NAME_WIDTH shrink:0 font_weight:semibold
            text @mono "{attribute.takes}" width:TYPE_WIDTH shrink:0 color:$theme.muted
            col grow:1 basis:0 min_width:DOC_COLUMN
                markdown source:(prose(attribute.doc))
