use super::*;
use crate::style::AlignItems;

/// A word 60 by 20 that centers what it draws in the height it is given, as a text does.
fn word(engine: &mut LayoutEngine, style: LayoutStyle) -> NodeId {
    engine
        .new_measured_leaf(
            style.centers_in_its_height(),
            Box::new(|_: MeasureInput| (60.0, 20.0).into()),
        )
        .unwrap()
}

/// Where `word` stands in `around`, laid out 300 by 100: its x, y, width and height.
fn placed(engine: &mut LayoutEngine, around: NodeId, word: NodeId) -> (f32, f32, f32, f32) {
    engine
        .compute_layout(
            around,
            AvailableSpace::Definite(300.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();
    let rect = engine.layout(word).unwrap();
    (rect.x, rect.y, rect.width, rect.height)
}

fn sized(style: LayoutStyle) -> LayoutStyle {
    style.width(300.0).height(100.0)
}

fn align_self(engine: &LayoutEngine, node: NodeId) -> Option<String> {
    let css = engine
        .declared_css(node, engine.surface_size(), engine.grid())
        .unwrap();
    css.as_str()
        .split(';')
        .find_map(|declaration| declaration.strip_prefix("align-self:"))
        .map(str::to_owned)
}

#[test]
fn a_word_stands_across_a_column_where_the_column_aligns_it() {
    for (align, stands) in [
        (AlignItems::START, (0.0, 0.0, 60.0, 20.0)),
        (AlignItems::CENTER, (120.0, 0.0, 60.0, 20.0)),
        (AlignItems::END, (240.0, 0.0, 60.0, 20.0)),
        (AlignItems::STRETCH, (0.0, 0.0, 300.0, 20.0)),
    ] {
        let mut engine = LayoutEngine::new();
        let word = word(&mut engine, LayoutStyle::new());
        let column = engine
            .new_container(sized(LayoutStyle::column()).align(align), &[word])
            .unwrap();
        assert_eq!(placed(&mut engine, column, word), stands, "{align:?}");
        assert_eq!(align_self(&engine, word), None);
    }
}

#[test]
fn a_row_that_centers_a_word_gives_it_its_whole_height_to_center_itself_in() {
    for (align, stands) in [
        (AlignItems::START, (0.0, 0.0, 60.0, 20.0)),
        (AlignItems::CENTER, (0.0, 0.0, 60.0, 100.0)),
        (AlignItems::END, (0.0, 80.0, 60.0, 20.0)),
        (AlignItems::STRETCH, (0.0, 0.0, 60.0, 100.0)),
    ] {
        let mut engine = LayoutEngine::new();
        let word = word(&mut engine, LayoutStyle::new());
        let row = engine
            .new_container(sized(LayoutStyle::row()).align(align), &[word])
            .unwrap();
        assert_eq!(placed(&mut engine, row, word), stands, "{align:?}");
    }
}

#[test]
fn a_word_that_says_where_it_stands_keeps_it_in_a_row_that_centers() {
    let mut engine = LayoutEngine::new();
    let word = word(
        &mut engine,
        LayoutStyle::new().align_self(AlignItems::CENTER),
    );
    let row = engine
        .new_container(sized(LayoutStyle::row()).align(AlignItems::CENTER), &[word])
        .unwrap();
    assert_eq!(placed(&mut engine, row, word), (0.0, 40.0, 60.0, 20.0));
}

#[test]
fn a_word_follows_the_box_around_it_as_that_changes_how_it_aligns() {
    let mut engine = LayoutEngine::new();
    let word = word(&mut engine, LayoutStyle::new());
    let around = engine
        .new_container(sized(LayoutStyle::row()).align(AlignItems::CENTER), &[word])
        .unwrap();
    assert_eq!(placed(&mut engine, around, word), (0.0, 0.0, 60.0, 100.0));
    assert_eq!(align_self(&engine, word).as_deref(), Some("stretch"));

    engine
        .set_style(
            around,
            sized(LayoutStyle::column()).align(AlignItems::CENTER),
        )
        .unwrap();
    assert_eq!(placed(&mut engine, around, word), (120.0, 0.0, 60.0, 20.0));
    assert_eq!(align_self(&engine, word), None);
}

#[test]
fn a_word_moved_out_of_a_row_that_centers_stands_where_the_next_box_aligns_it() {
    let mut engine = LayoutEngine::new();
    let word = word(&mut engine, LayoutStyle::new());
    let row = engine
        .new_container(sized(LayoutStyle::row()).align(AlignItems::CENTER), &[word])
        .unwrap();
    let column = engine
        .new_container(sized(LayoutStyle::column()).align(AlignItems::CENTER), &[])
        .unwrap();
    engine.set_children(row, &[]).unwrap();
    engine.set_children(column, &[word]).unwrap();
    assert_eq!(placed(&mut engine, column, word), (120.0, 0.0, 60.0, 20.0));
    assert_eq!(align_self(&engine, word), None);
}
