use super::*;
use crate::driven::outcome;
use crate::{Secret, set_secret_store};

const TOKEN: Secret<u32> = Secret::new("session.token", 1);

#[test]
fn a_run_that_reaches_nothing_of_the_systems_keeps_in_memory() {
    assert_eq!(in_force().store.name(), MemorySecrets::default().name());
    outcome(TOKEN.keep(&7)).unwrap();
    assert_eq!(outcome(TOKEN.read()), Ok(7.into()));
    let of_another_test = std::thread::spawn(|| outcome(TOKEN.read())).join();
    assert_eq!(of_another_test.unwrap(), Err(SecretError::NothingKept));
}

#[test]
fn a_store_put_in_place_is_the_one_asked_from_then_on() {
    outcome(TOKEN.keep(&1)).unwrap();
    set_secret_store(Arc::new(MemorySecrets::default()));
    assert_eq!(outcome(TOKEN.read()), Err(SecretError::NothingKept));
}
