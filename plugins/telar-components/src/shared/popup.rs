//! The panel a list opens in, beside what it belongs to and kept inside the surface, or on a sheet pinned to the bottom of the window while the surface is narrow: what it is painted in, how wide it is, and [`opened_panel`], which moves it between the two.

use std::cell::Cell;
use std::rc::Rc;
use telar::{
    Anchored, Border, Children, CloseRequest, ControlSize, Handler, LayoutError, LayoutItem,
    Movable, NodeId, Paint, PressAway, Rect, RectStyle, RwSignal, amend_surface, effect,
    on_cleanup, signal,
};

use crate::shared;
use crate::shared::floating_panel::{FloatingPanelProps, floating_panel};
use crate::shared::sheet::{Presentation, Scrim, Sheet, standing};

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

/// What an [`opened_panel`] is placed and drawn with.
#[derive(telar::Props)]
pub(crate) struct OpenedPanelProps {
    /// The size of the control it opens from, which its sheet's handle is drawn at.
    pub size: ControlSize,
    /// Where it floats, as a [`floating_panel`]'s does.
    pub anchored: Rc<dyn Fn() -> Anchored>,
    /// How wide it is while it floats.
    pub wide: PanelWidth,
    /// What it is painted in, in either form.
    pub paint: PanelPaint,
    /// Puts away the sheet.
    #[props(some, default)]
    pub dismiss: Option<Handler>,
    /// Receives the box `paint` is painted on now: the floating panel or the sheet.
    pub track_painted: RwSignal<Option<NodeId>>,
    /// The panel, built once whichever form it takes.
    #[props(default)]
    pub children: Children,
}

/// A panel opened from a control: a [`floating_panel`], or on a sheet pinned to the bottom of the window while the surface is narrow, moved from one to the other as the surface is resized while it is open.
pub(crate) fn opened_panel(props: OpenedPanelProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let OpenedPanelProps {
        size,
        anchored,
        wide,
        paint,
        dismiss,
        track_painted,
        children,
    } = props;
    let beside = {
        let paint = paint.clone();
        move |outlet| {
            let outlet = Cell::new(Some(outlet));
            floating_panel(
                FloatingPanelProps::props()
                    .anchored(Rc::clone(&anchored))
                    .wide(wide)
                    .paint(paint.clone())
                    .track_painted(signal(None))
                    .children(Children::one(move || {
                        Ok(outlet
                            .take()
                            .expect("a panel is shown in one box at a time"))
                    }))
                    .build(),
            )
        }
    };
    let sheet = Sheet {
        size,
        dismiss: Handler::from(move |_: CloseRequest| {
            if let Some(dismiss) = dismiss {
                dismiss.run();
            }
        }),
        press_away: PressAway::DismissesOnPress,
        scrim: Scrim::OnSheet,
        on_arrived: None,
    };
    let standing = standing(
        Movable::of(children)?,
        Presentation::now,
        beside,
        sheet,
        move |rect| paint.in_rect(rect),
    )?;
    let painted = standing.painted;
    effect(move || track_painted.set(painted.get()));
    on_cleanup(move || {
        if track_painted.peek() == painted.peek() {
            track_painted.set(None);
        }
    });
    Ok(standing.item)
}
