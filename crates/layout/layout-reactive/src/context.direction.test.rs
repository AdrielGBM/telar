use std::cell::RefCell;
use std::rc::Rc;

use i18n_core::Direction;
use layout_core::LayoutStyle;

use super::*;

/// A right-to-left surface holding a row, with a box in it, beside a row that reads left to right.
struct Page {
    root: NodeId,
    plain: NodeId,
    island: NodeId,
    moved: NodeId,
}

fn page() -> Page {
    reset_layout_runtime();
    crate::set_direction(Direction::Rtl);
    let (moved, _) = new_leaf(LayoutStyle::new().width(10.0).height(10.0)).unwrap();
    let plain = new_container(LayoutStyle::row(), &[moved]).unwrap();
    let island = new_container(LayoutStyle::row(), &[]).unwrap();
    set_own_direction(island, Some(Direction::Ltr));
    let root = new_container(LayoutStyle::new().flex_column(), &[plain, island]).unwrap();
    let page = Page {
        root,
        plain,
        island,
        moved,
    };
    page.lay_out();
    page
}

impl Page {
    fn lay_out(&self) {
        compute_layout(
            self.root,
            AvailableSpace::Definite(200.0),
            AvailableSpace::Definite(200.0),
        )
        .unwrap();
    }

    /// Whether the moved box's CSS says it reads right to left, each time a reader of it is told it changed.
    fn heard(&self) -> Rc<RefCell<Vec<bool>>> {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let hears = Rc::clone(&heard);
        let moved = self.moved;
        reactive_core::effect(move || {
            let css = declared_css(moved).unwrap();
            hears
                .borrow_mut()
                .push(css.as_str().contains("direction:rtl"));
        });
        heard
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        crate::set_direction(Direction::Ltr);
    }
}

/// A box moved under one that reads left to right, and back out, is laid out in the CSS of wherever it lands, and its reader hears each move.
#[test]
fn a_reader_of_the_declared_css_hears_a_box_move_across_a_direction_of_its_own() {
    let page = page();
    let heard = page.heard();
    set_children(page.island, &[page.moved]).unwrap();
    set_children(page.plain, &[page.moved]).unwrap();
    assert_eq!(*heard.borrow(), [true, false, true]);
    set_children(page.plain, &[page.moved]).unwrap();
    assert_eq!(heard.borrow().len(), 3, "the same CSS again wakes nobody");
}

/// A box beneath one whose direction is handed back to the surface's is laid out in the surface's, and its reader hears it.
#[test]
fn a_reader_of_the_declared_css_hears_the_direction_above_it_change() {
    let page = page();
    set_children(page.island, &[page.moved]).unwrap();
    let heard = page.heard();
    set_own_direction(page.island, None);
    set_own_direction(page.island, None);
    assert_eq!(*heard.borrow(), [false, true]);
}
