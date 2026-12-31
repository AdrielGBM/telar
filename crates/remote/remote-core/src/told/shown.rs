//! How a cache stands when a tool asks.

use std::panic::Location;
use std::rc::Rc;
use std::time::Duration;

use crate::{Activity, RunId};

/// What a cache holds and what it is sending.
#[derive(Default)]
pub struct Told {
    /// Every resource held or asked for, by name.
    pub resources: Vec<Resource>,
    /// Every write that has yet to end, in the order they are sent, then those that are not sent any more.
    pub writes: Vec<Write>,
}

/// Whether what is held of a resource is worth showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Nothing arrived yet.
    Loading,
    /// It is taken to be true.
    Fresh,
    /// It is shown, and asked for the next time there is a reason to.
    Stale,
    /// Nothing arrived, and why is told.
    Failed,
}

/// What there is to show of the data of a resource.
pub enum Held {
    /// Nothing arrived.
    Nothing,
    /// The JSON its [`Keep`](crate::Keep) writes.
    Json(String),
    /// It is held, and nothing says how to write it.
    Untold,
}

/// One entry of a cache.
pub struct Resource {
    /// Its type and its key, which tell it from every other.
    pub name: String,
    /// Whether what it holds is worth showing.
    pub standing: Standing,
    /// What is being done about it.
    pub activity: Activity,
    /// How long ago its data arrived.
    pub age: Option<Duration>,
    /// How many places read it.
    pub readers: usize,
    /// How many writes under way it shows the edits of.
    pub edits: usize,
    /// Why the last request came to nothing, until one does not.
    pub error: Option<String>,
    /// Where it was first asked for.
    pub asked_at: &'static Location<'static>,
    /// Works out what to show of its data, which may be large.
    pub held: Rc<dyn Fn() -> Held>,
    /// Asks for it now.
    pub refresh: Rc<dyn Fn()>,
    /// Has it be out of date.
    pub invalidate: Rc<dyn Fn()>,
    /// Lets go of it, to be asked for from nothing by whatever reads it.
    pub forget: Rc<dyn Fn()>,
}

/// Where a write stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteStanding {
    /// It is the next of its lane, and this is done about it.
    First(Activity),
    /// One of its lane goes before it.
    Behind,
    /// The server said no to it, or nothing reads what it was given.
    Refused,
    /// It was left by another run of the application, and nothing resumes it.
    Unresumed,
}

/// One run of a mutation.
pub struct Write {
    /// Its type, or what it is written down as.
    pub name: String,
    /// Which run it is, as the server is told.
    pub id: RunId,
    /// Where it stands.
    pub standing: WriteStanding,
    /// What it was given, as JSON, where it is written down.
    pub input: Option<String>,
    /// Runs it anew and lets go of it, for one that is not sent any more.
    pub again: Option<[Rc<dyn Fn()>; 2]>,
}
