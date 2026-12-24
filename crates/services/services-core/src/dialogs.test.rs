use std::sync::mpsc;

use super::*;

fn read_now(file: &PickedFile) -> std::io::Result<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    file.read(Box::new(move |bytes| {
        tx.send(bytes).expect("the test waits for it")
    }));
    rx.recv().expect("the source replies")
}

#[test]
fn a_file_picked_by_path_is_named_sized_and_read_from_it() {
    let dir = std::env::temp_dir().join(format!("telar-picked-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("notes.md");
    std::fs::write(&path, b"# Notes\n").unwrap();

    let file = PickedFile::from_path(path.clone());
    assert_eq!(file.name(), "notes.md");
    assert_eq!(file.size(), Some(8));
    assert_eq!(file.path(), Some(path.as_path()));
    assert_eq!(read_now(&file).unwrap(), b"# Notes\n");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_picked_by_a_path_that_went_away_replies_with_the_error() {
    let file = PickedFile::from_path(PathBuf::from("/nonexistent/telar/gone.txt"));
    assert_eq!(file.name(), "gone.txt");
    assert_eq!(file.size(), None);
    assert_eq!(
        read_now(&file).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
}

struct Handed(Vec<u8>);

impl PickedSource for Handed {
    fn read(&self, reply: Reply<std::io::Result<Vec<u8>>>) {
        let bytes = self.0.clone();
        std::thread::spawn(move || reply(Ok(bytes)));
    }
}

#[test]
fn a_file_from_a_source_without_a_path_is_read_through_it() {
    let file = PickedFile::new("photo.png", None, Arc::new(Handed(vec![1, 2, 3])));
    assert_eq!(file.path(), None);
    assert_eq!(read_now(&file).unwrap(), [1, 2, 3]);
    assert!(format!("{file:?}").contains("photo.png"));
}

#[test]
fn a_picked_file_equals_its_copies_and_not_the_same_file_picked_again() {
    let picked = || PickedFile::from_path(PathBuf::from("/nonexistent/telar/gone.txt"));
    let file = picked();
    assert_eq!(file, file.clone());
    assert_ne!(file, picked());
}
