//! What the overlay says about the build: which failure its panel shows, whether that panel may be folded away, and what the indicator in the corner says.

use telar::Handler;
use telar::backend::{BuildError, BuildOutcome, GuestStop};

use super::Model;
use crate::build_indicator::BuildState;
use crate::strings::{
    self, APP_PANICKED, APP_PANICKED_HINT, APP_UNREADABLE, APP_UNREADABLE_HINT, BUILD_ERRORS,
    BUILD_FAILED, BUILD_FAILED_HINT, RELOAD_REFUSED, RELOAD_REFUSED_HINT,
};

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
pub(crate) fn panel_kind(model: Model) -> Option<bool> {
    failure(model)
        .filter(|failure| !is_folded(model, failure))
        .map(|failure| failure.foldable)
}

/// What the panel shows of the failure there is now, and nothing while there is none.
pub(crate) fn shown<T: Default>(model: Model, part: impl FnOnce(Failure) -> T) -> T {
    failure(model).map(part).unwrap_or_default()
}

/// The heading of the failure there is now.
pub(crate) fn title(failure: Failure) -> String {
    strings::text(failure.title)
}

/// What still runs, or what to do, under the heading.
pub(crate) fn hint(failure: Failure) -> String {
    strings::text(failure.hint)
}

/// The errors a build gave.
pub(crate) fn errors(failure: Failure) -> Vec<BuildError> {
    failure.errors
}

/// The whole report as text.
pub(crate) fn text(failure: Failure) -> String {
    failure.text
}

/// Folds away the panel of the failure there is now, for a panel that may be folded.
pub(crate) fn fold(model: Model, foldable: bool) -> Option<Handler> {
    foldable.then(|| Handler::from(move || model.folded.set(failure(model).map(text))))
}

/// What the indicator says now: a rebuild under way first, then a failure whose panel is folded, then a reload that just landed.
pub(crate) fn indicator_state(model: Model) -> BuildState {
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
