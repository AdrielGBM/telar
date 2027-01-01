//! A system this crate knows no store of.

use crate::{SecretBytes, SecretError, SecretStore};

pub(crate) struct Unsupported;

fn no_store() -> SecretError {
    SecretError::NoStore(format!("none is known on {}", std::env::consts::OS))
}

impl SecretStore for Unsupported {
    fn name(&self) -> String {
        "nowhere".to_owned()
    }

    fn read(&self, _key: &str) -> Result<SecretBytes, SecretError> {
        Err(no_store())
    }

    fn keep(&self, _key: &str, _secret: &SecretBytes) -> Result<(), SecretError> {
        Err(no_store())
    }

    fn forget(&self, _key: &str) -> Result<(), SecretError> {
        Err(no_store())
    }
}
