//! What a person and a reader meet of an `image`: the picture named by its words, the theme's loading placeholder while it loads, the words where it could not be had, and a size taken from the picture.

use std::sync::Arc;

use crate::testing::{install_test_face, lay_out, lay_out_row, texts};
use crate::{
    AccessNode, BorderRadius, ComponentList, DrawCommand, Image, ImageData, ImageSource,
    LayoutItem, LayoutStyle, ObjectFit, Raster, Role, relayout_if_dirty, reset_layout_runtime,
    signal,
};

fn pixels(width: u32, height: u32) -> Arc<ImageData> {
    Arc::new(
        ImageData::new(vec![200; (width * height * 4) as usize], width, height)
            .expect("the pixels fill the image"),
    )
}

fn image(
    style: LayoutStyle,
    source: impl Fn() -> ImageSource + 'static,
    alt: impl Fn() -> String + 'static,
    fit: ObjectFit,
) -> Image {
    Image::new(style, source, alt, || Raster::Smooth, move || fit).unwrap()
}

fn mounted(item: Image) -> ComponentList {
    lay_out(item.layout_node(), 400.0, 400.0);
    let tree = ComponentList::new(item);
    let _ = tree.commands();
    tree
}

fn fresh() {
    install_test_face();
    reset_layout_runtime();
}

/// The box a 40 by 20 picture is laid out to when written with `style`, in `lay_out`'s 400 by 400 parent, whose cross axis stretches what it holds.
fn picture_box(
    lay_out: fn(crate::NodeId, f32, f32) -> crate::Rect,
    style: LayoutStyle,
) -> (f32, f32) {
    fresh();
    let rect = crate::testing::scoped(|| {
        let item = image(
            style,
            || pixels(40, 20).into(),
            || "Wide".into(),
            ObjectFit::Contain,
        );
        lay_out(item.layout_node(), 400.0, 400.0)
    });
    (rect.width, rect.height)
}

fn settle(tree: &ComponentList) {
    relayout_if_dirty();
    let _ = tree.commands();
}

fn drawn_image(tree: &ComponentList) -> Option<crate::Rect> {
    tree.commands().iter().find_map(|command| match command {
        DrawCommand::Image { rect, .. } => Some(*rect),
        _ => None,
    })
}

fn stand_in_fill(tree: &ComponentList) -> Option<crate::Color> {
    tree.commands().iter().find_map(|command| match command {
        DrawCommand::Rect { style, .. } => style.fill.as_ref().map(|fill| fill.solid_color()),
        _ => None,
    })
}

/// A theme whose placeholders are filled with a color of its own.
#[derive(Clone)]
struct Loads;

const LOADING: crate::Color = crate::Color::rgba(0.2, 0.6, 0.3, 1.0);

impl crate::ThemeTokens for Loads {
    fn loading_fill(&self) -> crate::Color {
        LOADING
    }
}

fn read(tree: &ComponentList) -> Vec<AccessNode> {
    crate::inspect::snapshot(&tree.commands())
}

#[test]
fn a_picture_is_drawn_and_named_by_its_words() {
    fresh();
    let tree = mounted(image(
        LayoutStyle::new(),
        || pixels(40, 20).into(),
        || "A red kite over the hills".into(),
        ObjectFit::Contain,
    ));
    let drawn = drawn_image(&tree).expect("the picture is drawn");
    assert_eq!((drawn.width, drawn.height), (40.0, 20.0));
    let picture = read(&tree)
        .into_iter()
        .find(|node| node.role == Role::Drawing)
        .expect("a reader meets the picture");
    assert_eq!(picture.name, "A red kite over the hills");
}

#[test]
fn a_picture_with_no_words_only_decorates_and_a_reader_steps_over_it() {
    fresh();
    let tree = mounted(image(
        LayoutStyle::new(),
        || pixels(8, 8).into(),
        String::new,
        ObjectFit::Contain,
    ));
    assert!(drawn_image(&tree).is_some());
    assert!(read(&tree).iter().all(|node| node.role != Role::Drawing));
}

#[test]
fn a_picture_whose_words_arrive_later_is_met_by_a_reader_under_them() {
    fresh();
    let alt = signal(String::new());
    let tree = mounted(image(
        LayoutStyle::new(),
        || pixels(8, 8).into(),
        move || alt.get(),
        ObjectFit::Contain,
    ));
    assert!(read(&tree).iter().all(|node| node.role != Role::Drawing));

    alt.set("A red kite".to_string());
    settle(&tree);
    let picture = read(&tree)
        .into_iter()
        .find(|node| node.role == Role::Drawing)
        .expect("a reader meets the picture once it is named");
    assert_eq!(picture.name, "A red kite");
}

#[test]
fn a_placed_width_takes_the_height_from_the_picture() {
    fresh();
    let tree = mounted(image(
        LayoutStyle::new().width(120.0),
        || pixels(40, 20).into(),
        || "Wide".into(),
        ObjectFit::Fill,
    ));
    let drawn = drawn_image(&tree).expect("drawn");
    assert_eq!((drawn.width, drawn.height), (120.0, 60.0));
}

#[test]
fn an_image_nothing_places_keeps_the_picture_s_size_where_its_parent_stretches_what_it_holds() {
    assert_eq!(
        picture_box(lay_out, LayoutStyle::new()),
        (40.0, 20.0),
        "in a column"
    );
    assert_eq!(
        picture_box(lay_out_row, LayoutStyle::new()),
        (40.0, 20.0),
        "in a row"
    );
}

#[test]
fn a_placed_height_alone_takes_the_width_from_the_picture() {
    let tall = || LayoutStyle::new().height(60.0);
    assert_eq!(picture_box(lay_out, tall()), (120.0, 60.0));
    assert_eq!(picture_box(lay_out_row, tall()), (120.0, 60.0));
}

#[test]
fn a_placed_width_alone_takes_the_height_from_the_picture() {
    let wide = || LayoutStyle::new().width(120.0);
    assert_eq!(picture_box(lay_out, wide()), (120.0, 60.0));
    assert_eq!(picture_box(lay_out_row, wide()), (120.0, 60.0));
}

#[test]
fn a_picture_placed_at_another_shape_is_fitted_into_it() {
    fresh();
    let tree = mounted(image(
        LayoutStyle::new().width(100.0).height(100.0),
        || pixels(40, 20).into(),
        || "Wide".into(),
        ObjectFit::Contain,
    ));
    let drawn = drawn_image(&tree).expect("drawn");
    assert_eq!((drawn.width, drawn.height), (100.0, 50.0));
}

#[test]
fn a_loading_picture_stands_in_as_the_theme_s_loading_placeholder_of_its_size_until_it_arrives() {
    fresh();
    crate::set_theme(Loads);
    let source = signal(ImageSource::Loading);
    let tree = mounted(image(
        LayoutStyle::new().width(48.0).height(48.0),
        move || source.get(),
        || "Avatar".into(),
        ObjectFit::Contain,
    ));
    assert!(drawn_image(&tree).is_none());
    assert_eq!(
        stand_in_fill(&tree),
        Some(LOADING),
        "the theme's loading placeholder stands in"
    );
    assert!(texts(&tree).is_empty(), "nothing is said while it loads");

    source.set(ImageSource::Ready(pixels(10, 10)));
    settle(&tree);
    let drawn = drawn_image(&tree).expect("the picture replaces its stand-in");
    assert_eq!((drawn.width, drawn.height), (48.0, 48.0));
}

#[test]
fn an_image_nothing_places_takes_the_size_of_the_picture_that_arrives() {
    fresh();
    let source = signal(ImageSource::Loading);
    let tree = mounted(image(
        LayoutStyle::new(),
        move || source.get(),
        || "Avatar".into(),
        ObjectFit::Contain,
    ));
    assert!(drawn_image(&tree).is_none());

    source.set(ImageSource::Ready(pixels(40, 20)));
    settle(&tree);
    let drawn = drawn_image(&tree).expect("the picture replaces its stand-in");
    assert_eq!((drawn.width, drawn.height), (40.0, 20.0));
}

#[test]
fn a_picture_that_could_not_be_had_shows_its_words_instead() {
    fresh();
    let tree = mounted(image(
        LayoutStyle::new().width(160.0).height(90.0),
        || ImageSource::Failed,
        || "Chart of sales".into(),
        ObjectFit::Contain,
    ));
    assert!(drawn_image(&tree).is_none());
    assert!(texts(&tree).contains(&"Chart of sales".to_string()));
    let named: Vec<String> = read(&tree).into_iter().map(|node| node.name).collect();
    assert_eq!(
        named
            .iter()
            .filter(|name| *name == "Chart of sales")
            .count(),
        1,
        "a reader hears the words once: {named:?}"
    );
}

#[test]
fn the_stand_in_takes_the_picture_s_corner() {
    fresh();
    let tree = mounted(
        image(
            LayoutStyle::new().width(32.0).height(32.0),
            || ImageSource::Loading,
            || "Cover".into(),
            ObjectFit::Contain,
        )
        .radius(BorderRadius::all(6.0)),
    );
    let radius = tree.commands().iter().find_map(|command| match command {
        DrawCommand::Rect { style, .. } => Some(style.radius),
        _ => None,
    });
    assert_eq!(radius.map(|r| r.top_left), Some(6.0));
}
