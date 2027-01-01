use std::sync::{Arc, Mutex};

use serde::Deserialize;

use super::*;
use crate::driven::{finish, outcome};
use crate::{MAX_SIZE, MemorySecrets, SecretBytes, SecretStore, set_secret_store};

const TOKEN: Secret<String> = Secret::new("session.token", 1);

fn token(text: &str) -> String {
    text.to_owned()
}

#[test]
fn a_secret_is_there_once_kept_and_gone_once_forgotten() {
    assert_eq!(outcome(TOKEN.read()), Err(SecretError::NothingKept));
    assert_eq!(outcome(TOKEN.keep(&token("one"))), Ok(()));
    assert_eq!(outcome(TOKEN.keep(&token("two"))), Ok(()));
    assert_eq!(outcome(TOKEN.read()), Ok(token("two").into()));
    assert_eq!(outcome(TOKEN.forget()), Ok(()));
    assert_eq!(outcome(TOKEN.read()), Err(SecretError::NothingKept));
    assert_eq!(outcome(TOKEN.forget()), Ok(()));
}

#[test]
fn a_secret_is_kept_even_where_nobody_waits_to_hear_of_it() {
    drop(TOKEN.keep(&token("kept")));
    finish();
    assert_eq!(outcome(TOKEN.read()), Ok(token("kept").into()));
}

#[test]
fn two_secrets_do_not_meet() {
    const REFRESH: Secret<String> = Secret::new("session.refresh", 1);
    outcome(TOKEN.keep(&token("token"))).unwrap();
    outcome(REFRESH.keep(&token("refresh"))).unwrap();
    outcome(TOKEN.forget()).unwrap();
    assert_eq!(outcome(REFRESH.read()), Ok(token("refresh").into()));
}

#[test]
fn one_too_large_leaves_what_was_kept() {
    outcome(TOKEN.keep(&token("small"))).unwrap();
    let refused = outcome(TOKEN.keep(&"a".repeat(MAX_SIZE)));
    assert!(matches!(refused, Err(SecretError::TooLarge { .. })));
    assert_eq!(outcome(TOKEN.read()), Ok(token("small").into()));
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Session {
    token: String,
    account: Option<String>,
}

#[test]
fn what_an_earlier_version_kept_is_read_through_the_migration_and_written_again() {
    const OLDER: Secret<String> = Secret::new("session", 1);
    const SESSION: Secret<Session> = Secret::new("session", 2);
    const MIGRATED: Secret<Session> = SESSION.migrate(|version, text| {
        let token = match version {
            Some(1) => serde_json::from_str(text).ok()?,
            _ => return None,
        };
        Some(Session {
            token,
            account: None,
        })
    });
    outcome(OLDER.keep(&token("one"))).unwrap();

    let unreadable = SecretError::Unreadable { version: Some(1) };
    assert_eq!(outcome(SESSION.read()), Err(unreadable));
    assert_eq!(outcome(OLDER.read()), Ok(token("one").into()));

    let session = Session {
        token: token("one"),
        account: None,
    };
    assert_eq!(*outcome(MIGRATED.read()).unwrap(), session);
    assert_eq!(*outcome(SESSION.read()).unwrap(), session);
}

/// Opens for nobody, and counts who asked.
#[derive(Default)]
struct Closed(Mutex<Vec<String>>);

impl Closed {
    fn refuse<T>(&self, asked: &str, key: &str) -> Result<T, SecretError> {
        self.0.lock().unwrap().push(format!("{asked} {key}"));
        Err(SecretError::Refused)
    }
}

impl SecretStore for Closed {
    fn name(&self) -> String {
        "closed".to_owned()
    }

    fn read(&self, key: &str) -> Result<SecretBytes, SecretError> {
        self.refuse("read", key)
    }

    fn keep(&self, key: &str, _secret: &SecretBytes) -> Result<(), SecretError> {
        self.refuse("keep", key)
    }

    fn forget(&self, key: &str) -> Result<(), SecretError> {
        self.refuse("forget", key)
    }
}

#[test]
fn what_the_store_answers_is_what_the_application_hears() {
    let store = Arc::new(Closed::default());
    set_secret_store(Arc::clone(&store) as Arc<dyn SecretStore>);
    assert_eq!(outcome(TOKEN.read()), Err(SecretError::Refused));
    assert_eq!(
        outcome(TOKEN.keep(&token("one"))),
        Err(SecretError::Refused)
    );
    assert_eq!(outcome(TOKEN.forget()), Err(SecretError::Refused));
    assert_eq!(
        *store.0.lock().unwrap(),
        [
            "read session.token",
            "keep session.token",
            "forget session.token"
        ]
    );
}

#[test]
fn a_migration_that_cannot_be_written_again_still_reads() {
    struct ReadOnly(MemorySecrets);
    impl SecretStore for ReadOnly {
        fn name(&self) -> String {
            self.0.name()
        }
        fn read(&self, key: &str) -> Result<SecretBytes, SecretError> {
            self.0.read(key)
        }
        fn keep(&self, _key: &str, _secret: &SecretBytes) -> Result<(), SecretError> {
            Err(SecretError::Refused)
        }
        fn forget(&self, key: &str) -> Result<(), SecretError> {
            self.0.forget(key)
        }
    }
    const PLAIN: Secret<String> =
        Secret::new("session.token", 1).migrate(|_, text| Some(text.to_owned()));
    let kept = MemorySecrets::default();
    kept.keep("session.token", &b"hunter2".to_vec().into())
        .unwrap();
    set_secret_store(Arc::new(ReadOnly(kept)));
    assert_eq!(outcome(PLAIN.read()), Ok(token("hunter2").into()));
}
