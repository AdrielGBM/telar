use super::*;
use geometry_core::NON_TEXT_CONTRAST;
use preferences_core::ColorScheme;
use theme_core::{ThemeTokens, register_mode, set_mode, set_mode_scheme, set_theme};

#[derive(Clone)]
struct Defaults;

impl ThemeTokens for Defaults {}

fn in_mode(scheme: ColorScheme) {
    let id = format!("{scheme:?}");
    let id = register_mode(id, || {});
    set_mode_scheme(&id, scheme);
    set_mode(&id);
}

fn better_band(ring: FocusRing, against: Color) -> f32 {
    ring.band
        .contrast_ratio(against)
        .max(ring.hairline.contrast_ratio(against))
}

/// A filled control is most often filled with the accent, so the default ring has to show on the accent and on the surface around it alike.
#[test]
fn the_default_ring_stands_out_from_the_accent_fill_and_the_surface_in_either_mode() {
    set_theme(Defaults);
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        in_mode(scheme);
        let tokens = use_theme_tokens();
        let ring = focus_ring();
        for (what, against) in [("accent", tokens.primary()), ("surface", tokens.surface())] {
            let ratio = better_band(ring, against);
            assert!(
                ratio >= NON_TEXT_CONTRAST,
                "{scheme:?}: the better band is {ratio:.2}:1 against the {what}"
            );
        }
    }
}

#[test]
fn the_ring_drawn_over_content_is_the_band_and_the_hairline_inside_it() {
    let ring = FocusRing {
        band: Color::rgba(0.1, 0.2, 0.9, 1.0),
        hairline: Color::WHITE,
        width: 2.0,
    };
    let on = Rect::new(0.0, 0.0, 80.0, 30.0);
    let borders: Vec<Option<Border>> = ring
        .nodes(on, on, BorderRadius::zero(), 0.0)
        .into_iter()
        .map(|node| match node {
            RenderNode::Primitive(renderer_core::DrawCommand::Rect { style, .. }) => style.border,
            _ => None,
        })
        .collect();
    assert_eq!(
        borders,
        [
            Some(Border::uniform(ring.band, 2.0).as_focus_ring()),
            Some(Border::uniform(Color::WHITE, 1.0).as_focus_ring()),
        ]
    );
}

fn hairline_placed_on(ring: FocusRing, fill: Color) -> Color {
    let (_, inside) = ring.place(
        Rect::new(0.0, 0.0, 80.0, 30.0),
        BorderRadius::zero(),
        0.0,
        Some(&Paint::Solid(fill)),
        |band| band,
    );
    inside
        .into_iter()
        .find_map(|node| match node {
            RenderNode::Primitive(renderer_core::DrawCommand::Rect { style, .. }) => {
                style.border.and_then(|border| match border.paint {
                    Paint::Solid(color) => Some(color),
                    _ => None,
                })
            }
            _ => None,
        })
        .expect("the hairline is drawn inside the band")
}

/// An opaque fill close to both the band and the theme's hairline, as a custom color can be, still has a ring that shows: the hairline turns black or white against it, while a fill the theme's ring already shows on keeps the theme's hairline.
#[test]
fn the_ring_shows_on_any_opaque_fill() {
    set_theme(Defaults);
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        in_mode(scheme);
        let tokens = use_theme_tokens();
        let ring = focus_ring();
        for fill in [
            Color::rgb(0.49, 0.23, 0.93),
            Color::rgb(0.3, 0.3, 0.5),
            tokens.surface(),
            tokens.primary(),
        ] {
            let hairline = hairline_placed_on(ring, fill);
            let ratio = ring
                .band
                .contrast_ratio(fill)
                .max(hairline.contrast_ratio(fill));
            assert!(
                ratio >= NON_TEXT_CONTRAST,
                "{scheme:?}: the ring is {ratio:.2}:1 at best against {fill:?}"
            );
        }
        assert_eq!(hairline_placed_on(ring, tokens.primary()), ring.hairline);
        assert_eq!(hairline_placed_on(ring, tokens.surface()), ring.hairline);
    }
}
