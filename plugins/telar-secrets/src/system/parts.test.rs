use std::collections::BTreeMap;
use std::sync::Mutex;

use super::*;

/// Entries as small as the system's, which may be told to fail from some write on.
#[derive(Default)]
struct Small {
    held: Mutex<BTreeMap<String, Vec<u8>>>,
    writes_left: Mutex<Option<usize>>,
}

impl Entries for Small {
    fn name(&self) -> String {
        "small".to_owned()
    }

    fn read(&self, target: &str) -> Result<SecretBytes, SecretError> {
        let held = self.held.lock().unwrap().get(target).cloned();
        held.map(SecretBytes::from).ok_or(SecretError::NothingKept)
    }

    fn write(&self, target: &str, bytes: &[u8]) -> Result<(), SecretError> {
        assert!(bytes.len() <= ENTRY_SIZE);
        if let Some(left) = self.writes_left.lock().unwrap().as_mut() {
            *left = left
                .checked_sub(1)
                .ok_or(SecretError::Failed("full".to_owned()))?;
        }
        let mut held = self.held.lock().unwrap();
        held.insert(target.to_owned(), bytes.to_vec());
        Ok(())
    }

    fn delete(&self, target: &str) -> Result<(), SecretError> {
        self.held.lock().unwrap().remove(target);
        Ok(())
    }
}

fn parts() -> Parts<Small> {
    Parts::new(
        &AppId::parse("com.example.Notes").unwrap(),
        Small::default(),
    )
}

fn secret(of: u8, size: usize) -> SecretBytes {
    SecretBytes::from(vec![of; size])
}

fn targets(parts: &Parts<Small>) -> Vec<String> {
    parts.entries.held.lock().unwrap().keys().cloned().collect()
}

#[test]
fn a_secret_of_any_size_comes_back_as_it_was() {
    let parts = parts();
    let sizes = [
        0,
        1,
        ENTRY_SIZE - 1,
        ENTRY_SIZE,
        ENTRY_SIZE + 1,
        MAX_SIZE,
        3,
        3 * ENTRY_SIZE,
    ];
    for (of, size) in (1..).zip(sizes) {
        parts.keep("token", &secret(of, size)).unwrap();
        assert_eq!(parts.read("token"), Ok(secret(of, size)), "{size} bytes");
    }
}

#[test]
fn a_small_secret_takes_one_entry_named_by_the_application_and_the_key() {
    let parts = parts();
    parts.keep("token", &secret(1, MAX_SIZE)).unwrap();
    parts.keep("token", &secret(2, 40)).unwrap();
    assert_eq!(targets(&parts), ["com.example.Notes/token"]);
}

#[test]
fn nothing_is_left_of_a_secret_that_is_forgotten() {
    let parts = parts();
    parts.keep("token", &secret(1, MAX_SIZE)).unwrap();
    parts.keep("token.refresh", &secret(2, 40)).unwrap();
    parts.forget("token").unwrap();
    assert_eq!(parts.read("token"), Err(SecretError::NothingKept));
    assert_eq!(targets(&parts), ["com.example.Notes/token.refresh"]);
    parts.forget("token").unwrap();
}

#[test]
fn one_cut_short_while_it_is_written_leaves_the_last_one_whole() {
    let parts = parts();
    parts.keep("token", &secret(1, MAX_SIZE)).unwrap();
    for writes in 0..=MOST_PARTS {
        *parts.entries.writes_left.lock().unwrap() = Some(writes);
        assert!(parts.keep("token", &secret(2, MAX_SIZE)).is_err());
        assert_eq!(parts.read("token"), Ok(secret(1, MAX_SIZE)));
    }
}

#[test]
fn one_with_a_part_missing_does_not_read_and_can_be_kept_again() {
    let parts = parts();
    parts.keep("token", &secret(1, MAX_SIZE)).unwrap();
    parts
        .entries
        .held
        .lock()
        .unwrap()
        .retain(|target, _| !target.ends_with('1'));
    let unreadable = SecretError::Unreadable { version: None };
    assert_eq!(parts.read("token"), Err(unreadable));
    parts.keep("token", &secret(2, 2)).unwrap();
    assert_eq!(parts.read("token"), Ok(secret(2, 2)));
}
