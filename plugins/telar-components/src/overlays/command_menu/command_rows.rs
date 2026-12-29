use telar::__markup::{Markup, MarkupCall, markup};
use telar::{AnyCommand, IntoReactive};

use crate::collections::list::item::{GroupProps, ItemProps, group, item};
use crate::layout::separator::separator::{SeparatorProps, separator};
use crate::shared::command_groups::grouped;
use crate::shared::declared_rows::Rows;
use crate::shared::rows::RowKey;

/// The rows of a [`command_menu`](crate::command_menu), or of any menu, that run `commands`: one an [`item`](crate::item) for each, saying its label, its keys and whether it can run now, under its group's heading, with a rule between a group and the next.
///
/// ```
/// use telar::{AnyCommand, Commands};
/// use telar_components::{NoKey, Rows, command_rows};
///
/// #[derive(Clone, Copy, PartialEq, Commands)]
/// #[commands(name = "editor")]
/// enum Edit {
///     #[command(label = "Save", group = "File", keys("Mod+S"))]
///     Save,
///     #[command(label = "Zoom in", group = "View")]
///     ZoomIn,
/// }
///
/// let rows: Rows<NoKey> = command_rows(AnyCommand::all_of::<Edit>());
/// ```
///
/// The commands of several sets are their lists joined, and a group two of them name alike is one. They stand among other rows as rows of an application's own do, collected in turn. The headings follow the language, and the rows a list that is read (a closure, a signal).
pub fn command_rows<K: RowKey>(commands: impl IntoReactive<Vec<AnyCommand>>) -> Rows<K> {
    let commands = commands.into_reactive();
    markup(move |rows| {
        for (at, (heading, commands)) in grouped(commands.get()).into_iter().enumerate() {
            if at > 0 {
                MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
            }
            match heading {
                Some(heading) => {
                    let held = markup(move |rows| written(rows, &commands));
                    let section = GroupProps::props().label(heading).children(held).build();
                    MarkupCall::call(rows, section, group::<K>)?;
                }
                None => written::<K>(rows, &commands)?,
            }
        }
        Ok(())
    })
}

/// Writes a row for each of `commands`.
fn written<K: RowKey>(
    rows: &mut <Rows<K> as Markup>::Sink,
    commands: &[AnyCommand],
) -> Result<(), telar::LayoutError> {
    commands.iter().try_for_each(|command| {
        let row = ItemProps::props().command(command.clone()).build();
        MarkupCall::call(rows, row, item)
    })
}
