//! A preview put on a canvas of its own: what it is built against, and what follows it while it is there.

use std::rc::Rc;

use telar::preview::host::mount_preview;
use telar::preview::{CaughtFailures, PreviewContext, PreviewEntry};
use telar::{LayoutError, LayoutItem, NestedCanvas, RwSignal, Size, Template, on_cleanup};
use telar_devtools::CanvasPanels;

use super::guides::GridCanvas;
use super::states::Failure;
use super::{env, inspected};
use crate::interactions;
use crate::state::WorkshopState;

/// The selected preview about to be mounted, the action log emptied for it and its args as they were left.
#[derive(Clone)]
pub(crate) struct Mount {
    pub(super) state: WorkshopState,
    pub(super) entry: PreviewEntry,
    pub(super) ctx: PreviewContext,
}

impl Mount {
    pub(super) fn start(state: &WorkshopState, entry: PreviewEntry) -> Result<Self, Failure> {
        let actions = state.actions();
        actions.clear();
        let args = state.args(&entry);
        args.restore();
        let ctx = PreviewContext::for_entry_with(&entry, args)?.with_actions(actions);
        Ok(Self {
            state: state.clone(),
            entry,
            ctx,
        })
    }

    /// Mounts the preview on a new canvas over what `grid` builds for it, with what `failure` builds in its place once it fails, and has its play, the inspection and the panels follow the canvas until what this is called in goes.
    pub(super) fn canvas(
        &self,
        custom_room: RwSignal<Option<Size>>,
        grid: Template<GridCanvas>,
        failure: Template<Failure>,
    ) -> Result<Rc<NestedCanvas>, LayoutError> {
        let (state, entry) = (&self.state, self.entry);
        let failures = CaughtFailures::default();
        let caught = failures.clone();
        let lined = GridCanvas::default();
        let canvas = env::canvas(state, &entry, &self.ctx, custom_room, || {
            mount_preview(
                &entry,
                self.ctx.clone(),
                failed(failure, move |failure| caught.record(failure)),
                None,
                grid.build(Rc::clone(&lined))?.pop(),
            )
        })?;
        interactions::drive(state, &entry, self.ctx.clone(), &canvas, failures);
        lined.get_or_init(|| Rc::downgrade(&canvas));
        let following = state
            .inspection()
            .follow(inspected::PreviewOnly(Rc::clone(&canvas)));
        let telling = state.panels().follow(CanvasPanels::of(&canvas));
        on_cleanup(move || drop((following, telling)));
        Ok(canvas)
    }
}

/// What a canvas puts in place of a preview that failed: the one component `card` holds, once `caught` is told of the failure.
pub(crate) fn failed(
    card: Template<Failure>,
    caught: impl Fn(&telar::BuildFailure) + 'static,
) -> impl Fn(telar::BuildFailure) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static {
    let card = card.keep();
    move |failure| {
        caught(&failure);
        let mut built = card.build(failure.into())?;
        Ok(built.pop().expect("the card of a failure is written"))
    }
}
