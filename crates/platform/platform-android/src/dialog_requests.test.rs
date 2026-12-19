use super::*;

#[test]
fn each_waiting_request_gets_its_own_code() {
    let mut waiting = Waiting::new();
    let first = waiting.insert("first");
    let second = waiting.insert("second");
    assert_ne!(first, second);
    assert_eq!(waiting.take(second), Some("second"));
    assert_eq!(waiting.take(first), Some("first"));
}

#[test]
fn an_answered_request_waits_no_longer() {
    let mut waiting = Waiting::new();
    let code = waiting.insert(());
    assert_eq!(waiting.take(code), Some(()));
    assert_eq!(waiting.take(code), None);
}

#[test]
fn an_answer_nobody_waits_for_finds_nothing() {
    let mut waiting = Waiting::<()>::new();
    assert_eq!(waiting.take(7), None);
}

#[test]
fn codes_wrap_within_sixteen_bits_past_the_ones_still_waiting() {
    let mut waiting = Waiting::new();
    let kept = waiting.insert(0);
    for n in 1..=u16::MAX {
        let code = waiting.insert(u32::from(n));
        assert!((0..=i32::from(u16::MAX)).contains(&code));
        waiting.take(code);
    }
    let after_wrap = waiting.insert(1);
    assert_ne!(after_wrap, kept);
    assert_eq!(waiting.take(kept), Some(0));
}

#[test]
fn filters_name_each_extension_once_without_its_dot() {
    let request = FileDialog::new()
        .filter("Images", &["png", ".jpg"])
        .filter("Photos", &["jpg", "heic"]);
    assert_eq!(filter_extensions(&request), ["png", "jpg", "heic"]);
}

#[test]
fn no_filter_or_a_wildcard_accepts_every_file() {
    assert!(filter_extensions(&FileDialog::new()).is_empty());
    let request = FileDialog::new()
        .filter("Text", &["txt"])
        .filter("All files", &["*"]);
    assert!(filter_extensions(&request).is_empty());
}

#[test]
fn a_save_is_typed_by_its_name_before_its_filters() {
    let request = FileDialog::new()
        .file_name("notes.md")
        .filter("Text", &["txt"]);
    assert_eq!(save_extension(&request), Some("md"));
}

#[test]
fn a_save_with_no_extension_in_its_name_takes_its_first_filter() {
    let request = FileDialog::new()
        .file_name("notes")
        .filter("Text", &["txt", "md"]);
    assert_eq!(save_extension(&request), Some("txt"));
    assert_eq!(save_extension(&FileDialog::new()), None);
}

#[test]
fn java_exceptions_map_to_the_io_errors_they_mean() {
    assert_eq!(
        error_kind("java.io.FileNotFoundException"),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        error_kind("java.lang.SecurityException"),
        io::ErrorKind::PermissionDenied
    );
    assert_eq!(error_kind("java.io.IOException"), io::ErrorKind::Other);
}
