//! [`Chord`] and [`KeySequence`]: a keyboard shortcut written once, shown and matched the way the platform it runs on spells it.

use std::fmt;
use std::str::FromStr;

use crate::{Key, KeyPress, KeyReading, ModifiersState, NamedKey};

/// Which platform's keyboard a shortcut is shown and matched for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyboardConvention {
    /// macOS and iPadOS: Command is the primary modifier, and a chord is shown as symbols, `⇧⌘Z`.
    Mac,
    /// Everything else: Ctrl is the primary modifier, and a chord is shown as words, `Ctrl+Shift+Z`.
    Pc,
}

impl KeyboardConvention {
    /// What stands between the keys of a chord written out: `+` in `Ctrl+Shift+Z`, nothing in `⇧⌘Z`.
    pub const fn separator(self) -> &'static str {
        match self {
            Self::Mac => "",
            Self::Pc => "+",
        }
    }

    /// The convention of the operating system this was compiled for.
    pub const fn native() -> Self {
        if cfg!(any(target_os = "macos", target_os = "ios")) {
            Self::Mac
        } else {
            Self::Pc
        }
    }

    /// The convention of the system a browser names, as `navigator.platform` (`MacIntel`, `Win32`, `iPhone`) or `navigator.userAgentData.platform` (`macOS`, `Windows`) spell it.
    pub fn of_platform_name(name: &str) -> Self {
        let name = name.trim().to_ascii_lowercase();
        let apple = name.contains("mac")
            || ["iphone", "ipad", "ipod", "ios"]
                .iter()
                .any(|device| name.starts_with(device));
        if apple { Self::Mac } else { Self::Pc }
    }

    /// The modifier that stands for the primary one, `Mod` in a chord's text: Command on a Mac, Ctrl elsewhere.
    pub const fn primary(self) -> ModifiersState {
        ModifiersState {
            is_shift: false,
            is_ctrl: matches!(self, Self::Pc),
            is_alt: false,
            is_meta: matches!(self, Self::Mac),
        }
    }

    /// The primary modifier as a chord of a key set names it, for a set keeping a key pressed with it alone: [`ChordModifiers::META`](crate::ChordModifiers::META) on a Mac, [`ChordModifiers::CTRL`](crate::ChordModifiers::CTRL) elsewhere.
    pub const fn primary_chord(self) -> crate::ChordModifiers {
        match self {
            Self::Mac => crate::ChordModifiers::META,
            Self::Pc => crate::ChordModifiers::CTRL,
        }
    }
}

impl ModifiersState {
    /// Whether the primary modifier of `convention` is held: Command on a Mac, Ctrl elsewhere.
    pub fn is_primary(&self, convention: KeyboardConvention) -> bool {
        match convention {
            KeyboardConvention::Mac => self.is_meta,
            KeyboardConvention::Pc => self.is_ctrl,
        }
    }

    /// The modifiers `text` names as a [`Chord`] writes them, with no key: `"Shift"`, `"Mod+Shift"`, `"⇧⌘"`, `Mod` resolved under `convention`. What a script holds down through a press of the pointer.
    pub fn parse(text: &str, convention: KeyboardConvention) -> Result<Self, ChordError> {
        let held = tokens(text);
        if held.is_empty() {
            return Err(ChordError::Empty);
        }
        // A chord always has a key, and which one stands in here changes none of the modifiers.
        let chord = held
            .iter()
            .try_fold(Chord::new(Key::Named(NamedKey::Space)), |chord, token| {
                chord.holding(token)
            })?;
        Ok(chord.modifiers(convention))
    }
}

/// A key and the modifiers held with it, written portably: `"Mod+Z"` is Command+Z on a Mac and Ctrl+Z elsewhere.
///
/// Parsed from text such as `"Mod+Shift+Z"`, `"Ctrl+K"`, `"Alt+↑"`, `"F5"` or `"⇧⌘Z"`. `Mod` is the primary modifier of the convention in force; `Ctrl`, `Cmd` (`Meta`, `Super`), `Alt` (`Option`) and `Shift` name one key everywhere. A key that is itself `+` is written last, `"Ctrl++"`, or by its name, `"Ctrl+Plus"`. [`Display`](fmt::Display) writes it back as portably, `Mod+Shift+Z`, for a file or a setting to keep, and [`text`](Self::text) the way a platform shows it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    key: Key,
    primary: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
}

impl Chord {
    /// `key` with no modifier held.
    pub fn new(key: Key) -> Self {
        Self {
            key: fold(key),
            primary: false,
            ctrl: false,
            alt: false,
            shift: false,
            meta: false,
        }
    }

    /// This chord with the primary modifier of the convention in force held.
    pub fn with_primary(self) -> Self {
        Self {
            primary: true,
            ..self
        }
    }

    /// This chord with Control held.
    pub fn with_ctrl(self) -> Self {
        Self { ctrl: true, ..self }
    }

    /// This chord with Alt (Option on macOS) held.
    pub fn with_alt(self) -> Self {
        Self { alt: true, ..self }
    }

    /// This chord with Shift held.
    pub fn with_shift(self) -> Self {
        Self {
            shift: true,
            ..self
        }
    }

    /// This chord with the meta key (Command on macOS, Super elsewhere) held.
    pub fn with_meta(self) -> Self {
        Self { meta: true, ..self }
    }

    /// The chord `text` spells, or the reason it names none.
    pub fn parse(text: &str) -> Result<Self, ChordError> {
        let tokens = tokens(text);
        let (last, held) = tokens.split_last().ok_or(ChordError::Empty)?;
        let glyphs_end: usize = last
            .chars()
            .take_while(|c| modifier_glyph(*c).is_some())
            .map(char::len_utf8)
            .sum();
        let (glyphs, key) = last.split_at(glyphs_end);
        if key.is_empty() {
            return Err(ChordError::NoKey(text.trim().to_string()));
        }
        let key = key_named(key).ok_or_else(|| ChordError::UnknownKey(key.to_string()))?;
        let mut chord = Self::new(key);
        for token in held {
            chord = chord.holding(token)?;
        }
        if !glyphs.is_empty() {
            chord = chord.holding(glyphs)?;
        }
        Ok(chord)
    }

    fn holding(self, token: &str) -> Result<Self, ChordError> {
        if let Some(held) = modifier_named(token) {
            return Ok(held.apply(self));
        }
        let glyphs: Option<Vec<Modifier>> = token.chars().map(modifier_glyph).collect();
        match glyphs {
            Some(glyphs) if !glyphs.is_empty() => Ok(glyphs
                .into_iter()
                .fold(self, |chord, held| held.apply(chord))),
            _ => Err(ChordError::UnknownModifier(token.to_string())),
        }
    }

    /// The key the chord is pressed on.
    pub fn key(&self) -> &Key {
        &self.key
    }

    /// The modifiers the chord holds under `convention`, its primary one resolved.
    pub fn modifiers(&self, convention: KeyboardConvention) -> ModifiersState {
        let primary = convention.primary();
        ModifiersState {
            is_shift: self.shift,
            is_ctrl: self.ctrl || (self.primary && primary.is_ctrl),
            is_alt: self.alt,
            is_meta: self.meta || (self.primary && primary.is_meta),
        }
    }

    /// Whether `press` is this chord under `convention`, on any of its [readings](KeyPress::readings). What holds several chords asks [`KeyPress::first_match`] instead, so that the one the key really prints wins.
    pub fn matches(&self, press: &KeyPress, convention: KeyboardConvention) -> bool {
        press
            .readings(convention)
            .any(|reading| self.names(&reading, convention))
    }

    /// Whether this chord is what `reading` reads a press as, under `convention`.
    ///
    /// Ctrl, Alt and Command must be exactly the chord's. A letter matches in either case and Shift must be exactly the chord's; a symbol Shift typed matches without the chord naming Shift, so `?` needs no `Shift+`.
    pub fn names(&self, reading: &KeyReading, convention: KeyboardConvention) -> bool {
        let wanted = self.modifiers(convention);
        let shifted = ModifiersState {
            is_shift: true,
            ..wanted
        };
        self.key == reading.key
            && (wanted == reading.modifiers
                || (reading.is_shift_spent && shifted == reading.modifiers))
    }

    /// The chord as `convention` shows it, one entry per key: `["Ctrl", "Shift", "Z"]`, or `["⇧", "⌘", "Z"]` on a Mac.
    pub fn keys(&self, convention: KeyboardConvention) -> Vec<String> {
        let held = self.modifiers(convention);
        let names: [(bool, &str, &str); 4] = [
            (held.is_ctrl, "⌃", "Ctrl"),
            (held.is_alt, "⌥", "Alt"),
            (held.is_shift, "⇧", "Shift"),
            (held.is_meta, "⌘", "Meta"),
        ];
        names
            .into_iter()
            .filter(|(held, ..)| *held)
            .map(|(_, mac, pc)| match convention {
                KeyboardConvention::Mac => mac.to_string(),
                KeyboardConvention::Pc => pc.to_string(),
            })
            .chain([key_label(&self.key, convention)])
            .collect()
    }

    /// The chord as `convention` writes it: `Ctrl+Shift+Z`, or `⇧⌘Z` on a Mac.
    pub fn text(&self, convention: KeyboardConvention) -> String {
        self.keys(convention).join(convention.separator())
    }

    /// The chord in `aria-keyshortcuts` syntax: modifiers first, each spelled as UI Events names its key (`Control`, `Meta`), so a Mac gets `Meta+Shift+Z` where a PC gets `Control+Shift+Z`.
    pub fn aria(&self, convention: KeyboardConvention) -> String {
        let held = self.modifiers(convention);
        let modifiers: [(bool, &str); 4] = [
            (held.is_ctrl, "Control"),
            (held.is_alt, "Alt"),
            (held.is_shift, "Shift"),
            (held.is_meta, "Meta"),
        ];
        modifiers
            .into_iter()
            .filter(|(held, _)| *held)
            .map(|(_, name)| name.to_string())
            .chain([aria_key(&self.key)])
            .collect::<Vec<_>>()
            .join("+")
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let modifiers = [
            (self.primary, "Mod"),
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.meta, "Meta"),
        ];
        for (_, name) in modifiers.into_iter().filter(|(held, _)| *held) {
            write!(f, "{name}+")?;
        }
        f.write_str(&portable_key(&self.key))
    }
}

impl FromStr for Chord {
    type Err = ChordError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

/// Why text names no [`Chord`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChordError {
    /// The text is empty or only whitespace.
    Empty,
    /// The text holds modifiers but no key; carries the text.
    NoKey(String),
    /// A word before the last `+` is not a modifier; carries the word.
    UnknownModifier(String),
    /// The last word names no key; carries the word.
    UnknownKey(String),
}

impl fmt::Display for ChordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("a chord names at least a key"),
            Self::NoKey(chord) => write!(f, "`{chord}` holds modifiers but names no key"),
            Self::UnknownModifier(name) => write!(
                f,
                "`{name}` is not a modifier: Mod, Ctrl, Cmd, Alt or Shift"
            ),
            Self::UnknownKey(name) => write!(f, "`{name}` is not a key"),
        }
    }
}

impl std::error::Error for ChordError {}

/// Chords pressed one after another to run one command: `"Mod+K S"` is Mod+K, then S. A single chord is a sequence of one step.
///
/// Parsed from text whose steps are parted by whitespace, each read as [`Chord`] reads it, and [written](fmt::Display) back so. A `+` joins the keys of one step however it is spaced, so `"Ctrl + K"` is one step and `"Ctrl + +"` is Ctrl and the plus key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KeySequence {
    first: Chord,
    then: Vec<Chord>,
}

impl KeySequence {
    /// The sequence `text` spells, or the reason it names none.
    pub fn parse(text: &str) -> Result<Self, KeySequenceError> {
        let mut steps = step_words(text).into_iter().map(|step| {
            Chord::parse(&step).map_err(|error| KeySequenceError::Step { step, error })
        });
        let first = steps.next().ok_or(KeySequenceError::Empty)??;
        let then = steps.collect::<Result<_, _>>()?;
        Ok(Self { first, then })
    }

    /// This sequence with `chord` pressed after it.
    pub fn then(mut self, chord: Chord) -> Self {
        self.then.push(chord);
        self
    }

    /// Whether pressing `other` under `convention` presses this sequence on the way: `other` is it, or goes on from it. What binds both could never tell when to run the shorter one.
    pub fn begins(&self, other: &Self, convention: KeyboardConvention) -> bool {
        let pressed = |chord: &Chord| (chord.key.clone(), chord.modifiers(convention));
        self.then.len() <= other.then.len()
            && self
                .steps()
                .zip(other.steps())
                .all(|(own, others)| pressed(own) == pressed(others))
    }

    /// The chords in the order they are pressed.
    pub fn steps(&self) -> impl Iterator<Item = &Chord> {
        std::iter::once(&self.first).chain(&self.then)
    }

    /// The chord, when the sequence is a single one: what a control can declare as its shortcut, since `aria-keyshortcuts` has no form for a sequence.
    pub fn chord(&self) -> Option<&Chord> {
        self.then.is_empty().then_some(&self.first)
    }

    /// The sequence as `convention` writes it, steps parted by a space: `Ctrl+K S`, or `⌘K S` on a Mac.
    pub fn text(&self, convention: KeyboardConvention) -> String {
        self.steps()
            .map(|step| step.text(convention))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl From<Chord> for KeySequence {
    fn from(chord: Chord) -> Self {
        Self {
            first: chord,
            then: Vec::new(),
        }
    }
}

impl fmt::Display for KeySequence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.first)?;
        self.then.iter().try_for_each(|step| write!(f, " {step}"))
    }
}

impl FromStr for KeySequence {
    type Err = KeySequenceError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

/// Why text names no [`KeySequence`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeySequenceError {
    /// The text is empty or only whitespace.
    Empty,
    /// A step, as written, that names no [`Chord`].
    Step {
        /// The step as it was written.
        step: String,
        /// Why that step names no chord.
        error: ChordError,
    },
}

impl fmt::Display for KeySequenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("a key sequence names at least one chord"),
            Self::Step { step, error } => write!(f, "step `{step}`: {error}"),
        }
    }
}

impl std::error::Error for KeySequenceError {}

/// The steps of a sequence's text: whitespace parts them, except beside a `+`, which joins the keys of one chord however it is spaced.
fn step_words(text: &str) -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match steps.last_mut() {
            Some(step)
                if word.starts_with('+') || (step.ends_with('+') && !step.ends_with("++")) =>
            {
                step.push_str(word)
            }
            _ => steps.push(word.to_string()),
        }
    }
    steps
}

#[derive(Clone, Copy)]
enum Modifier {
    Primary,
    Ctrl,
    Alt,
    Shift,
    Meta,
}

impl Modifier {
    fn apply(self, chord: Chord) -> Chord {
        match self {
            Self::Primary => chord.with_primary(),
            Self::Ctrl => chord.with_ctrl(),
            Self::Alt => chord.with_alt(),
            Self::Shift => chord.with_shift(),
            Self::Meta => chord.with_meta(),
        }
    }
}

fn modifier_named(name: &str) -> Option<Modifier> {
    let modifier = match name.to_ascii_lowercase().as_str() {
        "mod" | "primary" | "cmdorctrl" | "commandorcontrol" => Modifier::Primary,
        "ctrl" | "control" => Modifier::Ctrl,
        "alt" | "option" | "opt" => Modifier::Alt,
        "shift" => Modifier::Shift,
        "cmd" | "command" | "meta" | "super" | "win" => Modifier::Meta,
        _ => return None,
    };
    Some(modifier)
}

fn modifier_glyph(c: char) -> Option<Modifier> {
    match c {
        '⌃' => Some(Modifier::Ctrl),
        '⌥' => Some(Modifier::Alt),
        '⇧' => Some(Modifier::Shift),
        '⌘' => Some(Modifier::Meta),
        _ => None,
    }
}

/// The parts of a chord's text, split on `+` except where `+` is the key itself.
fn tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for c in text.trim().chars() {
        if c == '+' && !current.trim().is_empty() {
            tokens.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    tokens.push(current);
    tokens
        .into_iter()
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
        .collect()
}

const KEY_NAMES: &[(&str, NamedKey)] = &[
    ("enter", NamedKey::Enter),
    ("return", NamedKey::Enter),
    ("⏎", NamedKey::Enter),
    ("↩", NamedKey::Enter),
    ("escape", NamedKey::Escape),
    ("esc", NamedKey::Escape),
    ("⎋", NamedKey::Escape),
    ("tab", NamedKey::Tab),
    ("⇥", NamedKey::Tab),
    ("backspace", NamedKey::Backspace),
    ("⌫", NamedKey::Backspace),
    ("delete", NamedKey::Delete),
    ("del", NamedKey::Delete),
    ("⌦", NamedKey::Delete),
    ("insert", NamedKey::Insert),
    ("ins", NamedKey::Insert),
    ("home", NamedKey::Home),
    ("↖", NamedKey::Home),
    ("end", NamedKey::End),
    ("↘", NamedKey::End),
    ("pageup", NamedKey::PageUp),
    ("pgup", NamedKey::PageUp),
    ("⇞", NamedKey::PageUp),
    ("pagedown", NamedKey::PageDown),
    ("pgdn", NamedKey::PageDown),
    ("⇟", NamedKey::PageDown),
    ("up", NamedKey::ArrowUp),
    ("arrowup", NamedKey::ArrowUp),
    ("↑", NamedKey::ArrowUp),
    ("down", NamedKey::ArrowDown),
    ("arrowdown", NamedKey::ArrowDown),
    ("↓", NamedKey::ArrowDown),
    ("left", NamedKey::ArrowLeft),
    ("arrowleft", NamedKey::ArrowLeft),
    ("←", NamedKey::ArrowLeft),
    ("right", NamedKey::ArrowRight),
    ("arrowright", NamedKey::ArrowRight),
    ("→", NamedKey::ArrowRight),
    ("space", NamedKey::Space),
    ("capslock", NamedKey::CapsLock),
    ("⇪", NamedKey::CapsLock),
    ("menu", NamedKey::ContextMenu),
    ("contextmenu", NamedKey::ContextMenu),
    ("num0", NamedKey::Numpad0),
    ("numpad0", NamedKey::Numpad0),
    ("num1", NamedKey::Numpad1),
    ("numpad1", NamedKey::Numpad1),
    ("num2", NamedKey::Numpad2),
    ("numpad2", NamedKey::Numpad2),
    ("num3", NamedKey::Numpad3),
    ("numpad3", NamedKey::Numpad3),
    ("num4", NamedKey::Numpad4),
    ("numpad4", NamedKey::Numpad4),
    ("num5", NamedKey::Numpad5),
    ("numpad5", NamedKey::Numpad5),
    ("num6", NamedKey::Numpad6),
    ("numpad6", NamedKey::Numpad6),
    ("num7", NamedKey::Numpad7),
    ("numpad7", NamedKey::Numpad7),
    ("num8", NamedKey::Numpad8),
    ("numpad8", NamedKey::Numpad8),
    ("num9", NamedKey::Numpad9),
    ("numpad9", NamedKey::Numpad9),
    ("numadd", NamedKey::NumpadAdd),
    ("numpadadd", NamedKey::NumpadAdd),
    ("numsubtract", NamedKey::NumpadSubtract),
    ("numpadsubtract", NamedKey::NumpadSubtract),
    ("nummultiply", NamedKey::NumpadMultiply),
    ("numpadmultiply", NamedKey::NumpadMultiply),
    ("numdivide", NamedKey::NumpadDivide),
    ("numpaddivide", NamedKey::NumpadDivide),
    ("numdecimal", NamedKey::NumpadDecimal),
    ("numpaddecimal", NamedKey::NumpadDecimal),
    ("numenter", NamedKey::NumpadEnter),
    ("numpadenter", NamedKey::NumpadEnter),
    ("num⏎", NamedKey::NumpadEnter),
];

const FUNCTION_KEYS: [NamedKey; 24] = [
    NamedKey::F1,
    NamedKey::F2,
    NamedKey::F3,
    NamedKey::F4,
    NamedKey::F5,
    NamedKey::F6,
    NamedKey::F7,
    NamedKey::F8,
    NamedKey::F9,
    NamedKey::F10,
    NamedKey::F11,
    NamedKey::F12,
    NamedKey::F13,
    NamedKey::F14,
    NamedKey::F15,
    NamedKey::F16,
    NamedKey::F17,
    NamedKey::F18,
    NamedKey::F19,
    NamedKey::F20,
    NamedKey::F21,
    NamedKey::F22,
    NamedKey::F23,
    NamedKey::F24,
];

fn key_named(name: &str) -> Option<Key> {
    let lower = name.to_lowercase();
    if let Some((_, named)) = KEY_NAMES.iter().find(|(alias, _)| *alias == lower) {
        return Some(Key::Named(named.clone()));
    }
    let function = lower
        .strip_prefix('f')
        .and_then(|number| number.parse::<usize>().ok())
        .and_then(|number| FUNCTION_KEYS.get(number.checked_sub(1)?));
    if let Some(named) = function {
        return Some(Key::Named(named.clone()));
    }
    if lower == "plus" {
        return Some(Key::Char('+'));
    }
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Some(Key::Char(c)),
        _ => None,
    }
}

/// The key as a chord's portable text names it: `+` by its name, since beside another step the character would join the two, and a letter in the capital that reads back as it.
fn portable_key(key: &Key) -> String {
    match key {
        Key::Char('+') => "Plus".to_string(),
        Key::Char(c) => {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(capital), None) if fold(Key::Char(capital)) == *key => capital.to_string(),
                _ => c.to_string(),
            }
        }
        Key::Named(NamedKey::ArrowUp) => "Up".to_string(),
        Key::Named(NamedKey::ArrowDown) => "Down".to_string(),
        Key::Named(NamedKey::ArrowLeft) => "Left".to_string(),
        Key::Named(NamedKey::ArrowRight) => "Right".to_string(),
        Key::Named(named) => named_label(named, KeyboardConvention::Pc),
    }
}

fn key_label(key: &Key, convention: KeyboardConvention) -> String {
    match key {
        Key::Char(c) => c.to_uppercase().collect(),
        Key::Named(named) => named_label(named, convention),
    }
}

fn named_label(named: &NamedKey, convention: KeyboardConvention) -> String {
    let (mac, pc) = match named {
        NamedKey::Enter => ("⏎", "Enter"),
        NamedKey::Escape => ("⎋", "Esc"),
        NamedKey::Tab => ("⇥", "Tab"),
        NamedKey::Backspace => ("⌫", "Backspace"),
        NamedKey::Delete => ("⌦", "Delete"),
        NamedKey::Insert => ("Insert", "Insert"),
        NamedKey::Home => ("↖", "Home"),
        NamedKey::End => ("↘", "End"),
        NamedKey::PageUp => ("⇞", "PageUp"),
        NamedKey::PageDown => ("⇟", "PageDown"),
        NamedKey::ArrowUp => ("↑", "↑"),
        NamedKey::ArrowDown => ("↓", "↓"),
        NamedKey::ArrowLeft => ("←", "←"),
        NamedKey::ArrowRight => ("→", "→"),
        NamedKey::Space => ("Space", "Space"),
        NamedKey::CapsLock => ("⇪", "CapsLock"),
        NamedKey::ContextMenu => ("Menu", "Menu"),
        NamedKey::Numpad0 => ("Num0", "Num0"),
        NamedKey::Numpad1 => ("Num1", "Num1"),
        NamedKey::Numpad2 => ("Num2", "Num2"),
        NamedKey::Numpad3 => ("Num3", "Num3"),
        NamedKey::Numpad4 => ("Num4", "Num4"),
        NamedKey::Numpad5 => ("Num5", "Num5"),
        NamedKey::Numpad6 => ("Num6", "Num6"),
        NamedKey::Numpad7 => ("Num7", "Num7"),
        NamedKey::Numpad8 => ("Num8", "Num8"),
        NamedKey::Numpad9 => ("Num9", "Num9"),
        NamedKey::NumpadAdd => ("NumAdd", "NumAdd"),
        NamedKey::NumpadSubtract => ("NumSubtract", "NumSubtract"),
        NamedKey::NumpadMultiply => ("NumMultiply", "NumMultiply"),
        NamedKey::NumpadDivide => ("NumDivide", "NumDivide"),
        NamedKey::NumpadDecimal => ("NumDecimal", "NumDecimal"),
        NamedKey::NumpadEnter => ("Num⏎", "NumEnter"),
        NamedKey::F1
        | NamedKey::F2
        | NamedKey::F3
        | NamedKey::F4
        | NamedKey::F5
        | NamedKey::F6
        | NamedKey::F7
        | NamedKey::F8
        | NamedKey::F9
        | NamedKey::F10
        | NamedKey::F11
        | NamedKey::F12
        | NamedKey::F13
        | NamedKey::F14
        | NamedKey::F15
        | NamedKey::F16
        | NamedKey::F17
        | NamedKey::F18
        | NamedKey::F19
        | NamedKey::F20
        | NamedKey::F21
        | NamedKey::F22
        | NamedKey::F23
        | NamedKey::F24 => return format!("{named:?}"),
    };
    match convention {
        KeyboardConvention::Mac => mac.to_string(),
        KeyboardConvention::Pc => pc.to_string(),
    }
}

/// The key as `aria-keyshortcuts` writes it: a character in capitals, `Space` and `Plus` spelled out because the grammar reserves their characters, and a keypad key as the character it types.
fn aria_key(key: &Key) -> String {
    let typed = match key {
        Key::Named(NamedKey::Space) => "Space",
        Key::Char('+') | Key::Named(NamedKey::NumpadAdd) => "Plus",
        Key::Named(NamedKey::NumpadEnter) => "Enter",
        Key::Named(NamedKey::NumpadSubtract) => "-",
        Key::Named(NamedKey::NumpadMultiply) => "*",
        Key::Named(NamedKey::NumpadDivide) => "/",
        Key::Named(NamedKey::NumpadDecimal) => ".",
        Key::Named(NamedKey::Numpad0) => "0",
        Key::Named(NamedKey::Numpad1) => "1",
        Key::Named(NamedKey::Numpad2) => "2",
        Key::Named(NamedKey::Numpad3) => "3",
        Key::Named(NamedKey::Numpad4) => "4",
        Key::Named(NamedKey::Numpad5) => "5",
        Key::Named(NamedKey::Numpad6) => "6",
        Key::Named(NamedKey::Numpad7) => "7",
        Key::Named(NamedKey::Numpad8) => "8",
        Key::Named(NamedKey::Numpad9) => "9",
        Key::Char(c) => return c.to_uppercase().collect(),
        Key::Named(named) => return format!("{named:?}"),
    };
    typed.to_string()
}

/// One value for each key: a letter in one case, so a chord written `K` and a press reporting `k` are the same, and the space bar by its name, whichever space it types.
pub(crate) fn fold(key: Key) -> Key {
    match key {
        Key::Char(c) if c.is_whitespace() => Key::Named(NamedKey::Space),
        Key::Char(c) => {
            let mut lower = c.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(folded), None) => Key::Char(folded),
                _ => Key::Char(c),
            }
        }
        named => named,
    }
}

#[cfg(test)]
#[path = "chord.test.rs"]
mod tests;
