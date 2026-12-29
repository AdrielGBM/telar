#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;

#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

fn page(rows: &[u32], next: Option<u32>, previous: Option<u32>) -> Page<u32, u32> {
    Page {
        items: rows.to_vec(),
        next,
        previous,
    }
}

fn three_pages() -> Pages<u32, u32> {
    let mut pages = Pages::from(page(&[1, 2], Some(3), None));
    pages.add_after(Some(3), page(&[3, 4], Some(5), Some(1)));
    pages.add_after(Some(5), page(&[5, 6], Some(7), Some(3)));
    pages
}

#[test]
fn rows_put_in_and_taken_out_go_with_the_page_they_are_in() {
    let mut pages = three_pages();
    pages.push_front(0);
    pages.push_back(9);
    pages.retain(|row| *row != 3 && *row != 4);
    pages.iter_mut().for_each(|row| *row *= 10);
    assert_eq!(**pages.rows(), [0, 10, 20, 50, 60, 90]);

    let mut from_the_end = pages.clone();
    from_the_end.trim_end(Some(2));
    assert_eq!(**from_the_end.rows(), [0, 10, 20], "the second is empty");
    pages.trim_start(Some(2));
    assert_eq!(**pages.rows(), [50, 60, 90]);
}

#[test]
fn a_page_with_no_way_back_to_it_is_kept() {
    let mut pages = Pages::from(page(&[1], Some(2), None));
    pages.add_after(Some(2), page(&[2], None, None));
    pages.trim_start(Some(1));
    assert_eq!(**pages.rows(), [1, 2]);
}

#[test]
fn pages_are_the_same_once_written_and_read() {
    let pages = three_pages();
    let written = serde_json::to_string(&pages).unwrap();
    let read: Pages<u32, u32> = serde_json::from_str(&written).unwrap();
    assert_eq!(read, pages);
}
