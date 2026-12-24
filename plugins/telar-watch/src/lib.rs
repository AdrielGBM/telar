//! Filesystem watching that arrives on the UI thread: [`watch_path`] calls back on the thread that owns the signals whenever a file, or a directory and everything under it, changes.
//!
//! The hard half of "reload when this file changes" is not noticing the change — `notify` does that — it is getting the notification onto the thread that owns the signals, since the watcher calls back from its own. Every app that wanted it wrote that bridge again, and one of them settled for polling mtime on a timer rather than build it.
//!
//! [`telar::spawn_stream`] is the bridge, already in the facade for exactly this shape: many values from a worker, each callback run on the UI thread during a later frame's `drain_tasks`. This crate is written against that public seam alone, the way an application's own code could be.
//!
//! An application depends on it beside `telar`:
//!
//! ```toml
//! # Cargo.toml
//! telar-watch = "0.2.4"
//! ```
//!
//! It ships no `.rsx` tags, so there is nothing to list in `telar.toml`.
//!
//! **Keep this crate on the same version as `telar`.** The [`Task`] [`watch_path`] returns is the facade's own, so a mismatch resolves two copies of the kernel and the task stops being the type `telar` hands out — a type error naming one type twice. It is the same lockstep `telar` and `telar-macros` already have, and for the same reason.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

use std::collections::hash_map::DefaultHasher;
use std::ffi::{OsStr, OsString};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use telar::{Emitter, Task, spawn_stream};

/// One editor save is several filesystem events — a truncate, a write, a rename into place — and a directory copy is thousands. Events are collected until this long has passed with none, so a caller reloads once.
const COALESCE: Duration = Duration::from_millis(50);

/// How long the worker waits before checking whether it has been canceled. It is parked the rest of the time; this only bounds how long a retired watch's thread outlives it.
const CANCEL_POLL: Duration = Duration::from_millis(500);

/// Calls `on_change` on **this** thread whenever `path` changes — a file, or a directory and everything under it, an empty folder made or removed there included. Coalesced, so one save is one call however many events the platform reported.
///
/// A file is watched through its parent directory, so it survives atomic saves (write a temp file, rename over it) and may not exist yet: its creation is a change. If the parent directory does not exist either, the watch cannot start and a `tracing` warning says why. A watcher error or a lost-events rescan is also reported as a change, since events may have been missed.
///
/// It returns once the platform has the watch registered and the tree as it stands is recorded, so every change made after it returns is reported. Both walk the watched directory on this thread, once: recorded later, a change made in between would read as the tree it started from.
///
/// The watch belongs to where it is started: one a component starts stops with that component, and one started as the application is set up runs for as long as the application does. Letting go of the returned [`Task`] leaves it running; [`cancel`](Task::cancel) stops the watch sooner.
///
/// `on_change` takes no argument on purpose. What changed is a question with a different answer on every platform (and no answer at all for a coalesced batch), while *something under here changed, re-read it* is the same everywhere and is what a reloading caller acts on.
///
/// ```ignore
/// telar_watch::watch_path(config_dir, move || settings.set(load_settings()));
/// ```
#[track_caller]
pub fn watch_path(path: impl Into<PathBuf>, mut on_change: impl FnMut() + 'static) -> Task {
    let path = path.into();
    let watch = Watch::start(&path);
    spawn_stream(
        move |out| {
            if let Some(watch) = watch {
                watch.run(&path, out);
            }
        },
        move |()| on_change(),
        || {},
    )
}

/// Whether an event is worth looking at the tree for. `Access` is the class inotify opens and reads under, so dropping it keeps a caller that re-reads on every change from waking itself forever.
///
/// A filter, not the answer: only inotify classifies that finely. FSEvents coalesces and re-labels, so what a read looks like there is decided by [`fingerprint`] instead.
fn worth_checking(event: &Event) -> bool {
    !matches!(event.kind, EventKind::Access(_))
}

/// A file whose timestamp is younger than this, when it is looked at, may still be rewritten without moving the timestamp: filesystems stamp at a coarse tick, so a second save of the same size inside it is indistinguishable by metadata. Such a file is compared by content.
const RACY: Duration = Duration::from_secs(2);

/// One path as a look found it.
#[derive(Debug, PartialEq)]
struct Seen {
    path: PathBuf,
    held: Held,
}

#[derive(Debug, PartialEq)]
enum Held {
    /// A folder, which says only that it is there: its own time moves with every temporary file put in it and taken out.
    Folder,
    File(FileSeen),
}

/// What a file held. `digest` is taken only while the timestamp is [`RACY`], because that is the only time metadata cannot be trusted, and reading every file of a large tree on each burst would not be cheap.
#[derive(Debug)]
struct FileSeen {
    len: u64,
    modified: Option<SystemTime>,
    digest: Option<u64>,
}

impl FileSeen {
    fn of(path: &Path, meta: &std::fs::Metadata, now: SystemTime) -> Self {
        let modified = meta.modified().ok();
        let racy = modified
            .is_none_or(|at| now.duration_since(at).is_ok_and(|age| age < RACY) || at > now);
        let digest = racy.then(|| digest(path)).flatten();
        Self {
            len: meta.len(),
            modified,
            digest,
        }
    }
}

/// Two looks agree when metadata agrees and, where both read the content, the content does too. A file that aged out of the racy window between looks has no digest on one side, and its unchanged timestamp is then the proof.
impl PartialEq for FileSeen {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len
            && self.modified == other.modified
            && match (self.digest, other.digest) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            }
    }
}

fn digest(path: &Path) -> Option<u64> {
    let bytes = std::fs::read(path).ok()?;
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    Some(hasher.finish())
}

/// What a change moves and a look does not: every folder and file under `path`, and for a file its length, its modification time and, for one written moments ago, its content. Reading a file leaves all of these alone, so two equal fingerprints mean nothing happened however the platform labeled its event.
///
/// Cheap because it stats rather than reads, except for files still inside [`RACY`]; it is only reached after a burst of events, which is already the moment the caller re-reads the tree anyway.
fn fingerprint(path: &Path) -> Vec<Seen> {
    fn walk(path: &Path, now: SystemTime, out: &mut Vec<Seen>) {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return;
        };
        let held = match meta.is_dir() {
            true => Held::Folder,
            false => Held::File(FileSeen::of(path, &meta, now)),
        };
        out.push(Seen {
            path: path.to_path_buf(),
            held,
        });
        if meta.is_dir() {
            for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
                walk(&entry.path(), now, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(path, SystemTime::now(), &mut out);
    // `read_dir` answers in whatever order the filesystem holds, which is not stable across calls.
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

enum Signal {
    Touched,
    Lost,
}

/// Where the platform watch goes: a directory is watched recursively, anything else through its parent directory, because an atomic save replaces the file's inode and a watch on the inode dies with it.
struct Target {
    watched: PathBuf,
    mode: RecursiveMode,
    file_name: Option<OsString>,
}

fn target(path: &Path) -> Result<Target, String> {
    if path.is_dir() {
        return Ok(Target {
            watched: path.to_path_buf(),
            mode: RecursiveMode::Recursive,
            file_name: None,
        });
    }
    let Some(file_name) = path.file_name() else {
        return Err("it has no file name".to_owned());
    };
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    if !parent.is_dir() {
        return Err(format!("its directory {} does not exist", parent.display()));
    }
    Ok(Target {
        watched: parent.to_path_buf(),
        mode: RecursiveMode::NonRecursive,
        file_name: Some(file_name.to_owned()),
    })
}

fn names_file(event: &Event, file_name: &OsStr) -> bool {
    event.paths.iter().any(|p| p.file_name() == Some(file_name))
}

/// A registered platform watch, the signals it sends, and the tree as it stood when it was registered.
struct Watch {
    // Kept only to stay registered: dropping it ends the platform watch and disconnects `signals`.
    _watcher: RecommendedWatcher,
    signals: mpsc::Receiver<Signal>,
    seen: Vec<Seen>,
}

impl Watch {
    /// Registers the platform watch for `path` and records the tree after it, so a change made once this returns is one the watch reports; `None`, with a `tracing` warning saying why, when it cannot start.
    fn start(path: &Path) -> Option<Self> {
        let target = match target(path) {
            Ok(target) => target,
            Err(reason) => {
                tracing::warn!("cannot watch {}: {reason}", path.display());
                return None;
            }
        };
        let (tx, signals) = mpsc::channel();
        let file_name = target.file_name.clone();
        let watched = target.watched.clone();
        let mut watcher: RecommendedWatcher = match notify::recommended_watcher(
            move |result: notify::Result<Event>| {
                let signal = match result {
                    Ok(event) if event.need_rescan() => Signal::Lost,
                    Ok(event) if !worth_checking(&event) => return,
                    Ok(event) => match &file_name {
                        Some(name) if !names_file(&event, name) => return,
                        _ => Signal::Touched,
                    },
                    Err(e) => {
                        tracing::warn!(
                            "watcher error under {}: {e}; if this is the inotify limit, raise fs.inotify.max_user_watches",
                            watched.display()
                        );
                        Signal::Lost
                    }
                };
                let _ = tx.send(signal);
            },
        ) {
            Ok(watcher) => watcher,
            Err(e) => {
                tracing::warn!("cannot watch {}: {e}", path.display());
                return None;
            }
        };
        if let Err(e) = watcher.watch(&target.watched, target.mode) {
            tracing::warn!(
                "cannot watch {}: {e}; if this is the inotify limit, raise fs.inotify.max_user_watches",
                path.display()
            );
            return None;
        }
        Some(Self {
            _watcher: watcher,
            signals,
            seen: fingerprint(path),
        })
    }

    /// Reports every change to `path` through `out` until the stream is canceled.
    fn run(mut self, path: &Path, out: Emitter<()>) {
        loop {
            let mut lost = match self.signals.recv_timeout(CANCEL_POLL) {
                Ok(signal) => matches!(signal, Signal::Lost),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if out.is_canceled() {
                        return;
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            };
            // Drain the rest of the burst before reporting, so a save that lands as four events is one reload.
            while let Ok(signal) = self.signals.recv_timeout(COALESCE) {
                lost |= matches!(signal, Signal::Lost);
            }
            if out.is_canceled() {
                return;
            }
            let now = fingerprint(path);
            if now == self.seen && !lost {
                continue;
            }
            self.seen = now;
            out.emit(());
        }
    }
}

#[cfg(test)]
#[path = "watch.test.rs"]
mod tests;
