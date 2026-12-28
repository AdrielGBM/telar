//! The byte spelling of what a host and a guest tell each other besides a frame: input, preferences, window requests, the field taking text and what a reader is told.

use std::ffi::{c_ulong, c_void};
use std::num::{NonZeroIsize, NonZeroU32};
use std::ptr::NonNull;

use raw_window_handle::{
    AppKitDisplayHandle, AppKitWindowHandle, DrmDisplayHandle, DrmWindowHandle, GbmDisplayHandle,
    GbmWindowHandle, RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
    Win32WindowHandle, WinRtWindowHandle, WindowsDisplayHandle, XcbDisplayHandle, XcbWindowHandle,
    XlibDisplayHandle, XlibWindowHandle,
};
use semantics_core::LocaleTag;
use wire_core::{
    Reader, Shaped, Wire, WireError, Writer, fold, fold_shape, shape_named, wire_enum, wire_struct,
};

use crate::guest::RawHandles;
use crate::{
    AccessAction, AccessAudit, AccessId, AccessNode, AccessOrigin, AccessPart, AccessRule,
    AccessSeverity, AccessViolation, ActionSupport, ActivatedBy, AppAttention, AppId, ColorScheme,
    Connection, Cursor, Delivery, DragActions, DragData, DragIcon, DragOffer, DragOutcome,
    DropAction, DropAnswer, DroppedData, Event, FocusBoundary, FocusId, FollowedBy, FullscreenMode,
    HistoryStep, HistoryUpdate, Ime, ImeTarget, Key, KeyPosition, KeyPress, KeyboardConvention,
    LinkOpening, LocalDate, LocationFormat, MimeType, ModifiersState, NamedKey, OutgoingDrag,
    PointerButton, PointerHover, PointerSource, PressCount, RegionalPreferences, Representation,
    ScrollDelta, SurfaceConventions, SystemPreferences, TextDeletion, TextScale, TextSelection,
    TextWay, WindowCommand, WindowConfig, WindowEdge, WindowPosition,
};

wire_struct!(crate::build_report::SourceSpot {
    file,
    line,
    columns
});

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
    Numpad0 = 41,
    Numpad1 = 42,
    Numpad2 = 43,
    Numpad3 = 44,
    Numpad4 = 45,
    Numpad5 = 46,
    Numpad6 = 47,
    Numpad7 = 48,
    Numpad8 = 49,
    Numpad9 = 50,
    NumpadAdd = 51,
    NumpadSubtract = 52,
    NumpadMultiply = 53,
    NumpadDivide = 54,
    NumpadDecimal = 55,
    NumpadEnter = 56,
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
});
wire_enum!(ScrollDelta {
    Lines { x, y } = 0,
    Pixels { x, y } = 1
});
wire_enum!(Delivery {
    Document = 0,
    Direct = 1
});
wire_enum!(PointerSource {
    Mouse = 0,
    Touch { id } = 1
});
wire_enum!(LinkOpening {
    InPlace = 0,
    Beside = 1
});
wire_enum!(FollowedBy {
    App(opening) = 0,
    Surface = 1
});
wire_enum!(ActivatedBy {
    Pointer(count) = 0,
    Key = 1,
    Reader = 2
});
wire_enum!(PointerButton {
    Primary = 0,
    Secondary = 1,
    Auxiliary = 2
});
wire_enum!(PointerHover {
    Available = 0,
    Unavailable = 1
});
wire_enum!(AppAttention {
    Focused = 0,
    Visible = 1,
    Hidden = 2
});
wire_enum!(Connection {
    Online = 0,
    Offline = 1,
    Unknown = 2
});
wire_enum!(Ime {
    Enabled = 0,
    Preedit { text, cursor } = 1,
    Commit(text) = 2,
    Disabled = 3,
});
wire_enum!(TextWay { Back = 0, On = 1 });
wire_enum!(TextDeletion {
    Selection = 0,
    Cluster(way) = 1,
    Word(way) = 2,
    RowStart = 3,
});
wire_enum!(ColorScheme {
    Light = 0,
    Dark = 1
});
impl Shaped for PressCount {
    const SHAPE: u64 = fold_shape(shape_named("PressCount"), u8::SHAPE);
}

impl Wire for PressCount {
    fn put(&self, w: &mut Writer) {
        self.get().put(w);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        PressCount::new(u8::take(r)?).ok_or(WireError::Invalid("a press count of zero"))
    }
}

impl Shaped for TextScale {
    const SHAPE: u64 = fold_shape(shape_named("TextScale"), f32::SHAPE);
}

impl Wire for TextScale {
    fn put(&self, w: &mut Writer) {
        self.get().put(w);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        TextScale::new(f32::take(r)?).ok_or(WireError::Invalid("text scale"))
    }
}

impl Shaped for RegionalPreferences {
    const SHAPE: u64 = fold_shape(shape_named("RegionalPreferences"), String::SHAPE);
}

impl Wire for RegionalPreferences {
    fn put(&self, w: &mut Writer) {
        w.str(&self.to_string());
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        String::take(r)?
            .parse()
            .map_err(|_| WireError::Invalid("regional preferences"))
    }
}

impl Shaped for LocalDate {
    const SHAPE: u64 = {
        let hash = fold_shape(fold(shape_named("LocalDate"), b"year"), i32::SHAPE);
        let hash = fold_shape(fold(hash, b"month"), u8::SHAPE);
        fold_shape(fold(hash, b"day"), u8::SHAPE)
    };
}

impl Wire for LocalDate {
    fn put(&self, w: &mut Writer) {
        self.year().put(w);
        self.month().put(w);
        self.day().put(w);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        let (year, month, day) = (i32::take(r)?, u8::take(r)?, u8::take(r)?);
        LocalDate::new(year, month, day)
            .ok_or(WireError::Invalid("a day the calendar does not have"))
    }
}

wire_struct!(SystemPreferences {
    color_scheme,
    reduced_motion,
    high_contrast,
    locales,
    regional,
    text_scale,
    today
});
wire_enum!(Event {
    WindowResized { width, height } = 0,
    WindowCloseRequested = 1,
    FocusChanged { is_focused } = 2,
    CursorEntered = 3,
    CursorLeft = 4,
    ScaleFactorChanged { scale_factor } = 5,
    KeyPressed(press) = 6,
    KeyReleased { key, modifiers } = 7,
    Ime(ime) = 8,
    ModifiersChanged { modifiers } = 9,
    PointerMoved { x, y, source } = 10,
    PointerPressed {
        x,
        y,
        button,
        source,
        count
    } = 11,
    PointerReleased {
        x,
        y,
        button,
        source,
        delivery
    } = 12,
    Scrolled {
        delta,
        x,
        y,
        delivery
    } = 13,
    BoxScrolled { box_id, x, y } = 14,
    ScrollEnded { x, y } = 15,
    BoxFocused { box_id } = 16,
    FocusLeftBoxes = 17,
    BoxActivated {
        box_id,
        followed_by,
        by
    } = 18,
    RunActivated {
        box_id,
        run,
        followed_by
    } = 19,
    InSurface { surface, event: Self } = 20,
    AccessAction { id, action } = 21,
    SafeAreaChanged { insets } = 22,
    SystemPreferencesChanged { preferences } = 23,
    LocationChanged { history } = 24,
    DragOver { x, y, offer } = 25,
    DragLeft = 26,
    Dropped { x, y, data } = 27,
    DragEnded { outcome } = 28,
    SelectionMoved { selection } = 29,
    Paste { text } = 30,
    Delete { deletion } = 31,
    PointerHoverChanged { hover } = 32,
    DocumentSelected { selection } = 33,
    Copy = 34,
    RunFocused { box_id, run } = 35,
    AppAttentionChanged { attention } = 36,
    ConnectionChanged { connection } = 37,
});

wire_struct!(crate::DocumentSelection { start, end });
wire_struct!(crate::TextPlace { box_id, byte });

impl Shaped for MimeType {
    const SHAPE: u64 = fold_shape(shape_named("MimeType"), String::SHAPE);
}

impl Wire for MimeType {
    fn put(&self, w: &mut Writer) {
        w.str(self.as_str());
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        MimeType::parse(r.str()?).map_err(|_| WireError::Invalid("MIME type"))
    }
}

wire_struct!(Representation { mime, bytes });
wire_struct!(DragData { representations });
wire_enum!(DropAction {
    Copy = 0,
    Move = 1
});
wire_enum!(DragActions {
    Copy = 0,
    Move = 1,
    CopyOrMove = 2
});
wire_struct!(DragOffer { types, actions });
wire_struct!(DropAnswer { mime, action });
wire_struct!(DroppedData {
    mime,
    bytes,
    action
});
wire_enum!(DragOutcome {
    NotStarted = 0,
    Canceled = 1,
    Dropped(action) = 2
});
wire_struct!(DragIcon {
    rgba,
    width,
    height,
    scale,
    hotspot
});
wire_struct!(OutgoingDrag {
    data,
    actions,
    icon
});

wire_enum!(Cursor {
    Default = 0,
    Pointer = 1,
    Crosshair = 2,
    Grab = 3,
    Grabbing = 4,
    ColResize = 5,
    RowResize = 6,
    EwResize = 7,
    NsResize = 8,
    NwseResize = 9,
    NeswResize = 10,
    Move = 11,
    Text = 12,
    NotAllowed = 13,
    Wait = 14,
});
wire_enum!(WindowEdge {
    North = 0,
    South = 1,
    East = 2,
    West = 3,
    NorthEast = 4,
    NorthWest = 5,
    SouthEast = 6,
    SouthWest = 7,
});
wire_enum!(HistoryStep {
    Push(count) = 0,
    Replace = 1,
    Back(count) = 2
});
wire_struct!(HistoryUpdate { step, history });
wire_enum!(WindowCommand {
    Drag = 0,
    DragResize(edge) = 1,
    SetDecorations(on) = 2,
    Minimize = 3,
    ToggleMaximize = 4,
    SetMaximized(on) = 5,
    Close = 6,
    SetTitle(title) = 7,
    Focus = 8,
    SetCursor(cursor) = 9,
    Navigate(update) = 10,
    StartDrag(drag) = 11,
    AcceptDrop(answer) = 12,
    ShowDragIcon(shown) = 13,
});

wire_enum!(FullscreenMode {
    Disabled = 0,
    Borderless = 1,
    Exclusive = 2
});
wire_enum!(WindowPosition {
    Centered = 0,
    At(x, y) = 1
});
impl Shaped for AppId {
    const SHAPE: u64 = fold_shape(shape_named("AppId"), String::SHAPE);
}

impl Wire for AppId {
    fn put(&self, w: &mut Writer) {
        w.str(self.as_str());
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        AppId::parse(r.str()?).map_err(|_| WireError::Invalid("application id"))
    }
}

wire_struct!(WindowConfig {
    title,
    app_id,
    width,
    height,
    min_size,
    max_size,
    is_resizable,
    has_decorations,
    is_transparent,
    fullscreen,
    position,
    is_always_on_top,
});

wire_struct!(ImeTarget {
    field,
    caret,
    secret,
    kind,
    multiline
});
wire_enum!(KeyboardConvention {
    Mac = 0,
    Pc = 1
});

wire_enum!(FocusBoundary {
    Wrap = 0,
    Release = 1
});

wire_struct!(SurfaceConventions {
    grid,
    keyboard,
    smooth_wheel,
    focus_boundary,
    reads_elements,
    scrolls_content,
    selects_text
});

wire_enum!(AccessSeverity {
    Warning = 0,
    Error = 1
});
wire_enum!(AccessRule {
    UnnamedControl = 0,
    SymbolOnlyName = 1,
    UnnamedPicture = 2,
    Contrast = 3,
    TargetSize = 4,
    HiddenFocusable = 5,
    FocusOrder = 6,
    MissingLang = 7,
    UnnamedWidget = 8,
    BoundaryContrast = 9,
    FocusIndicator = 10,
    MissingState = 11,
    Structure = 12,
    HeadingOrder = 13,
    Landmark = 14,
});
wire_struct!(AccessViolation {
    rule,
    severity,
    message,
    rect
});
impl Shaped for FocusId {
    const SHAPE: u64 = fold_shape(shape_named("FocusId"), u64::SHAPE);
}

impl Wire for FocusId {
    fn put(&self, w: &mut Writer) {
        self.0.put(w);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        u64::take(r).map(FocusId)
    }
}

wire_struct!(AccessId { surface, id });
wire_enum!(AccessPart {
    Whole = 0,
    Words = 1,
    Link = 2,
});
wire_struct!(AccessOrigin {
    surface,
    element,
    part,
    nth
});
wire_struct!(AccessNode {
    id,
    origin,
    parent,
    role,
    role_description,
    name,
    rect,
    focused,
    enabled,
    toggled,
    value,
    description,
    invalid,
    required,
    readonly,
    busy,
    lang,
    direction,
    orientation,
    expanded,
    checked,
    position,
    active_descendant,
    controls,
    has_popup,
    keyboard_shortcut,
    sort,
    multiselectable,
    current,
    modal,
    selection,
    line_starts,
    supports,
    utterance,
    silent,
});
wire_struct!(TextSelection { anchor, focus });
wire_struct!(ActionSupport {
    step,
    set_value,
    set_selection
});
wire_enum!(AccessAction {
    Focus = 0,
    Activate = 1,
    Increment = 2,
    Decrement = 3,
    SetValue(value) = 4,
    ScrollIntoView = 5,
    SetSelection(selection) = 6,
});
wire_struct!(AccessAudit { nodes, violations });

impl Shaped for LocationFormat {
    const SHAPE: u64 = fold_shape(
        fold_shape(
            fold_shape(
                fold_shape(shape_named("LocationFormat"), <Option<String>>::SHAPE),
                String::SHAPE,
            ),
            bool::SHAPE,
        ),
        <Vec<LocaleTag>>::SHAPE,
    );
}

impl Wire for LocationFormat {
    fn put(&self, w: &mut Writer) {
        self.origin().map(str::to_owned).put(w);
        w.str(self.base());
        self.trailing_slash().put(w);
        w.len(self.locales().len());
        for locale in self.locales() {
            locale.put(w);
        }
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        let origin = <Option<String> as Wire>::take(r)?;
        let base = r.str()?;
        let format = LocationFormat::new(base)
            .with_trailing_slash(bool::take(r)?)
            .with_locales(Vec::<LocaleTag>::take(r)?);
        Ok(match origin {
            Some(origin) => format.with_origin(origin),
            None => format,
        })
    }
}

// Only the handles of the desktops a host loads guests on are spelled; a mobile, web, Orbital or Haiku handle crosses as none.
impl Shaped for RawHandles {
    // The handles spell foreign pointers and ids no other wire type is built from, so the name is all there is to fold.
    const SHAPE: u64 = shape_named("RawHandles");
}

impl Wire for RawHandles {
    fn put(&self, w: &mut Writer) {
        put_window(w, self.window);
        put_display(w, self.display);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(Self {
            window: take_window(r)?,
            display: take_display(r)?,
        })
    }
}

fn put_window(w: &mut Writer, handle: Option<RawWindowHandle>) {
    match handle {
        Some(RawWindowHandle::AppKit(handle)) => {
            w.u8(1);
            put_ptr(w, Some(handle.ns_view));
        }
        Some(RawWindowHandle::Xlib(handle)) => {
            w.u8(2);
            w.u64(put_ulong(handle.window));
            w.u64(put_ulong(handle.visual_id));
        }
        Some(RawWindowHandle::Xcb(handle)) => {
            w.u8(3);
            handle.window.get().put(w);
            handle.visual_id.map_or(0, NonZeroU32::get).put(w);
        }
        Some(RawWindowHandle::Wayland(handle)) => {
            w.u8(4);
            put_ptr(w, Some(handle.surface));
        }
        Some(RawWindowHandle::Drm(handle)) => {
            w.u8(5);
            handle.plane.put(w);
        }
        Some(RawWindowHandle::Gbm(handle)) => {
            w.u8(6);
            put_ptr(w, Some(handle.gbm_surface));
        }
        Some(RawWindowHandle::Win32(handle)) => {
            w.u8(7);
            w.u64(handle.hwnd.get() as u64);
            w.u64(handle.hinstance.map_or(0, NonZeroIsize::get) as u64);
        }
        Some(RawWindowHandle::WinRt(handle)) => {
            w.u8(8);
            put_ptr(w, Some(handle.core_window));
        }
        _ => w.u8(0),
    }
}

fn take_window(r: &mut Reader<'_>) -> Result<Option<RawWindowHandle>, WireError> {
    Ok(Some(match r.u8()? {
        0 => return Ok(None),
        1 => RawWindowHandle::AppKit(AppKitWindowHandle::new(take_non_null(r)?)),
        2 => {
            let mut handle = XlibWindowHandle::new(take_ulong(r)?);
            handle.visual_id = take_ulong(r)?;
            RawWindowHandle::Xlib(handle)
        }
        3 => {
            let window = NonZeroU32::new(u32::take(r)?)
                .ok_or(WireError::Invalid("an xcb window of id 0"))?;
            let mut handle = XcbWindowHandle::new(window);
            handle.visual_id = NonZeroU32::new(u32::take(r)?);
            RawWindowHandle::Xcb(handle)
        }
        4 => RawWindowHandle::Wayland(WaylandWindowHandle::new(take_non_null(r)?)),
        5 => RawWindowHandle::Drm(DrmWindowHandle::new(u32::take(r)?)),
        6 => RawWindowHandle::Gbm(GbmWindowHandle::new(take_non_null(r)?)),
        7 => {
            let hwnd =
                NonZeroIsize::new(r.u64()? as isize).ok_or(WireError::Invalid("a null hwnd"))?;
            let mut handle = Win32WindowHandle::new(hwnd);
            handle.hinstance = NonZeroIsize::new(r.u64()? as isize);
            RawWindowHandle::Win32(handle)
        }
        8 => RawWindowHandle::WinRt(WinRtWindowHandle::new(take_non_null(r)?)),
        tag => {
            return Err(WireError::Tag {
                of: "RawWindowHandle",
                tag,
            });
        }
    }))
}

fn put_display(w: &mut Writer, handle: Option<RawDisplayHandle>) {
    match handle {
        Some(RawDisplayHandle::AppKit(_)) => w.u8(1),
        Some(RawDisplayHandle::Xlib(handle)) => {
            w.u8(2);
            put_ptr(w, handle.display);
            w.i32(handle.screen);
        }
        Some(RawDisplayHandle::Xcb(handle)) => {
            w.u8(3);
            put_ptr(w, handle.connection);
            w.i32(handle.screen);
        }
        Some(RawDisplayHandle::Wayland(handle)) => {
            w.u8(4);
            put_ptr(w, Some(handle.display));
        }
        Some(RawDisplayHandle::Drm(handle)) => {
            w.u8(5);
            w.i32(handle.fd);
        }
        Some(RawDisplayHandle::Gbm(handle)) => {
            w.u8(6);
            put_ptr(w, Some(handle.gbm_device));
        }
        Some(RawDisplayHandle::Windows(_)) => w.u8(7),
        _ => w.u8(0),
    }
}

fn take_display(r: &mut Reader<'_>) -> Result<Option<RawDisplayHandle>, WireError> {
    Ok(Some(match r.u8()? {
        0 => return Ok(None),
        1 => RawDisplayHandle::AppKit(AppKitDisplayHandle::new()),
        2 => RawDisplayHandle::Xlib(XlibDisplayHandle::new(take_ptr(r)?, r.i32()?)),
        3 => RawDisplayHandle::Xcb(XcbDisplayHandle::new(take_ptr(r)?, r.i32()?)),
        4 => RawDisplayHandle::Wayland(WaylandDisplayHandle::new(take_non_null(r)?)),
        5 => RawDisplayHandle::Drm(DrmDisplayHandle::new(r.i32()?)),
        6 => RawDisplayHandle::Gbm(GbmDisplayHandle::new(take_non_null(r)?)),
        7 => RawDisplayHandle::Windows(WindowsDisplayHandle::new()),
        tag => {
            return Err(WireError::Tag {
                of: "RawDisplayHandle",
                tag,
            });
        }
    }))
}

fn put_ptr(w: &mut Writer, ptr: Option<NonNull<c_void>>) {
    w.u64(ptr.map_or(0, |ptr| ptr.as_ptr().expose_provenance() as u64));
}

fn take_ptr(r: &mut Reader<'_>) -> Result<Option<NonNull<c_void>>, WireError> {
    let address = usize::try_from(r.u64()?)
        .map_err(|_| WireError::Invalid("an address wider than this target's"))?;
    Ok(NonNull::new(std::ptr::with_exposed_provenance_mut(address)))
}

fn take_non_null(r: &mut Reader<'_>) -> Result<NonNull<c_void>, WireError> {
    take_ptr(r)?.ok_or(WireError::Invalid("a null window handle"))
}

// `c_ulong` is 32 bits on Windows and 64 elsewhere, so the conversion is only ever useless on one of them.
#[allow(clippy::useless_conversion)]
fn put_ulong(id: c_ulong) -> u64 {
    id.into()
}

#[allow(clippy::useless_conversion, clippy::unnecessary_fallible_conversions)]
fn take_ulong(r: &mut Reader<'_>) -> Result<c_ulong, WireError> {
    c_ulong::try_from(r.u64()?).map_err(|_| WireError::Invalid("an id wider than a C long"))
}

#[cfg(test)]
#[path = "wire.test.rs"]
mod tests;
