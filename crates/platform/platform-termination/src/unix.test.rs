use std::io::{BufRead, BufReader};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use test_process::OwnProcess;

use super::*;

/// Longer than any machine takes to deliver a signal, so only a test about to fail waits for it.
const DEADLINE: Duration = Duration::from_secs(30);
/// How long is given to a request that must not come.
const QUIET: Duration = Duration::from_millis(200);

const READY: &str = "ready";
const HEARD: &str = "heard";

/// What the process under test does: watches, prints each request it hears, and lives until something else ends it.
fn watch_and_stay() {
    let (heard, requests) = mpsc::channel();
    let _watch = crate::watch(move || heard.send(()).unwrap());
    println!("{READY}");
    while requests.recv_timeout(DEADLINE).is_ok() {
        println!("{HEARD}");
    }
}

/// The process under test, asked to end from this one.
struct Asked {
    child: Child,
    lines: mpsc::Receiver<String>,
}

impl Asked {
    fn start(own: &OwnProcess) -> Self {
        let mut child = own
            .command()
            .stdout(Stdio::piped())
            .spawn()
            .expect("start the process under test");
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (told, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                let _ = told.send(line);
            }
        });
        let asked = Self { child, lines };
        asked.wait_for(READY);
        asked
    }

    fn wait_for(&self, word: &str) {
        while !self
            .lines
            .recv_timeout(DEADLINE)
            .unwrap_or_else(|e| panic!("the process never said `{word}`: {e}"))
            .contains(word)
        {}
    }

    fn send(&self, signal: c_int) {
        // SAFETY: the process is this test's own child, which has not been waited for.
        assert_eq!(unsafe { libc::kill(self.child.id() as i32, signal) }, 0);
    }

    fn end(mut self) -> ExitStatus {
        self.child.wait().expect("the process under test ends")
    }
}

#[test]
fn the_first_request_is_heard_and_the_second_ends_the_process() {
    let own = OwnProcess::new(
        module_path!(),
        "the_first_request_is_heard_and_the_second_ends_the_process",
    );
    if own.is_current() {
        return watch_and_stay();
    }
    for (first, second) in [(SIGTERM, SIGTERM), (SIGINT, SIGINT), (SIGTERM, SIGINT)] {
        let process = Asked::start(&own);
        process.send(first);
        process.wait_for(HEARD);
        process.send(second);
        assert_eq!(process.end().signal(), Some(second));
    }
}

#[test]
fn a_terminal_that_closes_may_say_so_twice() {
    let own = OwnProcess::new(module_path!(), "a_terminal_that_closes_may_say_so_twice");
    if own.is_current() {
        return watch_and_stay();
    }
    let process = Asked::start(&own);
    process.send(SIGHUP);
    process.wait_for(HEARD);
    process.send(SIGHUP);
    process.wait_for(HEARD);
    process.send(SIGTERM);
    process.wait_for(HEARD);
    process.send(SIGTERM);
    assert_eq!(process.end().signal(), Some(SIGTERM));
}

#[test]
fn a_signal_ends_the_process_once_nothing_watches() {
    let own = OwnProcess::new(
        module_path!(),
        "a_signal_ends_the_process_once_nothing_watches",
    );
    if own.is_current() {
        drop(crate::watch(|| println!("{HEARD}")));
        println!("{READY}");
        std::thread::sleep(DEADLINE);
        return;
    }
    for signal in ENDING {
        let process = Asked::start(&own);
        process.send(signal);
        assert_eq!(process.end().signal(), Some(signal));
    }
}

#[test]
fn a_watch_outlives_the_one_it_took_the_place_of() {
    OwnProcess::new(
        module_path!(),
        "a_watch_outlives_the_one_it_took_the_place_of",
    )
    .run(|| {
        let replaced = crate::watch(|| {});
        let (heard, requests) = mpsc::channel();
        let _watch = crate::watch(move || heard.send(()).unwrap());
        drop(replaced);
        signal_hook::low_level::raise(SIGTERM).unwrap();
        requests.recv_timeout(DEADLINE).unwrap();
    });
}

#[test]
fn a_signal_the_program_handles_or_ignores_is_left_to_it() {
    OwnProcess::new(
        module_path!(),
        "a_signal_the_program_handles_or_ignores_is_left_to_it",
    )
    .run(|| {
        let handled = Arc::new(AtomicBool::new(false));
        flag::register(SIGTERM, handled.clone()).unwrap();
        // SAFETY: ignoring a signal runs nothing.
        unsafe { libc::signal(SIGHUP, libc::SIG_IGN) };
        let (heard, requests) = mpsc::channel();
        let _watch = crate::watch(move || heard.send(()).unwrap());

        signal_hook::low_level::raise(SIGTERM).unwrap();
        signal_hook::low_level::raise(SIGHUP).unwrap();
        assert!(requests.recv_timeout(QUIET).is_err());
        assert!(handled.load(Ordering::SeqCst));

        signal_hook::low_level::raise(SIGINT).unwrap();
        requests.recv_timeout(DEADLINE).unwrap();
    });
}
