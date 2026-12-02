use std::time::Duration;

use telar::preview::{Layout, Matrix, PreviewEntry, by_role, preview};
use telar::{Children, KeySequence, Role, signal};

use crate::controls::button::button::{ButtonProps, button};
use crate::layout::toolbar::toolbar::{ToolbarProps, toolbar};
use crate::shared::shown_chord;

fn tools() -> Children {
    Children::new(|| {
        let playing = signal(false);
        Ok(vec![
            button(
                ButtonProps::props()
                    .variant(telar::Variant::Ghost)
                    .tone(telar::Tone::Ink)
                    .icon(telar::icon!("lucide:play"))
                    .label("Run")
                    .shortcut("F5")
                    .selected(playing)
                    .on_press(move || playing.set(true))
                    .build(),
            )?,
            button(
                ButtonProps::props()
                    .variant(telar::Variant::Ghost)
                    .tone(telar::Tone::Ink)
                    .icon(telar::icon!("lucide:square"))
                    .label("Stop")
                    .shortcut("Shift+F5")
                    .on_press(move || playing.set(false))
                    .build(),
            )?,
            button(
                ButtonProps::props()
                    .variant(telar::Variant::Ghost)
                    .tone(telar::Tone::Ink)
                    .icon(telar::icon!("lucide:rotate-cw"))
                    .label("Restart")
                    .build(),
            )?,
            button(
                ButtonProps::props()
                    .variant(telar::Variant::Ghost)
                    .tone(telar::Tone::Ink)
                    .icon(telar::icon!("lucide:settings"))
                    .label("Settings")
                    .disabled(true)
                    .build(),
            )?,
        ])
    })
}

pub(crate) fn previews() -> Vec<PreviewEntry> {
    vec![
        preview!(toolbar: ToolbarProps, "Default", |p| {
            toolbar(
                ToolbarProps::props()
                    .label(p.arg("label", "Debug"))
                    .orientation(p.arg("orientation", telar::Axis::Horizontal))
                    .children(tools())
                    .build(),
            )
        })
        .title("Layout/Toolbar")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            let run = by_role(Role::Button).named("Run");
            canvas.expect(by_role(Role::Toolbar).named("Debug"))?;
            canvas.click(run.clone())?;
            canvas.expect_toggled(run.clone(), true)?;
            let stop = by_role(Role::Button).named("Stop");
            canvas.click(stop.clone())?;
            canvas.expect_toggled(run, false)?;
            canvas.hover(stop)?;
            canvas.advance(Duration::from_secs(1))?;
            canvas.expect(
                by_role(Role::KeyboardInput).named(shown_chord(&KeySequence::from("Shift+F5"))),
            )
        }),
    ]
}
