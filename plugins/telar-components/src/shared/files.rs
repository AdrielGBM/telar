//! What the catalog says of a file from what it is told of it: its size in words, and the kind its name says it is.

use telar_i18n::{Decimal, format_number};

use crate::shared::Mark;
use crate::strings;

/// The extensions of the files the catalog draws as pictures, lowercase.
const PICTURES: [&str; 12] = [
    "avif", "bmp", "gif", "heic", "heif", "ico", "jpeg", "jpg", "png", "svg", "tiff", "webp",
];

/// The extensions of the files the catalog draws as sound, lowercase.
const SOUNDS: [&str; 14] = [
    "aac", "aif", "aiff", "flac", "m4a", "mid", "midi", "mp3", "oga", "ogg", "opus", "wav", "weba",
    "wma",
];

/// The extensions of the files the catalog draws as video, lowercase.
const VIDEOS: [&str; 11] = [
    "3gp", "avi", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "ogv", "webm", "wmv",
];

/// The extensions of the files the catalog draws as archives, lowercase.
const ARCHIVES: [&str; 9] = ["7z", "bz2", "gz", "rar", "tar", "tgz", "xz", "zip", "zst"];

/// The extensions of the files the catalog draws as documents, spreadsheets and presentations among them, lowercase.
const DOCUMENTS: [&str; 19] = [
    "csv", "doc", "docx", "epub", "key", "md", "numbers", "odp", "ods", "odt", "pages", "pdf",
    "ppt", "pptx", "rtf", "tsv", "txt", "xls", "xlsx",
];

/// `bytes` as a reader reads a file's size: whole kilobytes up to a megabyte, never below one, then megabytes to a tenth, in the locale's digits.
pub(crate) fn written_size(bytes: u64) -> String {
    match bytes < 1_000_000 {
        true => {
            let kilobytes = bytes.div_ceil(1_000).max(1);
            strings::text_with(strings::KILOBYTES, &[("count", &format_number(kilobytes))])
        }
        false => {
            let tenths = (bytes + 50_000) / 100_000;
            let mut megabytes = Decimal::from(tenths);
            megabytes.multiply_pow10(-1);
            strings::text_with(strings::MEGABYTES, &[("count", &format_number(megabytes))])
        }
    }
}

/// Whether the extension a file named `name` ends in is one of `extensions`.
fn ends_in(name: &str, extensions: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        extensions
            .iter()
            .any(|kind| extension.eq_ignore_ascii_case(kind))
    })
}

/// Whether a file named `name` holds a picture, by the extension its name ends in.
pub(crate) fn holds_picture(name: &str) -> bool {
    ends_in(name, &PICTURES)
}

/// The mark a file named `name` is drawn with where it has no picture of its own, by the kind the extension its name ends in says it is.
pub(crate) fn kind_mark(name: &str) -> Mark {
    [
        (&PICTURES[..], Mark::Image),
        (&SOUNDS[..], Mark::Audio),
        (&VIDEOS[..], Mark::Video),
        (&ARCHIVES[..], Mark::Archive),
        (&DOCUMENTS[..], Mark::Document),
    ]
    .into_iter()
    .find_map(|(extensions, mark)| ends_in(name, extensions).then_some(mark))
    .unwrap_or(Mark::File)
}

#[cfg(test)]
#[path = "files.test.rs"]
mod tests;
