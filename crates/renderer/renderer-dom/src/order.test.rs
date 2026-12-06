use super::*;

fn moved(positions: &[Option<usize>], held: Option<usize>) -> Vec<usize> {
    staying(positions, held)
        .into_iter()
        .enumerate()
        .filter_map(|(index, stays)| (!stays).then_some(index))
        .collect()
}

#[test]
fn children_already_in_order_all_stay() {
    let positions = [Some(0), Some(1), Some(2), Some(3)];
    assert_eq!(moved(&positions, None), Vec::<usize>::new());
    assert_eq!(moved(&positions, Some(2)), Vec::<usize>::new());
}

#[test]
fn a_child_moved_to_the_front_is_the_only_one_moved() {
    let positions = [Some(3), Some(0), Some(1), Some(2)];
    assert_eq!(moved(&positions, None), vec![0]);
}

#[test]
fn a_child_moved_to_the_end_is_the_only_one_moved() {
    let positions = [Some(1), Some(2), Some(3), Some(0)];
    assert_eq!(moved(&positions, None), vec![3]);
}

#[test]
fn a_focused_child_moved_to_the_front_stays_and_the_others_move_after_it() {
    let positions = [Some(3), Some(0), Some(1), Some(2)];
    assert_eq!(moved(&positions, Some(0)), vec![1, 2, 3]);
}

#[test]
fn a_focused_child_moved_to_the_end_stays_and_the_others_move_before_it() {
    let positions = [Some(1), Some(2), Some(3), Some(0)];
    assert_eq!(moved(&positions, Some(3)), vec![0, 1, 2]);
}

#[test]
fn a_focused_child_moved_one_step_moves_only_its_neighbor() {
    let up = [Some(0), Some(2), Some(1), Some(3)];
    assert_eq!(moved(&up, Some(1)), vec![2]);
    let down = [Some(0), Some(2), Some(1), Some(3)];
    assert_eq!(moved(&down, Some(2)), vec![1]);
}

#[test]
fn a_child_that_is_not_there_yet_is_always_placed() {
    let positions = [Some(0), None, Some(1)];
    assert_eq!(moved(&positions, Some(2)), vec![1]);
}

#[test]
fn nothing_wanted_moves_nothing() {
    assert_eq!(moved(&[], None), Vec::<usize>::new());
}
