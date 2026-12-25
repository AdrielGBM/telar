use crate::context::reset_layout_runtime;
use layout_core::AvailableSpace;

use super::*;
use crate::OwnedBuild;
use crate::context::{compute_layout, new_container};
use crate::layout_item::LayoutItem;

#[test]
fn image_without_size_uses_intrinsic_size() {
    reset_layout_runtime();
    let data = Arc::new(
        ImageData::new(vec![0u8; 40 * 20 * 4], 40, 20).expect("the pixels fill the image"),
    );
    let image = Image::new(
        LayoutStyle::new(),
        move || ImageSource::Ready(Arc::clone(&data)),
        String::new,
        || Raster::Smooth,
        || ObjectFit::Contain,
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(200.0).height(200.0),
        &[image.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let rect = crate::context::layout_signal(image.layout_node())
        .expect("the image is laid out")
        .get();
    assert_eq!(rect.width, 40.0);
    assert_eq!(rect.height, 20.0);
}

#[test]
fn an_image_that_declares_an_aspect_keeps_it_over_its_picture_s() {
    reset_layout_runtime();
    let sized = |style: LayoutStyle| {
        let data = Arc::new(
            ImageData::new(vec![0u8; 40 * 20 * 4], 40, 20).expect("the pixels fill the image"),
        );
        Image::new(
            style.shrink(0.0),
            move || ImageSource::Ready(Arc::clone(&data)),
            String::new,
            || Raster::Smooth,
            || ObjectFit::Contain,
        )
        .unwrap()
    };
    let images = [
        sized(LayoutStyle::new().aspect(1.0)),
        sized(LayoutStyle::new().aspect(1.0).width(100.0)),
        sized(LayoutStyle::new().aspect(4.0).height(10.0)),
    ];
    let root = new_container(
        LayoutStyle::new().flex_row().align(AlignItems::START),
        &images.each_ref().map(LayoutItem::layout_node),
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let sizes = images.each_ref().map(|image| {
        let rect = crate::context::layout_signal(image.layout_node())
            .expect("the image is laid out")
            .get();
        (rect.width, rect.height)
    });
    assert_eq!(sizes, [(40.0, 40.0), (100.0, 100.0), (40.0, 10.0)]);
}

/// A radius has to reach the render tree even on a fit that overflows nothing, since `Contain` takes the early return that skips the clip entirely.
#[test]
fn a_radius_clips_the_picture_whatever_the_fit() {
    reset_layout_runtime();
    let data = Arc::new(
        ImageData::new(vec![0u8; 40 * 20 * 4], 40, 20).expect("the pixels fill the image"),
    );
    let image = bitmap(
        LayoutStyle::new().width(40.0).height(20.0),
        data,
        ObjectFit::Contain,
        Look {
            radius: Some(Rc::new(|| BorderRadius::all(6.0))),
            ..Look::default()
        },
    );
    compute_layout(
        image.layout_node(),
        AvailableSpace::Definite(40.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();

    let radius_of = |node: &RenderNode| -> Option<BorderRadius> {
        let mut current = node;
        loop {
            match current {
                RenderNode::Clip { radius, .. } => return Some(*radius),
                RenderNode::Element { children, .. }
                | RenderNode::Transform { children, .. }
                | RenderNode::Layer { children, .. } => {
                    current = children.first()?;
                }
                _ => return None,
            }
        }
    };
    assert_eq!(
        radius_of(&image.view()).map(|r| r.top_left),
        Some(6.0),
        "the clip carries the radius the caller asked for"
    );
}

#[test]
fn image_single_side_derives_aspect() {
    reset_layout_runtime();
    let data = Arc::new(
        ImageData::new(vec![0u8; 40 * 20 * 4], 40, 20).expect("the pixels fill the image"),
    );
    let image = Image::new(
        LayoutStyle::new().width(100.0),
        move || ImageSource::Ready(Arc::clone(&data)),
        String::new,
        || Raster::Smooth,
        || ObjectFit::Contain,
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(300.0).height(300.0),
        &[image.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(300.0),
    )
    .unwrap();

    let rect = crate::context::layout_signal(image.layout_node())
        .expect("the image is laid out")
        .get();
    assert_eq!(rect.width, 100.0);
    assert_eq!(rect.height, 50.0);
}

fn drawn_fill(node: &RenderNode) -> Option<ImageFill> {
    match node {
        RenderNode::Primitive(DrawCommand::Image { fill, .. }) => Some(*fill),
        RenderNode::Element { children, .. }
        | RenderNode::Transform { children, .. }
        | RenderNode::Clip { children, .. }
        | RenderNode::Layer { children, .. }
        | RenderNode::Group { children } => children.iter().find_map(drawn_fill),
        _ => None,
    }
}

/// The leaf an image draws a picture at hand with, built alone so what it draws is read straight from its view.
fn bitmap(style: LayoutStyle, data: Arc<ImageData>, fit: ObjectFit, look: Look) -> Bitmap {
    Bitmap::new(
        style,
        data,
        Rc::new(|| Raster::Pixel),
        Rc::new(move || fit),
        Rc::new(RefCell::new(look)),
    )
    .unwrap()
}

fn picture_with(fit: ObjectFit, look: Look) -> Bitmap {
    reset_layout_runtime();
    let data =
        Arc::new(ImageData::new(vec![0u8; 8 * 8 * 4], 8, 8).expect("the pixels fill the image"));
    bitmap(LayoutStyle::new().width(90.0).height(60.0), data, fit, look)
}

#[test]
fn a_tile_fit_reaches_the_draw_command_for_the_renderer_to_repeat() {
    let image = picture_with(ObjectFit::Tile { scale: 2.0 }, Look::default());
    assert_eq!(
        drawn_fill(&image.view()),
        Some(ImageFill::Tile { scale: 2.0 })
    );
}

#[test]
fn a_slice_takes_the_place_of_the_fit() {
    let slice = ImageSlice::new(renderer_core::Insets::all(3.0));
    let image = picture_with(
        ObjectFit::Cover,
        Look {
            slice: Some(Rc::new(move || slice)),
            ..Look::default()
        },
    );
    assert_eq!(drawn_fill(&image.view()), Some(ImageFill::Slice(slice)));
}

#[test]
fn a_contained_picture_is_stretched_into_its_fitted_rect() {
    let image = picture_with(ObjectFit::Contain, Look::default());
    assert_eq!(drawn_fill(&image.view()), Some(ImageFill::Stretch));
}

fn picture_of(fit: ObjectFit, data: ImageData, priority: bool) -> Option<Picture> {
    reset_layout_runtime();
    let data = Arc::new(data);
    let (image, _built) = OwnedBuild::run(|| {
        bitmap(
            LayoutStyle::new().width(100.0).height(50.0),
            data,
            fit,
            Look {
                priority,
                ..Look::default()
            },
        )
    });
    let was = ui_tree::set_element_capture(true);
    let view = image.view();
    ui_tree::set_element_capture(was);
    shown_picture(&view)
}

fn hero() -> ImageData {
    ImageData::linked("images/a.png", 1200, 600, &[(600, "images/a-600w.png")])
}

#[test]
fn a_linked_picture_is_shown_by_its_address_in_a_document() {
    let picture = picture_of(ObjectFit::Cover, hero(), true).expect("a picture");
    assert_eq!(picture.source.url().as_ref(), "images/a.png");
    assert_eq!((picture.width, picture.height), (1200, 600));
    assert_eq!(picture.fit, PictureFit::Cover);
    assert!(picture.priority);
    assert!(
        !picture_of(ObjectFit::Contain, hero(), false)
            .unwrap()
            .priority
    );
}

#[test]
fn a_fill_css_cannot_name_stays_a_drawing() {
    assert!(picture_of(ObjectFit::Tile { scale: 1.0 }, hero(), false).is_none());
    assert!(picture_of(ObjectFit::ContainInteger, hero(), false).is_none());
}

#[test]
fn baked_pixels_stay_a_drawing() {
    let pixels = ImageData::new(vec![0; 4], 1, 1).expect("the pixels fill the image");
    assert!(picture_of(ObjectFit::Cover, pixels, false).is_none());
}

fn shown_picture(node: &RenderNode) -> Option<Picture> {
    match node {
        RenderNode::Element { element, children } => element
            .picture
            .as_deref()
            .cloned()
            .or_else(|| children.iter().find_map(shown_picture)),
        RenderNode::Transform { children, .. }
        | RenderNode::Clip { children, .. }
        | RenderNode::Layer { children, .. }
        | RenderNode::Group { children } => children.iter().find_map(shown_picture),
        _ => None,
    }
}

/// The size `node` was last laid out at.
fn laid_out(node: NodeId) -> (f32, f32) {
    let rect = crate::context::layout_signal(node)
        .expect("the image is laid out")
        .get();
    (rect.width, rect.height)
}

#[test]
fn a_size_that_reads_state_resizes_the_image_and_keeps_its_ratio() {
    reset_layout_runtime();
    let data = Arc::new(
        ImageData::new(vec![0u8; 40 * 20 * 4], 40, 20).expect("the pixels fill the image"),
    );
    let width = reactive_core::signal(100.0f32);
    let ((node, root), _built) = OwnedBuild::run(|| {
        let image = Image::new(
            LayoutStyle::new().width(100.0),
            move || ImageSource::Ready(Arc::clone(&data)),
            String::new,
            || Raster::Smooth,
            || ObjectFit::Contain,
        )
        .unwrap()
        .styled_by(move || LayoutStyle::new().width(width.get()));
        let node = image.layout_node();
        let root = new_container(
            LayoutStyle::new().flex_column().width(300.0).height(300.0),
            &[node],
        )
        .unwrap();
        (node, root)
    });
    let space = AvailableSpace::Definite(300.0);
    compute_layout(root, space, space).unwrap();
    assert_eq!(laid_out(node), (100.0, 50.0));

    width.set(60.0);
    crate::context::relayout_if_dirty();
    assert_eq!(laid_out(node), (60.0, 30.0));
}

#[test]
fn an_image_takes_the_room_around_its_picture_and_refuses_a_way_to_place_it() {
    reset_layout_runtime();
    let made = |style| {
        crate::test_support::idle(Image::new(
            style,
            || ImageSource::Loading,
            String::new,
            || Raster::Smooth,
            || ObjectFit::Contain,
        ))
    };
    assert_eq!(made(LayoutStyle::new().width(40.0).pad(4.0)), None);
    assert_eq!(made(LayoutStyle::new().gap(4.0)), Some("gap"));
    assert_eq!(
        made(LayoutStyle::new().align(AlignItems::CENTER)),
        Some("align")
    );
    assert_eq!(made(LayoutStyle::row()), Some("display"));
    assert_eq!(made(LayoutStyle::new().contents()), Some("contents"));
}
