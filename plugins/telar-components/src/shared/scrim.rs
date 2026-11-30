//! The room a dialog's card may take, which `dialog`, `drawer` and `command_palette` share, and the dismissable layer `command_palette` is built in.

use telar::{
    Container, Handler, LayoutError, LayoutItem, LayoutStyle, NodeId, Overlay, PressAway,
    ReactiveList, RwSignal, Size, box_item, children, signal,
};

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
        let laid_out = self
            .0
            .get()
            .and_then(telar::track_layout)
            .map(|rect| rect.get())
            .filter(|rect| rect.width > 0.0 && rect.height > 0.0);
        match laid_out {
            Some(rect) => Size::new(
                (rect.width - inset * 2.0).max(0.0),
                (rect.height - inset * 2.0).max(0.0),
            ),
            None => Size::new(f32::MAX, f32::MAX),
        }
    }
}

/// A dialog over a scrim, built by `build_inner` each time `open` turns true and taken out as it turns false, so what it holds starts over on every open and what has to last is held by the caller. `build_inner` gets the handler that closes it and runs `on_close`, which Escape, Back and a press on the scrim run as well.
pub(crate) fn scrim_overlay(
    open: RwSignal<bool>,
    on_close: Option<Handler>,
    build_inner: impl Fn(Handler) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let dismiss = Handler::from(move || {
        open.set(false);
        if let Some(on_close) = &on_close {
            on_close.run();
        }
    });
    let list = ReactiveList::new(
        move || vec![open.get()],
        |open: &bool| *open,
        move |open| -> Result<Box<dyn LayoutItem>, LayoutError> {
            if !open {
                return Ok(box_item(Container::new(
                    LayoutStyle::new().width(0.0).height(0.0),
                    vec![],
                )?));
            }
            let dismiss = dismiss.clone();
            let overlay = Overlay::dismissable(
                LayoutStyle::column(),
                dismiss.clone(),
                PressAway::Dismisses,
                || Ok(children![build_inner(dismiss)?]),
            )?;
            Ok(box_item(overlay))
        },
        0.0,
    )?;
    Ok(box_item(list))
}
