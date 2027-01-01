//! What every overlay over the whole window stands against: the room a dialog's card may take, which `dialog`, `drawer` and `command_menu` share, and the part of the window the system keeps for itself, its status and navigation bars, a notch, the on-screen keyboard while it is up, which a scrim covers and what a panel holds keeps clear of.

use telar::{
    NodeId, RwSignal, Side, Size, signal, use_direction, use_direction_at, use_safe_area_insets,
};

/// How much of the window a dialog's card may take, read from the backdrop the card stands on, whose node is written into [`backdrop`](Self::backdrop) as it is built, so it follows the window as it is resized and is right from the first layout of the backdrop. The backdrop covers the whole window; the room is what of it the system leaves to the app.
#[derive(Clone, Copy)]
pub(crate) struct Room(RwSignal<Option<NodeId>>);

impl Room {
    pub(crate) fn new() -> Self {
        Self(signal(None))
    }

    pub(crate) fn backdrop(self) -> RwSignal<Option<NodeId>> {
        self.0
    }

    /// What is left of the backdrop after the system's insets and `inset` on each side, subscribing the caller to both; unbounded until the backdrop has been laid out.
    pub(crate) fn inside(self, inset: f32) -> Size {
        self.measured(inset)
            .unwrap_or(Size::new(f32::MAX, f32::MAX))
    }

    /// [`inside`](Self::inside), or `None` until the backdrop has been laid out: for a size worked out as a share of the room, which has nothing to be a share of before then.
    pub(crate) fn measured(self, inset: f32) -> Option<Size> {
        let kept = Clear::kept(self.0.get());
        self.0
            .get()
            .and_then(telar::layout_signal)
            .map(|rect| rect.get())
            .filter(|rect| rect.width > 0.0 && rect.height > 0.0)
            .map(|rect| {
                Size::new(
                    (rect.width - kept.start - kept.end - inset * 2.0).max(0.0),
                    (rect.height - kept.top - kept.bottom - inset * 2.0).max(0.0),
                )
            })
    }
}

/// A distance in from each edge of a box, its start and end the way the box reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Clear {
    pub top: f32,
    pub bottom: f32,
    pub start: f32,
    pub end: f32,
}

impl Clear {
    /// How far in from each edge of the window the system keeps it for itself, as the box `node` names reads its start and end, or as the window does while there is no box yet; read reactively, so it follows a rotation and a bar coming or going.
    pub(crate) fn kept(node: Option<NodeId>) -> Self {
        let insets = use_safe_area_insets();
        let rtl = node.map_or_else(use_direction, use_direction_at).is_rtl();
        let (start, end) = match rtl {
            true => (insets.right, insets.left),
            false => (insets.left, insets.right),
        };
        Self {
            top: insets.top,
            bottom: insets.bottom,
            start,
            end,
        }
    }

    /// The distance in from the edge on `side`.
    pub(crate) fn on(self, side: Side) -> f32 {
        match side {
            Side::Above => self.top,
            Side::Below => self.bottom,
            Side::Start => self.start,
            Side::End => self.end,
        }
    }

    /// The same, with nothing in from the edge on `side`.
    pub(crate) fn without(self, side: Side) -> Self {
        match side {
            Side::Above => Self { top: 0.0, ..self },
            Side::Below => Self {
                bottom: 0.0,
                ..self
            },
            Side::Start => Self { start: 0.0, ..self },
            Side::End => Self { end: 0.0, ..self },
        }
    }

    /// `by` further in on every edge.
    pub(crate) fn plus(self, by: f32) -> Self {
        Self {
            top: self.top + by,
            bottom: self.bottom + by,
            start: self.start + by,
            end: self.end + by,
        }
    }
}
