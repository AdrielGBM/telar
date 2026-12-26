use std::cell::RefCell;
use std::rc::Rc;

use platform_core::{LinkOpening, Location, receive_location_history};
use renderer_core::RectStyle;

use super::*;
use crate::context::reset_layout_runtime;
use crate::{Children, OwnedBuild, StyledContainer, box_item, focus};
use layout_core::LayoutStyle;

type Heard = Rc<RefCell<Vec<&'static str>>>;

fn link(id: Rc<RefCell<Option<focus::FocusId>>>) -> Children {
    Children::one(move || {
        let link = StyledContainer::new(LayoutStyle::new(), |_| RectStyle::default(), vec![])?
            .to(|| Location::root().segment("projects"));
        *id.borrow_mut() = focus::controls_within(crate::LayoutItem::layout_node(&link)).pop();
        Ok(box_item(link))
    })
}

fn watch(heard: &Heard, name: &'static str) -> LinkWatch {
    let heard = Rc::clone(heard);
    LinkWatch::new(move |opening| {
        assert_eq!(opening, LinkOpening::InPlace);
        heard.borrow_mut().push(name);
    })
}

#[test]
fn a_link_tells_the_watch_it_is_built_under_and_every_one_around_it() {
    reset_layout_runtime();
    focus::clear();
    receive_location_history(vec![Location::root()]);
    let heard = Heard::default();
    let id = Rc::default();
    let (_built, _owner) = OwnedBuild::run(|| {
        let content = link(Rc::clone(&id));
        let nested = {
            let heard = Rc::clone(&heard);
            Children::new(move || content.build_with(watch(&heard, "inner")))
        };
        nested.build_with(watch(&heard, "outer")).unwrap()
    });
    let id = id.borrow().expect("the link is a control");
    assert!(focus::press_with_key(
        id,
        platform_core::ConsumedKeys::ENTER
    ));
    assert_eq!(*heard.borrow(), ["inner", "outer"]);
}
