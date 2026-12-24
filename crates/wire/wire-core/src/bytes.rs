//! The primitives every value is spelled in: little-endian scalars, LEB128 lengths and length-prefixed UTF-8.

use crate::WireError;

/// How many values may hold one another, a value inside another of its own type counting one each time. Reading runs one inside the other, so without an end to it a few bytes repeated would run it out of stack.
pub const MAX_DEPTH: usize = 64;

/// A growing buffer a value is spelled into, cleared and reused by a side that lends what it writes.
#[derive(Default)]
pub struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    /// An empty buffer.
    pub const fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    /// Empties the buffer, keeping its allocation.
    pub fn clear(&mut self) {
        self.bytes.clear();
    }

    /// Everything written so far.
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    /// The buffer's bytes, handed over.
    pub fn into_vec(self) -> Vec<u8> {
        self.bytes
    }

    /// Writes one byte.
    pub fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    /// Writes `0` or `1`.
    pub fn bool(&mut self, value: bool) {
        self.u8(value as u8);
    }

    /// Writes two little-endian bytes.
    pub fn u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes four little-endian bytes.
    pub fn i32(&mut self, value: i32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes eight little-endian bytes.
    pub fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes the four little-endian bytes of the IEEE 754 value.
    pub fn f32(&mut self, value: f32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes the eight little-endian bytes of the IEEE 754 value.
    pub fn f64(&mut self, value: f64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes `value` as a LEB128 varint in its shortest form: seven bits per byte, low bits first, the high bit set on every byte but the last.
    pub fn varint(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.bytes.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.bytes.push(value as u8);
    }

    /// Writes a count of elements or bytes as a varint, ahead of what it counts.
    pub fn len(&mut self, len: usize) {
        self.varint(len as u64);
    }

    /// Writes `text` behind its length in bytes, read back by [`Reader::str`].
    pub fn str(&mut self, text: &str) {
        self.bytes(text.as_bytes());
    }

    /// `bytes` behind their length, read back whole by [`Reader::bytes`].
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.len(bytes.len());
        self.raw(bytes);
    }

    /// Writes `bytes` as they are, with no length: whoever reads them has to know how many.
    pub fn raw(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }
}

/// Reads a value back out of bytes another side lent, refusing anything a [`Writer`] would not have written rather than trusting it.
pub struct Reader<'a> {
    bytes: &'a [u8],
    depth: usize,
}

impl<'a> Reader<'a> {
    /// A reader over `bytes`, positioned at the front.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, depth: 0 }
    }

    /// Reads with `take` what the value being read holds of its own type, refusing more than [`MAX_DEPTH`] of them one inside another.
    pub fn nested<T>(
        &mut self,
        take: impl FnOnce(&mut Self) -> Result<T, WireError>,
    ) -> Result<T, WireError> {
        if self.depth == MAX_DEPTH {
            return Err(WireError::TooDeep);
        }
        self.depth += 1;
        let value = take(self);
        self.depth -= 1;
        value
    }

    /// Whether every byte has been read.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// How many bytes are still unread.
    pub fn remaining(&self) -> usize {
        self.bytes.len()
    }

    /// The next `len` bytes as they are, or [`WireError::Truncated`] when fewer remain.
    pub fn raw(&mut self, len: usize) -> Result<&'a [u8], WireError> {
        let (head, rest) = self
            .bytes
            .split_at_checked(len)
            .ok_or(WireError::Truncated)?;
        self.bytes = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        let (head, rest) = self
            .bytes
            .split_first_chunk::<N>()
            .ok_or(WireError::Truncated)?;
        self.bytes = rest;
        Ok(*head)
    }

    /// Reads one byte.
    pub fn u8(&mut self) -> Result<u8, WireError> {
        self.array::<1>().map(|[byte]| byte)
    }

    /// Reads a byte that must be `0` or `1`; any other is [`WireError::Tag`].
    pub fn bool(&mut self) -> Result<bool, WireError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            tag => Err(WireError::Tag { of: "bool", tag }),
        }
    }

    /// Reads two little-endian bytes.
    pub fn u16(&mut self) -> Result<u16, WireError> {
        self.array().map(u16::from_le_bytes)
    }

    /// Reads four little-endian bytes.
    pub fn i32(&mut self) -> Result<i32, WireError> {
        self.array().map(i32::from_le_bytes)
    }

    /// Reads eight little-endian bytes.
    pub fn u64(&mut self) -> Result<u64, WireError> {
        self.array().map(u64::from_le_bytes)
    }

    /// Reads four little-endian bytes as an IEEE 754 value.
    pub fn f32(&mut self) -> Result<f32, WireError> {
        self.array().map(f32::from_le_bytes)
    }

    /// Reads eight little-endian bytes as an IEEE 754 value.
    pub fn f64(&mut self) -> Result<f64, WireError> {
        self.array().map(f64::from_le_bytes)
    }

    /// Reads a LEB128 varint, refusing one longer than 64 bits or padded with a trailing zero byte, so a value has exactly one spelling.
    pub fn varint(&mut self) -> Result<u64, WireError> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.u8()?;
            if shift == 63 && byte > 1 {
                return Err(WireError::Invalid("varint longer than 64 bits"));
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                if byte == 0 && shift > 0 {
                    return Err(WireError::Invalid("varint padded with a zero byte"));
                }
                return Ok(value);
            }
        }
        Err(WireError::Invalid("varint longer than 64 bits"))
    }

    /// Reads a varint that must fit in 32 bits.
    pub fn varint_u32(&mut self) -> Result<u32, WireError> {
        u32::try_from(self.varint()?).map_err(|_| WireError::Invalid("varint wider than 32 bits"))
    }

    // Every element a count announces takes at least one byte, so a count beyond what is left is malformed and is refused before anything is reserved for it.
    /// Reads a count written by [`Writer::len`], refusing one larger than the bytes left.
    pub fn len(&mut self) -> Result<usize, WireError> {
        let len = usize::try_from(self.varint()?).map_err(|_| WireError::Truncated)?;
        if len > self.bytes.len() {
            return Err(WireError::Truncated);
        }
        Ok(len)
    }

    /// Reads bytes written by [`Writer::bytes`].
    pub fn bytes(&mut self) -> Result<&'a [u8], WireError> {
        let len = self.len()?;
        self.raw(len)
    }

    /// Reads text written by [`Writer::str`], refusing bytes that are not UTF-8.
    pub fn str(&mut self) -> Result<&'a str, WireError> {
        std::str::from_utf8(self.bytes()?).map_err(|_| WireError::Invalid("text is not UTF-8"))
    }
}

#[cfg(test)]
#[path = "bytes.test.rs"]
mod tests;
