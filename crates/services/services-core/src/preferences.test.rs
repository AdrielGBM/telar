use std::ops::AddAssign;

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("telar-prefs-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("app").join("preferences")
}

#[test]
fn a_file_store_keeps_what_it_was_told_for_the_next_run() {
    let path = scratch("keeps");
    let store = FileStore::open(&path);
    store.set("telar.scheme", Some("dark"));
    store.set("odd\tkey", Some("a line\nand a \\ back"));
    store.set("gone", Some("x"));
    store.set("gone", None);
    let next_run = FileStore::open(&path);
    assert_eq!(next_run.get("telar.scheme").as_deref(), Some("dark"));
    assert_eq!(
        next_run.get("odd\tkey").as_deref(),
        Some("a line\nand a \\ back")
    );
    assert_eq!(next_run.get("gone"), None);
}

#[test]
fn a_file_that_does_not_exist_is_an_empty_store() {
    let store = FileStore::open(scratch("missing"));
    assert_eq!(store.get("anything"), None);
}

#[test]
fn without_a_store_installed_a_preference_holds_for_the_run() {
    store_preference("run.only", Some("yes"));
    assert_eq!(stored_preference("run.only").as_deref(), Some("yes"));
    store_preference("run.only", None);
    assert_eq!(stored_preference("run.only"), None);
}

#[test]
fn what_a_run_keeps_in_memory_is_one_for_each_type_until_it_is_forgotten() {
    run_memory::<Mutex<u32>>().lock().unwrap().add_assign(1);
    assert_eq!(*run_memory::<Mutex<u32>>().lock().unwrap(), 1);
    assert_eq!(*run_memory::<Mutex<u64>>().lock().unwrap(), 0);
    store_preference("run.only", Some("yes"));
    std::thread::spawn(|| assert_eq!(*run_memory::<Mutex<u32>>().lock().unwrap(), 0))
        .join()
        .expect("another thread has its own");

    forget_run_memory();
    assert_eq!(*run_memory::<Mutex<u32>>().lock().unwrap(), 0);
    assert_eq!(stored_preference("run.only"), None);
}

#[test]
fn a_file_that_is_not_text_is_not_overwritten() {
    let path = scratch("binary");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let bytes = [0xff, 0xfe, 0x00, b'\t', 0xc0];
    std::fs::write(&path, bytes).unwrap();
    let store = FileStore::open(&path);
    store.set("telar.scheme", Some("dark"));
    assert_eq!(store.get("telar.scheme").as_deref(), Some("dark"));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn a_path_that_cannot_be_read_is_not_replaced() {
    let path = scratch("directory");
    std::fs::create_dir_all(&path).unwrap();
    let store = FileStore::open(&path);
    store.set("telar.scheme", Some("dark"));
    assert!(path.is_dir());
}
