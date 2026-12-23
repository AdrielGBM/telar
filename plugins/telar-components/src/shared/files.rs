//! What the catalog says of a file from what it is told of it: its size in words, and the kind its name says it is.

use telar_i18n::{Decimal, format_number};

use crate::shared::Mark;
use crate::strings;

/// The extensions of the files the catalog draws as pictures, lowercase.
const PICTURES: [&str; 12] = [
    "avif", "bmp", "gif", "heic", "heif", "ico", "jpeg", "jpg", "png", "svg", "tiff", "webp",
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

/// Whether a file named `name` holds a picture, by the extension its name ends in.
pub(crate) fn holds_picture(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        PICTURES
            .iter()
            .any(|picture| extension.eq_ignore_ascii_case(picture))
    })
}

/// The mark a file named `name` is drawn with where it has no picture of its own.
pub(crate) fn kind_mark(name: &str) -> Mark {
    match holds_picture(name) {
        true => Mark::Image,
        false => Mark::File,
    }
}
