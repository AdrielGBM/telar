//! How a secret is written: as JSON beside its version, like a preference, in memory that is cleared.

use std::any::type_name;
use std::io::{self, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::{SecretBytes, SecretError};

/// The most a secret may take once written, in bytes, on every system: some hold far less in one entry, which it is then split over.
pub const MAX_SIZE: usize = 16 * 1024;

#[derive(Serialize)]
struct Writing<'a, T> {
    version: u32,
    value: &'a T,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written<'a> {
    version: u32,
    #[serde(borrow)]
    value: &'a RawValue,
}

/// Counts what is written to it.
struct Counted(usize);

impl Write for Counted {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn write<T: Serialize>(version: u32, value: &T) -> Result<SecretBytes, SecretError> {
    let writing = Writing { version, value };
    let unwritable = |_| SecretError::Failed(format!("a {} did not serialize", type_name::<T>()));
    let mut counted = Counted(0);
    serde_json::to_writer(&mut counted, &writing).map_err(unwritable)?;
    let Counted(size) = counted;
    if size > MAX_SIZE {
        return Err(SecretError::TooLarge {
            size,
            limit: MAX_SIZE,
        });
    }
    // Sized ahead because a buffer that grows leaves what it held behind, uncleared.
    let mut bytes = Vec::with_capacity(size);
    serde_json::to_writer(&mut bytes, &writing).map_err(unwritable)?;
    Ok(SecretBytes::from(bytes))
}

pub(crate) type Migrate<T> = fn(Option<u32>, &str) -> Option<T>;

pub(crate) struct Read<T> {
    pub(crate) value: T,
    /// Whether it was read from another form than it is written in now.
    pub(crate) is_migrated: bool,
}

pub(crate) fn read<T: DeserializeOwned>(
    version: u32,
    migrate: Option<Migrate<T>>,
    bytes: &[u8],
) -> Result<Read<T>, SecretError> {
    let unreadable = SecretError::Unreadable { version: None };
    let text = std::str::from_utf8(bytes).map_err(|_| unreadable)?;
    let (found, text) = match serde_json::from_str::<Written<'_>>(text) {
        Ok(written) => (Some(written.version), written.value.get()),
        Err(_) => (None, text),
    };
    if found == Some(version)
        && let Ok(value) = serde_json::from_str(text)
    {
        return Ok(Read {
            value,
            is_migrated: false,
        });
    }
    let value = migrate
        .and_then(|migrate| migrate(found, text))
        .ok_or(SecretError::Unreadable { version: found })?;
    Ok(Read {
        value,
        is_migrated: true,
    })
}

#[cfg(test)]
#[path = "written.test.rs"]
mod tests;
