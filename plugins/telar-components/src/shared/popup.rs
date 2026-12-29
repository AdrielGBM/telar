//! The panel a list opens in, beside what it belongs to and kept inside the surface, or on a sheet pinned to the bottom of the window while the surface is narrow: what it is painted in and how wide it is.

use telar::{Border, Handler, Paint, Rect, RectStyle, amend_surface};

use crate::shared;

/// What a panel is painted in, floating or on a sheet: the theme's surface inside its border, in the corner its component's tokens name, as the caller's `style` amends it.
#[derive(Clone)]
pub(crate) struct PanelPaint {
    radius: fn() -> f32,
    style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

impl PanelPaint {
    pub(crate) fn new(
        radius: fn() -> f32,
        style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    ) -> Self {
        Self { radius, style }
    }

    /// The panel's corner, read reactively, before the caller amends it.
    pub(crate) fn radius(&self) -> f32 {
        (self.radius)()
    }

    /// The caller's amendment.
    pub(crate) fn style(&self) -> Option<Handler<fn(RectStyle, Rect) -> RectStyle>> {
        self.style
    }

    fn in_rect(&self, rect: Rect) -> RectStyle {
        let panel = RectStyle::filled(shared::surface(), self.radius())
            .with_border(Border::uniform(shared::border(), shared::border_width()));
        amend_surface(panel, rect, &self.style)
    }

    /// The fill laid over the panel standing in `rect`, which the strips at the ends of its list are drawn in, so the rows pass under them as under the panel, a gradient's included.
    pub(crate) fn fill(&self, rect: Rect) -> Paint {
        self.in_rect(rect)
            .fill
            .unwrap_or_else(|| shared::surface().into())
    }
}

/// How wide a floating panel is.
#[derive(Clone, Copy)]
pub(crate) enum PanelWidth {
    /// As wide as this, whatever its rows say: a select's list, lined up under its field.
    Exactly(f32),
    /// As wide as its widest row, and never narrower than this: a menu, whose rows say what they say in full. Never wider than the room the panel has.
    AtLeast(f32),
}
