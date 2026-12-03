//! What the overlay says about the build: the panel of a failure, centered over the app where it can be read while the app keeps running, and the indicator in the corner that says a rebuild is under way, that one loaded, or that a failure's panel was folded away.

use telar::{
    AlignItems, BuildError, BuildOutcome, GuestStop, JustifyContent, LayoutError, LayoutItem,
    LayoutStyle, Reactive, ReactiveList, SizeDimension, box_item, effect, set_display,
};

use super::Model;
use crate::build_indicator::{BuildIndicatorProps, BuildState, build_indicator};
use crate::failure_panel::{FailurePanelProps, failure_panel};
use crate::strings::{
    self, APP_PANICKED, APP_PANICKED_HINT, APP_UNREADABLE, APP_UNREADABLE_HINT, BUILD_ERRORS,
    BUILD_FAILED, BUILD_FAILED_HINT, RELOAD_REFUSED, RELOAD_REFUSED_HINT,
};
use crate::workbench::WORKBENCH_GRID;

/// How wide the panel of a failure may get: a line of code and its message, not the whole window.
const PANEL_MAX_WIDTH: f32 = 640.0;
/// How much of the height it may take, the rest of the app showing around it.
const PANEL_MAX_HEIGHT: f32 = 0.7;

/// What failed, as the panel says it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Failure {
    title: &'static str,
    hint: &'static str,
    errors: Vec<BuildError>,
    text: String,
    /// Whether the app keeps running something while it shows, so the panel may be folded away.
    foldable: bool,
}

/// What is wrong now: what the latest build came to first, since a build that compiles is what gets the app running again, then why the app stopped.
pub(crate) fn failure(model: Model) -> Option<Failure> {
    let built = model.build.with(|build| match build {
        BuildOutcome::Failed(report) => Some(Failure {
            title: BUILD_FAILED,
            hint: BUILD_FAILED_HINT,
            errors: report.errors.clone(),
            text: report.text.clone(),
            foldable: true,
        }),
        BuildOutcome::Refused(reason) => Some(Failure {
            title: RELOAD_REFUSED,
            hint: RELOAD_REFUSED_HINT,
            errors: Vec::new(),
            text: reason.clone(),
            foldable: true,
        }),
        BuildOutcome::Loaded => None,
    });
    built.or_else(|| {
        model.app_stop.with(|stop| match stop {
            Some(GuestStop::Panicked(panic)) => Some(Failure {
                title: APP_PANICKED,
                hint: APP_PANICKED_HINT,
                errors: Vec::new(),
                text: panic.to_string(),
                foldable: false,
            }),
            Some(GuestStop::Unreadable(error)) => Some(Failure {
                title: APP_UNREADABLE,
                hint: APP_UNREADABLE_HINT,
                errors: Vec::new(),
                text: error.clone(),
                foldable: false,
            }),
            None => None,
        })
    })
}

/// Whether `failure` is the one whose panel was folded away: a different one opens it again.
fn is_folded(model: Model, failure: &Failure) -> bool {
    failure.foldable
        && model
            .folded
            .with(|folded| folded.as_deref() == Some(&failure.text))
}

/// Whether the panel shows, and whether it may be folded: a panel is built again only when that changes, and otherwise follows the failure it shows.
fn panel_kind(model: Model) -> Option<bool> {
    failure(model)
        .filter(|failure| !is_folded(model, failure))
        .map(|failure| failure.foldable)
}

/// The panel centered over the app while the inspector is closed.
pub(super) fn over_app(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    panel_while(
        centered(LayoutStyle::new().absolute_fill()),
        move || panel_kind(model).filter(|_| !model.inspector_open.get()),
        model,
    )
}

/// The panel centered in the room the inspector drawer leaves.
pub(super) fn beside_drawer(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    panel_while(
        centered(LayoutStyle::column().flex_grow(1.0).min_height(0.0)),
        move || panel_kind(model),
        model,
    )
}

/// The panel in a box of `style` that is out of the layout while there is no panel, so the room it fills takes no press from what lies under it.
fn panel_while(
    style: LayoutStyle,
    kind: impl Fn() -> Option<bool> + 'static,
    model: Model,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let kind = std::rc::Rc::new(kind);
    let list = ReactiveList::with_style(
        style,
        {
            let kind = kind.clone();
            move || kind().into_iter().collect()
        },
        |foldable: &bool| *foldable,
        move |foldable| panel(model, foldable),
    )?;
    let node = list.layout_node();
    effect(move || set_display(node, kind().is_some()));
    Ok(box_item(list))
}

/// The box it is centered in: it claims no pointer, so a press beside the panel is the app's.
fn centered(style: LayoutStyle) -> LayoutStyle {
    style
        .flex_column()
        .align_items(AlignItems::CENTER)
        .justify_content(JustifyContent::CENTER)
        .padding_all(WORKBENCH_GRID * 2.0)
}

/// The panel of whatever failure is shown, following it as it changes.
fn panel(model: Model, foldable: bool) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let read = move |part: fn(Failure) -> String| {
        Reactive::of(move || failure(model).map(part).unwrap_or_default())
    };
    let props = FailurePanelProps::props()
        .title(read(|failure| strings::text(failure.title)))
        .hint(read(|failure| strings::text(failure.hint)))
        .errors(Reactive::of(move || {
            failure(model)
                .map(|failure| failure.errors)
                .unwrap_or_default()
        }))
        .text(read(|failure| failure.text))
        .on_open(|spot: telar::SourceSpot| {
            telar::open_source(&spot);
        });
    let props = match foldable {
        true => props.on_fold(move || {
            model.folded.set(failure(model).map(|failure| failure.text));
        }),
        false => props,
    };
    let panel = failure_panel(props.build())?;
    telar::place_item(panel.layout_node(), |style| {
        style
            .width(SizeDimension::Percent(1.0))
            .max_width(PANEL_MAX_WIDTH)
            .max_height(SizeDimension::Percent(PANEL_MAX_HEIGHT))
    });
    Ok(panel)
}

/// What the indicator says now: a rebuild under way first, then a failure whose panel is folded, then a reload that just landed.
fn state(model: Model) -> BuildState {
    if model.building.get() {
        return BuildState::Building;
    }
    if let Some(failure) = failure(model).filter(|failure| is_folded(model, failure)) {
        return BuildState::Folded(match failure.errors.len() {
            0 => strings::text(failure.title),
            count => strings::text_args(BUILD_ERRORS, &[("count", &count.to_string())]),
        });
    }
    match model.reloaded.get() {
        true => BuildState::Reloaded,
        false => BuildState::Quiet,
    }
}

/// The indicator, above the stats in their corner.
pub(super) fn indicator(model: Model) -> Result<Box<dyn LayoutItem>, LayoutError> {
    build_indicator(
        BuildIndicatorProps::props()
            .state(Reactive::of(move || state(model)))
            .on_unfold(move || model.folded.set(None))
            .build(),
    )
}
