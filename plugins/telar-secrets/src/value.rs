//! What a secret is held in while the application uses it: [`SecretValue`], and [`SecretBytes`] for what a store is handed.

use std::fmt;
use std::ops::Deref;

use zeroize::Zeroizing;

/// The value of a [`Secret`](crate::Secret), which its `Debug` does not show. It reads as the value it holds, so a `SecretValue<String>` goes where a `&str` is asked for.
///
/// It is not `Serialize`, so it cannot end up in a preference or in what a hot reload carries over by mistake. Its memory is not cleared when it goes, as nothing says what the value copied meanwhile.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SecretValue<T>(T);

impl<T> SecretValue<T> {
    /// The value on its own, which prints as its type does.
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> Deref for SecretValue<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> From<T> for SecretValue<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl<T> fmt::Debug for SecretValue<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue(hidden)")
    }
}

/// What a [`SecretStore`](crate::SecretStore) is handed and answers: a secret as it is written, which its `Debug` does not show and which is cleared from memory as it is dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretBytes(Zeroizing<Vec<u8>>);

impl Deref for SecretBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl From<Vec<u8>> for SecretBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self(Zeroizing::new(bytes))
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretBytes(hidden)")
    }
}

#[cfg(test)]
#[path = "value.test.rs"]
mod tests;
