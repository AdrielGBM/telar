//! Play functions: scripted interactions against a mounted preview, each step logged with the frame it left behind.

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use reactive_core::{OwnerId, dispose_owner, owner_scope};

use crate::testing::{CaughtFailures, PlayError, PlayResult, Visitor};
use crate::{
    BuildFailure, Color, IntoDestination, LayoutError, LayoutItem, LayoutStyle, NestedCanvas, Size,
    Text, TextStyle, focus,
};

use super::a11y::{self, Severity};
use super::actions::written_address;
use super::host::{Args, mount_preview};
use super::{ActionLog, Frame, PreviewContext, PreviewEntry};

/// A mounted preview a play drives: what [`PreviewEntry::play`] is handed, and what a host or a test mounts to run it.
///
/// The preview is mounted the way a workshop canvas mounts it — on a surface of its own, inside an error boundary, on its page — so its focus, overlays and environment are its own and a play sees what a person would. A play is a [`Visitor`] of that canvas, so everything a visitor does and expects is called on it directly, and adds what only a preview has: its [actions](Self::expect_action), the [links followed](Self::expect_followed) on it and its [accessibility check](Self::expect_accessible).
///
/// ```ignore
/// preview!(button: ButtonProps, "Counting presses", |p| counting_button(p))
///     .play(|canvas| {
///         canvas.click(by_role(Role::Button).named("Pressed 0 times"))?;
///         canvas.expect_text("Pressed 1 times")?;
///         canvas.expect_action("on_press", 1)
///     })
/// ```
pub type Play = Visitor<PlayedPreview>;

/// The preview a [`Play`] is of, and what it was mounted with.
pub struct PlayedPreview {
    entry: PreviewEntry,
    ctx: PreviewContext,
    replaying: Option<usize>,
    canvas: Rc<NestedCanvas>,
    // Declared last so it drops last: the canvas is let go before what built it.
    _mounted: Option<OwnedScope>,
}

/// A preview's play: the fn that scripts interactions against it.
pub type PlayFn = fn(&mut Play) -> PlayResult;

impl Play {
    /// The canvas size a preview that declares none, by a viewport or a surface, is mounted at.
    pub const DEFAULT_VIEWPORT: Size = Size::new(800.0, 600.0);

    /// Mounts `entry` with its args at their defaults, held in memory only, so a play starts from the same canvas whatever ran before it; at the size its [`canvas_env`](PreviewEntry::canvas_env) declares, or [`DEFAULT_VIEWPORT`](Self::DEFAULT_VIEWPORT).
    pub fn mount(entry: &PreviewEntry) -> Result<Self, PlayError> {
        Self::mount_in_owner(entry, Self::DEFAULT_VIEWPORT, || {
            PreviewContext::for_entry_with(entry, Args::in_memory_for(entry))
                .map_err(|error| PlayError::new(error.to_string()))
        })
    }

    /// Mounts `entry` against `ctx`, sharing its args, action log and globals with whoever made it — a workshop running a play on the canvas its controls set. `viewport` is the size while the globals name none.
    pub fn mount_with(
        entry: &PreviewEntry,
        ctx: PreviewContext,
        viewport: Size,
    ) -> Result<Self, PlayError> {
        Self::mount_in_owner(entry, viewport, || Ok(ctx))
    }

    /// Drives `canvas`, on which a host already mounted `entry` against `ctx` its own way — a workshop canvas, with its own card for a build that fails — rather than mounting one; the host's failure handler records into `failures`.
    ///
    /// The canvas is left as it is, neither resized nor settled, so a host runs the play once the canvas has the size it shows it at. A failure recorded before [`run`](Self::run) fails the run.
    pub fn attach(
        entry: &PreviewEntry,
        ctx: PreviewContext,
        canvas: Rc<NestedCanvas>,
        failures: CaughtFailures,
    ) -> Self {
        let visited = PlayedPreview {
            entry: *entry,
            ctx,
            replaying: None,
            canvas: Rc::clone(&canvas),
            _mounted: None,
        };
        Self::on_canvas(canvas, failures, visited)
    }

    fn mount_in_owner(
        entry: &PreviewEntry,
        viewport: Size,
        ctx: impl FnOnce() -> Result<PreviewContext, PlayError>,
    ) -> Result<Self, PlayError> {
        crate::backend::init_default_text_metrics();
        let failures = CaughtFailures::default();
        let (built, mounted) = OwnedScope::run(|| {
            let ctx = ctx()?;
            let canvas = canvas(entry, &ctx, viewport, &failures)?;
            Ok::<_, PlayError>((ctx, canvas))
        });
        let (ctx, canvas) = built?;
        let mut play = Self::attach(entry, ctx, canvas, failures);
        play.visited._mounted = Some(mounted);
        play.settle_now();
        play.built()?;
        Ok(play)
    }

    /// Runs the entry's play function, if it has one, against this canvas.
    ///
    /// An error the function returns without a step having failed — a check of its own — is logged as a last step, so the log always ends on why the play stopped.
    pub fn run(&mut self) -> PlayResult {
        let Some(play) = self.visited.entry.play else {
            return Ok(());
        };
        let args = self.visited.ctx.args().clone();
        let outcome = args.driven(|| self.built().and_then(|()| play(self)));
        if let Err(error) = &outcome
            && self
                .steps()
                .last()
                .is_none_or(|step| step.outcome.as_ref().err() != Some(error))
        {
            let _ = self.step(String::from("play"), outcome.clone());
        }
        outcome
    }

    /// The preview being played.
    pub fn entry(&self) -> &PreviewEntry {
        &self.visited.entry
    }

    /// The canvas's args, action log and globals.
    pub fn ctx(&self) -> &PreviewContext {
        &self.visited.ctx
    }

    /// The log the preview's callbacks record their calls in.
    pub fn actions(&self) -> ActionLog {
        self.visited.ctx.actions()
    }

    /// The surface the preview is mounted on, for a host that shows or inspects it.
    pub fn canvas(&self) -> &Rc<NestedCanvas> {
        &self.visited.canvas
    }

    /// The [`a11y::check`] findings for the canvas now, and the [`a11y::check_focus`] findings as the keyboard reaches each of its stops, without the rules the entry ignores.
    ///
    /// The stops are walked on a copy of the preview mounted with the same args, environment and size, and its play run again if this one has taken steps, so a handler that runs as focus arrives (a cursor seeded on focus) leaves this canvas as it was. The replay stops where this canvas stands: a check the play makes inside it audits nothing, and the one that asked for the copy ends it, so a play that checks itself does not recurse.
    ///
    /// # Panics
    ///
    /// When the copy cannot be mounted, which a preview that built once builds again.
    pub fn check_a11y(&self) -> a11y::Report {
        if self.visited.replaying.is_some() {
            return a11y::Report::default();
        }
        let frame = self.frame();
        let snapshot = frame
            .access
            .as_ref()
            .map(|access| access.snapshot.as_slice())
            .unwrap_or_default();
        a11y::check(&frame, snapshot)
            .and(self.throwaway_copy().check_focus())
            .ignoring(self.visited.entry.a11y_ignore)
    }

    fn throwaway_copy(&self) -> Play {
        let mut copy = Self::mount_in_owner(&self.visited.entry, self.canvas().size(), || {
            self.visited
                .ctx
                .detached(&self.visited.entry)
                .map_err(|error| PlayError::new(error.to_string()))
        })
        .unwrap_or_else(|error| panic!("the preview did not mount again to be checked: {error}"));
        if !self.steps().is_empty() {
            copy.visited.replaying = Some(self.steps().len());
            let _ = copy.run();
        }
        copy
    }

    /// Walks the stops one at a time, each read where the keyboard brings it into view, beside the same view with nothing focused. What a reader is told about the canvas is read once, before the walk: each stop then reads only where its own box and its cursor's stand now, so a canvas of thousands of stops costs each its own frames rather than a snapshot of the whole canvas.
    fn check_focus(&self) -> a11y::Report {
        let canvas = self.canvas();
        // The walk is the reader's keyboard, whose first key ends an arrival at an anchor as a real one does; left running, the arrival would pull each stop the walk brings into view back out of it.
        canvas.with_entered(ui_core::reader_moved);
        let order = canvas.with_entered(focus::tab_order);
        canvas.with_entered(focus::clear);
        self.settle_now();
        let snapshot = self.snapshot();
        let told: HashMap<platform_core::AccessId, usize> = snapshot
            .iter()
            .enumerate()
            .filter_map(|(at, node)| Some((node.id?, at)))
            .collect();
        let at = |id: focus::FocusId| told.get(&platform_core::AccessId::own(id)).copied();
        let placed = |id: focus::FocusId| {
            let mut node = snapshot[at(id)?].clone();
            let (rect, drawn_as) = canvas
                .with_entered(|| (ui_core::accessibility::control_rect(id), focus::node_of(id)));
            node.rect = rect?;
            Some(a11y::DrawnNode {
                node,
                drawn_as: drawn_as?,
            })
        };
        let among = |item: focus::FocusId, stop: focus::FocusId| {
            let stop = at(stop);
            std::iter::successors(at(item), |&node| snapshot[node].parent)
                .any(|node| Some(node) == stop)
        };
        let mut report = a11y::Report::default();
        for stop in order {
            canvas.with_entered(|| focus::request(stop.id));
            self.settle_now();
            let focused = Frame::drawn(canvas);
            let (holder, rests_on) = canvas.with_entered(|| {
                let holder = focus::current();
                (holder, holder.and_then(focus::active_descendant_state))
            });
            let node = holder.and_then(placed);
            // A control pointing into a list beside it, as a field over its suggestions, wears the ring itself, so only a cursor among the stop's own items is where the keyboard shows.
            let cursor = rests_on
                .filter(|&item| holder.is_some_and(|holder| among(item, holder)))
                .and_then(placed);
            canvas.with_entered(focus::clear);
            self.settle_now();
            let Some(mut held) = node else {
                continue;
            };
            held.node.focused = true;
            held.node.active_descendant = rests_on.and_then(at).and_then(|item| snapshot[item].id);
            let stop = a11y::FocusedStop {
                stop: held,
                cursor,
                focused,
                unfocused: Frame::drawn(canvas),
            };
            report = report.and(a11y::check_focus(&stop));
        }
        report
    }

    /// That the preview's callback `name` was called `count` times, by the calls its [`ActionLog`] keeps.
    pub fn expect_action(&mut self, name: &str, count: usize) -> PlayResult {
        let actions = self.actions();
        let seen = actions.count_of(name);
        let outcome = if seen == count {
            Ok(())
        } else {
            let logged: Vec<&str> = actions.calls().iter().map(|call| call.name).collect();
            Err(PlayError::new(format!(
                "expected {count} call(s) to `{name}`, saw {seen}; the log holds {logged:?}"
            )))
        };
        self.step(format!("expect {count} × {name}"), outcome)
    }

    /// That the last link followed on the canvas went to `destination`: a route, a [`page_anchor`](crate::page_anchor), a [locale](crate::in_locale) or an [`external`](crate::external) address, in place or beside. A link followed on a preview's canvas goes nowhere but its [`ActionLog`], so this is where a play sees where a control went.
    pub fn expect_followed(&mut self, destination: impl IntoDestination) -> PlayResult {
        let Some(destination) = destination.into_destination() else {
            let outcome = Err(PlayError::new(
                "the destination expected goes nowhere: `None`, or an `external` address that is no URI",
            ));
            return self.step(String::from("expect followed"), outcome);
        };
        let expected = written_address(&destination);
        let outcome = match self.actions().followed().pop() {
            Some(link) if link.destination == destination => Ok(()),
            Some(link) => Err(PlayError::new(format!(
                "expected the last link followed to go to {expected}, but it went to {}",
                written_address(&link.destination)
            ))),
            None => Err(PlayError::new(format!(
                "expected a link followed to {expected}, but none was"
            ))),
        };
        self.step(format!("expect followed {expected}"), outcome)
    }

    /// That [`check_a11y`](Self::check_a11y) finds no [`Severity::Error`].
    pub fn expect_accessible(&mut self) -> PlayResult {
        if let Some(reproduced) = self.visited.replaying {
            return if self.steps().len() >= reproduced {
                Err(PlayError::new(
                    "the replay reached the check it was made for",
                ))
            } else {
                self.step(String::from("expect accessible"), Ok(()))
            };
        }
        let report = self.check_a11y();
        let errors: Vec<String> = report
            .at_least(Severity::Error)
            .map(ToString::to_string)
            .collect();
        let outcome = if errors.is_empty() {
            Ok(())
        } else {
            Err(PlayError::new(format!(
                "the canvas is not accessible:\n{}",
                errors.join("\n")
            )))
        };
        self.step(String::from("expect accessible"), outcome)
    }
}

/// What a build made under an owner of its own, stopped and freed when this drops.
struct OwnedScope(OwnerId);

impl OwnedScope {
    fn run<T>(build: impl FnOnce() -> T) -> (T, Self) {
        let scope = owner_scope();
        let owned = Self(scope.id());
        (build(), owned)
    }
}

impl Drop for OwnedScope {
    fn drop(&mut self) {
        dispose_owner(self.0);
    }
}

impl fmt::Debug for PlayedPreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlayedPreview")
            .field("entry", &self.entry)
            .finish_non_exhaustive()
    }
}

fn canvas(
    entry: &PreviewEntry,
    ctx: &PreviewContext,
    viewport: Size,
    failures: &CaughtFailures,
) -> Result<Rc<NestedCanvas>, PlayError> {
    let built = ctx.clone();
    let record = failures.clone();
    let held = std::cell::Cell::new(false);
    let canvas = ctx
        .canvas(viewport, move || {
            // Held from the first build, so work a preview starts as it is built waits for the play too; a build after the play let go must not hold again.
            if let Some(surface) = reactive_core::current_surface().filter(|_| !held.replace(true))
            {
                reactive_core::hold_tasks(surface);
            }
            mount_preview(
                entry,
                built,
                move |failure| failed(&record, failure),
                None,
                None,
            )
        })
        .map_err(|error| PlayError::new(format!("the canvas did not build: {error:?}")))?;
    canvas.resize(ctx.globals().viewport().peek().unwrap_or(viewport));
    Ok(canvas)
}

fn failed(
    failures: &CaughtFailures,
    failure: BuildFailure,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    failures.record(&failure);
    let message = format!("Error: {failure}");
    Ok(Box::new(Text::new(
        move || message.clone(),
        LayoutStyle::new(),
        || TextStyle::new(12.0, Color::rgba(0.9, 0.2, 0.2, 1.0)),
    )?))
}

#[cfg(test)]
#[path = "play.test.rs"]
mod tests;
