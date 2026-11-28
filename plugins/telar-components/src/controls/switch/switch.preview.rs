use super::sample::Given;
use telar::preview::{Layout, Matrix, PreviewEntry, by_role, preview};
use telar::{Color, Role};

use crate::controls::switch::switch::{SwitchProps, switch};
use telar::ControlSize;

pub(crate) fn previews() -> Vec<PreviewEntry> {
    vec![
        preview!(switch: SwitchProps, "Default", |p| {
            switch(
                SwitchProps::props()
                    .on_toggle(|_| {})
                    .selected(p.signal("selected", true))
                    .label(p.arg("label", "Notifications"))
                    .size(p.arg("size", ControlSize::Regular))
                    .given(p.arg("color", None::<Color>), |props, color| props.color(color))
                    .build(),
            )
        })
        .title("Controls/Switch")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .tags(&["stateful"])
        .play(|canvas| {
            let notifications = by_role(Role::Switch).named("Notifications");
            canvas.expect_toggled(notifications.clone(), true)?;
            canvas.click(notifications.clone())?;
            canvas.expect_toggled(notifications, false)?;
            canvas.expect_action("on_toggle", 1)
        }),
    ]
}
