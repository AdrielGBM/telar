use geometry_core::{Rect, Size};
use layout_core::{JustifyContent, LayoutStyle};
use reactive_core::{RwSignal, signal};
use renderer_core::RectStyle;

use crate::layout_item::{LayoutItem, box_item};
use crate::{Container, FixedLayer, Overlay, StyledContainer, SurfaceCanvas};

const SURFACE: Size = Size::new(400.0, 300.0);

fn paint(style: LayoutStyle) -> Box<dyn LayoutItem> {
    box_item(StyledContainer::new(style, |_| RectStyle::default(), Vec::new()).unwrap())
}

/// A 400 by 300 surface holding a page, and over it, while `open` says so, a modal whose scrim fills the surface and holds a panel 100 tall pinned to its bottom edge.
fn with_sheet(open: RwSignal<bool>) -> Result<Box<dyn LayoutItem>, layout_core::LayoutError> {
    let sheet = crate::fragment(
        move || match open.get() {
            true => vec![()],
            false => Vec::new(),
        },
        |_: &()| (),
        |()| {
            let overlay = Overlay::new(LayoutStyle::column(), || {
                let scrim = StyledContainer::new(
                    LayoutStyle::column()
                        .flex_grow(1.0)
                        .justify_content(JustifyContent::END),
                    |_| RectStyle::default(),
                    vec![paint(
                        LayoutStyle::new()
                            .width(layout_core::SizeDimension::Percent(1.0))
                            .height(100.0),
                    )],
                )?;
                Ok(vec![box_item(scrim)])
            })?;
            Ok(box_item(overlay))
        },
        0.0,
    );
    Ok(box_item(Container::from_slots(
        LayoutStyle::column(),
        vec![sheet],
    )?))
}

fn canvas(
    build: impl FnOnce() -> Result<Box<dyn LayoutItem>, layout_core::LayoutError>,
) -> SurfaceCanvas {
    let canvas = SurfaceCanvas::new(Size::ZERO, build).unwrap();
    canvas.resize(SURFACE);
    canvas
}

fn overlaid(canvas: &SurfaceCanvas) -> Vec<Rect> {
    canvas.relayout_if_dirty();
    canvas.overlaid_boxes()
}

#[test]
fn a_scrim_that_fills_the_surface_is_looked_through_to_the_panel_standing_on_it() {
    let mut open = None;
    let canvas = canvas(|| {
        let shown = signal(false);
        open = Some(shown);
        with_sheet(shown)
    });
    let open = open.unwrap();
    assert_eq!(overlaid(&canvas), Vec::<Rect>::new(), "nothing is open");

    canvas.with_entered(|| open.set(true));
    assert_eq!(overlaid(&canvas), vec![Rect::new(0.0, 200.0, 400.0, 100.0)]);

    canvas.with_entered(|| open.set(false));
    assert_eq!(
        overlaid(&canvas),
        Vec::<Rect>::new(),
        "closed, it draws nothing"
    );
}

#[test]
fn a_fixed_layer_reports_the_bars_it_holds_and_not_the_surface_it_spans() {
    let canvas = canvas(|| {
        let layer = FixedLayer::new(LayoutStyle::column(), || {
            Ok(vec![paint(
                LayoutStyle::new()
                    .width(layout_core::SizeDimension::Percent(1.0))
                    .height(48.0),
            )])
        })?;
        Ok(box_item(Container::new(
            LayoutStyle::column(),
            vec![box_item(layer)],
        )?))
    });
    assert_eq!(overlaid(&canvas), vec![Rect::new(0.0, 0.0, 400.0, 48.0)]);
}

#[test]
fn a_sheet_open_in_a_nested_canvas_is_placed_where_its_frame_shows_it() {
    let nested = std::rc::Rc::new(
        crate::NestedCanvas::new(Size::new(200.0, 150.0), || with_sheet(signal(true))).unwrap(),
    );
    let canvas = canvas(move || {
        let frame = crate::SurfaceFrame::sized(nested, LayoutStyle::new())?;
        Ok(box_item(Container::new(
            LayoutStyle::column().padding_top(100.0).padding_left(100.0),
            vec![box_item(frame)],
        )?))
    });

    assert_eq!(
        overlaid(&canvas),
        vec![Rect::new(100.0, 150.0, 200.0, 100.0)],
        "the sheet along the bottom of the 200 by 150 canvas, at the frame's place"
    );
}
