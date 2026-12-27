//! Who answers when the process is asked to end from outside.

/// Who answers when the process is asked to end from outside: a signal that ends it by default (SIGHUP, SIGINT, SIGTERM), its console closing, or the session ending. Heard by the platforms that run as a process of their own, a desktop window and a terminal; the others are told of their end by the system that holds them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Termination {
    /// The event loop ends the ordinary way, with the application told that it is leaving. A second SIGINT, SIGTERM or Ctrl+C ends the process at once.
    ///
    /// On Unix a signal the program already handles as the loop starts, or was started ignoring, is left to it without asking.
    #[default]
    EndsTheLoop,
    /// Nothing is listened for: the program answers by itself, or the system does what it does by default.
    LeftToTheProgram,
}
