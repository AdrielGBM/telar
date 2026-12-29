//! Testing previews, as `cargo telar test` does in the app it builds: each preview, and each cell of its matrix, built and laid out on a canvas of its own, played, checked for accessibility and compared against its snapshots, with a line printed for each and `report.json` written for the run.
//!
//! What a run found, and the options it reads, are here on every target, so a review panel reads `report.json` wherever it runs; the run itself, `run_previews`, only where previews lay text out as the application's window does.

use preview_harness::{CanvasFrame, DeclaredFaces, PreviewCanvas, PreviewCell, Previewed};

use super::a11y::Violation;
use super::snapshot::SnapshotAt;
use super::{Frame, Matrices, MatrixCell, Play, PreviewEntry};
use crate::inspect::frame::pixels;
use crate::{AppConfig, Color, Direction, DrawCommand, LocaleTag};

pub use preview_harness::test_run::{
    A11yCheck, A11yFinding, BuildCheck, CellReport, CheckStatus, OptionsError, PlayCheck,
    PlayStepReport, PreviewFilter, PreviewReport, SnapshotCheck, SnapshotSetting, TeardownCheck,
    TestOptions, TestReport, TestRun, TestSummary,
};
#[cfg(not(target_os = "android"))]
pub use run::{__test_library, run_previews};
pub use telar_protocol::A11yLevel;

#[cfg(not(target_os = "android"))]
mod run {
    use preview_harness::Runner;

    use super::{Matrices, PreviewEntry, TestOptions, TestRun};
    use crate::AppConfig;
    use crate::preview::host::{duplicate_ids, speak_the_app_language};
    use crate::runner::{
        install_preview_text_metrics, preview_conventions, previews_measure_in_cells,
    };

    /// Tests `entries` as `options` asks, printing a line for each preview and cell as it goes, and writes `report.json` when the options name a target directory.
    ///
    /// Snapshots, when there are any, make the faces `config` declares the only ones text sets in, so this is called before anything in the process measures text.
    ///
    /// The run is the host every canvas without a locale of its own follows, so it is in the language the app's text is in: the locale the app's setup chose, else [`i18n_core::default_locale`].
    pub fn run_previews(
        entries: Vec<PreviewEntry>,
        config: &AppConfig,
        options: &TestOptions,
    ) -> TestRun {
        speak_the_app_language();
        let mut runner = match previews_measure_in_cells() {
            true => Runner::in_cells(options),
            false => Runner::drawing(options, config),
        };
        if !runner.takes_snapshots() {
            install_preview_text_metrics(config);
        }
        ui_core::set_surface_conventions(preview_conventions());
        preferences_core::set_system_preferences(platform_core::SystemPreferences::headless());
        ui_core::init_surface_font_family(config.font_family.clone());
        ui_core::set_surface_uri_schemes(config.uri_schemes.clone());
        if let Some(duplicates) = duplicate_ids(&entries) {
            for duplicate in duplicates.lines() {
                runner.fail(duplicate);
            }
        }
        runner.check(&entries, &Matrices::installed())
    }

    /// Runs [`run_previews`] with the options `cargo telar test` set, and fails the test calling it when a preview fails: what `library_previews!` emits as a library's `#[test] fn __telar_library_previews()`, since a library has no binary to run.
    #[doc(hidden)]
    pub fn __test_library(entries: Vec<PreviewEntry>, config: AppConfig) {
        let options = TestOptions::from_env().unwrap_or_else(|error| panic!("{error}"));
        if config.fonts.is_empty() && !previews_measure_in_cells() {
            // Under `cargo test` this shares a process with the library's own tests, so it sets text in their test face rather than loading the platform's over it; a process that already loaded the platform's keeps them.
            let _ = renderer_text::fonts::install_test_face();
        }
        let run = run_previews(entries, &config, &options);
        assert!(
            run.passed(),
            "{} preview check(s) failed; each is listed above",
            run.summary.failed
        );
    }
}

impl From<&AppConfig> for DeclaredFaces {
    fn from(config: &AppConfig) -> Self {
        Self {
            fonts: config.fonts.clone(),
            families: config
                .font_family
                .iter()
                .flat_map(renderer_core::FontFamily::named_faces)
                .map(str::to_string)
                .collect(),
        }
    }
}

impl Previewed for PreviewEntry {
    type Matrices = Matrices;
    type Cell = MatrixCell;
    type Canvas = Play;

    fn id(&self) -> &str {
        self.id
    }

    fn listing(&self) -> PreviewReport {
        PreviewReport::new(self.id, self.title, self.component, self.name)
            .written_at(self.file, self.line)
    }

    fn played(&self) -> Option<SnapshotAt> {
        self.play.map(|_| self.snapshot)
    }

    fn cells(&self, matrices: &Matrices) -> Option<Result<Vec<MatrixCell>, String>> {
        self.matrix.map(|matrix| {
            matrix
                .cells(self, matrices)
                .map_err(|error| error.to_string())
        })
    }

    fn mount(&self, cell: Option<&MatrixCell>) -> Result<Play, String> {
        crate::stored::start_afresh();
        match cell {
            None => Play::mount(self),
            Some(cell) => {
                let ctx = cell
                    .ctx(self, &[])
                    .map_err(|error| format!("the matrix cell could not be set up: {error}"))?;
                Play::mount_with(self, ctx, Play::DEFAULT_VIEWPORT)
            }
        }
        .map_err(|error| error.to_string())
    }
}

impl PreviewCell for MatrixCell {
    fn id(&self) -> &str {
        &self.id
    }

    fn coordinates(&self) -> Vec<(String, String)> {
        self.coordinates
            .iter()
            .flatten()
            .map(|(axis, value)| (axis.to_string(), value.clone()))
            .collect()
    }
}

impl PreviewCanvas for Play {
    type Frame = Frame;

    fn frame(&self) -> Frame {
        self.frame()
    }

    fn play(&mut self) -> Result<(), String> {
        self.run().map_err(|error| error.message)
    }

    fn steps(&self) -> Vec<PlayStepReport> {
        self.steps()
            .iter()
            .map(|step| {
                let error = step.outcome.as_ref().err();
                PlayStepReport::new(
                    step.action.clone(),
                    error.map(|error| error.message.clone()),
                )
            })
            .collect()
    }

    fn check_a11y(&self) -> Vec<Violation> {
        self.check_a11y().violations
    }
}

impl CanvasFrame for Frame {
    fn commands(&self) -> &[DrawCommand] {
        &self.commands
    }

    fn size(&self) -> [u32; 2] {
        [pixels(self.size.width), pixels(self.size.height)]
    }

    fn direction(&self) -> Direction {
        self.direction
    }

    fn lang(&self) -> Option<&LocaleTag> {
        self.lang.as_ref()
    }

    fn background(&self) -> Option<Color> {
        self.background
    }

    #[cfg(feature = "headless")]
    fn to_png(&self) -> Result<Vec<u8>, String> {
        self.to_png()
    }

    #[cfg(not(feature = "headless"))]
    fn to_png(&self) -> Result<Vec<u8>, String> {
        Err(String::from(
            "this build draws no picture: it was built without telar's `headless` feature",
        ))
    }
}

#[cfg(test)]
#[path = "test_run.test.rs"]
mod tests;
