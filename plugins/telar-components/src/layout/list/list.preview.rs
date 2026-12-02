use telar::preview::{Layout, Matrix, PreviewEntry, by_role, preview};
use telar::{LayoutError, LayoutItem, MarkupCall, Role, markup, place_item};

use crate::layout::list::list::{GroupProps, ItemProps, group, item};
use crate::layout::list::list_box::{ListProps, list};
use crate::layout::separator::separator::{SeparatorProps, separator};
use crate::shared::declared_rows::Rows;

use telar::ControlSize;

/// `rows` as a list called "Actions", a size that holds them all.
fn listed(size: ControlSize, rows: Rows<&'static str>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let built = list(
        ListProps::props()
            .label("Actions")
            .size(size)
            .children(rows)
            .build(),
    )?;
    place_item(built.layout_node(), |style| {
        style.width(240.0).height(220.0)
    });
    Ok(built)
}

pub(crate) fn previews() -> Vec<PreviewEntry> {
    vec![
        preview!(item: ItemProps<&'static str>, "Default", |p| {
            let label = p.arg("label", "Rename");
            let disabled = p.arg("disabled", false);
            let size = p.arg("size", ControlSize::Regular);
            listed(
                size,
                markup(move |rows| {
                    let row = |key, label| ItemProps::props().key(key).label(label);
                    MarkupCall::call(rows, row("rename", label).disabled(disabled).build(), item)?;
                    MarkupCall::call(rows, row("duplicate", "Duplicate").build(), item)?;
                    MarkupCall::call(rows, row("delete", "Delete").build(), item)
                }),
            )
        })
        .title("Layout/List/Rows")
        .layout(Layout::Padded)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            canvas.click(by_role(Role::Option).named("Duplicate"))?;
            canvas.expect_toggled(by_role(Role::Option).named("Duplicate"), true)
        }),
        preview!(group: GroupProps<&'static str>, "Grouped rows", |p| {
            let label = p.arg("label", "Edit");
            let row = |key, label| ItemProps::props().key(key).label(label).build();
            listed(
                ControlSize::Regular,
                markup(move |rows| {
                    let edit = markup(move |rows| {
                        MarkupCall::call(rows, row("undo", "Undo"), crate::item)?;
                        MarkupCall::call(rows, row("redo", "Redo"), crate::item)
                    });
                    let edit = GroupProps::props().label(label).children(edit).build();
                    MarkupCall::call(rows, edit, group)?;
                    MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
                    let view = markup(move |rows| {
                        MarkupCall::call(rows, row("zoom-in", "Zoom in"), crate::item)?;
                        MarkupCall::call(rows, row("zoom-out", "Zoom out"), crate::item)
                    });
                    let view = GroupProps::props().label("View").children(view).build();
                    MarkupCall::call(rows, view, group)
                }),
            )
        })
        .title("Layout/List/Rows")
        .layout(Layout::Padded)
        .play(|canvas| {
            canvas.expect_described(by_role(Role::Option).named("Redo"), "Edit")?;
            canvas.expect_described(by_role(Role::Option).named("Zoom in"), "View")
        }),
    ]
}
