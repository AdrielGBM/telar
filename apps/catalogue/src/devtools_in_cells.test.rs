//! The devtools' overlay as a terminal shows it: laid out against a grid of cells and painted by the renderer that draws there.

use std::sync::Arc;
use std::time::Duration;

use renderer_tui::{CellBuffer, CellMetrics, ColorDepth, Painter, Rgb};
use telar::backend::{
    DevOverlay, PanelAnswer, PanelBlock, PanelControl, PanelCourse, PanelEntry, PanelFact,
    PanelHistory, PanelInfo, PanelKey, PanelReport, PanelTone, SegmentNodeInfo,
    init_surface_text_metrics, set_surface_conventions,
};
use telar::testing::{key_with, moved, press, release};
use telar::{CellSize, Insets, Key, LayoutGrid, ModifiersState, Rect, Size, SurfaceConventions};
use telar_devtools::DevTools;

/// A terminal of so many columns and rows, with the overlay over an app that draws nothing.
struct Terminal {
    dev: DevTools,
    cols: u16,
    rows: u16,
}

impl Terminal {
    fn new(cols: u16, rows: u16) -> Self {
        let cell = CellSize::default();
        init_surface_text_metrics(Arc::new(CellMetrics::new(cell)));
        set_surface_conventions(SurfaceConventions {
            grid: LayoutGrid::from(cell),
            ..SurfaceConventions::default()
        });
        let mut dev = DevTools::default();
        dev.set_renderer_info("terminal", false);
        Self { dev, cols, rows }
    }

    fn cells(&mut self) -> CellBuffer {
        let cell = CellSize::default();
        let (width, height) = (
            f32::from(self.cols) * cell.width(),
            f32::from(self.rows) * cell.height(),
        );
        let frame = self.dev.on_frame(&[], width, height, false);
        let mut cells = CellBuffer::new(self.cols, self.rows, Rgb::BLACK);
        Painter::new(&mut cells, cell, ColorDepth::TrueColor).paint(&frame);
        cells
    }

    fn lines(&mut self) -> Vec<String> {
        let cells = self.cells();
        (0..self.rows)
            .map(|row| {
                (0..self.cols)
                    .filter_map(|col| cells.get(col, row))
                    .map(|cell| cell.glyph.as_str())
                    .collect::<String>()
            })
            .collect()
    }

    fn screen(&mut self) -> String {
        self.lines().join("\n")
    }

    /// Presses the middle of `text`, wherever it is written.
    fn click(&mut self, text: &str) {
        let lines = self.lines();
        let (row, line, at) = lines
            .iter()
            .enumerate()
            .find_map(|(row, line)| line.find(text).map(|at| (row, line, at)))
            .unwrap_or_else(|| panic!("{text:?} is not on\n{}", lines.join("\n")));
        let cell = CellSize::default();
        let col = line[..at].chars().count() + text.chars().count() / 2;
        let (x, y) = (
            (col as f32 + 0.5) * cell.width(),
            (row as f32 + 0.5) * cell.height(),
        );
        self.dev.on_event(&moved(x, y));
        self.dev.on_event(&press(x, y));
        self.dev.on_event(&release(x, y));
    }

    fn chord(&mut self, key: char) {
        let modifiers = ModifiersState {
            is_ctrl: true,
            is_shift: true,
            ..ModifiersState::default()
        };
        self.dev.on_event(&key_with(Key::Char(key), modifiers));
    }
}

/// A component of the app's, over so many cells.
fn component(id: u64, name: &'static str, depth: usize, cells: [f32; 4]) -> SegmentNodeInfo {
    let cell = CellSize::default();
    let [col, row, cols, rows] = cells;
    SegmentNodeInfo {
        id,
        name: name.into(),
        depth,
        rect: Rect::new(
            col * cell.width(),
            row * cell.height(),
            cols * cell.width(),
            rows * cell.height(),
        ),
        padding: Insets::default(),
        margin: Insets::default(),
        border: Insets::default(),
        gap: Size::default(),
    }
}

/// Answers for an app that registered a panel called "Sync", in which all of `history` happened, until the overlay asks nothing more.
fn happens(dev: &mut DevTools, history: &PanelHistory) {
    const SYNC: PanelKey = PanelKey { kind: 7, nth: 0 };
    let mut asked = None;
    while let Some(ask) = dev.panel_ask()
        && asked.as_ref() != Some(&ask)
    {
        dev.on_panels(PanelAnswer {
            panels: vec![PanelInfo {
                key: SYNC,
                title: "Sync".into(),
            }],
            shown: ask.shown.map(|key| PanelReport {
                key,
                blocks: vec![
                    PanelBlock::Facts(vec![PanelFact {
                        label: "Round trip".into(),
                        value: "steady".into(),
                    }]),
                    PanelBlock::Controls(vec![PanelControl::Button {
                        action: 0,
                        label: "Ping".into(),
                        tone: PanelTone::Neutral,
                        disabled: false,
                    }]),
                ],
                detail: None,
                history: history.clone(),
            }),
            ..PanelAnswer::default()
        });
        asked = Some(ask);
    }
}

/// How many of the first `cols` cells of `row` are filled with something.
fn filled(cells: &CellBuffer, row: u16, cols: u16) -> usize {
    (0..cols)
        .filter_map(|col| cells.get(col, row))
        .filter(|cell| cell.bg != Rgb::BLACK)
        .count()
}

#[test]
fn the_badge_and_its_panel_say_the_same_in_a_terminal() {
    let mut terminal = Terminal::new(80, 24);
    terminal.dev.on_frame(&[], 640.0, 384.0, true);
    terminal.click("DEV");
    let screen = terminal.screen();
    for said in ["fps", "terminal", "Inspector"] {
        assert!(screen.contains(said), "{said:?} is not on\n{screen}");
    }
    assert!(!screen.contains("Switch renderer"));
}

/// Every key a terminal may not report has the mouse beside it.
#[test]
fn the_drawer_opens_from_the_badge_with_the_mouse_alone() {
    let mut terminal = Terminal::new(120, 40);
    terminal
        .dev
        .on_tree(&[component(0, "AppRoot", 0, [0.0, 0.0, 120.0, 40.0])]);
    terminal.click("DEV");
    terminal.click("Inspector");
    assert!(terminal.screen().contains("AppRoot"));
    terminal.click("State");
    happens(&mut terminal.dev, &PanelHistory::default());
    let screen = terminal.screen();
    for said in ["Sync", "Round trip", "steady", "Ping"] {
        assert!(screen.contains(said), "{said:?} is not on\n{screen}");
    }
}

#[test]
fn a_terminal_narrower_than_eighty_columns_gives_the_drawer_the_whole_of_it() {
    let shown = |cols| {
        let mut terminal = Terminal::new(cols, 24);
        terminal
            .dev
            .on_tree(&[component(0, "AppRoot", 0, [0.0, 0.0, 20.0, 5.0])]);
        terminal.chord('i');
        filled(&terminal.cells(), 20, cols) == usize::from(cols)
    };
    assert!(shown(79));
    assert!(!shown(80), "with room for both, the app stays in sight");
}

#[test]
fn a_mark_is_drawn_as_the_border_of_the_cells_it_covers() {
    let mut terminal = Terminal::new(120, 40);
    terminal.dev.on_tree(&[
        component(0, "AppRoot", 0, [0.0, 0.0, 120.0, 40.0]),
        component(1, "Card", 1, [80.0, 10.0, 12.0, 4.0]),
    ]);
    terminal.chord('i');
    terminal.click("Card");
    let lines = terminal.lines();
    let corner = |row: usize, col: usize| lines[row].chars().nth(col).unwrap();
    let corners = [
        corner(10, 80),
        corner(10, 91),
        corner(13, 80),
        corner(13, 91),
    ];
    assert_eq!(corners, ['┌', '┐', '└', '┘'], "\n{}", lines.join("\n"));
}

#[test]
fn a_panel_s_history_shows_everything_it_has_room_for() {
    let mut terminal = Terminal::new(120, 40);
    terminal.chord('i');
    terminal.click("State");
    let happened = |what: &str| PanelEntry {
        what: what.into(),
        with: None,
        about: None,
        at: Duration::ZERO,
        course: PanelCourse::Moment,
    };
    let whats = ["Opened", "Lost", "Opened again"];
    let history = PanelHistory {
        entries: whats.map(happened).to_vec(),
        ..PanelHistory::default()
    };
    happens(&mut terminal.dev, &history);
    let screen = terminal.screen();
    for what in whats {
        assert!(screen.contains(what), "{what:?} is not on\n{screen}");
    }
}

/// A terminal of the usual size has few rows, so what stands above a panel's content may not take most of them.
#[test]
fn a_panel_s_state_and_its_history_are_read_at_once_in_eighty_by_twenty_four() {
    let mut terminal = Terminal::new(80, 24);
    terminal
        .dev
        .on_tree(&[component(0, "AppRoot", 0, [0.0, 0.0, 80.0, 24.0])]);
    terminal.chord('i');
    terminal.click("State");
    let whats = [
        "Opened",
        "Joined",
        "Lost",
        "Retried",
        "Joined again",
        "Synced",
        "Idle",
        "Closed",
    ];
    let happened = |what: &str| PanelEntry {
        what: what.into(),
        with: None,
        about: None,
        at: Duration::ZERO,
        course: PanelCourse::Moment,
    };
    let history = PanelHistory {
        entries: whats.map(happened).to_vec(),
        ..PanelHistory::default()
    };
    happens(&mut terminal.dev, &history);
    let screen = terminal.screen();
    for said in [
        "Inspector",
        "Sync",
        "Search",
        "Round trip",
        "steady",
        "Ping",
    ] {
        assert!(screen.contains(said), "{said:?} is not on\n{screen}");
    }
    for what in whats {
        assert!(screen.contains(what), "{what:?} is not on\n{screen}");
    }
}
