use std::path::{Path, PathBuf};

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cargo-telar-interrupt-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn removal(path: &Path) -> TakeBack {
    let path = path.to_path_buf();
    Box::new(move || {
        let _ = std::fs::remove_file(path);
    })
}

#[test]
fn an_interruption_takes_back_each_file_still_held_and_only_those() {
    static LEFTOVERS: Leftovers = Leftovers::new();
    let dir = scratch("held");
    let [held, kept, untracked] = ["held", "kept", "untracked"].map(|name| dir.join(name));
    for file in [&held, &kept, &untracked] {
        std::fs::write(file, "").unwrap();
    }
    let holding = LEFTOVERS.add(removal(&held));
    drop(LEFTOVERS.add(removal(&kept)));
    assert!(holding.is_held());

    LEFTOVERS.take_back_all();
    assert!(!held.exists());
    assert!(kept.exists());
    assert!(untracked.exists());
    assert!(!holding.is_held(), "each file is taken back once");
}

#[test]
fn letting_go_of_one_hold_on_a_file_keeps_another() {
    static LEFTOVERS: Leftovers = Leftovers::new();
    let file = scratch("two-holds").join("shared");
    std::fs::write(&file, "").unwrap();
    let first = LEFTOVERS.add(removal(&file));
    let later = LEFTOVERS.add(removal(&file));
    drop(first);
    assert!(later.is_held());
    LEFTOVERS.take_back_all();
    assert!(!file.exists());
}

#[test]
fn a_file_already_gone_is_no_trouble() {
    static LEFTOVERS: Leftovers = Leftovers::new();
    let gone = scratch("gone").join("never-written");
    let _gone = LEFTOVERS.add(removal(&gone));
    LEFTOVERS.take_back_all();
}
