use super::*;
use crate::SizeDimension;

fn week(engine: &mut LayoutEngine, cell: LayoutStyle) -> (NodeId, Vec<NodeId>) {
    let cells: Vec<NodeId> = (0..7)
        .map(|_| engine.new_leaf(cell.clone()).unwrap())
        .collect();
    let grid = engine
        .new_container(
            LayoutStyle::new()
                .display_grid()
                .grid_even_columns(7)
                .gap(4.0),
            &cells,
        )
        .unwrap();
    (grid, cells)
}

fn widths_at(
    engine: &mut LayoutEngine,
    grid: NodeId,
    cells: &[NodeId],
    room: f32,
) -> Vec<(f32, f32)> {
    engine.set_width(grid, Some(room));
    engine
        .compute_layout(
            grid,
            AvailableSpace::Definite(room),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();
    cells
        .iter()
        .map(|&cell| {
            let rect = engine.layout(cell).unwrap();
            (rect.x, rect.width)
        })
        .collect()
}

#[test]
fn even_columns_widen_together_by_whole_steps() {
    let mut engine = LayoutEngine::new();
    let (grid, cells) = week(&mut engine, LayoutStyle::new().height(20.0));

    let mut last = 0.0;
    for half in 0..60 {
        let room = 300.0 + half as f32 * 0.5;
        let laid = widths_at(&mut engine, grid, &cells, room);
        let width = laid[0].1;
        assert!(
            laid.iter().all(|&(_, w)| w == width),
            "unequal at {room}: {laid:?}"
        );
        assert_eq!(width, width.floor(), "at {room}");
        assert!(width >= last, "narrowed at {room}");
        last = width;
    }
}

#[test]
fn the_room_even_columns_leave_is_split_to_either_side() {
    let mut engine = LayoutEngine::new();
    let (grid, cells) = week(&mut engine, LayoutStyle::new().height(20.0));

    let laid = widths_at(&mut engine, grid, &cells, 313.0);
    let (first_x, width) = laid[0];
    let (last_x, _) = laid[6];
    let after = 313.0 - (last_x + width);

    assert_eq!(width, 41.0);
    assert!(
        (first_x - after).abs() <= 1.0,
        "{first_x} before, {after} after"
    );
}

#[test]
fn an_even_column_is_wider_only_where_its_content_cannot_fit() {
    let mut engine = LayoutEngine::new();
    let (grid, cells) = week(&mut engine, LayoutStyle::new().min_width(50.0).height(20.0));

    let laid = widths_at(&mut engine, grid, &cells, 200.0);

    assert!(laid.iter().all(|&(_, w)| w == 50.0), "{laid:?}");
}

#[test]
fn even_columns_of_a_grid_sized_by_its_content_are_as_wide_as_the_widest_cell() {
    let mut engine = LayoutEngine::new();
    let narrow = engine
        .new_leaf(LayoutStyle::new().width(20.0).height(20.0))
        .unwrap();
    let wide = engine
        .new_leaf(LayoutStyle::new().width(45.0).height(20.0))
        .unwrap();
    let grid = engine
        .new_container(
            LayoutStyle::new()
                .display_grid()
                .grid_even_columns(2)
                .width(SizeDimension::Content),
            &[narrow, wide],
        )
        .unwrap();
    let root = engine.new_container(LayoutStyle::row(), &[grid]).unwrap();
    engine
        .compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();

    assert_eq!(engine.layout(grid).unwrap().width, 90.0);
}

#[test]
fn an_even_column_a_grid_takes_from_what_it_holds_keeps_it_unwrapped() {
    let mut engine = LayoutEngine::new();
    let words = |engine: &mut LayoutEngine| {
        engine
            .new_measured_leaf(
                LayoutStyle::new(),
                Box::new(|input: MeasureInput| match input.width {
                    AvailableSpace::MinContent => (20.0, 40.0).into(),
                    _ => (45.4, 20.0).into(),
                }),
            )
            .unwrap()
    };
    let cells = [words(&mut engine), words(&mut engine)];
    let grid = engine
        .new_container(
            LayoutStyle::new().display_grid().grid_even_columns(2),
            &cells,
        )
        .unwrap();
    let root = engine
        .new_container(
            LayoutStyle::row().align_items(crate::AlignItems::START),
            &[grid],
        )
        .unwrap();
    engine
        .compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();

    for cell in cells {
        assert_eq!(engine.unrounded_width(cell).unwrap(), 45.4);
        assert_eq!(engine.unrounded_height(cell).unwrap(), 20.0);
    }
}

/// A count read from state can pass through zero, before what it counts has loaded or while a surface is measured, and an application does not stop for it.
#[test]
fn a_count_of_no_columns_lays_the_items_out_in_one() {
    let mut engine = LayoutEngine::new();
    let cells: Vec<NodeId> = (0..3)
        .map(|_| engine.new_leaf(LayoutStyle::new().height(20.0)).unwrap())
        .collect();
    let grid = engine
        .new_container(
            LayoutStyle::new().display_grid().grid_even_columns(3),
            &cells,
        )
        .unwrap();
    widths_at(&mut engine, grid, &cells, 300.0);

    engine
        .set_style(grid, LayoutStyle::new().display_grid().grid_even_columns(0))
        .unwrap();

    assert_eq!(
        widths_at(&mut engine, grid, &cells, 300.0),
        [(0.0, 300.0); 3]
    );
    let tops: Vec<f32> = cells
        .iter()
        .map(|&cell| engine.layout(cell).unwrap().y)
        .collect();
    assert_eq!(tops, [0.0, 20.0, 40.0]);
}
