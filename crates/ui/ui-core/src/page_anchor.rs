//! `page_anchor:` — a box a link can take the reader to: a named place on the page.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use layout_core::NodeId;

use crate::anchor_line::{PlaceRegistration, name_place};
use crate::annotation::IntoWords;
use crate::context::layout_signal;
use crate::layout_item::LayoutItem;
use crate::link::{PageAnchorRegistration, page_anchor_renamed, register_page_anchor};
use crate::scroll_viewports::scroll_viewports_of;

/// Names a box as a place on the page, for [`page_anchor`](platform_core::page_anchor) links to reach. Every widget with a layout node takes it.
pub trait PageAnchor: LayoutItem + Sized {
    /// Makes this box the anchor `name`: a link to it reveals it at the top of every scroll it sits in, and adds an entry to the history the way a same-page link on the web does. Re-read when what `name` reads changes, so a name built from the locale follows it, and the history follows the rename: an address naming the anchor by its old name names it by the new one. While it reads `None` the box is no anchor.
    ///
    /// A name belongs to one box. A second box registered under it takes it over, with a warning.
    ///
    /// Each target reaches it its own way on top of that: a document gives the element the name as its `id`, so `#name` in the address is a native fragment, and an address opened with a fragment reveals it once the page is there.
    fn page_anchor<W: IntoWords>(self, name: impl Fn() -> W + 'static) -> Self {
        let node = self.layout_node();
        let current: Rc<RefCell<Option<Arc<str>>>> = Rc::default();
        let registration: Rc<RefCell<Option<PageAnchorRegistration>>> = Rc::default();
        let place: Rc<RefCell<Option<PlaceRegistration>>> = Rc::default();
        let annotation = crate::annotation::slot(node);
        {
            let registration = registration.clone();
            let place = place.clone();
            reactive_core::effect(move || {
                let name = name().into_words();
                let previous = current.borrow().clone();
                if previous == name {
                    return;
                }
                registration.borrow_mut().take();
                let mut next = annotation.peek();
                next.page_anchor = name.clone();
                annotation.set(next);
                *registration.borrow_mut() = name
                    .as_ref()
                    .map(|name| register_page_anchor(name, move || reveal(node)));
                *place.borrow_mut() = name.clone().map(|name| name_place(node, name));
                *current.borrow_mut() = name.clone();
                if let (Some(previous), Some(name)) = (previous, name) {
                    page_anchor_renamed(&previous, &name);
                }
            });
        }
        {
            let registration = registration.clone();
            reactive_core::effect(move || {
                if let Some(rect) = layout_signal(node) {
                    rect.get();
                }
                if let Some(registration) = registration.borrow().as_ref() {
                    registration.moved();
                }
            });
        }
        reactive_core::on_cleanup(move || {
            drop(registration.borrow_mut().take());
            drop(place.borrow_mut().take());
        });
        self
    }
}

impl<T: LayoutItem> PageAnchor for T {}

/// Brings `node` to the top of the innermost scroll it sits in, then that scroll to the top of the next one out. `false` while any of them has not been laid out.
pub(crate) fn reveal(node: NodeId) -> bool {
    let mut item = node;
    for viewport in scroll_viewports_of(node) {
        if viewport.reveal_at_start(item).is_none() {
            return false;
        }
        item = viewport.area();
    }
    true
}

#[cfg(test)]
#[path = "page_anchor.test.rs"]
mod tests;
