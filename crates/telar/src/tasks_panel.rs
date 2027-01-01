//! The panel of background tasks: what runs and what started it, with a button to cancel each, and how each of the last ones ended.

use std::collections::{BTreeMap, HashMap};
use std::panic::Location;

use reactive_core::{
    Home, SurfaceHandle, TaskEnding, TaskEvent, TaskId, TaskInfo, TaskKind, TaskRegistration,
    cancel_task, detached, enter_surface, enter_surface_if_alive, in_surface_world, observe_tasks,
    owner_is_root, running_tasks, thread_clock_now, wall_now,
};
use ui_core::peek_surface_title;
use web_time::UNIX_EPOCH;

use crate::panels::{self, Entry, Log, Panel, PanelCell, PanelTone, Rows, View, Work};

reactive_core::dropless_thread_local! {
    static WATCH: released Option<Watch> = const { None };
}

/// Has the thread have a panel of every task in it, from when the first one starts.
pub(crate) fn watch() {
    if WATCH.with(|watch| watch.borrow().is_some()) {
        return;
    }
    let told = enter_surface(None, || detached(|| observe_tasks(hear)));
    let watch = Watch {
        seen: BTreeMap::new(),
        logs: HashMap::new(),
        canvases: Vec::new(),
        ended_first: HashMap::new(),
        build: wall_now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos()),
        _told: told,
    };
    WATCH.with(|slot| slot.replace(Some(watch)));
    running_tasks().into_iter().for_each(begin);
}

/// Has the active surface, a canvas shown beside others, have a panel of the tasks started in it alone.
#[cfg(feature = "previews")]
pub(crate) fn open_canvas() {
    watch();
    let Some(canvas) = reactive_core::current_surface() else {
        return;
    };
    with_watch(|watch| watch.canvases.push(canvas));
    in_surface_world(|| {
        reactive_core::on_cleanup(move || {
            with_watch(|watch| {
                watch.canvases.retain(|open| *open != canvas);
                watch.logs.remove(&Some(canvas));
            });
        });
    });
}

struct Watch {
    /// Every task that runs, and every one that ended and whose work goes on.
    seen: BTreeMap<TaskId, Seen>,
    /// The history of each panel there is, by the canvas it is of.
    logs: HashMap<Option<SurfaceHandle>, Log>,
    canvases: Vec<SurfaceHandle>,
    /// How the tasks ended that somebody told of their start earlier ended there and then, until this hears that they started.
    ended_first: HashMap<TaskId, TaskEnding>,
    /// What tells the tasks of this build from those of the one before it, whose history goes on in the same panel.
    build: u128,
    _told: TaskRegistration,
}

struct Seen {
    /// Of its row, and of what its history is about.
    key: String,
    /// As it stood when it was last told of.
    task: TaskInfo,
    lasts_as_long_as: &'static str,
    ended: Option<TaskEnding>,
    /// The panels it is in, by the canvas each is of.
    shown_in: Vec<Option<SurfaceHandle>>,
    /// What tells of it in the history of each, until it ends.
    history: Vec<Work>,
}

/// Runs `f` with nothing of the application's in it, as the watch is borrowed meanwhile. `None` once nobody watches.
fn with_watch<R>(f: impl FnOnce(&mut Watch) -> R) -> Option<R> {
    WATCH.with(|watch| watch.borrow_mut().as_mut().map(f))
}

fn hear(event: &TaskEvent) {
    match *event {
        TaskEvent::Started(task) => begin(task),
        TaskEvent::Described(task) => {
            with_watch(|watch| {
                if let Some(seen) = watch.seen.get_mut(&task.id) {
                    seen.task = task;
                    for work in &seen.history {
                        work.retell(|| entry_of(&task, &seen.key, None));
                    }
                }
            });
        }
        TaskEvent::Ended(task, how) => end(task, how),
        TaskEvent::WorkerDone(id) => {
            with_watch(|watch| watch.seen.remove(&id));
        }
    }
}

fn begin(task: TaskInfo) {
    let Some((canvases, build)) = with_watch(|watch| (watch.canvases.clone(), watch.build)) else {
        return;
    };
    let key = format!("{:?} of {build}", task.id);
    let home = enter_surface(task.surface, || detached(Home::here));
    let around = canvases
        .into_iter()
        .filter(|canvas| home.is_within(*canvas));
    let shown_in: Vec<_> = std::iter::once(None).chain(around.map(Some)).collect();
    let history = shown_in
        .iter()
        .filter_map(|canvas| log_of(*canvas))
        .map(|log| log.begin(|| entry_of(&task, &key, None)))
        .collect();
    let seen = Seen {
        key,
        task,
        lasts_as_long_as: match task.owner {
            None => "the application",
            Some(owner) if owner_is_root(owner) => "its surface",
            Some(_) => "a component",
        },
        ended: None,
        shown_in,
        history,
    };
    let ended = with_watch(|watch| {
        watch.seen.insert(task.id, seen);
        watch.ended_first.remove(&task.id)
    });
    if let Some(how) = ended.flatten() {
        end(task, how);
    }
}

fn end(task: TaskInfo, how: TaskEnding) {
    let ended = with_watch(|watch| {
        let Some(seen) = watch.seen.get_mut(&task.id) else {
            watch.ended_first.insert(task.id, how);
            return None;
        };
        seen.task = task;
        seen.ended = Some(how);
        let key = seen.key.clone();
        let history = std::mem::take(&mut seen.history);
        if task.kind == TaskKind::Future {
            watch.seen.remove(&task.id);
        }
        Some((key, history))
    });
    let Some((key, history)) = ended.flatten() else {
        return;
    };
    for work in history {
        work.retell(|| entry_of(&task, &key, Some(how)));
        work.finish(tone_of(how));
    }
}

/// The history of the panel of `canvas`, or of the thread's own, which is registered as it is first asked for. `None` once the canvas is gone.
fn log_of(canvas: Option<SurfaceHandle>) -> Option<Log> {
    if let Some(log) = with_watch(|watch| watch.logs.get(&canvas).copied()).flatten() {
        return Some(log);
    }
    let register = || panels::register(|| TasksPanel { canvas });
    let log = match canvas {
        None => enter_surface(None, || detached(register)),
        Some(_) => enter_surface_if_alive(canvas, || in_surface_world(register))?,
    };
    with_watch(|watch| watch.logs.insert(canvas, log));
    Some(log)
}

struct TasksPanel {
    /// The canvas whose tasks it tells of, `None` for every one of the thread.
    canvas: Option<SurfaceHandle>,
}

impl Panel for TasksPanel {
    fn title(&self) -> String {
        match self.canvas {
            None => "Background tasks".into(),
            Some(_) => "Background tasks (canvas)".into(),
        }
    }

    fn describe(&self, view: &mut View) {
        let running: HashMap<TaskId, TaskInfo> = running_tasks()
            .into_iter()
            .map(|task| (task.id, task))
            .collect();
        let shown: Vec<Shown> = with_watch(|watch| {
            let seen = watch.seen.values();
            seen.filter(|seen| seen.shown_in.contains(&self.canvas))
                .map(|seen| Shown {
                    key: seen.key.clone(),
                    task: *running.get(&seen.task.id).unwrap_or(&seen.task),
                    lasts_as_long_as: seen.lasts_as_long_as,
                    ended: seen.ended,
                })
                .collect()
        })
        .unwrap_or_default();
        if shown.is_empty() {
            view.text("No background task is running.");
            return;
        }
        view.table(
            [
                "Task",
                "Kind",
                "State",
                "For",
                "Delivered",
                "Lasts as long as",
            ],
            |rows| shown.iter().for_each(|shown| shown.tell(rows)),
        );
        view.text(
            "Canceling a task discards what it has yet to deliver. Work already under way on a thread is not interrupted, and stays listed until it ends.",
        );
    }
}

struct Shown {
    key: String,
    task: TaskInfo,
    lasts_as_long_as: &'static str,
    ended: Option<TaskEnding>,
}

impl Shown {
    fn tell(&self, rows: &mut Rows<'_, 6>) {
        let task = self.task;
        let state = match self.ended {
            None => PanelCell::state("running", PanelTone::Info),
            Some(how) => {
                let ended = format!("{}, still working", ending_of(how));
                PanelCell::state(ended, tone_of(how))
            }
        };
        let cells = [
            called(&task).into(),
            kind_of(&task).into(),
            state,
            thread_clock_now()
                .saturating_duration_since(task.started)
                .into(),
            task.delivered.into(),
            self.lasts_as_long_as.into(),
        ];
        let mut row = rows.row(&self.key, cells);
        if self.ended.is_none() {
            let cancel = match task.kind {
                TaskKind::Task => "Cancel and discard its result",
                TaskKind::Stream => "Cancel and discard the rest",
                TaskKind::Future => "Cancel and drop it where it waits",
            };
            row.button(cancel, move || {
                cancel_task(task.id);
            })
            .tone(PanelTone::Danger);
        }
        row.detail(|view| {
            view.fact("Started at", place_of(task.origin.at));
            let title = enter_surface_if_alive(task.surface, peek_surface_title);
            if let Some(title) = title.filter(|title| !title.is_empty()) {
                view.fact("Delivers in", title);
            }
        });
    }
}

fn entry_of(task: &TaskInfo, key: &str, ended: Option<TaskEnding>) -> Entry {
    let place = task.origin.name.map(|_| place_of(task.origin.at));
    let stands = ended.map_or_else(|| kind_of(task), ending_of);
    let with: Vec<&str> = place.as_deref().into_iter().chain([stands]).collect();
    Entry::new(called(task)).with(with.join(" · ")).about(key)
}

fn called(task: &TaskInfo) -> String {
    let named = task.origin.name.map(str::to_owned);
    named.unwrap_or_else(|| place_of(task.origin.at))
}

fn kind_of(task: &TaskInfo) -> &'static str {
    match task.kind {
        TaskKind::Task => "task",
        TaskKind::Stream => "stream",
        TaskKind::Future => "future",
    }
}

fn ending_of(how: TaskEnding) -> &'static str {
    match how {
        TaskEnding::Delivered => "delivered",
        TaskEnding::Canceled => "canceled",
        TaskEnding::OwnerGone => "never answered, what it belonged to is gone",
        TaskEnding::WorkPanicked => "its work panicked",
        TaskEnding::CallbackPanicked => "its callback panicked",
    }
}

fn tone_of(how: TaskEnding) -> PanelTone {
    match how {
        TaskEnding::Delivered => PanelTone::Success,
        TaskEnding::Canceled => PanelTone::Neutral,
        TaskEnding::OwnerGone => PanelTone::Warning,
        TaskEnding::WorkPanicked | TaskEnding::CallbackPanicked => PanelTone::Danger,
    }
}

/// Where `at` is as its author knows it: a file and a line, or for code generated from a `.rsx` that file alone, since the line is not one of its own.
fn place_of(at: &Location<'_>) -> String {
    rsx_of(at.file()).unwrap_or_else(|| format!("{}:{}", at.file(), at.line()))
}

/// The `.rsx` under its package's sources that the Rust in `file` was generated from, `None` for Rust a person wrote. A `..` is taken back off the name before it, as the compiler names a module by the path that reached it.
fn rsx_of(file: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in file.split(['/', '\\']) {
        match part {
            "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let at = parts
        .windows(2)
        .position(|pair| pair[0] == ".telar" && pair[1].starts_with("build"))?;
    let written = parts[at + 2..].join("/");
    Some(format!("{}.rsx", written.strip_suffix(".rs")?))
}

#[cfg(test)]
#[path = "tasks_panel.test.rs"]
mod tests;
