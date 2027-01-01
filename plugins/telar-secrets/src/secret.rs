//! [`Secret`]: what one is called, its type and its version.

use std::any::type_name;
use std::fmt;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::panel::Asked;
use crate::work::ask;
use crate::written::{self, Migrate};
use crate::{SecretError, SecretValue};

const LONGEST_KEY: usize = 100;

/// A secret kept between runs: the key it is kept under, its type and the version of what is written. Declare it once, as a constant, as a [`Stored`](telar::Stored) is:
///
/// ```no_run
/// use telar_secrets::Secret;
///
/// const TOKEN: Secret<String> = Secret::new("session.token", 1);
///
/// # async fn sign_in(token: String) -> Result<(), telar_secrets::SecretError> {
/// TOKEN.keep(&token).await?;
/// let token = TOKEN.read().await?;
/// TOKEN.forget().await
/// # }
/// ```
///
/// The system is told the application's id beside the key, so two applications that use one key do not meet. It is kept as JSON beside its version, no larger than [`MAX_SIZE`](crate::MAX_SIZE); bytes are kept in the least room as a `String` of Base64, since JSON writes a `Vec<u8>` as a list of numbers.
///
/// Each operation starts as it is asked for, on a worker thread, and goes on to its end even if its future is dropped. They are done in the order they were asked for.
pub struct Secret<T> {
    key: &'static str,
    version: u32,
    migrate: Option<Migrate<T>>,
}

impl<T> Clone for Secret<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Secret<T> {}

impl<T> fmt::Debug for Secret<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Secret")
            .field("key", &self.key)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

impl<T> Secret<T> {
    /// What is kept under `key`, written as `version`. Raise the version when what the type is written as changes, or when what it says no longer means the same.
    ///
    /// A key is at most 100 lowercase letters, digits, `.`, `_` and `-`, which every system keeps apart from any other, so one with a space does not compile:
    ///
    /// ```compile_fail,E0080
    /// const TOKEN: telar_secrets::Secret<String> = telar_secrets::Secret::new("My token", 1);
    /// ```
    ///
    /// # Panics
    ///
    /// Where it is not a constant, for a key of anything else.
    pub const fn new(key: &'static str, version: u32) -> Self {
        assert!(
            is_key(key),
            "the key of a secret is 1 to 100 lowercase letters, digits, `.`, `_` and `-`"
        );
        Self {
            key,
            version,
            migrate: None,
        }
    }

    /// Reads what an earlier version of the application kept: `read` is handed the version it was written as and its JSON, or `None` and the text as it is where something else than a `Secret` wrote it. What it answers is kept as this version from then on; a `None` answers [`SecretError::Unreadable`].
    ///
    /// ```
    /// use serde::{Deserialize, Serialize};
    /// use telar_secrets::Secret;
    ///
    /// #[derive(Serialize, Deserialize)]
    /// struct Session {
    ///     token: String,
    ///     account: Option<String>,
    /// }
    ///
    /// /// The token alone until version 2.
    /// const SESSION: Secret<Session> =
    ///     Secret::new("session", 2).migrate(|version, text| match version {
    ///         Some(1) => Some(Session {
    ///             token: serde_json::from_str(text).ok()?,
    ///             account: None,
    ///         }),
    ///         _ => None,
    ///     });
    /// ```
    pub const fn migrate(self, read: fn(Option<u32>, &str) -> Option<T>) -> Self {
        Self {
            migrate: Some(read),
            ..self
        }
    }
}

const fn is_key(key: &str) -> bool {
    let key = key.as_bytes();
    if key.is_empty() || key.len() > LONGEST_KEY {
        return false;
    }
    let mut at = 0;
    while at < key.len() {
        if !matches!(key[at], b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-') {
            return false;
        }
        at += 1;
    }
    true
}

impl<T: Serialize + DeserializeOwned + Send + 'static> Secret<T> {
    /// Reads what is kept, or [`SecretError::NothingKept`]. The system may ask the person to unlock their store first, and the future waits for as long as that takes.
    ///
    /// What is kept and does not read, in another version that nothing [migrates](Self::migrate) among it, is [`SecretError::Unreadable`] and stays where it is.
    #[track_caller]
    pub fn read(
        &self,
    ) -> impl Future<Output = Result<SecretValue<T>, SecretError>> + Send + use<T> + 'static {
        let secret = *self;
        ask(self.key, Asked::Read, move |store| {
            let bytes = store.read(secret.key)?;
            let read = written::read(secret.version, secret.migrate, &bytes).inspect_err(|_| {
                tracing::warn!(
                    "the secret kept under `{}` does not read as version {} of {}, and is left as it is",
                    secret.key,
                    secret.version,
                    type_name::<T>(),
                );
            })?;
            if read.is_migrated {
                let rewritten = written::write(secret.version, &read.value)
                    .and_then(|bytes| store.keep(secret.key, &bytes));
                if let Err(error) = rewritten {
                    tracing::warn!(
                        "the secret kept under `{}` was migrated and not written again: {error}",
                        secret.key,
                    );
                }
            }
            Ok(SecretValue::from(read.value))
        })
    }

    /// Keeps `value` in place of what was there. A value that takes more than [`MAX_SIZE`](crate::MAX_SIZE) is [`SecretError::TooLarge`], and what was there stays.
    #[track_caller]
    pub fn keep(
        &self,
        value: &T,
    ) -> impl Future<Output = Result<(), SecretError>> + Send + use<T> + 'static {
        let key = self.key;
        let written = written::write(self.version, value);
        ask(key, Asked::Keep, move |store| store.keep(key, &written?))
    }
}

impl<T> Secret<T> {
    /// Forgets what is kept, which is no error where nothing is.
    #[track_caller]
    pub fn forget(
        &self,
    ) -> impl Future<Output = Result<(), SecretError>> + Send + use<T> + 'static {
        forget_key(self.key)
    }
}

#[track_caller]
pub(crate) fn forget_key(
    key: &'static str,
) -> impl Future<Output = Result<(), SecretError>> + Send + 'static {
    ask(key, Asked::Forget, move |store| store.forget(key))
}

#[cfg(test)]
#[path = "secret.test.rs"]
mod tests;
