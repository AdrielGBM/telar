use std::cell::RefCell;
use std::rc::Rc;

use layout_core::AlignItems;

use super::*;

/// A document told that a word is stretched up and down its row is told again once the row places it elsewhere.
#[test]
fn a_reader_of_the_declared_css_hears_the_box_around_a_word_change_how_it_aligns() {
    reset_layout_runtime();
    let word = new_measured_leaf(
        LayoutStyle::new().centers_in_its_height(),
        Box::new(|_: layout_core::MeasureInput| (60.0, 20.0).into()),
    )
    .unwrap()
    .0;
    let around = |align: AlignItems| LayoutStyle::row().height(100.0).align(align);
    let row = new_container(around(AlignItems::CENTER), &[word]).unwrap();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let hears = Rc::clone(&heard);
    reactive_core::effect(move || {
        let css = declared_css(word).unwrap();
        hears
            .borrow_mut()
            .push(css.as_str().contains("align-self:stretch"));
    });
    set_layout_style(row, around(AlignItems::START)).unwrap();
    set_layout_style(row, around(AlignItems::END)).unwrap();
    set_layout_style(row, around(AlignItems::CENTER)).unwrap();
    assert_eq!(*heard.borrow(), [true, false, true]);
}
