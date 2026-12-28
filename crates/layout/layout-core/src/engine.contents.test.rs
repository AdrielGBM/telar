use super::*;
use crate::track::TemplateTrack;

fn rects(engine: &LayoutEngine, root: NodeId) -> FxHashMap<NodeId, geometry_core::Rect> {
    let mut seen = FxHashMap::default();
    engine
        .walk(root, &mut |node, rect| {
            seen.insert(node, rect);
            true
        })
        .unwrap();
    seen
}

fn lay_out(engine: &mut LayoutEngine, root: NodeId, width: f32) {
    engine
        .compute_layout(
            root,
            AvailableSpace::Definite(width),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
}

fn cell(engine: &mut LayoutEngine, width: f32) -> NodeId {
    engine
        .new_leaf(LayoutStyle::new().width(width).height(20.0))
        .unwrap()
}

/// Two rows of three cells in a three-column grid, each row a box taking no part in layout, and a cell of each row wider than the rest of its column.
fn table(engine: &mut LayoutEngine) -> (NodeId, [NodeId; 2], [[NodeId; 3]; 2]) {
    let cells = [
        [cell(engine, 30.0), cell(engine, 90.0), cell(engine, 30.0)],
        [cell(engine, 60.0), cell(engine, 30.0), cell(engine, 30.0)],
    ];
    let rows = cells.map(|row| {
        engine
            .new_container(LayoutStyle::new().contents(), &row)
            .unwrap()
    });
    let grid = engine
        .new_container(
            LayoutStyle::new()
                .display_grid()
                .col_tracks(vec![TemplateTrack::repeat(3, TemplateTrack::auto())])
                .gap(10.0),
            &rows,
        )
        .unwrap();
    (grid, rows, cells)
}

#[test]
fn the_cells_of_rows_taking_no_part_in_layout_line_up_in_the_grid_holding_them() {
    let mut engine = LayoutEngine::new();
    let (grid, _, cells) = table(&mut engine);
    lay_out(&mut engine, grid, 400.0);
    let at = rects(&engine, grid);

    for column in 0..3 {
        let (top, bottom) = (at[&cells[0][column]], at[&cells[1][column]]);
        assert_eq!(top.x, bottom.x, "column {column}");
        assert!(bottom.y >= top.y + top.height + 10.0, "column {column}");
    }
    assert_eq!(at[&cells[0][1]].x, at[&cells[0][0]].x + 60.0 + 10.0);
    assert_eq!(at[&cells[0][2]].x, at[&cells[0][1]].x + 90.0 + 10.0);
}

#[test]
fn a_box_taking_no_part_in_layout_covers_what_it_holds() {
    let mut engine = LayoutEngine::new();
    let (grid, rows, cells) = table(&mut engine);
    lay_out(&mut engine, grid, 400.0);
    let at = rects(&engine, grid);

    for (row, cells) in rows.iter().zip(cells) {
        let first = at[&cells[0]];
        let last = at[&cells[2]];
        assert_eq!(at[row].x, first.x);
        assert_eq!(at[row].y, first.y);
        assert_eq!(at[row].width, last.x + last.width - first.x);
        assert_eq!(at[row].height, 20.0);
    }
}

#[test]
fn a_cell_added_to_such_a_row_is_laid_out_in_the_grid() {
    let mut engine = LayoutEngine::new();
    let (grid, rows, cells) = table(&mut engine);
    lay_out(&mut engine, grid, 400.0);

    let added = cell(&mut engine, 30.0);
    engine
        .set_children(rows[1], &[cells[1][0], cells[1][1], cells[1][2], added])
        .unwrap();
    lay_out(&mut engine, grid, 400.0);
    let at = rects(&engine, grid);

    assert_eq!(at[&added].x, at[&cells[0][0]].x, "it starts a third row");
    assert!(at[&added].y > at[&cells[1][0]].y);
}

#[test]
fn a_cell_resized_inside_such_a_row_lays_the_grid_out_again() {
    let mut engine = LayoutEngine::new();
    let (grid, _, cells) = table(&mut engine);
    lay_out(&mut engine, grid, 400.0);

    engine
        .set_style(cells[1][0], LayoutStyle::new().width(120.0).height(20.0))
        .unwrap();
    lay_out(&mut engine, grid, 400.0);
    let at = rects(&engine, grid);

    assert_eq!(at[&cells[0][1]].x, at[&cells[0][0]].x + 120.0 + 10.0);
}

#[test]
fn a_row_that_takes_part_in_layout_again_is_one_item_of_the_grid() {
    let mut engine = LayoutEngine::new();
    let (grid, rows, cells) = table(&mut engine);
    lay_out(&mut engine, grid, 400.0);

    engine.set_style(rows[0], LayoutStyle::row()).unwrap();
    lay_out(&mut engine, grid, 400.0);
    let at = rects(&engine, grid);

    assert_eq!(
        at[&rows[0]].y, at[&rows[1]].y,
        "both rows share the first line"
    );
    assert_eq!(at[&cells[0][1]].x, at[&cells[0][0]].x + 30.0);
}

#[test]
fn a_hidden_row_takes_its_cells_out_of_the_grid() {
    let mut engine = LayoutEngine::new();
    let (grid, rows, cells) = table(&mut engine);
    lay_out(&mut engine, grid, 400.0);

    engine.set_display(rows[0], false);
    lay_out(&mut engine, grid, 400.0);
    let at = rects(&engine, grid);

    assert_eq!(at[&cells[0][1]].width, 0.0);
    assert_eq!(at[&cells[1][0]].y, at[&grid].y, "the other row moves up");
    assert_eq!(
        at[&cells[1][1]].x,
        at[&cells[1][0]].x + 60.0 + 10.0,
        "columns size by what is shown"
    );
}

/// The room before a box stands along the box that lays it out, whatever holds it: through one taking no part in layout, as that box changes its axis, and in another it is moved to.
#[test]
fn a_leading_margin_stands_along_whichever_box_lays_the_node_out() {
    let mut engine = LayoutEngine::new();
    let (first, second) = (cell(&mut engine, 30.0), cell(&mut engine, 30.0));
    let held = engine
        .new_container(LayoutStyle::new().contents(), &[first, second])
        .unwrap();
    engine.set_leading_margin(second, 8.0);
    let column = engine
        .new_container(LayoutStyle::new().flex_column(), &[held])
        .unwrap();
    let apart = |engine: &mut LayoutEngine, root| {
        lay_out(engine, root, 400.0);
        let at = rects(engine, root);
        let (first, second) = (at[&first], at[&second]);
        (second.x - first.x, second.y - first.y)
    };
    assert_eq!(apart(&mut engine, column), (0.0, 28.0));

    engine
        .set_style(column, LayoutStyle::new().flex_row())
        .unwrap();
    assert_eq!(apart(&mut engine, column), (38.0, 0.0), "turned into a row");

    let other = engine
        .new_container(LayoutStyle::new().flex_column(), &[])
        .unwrap();
    engine.set_children(column, &[]).unwrap();
    engine.set_children(other, &[held]).unwrap();
    assert_eq!(apart(&mut engine, other), (0.0, 28.0), "moved to a column");
}

#[test]
fn a_box_taking_no_part_in_layout_covers_no_more_for_an_empty_one_in_it() {
    let mut engine = LayoutEngine::new();
    let (above, below) = (cell(&mut engine, 30.0), cell(&mut engine, 30.0));
    let hidden = cell(&mut engine, 30.0);
    engine.set_display(hidden, false);
    let mut grouping = |children: &[NodeId]| {
        engine
            .new_container(LayoutStyle::new().contents(), children)
            .unwrap()
    };
    let empty = grouping(&[]);
    let holding_only_empty = grouping(&[empty, hidden]);
    let outer = grouping(&[holding_only_empty, below]);
    let column = engine
        .new_container(LayoutStyle::new().flex_column(), &[above, outer])
        .unwrap();
    lay_out(&mut engine, column, 400.0);
    let at = rects(&engine, column);
    assert_eq!(at[&outer], at[&below]);

    let added = cell(&mut engine, 30.0);
    engine.set_children(empty, &[added]).unwrap();
    lay_out(&mut engine, column, 400.0);
    let at = rects(&engine, column);
    assert_eq!(
        at[&outer].y, at[&added].y,
        "it covers what the empty one now holds"
    );
    assert_eq!(at[&outer].height, 40.0);
}

#[test]
fn an_empty_box_taking_no_part_in_layout_adds_nothing_to_what_scrolls() {
    let mut engine = LayoutEngine::new();
    engine.set_direction(Direction::Rtl);
    let line = cell(&mut engine, 30.0);
    let empty = engine
        .new_container(LayoutStyle::new().contents(), &[])
        .unwrap();
    let content = engine
        .new_container(LayoutStyle::new().flex_column().pad(10.0), &[line, empty])
        .unwrap();
    let host = engine
        .new_scroll(LayoutStyle::new().width(200.0).height(100.0))
        .unwrap();
    engine.set_scroll_content(host, content).unwrap();
    lay_out(&mut engine, host, 200.0);

    let extent = engine.scroll_extent(content).unwrap();
    assert_eq!((extent.x, extent.width), (0.0, 200.0));
}
