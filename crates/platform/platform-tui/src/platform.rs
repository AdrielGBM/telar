//! The terminal's event loop.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use geometry_core::{CellSize, LayoutGrid};
use platform_core::{
    AppAttention, Connection, Event, EventHandler, Key, KeyboardConvention, LocalDay,
    ModifiersState, Platform, PlatformError, PointerHover, SurfaceConventions, Window,
    WindowConfig,
};

use crate::map::Mapper;
use crate::term::{self, TerminalMode};
use crate::window::TuiWindow;

/// How long the loop waits for input before looking at the frame again when nothing is animating.
///
/// A terminal offers no way to interrupt a blocking read from another thread, so a reactive change with no keystroke behind it — a finished task, a timer — is picked up on the next turn rather than immediately. Long enough that an idle app costs nothing measurable, short enough that the delay is not felt.
const IDLE_POLL: Duration = Duration::from_millis(30);

/// The environment variable naming the file [`TuiPlatformConfig::reading`] keeps the plain-text reading in.
pub const READING_ENV: &str = "TELAR_TUI_READING";

#[derive(Clone, Debug)]
/// How the terminal surface is sized and colored.
pub struct TuiPlatformConfig {
    /// How many logical pixels one cell stands for. Must match what the renderer was built with, or the window reports a size the frames do not fill.
    pub cell: CellSize,
    /// Whether the terminal is asked to report the mouse, which also stops it selecting text on its own.
    pub mouse: bool,
    /// Whether Ctrl+C asks the application to close.
    ///
    /// On by default, because raw mode turns Ctrl+C from a signal into an ordinary key: an app that does not bind it would otherwise have no way out at all, and the user would need another terminal to kill it. An app that wants the chord for itself turns this off and handles the key.
    pub quit_on_ctrl_c: bool,
    /// Where to keep a plain-text reading of the screen, rewritten whenever it changes: each thing on screen on its own line, named the way a screen reader would name it, with what is hidden from one left out.
    ///
    /// A terminal screen reader reads the cells, which carry neither a name the application gave nor what it hid, so this is where those reach a reader: another terminal following the file. Read from `TELAR_TUI_READING` by default.
    pub reading: Option<PathBuf>,
}

impl Default for TuiPlatformConfig {
    fn default() -> Self {
        Self {
            cell: CellSize::default(),
            mouse: true,
            quit_on_ctrl_c: true,
            reading: std::env::var_os(READING_ENV).map(PathBuf::from),
        }
    }
}

/// The terminal backend: an alternate screen, raw mode, and a cell grid for a surface.
pub struct TuiPlatform {
    config: TuiPlatformConfig,
}

impl TuiPlatform {
    /// A platform sized and colored by `config`.
    pub fn new(config: TuiPlatformConfig) -> Self {
        Self { config }
    }
}

impl Default for TuiPlatform {
    fn default() -> Self {
        Self::new(TuiPlatformConfig::default())
    }
}

fn is_ctrl_c(event: &Event) -> bool {
    matches!(
        event,
        Event::KeyPressed {
            key: Key::Char('c'),
            modifiers: ModifiersState { is_ctrl: true, .. },
            ..
        }
    )
}

impl Platform for TuiPlatform {
    type Window = TuiWindow;

    /// Cells, of the size the terminal was configured with, and no wheel easing, since a cell is the smallest step it can show. A terminal keeps Command for itself on a Mac, so what reaches the app is Ctrl wherever it runs.
    fn surface_conventions(&self) -> SurfaceConventions {
        SurfaceConventions {
            grid: LayoutGrid::from(self.config.cell),
            keyboard: KeyboardConvention::Pc,
            smooth_wheel: false,
            ..SurfaceConventions::default()
        }
    }

    fn run<H: EventHandler<TuiWindow>>(
        self,
        _config: WindowConfig,
        mut handler: H,
    ) -> Result<(), PlatformError> {
        let mode = TerminalMode::enter(self.config.mouse).map_err(|e| {
            PlatformError(format!(
                "could not put the terminal into application mode: {e}"
            ))
        })?;
        let (cols, rows) = term::size();
        let window = TuiWindow::new(
            cols,
            rows,
            self.config.cell.width(),
            self.config.cell.height(),
        );
        let mut mapper = Mapper::new(
            self.config.cell.width(),
            self.config.cell.height(),
            mode.reports_key_releases(),
        );

        let result = self.drive(&mut handler, &window, &mut mapper, mode.pointer_hover());

        handler.on_leaving();
        // The handler owns the renderer, whose thread writes to the terminal this is about to restore. Dropping it here joins that thread first, so the last frame cannot land after the alternate screen is gone.
        handler.on_suspend();
        drop(handler);
        drop(mode);
        result
    }
}

impl TuiPlatform {
    fn drive<H: EventHandler<TuiWindow>>(
        &self,
        handler: &mut H,
        window: &TuiWindow,
        mapper: &mut Mapper,
        hover: PointerHover,
    ) -> Result<(), PlatformError> {
        let mut day = LocalDay::now();
        let (network, connections) = mpsc::channel();
        platform_network::watch(move |connection| {
            // Nobody listens any more once the loop has ended.
            let _ = network.send(connection);
        });
        handler.new_events();
        handler.on_event(
            Event::SystemPreferencesChanged {
                preferences: crate::preferences::read(day.map(|day| day.date())),
            },
            window.now(),
            window,
        );
        for reported in [
            Event::PointerHoverChanged { hover },
            Event::AppAttentionChanged {
                attention: AppAttention::Focused,
            },
            Event::ConnectionChanged {
                connection: Connection::Unknown,
            },
        ] {
            handler.on_event(reported, window.now(), window);
        }
        let resumed = handler.on_resume(window);
        handler.about_to_wait();
        if !resumed {
            return Err(PlatformError(
                "the terminal handler refused to resume (the renderer could not be built)".into(),
            ));
        }

        let mut events = Vec::new();
        let mut reading = Reading::new(self.config.reading.clone());
        loop {
            handler.new_events();
            if day.is_some_and(|day| day.has_ended()) {
                day = LocalDay::now();
                handler.on_event(
                    Event::SystemPreferencesChanged {
                        preferences: crate::preferences::read(day.map(|day| day.date())),
                    },
                    window.now(),
                    window,
                );
            }

            if let Some(connection) = connections.try_iter().last() {
                handler.on_event(
                    Event::ConnectionChanged { connection },
                    window.now(),
                    window,
                );
            }

            events.clear();
            while crossterm::event::poll(Duration::ZERO)
                .map_err(|e| PlatformError(format!("could not read terminal input: {e}")))?
            {
                let event = crossterm::event::read()
                    .map_err(|e| PlatformError(format!("could not read terminal input: {e}")))?;
                mapper.map(event, &mut events);
            }

            let mut quit = false;
            for event in events.drain(..) {
                if self.config.quit_on_ctrl_c && is_ctrl_c(&event) {
                    quit = true;
                    continue;
                }
                if let Event::WindowResized { width, height } = event {
                    window.set_grid(
                        (width as f32 / self.cell_width()).round() as u16,
                        (height as f32 / self.cell_height()).round() as u16,
                    );
                }
                handler.on_event(event, window.now(), window);
            }

            handler.on_redraw(window);
            reading.follow(handler);
            if quit || handler.take_exit_request() {
                return Ok(());
            }

            let wait = handler
                .about_to_wait()
                .map_or(IDLE_POLL, |deadline| {
                    deadline.saturating_duration_since(window.now())
                })
                .min(IDLE_POLL);
            // A redraw asked for by a reactive flush is served on the next turn rather than waited out.
            if !window.take_redraw_request() {
                crossterm::event::poll(wait)
                    .map_err(|e| PlatformError(format!("could not wait on terminal input: {e}")))?;
            }
        }
    }

    fn cell_width(&self) -> f32 {
        self.config.cell.width()
    }

    fn cell_height(&self) -> f32 {
        self.config.cell.height()
    }
}

/// The plain-text reading of the screen, written out only when it changes.
struct Reading {
    path: Option<PathBuf>,
    last: Option<String>,
}

impl Reading {
    fn new(path: Option<PathBuf>) -> Self {
        Self { path, last: None }
    }

    fn follow<H: EventHandler<TuiWindow>>(&mut self, handler: &H) {
        let Some(path) = &self.path else {
            return;
        };
        let now = platform_core::accessibility::transcript(&handler.accessibility());
        if self.last.as_ref() == Some(&now) {
            return;
        }
        if let Err(e) = std::fs::write(path, &now) {
            tracing::warn!(
                "could not write the screen reading to {}: {e}",
                path.display()
            );
            self.path = None;
        }
        self.last = Some(now);
    }
}

#[cfg(test)]
#[path = "platform.test.rs"]
mod tests;
