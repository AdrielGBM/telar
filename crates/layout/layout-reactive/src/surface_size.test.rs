use std::cell::Cell;
use std::rc::Rc;

use reactive_core::effect;

use super::*;

fn runs_of(read: impl Fn() + 'static) -> Rc<Cell<u32>> {
    let runs = Rc::new(Cell::new(0));
    let counted = runs.clone();
    effect(move || {
        read();
        counted.set(counted.get() + 1);
    });
    runs
}

#[test]
fn a_surface_is_at_one_device_pixel_per_unit_until_told_otherwise() {
    assert_eq!(use_surface_scale_factor(), 1.0);
    let runs = runs_of(|| {
        use_surface_scale_factor();
    });
    set_surface_scale_factor(2.0);
    assert_eq!(use_surface_scale_factor(), 2.0);
    set_surface_scale_factor(2.0);
    assert_eq!(runs.get(), 2, "the same factor again wakes nobody");
}

#[test]
fn a_resize_is_read_back_at_once() {
    set_surface_size(Size::new(320.0, 480.0));
    assert_eq!(peek_surface_size(), Size::new(320.0, 480.0));
}

#[test]
fn a_width_reader_sleeps_through_a_height_change() {
    set_surface_size(Size::new(320.0, 480.0));
    let width_runs = runs_of(|| {
        use_surface_width();
    });
    let size_runs = runs_of(|| {
        use_surface_size();
    });
    set_surface_size(Size::new(320.0, 400.0));
    assert_eq!(width_runs.get(), 1, "only the height moved");
    assert_eq!(size_runs.get(), 2);
    set_surface_size(Size::new(360.0, 400.0));
    assert_eq!(width_runs.get(), 2);
}

#[test]
fn the_same_size_again_wakes_nobody() {
    set_surface_size(Size::new(100.0, 100.0));
    let runs = runs_of(|| {
        use_surface_size();
    });
    set_surface_size(Size::new(100.0, 100.0));
    assert_eq!(runs.get(), 1);
}

#[test]
fn both_sides_moving_is_one_notification() {
    set_surface_size(Size::new(100.0, 100.0));
    let runs = runs_of(|| {
        use_surface_size();
    });
    set_surface_size(Size::new(200.0, 300.0));
    assert_eq!(runs.get(), 2);
}

#[test]
fn each_surface_keeps_its_own_size() {
    let first = SurfaceSizeContext::new();
    let second = SurfaceSizeContext::new();
    first.with_entered(|| {
        set_surface_size(Size::new(800.0, 600.0));
    });
    second.with_entered(|| {
        set_surface_size(Size::new(80.0, 24.0));
    });
    first.with_entered(|| {
        assert_eq!(peek_surface_size(), Size::new(800.0, 600.0));
    })
}

#[test]
fn the_laid_out_size_moves_with_the_pass_that_answers_a_resize() {
    crate::reset_layout_runtime();
    set_surface_size(Size::new(320.0, 480.0));
    let (root, _) = crate::new_leaf(layout_core::LayoutStyle::new()).unwrap();
    let lay_out = || {
        crate::compute_layout(
            root,
            layout_core::AvailableSpace::Definite(320.0),
            layout_core::AvailableSpace::Definite(480.0),
        )
        .unwrap();
    };
    lay_out();
    assert_eq!(use_laid_out_surface_size(), Size::new(320.0, 480.0));

    set_surface_size(Size::new(320.0, 400.0));
    assert_eq!(
        use_laid_out_surface_size(),
        Size::new(320.0, 480.0),
        "the rects have not moved yet"
    );
    lay_out();
    assert_eq!(use_laid_out_surface_size(), Size::new(320.0, 400.0));
}
