//! What a key is called where nothing says how to write it: what it hashes, spelled out.

use std::fmt::Write as _;
use std::hash::{Hash, Hasher};

/// Takes down the parts of a value as they are handed to be hashed: its numbers and its text, but not what they are called.
#[derive(Default)]
struct Spelling {
    parts: Vec<String>,
    /// Whether the last part is text, whose end is hashed as a part of its own.
    is_text: bool,
}

impl Spelling {
    fn add(&mut self, part: impl ToString) {
        self.parts.push(part.to_string());
        self.is_text = false;
    }
}

macro_rules! numbers {
    ($($method:ident: $number:ty),+ $(,)?) => {
        $(fn $method(&mut self, number: $number) { self.add(number); })+
    };
}

impl Hasher for Spelling {
    fn write(&mut self, bytes: &[u8]) {
        match std::str::from_utf8(bytes) {
            Ok(text) => self.add(format_args!("{text:?}")),
            Err(_) => self.add(format_args!("{} bytes", bytes.len())),
        }
        self.is_text = true;
    }

    fn write_u8(&mut self, number: u8) {
        match self.is_text && number == 0xff {
            true => self.is_text = false,
            false => self.add(number),
        }
    }

    numbers! {
        write_u16: u16,
        write_u32: u32,
        write_u64: u64,
        write_u128: u128,
        write_usize: usize,
        write_i8: i8,
        write_i16: i16,
        write_i32: i32,
        write_i64: i64,
        write_i128: i128,
        write_isize: isize,
    }

    fn finish(&self) -> u64 {
        0
    }
}

/// `key` as its type and what it is made of: `Todos(2, "done")`.
pub(crate) fn spelled<K: Hash>(key: &K) -> String {
    let mut spelling = Spelling::default();
    key.hash(&mut spelling);
    let mut spelled = super::short_name::<K>().to_owned();
    if !spelling.parts.is_empty() {
        let _ = write!(spelled, "({})", spelling.parts.join(", "));
    }
    spelled
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "key.test.rs"]
mod tests;
