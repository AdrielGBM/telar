use std::sync::mpsc;

use super::*;
use crate::driven::{finish, outcome};
use crate::{MemorySecrets, Secret, SecretBytes, set_secret_store};

const TOKEN: Secret<u32> = Secret::new("session.token", 1);

/// Takes its time over what is kept, until it is let go on.
struct Slow {
    kept: MemorySecrets,
    go_on: Mutex<mpsc::Receiver<()>>,
}

impl SecretStore for Slow {
    fn name(&self) -> String {
        "slow".to_owned()
    }

    fn read(&self, key: &str) -> Result<SecretBytes, SecretError> {
        self.kept.read(key)
    }

    fn keep(&self, key: &str, secret: &SecretBytes) -> Result<(), SecretError> {
        let _ = self.go_on.lock().unwrap().recv();
        self.kept.keep(key, secret)
    }

    fn forget(&self, key: &str) -> Result<(), SecretError> {
        self.kept.forget(key)
    }
}

#[test]
fn what_is_asked_after_something_slow_is_done_after_it() {
    let (go, go_on) = mpsc::channel();
    set_secret_store(Arc::new(Slow {
        kept: MemorySecrets::default(),
        go_on: Mutex::new(go_on),
    }));
    let kept = TOKEN.keep(&7);
    let read = TOKEN.read();
    let forgotten = TOKEN.forget();
    let after = TOKEN.read();
    go.send(()).unwrap();
    assert_eq!(outcome(after), Err(SecretError::NothingKept));
    assert_eq!(outcome(forgotten), Ok(()));
    assert_eq!(outcome(read), Ok(7.into()));
    assert_eq!(outcome(kept), Ok(()));
}

#[test]
fn a_store_that_panics_fails_what_was_asked_and_nothing_after_it() {
    struct Broken(MemorySecrets);
    impl SecretStore for Broken {
        fn name(&self) -> String {
            "broken".to_owned()
        }
        fn read(&self, _key: &str) -> Result<SecretBytes, SecretError> {
            panic!("broken")
        }
        fn keep(&self, key: &str, secret: &SecretBytes) -> Result<(), SecretError> {
            self.0.keep(key, secret)
        }
        fn forget(&self, key: &str) -> Result<(), SecretError> {
            self.0.forget(key)
        }
    }
    set_secret_store(Arc::new(Broken(MemorySecrets::default())));
    assert!(matches!(outcome(TOKEN.read()), Err(SecretError::Failed(_))));
    assert_eq!(outcome(TOKEN.keep(&7)), Ok(()));
}

#[test]
fn work_that_is_canceled_before_it_starts_leaves_the_queue() {
    let queue = Arc::new(Queue::default());
    let done = Arc::new(Mutex::new(Vec::new()));
    let job = |name: &'static str| -> Job {
        let done = Arc::clone(&done);
        Box::new(move || done.lock().unwrap().push(name))
    };
    let first = queue.push(job("first"));
    let canceled = queue.push(job("canceled"));
    let last = queue.push(job("last"));
    drop(canceled);
    last.take();
    first.take();
    assert_eq!(*done.lock().unwrap(), ["first", "last"]);
}

#[test]
fn it_is_named_among_the_tasks_where_it_was_asked() {
    let reading = TOKEN.read();
    let tasks = telar::running_tasks();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].origin.name, Some("read a secret"));
    assert!(tasks[0].origin.at.file().ends_with("work.test.rs"));
    drop(reading);
    finish();
}
