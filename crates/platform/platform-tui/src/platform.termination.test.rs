use std::fs::File;
use std::io::Read;
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, ExitStatus, Stdio};
use std::time::Instant;

use test_process::OwnProcess;

use super::*;

/// Longer than any machine takes to start or end the process, so only a test about to fail waits for it.
const DEADLINE: Duration = Duration::from_secs(30);

const TOLD_VAR: &str = "TELAR_TEST_TOLD";
const RESUMED: &str = "resumed";
const LEFT: &str = "resumed, told it is leaving";

/// An application that writes to a file what it is told.
struct Told(PathBuf);

impl EventHandler<TuiWindow> for Told {
    fn on_resume(&mut self, _window: &TuiWindow) -> bool {
        std::fs::write(&self.0, RESUMED).unwrap();
        true
    }
    fn on_event(&mut self, _event: Event, _at: Instant, _window: &TuiWindow) {}
    fn on_redraw(&mut self, _window: &TuiWindow) {}
    fn on_leaving(&mut self) {
        std::fs::write(&self.0, LEFT).unwrap();
    }
}

fn run_the_application(termination: Termination) {
    let told = PathBuf::from(std::env::var_os(TOLD_VAR).unwrap());
    TuiPlatform::new(TuiPlatformConfig {
        termination,
        ..TuiPlatformConfig::default()
    })
    .run(WindowConfig::default(), Told(told))
    .unwrap();
}

/// The process under test, in a terminal of its own that it is the first process of.
struct InTerminal {
    child: Child,
    screen: File,
    told: PathBuf,
}

impl InTerminal {
    fn start(own: &mut OwnProcess, name: &str) -> Self {
        let told =
            std::env::temp_dir().join(format!("telar-told-{name}-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&told);
        own.env(TOLD_VAR, &told);
        let (screen, inside) = open_terminal();
        let mut command = own.command();
        command
            .stdin(Stdio::from(inside.try_clone().unwrap()))
            .stdout(Stdio::from(inside.try_clone().unwrap()))
            .stderr(Stdio::from(inside));
        // SAFETY: both calls may run between a fork and an exec, and touch nothing of this process.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut process = Self {
            child: command.spawn().expect("start the process under test"),
            screen,
            told,
        };
        process.draw_until(|process| process.told() == RESUMED);
        process
    }

    fn told(&self) -> String {
        std::fs::read_to_string(&self.told).unwrap_or_default()
    }

    fn send(&self, signal: i32) {
        // SAFETY: the process is this test's own child, which has not been waited for.
        assert_eq!(unsafe { libc::kill(self.child.id() as i32, signal) }, 0);
    }

    /// Takes what the process draws, which would otherwise fill the terminal and hold the process, until `is_reached`.
    fn draw_until(&mut self, is_reached: impl Fn(&mut Self) -> bool) {
        let start = Instant::now();
        let mut drawn = [0; 4096];
        while !is_reached(self) {
            assert!(start.elapsed() < DEADLINE, "told: {:?}", self.told());
            if !matches!(self.screen.read(&mut drawn), Ok(1..)) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    /// Waits for the process, and answers how it ended and what the application was told.
    fn end(mut self) -> (ExitStatus, String) {
        self.draw_until(|process| process.child.try_wait().unwrap().is_some());
        self.close()
    }

    /// Closes the terminal around the process, as closing its window does, and answers the same.
    fn close(self) -> (ExitStatus, String) {
        let Self {
            mut child,
            screen,
            told,
        } = self;
        drop(screen);
        let status = child.wait().unwrap();
        let heard = std::fs::read_to_string(&told).unwrap();
        std::fs::remove_file(told).unwrap();
        (status, heard)
    }
}

/// A terminal of 80 by 24: its screen, read without waiting, and the side a process runs in.
fn open_terminal() -> (File, OwnedFd) {
    let mut size = libc::winsize {
        ws_row: 24,
        ws_col: 80,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let (mut screen, mut inside) = (-1, -1);
    // SAFETY: both ends are written before the call answers 0, and belong to nobody else from then on.
    unsafe {
        let opened = libc::openpty(
            &mut screen,
            &mut inside,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut size,
        );
        assert_eq!(opened, 0, "{}", std::io::Error::last_os_error());
        for end in [screen, inside] {
            libc::fcntl(end, libc::F_SETFD, libc::FD_CLOEXEC);
        }
        libc::fcntl(screen, libc::F_SETFL, libc::O_NONBLOCK);
        (File::from_raw_fd(screen), OwnedFd::from_raw_fd(inside))
    }
}

#[test]
fn a_terminal_application_asked_to_end_by_a_signal_is_told_it_is_leaving() {
    let test = "a_terminal_application_asked_to_end_by_a_signal_is_told_it_is_leaving";
    let mut own = OwnProcess::new(module_path!(), test);
    if own.is_current() {
        return run_the_application(Termination::EndsTheLoop);
    }
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        let process = InTerminal::start(&mut own, "signal");
        process.send(signal);
        let (status, told) = process.end();
        assert_eq!((status.code(), told.as_str()), (Some(0), LEFT));
    }
}

#[test]
fn a_terminal_application_is_told_it_is_leaving_as_its_terminal_closes() {
    let test = "a_terminal_application_is_told_it_is_leaving_as_its_terminal_closes";
    let mut own = OwnProcess::new(module_path!(), test);
    if own.is_current() {
        return run_the_application(Termination::EndsTheLoop);
    }
    let (_, told) = InTerminal::start(&mut own, "closed").close();
    assert_eq!(told, LEFT);
}

#[test]
fn a_program_that_answers_signals_itself_is_not_ended_for_them() {
    let test = "a_program_that_answers_signals_itself_is_not_ended_for_them";
    let mut own = OwnProcess::new(module_path!(), test);
    if own.is_current() {
        return run_the_application(Termination::LeftToTheProgram);
    }
    let process = InTerminal::start(&mut own, "left");
    process.send(libc::SIGTERM);
    let (status, told) = process.end();
    assert_eq!(
        (status.signal(), told.as_str()),
        (Some(libc::SIGTERM), RESUMED)
    );
}
