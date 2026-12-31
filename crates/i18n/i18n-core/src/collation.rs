//! The order a reader expects words in: what a list sorted by its names follows.
//!
//! The order is a seam, as the plural rules are: [`set_collation`] installs a [`Collation`] for the process, and [`collation_key`] asks it. With nothing installed, [`BuiltinCollation`] answers, so core orders words with no plugin and no data tables. The `telar-i18n` plugin brings the order of every language, from ICU4X.

use std::sync::RwLock;

use semantics_core::LocaleTag;

/// What a text sorts by: of two, the lesser is that of the text a reader expects first, and texts told apart by nothing a reader minds have the same.
///
/// Made once per text and compared as often as a sort needs, which costs less than comparing the texts. Compare only keys made by the same [`Collation`] in the same locale, and keep none past the run of the program.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CollationKey(Box<[u8]>);

impl From<Vec<u8>> for CollationKey {
    fn from(key: Vec<u8>) -> Self {
        Self(key.into())
    }
}

/// An order of words, installed for the process with [`set_collation`].
pub trait Collation: Send + Sync {
    /// What `text` sorts by among words read in `locale`.
    fn key(&self, locale: &LocaleTag, text: &str) -> CollationKey;
}

/// The order core ships: by letter, an accent telling two words apart only where nothing else does, and capitals only after that, with digits read as the number they spell, so "file 9" comes before "file 10", and signs before digits and digits before letters.
///
/// It is the order of the languages the components are written in, English, Spanish and Arabic, and of most that take their accented letters as the plain ones. A language where one is a letter of its own, as å is after z in Swedish, or that is not written letter by letter, as Chinese, is ordered as its readers expect by the collation of the `telar-i18n` plugin.
pub struct BuiltinCollation;

/// Each letter with the forms of it that carry a mark, lowercase.
const MARKED: &[(char, &str)] = &[
    ('a', "àáâãäåāăąǎǻȁȃȧḁạảấầẩẫậắằẳẵặ"),
    ('b', "ḃḅḇ"),
    ('c', "çćĉċčḉ"),
    ('d', "ďḋḍḏḑḓđð"),
    ('e', "èéêëēĕėęěȅȇȩḕḗḙḛḝẹẻẽếềểễệ"),
    ('f', "ḟ"),
    ('g', "ĝğġģǧǵḡ"),
    ('h', "ĥḣḥḧḩḫẖħ"),
    ('i', "ìíîïĩīĭįǐȉȋḭḯỉịı"),
    ('j', "ĵ"),
    ('k', "ķǩḱḳḵ"),
    ('l', "ĺļľḷḹḻḽł"),
    ('m', "ḿṁṃ"),
    ('n', "ñńņňǹṅṇṉṋŉŋ"),
    ('o', "òóôõöōŏőǒǫǭȍȏȫȭȯȱṍṏṑṓọỏốồổỗộớờởỡợø"),
    ('p', "ṕṗ"),
    ('r', "ŕŗřȑȓṙṛṝṟ"),
    ('s', "śŝşšșṡṣṥṧṩſ"),
    ('t', "ţťțṫṭṯṱẗŧ"),
    ('u', "ùúûüũūŭůűųǔǖǘǚǜȕȗṳṵṷṹṻụủứừửữự"),
    ('v', "ṽṿ"),
    ('w', "ŵẁẃẅẇẉẘ"),
    ('x', "ẋẍ"),
    ('y', "ýÿŷȳẏẙỳỵỷỹ"),
    ('z', "źżžẑẓẕ"),
    ('ſ', "ẛ"),
    ('α', "ά"),
    ('ε', "έ"),
    ('η', "ή"),
    ('ι', "ίΐϊ"),
    ('ο', "ό"),
    ('σ', "ς"),
    ('υ', "ύϋΰ"),
    ('ω', "ώ"),
    ('е', "ѐё"),
    ('ا', "آأإٱ"),
    ('و', "ؤ"),
    ('ي', "ئ"),
];

/// Letters written as one that sort as two.
const JOINED: &[(char, &str)] = &[
    ('ß', "ss"),
    ('æ', "ae"),
    ('œ', "oe"),
    ('þ', "th"),
    ('ĳ', "ij"),
];

/// What a sign and a number begin with in a key, under the first byte of any letter, which is written as itself.
const SIGN: u8 = 2;
const NUMBER: u8 = 3;
/// What follows a letter told from the one it is written after, over the first byte of any other, so it comes after every word that goes on from that one.
const OWN: u8 = 0xff;
/// What ends a level of a key, under all it can hold, so a word comes before those it begins.
const END: u8 = 0;

/// What a text sorts by, one level read only where those before it leave two texts even.
#[derive(Default)]
struct Levels {
    letters: Vec<u8>,
    marks: Vec<u8>,
    cases: Vec<u8>,
}

impl Levels {
    fn letter(&mut self, letter: char, mark: u8, is_upper: bool, is_own: bool) {
        self.letters
            .extend_from_slice(letter.encode_utf8(&mut [0; 4]).as_bytes());
        if is_own {
            self.letters.push(OWN);
        }
        self.marks.push(1 + mark);
        self.cases.push(1 + u8::from(is_upper));
    }

    fn number(&mut self, digits: &[u8]) {
        let zeros = digits.iter().take_while(|digit| **digit == 0).count();
        let digits = &digits[zeros..];
        self.letters.push(NUMBER);
        self.letters.push(digits.len().min(255) as u8);
        self.letters.extend(digits.iter().map(|digit| 1 + digit));
        self.marks.push(1);
        self.cases.push(1 + zeros.min(254) as u8);
    }
}

impl Collation for BuiltinCollation {
    fn key(&self, locale: &LocaleTag, text: &str) -> CollationKey {
        let has_own_enye = locale.language() == "es";
        let mut levels = Levels::default();
        let mut chars = text.trim().chars().peekable();
        while let Some(char) = chars.next() {
            if let Some(first) = digit(char) {
                let mut digits = vec![first];
                while let Some(next) = chars.peek().copied().and_then(digit) {
                    digits.push(next);
                    chars.next();
                }
                levels.number(&digits);
                continue;
            }
            if is_mark(char) {
                if let Some(mark) = levels.marks.last_mut() {
                    *mark = mark.saturating_add(1 + (u32::from(char) % 64) as u8);
                }
                continue;
            }
            if !char.is_alphabetic() {
                levels.letters.push(SIGN);
                levels
                    .letters
                    .extend_from_slice(char.encode_utf8(&mut [0; 4]).as_bytes());
                continue;
            }
            for lower in char.to_lowercase() {
                let is_upper = lower != char;
                let tilde_follows = chars.peek() == Some(&'\u{303}');
                if has_own_enye && (lower == 'ñ' || lower == 'n' && tilde_follows) {
                    levels.letter('n', 0, is_upper, true);
                    if lower == 'n' {
                        chars.next();
                    }
                    continue;
                }
                if let Some((_, letters)) = JOINED.iter().find(|(joined, _)| *joined == lower) {
                    for letter in letters.chars() {
                        levels.letter(letter, 1, is_upper, false);
                    }
                    continue;
                }
                let (letter, mark) = plain(lower);
                levels.letter(letter, mark, is_upper, false);
            }
        }
        let Levels {
            letters,
            marks,
            cases,
        } = levels;
        [letters, marks, cases].join(&END).into()
    }
}

/// The letter `char`, a lowercase one, is a form of, and which form: 0 for the letter itself.
fn plain(char: char) -> (char, u8) {
    if char.is_ascii() {
        return (char, 0);
    }
    let marked = MARKED.iter().find_map(|(letter, forms)| {
        let at = forms.chars().position(|form| form == char)?;
        Some((*letter, 1 + at.min(253) as u8))
    });
    marked.unwrap_or((char, 0))
}

/// What a digit of the scripts that write numbers place by place, as the components' languages do, stands for.
fn digit(char: char) -> Option<u8> {
    let zero = match char {
        '0'..='9' => '0',
        '٠'..='٩' => '٠',
        '۰'..='۹' => '۰',
        _ => return None,
    };
    Some((u32::from(char) - u32::from(zero)) as u8)
}

/// Whether `char` is written over, under or through the letter before it and is no letter itself.
fn is_mark(char: char) -> bool {
    matches!(char, '\u{300}'..='\u{36f}' | '\u{640}' | '\u{64b}'..='\u{65f}' | '\u{670}')
}

static INSTALLED: RwLock<Option<&'static dyn Collation>> = RwLock::new(None);

/// Installs the order words are sorted in from here on, replacing [`BuiltinCollation`]. Process-wide and replaceable, and it belongs to the copy of this crate that holds it, as [`set_plural_rules`](crate::set_plural_rules) says of its rules: install it from `telar::app!`'s setup block.
pub fn set_collation(collation: &'static dyn Collation) {
    *INSTALLED.write().unwrap_or_else(|e| e.into_inner()) = Some(collation);
}

/// What `text` sorts by in the locale in force, by the installed [`Collation`], or by [`BuiltinCollation`] when none is installed. Reads the locale, so what is ordered by it is ordered again as the language changes.
pub fn collation_key(text: &str) -> CollationKey {
    let locale = crate::use_locale();
    let locale = locale.as_ref().unwrap_or_else(|| crate::default_locale());
    match *INSTALLED.read().unwrap_or_else(|e| e.into_inner()) {
        Some(collation) => collation.key(locale, text),
        None => BuiltinCollation.key(locale, text),
    }
}

#[cfg(test)]
#[path = "collation.test.rs"]
mod tests;
