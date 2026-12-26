[logic]
use telar::preview::{PropDefault, PropsSchema};
use telar_markdown::{MarkdownProps, markdown};

use super::{DOC_COLUMN, NAME_WIDTH, TYPE_WIDTH, prose};
use crate::strings::{
    self, COLUMN_DEFAULT, COLUMN_DESCRIPTION, COLUMN_NAME, COLUMN_TYPE, REQUIRED,
};

/// The props table: one row per field of the component's props, with its type, what it holds when it is not given and its doc.
pub struct Props {
    pub schema: &'static PropsSchema,
}

const DEFAULT_WIDTH: f32 = 160.0;

/// What the prop holds when the builder is not given it, or that the builder needs it.
fn default_text(default: PropDefault) -> String {
    match default {
        PropDefault::Required => strings::text(REQUIRED),
        PropDefault::TypeDefault => "Default::default()".to_string(),
        PropDefault::Expr(expr) => expr.to_string(),
        _ => String::new(),
    }
}

[style]
use crate::styles::{line, mono};

[view]
col selectable
    row @line align:start
        text "{strings::text(COLUMN_NAME)}" width:NAME_WIDTH shrink:0 color:$theme.muted
        text "{strings::text(COLUMN_TYPE)}" width:TYPE_WIDTH shrink:0 color:$theme.muted
        text "{strings::text(COLUMN_DEFAULT)}" width:DEFAULT_WIDTH shrink:0 color:$theme.muted
        text "{strings::text(COLUMN_DESCRIPTION)}" grow:1 basis:0 min_width:DOC_COLUMN color:$theme.muted
    for field in props.schema.fields
        row @line align:start
            text @mono "{field.name}" width:NAME_WIDTH shrink:0 font_weight:semibold
            text @mono "{field.ty}" width:TYPE_WIDTH shrink:0 color:$theme.muted
            text @mono "{default_text(field.default)}" width:DEFAULT_WIDTH shrink:0 color:$theme.muted
            col grow:1 basis:0 min_width:DOC_COLUMN
                markdown source:(prose(field.doc))
