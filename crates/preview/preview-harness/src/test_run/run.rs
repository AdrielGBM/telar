//! [`Runner`]: each preview and each cell of its matrix mounted on a canvas of its own, played, checked for accessibility and compared against its snapshots.

use std::panic::{AssertUnwindSafe, catch_unwind};

use platform_core::AccessSeverity;
use telar_protocol::A11yLevel;

use crate::snapshot::SnapshotKey;
use crate::{CanvasFrame, DeclaredFaces, PreviewCanvas, PreviewCell, Previewed};

use super::snapshots::{self, SnapshotRun};
use super::{
    A11yCheck, A11yFinding, BuildCheck, CellReport, CheckStatus, PlayCheck, PreviewFilter,
    SnapshotCheck, SnapshotSetting, TeardownCheck, TestOptions, TestRun, TestSummary, shown,
};

/// A test run about to check its previews: started, so its snapshots have the faces they set text in, and still to be given what it checks.
///
/// Between the two its caller readies the process the previews mount in, which is why they are apart: the measurer of a run that takes no snapshots is the caller's to install.
pub struct Runner<'a> {
    options: &'a TestOptions,
    run: TestRun,
    snapshots: Option<SnapshotRun>,
}

impl<'a> Runner<'a> {
    /// A run as `options` asks for it, on a surface that draws glyphs.
    ///
    /// Snapshots, when it takes any, make `faces` the only ones text sets in, so it is started before anything in the process measures text.
    pub fn drawing(options: &'a TestOptions, faces: impl Into<DeclaredFaces>) -> Self {
        let mut runner = Self::new(options);
        if options.snapshots != SnapshotSetting::Off {
            match snapshots::start(faces.into(), options) {
                Ok(snapshots) => runner.snapshots = Some(snapshots),
                Err(error) => runner.fail(error),
            }
        }
        runner
    }

    /// A run as `options` asks for it, on a surface that measures text in cells and so draws no picture to compare: it takes no snapshots, and says so when they were asked for.
    pub fn in_cells(options: &'a TestOptions) -> Self {
        let mut runner = Self::new(options);
        if options.snapshots != SnapshotSetting::Off {
            println!(
                "note: a terminal build measures text in cells and draws no picture to compare, so snapshots are off"
            );
            runner.run.snapshots = SnapshotSetting::Off;
        }
        runner
    }

    fn new(options: &'a TestOptions) -> Self {
        Self {
            options,
            run: TestRun {
                filter: options
                    .filter
                    .as_ref()
                    .map(|filter| filter.glob().to_string()),
                a11y: options.a11y,
                snapshots: options.snapshots,
                ..TestRun::default()
            },
            snapshots: None,
        }
    }

    /// Whether the run takes snapshots, and so already chose the faces text sets in.
    pub fn takes_snapshots(&self) -> bool {
        self.snapshots.is_some()
    }

    /// Fails the run for `error`, which belongs to no one preview.
    pub fn fail(&mut self, error: impl Into<String>) {
        self.run.errors.push(error.into());
    }

    /// Checks each of `previews`, and each cell of its matrix expanded against `matrices`, printing a line for each as it goes, and writes `report.json` when the options name a target directory.
    pub fn check<P: Previewed>(self, previews: &[P], matrices: &P::Matrices) -> TestRun {
        let Self {
            options,
            mut run,
            mut snapshots,
        } = self;
        let planned = plan(previews, matrices, options.filter.as_ref());
        let checks: usize = planned.iter().map(|(_, units)| units.len()).sum();
        println!(
            "running {} preview(s), {checks} check(s)  [a11y: {}, snapshots: {}]",
            planned.len(),
            run.a11y.as_str(),
            run.snapshots.as_str()
        );
        for error in &run.errors {
            print_failure(error);
        }
        for (preview, units) in planned {
            let mut report = preview.listing();
            for unit in units {
                let cell = match unit {
                    Unit::Preview => check(preview, None, options.a11y, snapshots.as_mut()),
                    Unit::Cell(cell) => {
                        check(preview, Some(&cell), options.a11y, snapshots.as_mut())
                    }
                    Unit::Unexpandable(error) => unexpandable(preview.id(), error),
                };
                print_cell(&cell);
                report.cells.push(cell);
            }
            run.previews.push(report);
        }
        if let Some(filter) = &options.filter
            && run.previews.is_empty()
        {
            let error = format!("no preview or matrix cell id matches `{}`", filter.glob());
            print_failure(&error);
            run.errors.push(error);
        }

        run.summarize();
        match snapshots::write_report(snapshots, &run, options) {
            Ok(Some(path)) => {
                println!();
                println!("report: {}", shown(&path));
            }
            Ok(None) => {}
            Err(error) => {
                print_failure(&error);
                run.errors.push(error);
                run.summarize();
            }
        }
        print_summary(&run.summary);
        run
    }
}

/// What a run checks of one preview.
enum Unit<C> {
    /// The preview as it opens.
    Preview,
    Cell(C),
    /// A matrix that has no cells to give, which fails as one check named `<preview-id>--matrix`.
    Unexpandable(String),
}

/// The previews a run checks, in order, each with what it checks of them: the preview and every cell of its matrix, or, when the filter names neither the preview nor any of its cells, nothing; when it names cells but not the preview, those cells alone.
fn plan<'a, P: Previewed>(
    previews: &'a [P],
    matrices: &P::Matrices,
    filter: Option<&PreviewFilter>,
) -> Vec<(&'a P, Vec<Unit<P::Cell>>)> {
    previews
        .iter()
        .filter_map(|preview| {
            let whole = filter.is_none_or(|filter| filter.matches(preview.id()));
            let units: Vec<Unit<P::Cell>> = match (whole, preview.cells(matrices)) {
                (true, None) => vec![Unit::Preview],
                (true, Some(Ok(cells))) => std::iter::once(Unit::Preview)
                    .chain(cells.into_iter().map(Unit::Cell))
                    .collect(),
                (true, Some(Err(error))) => vec![Unit::Preview, Unit::Unexpandable(error)],
                (false, Some(Ok(cells))) => cells
                    .into_iter()
                    .filter(|cell| filter.is_some_and(|filter| filter.matches(cell.id())))
                    .map(Unit::Cell)
                    .collect(),
                (false, _) => Vec::new(),
            };
            (!units.is_empty()).then_some((preview, units))
        })
        .collect()
}

fn unexpandable(preview: &str, error: String) -> CellReport {
    let mut report = CellReport::new(format!("{preview}--matrix"), Vec::new());
    report.build = BuildCheck {
        status: CheckStatus::Failed,
        draw_commands: 0,
        error: Some(format!("the matrix has no cells to give: {error}")),
    };
    report.settle()
}

/// Mounts `preview`, in `cell` when there is one, then runs its play, compares the canvas at each moment its snapshots keep, as it opened and as the play left it, and checks the canvas the play left.
fn check<P: Previewed>(
    preview: &P,
    cell: Option<&P::Cell>,
    a11y: A11yLevel,
    snapshots: Option<&mut SnapshotRun>,
) -> CellReport {
    let id = cell.map_or(preview.id(), PreviewCell::id).to_string();
    let coordinates = cell.map_or_else(Vec::new, PreviewCell::coordinates);
    let mut report = CellReport::new(id, coordinates);
    let keys = SnapshotKey::of(preview, cell);
    let mut canvas = match guarded(|| preview.mount(cell)).and_then(|mounted| mounted) {
        Ok(canvas) => canvas,
        Err(error) => {
            if let Some(snapshots) = snapshots {
                snapshots.unbuilt(&keys, &error);
                report.snapshot.detail = Some(String::from("not taken: the preview did not build"));
            }
            report.build = BuildCheck {
                status: CheckStatus::Failed,
                draw_commands: 0,
                error: Some(error),
            };
            return report.settle();
        }
    };
    let opened = canvas.frame();
    report.build = BuildCheck {
        status: CheckStatus::Passed,
        draw_commands: opened.commands().len(),
        error: None,
    };
    if preview.played().is_some() {
        report.play = run_play(&mut canvas);
    }
    if let Some(snapshots) = snapshots {
        let stopped = match (report.play.status, &report.play.error) {
            (CheckStatus::Failed, Some(error)) => Some(error.clone()),
            _ => None,
        };
        report.snapshot = guarded(|| {
            let ended = canvas.frame();
            snapshots.check(&keys, &opened, stopped.as_deref().map_or(Ok(&ended), Err))
        })
        .unwrap_or_else(|error| SnapshotCheck {
            status: CheckStatus::Failed,
            detail: Some(error),
        });
    }
    // Checked once the snapshot is taken: the check walks focus across every stop, which a snapshot of the canvas the play left must not show.
    report.a11y = check_a11y(&canvas, a11y);
    report.teardown = tear_down(canvas);
    report.settle()
}

fn tear_down(canvas: impl PreviewCanvas) -> TeardownCheck {
    match guarded(move || drop(canvas)) {
        Ok(()) => TeardownCheck {
            status: CheckStatus::Passed,
            error: None,
        },
        Err(error) => TeardownCheck {
            status: CheckStatus::Failed,
            error: Some(error),
        },
    }
}

fn run_play(canvas: &mut impl PreviewCanvas) -> PlayCheck {
    let outcome = guarded(|| canvas.play()).and_then(|outcome| outcome);
    PlayCheck {
        status: match outcome {
            Ok(()) => CheckStatus::Passed,
            Err(_) => CheckStatus::Failed,
        },
        steps: canvas.steps(),
        error: outcome.err(),
    }
}

fn check_a11y(canvas: &impl PreviewCanvas, level: A11yLevel) -> A11yCheck {
    if level == A11yLevel::Off {
        return A11yCheck::default();
    }
    let failing = |severity| level == A11yLevel::Error && severity == AccessSeverity::Error;
    match guarded(|| canvas.check_a11y()) {
        Ok(found) => A11yCheck {
            status: match found.iter().map(|violation| violation.severity).max() {
                None => CheckStatus::Passed,
                Some(worst) if failing(worst) => CheckStatus::Failed,
                Some(_) => CheckStatus::Warned,
            },
            violations: found.iter().map(A11yFinding::from).collect(),
            error: None,
        },
        Err(error) => A11yCheck {
            status: match failing(AccessSeverity::Error) {
                true => CheckStatus::Failed,
                false => CheckStatus::Warned,
            },
            violations: Vec::new(),
            error: Some(error),
        },
    }
}

/// Runs `f`, turning a panic into the message it panicked with: one preview that panics fails its own check and the run goes on.
fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|panic| {
        let message = panic
            .downcast_ref::<&str>()
            .map(|message| message.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| String::from("a value that is not a message"));
        format!("panicked: {message}")
    })
}

fn print_failure(error: &str) {
    println!("  FAIL  {error}");
}

fn print_cell(cell: &CellReport) {
    let word = match (cell.passed, cell.a11y.status) {
        (false, _) => "FAIL",
        (true, CheckStatus::Warned) => "warn",
        (true, _) => "ok",
    };
    let summary = cell_summary(cell);
    match summary.is_empty() {
        true => println!("  {word:<4}  {}", cell.id),
        false => println!("  {word:<4}  {}  ({})", cell.id, summary.join(", ")),
    }
    for line in cell.details() {
        let mut lines = line.lines();
        if let Some(first) = lines.next() {
            println!("          {first}");
        }
        for rest in lines {
            println!("            {rest}");
        }
    }
}

fn cell_summary(cell: &CellReport) -> Vec<String> {
    let mut parts = Vec::new();
    if cell.build.status == CheckStatus::Passed {
        parts.push(format!("{} draw commands", cell.build.draw_commands));
    }
    if cell.play.status == CheckStatus::Passed {
        parts.push(format!("play: {} step(s)", cell.play.steps.len()));
    }
    if cell.snapshot.status == CheckStatus::Passed
        && let Some(detail) = &cell.snapshot.detail
    {
        parts.push(format!("snapshot {detail}"));
    }
    if !cell.a11y.violations.is_empty() {
        parts.push(format!("{} a11y finding(s)", cell.a11y.violations.len()));
    }
    parts
}

fn print_summary(summary: &TestSummary) {
    println!();
    let warned = match summary.warned {
        0 => String::new(),
        warned => format!(", {warned} with a11y findings"),
    };
    println!(
        "test result: {} passed, {} failed ({} preview(s), {} check(s){warned})",
        summary.passed, summary.failed, summary.previews, summary.checked
    );
}

#[cfg(test)]
#[path = "run.test.rs"]
mod tests;
