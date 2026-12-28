//! The terminal's event loop.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use geometry_core::{CellSize, LayoutGrid};
use platform_core::{
    AppAttention, ChordModifiers, Connection, ConsumedKeys, Event, EventHandler, Key, KeyPress,
    KeyboardConvention, LocalDay, ModifiersState, Platform, PlatformError, PointerHover,
    SurfaceConventions, Termination, Window, WindowConfig,
};

use crate::input::{InputReader, QuitsAnswered};
use crate::map::Mapper;
use crate::term::{self, TerminalMode};
use crate::window::TuiWindow;

/// How long the loop waits to be woken before looking at the frame again when nothing is animating.
///
/// A reactive change with nothing of [`Woken`] behind it — a finished task, a timer — is picked up on the next turn rather than immediately. Long enough that an idle app costs nothing measurable, short enough that the delay is not felt.
const IDLE_POLL: Duration = Duration::from_millis(30);

/// What wakes the loop, each from a thread of its own.
pub(crate) enum Woken {
    Input(crossterm::event::Event),
    InputFailed(std::io::Error),
    Connection(Connection),
    /// The system asked the process to end.
    Ending,
}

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
    /// The application may ask about unsaved work before it does. A second press with no other input between closes it whatever it answers, and ends the process where the application answers nothing at all, so there is always a way out.
    ///
    /// On by default, because raw mode turns Ctrl+C from a signal into an ordinary key: an app that does not bind it would otherwise have no way out at all, and the user would need another terminal to kill it. An app that wants the chord for itself turns this off and handles the key.
    pub quit_on_ctrl_c: bool,
    /// Where to keep a plain-text reading of the screen, rewritten whenever it changes: each thing on screen on its own line, named the way a screen reader would name it, with what is hidden from one left out.
    ///
    /// A terminal screen reader reads the cells, which carry neither a name the application gave nor what it hid, so this is where those reach a reader: another terminal following the file. Read from `TELAR_TUI_READING` by default.
    pub reading: Option<PathBuf>,
    /// Who answers when the process is asked to end by something other than a key: a signal, or the terminal closing around it.
    pub termination: Termination,
}

impl Default for TuiPlatformConfig {
    fn default() -> Self {
        Self {
            cell: CellSize::default(),
            mouse: true,
            quit_on_ctrl_c: true,
            reading: std::env::var_os(READING_ENV).map(PathBuf::from),
            termination: Termination::default(),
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
        Event::KeyPressed(KeyPress {
            key: Key::Char('c'),
            modifiers: ModifiersState { is_ctrl: true, .. },
            ..
        })
    )
}

impl Platform for TuiPlatform {
    type Window = TuiWindow;

    /// Cells, of the size the terminal was configured with, and no wheel easing, since a cell is the smallest step it can show. A terminal keeps Command for itself on a Mac, so what reaches the app is Ctrl wherever it runs.
    fn surface_conventions(&self) -> SurfaceConventions {
        let quits = match self.config.quit_on_ctrl_c {
            true => ConsumedKeys::character('c').chord(ChordModifiers::CTRL),
            false => ConsumedKeys::EMPTY,
        };
        SurfaceConventions {
            grid: LayoutGrid::from(self.config.cell),
            keyboard: KeyboardConvention::Pc,
            smooth_wheel: false,
            reserved_keys: reserved_keys(term::tells_every_key()) | quits,
            ..SurfaceConventions::default()
        }
    }

    fn run<H: EventHandler<TuiWindow>>(
        self,
        _config: WindowConfig,
        mut handler: H,
    ) -> Result<(), PlatformError> {
        let (wake, woken) = mpsc::channel();
        let asked = wake.clone();
        let watch = (self.config.termination == Termination::EndsTheLoop).then(|| {
            platform_termination::watch(move || {
                let _ = asked.send(Woken::Ending);
            })
        });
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

        let reported = wake.clone();
        platform_network::watch(move |connection| {
            let _ = reported.send(Woken::Connection(connection));
        });
        let quits = QuitsAnswered::default();
        let input = InputReader::start(
            wake.clone(),
            self.config.quit_on_ctrl_c.then(|| quits.clone()),
        );

        let result = self.drive(
            &mut handler,
            &window,
            &mut mapper,
            mode.pointer_hover(),
            &woken,
            &quits,
        );

        handler.on_leaving();
        // The handler owns the renderer, whose thread writes to the terminal this is about to restore. Dropping it here joins that thread first, so the last frame cannot land after the alternate screen is gone.
        handler.on_suspend();
        drop(handler);
        drop(input);
        drop(mode);
        drop(watch);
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
        woken: &mpsc::Receiver<Woken>,
        quits: &QuitsAnswered,
    ) -> Result<(), PlatformError> {
        let mut day = LocalDay::now();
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
        let mut waited_for = None;
        let mut reading = Reading::new(self.config.reading.clone());
        // Whether the last thing the person did was to press Ctrl+C.
        let mut has_asked_to_quit = false;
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

            let mut quit = false;
            let mut asked_to_quit = 0;
            for woken in waited_for.take().into_iter().chain(woken.try_iter()) {
                match woken {
                    Woken::Input(event) => mapper.map(event, &mut events),
                    Woken::InputFailed(e) => {
                        return Err(PlatformError(format!("could not read terminal input: {e}")));
                    }
                    Woken::Connection(connection) => handler.on_event(
                        Event::ConnectionChanged { connection },
                        window.now(),
                        window,
                    ),
                    Woken::Ending => quit = true,
                }
            }

            for event in events.drain(..) {
                if self.config.quit_on_ctrl_c && is_ctrl_c(&event) {
                    asked_to_quit += 1;
                    quit |= std::mem::replace(&mut has_asked_to_quit, true)
                        || handler.on_close_requested(window);
                    continue;
                }
                if event.is_act() {
                    has_asked_to_quit = false;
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
            quits.answer(asked_to_quit);
            // A redraw asked for by a reactive flush is served on the next turn rather than waited out.
            if !window.take_redraw_request() {
                waited_for = woken.recv_timeout(wait).ok();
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

/// The chords a terminal never hands over: those with Command, which it or the system answers, and, unless it `tells_every_key`, the ones it sends as another key. Ctrl+I is then Tab, Ctrl+M Enter and Ctrl+[ Escape, and Ctrl+Shift with a letter is Ctrl with it.
fn reserved_keys(tells_every_key: bool) -> ConsumedKeys {
    let command = (ConsumedKeys::ALL_BUT_TAB | ConsumedKeys::TAB).chord(ChordModifiers::META);
    if tells_every_key {
        return command;
    }
    let same_as_another = ['i', 'm', '[']
        .map(|key| ConsumedKeys::character(key).chord(ChordModifiers::CTRL))
        .into_iter();
    let same_as_unshifted = ('a'..='z').map(|letter| {
        ConsumedKeys::character(letter).chord(ChordModifiers::CTRL | ChordModifiers::SHIFT)
    });
    same_as_another
        .chain(same_as_unshifted)
        .fold(command, ConsumedKeys::with)
}

#[cfg(test)]
#[path = "platform.test.rs"]
mod tests;

#[cfg(all(test, unix))]
#[path = "platform.termination.test.rs"]
mod termination_tests;
