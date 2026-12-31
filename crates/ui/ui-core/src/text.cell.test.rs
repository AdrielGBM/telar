use crate::Lines;
use crate::{
    ComponentList, Container, Input, LayoutItem, StyledContainer, Text, WindowRoot, box_item,
};
use geometry_core::CellSize;
use geometry_core::{LayoutGrid, Rect, Size};
use layout_core::{AlignItems, LayoutStyle};
use platform_core::{Event, SurfaceConventions};
use renderer_core::{Color, DrawCommand, RectStyle, TextAlign, TextMetrics, TextStyle};
use renderer_tui::CellMetrics;

const ROW: f32 = 16.0;

fn lines(tree: &ComponentList) -> Vec<Rect> {
    drawn_where(tree, |command| match command {
        DrawCommand::Text { rect, .. } => Some(*rect),
        _ => None,
    })
}

fn boxes(tree: &ComponentList) -> Vec<Rect> {
    drawn_where(tree, |command| match command {
        DrawCommand::Rect { rect, .. } => Some(*rect),
        _ => None,
    })
}

fn drawn_where(tree: &ComponentList, rect: impl Fn(&DrawCommand) -> Option<Rect>) -> Vec<Rect> {
    let mut found = Vec::new();
    renderer_core::for_each_with_matrix(&tree.commands(), |command, matrix| {
        found.extend(rect(command).map(|rect| Rect {
            x: matrix.e + rect.x,
            y: matrix.f + rect.y,
            ..rect
        }));
    });
    found
}

/// A box of one cell filled with a color, as an icon beside words is.
fn icon() -> StyledContainer {
    on_cells();
    let one_cell = LayoutStyle::new().width(8.0).height(ROW).shrink(0.0);
    StyledContainer::new(one_cell, |_| RectStyle::filled(Color::WHITE, 0.0), vec![]).unwrap()
}

fn on_cells() {
    crate::init_surface_text_metrics(std::sync::Arc::new(CellMetrics::new(CellSize::default())));
    crate::set_surface_conventions(SurfaceConventions {
        grid: LayoutGrid::new(8.0, ROW).expect("a positive, finite step"),
        ..SurfaceConventions::default()
    });
}

fn label(content: &'static str, layout: LayoutStyle) -> Text {
    on_cells();
    Text::new(
        move || content.to_string(),
        layout,
        || TextStyle::new(14.0, Color::WHITE),
    )
    .unwrap()
}

fn drawn(width: f32, height: f32, root: Box<dyn LayoutItem>) -> ComponentList {
    on_cells();
    crate::set_surface_size(Size::new(width, height));
    let mut tree = ComponentList::new(WindowRoot::new(root));
    tree.on_event(&Event::WindowResized {
        width: width as u32,
        height: height as u32,
    });
    tree
}

#[test]
fn a_stretched_line_is_centered_in_a_taller_box_by_whole_rows() {
    let text = label("Setup", LayoutStyle::new().width(160.0).height(80.0));
    let tree = drawn(160.0, 80.0, box_item(text));
    let tops: Vec<f32> = lines(&tree).iter().map(|line| line.y).collect();
    assert_eq!(tops, vec![32.0]);
}

#[test]
fn a_row_of_labels_shares_one_row_whatever_letters_they_have() {
    let labels = ["Setup", "Simulation", "HOME", "xo", "gyp"]
        .into_iter()
        .map(|content| box_item(label(content, LayoutStyle::new())))
        .collect();
    let row = Container::new(
        LayoutStyle::new()
            .flex_row()
            .gap(8.0)
            .width(480.0)
            .height(48.0),
        labels,
    )
    .unwrap();
    let tree = drawn(480.0, 48.0, box_item(row));
    let tops: Vec<f32> = lines(&tree).iter().map(|line| line.y).collect();
    assert_eq!(
        tops,
        vec![ROW; 5],
        "every label on the middle of three rows"
    );
}

#[test]
fn several_lines_are_centered_as_one_block_of_rows() {
    let text = label(
        "the quick brown fox",
        LayoutStyle::new().width(80.0).height(64.0),
    );
    let tree = drawn(80.0, 64.0, box_item(text));
    let lines = lines(&tree);
    assert_eq!(lines.len(), 1, "one paragraph");
    assert_eq!(
        (lines[0].y, lines[0].height),
        (ROW, 2.0 * ROW),
        "two rows in the middle of four"
    );
}

#[test]
fn nothing_is_drawn_outside_the_leaf() {
    for rows in 1..=4 {
        let height = rows as f32 * ROW;
        let text = label("gyp", LayoutStyle::new().width(80.0).height(height));
        let tree = drawn(80.0, height, box_item(text));
        let line = lines(&tree)[0];
        assert!(
            line.y >= 0.0 && line.y + line.height <= height,
            "in {rows} rows the line takes {line:?}"
        );
    }
}

#[test]
fn an_odd_spare_row_goes_below_the_line() {
    let text = label("Setup", LayoutStyle::new().width(80.0).height(2.0 * ROW));
    let tree = drawn(80.0, 2.0 * ROW, box_item(text));
    assert_eq!(
        lines(&tree)[0].y,
        0.0,
        "the top row of two, the spare one below"
    );
}

#[test]
fn an_icon_and_the_words_beside_it_share_one_row_however_tall_the_row_is() {
    for rows in 1..=6 {
        for above in 0..=2 {
            let height = rows as f32 * ROW;
            let row = Container::new(
                LayoutStyle::new()
                    .flex_row()
                    .align(AlignItems::CENTER)
                    .margin_top(above as f32 * ROW)
                    .width(160.0)
                    .height(height),
                vec![
                    box_item(label("Name", LayoutStyle::new())),
                    box_item(icon()),
                ],
            )
            .unwrap();
            let tree = drawn(160.0, 160.0, box_item(row));
            assert_eq!(
                boxes(&tree)[0].y,
                lines(&tree)[0].y,
                "in a row {rows} cells tall, {above} down"
            );
        }
    }
}

#[test]
fn an_icon_and_a_letter_centered_in_the_same_columns_share_one() {
    for columns in 1..=6 {
        let width = columns as f32 * 8.0;
        let centered = Container::new(
            LayoutStyle::new()
                .flex_column()
                .align(AlignItems::CENTER)
                .width(width),
            vec![box_item(icon())],
        )
        .unwrap();
        let tree = drawn(width, ROW, box_item(centered));
        let style = TextStyle::new(14.0, Color::WHITE).with_text_align(TextAlign::Center);
        let letter = CellMetrics::new(CellSize::default()).laid_lines("x", None, width, &style);
        assert_eq!(
            boxes(&tree)[0].x,
            letter[0].clusters[0].x,
            "across {columns} columns"
        );
    }
}

#[test]
fn a_field_and_a_label_beside_it_share_one_row() {
    on_cells();
    let field = Input::new(
        reactive_core::signal("Ada".to_string()),
        Lines::One,
        LayoutStyle::new().width(160.0),
        || TextStyle::new(14.0, Color::WHITE),
    )
    .unwrap();
    let row = Container::new(
        LayoutStyle::new()
            .flex_row()
            .gap(8.0)
            .width(320.0)
            .height(3.0 * ROW),
        vec![box_item(label("Name", LayoutStyle::new())), box_item(field)],
    )
    .unwrap();
    let tree = drawn(320.0, 3.0 * ROW, box_item(row));
    let tops: Vec<f32> = lines(&tree).iter().map(|line| line.y).collect();
    assert_eq!(
        tops,
        vec![ROW, ROW],
        "the label and the field on the middle row"
    );
}
