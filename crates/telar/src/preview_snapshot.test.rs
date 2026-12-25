//! Snapshots against goldens on disk: a run that matches, a picture that drifts, a padding change read as a line diff, and an update that rewrites both files.
//!
//! A test binary of its own because a snapshot run makes the declared faces the only ones in the process: a binary whose other tests had loaded the platform's fonts would be refused. Every test here declares the same face, so they share the process happily.

#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

use telar::preview::snapshot::{
    FileStatus, Moment, SnapshotError, SnapshotKey, SnapshotMode, SnapshotPaths, SnapshotReport,
    SnapshotStatus, Snapshots, Tolerance,
};
use telar::preview::{
    Axis, Layout, Matrices, Matrix, Play, PlayResult, PreviewContext, PreviewEntry, PreviewSurface,
    SnapshotAt, by_role,
};
use telar::{
    AppConfig, Color, Direction, FontAsset, LayoutError, LayoutItem, LayoutStyle, RectStyle, Role,
    StyledContainer, Text, TextStyle, box_item,
};

const FACE: &[u8] = include_bytes!("../../renderer/renderer-text/test-fonts/TelarTest.ttf");
const ID: &str = "snapshots--badge--default";

type Built = Result<Box<dyn LayoutItem>, LayoutError>;

fn config() -> AppConfig {
    AppConfig::default().with_fonts([FontAsset::embedded(FACE).named("Snapshot Face")])
}

fn badge(padding: f32) -> Built {
    let label = Text::new(
        || String::from("Badge"),
        LayoutStyle::new(),
        || TextStyle::new(14.0, Color::WHITE),
    )?;
    Ok(box_item(StyledContainer::new(
        LayoutStyle::new().padding_all(padding),
        |_| RectStyle::filled(Color::from_rgb_u8(0x22, 0x55, 0xaa), 4.0),
        vec![box_item(label)],
    )?))
}

fn padded_8(_: &PreviewContext) -> Built {
    badge(8.0)
}

fn padded_12(_: &PreviewContext) -> Built {
    badge(12.0)
}

fn entry(build: fn(&PreviewContext) -> Built) -> PreviewEntry {
    PreviewEntry::new(ID, "badge", "default", build).viewport(160.0, 80.0)
}

struct Dirs {
    root: PathBuf,
}

impl Dirs {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "telar_preview_snapshot_{name}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        Self { root }
    }

    fn paths(&self) -> SnapshotPaths {
        SnapshotPaths::new(&self.root.join("package"), &self.root.join("target"))
    }
}

impl Drop for Dirs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn run(dirs: &Dirs, mode: SnapshotMode, entry: &PreviewEntry) -> SnapshotReport {
    let mut snapshots = Snapshots::new(dirs.paths(), mode, &config()).expect("declared faces");
    snapshots.check_entry(entry, &Matrices::default());
    snapshots.finish().expect("the report is written")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn a_snapshot_matches_the_goldens_an_update_wrote() {
    let dirs = Dirs::new("match");
    let paths = dirs.paths();

    let first = run(&dirs, SnapshotMode::Compare, &entry(padded_8));
    assert_eq!(first.snapshots[0].status, SnapshotStatus::Missing);
    assert!(!first.passed(), "a snapshot with no golden fails a run");
    assert!(
        !paths.golden_png(ID).exists(),
        "and a compare run writes no golden"
    );

    let written = run(&dirs, SnapshotMode::Update, &entry(padded_8));
    assert_eq!(written.snapshots[0].status, SnapshotStatus::Updated);
    assert!(paths.golden_png(ID).exists());
    let draw = read(&paths.golden_draw(ID));
    assert!(draw.starts_with("frame 160x80\n"), "{draw}");
    assert!(
        draw.contains("\"Badge\" size=14 family=sans-serif weight=400 color=#ffffffff"),
        "{draw}"
    );

    let again = run(&dirs, SnapshotMode::Compare, &entry(padded_8));
    let result = &again.snapshots[0];
    assert_eq!(result.status, SnapshotStatus::Matched, "{result:?}");
    assert!(again.passed());
    assert!(
        !paths.out.join(format!("{ID}.png")).exists(),
        "a match leaves nothing behind from the run that missed it"
    );
    assert_eq!(
        SnapshotReport::read(&paths.report()).unwrap(),
        again,
        "the report on disk is the one returned"
    );
    let json = read(&paths.report());
    assert!(json.contains("\"status\": \"matched\""), "{json}");
    assert!(
        json.contains(&format!("\"version\": {}", SnapshotReport::VERSION)),
        "{json}"
    );
}

#[test]
fn a_snapshot_is_taken_at_the_size_the_preview_declares_and_at_the_default_without_one() {
    let dirs = Dirs::new("declared_size");
    let paths = dirs.paths();
    let window = PreviewEntry::new("snapshots--window--default", "window", "default", padded_8)
        .layout(Layout::Centered)
        .surface(PreviewSurface::new(960.0, 640.0));
    run(&dirs, SnapshotMode::Update, &window);
    let draw = read(&paths.golden_draw(window.id));
    assert!(draw.starts_with("frame 960x640\n"), "{draw}");

    let bare = PreviewEntry::new("snapshots--bare--default", "bare", "default", padded_8);
    run(&dirs, SnapshotMode::Update, &bare);
    let draw = read(&paths.golden_draw(bare.id));
    let default = Play::DEFAULT_VIEWPORT;
    assert!(
        draw.starts_with(&format!("frame {}x{}\n", default.width, default.height)),
        "{draw}"
    );
}

#[test]
fn pixels_drifting_past_the_tolerance_fail_with_a_diff_picture() {
    let dirs = Dirs::new("drift");
    let paths = dirs.paths();
    run(&dirs, SnapshotMode::Update, &entry(padded_8));
    let golden = paths.golden_png(ID);
    let original = std::fs::read(&golden).unwrap();

    let mut pixmap = golden_png::decode(&original);
    pixmap[0] = pixmap[0].checked_sub(1).unwrap_or(1);
    std::fs::write(&golden, golden_png::encode(&pixmap, &original)).unwrap();
    let nudged = run(&dirs, SnapshotMode::Compare, &entry(padded_8));
    assert_eq!(
        nudged.snapshots[0].status,
        SnapshotStatus::Matched,
        "one step on one channel is within the tolerance"
    );

    let mut pixmap = golden_png::decode(&original);
    for pixel in pixmap.chunks_mut(4).take(40) {
        pixel[0] ^= 0x80;
    }
    std::fs::write(&golden, golden_png::encode(&pixmap, &original)).unwrap();
    let drifted = run(&dirs, SnapshotMode::Compare, &entry(padded_8));
    let result = &drifted.snapshots[0];
    assert_eq!(result.status, SnapshotStatus::Changed);
    let png = result.png.as_ref().unwrap();
    assert_eq!(png.status, FileStatus::Changed);
    assert!(
        png.differing_pixels > 0 && png.differing_pixels <= 40,
        "{png:?}"
    );
    assert!(
        png.diff.as_ref().is_some_and(|diff| diff.exists()),
        "{png:?}"
    );
    assert!(png.actual.as_ref().is_some_and(|actual| actual.exists()));
    assert_eq!(
        result.draw.as_ref().unwrap().status,
        FileStatus::Matched,
        "the draw text did not change, only the picture"
    );

    let mut loose = Snapshots::new(paths.clone(), SnapshotMode::Compare, &config())
        .unwrap()
        .with_tolerance(Tolerance::new(2, 40));
    loose.check_entry(&entry(padded_8), &Matrices::default());
    assert_eq!(
        loose.results()[0].status,
        SnapshotStatus::Matched,
        "a cap of forty differing pixels allows them"
    );
}

#[test]
fn a_padding_change_reads_as_a_line_diff_of_the_draw_text() {
    let dirs = Dirs::new("padding");
    run(&dirs, SnapshotMode::Update, &entry(padded_8));

    let report = run(&dirs, SnapshotMode::Compare, &entry(padded_12));
    let result = &report.snapshots[0];
    assert_eq!(result.status, SnapshotStatus::Changed);
    let draw = result.draw.as_ref().unwrap();
    assert_eq!(draw.status, FileStatus::Changed);
    let diff = read(draw.diff.as_ref().expect("a line diff is written"));
    let removed: Vec<&str> = diff
        .lines()
        .filter(|line| line.starts_with('-') && !line.starts_with("---"))
        .collect();
    let added: Vec<&str> = diff
        .lines()
        .filter(|line| line.starts_with('+') && !line.starts_with("+++"))
        .collect();
    assert!(
        removed
            .iter()
            .any(|line| line.ends_with(" rect 16,16 58x33 fill=#2255aaff radius=4"))
            && removed
                .iter()
                .any(|line| line.ends_with("matrix 1,0,0,1,24,24")),
        "the badge was drawn around its label with an 8 px padding:\n{diff}"
    );
    assert!(
        added
            .iter()
            .any(|line| line.ends_with(" rect 16,16 66x41 fill=#2255aaff radius=4"))
            && added
                .iter()
                .any(|line| line.ends_with("matrix 1,0,0,1,28,28")),
        "and now with a 12 px one:\n{diff}"
    );
    assert!(
        removed.len() == 2 && added.len() == 2,
        "only the lines that moved:\n{diff}"
    );
}

#[test]
fn an_update_rewrites_both_goldens_and_accepting_copies_what_was_captured() {
    let dirs = Dirs::new("update");
    let paths = dirs.paths();
    run(&dirs, SnapshotMode::Update, &entry(padded_8));
    let before = (
        std::fs::read(paths.golden_png(ID)).unwrap(),
        read(&paths.golden_draw(ID)),
    );

    let unchanged = run(&dirs, SnapshotMode::Update, &entry(padded_8));
    assert_eq!(
        unchanged.snapshots[0].status,
        SnapshotStatus::Matched,
        "a golden that still matches is left as it is"
    );

    let updated = run(&dirs, SnapshotMode::Update, &entry(padded_12));
    let result = &updated.snapshots[0];
    assert_eq!(result.status, SnapshotStatus::Updated);
    assert_eq!(result.png.as_ref().unwrap().status, FileStatus::Written);
    assert_eq!(result.draw.as_ref().unwrap().status, FileStatus::Written);
    assert_ne!(std::fs::read(paths.golden_png(ID)).unwrap(), before.0);
    assert_ne!(read(&paths.golden_draw(ID)), before.1);
    assert_eq!(
        run(&dirs, SnapshotMode::Compare, &entry(padded_12)).snapshots[0].status,
        SnapshotStatus::Matched
    );

    let mut drifted = run(&dirs, SnapshotMode::Compare, &entry(padded_8));
    let accepted = drifted
        .accept(ID)
        .expect("a changed snapshot can be accepted");
    assert_eq!(accepted.status, SnapshotStatus::Updated);
    assert_eq!(read(&paths.golden_draw(ID)), before.1);
    assert_eq!(std::fs::read(paths.golden_png(ID)).unwrap(), before.0);
    assert!(
        !paths.out.join(format!("{ID}.png")).exists(),
        "what was captured is the golden now, not a finding"
    );
    assert_eq!(
        run(&dirs, SnapshotMode::Compare, &entry(padded_8)).snapshots[0].status,
        SnapshotStatus::Matched
    );
}

#[test]
fn each_matrix_cell_is_a_snapshot_of_its_own() {
    let dirs = Dirs::new("matrix");
    let paths = dirs.paths();
    let matrix = entry(padded_8).matrix(Matrix::Axes(&[Axis::Dir(&[
        Direction::Ltr,
        Direction::Rtl,
    ])]));
    let report = run(&dirs, SnapshotMode::Update, &matrix);
    let ids: Vec<&str> = report.snapshots.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            ID.to_string(),
            format!("{ID}--dir=ltr"),
            format!("{ID}--dir=rtl")
        ]
    );
    let rtl = &report.snapshots[2];
    assert_eq!(rtl.preview, ID);
    assert_eq!(rtl.cell, [("dir".to_string(), "rtl".to_string())]);
    for id in &ids {
        assert!(paths.golden_png(id).exists(), "{id}");
        assert!(paths.golden_draw(id).exists(), "{id}");
    }
    assert!(
        read(&paths.golden_draw(ids[2])).starts_with("frame 160x80 dir=rtl"),
        "the cell draws right to left"
    );
}

fn counter(p: &PreviewContext) -> Built {
    let presses = p.signal("presses", 0u32);
    let label = Text::new(
        move || format!("Pressed {}", presses.get()),
        LayoutStyle::new(),
        || TextStyle::new(14.0, Color::WHITE),
    )?;
    Ok(box_item(
        StyledContainer::new(
            LayoutStyle::new().padding_all(8.0),
            |_| RectStyle::filled(Color::from_rgb_u8(0x22, 0x55, 0xaa), 4.0),
            vec![box_item(label)],
        )?
        .stop(Role::Button)
        .on_press(move |_| presses.update(|count| *count += 1)),
    ))
}

fn pressed(canvas: &mut Play) -> PlayResult {
    canvas.click(by_role(Role::Button).named("Pressed 0"))
}

fn lost(canvas: &mut Play) -> PlayResult {
    canvas.click(by_role(Role::Button).named("Pressed 9"))
}

fn played(play: fn(&mut Play) -> PlayResult) -> PreviewEntry {
    PreviewEntry::new(ID, "badge", "default", counter)
        .viewport(160.0, 80.0)
        .play(play)
}

#[test]
fn a_played_preview_is_snapshotted_as_its_play_leaves_it() {
    let dirs = Dirs::new("played");
    let paths = dirs.paths();
    let report = run(&dirs, SnapshotMode::Update, &played(pressed));
    let ids: Vec<&str> = report.snapshots.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, [ID]);
    assert_eq!(report.snapshots[0].moment, Moment::End);
    assert_eq!(report.snapshots[0].subject, ID);
    let draw = read(&paths.golden_draw(ID));
    assert!(draw.contains("\"Pressed 1\""), "{draw}");
}

#[test]
fn a_preview_kept_at_both_moments_snapshots_its_start_beside_its_end() {
    let dirs = Dirs::new("both");
    let paths = dirs.paths();
    let entry = played(pressed).snapshot(SnapshotAt::Both);
    let report = run(&dirs, SnapshotMode::Update, &entry);
    let taken: Vec<(&str, Moment)> = report
        .snapshots
        .iter()
        .map(|r| (r.id.as_str(), r.moment))
        .collect();
    let start = format!("{ID}{}", SnapshotKey::START_SUFFIX);
    assert_eq!(taken, [(start.as_str(), Moment::Start), (ID, Moment::End)]);
    assert!(report.snapshots.iter().all(|r| r.subject == ID));
    assert!(read(&paths.golden_draw(&start)).contains("\"Pressed 0\""));
    assert!(read(&paths.golden_draw(ID)).contains("\"Pressed 1\""));

    let opened = run(
        &dirs,
        SnapshotMode::Update,
        &played(pressed).snapshot(SnapshotAt::Start),
    );
    assert_eq!(opened.snapshots[0].id, ID);
    assert_eq!(opened.snapshots[0].moment, Moment::Start);
    assert!(read(&paths.golden_draw(ID)).contains("\"Pressed 0\""));
}

#[test]
fn a_play_that_stops_early_leaves_no_end_to_snapshot_and_writes_no_golden() {
    let dirs = Dirs::new("stopped");
    let paths = dirs.paths();
    let entry = played(lost).snapshot(SnapshotAt::Both);
    let report = run(&dirs, SnapshotMode::Update, &entry);
    let start = &report.snapshots[0];
    assert_eq!(start.status, SnapshotStatus::Updated, "{start:?}");
    let end = &report.snapshots[1];
    assert_eq!(end.status, SnapshotStatus::Failed);
    let error = end.error.as_deref().unwrap_or_default();
    assert!(error.contains("the play stopped before its end"), "{error}");
    assert!(error.contains("Pressed 9"), "{error}");
    assert!(!paths.golden_png(ID).exists());
    assert!(!report.passed());
}

#[test]
fn a_run_with_no_declared_face_is_refused() {
    let dirs = Dirs::new("no_fonts");
    let refused = Snapshots::new(dirs.paths(), SnapshotMode::Compare, &AppConfig::default());
    assert!(matches!(refused, Err(SnapshotError::Fonts(_))));
}

/// A golden picture's bytes, as premultiplied RGBA, and back: every pixel a preview page draws is opaque, so they are its straight colors too.
mod golden_png {
    use tiny_skia::{IntSize, Pixmap};

    pub fn decode(png: &[u8]) -> Vec<u8> {
        Pixmap::decode_png(png).unwrap().data().to_vec()
    }

    pub fn encode(rgba: &[u8], like: &[u8]) -> Vec<u8> {
        let golden = Pixmap::decode_png(like).unwrap();
        let size = IntSize::from_wh(golden.width(), golden.height()).unwrap();
        Pixmap::from_vec(rgba.to_vec(), size)
            .unwrap()
            .encode_png()
            .unwrap()
    }
}
