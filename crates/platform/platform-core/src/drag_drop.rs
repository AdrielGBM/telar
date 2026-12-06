//! What a drag carries between surfaces and processes: payloads under named MIME types, the actions a source allows, what a target answers, and how the drag ended.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

/// A `type/subtype` name, optionally followed by `;` parameters, checked when it is made: at compile time for a constant, at run time for a name that arrives from elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MimeType(Cow<'static, str>);

impl MimeType {
    /// `text/plain`.
    pub const TEXT_PLAIN: Self = Self::from_static("text/plain");
    /// `text/plain` declared as UTF-8.
    pub const TEXT_PLAIN_UTF8: Self = Self::from_static("text/plain;charset=utf-8");
    /// `text/markdown`.
    pub const TEXT_MARKDOWN: Self = Self::from_static("text/markdown");
    /// `text/uri-list`: one URI per line.
    pub const URI_LIST: Self = Self::from_static("text/uri-list");

    /// The type `name`, checked at compile time; a malformed name fails the build when used in a `const`.
    pub const fn from_static(name: &'static str) -> Self {
        assert!(is_well_formed(name), "a MIME type is `type/subtype`");
        Self(Cow::Borrowed(name))
    }

    /// The type `name`, or [`MimeTypeError`] when it is not `type/subtype`.
    pub fn parse(name: impl Into<String>) -> Result<Self, MimeTypeError> {
        let name = name.into();
        if is_well_formed(&name) {
            Ok(Self(Cow::Owned(name)))
        } else {
            Err(MimeTypeError(name))
        }
    }

    /// The name, as it was given.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MimeType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The text that is not a `type/subtype` MIME type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MimeTypeError(pub String);

impl fmt::Display for MimeTypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a `type/subtype` MIME type", self.0)
    }
}

impl std::error::Error for MimeTypeError {}

const fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_graphic()
        && !matches!(
            byte,
            b'(' | b')'
                | b'<'
                | b'>'
                | b'@'
                | b','
                | b';'
                | b':'
                | b'\\'
                | b'"'
                | b'/'
                | b'['
                | b']'
                | b'?'
                | b'='
        )
}

const fn is_well_formed(name: &str) -> bool {
    let bytes = name.as_bytes();
    let mut i = 0;
    let mut type_len = 0;
    while i < bytes.len() && bytes[i] != b'/' {
        if !is_token_byte(bytes[i]) {
            return false;
        }
        type_len += 1;
        i += 1;
    }
    if type_len == 0 || i == bytes.len() {
        return false;
    }
    i += 1;
    let mut subtype_len = 0;
    while i < bytes.len() && bytes[i] != b';' {
        if !is_token_byte(bytes[i]) {
            return false;
        }
        subtype_len += 1;
        i += 1;
    }
    if subtype_len == 0 {
        return false;
    }
    while i < bytes.len() {
        if !(bytes[i].is_ascii_graphic() || bytes[i] == b' ') {
            return false;
        }
        i += 1;
    }
    true
}

/// One encoding of a drag's content: the bytes under a MIME type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Representation {
    /// The type the bytes are in.
    pub mime: MimeType,
    /// The content.
    pub bytes: Arc<[u8]>,
}

/// What a drag carries: the same content under each MIME type it offers, the one its source prefers first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DragData {
    pub(crate) representations: Vec<Representation>,
}

impl DragData {
    /// A drag carrying nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `bytes` under `mime`, replacing what that type carried before while keeping its place in the order.
    pub fn with(mut self, mime: MimeType, bytes: impl Into<Arc<[u8]>>) -> Self {
        let bytes = bytes.into();
        match self.representations.iter_mut().find(|r| r.mime == mime) {
            Some(existing) => existing.bytes = bytes,
            None => self.representations.push(Representation { mime, bytes }),
        }
        self
    }

    /// Adds `text` under both plain-text names, since some programs ask only for the one without a charset.
    pub fn with_text(self, text: &str) -> Self {
        let bytes: Arc<[u8]> = Arc::from(text.as_bytes());
        self.with(MimeType::TEXT_PLAIN_UTF8, bytes.clone())
            .with(MimeType::TEXT_PLAIN, bytes)
    }

    /// The types the drag carries, in the order its source prefers them.
    pub fn types(&self) -> impl Iterator<Item = &MimeType> {
        self.representations.iter().map(|r| &r.mime)
    }

    /// The bytes carried under `mime`, or `None` when the drag does not carry that type.
    pub fn bytes(&self, mime: &MimeType) -> Option<&Arc<[u8]>> {
        self.representations
            .iter()
            .find(|r| &r.mime == mime)
            .map(|r| &r.bytes)
    }

    /// Every representation, in the order its source prefers them.
    pub fn representations(&self) -> &[Representation] {
        &self.representations
    }

    /// Whether the drag carries nothing.
    pub fn is_empty(&self) -> bool {
        self.representations.is_empty()
    }
}

/// What dropping does with what was dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropAction {
    /// The target gets a copy and the source keeps its own.
    Copy,
    /// The source gives it up to the target.
    Move,
}

/// The actions a drag's source allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DragActions {
    /// Only a copy.
    Copy,
    /// Only a move.
    Move,
    /// Either, as the target prefers.
    CopyOrMove,
}

impl DragActions {
    /// Whether `action` is one of these.
    pub fn allows(self, action: DropAction) -> bool {
        matches!(
            (self, action),
            (Self::CopyOrMove, _) | (Self::Copy, DropAction::Copy) | (Self::Move, DropAction::Move)
        )
    }

    /// `preferred` when allowed, else the one action that is.
    pub fn choose(self, preferred: DropAction) -> DropAction {
        match self {
            Self::CopyOrMove => preferred,
            Self::Copy => DropAction::Copy,
            Self::Move => DropAction::Move,
        }
    }
}

/// What a drag hovering a surface offers it, before anything is transferred.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragOffer {
    /// The types the drag carries, in the order its source prefers them.
    pub types: Vec<MimeType>,
    /// The actions its source allows.
    pub actions: DragActions,
}

impl DragOffer {
    /// What a drag of `data` offers a surface it hovers, when its source allows `actions`.
    pub fn of(data: &DragData, actions: DragActions) -> Self {
        Self {
            types: data.types().cloned().collect(),
            actions,
        }
    }

    /// The first of `wanted` that the drag carries, or `None` when it carries none of them.
    pub fn first_of<'a>(&self, wanted: &'a [MimeType]) -> Option<&'a MimeType> {
        wanted.iter().find(|mime| self.types.contains(mime))
    }
}

/// Which type a surface would take a drop under at the point the drag hovers, and what the drop does with it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DropAnswer {
    /// The type the surface asks to receive.
    pub mime: MimeType,
    /// What the drop does with it.
    pub action: DropAction,
}

/// What a surface receives when a drag is dropped on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedData {
    /// The type the bytes are in.
    pub mime: MimeType,
    /// The content.
    pub bytes: Arc<[u8]>,
    /// What the drop did, which the source allowed.
    pub action: DropAction,
}

/// How a drag the surface started ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DragOutcome {
    /// The platform never began it: no drag support here, or the press it needed was already over.
    NotStarted,
    /// The drag ended without a drop, as when it was released over nothing that takes it or cancelled.
    Canceled,
    /// The drag was dropped on a target that took it, with the action it chose.
    Dropped(DropAction),
}

/// The picture that follows the pointer during a drag: premultiplied RGBA pixels drawn at `scale`, held at a hotspot in logical pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragIcon {
    pub(crate) rgba: Arc<[u8]>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) scale: u32,
    pub(crate) hotspot: (i32, i32),
}

impl DragIcon {
    /// `None` when the pixels are not `width`×`height` RGBA, or there are none.
    pub fn new(rgba: impl Into<Arc<[u8]>>, width: u32, height: u32) -> Option<Self> {
        let rgba = rgba.into();
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        (expected > 0 && rgba.len() == expected).then_some(Self {
            rgba,
            width,
            height,
            scale: 1,
            hotspot: (0, 0),
        })
    }

    /// Sets the number of physical pixels per logical pixel the picture was made for, at least 1.
    pub fn at_scale(mut self, scale: u32) -> Self {
        self.scale = scale.max(1);
        self
    }

    /// Sets the hotspot, the point of the picture that stays under the pointer, in logical pixels from its top-left corner.
    pub fn held_at(mut self, x: i32, y: i32) -> Self {
        self.hotspot = (x, y);
        self
    }

    /// The premultiplied RGBA pixels, row by row from the top.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// The picture's width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The number of physical pixels per logical pixel the picture was made for.
    pub fn scale(&self) -> u32 {
        self.scale
    }

    /// The hotspot, in logical pixels from the picture's top-left corner.
    pub fn hotspot(&self) -> (i32, i32) {
        self.hotspot
    }
}

/// A drag a surface asks the platform to start, from inside the pointer stroke that began it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutgoingDrag {
    /// What the drag carries.
    pub data: DragData,
    /// The actions the drag allows.
    pub actions: DragActions,
    /// The picture that follows the pointer, or `None` for the platform's own.
    pub icon: Option<DragIcon>,
}

impl OutgoingDrag {
    /// A drag of `data` that allows `actions`, with no icon.
    pub fn new(data: DragData, actions: DragActions) -> Self {
        Self {
            data,
            actions,
            icon: None,
        }
    }

    /// This drag with `icon` following the pointer.
    pub fn with_icon(mut self, icon: DragIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// What the drag offers a surface it hovers.
    pub fn offer(&self) -> DragOffer {
        DragOffer::of(&self.data, self.actions)
    }

    /// The representation a drop answered with `answer` receives, when the drag carries that type and allows that action.
    pub fn deliver(&self, answer: &DropAnswer) -> Option<DroppedData> {
        let bytes = self.data.bytes(&answer.mime)?;
        self.actions.allows(answer.action).then(|| DroppedData {
            mime: answer.mime.clone(),
            bytes: bytes.clone(),
            action: answer.action,
        })
    }
}

#[cfg(test)]
#[path = "drag_drop.test.rs"]
mod tests;
