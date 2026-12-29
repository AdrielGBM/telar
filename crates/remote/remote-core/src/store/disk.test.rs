use std::time::Duration;

use reactive_core::advance_clock;

use super::*;
use crate::test_server::finish;

fn icon(name: &str) -> StoreKey {
    StoreKey::new("icon", name)
}

fn files(root: &Path) -> Vec<PathBuf> {
    let kinds = entries(root).expect("the directory is read");
    kinds
        .iter()
        .flat_map(|kind| entries(kind).expect("the directory is read"))
        .collect()
}

#[test]
fn another_run_finds_what_this_one_kept() {
    let root = tempfile::tempdir().unwrap();
    finish(DiskCache::new(root.path()).write(&icon("home"), b"a house".to_vec()));

    let found = finish(DiskCache::new(root.path()).read(&icon("home")));
    assert_eq!(found.as_deref(), Some(&b"a house"[..]));
}

#[test]
fn a_record_written_again_leaves_nothing_else_beside_it() {
    let root = tempfile::tempdir().unwrap();
    let cache = DiskCache::new(root.path());
    finish(cache.write(&icon("home"), b"a house".to_vec()));
    finish(cache.write(&icon("home"), b"another".to_vec()));
    assert_eq!(files(root.path()).len(), 1);
}

#[test]
fn a_file_name_is_one_every_system_takes() {
    for name in ["", "../../etc/passwd", "CON", "nul.", "COM1", "a\\b:c*?"] {
        let file_name = file_name(name);
        assert!(
            file_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "{name}: {file_name}"
        );
        assert_eq!(file_name.rsplit('-').next().map(str::len), Some(32));
    }
}

#[test]
fn what_another_run_kept_counts_towards_the_budget() {
    let root = tempfile::tempdir().unwrap();
    for name in ["first", "second", "third"] {
        finish(DiskCache::new(root.path()).write(&icon(name), vec![0; 1_000]));
        advance_clock(Duration::from_secs(60));
    }
    let cache = DiskCache::new(root.path()).with_budget(2_500);
    finish(cache.write(&icon("fourth"), vec![0; 1_000]));

    let held: u64 = files(root.path())
        .iter()
        .map(|path| path.metadata().unwrap().len())
        .sum();
    assert!(held <= 2_500, "{held}");
    assert!(finish(cache.read(&icon("fourth"))).is_some());
    assert_eq!(finish(cache.read(&icon("first"))), None);
}

#[test]
fn a_file_that_is_no_record_is_a_miss_and_is_written_over() {
    let root = tempfile::tempdir().unwrap();
    let cache = DiskCache::new(root.path());
    finish(cache.write(&icon("home"), b"a house".to_vec()));
    let path = files(root.path()).remove(0);
    for torn in [&b""[..], b"tlr1", b"<svg/>", b"tlr1\xff\xff\xff\xffhome"] {
        fs::write(&path, torn).unwrap();
        assert_eq!(finish(cache.read(&icon("home"))), None);
        assert_eq!(finish(cache.keys("icon")), []);
    }
    finish(cache.write(&icon("home"), b"a house".to_vec()));
    assert!(finish(cache.read(&icon("home"))).is_some());
}

#[test]
fn a_directory_that_cannot_be_used_answers_as_one_with_nothing_in_it() {
    let root = tempfile::tempdir().unwrap();
    let taken = root.path().join("taken");
    fs::write(&taken, b"a file where the directory would be").unwrap();
    let cache = DiskCache::new(&taken);
    finish(cache.write(&icon("home"), b"a house".to_vec()));
    assert_eq!(finish(cache.read(&icon("home"))), None);
    assert_eq!(finish(cache.keys("icon")), []);
}
