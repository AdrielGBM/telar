use super::*;
use crate::style::{AlignItems, JustifyContent};

/// What `made` is refused for, or `None` where the engine takes the style.
fn idle<T>(made: Result<T, LayoutError>) -> Option<&'static str> {
    match made {
        Ok(_) => None,
        Err(LayoutError::Idle { declared, .. }) => Some(declared),
        Err(error) => panic!("{error}"),
    }
}

fn paddings() -> [LayoutStyle; 5] {
    [
        LayoutStyle::new().pad(4.0),
        LayoutStyle::new().pad_x(4.0),
        LayoutStyle::new().pad_bottom(4.0),
        LayoutStyle::new().pad_start(4.0),
        LayoutStyle::new().pad_end(4.0),
    ]
}

/// What places the boxes a box holds, on a style that never says they are laid out in a line or a grid.
fn placements() -> [(&'static str, LayoutStyle); 5] {
    [
        ("gap", LayoutStyle::new().gap(4.0)),
        ("gap", LayoutStyle::new().gap_y(4.0)),
        ("align", LayoutStyle::new().align(AlignItems::CENTER)),
        ("justify", LayoutStyle::new().justify(JustifyContent::END)),
        ("wrap", LayoutStyle::new().wrap()),
    ]
}

#[test]
fn a_leaf_refuses_padding_and_what_places_boxes() {
    let mut engine = LayoutEngine::new();
    let measured = |engine: &mut LayoutEngine, style| {
        engine.new_measured_leaf(style, Box::new(|_| (10.0, 10.0).into()))
    };
    for style in paddings() {
        assert_eq!(idle(engine.new_leaf(style.clone())), Some("pad"));
        assert_eq!(idle(measured(&mut engine, style)), Some("pad"));
    }
    for (declared, style) in placements() {
        assert_eq!(idle(engine.new_leaf(style.clone())), Some(declared));
        assert_eq!(idle(measured(&mut engine, style)), Some(declared));
    }
    assert_eq!(idle(engine.new_leaf(LayoutStyle::row())), Some("display"));
}

#[test]
fn a_scroll_takes_padding_and_refuses_what_places_boxes() {
    let mut engine = LayoutEngine::new();
    for style in paddings() {
        assert_eq!(idle(engine.new_scroll(style)), None);
    }
    for (declared, style) in placements() {
        assert_eq!(idle(engine.new_scroll(style)), Some(declared));
    }
    assert_eq!(
        idle(engine.new_scroll(LayoutStyle::column().gap(4.0))),
        Some("display")
    );
}

#[test]
fn a_box_refuses_what_places_boxes_until_it_lays_them_out_in_a_line_or_a_grid() {
    let mut engine = LayoutEngine::new();
    for style in paddings() {
        assert_eq!(idle(engine.new_container(style, &[])), None);
    }
    for (declared, style) in placements() {
        assert_eq!(
            idle(engine.new_container(style.clone(), &[])),
            Some(declared)
        );
        for arranged in [
            style.clone().flex_row(),
            style.clone().flex_column(),
            style.display_grid(),
        ] {
            assert_eq!(idle(engine.new_container(arranged, &[])), None);
        }
    }
}

#[test]
fn a_refused_restyle_leaves_the_node_with_the_style_it_had() {
    let mut engine = LayoutEngine::new();
    let leaf = engine.new_leaf(LayoutStyle::new().width(40.0)).unwrap();
    assert_eq!(
        idle(engine.set_style(leaf, LayoutStyle::new().width(50.0).pad(4.0))),
        Some("pad")
    );
    assert_eq!(engine.declared_style(leaf).unwrap().width_px(), Some(40.0));
}

#[test]
fn only_a_scroll_container_is_given_something_to_scroll() {
    let mut engine = LayoutEngine::new();
    let content = engine.new_leaf(LayoutStyle::new()).unwrap();
    let plain = engine.new_container(LayoutStyle::new(), &[]).unwrap();
    assert!(engine.set_scroll_content(plain, content).is_err());
    assert!(!engine.is_scroll_content(content));
}
