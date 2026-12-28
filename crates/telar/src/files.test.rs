use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use services_core::{FileDialogs, PickedSource, Reply};
use test_process::OwnProcess;

use super::*;

fn delivered<T: 'static>(ask: impl FnOnce(Box<dyn FnOnce(T)>) -> Task) -> T {
    let got: Rc<RefCell<Option<T>>> = Rc::default();
    let sink = Rc::clone(&got);
    let _task = ask(Box::new(move |value| *sink.borrow_mut() = Some(value)));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        reactive_core::drain_tasks();
        if let Some(value) = got.borrow_mut().take() {
            return value;
        }
        assert!(Instant::now() < deadline, "nothing was delivered");
        std::thread::sleep(Duration::from_millis(1));
    }
}

struct Handed(&'static [u8]);

impl PickedSource for Handed {
    fn read(&self, reply: Reply<std::io::Result<Vec<u8>>>) {
        let bytes = self.0.to_vec();
        std::thread::spawn(move || reply(Ok(bytes)));
    }
}

/// A chooser that answers from a thread of its own after it returns, as a browser's or Android's does from the platform's callback.
struct Later;

impl FileDialogs for Later {
    fn open(&self, request: FileDialog, multiple: bool, reply: Reply<Vec<PickedFile>>) {
        let count = if multiple { 2 } else { 1 };
        let name = request.file_name.unwrap_or_default();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            let picked = (0..count)
                .map(|_| PickedFile::new(name.clone(), Some(5), Arc::new(Handed(b"hello"))))
                .collect();
            reply(picked);
        });
    }

    fn open_folder(&self, request: FileDialog, reply: Reply<Option<PathBuf>>) {
        std::thread::spawn(move || reply(request.directory));
    }

    fn save(&self, _: FileDialog, contents: Vec<u8>, reply: Reply<bool>) {
        std::thread::spawn(move || reply(!contents.is_empty()));
    }
}

#[test]
fn with_no_chooser_every_dialog_answers_as_canceled() {
    OwnProcess::new(
        module_path!(),
        "with_no_chooser_every_dialog_answers_as_canceled",
    )
    .run(|| {
        assert!(delivered(|done| open_file(FileDialog::new(), done)).is_none());
        assert!(delivered(|done| open_files(FileDialog::new(), done)).is_empty());
        assert!(delivered(|done| open_folder(FileDialog::new(), done)).is_none());
        assert!(!delivered(|done| save_file(
            FileDialog::new(),
            b"x".to_vec(),
            done
        )));
    });
}

#[test]
fn a_chooser_that_answers_later_delivers_on_this_thread() {
    OwnProcess::new(
        module_path!(),
        "a_chooser_that_answers_later_delivers_on_this_thread",
    )
    .run(|| {
        services_core::set_file_dialogs(Arc::new(Later));
        let request = FileDialog::new().file_name("photo.png");

        let one = delivered(|done| open_file(request.clone(), done)).expect("a file was picked");
        assert_eq!(
            (one.name(), one.size(), one.path()),
            ("photo.png", Some(5), None)
        );
        assert_eq!(delivered(|done| open_files(request.clone(), done)).len(), 2);
        let backgrounds = PathBuf::from("/home/u/backgrounds");
        assert_eq!(
            delivered(|done| open_folder(FileDialog::new().directory(&backgrounds), done)),
            Some(backgrounds)
        );
        assert_eq!(delivered(|done| read_file(&one, done)).unwrap(), b"hello");

        assert!(delivered(|done| save_file(
            request.clone(),
            b"x".to_vec(),
            done
        )));
        assert!(!delivered(|done| save_file(request, Vec::new(), done)));
    });
}

/// A save asked for by a component gone before the frame ends, as a dialog that closes on the press is.
#[test]
fn a_save_is_made_though_the_component_that_asked_is_gone() {
    OwnProcess::new(
        module_path!(),
        "a_save_is_made_though_the_component_that_asked_is_gone",
    )
    .run(|| {
        struct Saves(std::sync::Mutex<std::sync::mpsc::Sender<Vec<u8>>>);
        impl FileDialogs for Saves {
            fn open(&self, _: FileDialog, _: bool, _: Reply<Vec<PickedFile>>) {}
            fn open_folder(&self, _: FileDialog, _: Reply<Option<PathBuf>>) {}
            fn save(&self, _: FileDialog, contents: Vec<u8>, reply: Reply<bool>) {
                self.0.lock().unwrap().send(contents).unwrap();
                reply(true);
            }
        }
        let (send, saved) = std::sync::mpsc::channel();
        services_core::set_file_dialogs(Arc::new(Saves(send.into())));

        let component = reactive_core::owner_scope();
        let id = component.id();
        save_file(FileDialog::new(), b"draft".to_vec(), |_| {
            unreachable!("nobody is left to tell")
        });
        drop(component);
        reactive_core::dispose_owner(id);

        assert_eq!(
            saved.recv_timeout(Duration::from_secs(5)).unwrap(),
            b"draft"
        );
        reactive_core::reset_tasks();
        reactive_core::drain_tasks();
    });
}

#[test]
fn a_file_picked_from_disk_reads_its_bytes() {
    let path = std::env::temp_dir().join(format!("telar-read-file-{}.txt", std::process::id()));
    std::fs::write(&path, b"on disk").unwrap();
    let file = PickedFile::from_path(path.clone());
    assert_eq!(
        delivered(|done| read_file(&file, done)).unwrap(),
        b"on disk"
    );
    std::fs::remove_file(&path).unwrap();
    let gone = delivered(|done| read_file(&file, done)).unwrap_err();
    assert_eq!(gone.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn a_request_says_it_was_started_where_the_app_asked_for_it() {
    let task = open_file(FileDialog::default(), |_| {});
    let asked = line!() - 1;
    let running = reactive_core::running_tasks();
    let request = running
        .iter()
        .find(|running| running.id == task.id())
        .expect("it is still pending");
    assert_eq!(
        (request.origin.at.file(), request.origin.at.line()),
        (file!(), asked)
    );
    task.cancel();
}
