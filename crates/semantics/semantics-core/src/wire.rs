//! The byte spelling of what a box is, for a guest's frame and its reader's snapshot to cross to the host.
//!
//! A link crosses as text and is parsed again on arrival, so bytes that are no URI, or that name a scheme no app may open, are refused as malformed. Whether the box's app goes to its scheme was judged where the link was made, against the [`UriSchemes`] its surface was handed, so the reading side judges nothing again, on whichever thread it reads.

use std::num::NonZeroU64;

use wire_core::{
    Reader, Shaped, Wire, WireError, Writer, fold, fold_shape, shape_named, wire_enum, wire_struct,
};

use crate::keys::{CHORDS, Members};
use crate::{
    Autofill, Characters, ConsumedKeys, CurrentKind, Delivery, Destination, Direction, ElementId,
    Focusable, ForcedColors, HasPopup, HeadingLevel, Key, KeyPosition, KeyPress,
    KeyboardConvention, LayerMark, LetterCase, Link, LocaleTag, Location, Modal, ModifiersState,
    NamedKey, NumericValue, PointerReach, Role, RouteAddress, Semantics, SetPosition,
    SortDirection, SurfaceKey, TextKind, Toggled, Uri, UriSchemes, Utterance, Value,
};

wire_enum!(NamedKey {
    Enter = 0,
    Backspace = 1,
    Escape = 2,
    Tab = 3,
    Delete = 4,
    Home = 5,
    End = 6,
    PageUp = 7,
    PageDown = 8,
    ArrowUp = 9,
    ArrowDown = 10,
    ArrowLeft = 11,
    ArrowRight = 12,
    F1 = 13,
    F2 = 14,
    F3 = 15,
    F4 = 16,
    F5 = 17,
    F6 = 18,
    F7 = 19,
    F8 = 20,
    F9 = 21,
    F10 = 22,
    F11 = 23,
    F12 = 24,
    F13 = 25,
    F14 = 26,
    F15 = 27,
    F16 = 28,
    F17 = 29,
    F18 = 30,
    F19 = 31,
    F20 = 32,
    F21 = 33,
    F22 = 34,
    F23 = 35,
    F24 = 36,
    Space = 37,
    Insert = 38,
    CapsLock = 39,
    ContextMenu = 40,
});
wire_enum!(Key {
    Char(character) = 0,
    Named(key) = 1
});
wire_struct!(ModifiersState {
    is_shift,
    is_ctrl,
    is_alt,
    is_meta
});
wire_struct!(KeyPress {
    key,
    modifiers,
    unmodified,
    position,
    is_repeat,
    is_alt_graph,
    delivery
});
wire_enum!(KeyPosition {
    Backquote = 0,
    Digit1 = 1,
    Digit2 = 2,
    Digit3 = 3,
    Digit4 = 4,
    Digit5 = 5,
    Digit6 = 6,
    Digit7 = 7,
    Digit8 = 8,
    Digit9 = 9,
    Digit0 = 10,
    Minus = 11,
    Equal = 12,
    KeyQ = 13,
    KeyW = 14,
    KeyE = 15,
    KeyR = 16,
    KeyT = 17,
    KeyY = 18,
    KeyU = 19,
    KeyI = 20,
    KeyO = 21,
    KeyP = 22,
    BracketLeft = 23,
    BracketRight = 24,
    Backslash = 25,
    KeyA = 26,
    KeyS = 27,
    KeyD = 28,
    KeyF = 29,
    KeyG = 30,
    KeyH = 31,
    KeyJ = 32,
    KeyK = 33,
    KeyL = 34,
    Semicolon = 35,
    Quote = 36,
    KeyZ = 37,
    KeyX = 38,
    KeyC = 39,
    KeyV = 40,
    KeyB = 41,
    KeyN = 42,
    KeyM = 43,
    Comma = 44,
    Period = 45,
    Slash = 46,
    Numpad0 = 47,
    Numpad1 = 48,
    Numpad2 = 49,
    Numpad3 = 50,
    Numpad4 = 51,
    Numpad5 = 52,
    Numpad6 = 53,
    Numpad7 = 54,
    Numpad8 = 55,
    Numpad9 = 56,
    NumpadAdd = 57,
    NumpadSubtract = 58,
    NumpadMultiply = 59,
    NumpadDivide = 60,
    NumpadDecimal = 61,
    NumpadEnter = 62,
});
wire_enum!(Delivery {
    Document = 0,
    Direct = 1
});
wire_enum!(KeyboardConvention {
    Mac = 0,
    Pc = 1
});

wire_enum!(Role {
    Group = 0,
    Banner = 1,
    Navigation = 2,
    Main = 3,
    Complementary = 4,
    ContentInfo = 5,
    Article = 6,
    Section = 7,
    Form = 8,
    Search = 9,
    Heading(level) = 10,
    List = 11,
    ListItem = 12,
    ScrollArea = 13,
    Drawing = 14,
    Dialog = 15,
    Button = 16,
    Link(link) = 17,
    CheckBox = 18,
    Radio = 19,
    Switch = 20,
    TabList = 21,
    Tab = 22,
    TabPanel = 23,
    Menu = 24,
    MenuItem = 25,
    MenuItemCheckBox = 26,
    MenuItemRadio = 27,
    ListBox = 28,
    Option = 29,
    Slider = 30,
    SpinButton = 31,
    TextInput = 32,
    MultilineTextInput = 33,
    ComboBox = 34,
    Disclosure = 35,
    ProgressBar = 36,
    Tree = 37,
    Grid = 38,
    Row = 39,
    GridCell = 40,
    ColumnHeader = 41,
    TreeItem = 42,
    Toolbar = 43,
    Splitter = 44,
    Status = 45,
    Log = 46,
    Label = 47,
    KeyboardInput = 48,
    Alert = 49,
    RadioGroup = 50,
    NamedGroup = 51,
    Separator = 52,
    AlertDialog = 53,
    EditableComboBox = 54,
    Table = 55,
    Cell = 56,
    TreeGrid = 57,
    TreeRow = 58,
    RowGroup = 59,
    MenuBar = 60,
    Meter = 61,
    RowHeader = 62,
});
wire_enum!(HeadingLevel {
    One = 1,
    Two = 2,
    Three = 3,
    Four = 4,
    Five = 5,
    Six = 6,
});
wire_enum!(Toggled {
    Off = 0,
    On = 1,
    Mixed = 2
});
wire_enum!(ForcedColors {
    Adjust = 0,
    Keep = 1
});
wire_enum!(PointerReach {
    Inherited = 0,
    Taken = 1,
    Passed = 2,
    Closed = 3
});
wire_enum!(SortDirection {
    Ascending = 0,
    Descending = 1
});
wire_enum!(Direction { Ltr = 0, Rtl = 1 });
wire_enum!(Characters {
    Any = 0,
    Digits = 1,
    LettersAndDigits = 2,
    Hex = 3
});
wire_enum!(LetterCase { AsTyped = 0, Upper = 1 });
wire_enum!(Autofill {
    Off = 0,
    OneTimeCode = 1,
    Email = 2,
    Url = 3,
    Phone = 4,
    CurrentPassword = 5,
    NewPassword = 6
});
wire_enum!(TextKind {
    Text = 0,
    Email = 1,
    Url = 2,
    Phone = 3,
    Digits = 4,
    Decimal = 5,
    Number = 6
});
wire_enum!(HasPopup {
    Menu = 0,
    ListBox = 1,
    Dialog = 2
});
wire_enum!(CurrentKind {
    Page = 0,
    Location = 1,
    Item = 2
});

impl Shaped for NumericValue {
    const SHAPE: u64 = {
        let hash = fold_shape(fold(shape_named("NumericValue"), b"now"), f64::SHAPE);
        let hash = fold_shape(fold(hash, b"min"), f64::SHAPE);
        fold_shape(fold(hash, b"max"), f64::SHAPE)
    };
}

impl Wire for NumericValue {
    fn put(&self, w: &mut Writer) {
        self.now().put(w);
        self.min().put(w);
        self.max().put(w);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        let (now, min, max) = (f64::take(r)?, f64::take(r)?, f64::take(r)?);
        NumericValue::new(min..=max, now).map_err(|_| WireError::Invalid("numeric reading"))
    }
}
wire_enum!(Value {
    Number { reading, text } = 0,
    Text(text) = 1,
});
wire_struct!(SetPosition {
    level,
    position,
    size
});
wire_struct!(Modal { layer, opened_from });
wire_enum!(LayerMark {
    Modal(modal) = 0,
    Modeless = 1
});
wire_struct!(Focusable { tab_stop, consumes });

impl Shaped for Location {
    const SHAPE: u64 = fold_shape(
        fold_shape(
            fold_shape(
                fold_shape(shape_named("Location"), <Vec<String>>::SHAPE),
                <Option<LocaleTag>>::SHAPE,
            ),
            <Option<String>>::SHAPE,
        ),
        <Vec<(String, String)>>::SHAPE,
    );
}

impl Wire for Location {
    fn put(&self, w: &mut Writer) {
        w.len(self.segments().len());
        for segment in self.segments() {
            w.str(segment);
        }
        self.locale().cloned().put(w);
        self.fragment().map(str::to_owned).put(w);
        w.len(self.params().len());
        for (key, value) in self.params() {
            w.str(key);
            w.str(value);
        }
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        let len = r.len()?;
        let segments: Vec<&str> = (0..len).map(|_| r.str()).collect::<Result<_, _>>()?;
        let mut location = Location::from_segments(segments);
        if let Some(locale) = <Option<LocaleTag> as Wire>::take(r)? {
            location = location.with_locale(locale);
        }
        if let Some(fragment) = <Option<String> as Wire>::take(r)? {
            location = location.with_fragment(fragment);
        }
        let len = r.len()?;
        for _ in 0..len {
            location = location.with_param(r.str()?, r.str()?);
        }
        Ok(location)
    }
}

/// Parsed again on arrival, so bytes that are no URI, or that name a scheme no app may open, are refused rather than carried as one.
impl Shaped for Uri {
    const SHAPE: u64 = fold_shape(shape_named("Uri"), String::SHAPE);
}

impl Wire for Uri {
    fn put(&self, w: &mut Writer) {
        w.str(self.as_str());
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        Uri::parse(r.str()?).map_err(|_| WireError::Invalid("a URI"))
    }
}

/// The schemes added to the defaults, each allowed again on arrival, so bytes that name no scheme or a denied one are refused rather than carried as allowed.
impl Shaped for UriSchemes {
    const SHAPE: u64 = fold_shape(shape_named("UriSchemes"), <Vec<String>>::SHAPE);
}

impl Wire for UriSchemes {
    fn put(&self, w: &mut Writer) {
        w.len(self.added.len());
        for scheme in self.added.iter() {
            w.str(scheme);
        }
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        let len = r.len()?;
        (0..len).try_fold(UriSchemes::default(), |schemes, _| {
            schemes
                .allowing(r.str()?)
                .map_err(|_| WireError::Invalid("a URI scheme an app may allow"))
        })
    }
}

/// Parsed again on arrival, so bytes that are no language tag are refused rather than carried as one.
impl Shaped for LocaleTag {
    const SHAPE: u64 = fold_shape(shape_named("LocaleTag"), String::SHAPE);
}

impl Wire for LocaleTag {
    fn put(&self, w: &mut Writer) {
        w.str(&self.to_string());
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        LocaleTag::parse(r.str()?).map_err(|_| WireError::Invalid("a locale tag"))
    }
}

impl Shaped for RouteAddress {
    const SHAPE: u64 = fold_shape(shape_named("RouteAddress"), String::SHAPE);
}

impl Wire for RouteAddress {
    fn put(&self, w: &mut Writer) {
        w.str(self.as_str());
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        RouteAddress::parse(r.str()?).map_err(|_| WireError::Invalid("a route address"))
    }
}

/// The keys of one place in a [`ConsumedKeys`], as two halves each spelled as a varint: the named keys sit in the low bits and most sets hold nothing else, so a set of them stays a few bytes.
struct MemberBits(Members);

impl Shaped for MemberBits {
    const SHAPE: u64 = fold_shape(shape_named("MemberBits"), u128::BITS as u64);
}

impl Wire for MemberBits {
    fn put(&self, w: &mut Writer) {
        w.varint(self.0 as u64);
        w.varint((self.0 >> 64) as u64);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        let low = Members::from(r.varint()?);
        let high = Members::from(r.varint()?);
        Ok(MemberBits(low | high << 64))
    }
}

impl Shaped for ConsumedKeys {
    const SHAPE: u64 = fold_shape(
        fold_shape(shape_named("ConsumedKeys"), MemberBits::SHAPE),
        <Vec<(u8, MemberBits)>>::SHAPE,
    );
}

/// Spelled as its keys, then only the chords it holds, each as the slot of its modifiers and its keys: most sets hold none, and a focusable box sends its set every frame.
impl Wire for ConsumedKeys {
    fn put(&self, w: &mut Writer) {
        MemberBits(self.keys).put(w);
        let chords: Vec<(u8, MemberBits)> = (0..CHORDS)
            .filter(|slot| self.chords[*slot] != 0)
            .map(|slot| (slot as u8, MemberBits(self.chords[slot])))
            .collect();
        chords.put(w);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        let MemberBits(keys) = MemberBits::take(r)?;
        let mut chords = [0; CHORDS];
        for (slot, MemberBits(held)) in Vec::<(u8, MemberBits)>::take(r)? {
            *chords
                .get_mut(usize::from(slot))
                .ok_or(WireError::Invalid("a chord's modifiers"))? = held;
        }
        Ok(ConsumedKeys { keys, chords })
    }
}

const ROUTE: u8 = 0;
const PAGE_ANCHOR: u8 = 1;
const LOCALE: u8 = 2;
const EXTERNAL: u8 = 3;

/// What [`put_link`] spells a link as: whether there is one, then its kind's tag and what that kind carries.
pub const LINK_SHAPE: u64 = {
    let hash = fold(shape_named("link"), &[ROUTE]);
    let hash = fold_shape(hash, Location::SHAPE);
    let hash = fold(hash, &[PAGE_ANCHOR]);
    let hash = fold_shape(hash, <std::sync::Arc<str>>::SHAPE);
    let hash = fold(hash, &[LOCALE]);
    let hash = fold_shape(hash, LocaleTag::SHAPE);
    let hash = fold(hash, &[EXTERNAL]);
    fold_shape(hash, Uri::SHAPE)
};

/// Spells a box's link, read back by [`take_link`].
pub fn put_link(w: &mut Writer, link: Option<&Destination>) {
    let Some(link) = link else {
        w.u8(0);
        return;
    };
    w.u8(1);
    match link {
        Destination::Route(location) => {
            w.u8(ROUTE);
            location.put(w);
        }
        Destination::PageAnchor(name) => {
            w.u8(PAGE_ANCHOR);
            name.put(w);
        }
        Destination::Locale(locale) => {
            w.u8(LOCALE);
            locale.put(w);
        }
        Destination::External(uri) => {
            w.u8(EXTERNAL);
            uri.put(w);
        }
    }
}

/// Reads a link [`put_link`] spelled.
pub fn take_link(r: &mut Reader<'_>) -> Result<Option<Destination>, WireError> {
    if !bool::take(r)? {
        return Ok(None);
    }
    Ok(match r.u8()? {
        ROUTE => Some(Destination::Route(Wire::take(r)?)),
        PAGE_ANCHOR => Some(Destination::PageAnchor(Wire::take(r)?)),
        LOCALE => Some(Destination::Locale(Wire::take(r)?)),
        EXTERNAL => Some(Destination::External(Wire::take(r)?)),
        tag => {
            return Err(WireError::Tag {
                of: "Destination",
                tag,
            });
        }
    })
}

impl Shaped for Utterance {
    const SHAPE: u64 = fold_shape(shape_named("Utterance"), u32::SHAPE);
}

impl Wire for Utterance {
    fn put(&self, w: &mut Writer) {
        self.count().put(w);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        u32::take(r).map(Utterance::from_count)
    }
}

impl Shaped for ElementId {
    const SHAPE: u64 = fold_shape(shape_named("ElementId"), u64::SHAPE);
}

impl Wire for ElementId {
    fn put(&self, w: &mut Writer) {
        self.0.put(w);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        u64::take(r).map(ElementId)
    }
}

impl Shaped for SurfaceKey {
    const SHAPE: u64 = fold_shape(shape_named("SurfaceKey"), u64::SHAPE);
}

impl Wire for SurfaceKey {
    fn put(&self, w: &mut Writer) {
        self.0.get().put(w);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        NonZeroU64::new(u64::take(r)?)
            .map(SurfaceKey)
            .ok_or(WireError::Invalid("a surface key of zero"))
    }
}

impl Shaped for Link {
    const SHAPE: u64 = fold_shape(fold(shape_named("Link"), b"destination"), LINK_SHAPE);
}

impl Wire for Link {
    fn put(&self, w: &mut Writer) {
        put_link(w, self.destination.as_ref());
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(Self {
            destination: take_link(r)?,
        })
    }
}

wire_struct!(Semantics {
    role,
    role_description,
    label,
    description,
    focused,
    toggled,
    disabled,
    invalid,
    required,
    readonly,
    busy,
    pointer,
    focusable,
    lang,
    direction,
    hidden,
    page_anchor,
    value,
    orientation,
    expanded,
    checked,
    position,
    active_descendant,
    controls,
    described_by,
    has_popup,
    keyboard_shortcut,
    sort,
    multiselectable,
    current,
    layer,
    utterance,
    silent,
});

#[cfg(test)]
#[path = "wire.test.rs"]
mod tests;
