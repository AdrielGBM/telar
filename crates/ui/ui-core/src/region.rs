//! [`Region`]: a box holding one form of a thing at a time, built again as its shape changes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use layout_core::{LayoutError, LayoutStyle, NodeId, Occupancy};
use platform_core::Event;
use reactive_core::on_cleanup;
use ui_tree::{Component, EventResult, RenderNode};

use crate::layout_item::LayoutItem;
use crate::reactive_list::{Churn, ReactiveList};

/// A box that shows what its shape says: whether a panel stands beside its content or under it, which view of an entry is open, what a picture has come to. The shape is read reactively and handed to `build` as it is, and a shape equal to the one built builds nothing, keeping whatever that holds: a caret, a drag in progress, a scroll position.
///
/// The shape carries what decides how the region is built and nothing more. What changes without another build is read where it is drawn, through a signal, and a value read from a signal inside `build` stays as it was: put it in the shape or read it where it is drawn.
///
/// A form that goes plays the exit its boxes have beside the one that comes, and is taken up again as it stands if its shape returns meanwhile; [`swapping`](Self::swapping) puts one in the other's place at once.
pub struct Region {
    list: ReactiveList,
}

impl Region {
    /// A region laid out by `style` that shows what `build` makes of `shape`.
    pub fn new<Shape: Clone + PartialEq + 'static>(
        style: LayoutStyle,
        shape: impl Fn() -> Shape + 'static,
        build: impl Fn(Shape) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<Self, LayoutError> {
        Self::built(Occupancy::Many, style, move || vec![shape()], build, true)
    }

    /// A region that shows nothing while `shape` answers `None`: a mark over a selected cell, a message where there is one to say.
    pub fn when<Shape: Clone + PartialEq + 'static>(
        style: LayoutStyle,
        shape: impl Fn() -> Option<Shape> + 'static,
        build: impl Fn(Shape) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<Self, LayoutError> {
        Self::built(
            Occupancy::Many,
            style,
            move || shape().into_iter().collect(),
            build,
            true,
        )
    }

    /// [`new`](Self::new) for forms that stand in for one another: the form that goes is taken out at once, without playing its exit, while the one that comes still plays its entrance. The form shown plays its exit as whatever holds the region takes the region out.
    pub fn swapping<Shape: Clone + PartialEq + 'static>(
        style: LayoutStyle,
        shape: impl Fn() -> Shape + 'static,
        build: impl Fn(Shape) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<Self, LayoutError> {
        Self::built(Occupancy::One, style, move || vec![shape()], build, false)
    }

    /// [`new`](Self::new) for forms that each fill the region, which has nothing to place but keeps its padding around them.
    pub(crate) fn filled<Shape: Clone + PartialEq + 'static>(
        style: LayoutStyle,
        shape: impl Fn() -> Shape + 'static,
        build: impl Fn(Shape) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<Self, LayoutError> {
        Self::built(
            Occupancy::Filling,
            style,
            move || vec![shape()],
            build,
            true,
        )
    }

    fn built<Shape: Clone + PartialEq + 'static>(
        occupancy: Occupancy,
        style: LayoutStyle,
        shapes: impl Fn() -> Vec<Shape> + 'static,
        build: impl Fn(Shape) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
        plays_exits: bool,
    ) -> Result<Self, LayoutError> {
        let standing = Rc::new(Standing::default());
        let built = Rc::clone(&standing);
        let list = ReactiveList::build_with_sync(
            occupancy,
            style,
            move || Rc::new(shapes()),
            move |shape: &Shape, form| {
                built.enter(shape.clone(), form);
                build(shape.clone())
            },
            move |shape: &Shape, _| standing.form(shape),
            |_, _| {},
            Churn {
                arrived: |_: &Shape| true,
                removed: move |_| plays_exits,
            },
        )?;
        Ok(Self { list })
    }
}

/// The shapes a region has something built for, those still leaving included, each with the number its form is known by.
struct Standing<Shape> {
    forms: RefCell<Vec<(u64, Shape)>>,
    next: Cell<u64>,
}

impl<Shape> Default for Standing<Shape> {
    fn default() -> Self {
        Self {
            forms: RefCell::default(),
            next: Cell::new(0),
        }
    }
}

impl<Shape: PartialEq + 'static> Standing<Shape> {
    fn form(&self, shape: &Shape) -> u64 {
        let forms = self.forms.borrow();
        match forms.iter().rev().find(|(_, standing)| standing == shape) {
            Some((form, _)) => *form,
            None => self.next.replace(self.next.get().wrapping_add(1)),
        }
    }

    /// Notes what is about to be built, for as long as the owner it is built under lives.
    fn enter(self: &Rc<Self>, shape: Shape, form: u64) {
        self.forms.borrow_mut().push((form, shape));
        let standing = Rc::downgrade(self);
        on_cleanup(move || {
            let Some(standing) = standing.upgrade() else {
                return;
            };
            let gone = {
                let mut forms = standing.forms.borrow_mut();
                forms
                    .iter()
                    .position(|(standing, _)| *standing == form)
                    .map(|at| forms.remove(at))
            };
            drop(gone);
        });
    }
}

impl LayoutItem for Region {
    fn layout_node(&self) -> NodeId {
        self.list.layout_node()
    }
}

impl Component for Region {
    fn view(&self) -> RenderNode {
        self.list.view()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.list.on_event(event)
    }

    fn debug_name(&self) -> &'static str {
        "Region"
    }
}

#[cfg(test)]
#[path = "region.test.rs"]
mod tests;
