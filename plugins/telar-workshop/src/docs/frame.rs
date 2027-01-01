//! A preview as the Docs page shows it: on a canvas of its own, as wide as the page and as tall as what it draws, in the environment the toolbar sets, and mounted afresh on a remount.

use telar::preview::host::mount_preview;
use telar::preview::{Layout, PreviewContext, PreviewEntry};
use telar::{
    Container, LayoutError, LayoutItem, LayoutStyle, Lazy, Region, SizeDimension, StyledContainer,
    SurfaceFrame, ViewRange, box_item, children, effect, scroll_progress_signal, signal,
};
use telar_devtools::{WORKBENCH_GRID, workbench_card};

use crate::canvas::env;
use crate::canvas::failure_card::{FailureCardProps, failure_card};
use crate::canvas::states::Failure;
use crate::state::WorkshopState;

/// The height a canvas has before what it draws is measured, and the least it is ever given.
const MIN_HEIGHT: f32 = WORKBENCH_GRID * 12.0;
/// A fullscreen preview fills whatever it is given, so it has no height of its own to measure.
const FULLSCREEN_HEIGHT: f32 = WORKBENCH_GRID * 45.0;
const BORDER: f32 = 1.0;

/// `entry` mounted the first time its place on the page scrolls into view, and kept from then on.
pub(super) fn lazy(
    state: &WorkshopState,
    entry: PreviewEntry,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let seen = signal(false);
    let building = state.clone();
    let deferred = Lazy::new(
        LayoutStyle::column(),
        move || seen.get(),
        move || Ok(vec![eager(&building, entry)?]),
    )?;
    let slot = Container::new(
        LayoutStyle::column().min_height(MIN_HEIGHT),
        children![deferred],
    )?;
    let progress = scroll_progress_signal(slot.layout_node(), ViewRange::Cover);
    effect(move || {
        if progress.get() > 0.0 {
            seen.set_if_changed(true);
        }
    });
    Ok(box_item(slot))
}

/// `entry` mounted as the page is built.
pub(super) fn eager(
    state: &WorkshopState,
    entry: PreviewEntry,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let counted = state.clone();
    let mounting = state.clone();
    let mounts = Region::new(
        LayoutStyle::column(),
        move || counted.remounts(),
        move |_| mount(&mounting, entry),
    )?;
    Ok(box_item(mounts))
}

fn mount(state: &WorkshopState, entry: PreviewEntry) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ctx = match PreviewContext::for_entry_with(&entry, state.args(&entry)) {
        Ok(ctx) => ctx.with_actions(state.actions()),
        Err(error) => return failed(state, entry, error.into()),
    };
    let drawn = signal(MIN_HEIGHT);
    let failing = state.clone();
    let mounted = ctx.clone();
    let surface = env::canvas_unframed(state, &entry.canvas_env(), &ctx, move || {
        mount_preview(
            &entry,
            mounted,
            move |failure| failed(&failing, entry, failure.into()),
            Some(drawn),
            None,
        )
    })?;
    let frame = SurfaceFrame::filling(
        surface,
        LayoutStyle::new()
            .grow(1.0)
            .min_height(0.0)
            .width(SizeDimension::Percent(1.0)),
    )?;
    let fixed = (entry.layout == Layout::Fullscreen).then(|| {
        entry
            .canvas_env()
            .viewport
            .map_or(FULLSCREEN_HEIGHT, |size| size.height)
    });
    let height = move || fixed.unwrap_or_else(|| drawn.get().max(MIN_HEIGHT));
    let box_style = move || {
        LayoutStyle::column()
            .shrink(0.0)
            .pad(BORDER)
            .height(height() + 2.0 * BORDER)
    };
    let framed = StyledContainer::new(box_style(), |_| workbench_card(), children![frame])?
        .styled_by(box_style);
    Ok(box_item(framed))
}

fn failed(
    state: &WorkshopState,
    entry: PreviewEntry,
    failure: Failure,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    failure_card(
        FailureCardProps::props()
            .state(state.clone())
            .entry(entry)
            .failure(failure)
            .build(),
    )
}

/// A preview as the page shows it: mounted as the page is built, or, `lazy`, the first time its place scrolls into view.
#[telar::component]
pub(super) fn preview_frame(
    state: WorkshopState,
    entry: PreviewEntry,
    #[props(default)] lazy: bool,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    match lazy {
        true => self::lazy(&state, entry),
        false => eager(&state, entry),
    }
}
