use std::cell::RefCell;

use platform_core::{
    DragActions, DragData, DragOffer, DropAction, DroppedData, MimeType, WindowCommand,
};

use super::*;
use crate::context::reset_layout_runtime;
use crate::layout_item::box_item;
use crate::{Container, DropTarget, StyledContainer, SurfaceCanvas};

type Log = Rc<RefCell<Vec<String>>>;

const ON_THE_PANEL: (f64, f64) = (50.0, 50.0);
const OFF_THE_PANEL: (f64, f64) = (300.0, 200.0);

/// What an overlay stands over the page with: a panel 200 by 100 at the window's top left corner, plain or taking what is dropped on it.
#[derive(Clone, Copy)]
enum Panel {
    Plain,
    TakesDrops,
}

/// A window 400 by 300 that is one drop target from edge to edge, under a panel.
struct Page {
    canvas: SurfaceCanvas,
    log: Log,
}

fn token() -> MimeType {
    MimeType::from_static("application/x-token")
}

fn drop_box(name: &'static str, style: LayoutStyle, log: &Log) -> StyledContainer {
    let (hovers, drops) = (Rc::clone(log), Rc::clone(log));
    StyledContainer::new(style, |_| renderer_core::RectStyle::default(), vec![])
        .unwrap()
        .drop_target(
            DropTarget::new([token()]),
            move |at| {
                let said = match at {
                    Some(_) => "hovered",
                    None => "left",
                };
                hovers.borrow_mut().push(format!("{name} {said}"));
            },
            move |_, _, _| drops.borrow_mut().push(format!("{name} got it")),
        )
}

impl Page {
    fn new(
        panel: Panel,
        over: fn(Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Self {
        reset_layout_runtime();
        platform_core::take_window_commands();
        let log = Log::default();
        let canvas = {
            let log = Rc::clone(&log);
            SurfaceCanvas::new(Size::new(400.0, 300.0), move || {
                let content = drop_box("page", LayoutStyle::new().width(400.0).height(300.0), &log);
                let style = LayoutStyle::new().width(200.0).height(100.0);
                let panel = match panel {
                    Panel::Plain => box_item(Container::new(style, vec![])?),
                    Panel::TakesDrops => box_item(drop_box("panel", style, &log)),
                };
                let layer = over(vec![panel])?;
                Ok(box_item(Container::new(
                    LayoutStyle::new().flex_column(),
                    vec![box_item(content), layer],
                )?))
            })
            .unwrap()
        };
        canvas.resize(Size::new(400.0, 300.0));
        let _ = canvas.frame_commands();
        Self { canvas, log }
    }

    /// Hovers a drag at `(x, y)` and says whether the surface would take it there.
    fn hover(&self, (x, y): (f64, f64)) -> bool {
        self.canvas.dispatch_own(&Event::DragOver {
            x,
            y,
            offer: DragOffer::of(
                &DragData::new().with(token(), b"x".as_slice()),
                DragActions::Copy,
            ),
        });
        self.canvas
            .take_window_commands()
            .into_iter()
            .any(|command| matches!(command, WindowCommand::AcceptDrop(_)))
    }

    fn drop_at(&self, (x, y): (f64, f64)) {
        self.canvas.dispatch_own(&Event::Dropped {
            x,
            y,
            data: DroppedData {
                mime: token(),
                bytes: b"x".as_slice().into(),
                action: DropAction::Copy,
            },
        });
    }

    fn heard(&self) -> Vec<String> {
        self.log.take()
    }
}

fn layer(
    modality: Modality,
    content: Vec<Box<dyn LayoutItem>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Overlay::dismissable(
        LayoutStyle::new().flex_column(),
        |_: CloseRequest| {},
        modality,
        PressAway::Holds,
        || Ok(content),
    )?))
}

fn modal(content: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    layer(Modality::Modal, content)
}

fn modeless(content: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    layer(Modality::Modeless, content)
}

fn carried_label(content: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Overlay::click_through(
        LayoutStyle::new().flex_column(),
        || Ok(content),
    )?))
}

fn fixed(content: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(crate::FixedLayer::new(
        LayoutStyle::new().flex_column(),
        || Ok(content),
    )?))
}

#[test]
fn a_file_dragged_over_a_modal_layer_never_reaches_the_page_behind_it() {
    let page = Page::new(Panel::Plain, modal);
    assert!(!page.hover(ON_THE_PANEL));
    assert!(
        !page.hover(OFF_THE_PANEL),
        "the layer is the whole surface's"
    );
    page.drop_at(OFF_THE_PANEL);
    assert_eq!(page.heard(), Vec::<String>::new());
}

#[test]
fn a_drop_target_inside_a_modal_layer_takes_a_file_once() {
    let page = Page::new(Panel::TakesDrops, modal);
    assert!(page.hover(ON_THE_PANEL));
    page.drop_at(ON_THE_PANEL);
    assert_eq!(
        page.heard(),
        ["panel hovered", "panel left", "panel got it"]
    );
}

#[test]
fn a_file_crossing_from_the_page_onto_a_modeless_layer_leaves_the_page() {
    let page = Page::new(Panel::Plain, modeless);
    assert!(
        page.hover(OFF_THE_PANEL),
        "off its boxes the page is in use"
    );
    assert!(!page.hover(ON_THE_PANEL), "its own boxes cover the page");
    assert_eq!(page.heard(), ["page hovered", "page left"]);
}

#[test]
fn a_file_crossing_from_a_layer_onto_the_page_leaves_the_layer() {
    for over in [modeless, fixed] {
        let page = Page::new(Panel::TakesDrops, over);
        assert!(page.hover(ON_THE_PANEL));
        assert!(page.hover(OFF_THE_PANEL));
        page.drop_at(OFF_THE_PANEL);
        let heard = page.heard();
        assert_eq!(
            heard.iter().filter(|said| *said == "panel left").count(),
            1,
            "{heard:?}"
        );
        assert_eq!(heard.last().map(String::as_str), Some("page got it"));
    }
}

#[test]
fn a_file_goes_through_a_layer_that_takes_no_pointer() {
    let page = Page::new(Panel::Plain, carried_label);
    assert!(page.hover(ON_THE_PANEL));
}

#[test]
fn a_file_that_leaves_the_window_leaves_the_layer_it_was_over() {
    let page = Page::new(Panel::TakesDrops, modal);
    page.hover(ON_THE_PANEL);
    page.canvas.dispatch_own(&Event::DragLeft);
    assert_eq!(page.heard(), ["panel hovered", "panel left"]);
}
