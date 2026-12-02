//! A menu of tools behind a ⋯ button: what a header with no room for its tools folds them into.

use telar::{Children, LayoutError, LayoutItem, Reactive};

use telar_components::{ButtonProps, MenuProps, Rows, menu};
use telar_icons::icon;

use crate::strings;
use crate::tool_button::tool_button;

/// A ⋯ button named by the string `label` names, and the menu of `rows` it drops.
pub(crate) fn more_button(
    label: &'static str,
    rows: Rows<String>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    menu(
        MenuProps::props()
            .trigger(Children::one(move || {
                tool_button(
                    ButtonProps::props()
                        .icon(icon!("lucide:ellipsis"))
                        .label(Reactive::of(move || strings::text(label)))
                        .build(),
                )
            }))
            .children(rows)
            .build(),
    )
}
