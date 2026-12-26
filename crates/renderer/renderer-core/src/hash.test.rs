use std::sync::Arc;

use geometry_core::Rect;

use super::*;
use crate::{Color, Declared, Span, TextStyle};

fn text_on(fill: Option<Color>) -> u64 {
    hash_draw_commands(&[DrawCommand::Text {
        text: "found".into(),
        spans: Some(vec![Span::new(0..5, Declared::default()).with_fill(fill)].into()),
        rect: Rect::new(0.0, 0.0, 50.0, 20.0),
        style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
    }])
}

#[test]
fn a_text_whose_run_changes_its_ground_is_another_text_to_draw() {
    let grounds = [None, Some(Color::BLACK), Some(Color::WHITE)].map(text_on);
    assert!(grounds[0] != grounds[1] && grounds[1] != grounds[2] && grounds[0] != grounds[2]);
}
