//! [`window_edges`]: the handles a window drawn without decorations is resized by.

use crate::shared::resize::CORNER_REACH;
use telar::{
    Container, Direction, LayoutError, LayoutItem, LayoutStyle, Reactive, RectStyle,
    StyledContainer, WindowEdge, box_item, peek_direction,
};

/// How far in from the window's border an edge handle reaches.
const REACH: f32 = 4.0;

/// Handles along every edge and corner of the window, each asking the platform for an interactive resize from where it is pressed, with the pointer shape that says which way it pulls.
///
/// For a window opened without decorations, which the window system then gives no border to resize it by. Place it last among the children of the window's root, so it lies over everything the root holds; outside the handles the pointer reaches whatever is under them.
#[telar::component]
pub fn window_edges() -> Result<Box<dyn LayoutItem>, LayoutError> {
    let handles = WindowEdge::ALL
        .into_iter()
        .map(handle)
        .collect::<Result<Vec<_>, _>>()?;
    let layer = Container::new(LayoutStyle::new().absolute_fill(), handles)?.input_transparent();
    Ok(box_item(layer))
}

fn handle(edge: WindowEdge) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let handle = StyledContainer::new(placed(edge), |_| RectStyle::default(), Vec::new())?
        .cursor(Reactive::of(move || {
            as_drawn(edge, peek_direction()).cursor()
        }))
        .on_drag(move |_, _| telar::window::drag_resize(as_drawn(edge, peek_direction())));
    Ok(box_item(handle))
}

/// Where the handle for `edge` sits, with west and east written as the start and end of a left-to-right line; [`as_drawn`] says which edge it is under the direction actually laid out.
fn placed(edge: WindowEdge) -> LayoutStyle {
    let style = LayoutStyle::new().absolute();
    let style = match edge {
        WindowEdge::North | WindowEdge::NorthWest | WindowEdge::NorthEast => style.inset_top(0.0),
        WindowEdge::South | WindowEdge::SouthWest | WindowEdge::SouthEast => {
            style.inset_bottom(0.0)
        }
        WindowEdge::West | WindowEdge::East => {
            style.inset_top(CORNER_REACH).inset_bottom(CORNER_REACH)
        }
    };
    let style = match edge {
        WindowEdge::West | WindowEdge::NorthWest | WindowEdge::SouthWest => style.inset_start(0.0),
        WindowEdge::East | WindowEdge::NorthEast | WindowEdge::SouthEast => style.inset_end(0.0),
        WindowEdge::North | WindowEdge::South => {
            style.inset_start(CORNER_REACH).inset_end(CORNER_REACH)
        }
    };
    match edge {
        WindowEdge::North | WindowEdge::South => style.height(REACH),
        WindowEdge::West | WindowEdge::East => style.width(REACH),
        _ => style.width(CORNER_REACH).height(CORNER_REACH),
    }
}

/// The edge of the window the handle [`placed`] for `edge` lies on when the line runs `direction`.
fn as_drawn(edge: WindowEdge, direction: Direction) -> WindowEdge {
    if direction != Direction::Rtl {
        return edge;
    }
    match edge {
        WindowEdge::West => WindowEdge::East,
        WindowEdge::East => WindowEdge::West,
        WindowEdge::NorthWest => WindowEdge::NorthEast,
        WindowEdge::NorthEast => WindowEdge::NorthWest,
        WindowEdge::SouthWest => WindowEdge::SouthEast,
        WindowEdge::SouthEast => WindowEdge::SouthWest,
        WindowEdge::North | WindowEdge::South => edge,
    }
}

#[cfg(test)]
#[path = "window_edges.test.rs"]
mod tests;
