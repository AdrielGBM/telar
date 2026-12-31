//! [`RunId`]: what a server tells one write from another by.

use std::fmt;

/// What names one run of a mutation, drawn at random and the same for every try of it. A server handed it recognizes a write it already applied, so what was sent twice is done once.
///
/// It is written as a UUID, the form such a header or column usually takes:
///
/// ```
/// # use telar_remote_core::RunId;
/// # fn headers(run: RunId) -> (&'static str, String) {
/// ("Idempotency-Key", run.to_string())
/// # }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RunId(u128);

impl RunId {
    pub(crate) fn random() -> Self {
        const VERSION: u128 = 0xf << 76;
        const VARIANT: u128 = 0b11 << 62;
        let bits = random_bits() & !(VERSION | VARIANT);
        Self(bits | 0x4 << 76 | 0b10 << 62)
    }

    /// The one `text` is written as.
    #[cfg(feature = "storage")]
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let digits = text.replace('-', "");
        let run = Self(u128::from_str_radix(&digits, 16).ok()?);
        (run.to_string() == text).then_some(run)
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bits = self.0;
        write!(
            f,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            bits >> 96,
            (bits >> 80) & 0xffff,
            (bits >> 64) & 0xffff,
            (bits >> 48) & 0xffff,
            bits & 0xffff_ffff_ffff
        )
    }
}

impl fmt::Debug for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RunId({self})")
    }
}

/// Drawn from the seeds the system hands the hash maps of each thread, and never twice the same.
#[cfg(not(target_arch = "wasm32"))]
fn random_bits() -> u128 {
    use std::hash::{BuildHasher, RandomState};

    let half = || u128::from(RandomState::new().hash_one(0));
    half() << 64 | half()
}

#[cfg(target_arch = "wasm32")]
fn random_bits() -> u128 {
    let mut bytes = [0; 16];
    let crypto = web_sys::window().and_then(|window| window.crypto().ok());
    let drawn = crypto.and_then(|crypto| crypto.get_random_values_with_u8_array(&mut bytes).ok());
    drawn.expect("a page has a source of random numbers");
    u128::from_be_bytes(bytes)
}

#[cfg(test)]
#[path = "run_id.test.rs"]
mod tests;
