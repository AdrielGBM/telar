use geometry_core::Color;
use platform_core::AccessViolation;
use renderer_core::DrawCommand;
use semantics_core::{Direction, LocaleTag};

use super::*;
use crate::snapshot::SnapshotAt;
use crate::test_run::{PlayStepReport, PreviewReport};

/// A preview that draws nothing, whose canvas does what each field says.
#[derive(Default)]
struct Stub {
    id: &'static str,
    cells: Option<Result<Vec<&'static str>, String>>,
    mount: Option<fn()>,
    play: Option<fn() -> Result<(), String>>,
    teardown: Option<fn()>,
}

impl Stub {
    fn new(id: &'static str) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }
}

struct StubCell(String, &'static str);

struct StubCanvas {
    play: Option<fn() -> Result<(), String>>,
    teardown: Option<fn()>,
}

struct Blank;

impl Previewed for Stub {
    type Matrices = ();
    type Cell = StubCell;
    type Canvas = StubCanvas;

    fn id(&self) -> &str {
        self.id
    }

    fn listing(&self) -> PreviewReport {
        PreviewReport::new(self.id, "Stub", "stub", self.id)
    }

    fn played(&self) -> Option<SnapshotAt> {
        self.play.map(|_| SnapshotAt::End)
    }

    fn cells(&self, (): &()) -> Option<Result<Vec<StubCell>, String>> {
        self.cells.clone().map(|cells| {
            cells.map(|modes| {
                modes
                    .into_iter()
                    .map(|mode| StubCell(format!("{}--mode={mode}", self.id), mode))
                    .collect()
            })
        })
    }

    fn mount(&self, _: Option<&StubCell>) -> Result<StubCanvas, String> {
        if let Some(mount) = self.mount {
            mount();
        }
        Ok(StubCanvas {
            play: self.play,
            teardown: self.teardown,
        })
    }
}

impl PreviewCell for StubCell {
    fn id(&self) -> &str {
        &self.0
    }

    fn coordinates(&self) -> Vec<(String, String)> {
        vec![(String::from("mode"), self.1.to_string())]
    }
}

impl PreviewCanvas for StubCanvas {
    type Frame = Blank;

    fn frame(&self) -> Blank {
        Blank
    }

    fn play(&mut self) -> Result<(), String> {
        self.play.map_or(Ok(()), |play| play())
    }

    fn steps(&self) -> Vec<PlayStepReport> {
        vec![PlayStepReport::new("click button \"Save\"", None)]
    }

    fn check_a11y(&self) -> Vec<AccessViolation> {
        Vec::new()
    }
}

impl Drop for StubCanvas {
    fn drop(&mut self) {
        if let Some(teardown) = self.teardown {
            teardown();
        }
    }
}

impl CanvasFrame for Blank {
    fn commands(&self) -> &[DrawCommand] {
        &[]
    }

    fn size(&self) -> [u32; 2] {
        [1, 1]
    }

    fn direction(&self) -> Direction {
        Direction::Ltr
    }

    fn lang(&self) -> Option<&LocaleTag> {
        None
    }

    fn background(&self) -> Option<Color> {
        None
    }

    fn to_png(&self) -> Result<Vec<u8>, String> {
        Err(String::from("a stub draws no picture"))
    }
}

fn run(previews: &[Stub], options: &TestOptions) -> TestRun {
    Runner::drawing(options, DeclaredFaces::default()).check(previews, &())
}

fn checked(filter: Option<&str>) -> TestRun {
    let options = TestOptions {
        filter: filter.map(PreviewFilter::new),
        ..TestOptions::default()
    };
    let previews = [
        Stub::new("demo--card--plain"),
        Stub {
            cells: Some(Ok(vec!["light", "dark"])),
            ..Stub::new("demo--card--themed")
        },
        Stub {
            cells: Some(Err(String::from("no matrix is called `nowhere`"))),
            ..Stub::new("demo--badge--broken")
        },
    ];
    run(&previews, &options)
}

fn ids(run: &TestRun) -> Vec<&str> {
    run.previews
        .iter()
        .flat_map(|preview| &preview.cells)
        .map(|cell| cell.id.as_str())
        .collect()
}

#[test]
fn every_preview_is_checked_as_it_opens_then_in_each_cell_of_its_matrix() {
    let run = checked(None);
    assert_eq!(
        ids(&run),
        [
            "demo--card--plain",
            "demo--card--themed",
            "demo--card--themed--mode=light",
            "demo--card--themed--mode=dark",
            "demo--badge--broken",
            "demo--badge--broken--matrix",
        ]
    );
    assert_eq!((run.summary.passed, run.summary.failed), (5, 1));
    assert_eq!(
        run.previews[2].cells[1].details(),
        ["build: the matrix has no cells to give: no matrix is called `nowhere`"]
    );
}

#[test]
fn a_filter_naming_a_preview_keeps_all_of_it() {
    assert_eq!(
        ids(&checked(Some("demo--card--themed"))),
        [
            "demo--card--themed",
            "demo--card--themed--mode=light",
            "demo--card--themed--mode=dark",
        ]
    );
}

#[test]
fn a_filter_naming_only_cells_keeps_those_cells() {
    let run = checked(Some("*--mode=dark"));
    assert_eq!(ids(&run), ["demo--card--themed--mode=dark"]);
    assert!(run.passed());
}

#[test]
fn a_filter_naming_nothing_checks_nothing_and_fails_the_run() {
    let run = checked(Some("other--*"));
    assert!(ids(&run).is_empty());
    assert_eq!(
        run.errors,
        ["no preview or matrix cell id matches `other--*`"]
    );
    assert!(!run.passed());
}

#[test]
fn a_preview_that_panics_fails_its_own_check_with_what_it_said_and_the_run_goes_on() {
    let previews = [
        Stub {
            mount: Some(|| panic!("the build broke")),
            ..Stub::new("demo--card--broken")
        },
        Stub {
            play: Some(|| panic!("{} broke", "the play")),
            ..Stub::new("demo--card--played")
        },
        Stub::new("demo--card--plain"),
    ];
    let run = run(&previews, &TestOptions::default());
    let details: Vec<Vec<String>> = run
        .previews
        .iter()
        .map(|preview| preview.cells[0].details())
        .collect();
    assert_eq!(
        details,
        [
            vec![String::from("build: panicked: the build broke")],
            vec![String::from("play: panicked: the play broke")],
            Vec::new(),
        ]
    );
    assert_eq!((run.summary.passed, run.summary.failed), (1, 2));
}

#[test]
fn a_play_that_stops_fails_its_check_beside_the_steps_it_took() {
    let previews = [Stub {
        play: Some(|| Err(String::from("found no button \"Save\""))),
        ..Stub::new("demo--card--played")
    }];
    let run = run(&previews, &TestOptions::default());
    let play = &run.previews[0].cells[0].play;
    assert_eq!(play.status, CheckStatus::Failed);
    assert_eq!(play.error.as_deref(), Some("found no button \"Save\""));
    assert_eq!(play.steps[0].action, "click button \"Save\"");
}

#[test]
fn a_panic_while_a_preview_is_torn_down_fails_its_cell() {
    let previews = [
        Stub {
            teardown: Some(|| panic!("the subscription outlived its canvas")),
            ..Stub::new("demo--leaky--plain")
        },
        Stub::new("demo--card--plain"),
    ];
    let run = run(&previews, &TestOptions::default());
    let [leaky, clean] = [0, 1].map(|at| &run.previews[at].cells[0]);
    assert_eq!(leaky.build.status, CheckStatus::Passed);
    assert_eq!(leaky.teardown.status, CheckStatus::Failed);
    assert!(!leaky.passed);
    assert_eq!(
        leaky.details(),
        ["teardown: panicked: the subscription outlived its canvas"]
    );
    assert_eq!(clean.teardown.status, CheckStatus::Passed);
    assert!(clean.passed);
}

#[test]
fn a_run_that_measures_in_cells_takes_no_snapshots_and_does_not_fail_for_it() {
    let options = TestOptions {
        snapshots: SnapshotSetting::Compare,
        ..TestOptions::default()
    };
    let runner = Runner::in_cells(&options);
    assert!(!runner.takes_snapshots());
    let run = runner.check(&[Stub::new("demo--card--plain")], &());
    assert_eq!(run.snapshots, SnapshotSetting::Off);
    assert!(run.passed());
}
