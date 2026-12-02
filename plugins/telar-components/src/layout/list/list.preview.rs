use telar::preview::{Layout, Matrix, PreviewEntry, by_text, preview};
use telar::{Container, LayoutError, LayoutStyle};

use crate::layout::list::list::{GroupProps, ItemProps, group, item};

use telar::ControlSize;

pub(crate) fn previews() -> Vec<PreviewEntry> {
    vec![
        preview!(item: ItemProps, "Default", |p| {
            item(
                ItemProps::props()
                    .on_press(|| {})
                    .label(p.arg("label", "Rename"))
                    .disabled(p.arg("disabled", false))
                    .selected(p.signal("selected", false))
                    .shortcut(p.arg("shortcut", "F2"))
                    .size(p.arg("size", ControlSize::Regular))
                    .build(),
            )
        })
        .title("Layout/List/Rows")
        .layout(Layout::Padded)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            canvas.click(by_text("Rename"))?;
            canvas.expect_action("on_press", 1)
        }),
        preview!(group: GroupProps, "Grouped rows", |p| {
            let row = |label: &'static str, shortcut: &'static str| {
                crate::layout::list::list::item(ItemProps::props().label(label).shortcut(shortcut).build())
            };
            let rows = vec![
                group(
                    GroupProps::props()
                        .label(p.arg("label", "Edit"))
                        .children(telar::Children::new(move || {
                            Ok(vec![row("Undo", "Mod+Z")?, row("Redo", "Mod+Shift+Z")?])
                        }))
                        .build(),
                )?,
                group(
                    GroupProps::props()
                        .label("View")
                        .children(telar::Children::new(move || {
                            Ok(vec![row("Zoom in", "Mod+=")?, row("Zoom out", "Mod+-")?])
                        }))
                        .build(),
                )?,
            ];
            Ok::<_, LayoutError>(Container::new(LayoutStyle::column().width(240.0), rows)?)
        })
        .title("Layout/List/Rows")
        .layout(Layout::Padded),
    ]
}
