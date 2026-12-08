//! The room a dialog's card may take, which `dialog`, `drawer` and `command_menu` share.

use telar::{NodeId, RwSignal, Size, signal};

/// How much of the window a dialog's card may take, read from the backdrop the card stands on, whose node is written into [`backdrop`](Self::backdrop) as it is built, so it follows the window as it is resized and is right from the first layout of the backdrop.
#[derive(Clone, Copy)]
pub(crate) struct Room(RwSignal<Option<NodeId>>);

impl Room {
    pub(crate) fn new() -> Self {
        Self(signal(None))
    }

    pub(crate) fn backdrop(self) -> RwSignal<Option<NodeId>> {
        self.0
    }

    /// What is left of the backdrop after `inset` on each side, subscribing the caller to it; unbounded until the backdrop has been laid out.
    pub(crate) fn inside(self, inset: f32) -> Size {
        self.measured(inset)
            .unwrap_or(Size::new(f32::MAX, f32::MAX))
    }

    /// [`inside`](Self::inside), or `None` until the backdrop has been laid out: for a size worked out as a share of the room, which has nothing to be a share of before then.
    pub(crate) fn measured(self, inset: f32) -> Option<Size> {
        self.0
            .get()
            .and_then(telar::track_layout)
            .map(|rect| rect.get())
            .filter(|rect| rect.width > 0.0 && rect.height > 0.0)
            .map(|rect| {
                Size::new(
                    (rect.width - inset * 2.0).max(0.0),
                    (rect.height - inset * 2.0).max(0.0),
                )
            })
    }
}
