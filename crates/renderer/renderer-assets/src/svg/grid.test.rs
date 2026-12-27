use geometry_core::ObjectFit;

use super::super::{ArtworkStroke, SvgData};
use super::*;

const SIZES: [f32; 4] = [12.0, 14.0, 16.0, 20.0];
const DENSITIES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

fn artwork(paths: &str) -> SvgData {
    SvgData::from_str(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><g fill="none" stroke="#000" stroke-width="2" stroke-linecap="round">{paths}</g></svg>"##
    ))
    .unwrap()
}

/// Every corner `paths` draws and the width of its strokes, in the device's pixels, fitted in a box `side` long.
fn drawn(paths: &str, side: f32, density: f32, places: bool) -> (Vec<Point>, f32) {
    let stroke = ArtworkStroke {
        grid: Some(PixelGrid { density, places }),
        ..ArtworkStroke::default()
    };
    let commands = artwork(paths).commands_for(side, side, None, stroke, ObjectFit::Contain);
    let mut corners = Vec::new();
    let mut width = 0.0;
    for command in commands.iter() {
        let DrawCommand::Path { data, style } = command else {
            panic!("{command:?}");
        };
        width = style.stroke.unwrap().width * density;
        corners.extend(data.verbs().iter().filter_map(|verb| match *verb {
            PathVerb::MoveTo(p) | PathVerb::LineTo(p) => Some(p),
            PathVerb::QuadTo { to, .. } | PathVerb::CubicTo { to, .. } => Some(to),
            PathVerb::Close => None,
        }));
    }
    let corners = corners
        .into_iter()
        .map(|p| Point::new(p.x * density, p.y * density))
        .collect();
    (corners, width)
}

fn is_whole(at: f32) -> bool {
    (at - at.round()).abs() < 0.01
}

#[test]
fn a_stroke_is_a_whole_number_of_pixels_wide_and_never_less_than_one() {
    for side in SIZES {
        for density in DENSITIES {
            let (_, width) = drawn(r#"<path d="M5 12h14"/>"#, side, density, true);
            assert!(
                is_whole(width) && width >= 1.0,
                "{width} at {side} x{density}"
            );
        }
    }
    assert_eq!(drawn(r#"<path d="M5 12h14"/>"#, 16.0, 1.0, true).1, 1.0);
    assert_eq!(drawn(r#"<path d="M5 12h14"/>"#, 16.0, 2.0, true).1, 3.0);
}

#[test]
fn level_and_upright_strokes_cover_whole_pixels() {
    for side in SIZES {
        for density in DENSITIES {
            let (corners, width) = drawn(
                r#"<path d="M3 3h18v18h-18z"/><path d="M9 3v18"/><path d="M5 12h14"/>"#,
                side,
                density,
                true,
            );
            for corner in &corners[..4] {
                assert!(
                    is_whole(corner.x - width / 2.0) && is_whole(corner.y - width / 2.0),
                    "{corner:?} at {side} x{density}, {width} wide"
                );
            }
            assert!(is_whole(corners[5].x - width / 2.0), "{:?}", corners[5]);
        }
    }
}

#[test]
fn what_mirrors_across_the_middle_still_does() {
    for side in SIZES {
        for density in DENSITIES {
            let (forward, _) = drawn(r#"<path d="M5 5v14h6"/>"#, side, density, true);
            let (back, _) = drawn(r#"<path d="M19 5v14h-6"/>"#, side, density, true);
            let middle = drawn(r#"<path d="M12 5v14"/>"#, side, density, true).0[0].x;
            for (a, b) in forward.iter().zip(&back) {
                assert!((a.x - middle + b.x - middle).abs() < 0.01, "{a:?} {b:?}");
                assert_eq!(a.y, b.y);
            }
        }
    }
}

#[test]
fn a_mark_of_diagonal_strokes_runs_from_pixel_to_pixel() {
    let check = r#"<path d="M20 6L9 17l-5-5"/>"#;
    let caret = r#"<path d="m6 9l6 6l6-6"/>"#;
    for (paths, falling, rising) in [(check, 1, 0), (caret, 0, 1)] {
        for side in SIZES {
            for density in DENSITIES {
                let (corners, _) = drawn(paths, side, density, true);
                let (falls, rises) = (corners[falling], corners[rising]);
                assert!(
                    is_whole(falls.x - falls.y) && is_whole(rises.x + rises.y),
                    "{corners:?} at {side} x{density}"
                );
            }
        }
    }
    let (caret, _) = drawn(caret, 12.0, 1.0, true);
    assert!(
        is_whole(caret[1].x - 0.5) && is_whole(caret[1].y - 0.5),
        "its point fills one pixel: {caret:?}"
    );
}

#[test]
fn artwork_that_turns_keeps_its_place_and_takes_a_whole_width() {
    let round = r#"<path d="M21 12a9 9 0 1 1-6.219-8.56"/>"#;
    let (corners, width) = drawn(round, 16.0, 1.0, false);
    assert_eq!(width, 1.0);
    assert!((corners[0].x - 14.0).abs() < 0.01 && (corners[0].y - 8.0).abs() < 0.01);
}
