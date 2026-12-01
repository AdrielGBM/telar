use telar::preview::{Layout, Matrix, PreviewEntry, by_role, by_text, preview};
use telar::{Container, LayoutError, LayoutItem, LayoutStyle, ObjectFit, Role, place_item};

use super::sample::sunset;
use crate::display::image::image::{ImageProps, ImageSource, image};

pub(crate) fn previews() -> Vec<PreviewEntry> {
    vec![
        preview!(image: ImageProps, "States", |p| {
            let width = p.arg("width", 144.0f32);
            let pictures = vec![
                placed(
                    image(
                        ImageProps::props()
                            .source(ImageSource::Ready(sunset()))
                            .alt(p.arg("alt", "A sunset over the sea"))
                            .fit(ObjectFit::Cover)
                            .build(),
                    )?,
                    move |style| style.width(width).height(96.0),
                ),
                placed(
                    image(
                        ImageProps::props()
                            .source(ImageSource::Loading)
                            .alt("Loading picture")
                            .build(),
                    )?,
                    |style| style.width(96.0).height(96.0),
                ),
                placed(
                    image(
                        ImageProps::props()
                            .source(ImageSource::Failed)
                            .alt("Chart of sales")
                            .build(),
                    )?,
                    |style| style.width(144.0).height(96.0),
                ),
            ];
            Ok::<_, LayoutError>(Container::new(LayoutStyle::row().gap(16.0), pictures)?)
        })
        .title("Display/Image")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            canvas.expect(by_role(Role::Drawing).named("A sunset over the sea"))?;
            canvas.expect_text("Chart of sales")?;
            canvas.expect(by_text("Chart of sales"))
        }),
    ]
}

fn placed(
    item: Box<dyn LayoutItem>,
    place: impl Fn(LayoutStyle) -> LayoutStyle + 'static,
) -> Box<dyn LayoutItem> {
    place_item(item.layout_node(), place);
    item
}
