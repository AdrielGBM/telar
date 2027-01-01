//! A secret split over several entries, for a system whose entry holds less than a secret may take.
//!
//! The entry under the secret's own name is its head. It holds the secret itself where that fits, and otherwise how many parts there are and which of two sets they are in. A new secret's parts go to the set that is not in use and the head is written last, so one that is cut short leaves the old secret whole.

use telar::AppId;
use zeroize::Zeroize;

use crate::{MAX_SIZE, SecretBytes, SecretError, SecretStore};

/// Entries of the system, each holding at most [`ENTRY_SIZE`] bytes.
pub(crate) trait Entries: Send + Sync + 'static {
    fn name(&self) -> String;

    /// What is under `target`, or [`SecretError::NothingKept`].
    fn read(&self, target: &str) -> Result<SecretBytes, SecretError>;

    fn write(&self, target: &str, bytes: &[u8]) -> Result<(), SecretError>;

    /// Nothing under `target` is no error.
    fn delete(&self, target: &str) -> Result<(), SecretError>;
}

/// `CRED_MAX_CREDENTIAL_BLOB_SIZE`, the most one entry of the credential manager holds.
pub(crate) const ENTRY_SIZE: usize = 5 * 512;

const MOST_PARTS: usize = MAX_SIZE.div_ceil(ENTRY_SIZE);

const WHOLE: u8 = 0;
const SPLIT: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Set {
    A,
    B,
}

impl Set {
    fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

/// What a head says.
#[derive(Debug, PartialEq, Eq)]
enum Head {
    Whole(SecretBytes),
    Split { set: Set, count: usize },
}

impl Head {
    fn parsed(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [WHOLE, secret @ ..] => Some(Self::Whole(SecretBytes::from(secret.to_vec()))),
            [SPLIT, set, count] => {
                let set = match set {
                    b'a' => Set::A,
                    b'b' => Set::B,
                    _ => return None,
                };
                let count = usize::from(*count);
                (count <= MOST_PARTS).then_some(Self::Split { set, count })
            }
            _ => None,
        }
    }

    fn written(&self) -> SecretBytes {
        let bytes = match self {
            Self::Whole(secret) => {
                let mut bytes = Vec::with_capacity(secret.len() + 1);
                bytes.push(WHOLE);
                bytes.extend_from_slice(secret);
                bytes
            }
            Self::Split { set, count } => {
                let set = match set {
                    Set::A => b'a',
                    Set::B => b'b',
                };
                let count = u8::try_from(*count).expect("a secret splits into few parts");
                vec![SPLIT, set, count]
            }
        };
        SecretBytes::from(bytes)
    }
}

/// The secrets of one application, over `entries`.
pub(crate) struct Parts<E> {
    application: String,
    entries: E,
}

impl<E: Entries> Parts<E> {
    pub(crate) fn new(id: &AppId, entries: E) -> Self {
        Self {
            application: id.to_string(),
            entries,
        }
    }

    fn head_of(&self, key: &str) -> String {
        format!("{}/{key}", self.application)
    }

    fn part_of(&self, key: &str, set: Set, nth: usize) -> String {
        let set = match set {
            Set::A => 'a',
            Set::B => 'b',
        };
        format!("{}/{key}#{set}{nth}", self.application)
    }

    fn head(&self, key: &str) -> Result<Head, SecretError> {
        let bytes = self.entries.read(&self.head_of(key))?;
        Head::parsed(&bytes).ok_or(SecretError::Unreadable { version: None })
    }

    fn joined(&self, key: &str, set: Set, count: usize) -> Result<SecretBytes, SecretError> {
        let mut whole = Vec::with_capacity(count * ENTRY_SIZE);
        for nth in 0..count {
            match self.entries.read(&self.part_of(key, set, nth)) {
                Ok(part) => whole.extend_from_slice(&part),
                Err(error) => {
                    whole.zeroize();
                    return Err(match error {
                        SecretError::NothingKept => SecretError::Unreadable { version: None },
                        error => error,
                    });
                }
            }
        }
        Ok(SecretBytes::from(whole))
    }

    fn clear(&self, key: &str, set: Set) -> Result<(), SecretError> {
        (0..MOST_PARTS).try_for_each(|nth| self.entries.delete(&self.part_of(key, set, nth)))
    }
}

impl<E: Entries> SecretStore for Parts<E> {
    fn name(&self) -> String {
        self.entries.name()
    }

    fn read(&self, key: &str) -> Result<SecretBytes, SecretError> {
        let mut head = self.head(key)?;
        loop {
            let (set, count) = match head {
                Head::Whole(secret) => return Ok(secret),
                Head::Split { set, count } => (set, count),
            };
            let joined = self.joined(key, set, count);
            // Another run of the application may have kept a new secret between the head and its parts.
            let now = self.head(key)?;
            if now == (Head::Split { set, count }) {
                return joined;
            }
            head = now;
        }
    }

    fn keep(&self, key: &str, secret: &SecretBytes) -> Result<(), SecretError> {
        let in_use = match self.head(key) {
            Ok(Head::Split { set, .. }) => set,
            Ok(Head::Whole(_)) | Err(SecretError::NothingKept | SecretError::Unreadable { .. }) => {
                Set::B
            }
            Err(error) => return Err(error),
        };
        let head_of = self.head_of(key);
        if secret.len() < ENTRY_SIZE {
            let head = Head::Whole(secret.clone()).written();
            self.entries.write(&head_of, &head)?;
            self.clear(key, Set::A)?;
            return self.clear(key, Set::B);
        }
        let set = in_use.other();
        let parts = secret.chunks(ENTRY_SIZE);
        let count = parts.len();
        for (nth, part) in parts.enumerate() {
            self.entries.write(&self.part_of(key, set, nth), part)?;
        }
        self.entries
            .write(&head_of, &Head::Split { set, count }.written())?;
        self.clear(key, in_use)
    }

    fn forget(&self, key: &str) -> Result<(), SecretError> {
        self.entries.delete(&self.head_of(key))?;
        self.clear(key, Set::A)?;
        self.clear(key, Set::B)
    }
}

#[cfg(test)]
#[path = "parts.test.rs"]
mod tests;
