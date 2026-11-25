use std::rc::Rc;

use super::sample::Given;
use telar::preview::{Layout, Matrix, PreviewEntry, by_role, preview};
use telar::{
    BorderRadius, Key, LayoutError, LayoutStyle, NamedKey, RectStyle, Role, ShapeStyle,
    StyledContainer, box_item,
};

use crate::controls::handle::handle::{HandleProps, handle};
use telar::ControlSize;

const TRACK: f32 = 240.0;

pub(crate) fn previews() -> Vec<PreviewEntry> {
    vec![
        preview!(handle: HandleProps, "On a track", |p| {
            let dot = handle(
                HandleProps::props()
                    .value(p.signal("value", 40.0f32))
                    .to_value(Rc::new(|x, _| x / TRACK * 100.0))
                    .to_point(Rc::new(|value| (value / 100.0 * TRACK, 12.0)))
                    .range(p.arg("min", 0.0f32)..=p.arg("max", 100.0f32))
                    .step(p.arg("step", 1.0f32))
                    .size(p.arg("size", ControlSize::Regular))
                    .given(p.arg("diameter", None::<f32>), |props, value| props.diameter(value))
                    .label(p.arg("label", "Opacity"))
                    .build(),
            )?;
            let track = StyledContainer::new(
                LayoutStyle::new().width(TRACK).height(24.0),
                |_| {
                    RectStyle::default()
                        .with_fill(telar::use_theme_tokens().surface_alt())
                        .with_radius(BorderRadius::all(12.0))
                },
                vec![dot],
            )?;
            Ok::<_, LayoutError>(box_item(track))
        })
        .title("Controls/Handle")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .tags(&["stateful"])
        .play(|canvas| {
            let opacity = by_role(Role::Slider).named("Opacity");
            canvas.tab()?;
            canvas.expect_focused(opacity.clone())?;
            canvas.press(Key::Named(NamedKey::ArrowRight))?;
            canvas.expect_value(opacity.clone(), 41.0)?;
            canvas.press(Key::Named(NamedKey::ArrowLeft))?;
            canvas.press(Key::Named(NamedKey::ArrowLeft))?;
            canvas.expect_value(opacity, 39.0)
        }),
    ]
}
