//! [`SecretError`]: why a secret was not read, kept or forgotten.

/// Why a secret was not read, kept or forgotten. None of them quotes the value.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    /// There is nothing under the key: the person never signed in, or signed out. Only a read answers it.
    #[error("nothing is kept under this key")]
    NothingKept,
    /// The person said no or closed what the system asked them with, or the store is locked and there is nobody it can ask. Asking again asks the person again.
    #[error("the system was not allowed to open the store of secrets")]
    Refused,
    /// The system has nowhere to keep a secret: a Linux desktop without a Secret Service, a server nobody is logged in to. The text says what was missing.
    #[error("there is no store of secrets on this system: {0}")]
    NoStore(String),
    /// There is something under the key that does not read as this secret: one of another `version` that nothing migrates, or, without a version, one that something else wrote or whose key the system no longer has. It is left where it is until it is kept again or forgotten.
    #[error("what is kept does not read as this secret{}", of_version(*.version))]
    Unreadable {
        /// The version it was written as, where it says one.
        version: Option<u32>,
    },
    /// The value takes more than [`MAX_SIZE`](crate::MAX_SIZE) once written.
    #[error("the secret takes {size} bytes written, and no more than {limit} are kept")]
    TooLarge {
        /// What it takes, in bytes.
        size: usize,
        /// The most there may be, in bytes.
        limit: usize,
    },
    /// Anything else, as the system told it.
    #[error("the store of secrets failed: {0}")]
    Failed(String),
}

fn of_version(version: Option<u32>) -> String {
    version.map_or_else(String::new, |version| {
        format!(": it was written as version {version}")
    })
}
