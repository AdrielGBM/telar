use std::cell::RefCell;

use platform_core::{Delivery, ScrollDelta};

use super::*;
use crate::OwnedBuild;
use crate::context::{relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::layout_item::box_item;
use crate::{ComponentList, Container, LayoutScrollArea, ScrollViewport, WindowRoot};

const TURN: f32 = 60.0;

/// What an overlay stands over the page with: a panel 200 by 100 at the window's top left corner, plain or scrolling content of its own.
enum Panel {
    Plain,
    Scrolls,
}

struct Page {
    tree: ComponentList,
    page: ScrollViewport,
    panel: Option<ScrollViewport>,
    _built: OwnedBuild,
}

fn tall(
    style: LayoutStyle,
    handle: &Rc<RefCell<Option<ScrollViewport>>>,
) -> Result<LayoutScrollArea, LayoutError> {
    let handle = Rc::clone(handle);
    LayoutScrollArea::new_with(style, move |viewport| {
        handle.replace(Some(viewport.clone()));
        Ok(box_item(Container::new(
            LayoutStyle::new().height(2000.0),
            vec![],
        )?))
    })
}

impl Page {
    /// A window 400 by 300 whose whole page scrolls, under the overlay `over` makes of `panel`.
    fn new(
        panel: Panel,
        over: fn(Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Self {
        reset_layout_runtime();
        set_surface_size(geometry_core::Size::new(400.0, 300.0));
        let (page, inside) = (Rc::default(), Rc::default());
        let (tree, built) = OwnedBuild::run(|| {
            let content = tall(LayoutStyle::new().width(400.0).height(300.0), &page).unwrap();
            let style = LayoutStyle::new().width(200.0).height(100.0);
            let panel = match panel {
                Panel::Plain => box_item(Container::new(style, vec![]).unwrap()),
                Panel::Scrolls => box_item(tall(style, &inside).unwrap()),
            };
            let overlay = over(vec![panel]).unwrap();
            ComponentList::new(WindowRoot::new(box_item(
                Container::new(
                    LayoutStyle::new().flex_column(),
                    vec![box_item(content), overlay],
                )
                .unwrap(),
            )))
        });
        let mut page = Self {
            tree,
            page: page.take().expect("the page scrolls"),
            panel: inside.take(),
            _built: built,
        };
        page.route(&Event::WindowResized {
            width: 400,
            height: 300,
        });
        relayout_if_dirty();
        let _ = page.tree.commands();
        page
    }

    fn route(&mut self, event: &Event) {
        if crate::dispatch_overlays(event) == EventResult::Ignored {
            self.tree.on_event(event);
        }
    }

    fn turn(&mut self, (x, y): (f64, f64)) {
        self.route(&Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -TURN },
            x,
            y,
            delivery: Delivery::Direct,
        });
    }

    fn page_scrolled(&self) -> f32 {
        self.page.peek_offset().1
    }

    fn panel_scrolled(&self) -> f32 {
        self.panel
            .as_ref()
            .expect("the panel scrolls")
            .peek_offset()
            .1
    }
}

const ON_THE_PANEL: (f64, f64) = (50.0, 50.0);
const OFF_THE_PANEL: (f64, f64) = (300.0, 200.0);

fn modal(content: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    layer(Modality::Modal, content)
}

fn modeless(content: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    layer(Modality::Modeless, content)
}

fn fixed(content: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    crate::FixedLayer::new(LayoutStyle::new().flex_column(), || Ok(content)).map(box_item)
}

fn layer(
    modality: Modality,
    content: Vec<Box<dyn LayoutItem>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Overlay::dismissable(
        LayoutStyle::new().flex_column(),
        |_: CloseRequest| {},
        modality,
        PressAway::Holds,
        || Ok(content),
    )
    .map(box_item)
}

#[test]
fn the_wheel_over_a_modal_layer_leaves_the_page_behind_it_still() {
    let mut page = Page::new(Panel::Plain, modal);
    page.turn(ON_THE_PANEL);
    page.turn(OFF_THE_PANEL);
    assert_eq!(page.page_scrolled(), 0.0);
}

#[test]
fn the_wheel_scrolls_what_scrolls_in_a_modal_layer_and_never_the_page_past_its_end() {
    let mut page = Page::new(Panel::Scrolls, modal);
    page.turn(ON_THE_PANEL);
    assert_eq!(page.panel_scrolled(), TURN);
    for _ in 0..50 {
        page.turn(ON_THE_PANEL);
    }
    assert_eq!(page.page_scrolled(), 0.0);
}

#[test]
fn the_wheel_off_the_boxes_of_a_modeless_layer_scrolls_the_page() {
    let mut page = Page::new(Panel::Plain, modeless);
    page.turn(ON_THE_PANEL);
    assert_eq!(page.page_scrolled(), 0.0, "the panel covers the page");
    page.turn(OFF_THE_PANEL);
    assert_eq!(page.page_scrolled(), TURN);
}

#[test]
fn the_wheel_goes_through_a_layer_that_takes_no_pointer() {
    let mut page = Page::new(Panel::Plain, |content| {
        Overlay::click_through(LayoutStyle::new().flex_column(), || Ok(content)).map(box_item)
    });
    page.turn(ON_THE_PANEL);
    assert_eq!(page.page_scrolled(), TURN);
}

#[test]
fn the_wheel_over_a_layer_fixed_to_the_page_scrolls_the_page_unless_something_in_it_scrolls() {
    let mut page = Page::new(Panel::Plain, fixed);
    page.turn(ON_THE_PANEL);
    assert_eq!(page.page_scrolled(), TURN);
    drop(page);
    let mut page = Page::new(Panel::Scrolls, fixed);
    page.turn(ON_THE_PANEL);
    assert_eq!((page.panel_scrolled(), page.page_scrolled()), (TURN, 0.0));
}
