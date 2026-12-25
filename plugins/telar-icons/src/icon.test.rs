use telar::{
    AvailableSpace, ComponentList, Declared, DrawCommand, NodeId, Paint, Rect, Role,
    compute_layout, declare, layout_signal, new_container, reset_layout_runtime,
};
use telar_dynamic::{AssetDecoder, SvgDecoder};

use super::*;

const MONOTONE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="currentColor" d="M3 11L12 3l9 8v10H3z"/></svg>"#;
const PALETTE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><rect width="12" height="24" fill="#ff0000"/><rect x="12" width="12" height="24" fill="#0000ff"/></svg>"##;
const BRAND: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#1877f2"/></svg>"##;

fn svg(source: &str) -> Arc<SvgData> {
    SvgDecoder.decode(source.as_bytes()).unwrap()
}

fn baked(source: &str) -> IconName {
    IconName::from(("demo:glyph", svg(source), true))
}

fn baked_in_palette(source: &str) -> IconName {
    IconName::from(("demo:glyph", svg(source), false))
}

/// `item` laid out in a row that declares `ink` as its text color, with the icon's own box tracked.
struct Laid {
    tree: ComponentList,
    rect: Rect,
}

fn lay_out(item: Box<dyn LayoutItem>, ink: Color) -> Laid {
    let rect = layout_signal(item.layout_node()).unwrap();
    let root: NodeId = new_container(
        LayoutStyle::new().flex_row().width(200.0).height(100.0),
        &[item.layout_node()],
    )
    .unwrap();
    declare(
        root,
        Declared {
            color: Some(Paint::Solid(ink)),
            ..Declared::default()
        },
    );
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    Laid {
        rect: rect.get(),
        tree: ComponentList::new(item),
    }
}

fn path_fills(commands: &[DrawCommand]) -> Vec<Paint> {
    commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Path { style, .. } => style.fill,
            _ => None,
        })
        .collect()
}

#[test]
fn a_baked_icon_draws_its_path_in_the_text_color_around_it() {
    reset_layout_runtime();
    let item = icon(
        IconProps::props()
            .name(baked(MONOTONE))
            .icon_size(24.0)
            .build(),
    )
    .unwrap();
    let laid = lay_out(item, Color::RED);
    assert_eq!(
        path_fills(&laid.tree.commands()),
        vec![Paint::Solid(Color::RED)]
    );
    assert_eq!((laid.rect.width, laid.rect.height), (24.0, 24.0));
}

#[test]
fn a_color_given_wins_over_the_text_color() {
    reset_layout_runtime();
    let item = icon(
        IconProps::props()
            .name(baked(MONOTONE))
            .color(Color::BLUE)
            .build(),
    )
    .unwrap();
    let laid = lay_out(item, Color::RED);
    assert_eq!(
        path_fills(&laid.tree.commands()),
        vec![Paint::Solid(Color::BLUE)]
    );
}

#[test]
fn a_multicolor_icon_keeps_its_colors() {
    reset_layout_runtime();
    let item = icon(IconProps::props().name(baked_in_palette(PALETTE)).build()).unwrap();
    let fills = path_fills(&lay_out(item, Color::GREEN).tree.commands());
    assert_eq!(fills.len(), 2, "{fills:?}");
    assert!(!fills.contains(&Paint::Solid(Color::GREEN)), "{fills:?}");
}

#[test]
fn an_unset_size_is_the_themes_icon_size() {
    reset_layout_runtime();
    let item = icon(IconProps::props().name(baked(MONOTONE)).build()).unwrap();
    let expected = use_theme_tokens().icon_size();
    let rect = lay_out(item, Color::RED).rect;
    assert_eq!((rect.width, rect.height), (expected, expected));
}

#[test]
fn an_icon_the_call_does_not_name_is_decoration() {
    reset_layout_runtime();
    let decorative = icon(IconProps::props().name(baked(MONOTONE)).build()).unwrap();
    let laid = lay_out(decorative, Color::RED);
    assert!(telar::inspect::snapshot(&laid.tree.commands()).is_empty());
}

#[test]
fn an_icon_the_call_names_is_a_drawing_with_that_name() {
    reset_layout_runtime();
    let named = icon(IconProps::props().name(baked(MONOTONE)).build())
        .unwrap()
        .a11y_label(|| "Home");
    let laid = lay_out(named, Color::RED);
    let nodes = telar::inspect::snapshot(&laid.tree.commands());
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    assert_eq!(nodes[0].name, "Home");
    assert_eq!(nodes[0].role, Role::Drawing);
}

#[test]
fn an_icon_whose_name_empties_is_decoration_again() {
    reset_layout_runtime();
    let name = telar::signal(String::from("Home"));
    let item = icon(IconProps::props().name(baked(MONOTONE)).build())
        .unwrap()
        .a11y_label(move || name.get());
    let laid = lay_out(item, Color::RED);
    assert_eq!(telar::inspect::snapshot(&laid.tree.commands()).len(), 1);

    name.set(String::new());
    assert!(telar::inspect::snapshot(&laid.tree.commands()).is_empty());
}

#[test]
fn an_id_nothing_resolves_keeps_its_box_and_draws_nothing() {
    reset_layout_runtime();
    let item = icon(
        IconProps::props()
            .name("demo:unbaked")
            .icon_size(20.0)
            .build(),
    )
    .unwrap();
    let laid = lay_out(item, Color::RED);
    assert!(path_fills(&laid.tree.commands()).is_empty());
    assert_eq!((laid.rect.width, laid.rect.height), (20.0, 20.0));
}

fn brand_blue() -> Color {
    Color::from_hex("#1877f2").unwrap()
}

#[test]
fn a_one_color_logo_of_a_palette_set_keeps_its_color() {
    reset_layout_runtime();
    let item = icon(
        IconProps::props()
            .name(baked_in_palette(BRAND))
            .icon_size(24.0)
            .build(),
    )
    .unwrap();
    let fills = path_fills(&lay_out(item, Color::RED).tree.commands());
    assert_eq!(fills.len(), 1, "{fills:?}");
    let Paint::Solid(fill) = fills[0] else {
        panic!("{fills:?}");
    };
    assert_ne!(fill, Color::RED, "{fills:?}");
    assert!((fill.b - brand_blue().b).abs() < 0.01, "{fills:?}");
}

#[test]
fn a_monochrome_icon_is_tinted_whatever_color_it_is_drawn_in() {
    reset_layout_runtime();
    let item = icon(
        IconProps::props()
            .name(baked(BRAND))
            .icon_size(24.0)
            .build(),
    )
    .unwrap();
    assert_eq!(
        path_fills(&lay_out(item, Color::RED).tree.commands()),
        vec![Paint::Solid(Color::RED)]
    );
}

#[test]
fn a_color_given_tints_even_a_palette_icon() {
    reset_layout_runtime();
    let item = icon(
        IconProps::props()
            .name(baked_in_palette(PALETTE))
            .color(Color::BLUE)
            .build(),
    )
    .unwrap();
    let fills = path_fills(&lay_out(item, Color::RED).tree.commands());
    assert_eq!(fills.len(), 2, "{fills:?}");
    assert!(
        fills.iter().all(|fill| *fill == Paint::Solid(Color::BLUE)),
        "{fills:?}"
    );
}

#[test]
fn the_artwork_of_a_baked_id_is_what_the_bake_stored() {
    let stored = svg(MONOTONE);
    let name = IconName::from(("demo:glyph", Arc::clone(&stored), true));
    let found = artwork(&name).expect("a baked id always has its artwork");
    assert!(Arc::ptr_eq(&found, &stored));
}

#[test]
fn an_id_nothing_resolves_has_no_artwork() {
    assert!(artwork(&IconName::from("demo:unbaked")).is_none());
}
