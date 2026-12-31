use super::*;
use crate::test_server::finish;

#[test]
fn a_run_in_a_directory_is_of_one_process_until_it_lets_go() {
    let root = tempfile::tempdir().expect("a directory for the test");
    let (one, other) = (
        OutboxPlace::in_directory(root.path()),
        OutboxPlace::in_directory(root.path()),
    );
    let claim = finish(one.claim("milk".to_owned())).expect("nobody has it");
    assert!(finish(other.claim("milk".to_owned())).is_none());
    assert!(finish(other.claim("bread".to_owned())).is_some());

    drop(claim);
    let claim = finish(other.claim("milk".to_owned())).expect("the first let go of it");
    claim.finish();
    let left = root.path().join("locks").join("milk");
    assert!(!left.exists(), "nobody asks for it again");
}

#[test]
fn a_directory_nothing_can_be_locked_in_has_its_runs_sent() {
    let root = tempfile::NamedTempFile::new().expect("a file for the test");
    let place = OutboxPlace::in_directory(root.path());
    assert!(finish(place.claim("milk".to_owned())).is_some());
}
