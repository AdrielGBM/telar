use super::*;

fn strip(count: usize) -> Vec<Rect> {
    (0..count)
        .map(|i| Rect {
            x: i as f32 * 100.0,
            y: 0.0,
            width: 100.0,
            height: 40.0,
        })
        .collect()
}

#[test]
fn a_slot_turns_at_an_items_center_not_at_its_edge() {
    let rects = strip(3);
    assert_eq!(
        insertion_index(&rects, (49.0, 20.0), Axis::Horizontal, Direction::Ltr),
        0
    );
    assert_eq!(
        insertion_index(&rects, (51.0, 20.0), Axis::Horizontal, Direction::Ltr),
        1
    );
    assert_eq!(
        insertion_index(&rects, (151.0, 20.0), Axis::Horizontal, Direction::Ltr),
        2
    );
}

#[test]
fn past_the_last_item_is_the_slot_after_it() {
    let rects = strip(3);
    assert_eq!(
        insertion_index(&rects, (999.0, 20.0), Axis::Horizontal, Direction::Ltr),
        3
    );
    assert_eq!(
        insertion_index(&rects, (-999.0, 20.0), Axis::Horizontal, Direction::Ltr),
        0
    );
}

/// Three items laid out right to left, the first at the right end.
fn strip_rtl() -> Vec<Rect> {
    let mut rects = strip(3);
    rects.reverse();
    rects
}

#[test]
fn a_row_read_right_to_left_counts_its_slots_from_the_right_end() {
    let rects = strip_rtl();
    let at = |x| insertion_index(&rects, (x, 20.0), Axis::Horizontal, Direction::Rtl);
    assert_eq!(at(999.0), 0);
    assert_eq!(at(251.0), 0);
    assert_eq!(at(249.0), 1);
    assert_eq!(at(149.0), 2);
    assert_eq!(at(-999.0), 3);
}

#[test]
fn a_vertical_strip_reads_the_other_coordinate() {
    let rects: Vec<Rect> = (0..3)
        .map(|i| Rect {
            x: 0.0,
            y: i as f32 * 40.0,
            width: 100.0,
            height: 40.0,
        })
        .collect();
    assert_eq!(
        insertion_index(&rects, (50.0, 21.0), Axis::Vertical, Direction::Ltr),
        1
    );
    assert_eq!(
        insertion_index(&rects, (50.0, 21.0), Axis::Vertical, Direction::Rtl),
        1
    );
    assert_eq!(
        insertion_index(&rects, (50.0, 21.0), Axis::Horizontal, Direction::Ltr),
        0
    );
}

/// The off-by-one both hand-rolled versions had to solve: a slot counted before the item is lifted out.
#[test]
fn moving_rightwards_accounts_for_the_hole_left_behind() {
    let mut items = vec!['a', 'b', 'c', 'd'];
    assert!(
        apply_move(&mut items, 0, 3),
        "moving an item rightwards is a real move"
    );
    assert_eq!(items, vec!['b', 'c', 'a', 'd']);
}

#[test]
fn moving_leftwards_lands_on_the_slot_as_counted() {
    let mut items = vec!['a', 'b', 'c', 'd'];
    assert!(apply_move(&mut items, 3, 1), "and so is moving leftwards");
    assert_eq!(items, vec!['a', 'd', 'b', 'c']);
}

#[test]
fn dropping_where_it_already_is_moves_nothing() {
    let mut items = vec!['a', 'b', 'c'];
    assert!(
        !apply_move(&mut items, 1, 1),
        "dropping an item on its own slot moves nothing"
    );
    assert!(
        !apply_move(&mut items, 1, 2),
        "and neither does dropping it just past itself"
    );
    assert_eq!(items, vec!['a', 'b', 'c']);
}

#[test]
fn an_out_of_range_source_is_refused_rather_than_panicking() {
    let mut items = vec!['a'];
    assert!(
        !apply_move(&mut items, 5, 0),
        "an out-of-range source is refused rather than panicking"
    );
    assert_eq!(items, vec!['a']);
}

/// Five 100x40 items in rows of three, 10 apart both ways.
fn wrapped() -> Vec<Rect> {
    (0..5)
        .map(|i| Rect::new((i % 3) as f32 * 110.0, (i / 3) as f32 * 50.0, 100.0, 40.0))
        .collect()
}

#[test]
fn items_that_wrap_stand_on_a_line_of_their_own_each_time_they_start_over() {
    assert_eq!(item_lines(&wrapped(), Axis::Horizontal), [0..3, 3..5]);
}

#[test]
fn a_strip_is_one_line() {
    assert_eq!(item_lines(&strip(4), Axis::Horizontal), vec![0..4]);
    assert_eq!(item_lines(&[], Axis::Vertical), vec![0..0]);
}

#[test]
fn an_item_not_laid_out_yet_stays_on_the_line_it_is_listed_on() {
    let mut rects = strip(3);
    rects.insert(0, Rect::default());
    assert_eq!(item_lines(&rects, Axis::Horizontal), vec![0..4]);
}
