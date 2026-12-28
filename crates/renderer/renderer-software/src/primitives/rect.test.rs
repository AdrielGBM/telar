use super::*;

/// Both branches of [`build_rect_path`] must refuse a box with no area, and neither used to.
///
/// The square branch looks as though it is covered, which is the trap: `tiny_skia::Rect::from_xywh` rejects a *negative* side, not a zero one, so a flat rect passes it and reaches `push_rect` intact. The rounded branch clamps its radii to zero and draws a bare line. Both hand tiny_skia something it declines to fill and warns about, once per frame, for as long as the box stays flat.
#[test]
fn a_box_with_no_area_has_no_path_whatever_its_corners_are() {
    let flat = Rect {
        x: 4.0,
        y: 8.0,
        width: 120.0,
        height: 0.0,
    };
    let thin = Rect {
        width: 0.0,
        height: 120.0,
        ..flat
    };
    for rect in [flat, thin] {
        for radius in [BorderRadius::zero(), BorderRadius::all(8.0)] {
            assert!(
                build_rect_path(rect, radius).is_none(),
                "{rect:?} with {radius:?} still built a path"
            );
        }
    }
}

/// The guard is on the area alone, so a box that has one keeps its rounded path.
#[test]
fn a_box_with_area_still_rounds() {
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 64.0,
        height: 64.0,
    };
    assert!(
        build_rect_path(rect, BorderRadius::all(8.0)).is_some(),
        "a box with area and a radius rounds"
    );
}

#[test]
fn a_rounded_box_drawn_in_part_is_the_one_drawn_whole() {
    const ONE_SAMPLE: u8 = 16;
    const WHOLE: usize = 64;
    const PART: usize = 16;
    let covered = |rect: Rect, side: usize| {
        let path = build_rect_path(rect, BorderRadius::all(7.0)).expect("the box has an area");
        let mut mask = tiny_skia::Mask::new(side as u32, side as u32).expect("a mask");
        mask.fill_path(
            &path,
            tiny_skia::FillRule::Winding,
            true,
            tiny_skia::Transform::identity(),
        );
        mask
    };
    for step in 0..20 {
        let at = 8.0 + step as f32 / 20.0;
        let whole = covered(Rect::new(at, at, 40.0, 40.0), WHOLE);
        for (left, top) in (6..20).flat_map(|left| (6..20).map(move |top| (left, top))) {
            let cut = Rect::new(at - left as f32, at - top as f32, 40.0, 40.0);
            let part = covered(cut, PART);
            for (x, y) in (0..PART).flat_map(|x| (0..PART).map(move |y| (x, y))) {
                let shown = part.data()[y * PART + x];
                let expected = whole.data()[(y + top) * WHOLE + x + left];
                assert!(
                    shown.abs_diff(expected) <= ONE_SAMPLE,
                    "{shown} for {expected} at {x},{y} of the part from {left},{top}"
                );
            }
        }
    }
}
