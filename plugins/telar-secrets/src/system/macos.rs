//! The keychain of the person logged in, as a generic password whose service is the application's id.

use security_framework::base::Error;
use security_framework::passwords::{
    PasswordOptions, delete_generic_password, generic_password, set_generic_password,
};
use telar::AppId;

use crate::{SecretBytes, SecretError, SecretStore};

const USER_CANCELED: i32 = -128;
const NOT_AVAILABLE: i32 = -25291;
const AUTH_FAILED: i32 = -25293;
const NO_SUCH_KEYCHAIN: i32 = -25294;
const ITEM_NOT_FOUND: i32 = -25300;
const NO_DEFAULT_KEYCHAIN: i32 = -25307;
const INTERACTION_NOT_ALLOWED: i32 = -25308;

pub(crate) struct Keychain {
    service: String,
}

impl Keychain {
    pub(crate) fn new(id: &AppId) -> Self {
        Self {
            service: id.to_string(),
        }
    }
}

impl SecretStore for Keychain {
    fn name(&self) -> String {
        "the keychain".to_owned()
    }

    fn read(&self, key: &str) -> Result<SecretBytes, SecretError> {
        let options = PasswordOptions::new_generic_password(&self.service, key);
        generic_password(options)
            .map(SecretBytes::from)
            .map_err(told)
    }

    fn keep(&self, key: &str, secret: &SecretBytes) -> Result<(), SecretError> {
        set_generic_password(&self.service, key, secret).map_err(told)
    }

    fn forget(&self, key: &str) -> Result<(), SecretError> {
        match delete_generic_password(&self.service, key) {
            Err(error) if error.code() != ITEM_NOT_FOUND => Err(told(error)),
            _ => Ok(()),
        }
    }
}

fn told(error: Error) -> SecretError {
    match error.code() {
        ITEM_NOT_FOUND => SecretError::NothingKept,
        USER_CANCELED | AUTH_FAILED | INTERACTION_NOT_ALLOWED => SecretError::Refused,
        NOT_AVAILABLE | NO_SUCH_KEYCHAIN | NO_DEFAULT_KEYCHAIN => {
            SecretError::NoStore(error.to_string())
        }
        _ => SecretError::Failed(error.to_string()),
    }
}
