//! Which keys, and which chords of them, a box keeps from the host: a focused control for itself, or a shortcut table wherever the keyboard is.
//!
//! A key a control does not use still means something to whatever hosts the surface: Tab moves focus through a document, the arrows and Space scroll it, Alt with an arrow goes back or forward through its history, Ctrl with a letter or Alt with a digit runs a command of the host's own. The declaration lets a target hand exactly those keys back instead of guessing per key for the whole surface.

use crate::Role;

/// The modifiers held with a key in a chord a box keeps; never none, since a key pressed alone is a key of the set itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChordModifiers(u8);

impl ChordModifiers {
    /// Shift.
    pub const SHIFT: Self = Self(1 << 0);
    /// Control.
    pub const CTRL: Self = Self(1 << 1);
    /// Alt (Option on a Mac).
    pub const ALT: Self = Self(1 << 2);
    /// The meta key: Command on a Mac, Super or Windows elsewhere.
    pub const META: Self = Self(1 << 3);

    const NAMES: [(Self, &'static str); 4] = [
        (Self::CTRL, "ctrl"),
        (Self::ALT, "alt"),
        (Self::SHIFT, "shift"),
        (Self::META, "meta"),
    ];

    /// These modifiers together with `other`.
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every modifier of `other` is among these.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// The modifier one name stands for, as [`ConsumedKeys::to_names`] spells it before a chord's key: `ctrl`, `alt`, `shift` or `meta`.
    pub fn named(word: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(_, name)| *name == word)
            .map(|(held, _)| *held)
    }

    fn prefix(self) -> String {
        Self::NAMES
            .iter()
            .filter(|(held, _)| self.contains(*held))
            .map(|(_, name)| format!("{name}+"))
            .collect()
    }

    const fn slot(self) -> usize {
        self.0 as usize - 1
    }

    const fn of_slot(slot: usize) -> Self {
        Self(slot as u8 + 1)
    }
}

impl std::ops::BitOr for ChordModifiers {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        self.with(other)
    }
}

/// Every combination of held modifiers a chord can name: each of the four held or not, less the one where none is.
pub(crate) const CHORDS: usize = 15;

/// One bit per key a set can hold: the named keys, then the function keys, then the characters.
pub(crate) type Members = u128;

const FUNCTION_KEYS: u32 = 12;
const FIRST_FUNCTION_BIT: u32 = 14;
const FIRST_CHARACTER_BIT: u32 = FIRST_FUNCTION_BIT + FUNCTION_KEYS;
const FIRST_CHARACTER: char = '!';
const LAST_CHARACTER: char = '~';

/// A set of the keys a host acts on by default, and of chords of them, as a box declares it keeps them.
///
/// A key of the set is kept pressed alone or with Shift held, which varies what the key does (extend a selection, step further) rather than make it another key; a press with Ctrl, Alt or Meta held is the host's (copy, reload, back through the history) unless the set names that chord. A chord, made with [`chord`](Self::chord), is kept only with exactly the modifiers it names, so a box can keep Alt+Home while bare Home still scrolls the host, and a slider keeps Alt with its arrows, which step it finer, while Alt with Page Up stays the host's.
///
/// The keys are the named ones a host scrolls, moves focus, navigates or edits with, Escape and Delete among them, the function keys, and every printable ASCII character, a letter in either case being one key: a host runs commands of its own on chords of them (a tab switched on Alt with a digit, a search on Ctrl with a letter, a find on a slash), which a shortcut the app answers has to be able to keep.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ConsumedKeys {
    pub(crate) keys: Members,
    pub(crate) chords: [Members; CHORDS],
}

impl ConsumedKeys {
    /// No keys.
    pub const EMPTY: Self = Self::key(0);
    /// The Tab key.
    pub const TAB: Self = Self::key(1 << 0);
    /// The Space key.
    pub const SPACE: Self = Self::key(1 << 1);
    /// The Enter key.
    pub const ENTER: Self = Self::key(1 << 2);
    /// The Backspace key.
    pub const BACKSPACE: Self = Self::key(1 << 3);
    /// The up arrow.
    pub const ARROW_UP: Self = Self::key(1 << 4);
    /// The down arrow.
    pub const ARROW_DOWN: Self = Self::key(1 << 5);
    /// The left arrow.
    pub const ARROW_LEFT: Self = Self::key(1 << 6);
    /// The right arrow.
    pub const ARROW_RIGHT: Self = Self::key(1 << 7);
    /// The Page Up key.
    pub const PAGE_UP: Self = Self::key(1 << 8);
    /// The Page Down key.
    pub const PAGE_DOWN: Self = Self::key(1 << 9);
    /// The Home key.
    pub const HOME: Self = Self::key(1 << 10);
    /// The End key.
    pub const END: Self = Self::key(1 << 11);
    /// The Escape key.
    pub const ESCAPE: Self = Self::key(1 << 12);
    /// The Delete key, which deletes forward.
    pub const DELETE: Self = Self::key(1 << 13);

    /// Up and down.
    pub const VERTICAL_ARROWS: Self = Self::ARROW_UP.with(Self::ARROW_DOWN);
    /// Left and right.
    pub const HORIZONTAL_ARROWS: Self = Self::ARROW_LEFT.with(Self::ARROW_RIGHT);
    /// All four arrows.
    pub const ARROWS: Self = Self::VERTICAL_ARROWS.with(Self::HORIZONTAL_ARROWS);
    /// Page Up and Page Down.
    pub const PAGING: Self = Self::PAGE_UP.with(Self::PAGE_DOWN);
    /// Home and End.
    pub const EDGES: Self = Self::HOME.with(Self::END);
    /// What pressing a control means: the two keys that do what a tap does.
    pub const ACTIVATION: Self = Self::SPACE.with(Self::ENTER);
    /// Every printable ASCII character, each typed alone or with Shift: what a list typing ahead to a row answers.
    pub const CHARACTERS: Self = Self::key(
        (((1 << (LAST_CHARACTER as u32 - FIRST_CHARACTER as u32 + 1)) - 1)
            & !(((1 << 26) - 1) << ('A' as u32 - FIRST_CHARACTER as u32)))
            << FIRST_CHARACTER_BIT,
    );
    /// Every key a set can hold and every chord of them but Tab and Shift+Tab, which move the focus on: for a control that hears whatever is pressed, as one that records a shortcut does.
    pub const ALL_BUT_TAB: Self = {
        let every =
            (1 << (FIRST_CHARACTER_BIT + LAST_CHARACTER as u32 - FIRST_CHARACTER as u32 + 1)) - 1;
        let capitals =
            ((1 << 26) - 1) << (FIRST_CHARACTER_BIT + 'A' as u32 - FIRST_CHARACTER as u32);
        let keys = every & !capitals;
        Self {
            keys,
            chords: [keys; CHORDS],
        }
        .without(Self::TAB.with(Self::TAB.chord(ChordModifiers::SHIFT)))
    };
    /// Everything a host scrolls with.
    pub const SCROLLING: Self = Self::ARROWS
        .with(Self::PAGING)
        .with(Self::EDGES)
        .with(Self::SPACE);

    const NAMES: [(Self, &'static str); 14] = [
        (Self::TAB, "tab"),
        (Self::SPACE, "space"),
        (Self::ENTER, "enter"),
        (Self::BACKSPACE, "backspace"),
        (Self::ARROW_UP, "up"),
        (Self::ARROW_DOWN, "down"),
        (Self::ARROW_LEFT, "left"),
        (Self::ARROW_RIGHT, "right"),
        (Self::PAGE_UP, "pageup"),
        (Self::PAGE_DOWN, "pagedown"),
        (Self::HOME, "home"),
        (Self::END, "end"),
        (Self::ESCAPE, "escape"),
        (Self::DELETE, "delete"),
    ];

    const GROUPS: [(Self, &'static str); 10] = [
        (Self::ALL_BUT_TAB, "all_but_tab"),
        (Self::ARROWS, "arrows"),
        (Self::VERTICAL_ARROWS, "vertical_arrows"),
        (Self::HORIZONTAL_ARROWS, "horizontal_arrows"),
        (Self::ACTIVATION, "activation"),
        (Self::PAGING, "paging"),
        (Self::EDGES, "edges"),
        (Self::SCROLLING, "scrolling"),
        (Self::CHARACTERS, "characters"),
        (Self::EMPTY, "none"),
    ];

    // Words, so a name stays one token wherever names are listed: `+` joins a chord's keys, and commas and spaces part the names.
    const PUNCTUATION: [(char, &'static str); 32] = [
        ('!', "exclamation"),
        ('"', "quote"),
        ('#', "hash"),
        ('$', "dollar"),
        ('%', "percent"),
        ('&', "ampersand"),
        ('\'', "apostrophe"),
        ('(', "paren_left"),
        (')', "paren_right"),
        ('*', "asterisk"),
        ('+', "plus"),
        (',', "comma"),
        ('-', "minus"),
        ('.', "period"),
        ('/', "slash"),
        (':', "colon"),
        (';', "semicolon"),
        ('<', "less"),
        ('=', "equals"),
        ('>', "greater"),
        ('?', "question"),
        ('@', "at"),
        ('[', "bracket_left"),
        ('\\', "backslash"),
        (']', "bracket_right"),
        ('^', "caret"),
        ('_', "underscore"),
        ('`', "backquote"),
        ('{', "brace_left"),
        ('|', "bar"),
        ('}', "brace_right"),
        ('~', "tilde"),
    ];

    const fn key(bits: Members) -> Self {
        Self {
            keys: bits,
            chords: [0; CHORDS],
        }
    }

    /// The function key F`number`, for `number` from 1 to 12; empty for any other, which no host gives a command to.
    pub const fn function_key(number: u8) -> Self {
        if number == 0 || number as u32 > FUNCTION_KEYS {
            return Self::EMPTY;
        }
        Self::key(1 << (FIRST_FUNCTION_BIT + number as u32 - 1))
    }

    /// The key that types `c`, a letter in either case being one key; empty for a character outside printable ASCII, which no host gives a command to.
    pub const fn character(c: char) -> Self {
        let c = c.to_ascii_lowercase();
        if (c as u32) < FIRST_CHARACTER as u32 || (c as u32) > LAST_CHARACTER as u32 {
            return Self::EMPTY;
        }
        Self::key(1 << (FIRST_CHARACTER_BIT + c as u32 - FIRST_CHARACTER as u32))
    }

    /// Each key and chord of this set as a chord with `held` held as well, kept only with exactly those modifiers: `ConsumedKeys::HOME.chord(ChordModifiers::ALT)` keeps Alt+Home, and neither Home nor Shift+Alt+Home.
    pub const fn chord(self, held: ChordModifiers) -> Self {
        let mut chords = [0; CHORDS];
        chords[held.slot()] = self.keys;
        let mut slot = 0;
        while slot < CHORDS {
            chords[ChordModifiers::of_slot(slot).with(held).slot()] |= self.chords[slot];
            slot += 1;
        }
        Self { keys: 0, chords }
    }

    /// This set together with `other`.
    pub const fn with(self, other: Self) -> Self {
        let mut chords = self.chords;
        let mut slot = 0;
        while slot < CHORDS {
            chords[slot] |= other.chords[slot];
            slot += 1;
        }
        Self {
            keys: self.keys | other.keys,
            chords,
        }
    }

    /// This set without the keys and chords of `other`.
    pub const fn without(self, other: Self) -> Self {
        let mut chords = self.chords;
        let mut slot = 0;
        while slot < CHORDS {
            chords[slot] &= !other.chords[slot];
            slot += 1;
        }
        Self {
            keys: self.keys & !other.keys,
            chords,
        }
    }

    /// Whether every key and chord of `other` is in this set.
    pub const fn contains(self, other: Self) -> bool {
        let mut slot = 0;
        while slot < CHORDS {
            if self.chords[slot] & other.chords[slot] != other.chords[slot] {
                return false;
            }
            slot += 1;
        }
        self.keys & other.keys == other.keys
    }

    /// Whether any key or chord of `other` is in this set.
    pub const fn intersects(self, other: Self) -> bool {
        let mut slot = 0;
        while slot < CHORDS {
            if self.chords[slot] & other.chords[slot] != 0 {
                return true;
            }
            slot += 1;
        }
        self.keys & other.keys != 0
    }

    /// Whether no key and no chord is in the set.
    pub const fn is_empty(self) -> bool {
        !self.intersects(self)
    }

    /// Every key a set can hold, one at a time, with the name [`to_names`](Self::to_names) writes it by.
    fn members() -> impl Iterator<Item = (Self, String)> {
        let named = Self::NAMES
            .iter()
            .map(|(key, name)| (*key, name.to_string()));
        let functions = (1..=FUNCTION_KEYS as u8)
            .map(|number| (Self::function_key(number), format!("f{number}")));
        let characters = (FIRST_CHARACTER..=LAST_CHARACTER)
            .filter(|c| !c.is_ascii_uppercase())
            .map(|c| (Self::character(c), Self::character_name(c)));
        named.chain(functions).chain(characters)
    }

    fn character_name(c: char) -> String {
        match Self::PUNCTUATION.iter().find(|(typed, _)| *typed == c) {
            Some((_, word)) => word.to_string(),
            None if c.is_ascii_digit() => format!("digit{c}"),
            None => c.to_string(),
        }
    }

    /// The character a key's name stands for, as [`to_names`](Self::to_names) spells it: a letter by itself (`k`), a digit after `digit` (`digit1`), punctuation by its word (`slash`, `equals`, `plus`). `None` for a name that is no character's.
    pub fn character_named(name: &str) -> Option<char> {
        if let Some((typed, _)) = Self::PUNCTUATION.iter().find(|(_, word)| *word == name) {
            return Some(*typed);
        }
        let (digit, bare) = match name.strip_prefix("digit") {
            Some(rest) => (true, rest),
            None => (false, name),
        };
        let mut chars = bare.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if digit && c.is_ascii_digit() => Some(c),
            (Some(c), None) if !digit && c.is_ascii_lowercase() => Some(c),
            _ => None,
        }
    }

    /// The set spelled as space-separated names, the form a target that has to write it down stores it in: a key by its name (`home`, `f5`, `k`, `digit1`, `slash`), a chord by the modifiers it holds and its key's name joined with `+` (`alt+home`, `ctrl+shift+end`, `ctrl+k`), and [`ALL_BUT_TAB`](Self::ALL_BUT_TAB) by `all_but_tab`.
    pub fn to_names(self) -> String {
        if self == Self::ALL_BUT_TAB {
            return "all_but_tab".to_string();
        }
        let keys = Self::members()
            .filter(|(key, _)| self.contains(*key))
            .map(|(_, name)| name);
        let chords = (0..CHORDS).flat_map(|slot| {
            let held = ChordModifiers::of_slot(slot);
            Self::members()
                .filter(move |(key, _)| self.contains(key.chord(held)))
                .map(move |(_, name)| format!("{}{name}", held.prefix()))
        });
        keys.chain(chords).collect::<Vec<_>>().join(" ")
    }

    /// The set [`to_names`](Self::to_names) wrote, or an author spelled. A name it does not know is skipped rather than failing the rest, so an older reader still honors the keys it understands.
    pub fn from_names(names: &str) -> Self {
        names
            .split_ascii_whitespace()
            .filter_map(Self::named)
            .fold(Self::EMPTY, Self::with)
    }

    /// The keys one name stands for: a single key as [`to_names`](Self::to_names) spells it, one of the groups an author reaches for (`arrows`, `vertical_arrows`, `horizontal_arrows`, `activation`, `paging`, `edges`, `scrolling`, `all_but_tab`, `none`), or either as a chord, after the modifiers held with it (`alt+home`, `ctrl+alt+vertical_arrows`, `alt+digit1`).
    pub fn named(word: &str) -> Option<Self> {
        let (held, name) = match word.rsplit_once('+') {
            Some((held, name)) => (Some(held), name),
            None => (None, word),
        };
        let keys = Self::key_named(name)?;
        let Some(held) = held else {
            return Some(keys);
        };
        let mut modifiers = held.split('+').map(ChordModifiers::named);
        let first = modifiers.next()??;
        let held = modifiers.try_fold(first, |all, one| Some(all.with(one?)))?;
        Some(keys.chord(held))
    }

    fn key_named(name: &str) -> Option<Self> {
        let listed = Self::NAMES
            .iter()
            .chain(Self::GROUPS.iter())
            .find(|(_, known)| *known == name)
            .map(|(key, _)| *key);
        let function = || {
            let number = name.strip_prefix('f')?.parse::<u8>().ok()?;
            Some(Self::function_key(number))
                .filter(|key| !key.is_empty() && name == format!("f{number}"))
        };
        let character = || Self::character_named(name).map(Self::character);
        listed.or_else(function).or_else(character)
    }
}

impl std::ops::BitOr for ConsumedKeys {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        self.with(other)
    }
}

impl Role {
    /// The keys a focused, enabled control of this role keeps, as Telar's own controls of that role use them.
    ///
    /// A widget whose keys depend on its state — a dropdown that only walks rows while open — declares its own set instead; this is the answer for the ones that said nothing. No role keeps Tab, so it moves focus out of every control: a multi-line editor that types it declares it for itself. The only chords a role keeps are those its controls answer: Alt with the arrows of a slider or a splitter, which step it finer (with Shift too, the two cancelling out), and Alt with Up and Down on a combobox, which open and shut its list.
    pub fn consumed_keys(&self) -> ConsumedKeys {
        use ChordModifiers as M;
        use ConsumedKeys as K;
        let finer = K::ARROWS.chord(M::ALT) | K::ARROWS.chord(M::ALT.with(M::SHIFT));
        let text =
            K::ARROWS | K::EDGES | K::SPACE | K::ENTER | K::BACKSPACE | K::DELETE | K::ESCAPE;
        match self {
            Self::Button
            | Self::CheckBox
            | Self::Radio
            | Self::Switch
            | Self::Tab
            | Self::Disclosure => K::ACTIVATION,
            Self::Menu
            | Self::MenuItem
            | Self::MenuItemCheckBox
            | Self::MenuItemRadio
            | Self::ListBox
            | Self::Option => K::ACTIVATION | K::VERTICAL_ARROWS | K::EDGES,
            Self::ComboBox => {
                K::ACTIVATION | K::VERTICAL_ARROWS | K::EDGES | K::VERTICAL_ARROWS.chord(M::ALT)
            }
            Self::Toolbar | Self::MenuBar => K::ARROWS,
            Self::Slider => K::ARROWS | K::PAGING | K::EDGES | finer,
            Self::Splitter => K::ARROWS | K::EDGES | K::ENTER | finer,
            Self::Tree | Self::TreeItem => K::ARROWS | K::EDGES | K::ENTER | K::SPACE,
            Self::TreeGrid | Self::TreeRow => {
                K::ARROWS | K::EDGES | K::PAGING | K::ENTER | K::SPACE
            }
            Self::Grid | Self::Row | Self::GridCell | Self::ColumnHeader | Self::RowHeader => {
                K::ARROWS | K::EDGES | K::PAGING | K::ENTER | K::SPACE
            }
            Self::SpinButton => K::ARROWS | K::ENTER,
            Self::TextInput | Self::MultilineTextInput => text,
            Self::EditableComboBox => text | K::VERTICAL_ARROWS.chord(M::ALT),
            Self::ScrollArea => K::SCROLLING,
            Self::Group
            | Self::Banner
            | Self::Navigation
            | Self::Main
            | Self::Complementary
            | Self::ContentInfo
            | Self::Article
            | Self::Section
            | Self::Form
            | Self::Search
            | Self::NamedGroup
            | Self::RowGroup
            | Self::Heading(_)
            | Self::List
            | Self::ListItem
            | Self::Drawing
            | Self::Dialog
            | Self::AlertDialog
            | Self::RadioGroup
            | Self::TabList
            | Self::TabPanel
            | Self::ProgressBar
            | Self::Meter
            | Self::Status
            | Self::Log
            | Self::Alert
            | Self::Label
            | Self::Separator
            | Self::Table
            | Self::Cell
            | Self::KeyboardInput => K::EMPTY,
            // A document activates a link on Enter by itself and scrolls on Space, and a link keeping either would take that from it.
            Self::Link(_) => K::EMPTY,
        }
    }
}

#[cfg(test)]
#[path = "keys.test.rs"]
mod tests;
