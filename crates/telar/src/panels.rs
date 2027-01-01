//! A panel of your own in the devtools: what a plugin or an application holds that is on no screen, shown while the app runs, with buttons to act on it.
//!
//! [`register`] one where the state lives, and say in [`Panel::describe`] how that state stands now. Whoever shows the panels asks for the one shown, a few times a second at most, and draws what it is told in its own look: a panel names no size, no color and no component, and it depends on nothing of the devtools.
//!
//! ```
//! use telar::panels::{self, Panel, PanelCell, PanelTone, View};
//!
//! # #[derive(Clone, Copy)]
//! # struct Socket;
//! # struct Message { id: u64, name: String, size: usize }
//! # impl Socket {
//! #     fn attempts(self) -> u32 { 1 }
//! #     fn is_cut(self) -> bool { false }
//! #     fn cut(self, _cut: bool) {}
//! #     fn last_messages(self) -> Vec<Message> { Vec::new() }
//! #     fn resend(self, _id: u64) {}
//! #     fn body(self, _id: u64) -> Vec<String> { Vec::new() }
//! # }
//! struct Connection {
//!     socket: Socket,
//! }
//!
//! impl Panel for Connection {
//!     fn title(&self) -> String {
//!         "Connection".into()
//!     }
//!
//!     fn describe(&self, view: &mut View) {
//!         let socket = self.socket;
//!         view.fact("State", PanelCell::state("open", PanelTone::Success));
//!         view.fact("Attempts", socket.attempts());
//!         view.switch("Offline", socket.is_cut(), move |on| socket.cut(on));
//!         view.table(["Message", "Size"], |rows| {
//!             for message in socket.last_messages() {
//!                 let id = message.id;
//!                 let mut row = rows.row(id, [message.name.into(), message.size.into()]);
//!                 row.button("Send again", move || socket.resend(id));
//!                 row.detail(move |view| view.data("Body", &socket.body(id)));
//!             }
//!         });
//!     }
//! }
//!
//! # let socket = Socket;
//! let log = panels::register(|| Connection { socket });
//! ```
//!
//! What happens in it, [`register`]'s answer writes down, so a panel opened late still tells what led there:
//!
//! ```
//! # use telar::panels::{Entry, Log, PanelTone};
//! # fn told(log: Log) {
//! log.record(|| Entry::new("Received").with("hello").about(7));
//! let sending = log.begin(|| Entry::new("Send"));
//! sending.finish(PanelTone::Success);
//! # }
//! ```
//!
//! Nothing is read while no panel is shown, and nothing is subscribed to: describing a panel re-runs nothing and keeps nothing alive. In a build without the devtools the same code compiles and [`register`] does nothing, not even making the panel, so there is no build flag to put around it.
//!
//! What a panel says is written in plain English where it is described, rather than in a catalog that would ship with the app.

#[cfg(feature = "panels")]
mod history;
mod log;
#[cfg(feature = "panels")]
pub(crate) mod place;
#[cfg(feature = "panels")]
pub(crate) mod registry;
#[cfg(not(feature = "panels"))]
#[path = "panels/absent.rs"]
pub(crate) mod registry;
mod value;
mod view;

pub use log::{Entry, Log, Work};
pub use ui_tree::{Kept, PanelCell, PanelTone};
pub use view::{Button, Row, Rows, View};

/// Something the devtools can show of what a plugin or an application holds.
///
/// The type is the panel's identity: the same one stays open across a rebuild, and two of a type are told apart by the order they were registered in.
pub trait Panel: 'static {
    /// What the panel is called in the list of them. Two of a type say here what tells them apart.
    fn title(&self) -> String;

    /// Says how things stand now, into `view`. Runs each time the panel is read while it is shown and at no other time, untracked, in the surface it was registered on: reading a signal here follows nothing.
    fn describe(&self, view: &mut View);
}

/// Adds the panel `make` builds to the ones the devtools show, and answers where what happens in it is written.
///
/// It belongs to the owner in force here, a component or the surface's own outside every one, and goes with it, as a [`spawn_task`](crate::spawn_task) started here would; under none, as in [`detached`](crate::detached), it stays for the run. In a build without the devtools `make` never runs.
pub fn register<P: Panel>(make: impl FnOnce() -> P) -> Log {
    Log::of(registry::register(make))
}

#[cfg(test)]
#[path = "panels.test.rs"]
mod tests;
