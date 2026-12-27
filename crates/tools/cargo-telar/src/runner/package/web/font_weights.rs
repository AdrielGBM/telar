//! The weights a face file has, read as every other target reads them, out of any container a document takes: the range of its `wght` axis, or the one weight a file without it gives itself.

use std::io::Read;

use renderer_core::FontWeight;
use skrifa::Tag;
use skrifa::raw::tables::{fvar::Fvar, os2::Os2};
use skrifa::raw::{FontData, FontRead, FontRef, TableProvider};

const WEIGHT_AXIS: Tag = Tag::new(b"wght");
const REGULAR: u16 = 400;

/// The weights `file` has, or `None` when it is no face that can be read.
pub(super) fn weights_in(file: &[u8]) -> Option<FontWeight> {
    let tables = match file.get(..4)? {
        b"wOFF" => Tables::of_woff(file)?,
        b"wOF2" => Tables::of_woff2(file)?,
        _ => Tables::of_sfnt(file)?,
    };
    let (min, max) = tables.axis().unwrap_or_else(|| {
        let own = tables.own_weight().unwrap_or(REGULAR);
        (own, own)
    });
    FontWeight::range(min.clamp(1, 1000), max.clamp(1, 1000)).ok()
}

/// The two tables that say what weights a face has.
#[derive(Default)]
struct Tables {
    fvar: Option<Vec<u8>>,
    os2: Option<Vec<u8>>,
}

impl Tables {
    fn axis(&self) -> Option<(u16, u16)> {
        let fvar = Fvar::read(FontData::new(self.fvar.as_deref()?)).ok()?;
        let axes = fvar.axis_instance_arrays().ok()?.axes();
        let axis = axes.iter().find(|axis| axis.axis_tag() == WEIGHT_AXIS)?;
        Some((
            axis.min_value().to_f32().ceil() as u16,
            axis.max_value().to_f32().floor() as u16,
        ))
    }

    fn own_weight(&self) -> Option<u16> {
        let os2 = Os2::read(FontData::new(self.os2.as_deref()?)).ok()?;
        Some(os2.us_weight_class())
    }

    fn take(&mut self, tag: &[u8], data: impl FnOnce() -> Option<Vec<u8>>) -> Option<()> {
        match tag {
            b"fvar" => self.fvar = Some(data()?),
            b"OS/2" => self.os2 = Some(data()?),
            _ => {}
        }
        Some(())
    }

    fn of_sfnt(file: &[u8]) -> Option<Self> {
        let font = FontRef::from_index(file, 0).ok()?;
        let table = |tag| Some(font.data_for_tag(Tag::new(tag))?.as_bytes().to_vec());
        Some(Self {
            fvar: table(b"fvar"),
            os2: table(b"OS/2"),
        })
    }

    fn of_woff(file: &[u8]) -> Option<Self> {
        const HEADER: usize = 44;
        const ENTRY: usize = 20;
        let (entries, _) = file.get(HEADER..)?.as_chunks::<ENTRY>();
        let mut tables = Self::default();
        for entry in entries.iter().take(u16_at(file, 12)?.into()) {
            let [offset, stored, original] = [4, 8, 12].map(|at| u32_at(entry, at));
            let (offset, stored, original) = (offset?, stored?, original?);
            tables.take(&entry[..4], || {
                let data = file.get(offset..offset.checked_add(stored)?)?;
                match stored < original {
                    true => unpacked(flate2::read::ZlibDecoder::new(data)),
                    false => Some(data.to_vec()),
                }
            })?;
        }
        Some(tables)
    }

    fn of_woff2(file: &[u8]) -> Option<Self> {
        const HEADER: usize = 48;
        const COLLECTION: &[u8] = b"ttcf";
        if file.get(4..8)? == COLLECTION {
            return None;
        }
        let mut directory = file.get(HEADER..)?;
        let mut entries = Vec::new();
        let mut end = 0_usize;
        for _ in 0..u16_at(file, 12)? {
            let entry = Woff2Entry::read(&mut directory)?;
            let start = end;
            end = end.checked_add(entry.stored)?;
            entries.push((entry.tag, start..end));
        }
        let packed = directory.get(..u32_at(file, 20)?)?;
        let data = unpacked(brotli::Decompressor::new(packed, 4096))?;
        let mut tables = Self::default();
        for (tag, range) in entries {
            tables.take(&tag, || Some(data.get(range)?.to_vec()))?;
        }
        Some(tables)
    }
}

/// One table of a WOFF2 file, and how many bytes of the unpacked data it takes.
struct Woff2Entry {
    tag: [u8; 4],
    stored: usize,
}

impl Woff2Entry {
    fn read(directory: &mut &[u8]) -> Option<Self> {
        const OS2: u8 = 6;
        const GLYF: u8 = 10;
        const LOCA: u8 = 11;
        const FVAR: u8 = 47;
        const SPELLED_OUT: u8 = 63;
        let flags = *directory.split_off_first()?;
        let (known, version) = (flags & 0x3f, flags >> 6);
        let tag = match known {
            OS2 => *b"OS/2",
            GLYF => *b"glyf",
            LOCA => *b"loca",
            FVAR => *b"fvar",
            SPELLED_OUT => directory.split_off(..4)?.try_into().ok()?,
            _ => [0; 4],
        };
        // The outlines are transformed unless they say otherwise, any other table only when it says so.
        let transformed = match &tag {
            b"glyf" | b"loca" => version != 3,
            _ => version != 0,
        };
        let original = base_128(directory)?;
        let stored = match transformed {
            true => base_128(directory)?,
            false => original,
        };
        Some(Self { tag, stored })
    }
}

fn base_128(from: &mut &[u8]) -> Option<usize> {
    let mut value = 0_u32;
    for _ in 0..5 {
        let byte = *from.split_off_first()?;
        value = value.checked_mul(128)? | u32::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return value.try_into().ok();
        }
    }
    None
}

fn unpacked(mut packed: impl Read) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    packed.read_to_end(&mut data).ok()?;
    Some(data)
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        data.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
    u32::from_be_bytes(bytes).try_into().ok()
}

#[cfg(test)]
#[path = "font_weights.test.rs"]
mod tests;
