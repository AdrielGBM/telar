#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;

#[derive(PartialEq, Eq)]
struct TodoId(u32);

#[derive(PartialEq, Eq)]
struct ListId(u32);

#[test]
fn a_lane_is_that_of_an_equal_value_of_the_same_type() {
    assert!(Lane::of(TodoId(1)) == Lane::of(TodoId(1)));
    assert!(Lane::of(TodoId(1)) != Lane::of(TodoId(2)));
    assert!(Lane::of(TodoId(1)) != Lane::of(ListId(1)));
    assert!(Lane::of("todos") == Lane::of("todos"));
}
