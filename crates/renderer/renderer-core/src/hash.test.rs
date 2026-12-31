use std::sync::Arc;

use geometry_core::{Point, Rect};

use super::*;
use crate::{Color, Declared, InlineBox, PathData, PathStyle, ShapeStyle, Span, TextStyle};

fn text_with(span: Span) -> u64 {
    hash_draw_commands(&[DrawCommand::Text {
        text: "found".into(),
        spans: Some(vec![span].into()),
        rect: Rect::new(0.0, 0.0, 50.0, 20.0),
        style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
    }])
}

fn text_on(fill: Option<Color>) -> u64 {
    text_with(Span::new(0..5, Declared::default()).with_fill(fill))
}

#[test]
fn a_text_whose_run_changes_its_ground_is_another_text_to_draw() {
    let grounds = [None, Some(Color::BLACK), Some(Color::WHITE)].map(text_on);
    assert!(grounds[0] != grounds[1] && grounds[1] != grounds[2] && grounds[0] != grounds[2]);
}

#[test]
fn a_text_whose_box_among_the_words_changes_is_another_text_to_draw() {
    let holding = |width| {
        text_with(Span {
            inline: Some(InlineBox::new(width, 10.0, 10.0)),
            ..Span::new(0..5, Declared::default())
        })
    };
    assert_ne!(holding(10.0), holding(20.0));
}

#[test]
fn a_path_is_told_from_another_by_its_shape_and_not_by_where_it_is_kept() {
    let line_to = |x| {
        let path = PathData::new()
            .move_to(Point::new(0.0, 0.0))
            .line_to(Point::new(x, 10.0));
        hash_draw_commands(&[DrawCommand::Path {
            data: Arc::new(path),
            style: Arc::new(PathStyle::default().with_fill(Color::BLACK)),
        }])
    };
    assert_ne!(line_to(10.0), line_to(20.0));
    assert_eq!(line_to(10.0), line_to(10.0));
}
