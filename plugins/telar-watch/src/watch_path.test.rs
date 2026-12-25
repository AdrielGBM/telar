//! Integration test for `watch_path`: a real file change, a real platform watcher, and the callback landing on the thread that asked for it.
//!
//! Nothing here can be unit-tested — the whole point of the helper is the hop from the watcher's thread to the UI thread, and a test that stubbed the watcher would assert only that `spawn_stream` works.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use telar::backend::drain_tasks;
use telar_watch::watch_path;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("telar-watch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Drains delivered task values until `hits` stops rising, or gives up. Stands in for the runner's per-frame `drain_tasks`.
fn settle_until(hits: &Rc<Cell<usize>>, want: usize, timeout: Duration) -> usize {
    let deadline = Instant::now() + timeout;
    while hits.get() < want && Instant::now() < deadline {
        drain_tasks();
        std::thread::sleep(Duration::from_millis(10));
    }
    drain_tasks();
    hits.get()
}

#[test]
fn a_write_under_the_watched_directory_reaches_the_ui_thread() {
    let dir = scratch("write");
    let hits = Rc::new(Cell::new(0usize));

    let counted = Rc::clone(&hits);
    let watch = watch_path(&dir, move || counted.set(counted.get() + 1));

    std::fs::write(dir.join("config.toml"), "a = 1\n").unwrap();

    assert!(
        settle_until(&hits, 1, Duration::from_secs(10)) >= 1,
        "the write never reached the callback"
    );

    watch.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A canceled watch stops calling back. Without this the `Task` would be decoration: the callback usually writes a signal belonging to state the caller is in the middle of tearing down.
#[test]
fn a_canceled_watch_stops_reporting() {
    let dir = scratch("cancel");
    let hits = Rc::new(Cell::new(0usize));

    let counted = Rc::clone(&hits);
    let watch = watch_path(&dir, move || counted.set(counted.get() + 1));
    std::fs::write(dir.join("first.toml"), "a = 1\n").unwrap();
    let before = settle_until(&hits, 1, Duration::from_secs(10));
    assert!(before >= 1, "the watch never reported at all");

    watch.cancel();
    std::fs::write(dir.join("second.toml"), "b = 2\n").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    drain_tasks();

    assert_eq!(hits.get(), before, "a canceled watch kept reporting");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Reading a watched file is not a change to it.**
///
/// The platform reports opens and reads alongside the writes — inotify is asked for `IN_OPEN` — so a watcher that forwards every event it is handed answers "something changed" to a caller that was only looking. A caller that re-reads the tree when told to then tells itself to re-read it, and one reading on a frame loop never stops.
#[test]
fn reading_a_watched_file_is_not_a_change() {
    let dir = scratch("read");
    let file = dir.join("held.toml");
    std::fs::write(&file, "a = 1\n").unwrap();

    let hits = Rc::new(Cell::new(0usize));
    let counted = Rc::clone(&hits);
    let watch = watch_path(&dir, move || counted.set(counted.get() + 1));

    for _ in 0..20 {
        let _ = std::fs::read_to_string(&file).unwrap();
    }
    std::thread::sleep(Duration::from_millis(300));
    drain_tasks();
    assert_eq!(hits.get(), 0, "reading the file reported it as changed");

    // And the watch is still live: what it drops is the looking, not the watching.
    std::fs::write(&file, "a = 2\n").unwrap();
    assert!(
        settle_until(&hits, 1, Duration::from_secs(10)) >= 1,
        "the write after the reads never reached the callback"
    );

    watch.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}

fn atomic_save(file: &std::path::Path, contents: &str) {
    let temp = file.with_extension("tmp");
    std::fs::write(&temp, contents).unwrap();
    std::fs::rename(&temp, file).unwrap();
}

/// An atomic save replaces the file's inode; a watch on the inode itself ends at the first one.
#[test]
fn a_watched_file_survives_repeated_atomic_saves() {
    let dir = scratch("atomic");
    let file = dir.join("held.toml");
    std::fs::write(&file, "a = 1\n").unwrap();

    let hits = Rc::new(Cell::new(0usize));
    let counted = Rc::clone(&hits);
    let watch = watch_path(&file, move || counted.set(counted.get() + 1));

    atomic_save(&file, "a = 2\n");
    assert!(
        settle_until(&hits, 1, Duration::from_secs(10)) >= 1,
        "the first atomic save was missed"
    );

    atomic_save(&file, "a = 33\n");
    assert!(
        settle_until(&hits, 2, Duration::from_secs(10)) >= 2,
        "the second atomic save was missed"
    );

    watch.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_save_of_the_same_size_within_the_same_timestamp_tick_is_still_a_change() {
    let dir = scratch("same-tick");
    let file = dir.join("held.toml");
    std::fs::write(&file, "a = 1\n").unwrap();
    let stamp = std::fs::metadata(&file).unwrap().modified().unwrap();

    let hits = Rc::new(Cell::new(0usize));
    let counted = Rc::clone(&hits);
    let watch = watch_path(&file, move || counted.set(counted.get() + 1));

    let temp = file.with_extension("tmp");
    std::fs::write(&temp, "a = 2\n").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&temp)
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    std::fs::rename(&temp, &file).unwrap();
    assert!(
        settle_until(&hits, 1, Duration::from_secs(10)) >= 1,
        "a save that kept the size and the timestamp was missed"
    );

    watch.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A change lands only once the burst it came in is over, so each step waits for its own.
#[test]
fn an_empty_folder_made_renamed_or_removed_is_a_change() {
    let dir = scratch("folder");
    let hits = Rc::new(Cell::new(0usize));
    let counted = Rc::clone(&hits);
    let watch = watch_path(&dir, move || counted.set(counted.get() + 1));

    std::fs::create_dir(dir.join("new")).unwrap();
    assert_eq!(settle_until(&hits, 1, Duration::from_secs(10)), 1, "made");
    std::fs::rename(dir.join("new"), dir.join("named")).unwrap();
    assert_eq!(
        settle_until(&hits, 2, Duration::from_secs(10)),
        2,
        "renamed"
    );
    std::fs::remove_dir(dir.join("named")).unwrap();
    assert_eq!(
        settle_until(&hits, 3, Duration::from_secs(10)),
        3,
        "removed"
    );

    watch.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sibling_file_is_not_a_change_to_the_watched_file() {
    let dir = scratch("sibling");
    let file = dir.join("held.toml");
    std::fs::write(&file, "a = 1\n").unwrap();

    let hits = Rc::new(Cell::new(0usize));
    let counted = Rc::clone(&hits);
    let watch = watch_path(&file, move || counted.set(counted.get() + 1));

    std::fs::write(dir.join("other.toml"), "b = 1\n").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    drain_tasks();
    assert_eq!(hits.get(), 0, "a sibling's write was reported");

    watch.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_does_not_exist_yet_reports_its_creation() {
    let dir = scratch("missing-file");
    let file = dir.join("later.toml");

    let hits = Rc::new(Cell::new(0usize));
    let counted = Rc::clone(&hits);
    let watch = watch_path(&file, move || counted.set(counted.get() + 1));

    std::fs::write(&file, "a = 1\n").unwrap();
    assert!(
        settle_until(&hits, 1, Duration::from_secs(10)) >= 1,
        "the creation was missed"
    );

    watch.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_path_with_no_existing_directory_never_reports() {
    let dir = scratch("missing-dir");
    let file = dir.join("absent/later.toml");

    let hits = Rc::new(Cell::new(0usize));
    let counted = Rc::clone(&hits);
    let watch = watch_path(&file, move || counted.set(counted.get() + 1));

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "a = 1\n").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    drain_tasks();
    assert_eq!(hits.get(), 0);

    watch.cancel();
    let _ = std::fs::remove_dir_all(&dir);
}
