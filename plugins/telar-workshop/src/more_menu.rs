//! A menu of tools behind a ⋯ button: what a header with no room for its tools folds them into.

use telar::{Children, Handler, LayoutError, LayoutItem, Reactive};

use telar_components::{ButtonProps, MenuProps, RowKey, Rows, menu};
use telar_icons::icon;

use crate::strings;
use crate::tool_button::tool_button;

/// A ⋯ button named by the string `label` names, and the menu of `rows` it drops, each row doing what its own `on_press` says.
pub(crate) fn more_button<K: RowKey>(
    label: &'static str,
    rows: Rows<K>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    menu(
        MenuProps::props()
            // A row's key here only keeps it the same row while others come and go, so no handler is told it: the type alone says what the keys are.
            .maybe_on_activate(None::<Handler<fn(K)>>)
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
