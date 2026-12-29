//! What a drawn box *is*: which box it is across frames, and, for a backend that reconciles elements rather than rasterizing pixels, what it means.
//!
//! A raster backend needs only the id: it is handed rects that are already where they belong, and uses the id to tell which box is which when it diffs a frame against the last. A backend whose output is a document needs that too, so it can move an element rather than rebuild it — and needs to know what a box *means*, so a button is a `<button>` and not a `<div>` that happens to be clickable.

use std::sync::Arc;

use geometry_core::{Align, Axis, Insets, Rect};

use crate::{Raster, UnpaintedFrame};

/// What a box *is* and what to call it. Shared with the platform layer rather than defined here: the desktop announcing a checkbox and a document drawing one are describing the same box, and two vocabularies for that is how they came to disagree.
pub use semantics_core::{
    Annotation, Autofill, Characters, ConsumedKeys, CurrentKind, Destination, ElementId, Focusable,
    ForcedColors, HeadingLevel, LayerMark, LetterCase, Link, Modal, PointerReach, Role, Semantics,
    SurfaceKey, TextKind, ToggleKind, Toggled, Utterance, Value, aria_live, decimal_digit,
};

/// One box in a frame: what it is, what it was asked for, and what to call it.
///
/// Carries its own layout rather than leaving a document backend to look it up. Two things follow. The backend becomes a pure function of the command stream — it needs no access to the layout engine, and can therefore be tested against a stream built on a machine with no browser. And the string is built where the style is already known, once per re-render of the widget that owns it, rather than once per frame.
#[derive(Clone, PartialEq, Debug)]
pub struct Element {
    /// Which box this is across frames, stable while the box lives.
    pub id: ElementId,
    /// What the box means: its role, name and state.
    pub semantics: Semantics,
    /// The box's layout, as CSS declarations — `display:flex;gap:8px;` and so on. Empty where the target does not want them, which is every target that positions the box itself.
    pub layout: Box<str>,
    /// Where layout put the box, in the surface's own coordinates.
    ///
    /// Carried alongside the declarations, not instead of them, because the two answer different questions. A box inside another box is placed by its parent, and the declarations are what the parent needs. A box that *is* a layout root — an application that computes several and places them itself — has no parent to place it, and a document told only what it asked for would stack them.
    pub rect: Rect,
    /// Where a box that scrolls its own content is being *asked* to put it.
    ///
    /// The same shape of thing as [`Semantics::focused`], and for the same reason: a target that draws the content at the offset needs no telling, because there the offset is the whole of it. One that hands the box to a document does — there the compositor holds the content and reports where it moved it, so a widget that moves the offset itself (a bar dragged with the mouse, a jump to the top of a page just navigated to) is only stating a wish that the next report overrules. Said here, a backend can act on it.
    ///
    /// Not part of [`Semantics`], which is what the box *means* and is compared and hashed as such. This is a fact about the frames it is carried by, like [`rect`](Self::rect) beside it, and it is `None` on almost every one: only the frames from the one in which the widget asks until the backend reports where the box went carry it, every one of them asking for the same offset, so a backend applies it where the box is not there yet and does nothing where it is.
    pub scroll_to: Option<ScrollTo>,
    /// Whether this box scrolls its own content, whatever else its role says it is: a scroll area is one by role, and a control that scrolls, such as a tree whose rows overflow it, says so here instead of wrapping a scroll area in a box of its own. A document gives such a box an overflow, so the element a reader focuses is the one that scrolls.
    pub scrolls: bool,
    /// Whether this box is the surface's primary scroll: the one scroll that stands for the whole page. A backend with a scroll of its own for the page maps this box onto it; every other backend treats it as any other box that scrolls.
    pub primary_scroll: bool,
    /// How far short of each edge of its view a box that scrolls stops what it brings into view, because something is drawn over that strip: a bar fixed over the page. A document says it as the scroller's `scroll-padding`, so the browser's own scrolling into view (a fragment, focus, paging with the keyboard) stops there too; a target that scrolls by drawing has already applied it to every reveal.
    pub arrival_margin: Insets,
    /// All that a box that scrolls its own content scrolls, from the box's own top-left corner while nothing is scrolled, set where what it holds runs past its content's box: a document would scroll to the last thing it holds and leave out the padding after it, so it makes room up to here. `None` where the document's own reach is the whole of it; a target that scrolls by drawing already goes that far.
    pub reach: Option<Rect>,
    /// Where a box that scrolls its own content comes to rest, when it comes to rest at its items. A document says it as the scroller's and its items' own snapping, so the browser's scrolling comes to rest where Telar's does; a target that scrolls by drawing has already put the content there.
    pub snap: Option<ScrollSnap>,
    /// How a box that scrolls its own content fades toward the edges past which there is more of it. A document says it as the scroller's own mask, which stays put while the browser scrolls the content under it; a target that scrolls by drawing has already drawn the content through the same fade.
    pub edge_fade: Option<EdgeFade>,
    /// Whether a mouse dragging the box, or the content of one that scrolls, moves something of the app's. A document keeps the browser's own drag of what the box holds (a link, a picture) off it, which would take the pointer away from the app halfway through, and starts no selection there but on the words of a text, as the kernel does. Every other target ignores it.
    pub dragged_by_mouse: bool,
    /// Whether a vertical turn of the wheel over a box that scrolls only sideways moves it sideways, as the app moves it on a target that scrolls by drawing: a document moves such a box by a vertical wheel only with Shift held, so it turns the wheel itself. Every other target ignores it.
    pub wheel_scrolls_sideways: bool,
    /// Set when the box is a picture at an address and nothing more: a document shows it as an `<img>`, which fetches, decodes and chooses a size by itself. See [`Picture`].
    pub picture: Option<std::sync::Arc<Picture>>,
    /// Set on the box a layer drawn over the page is made of that a document reads somewhere in the page, naming where: in place of the box that holds a fixed layer's place where it was declared, or right after the control a disclosed overlay belongs to.
    ///
    /// The frame draws the layer after the page, which is where a raster target needs it: above every box of the page, sticky ones included. A document needs it where it is read instead, because there the order of the elements is the order Tab walks and a reader reads, so it puts the element in that place and fixes it against the viewport.
    pub fixed_at: Option<FixedAt>,
    /// What the field that holds the keyboard shows, what is selected in it and where its caret is: what a document mirrors in the element the browser types into, which is the element a screen reader reads, placed at the caret so an input method opens its candidates there. A fact about one frame, like [`rect`](Self::rect), and `None` on every box but that field.
    pub editing: Option<Editing>,
    /// Whether a document keeps the colors this box and everything under it was drawn in when its reader forces their own: set on color content, such as a swatch or the area a color is picked on. A picture keeps its colors whatever this says. Every other target ignores it.
    pub forced_colors: ForcedColors,
    /// The frame of a box whose own paint shows nothing, which is therefore never drawn: a document still declares it, in no color, so a reader's forced colors have a line to repaint, as they do for a box whose fill shows and whose frame is clear. Every other target ignores it. See [`UnpaintedFrame`].
    pub unpainted_frame: Option<UnpaintedFrame>,
    /// Whether the app answers a long press or a request for the context menu on this box itself: a document keeps the browser's own context menu, long-press callout and long-press selection off it, so only the app's menu shows. Every other target ignores it, as a canvas keeps the browser's menu off everything it draws.
    pub owns_context_menu: bool,
    /// Whether the box is drawn over the boxes beside it that it overlaps: a control joined to its neighbors while it is hovered, holds focus or is turned on, so its whole frame and its ring show. A document stacks it above them; every other target ignores it, since the frame already draws it after them.
    pub raised: bool,
    /// What of the text of this box and of everything inside it a person selects: a document lets its own selection into a box that says [`Selecting::Text`], where it keeps it off every other. Every other target ignores it, since the kernel selects the text it draws itself.
    pub selecting: Selecting,
    /// How the keyboard reaches the links among the words of a text, each a stop of its own: a document has the browser stop at them, and its `<a>` holds its focus while the link holds the app's. `None` on a box whose words link nowhere, and ignored by every other target, where the kernel draws the ring itself.
    pub links: Option<WordLinks>,
}

/// The links among the words of a text, as a document's keyboard is told of them. See [`Element::links`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WordLinks {
    /// The index among the text's spans of the link that holds the keyboard.
    pub focused: Option<u32>,
    /// The keys the app keeps while a link holds the keyboard: Tab inside a modal, whose focus the browser would walk out of.
    pub consumes: ConsumedKeys,
}

/// What of the text of a box, and of everything inside it, a person selects. The nearest box that says anything wins.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Selecting {
    /// What the box around says: nothing, where none says anything.
    #[default]
    Inherited,
    /// The text is part of a block a person selects and copies.
    Text,
    /// The text is left out: a selection passes over it and no copy takes it.
    Nothing,
    /// All of the box is taken at once or none of it is, since it copies words of its own in its place.
    Whole,
}

/// Where a document reads a layer the frame draws after the page. See [`Element::fixed_at`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FixedAt {
    /// In place of the box holding the layer's place where it was declared: a layer fixed over the surface.
    InPlaceOf(ElementId),
    /// Right after the box named, before whatever follows it: what an overlay holds for the control it discloses, reached by Tab and read right after that control.
    After(ElementId),
}

/// A field that holds the keyboard, as a document mirrors it in the element a browser types into.
///
/// The text is what the field shows rather than what it holds, so a secret field carries its mask and never its value. [`Editing::new`] keeps the selection on the text's char boundaries, since a document reads it as offsets into that text.
#[derive(Clone, PartialEq, Debug)]
pub struct Editing {
    pub(crate) text: Arc<str>,
    pub(crate) anchor: usize,
    pub(crate) focus: usize,
    pub(crate) caret: Rect,
    pub(crate) secret: bool,
    pub(crate) characters: Characters,
    pub(crate) autofill: Autofill,
    pub(crate) letter_case: LetterCase,
    pub(crate) kind: TextKind,
}

impl Editing {
    /// A field showing `text`, selected from byte `anchor` to byte `focus` (the same offset for a bare caret), its caret drawn at `caret` in the box's own coordinates. An offset past the text or inside a character moves back onto the start of that character.
    pub fn new(
        text: impl Into<Arc<str>>,
        anchor: usize,
        focus: usize,
        caret: Rect,
        secret: bool,
    ) -> Self {
        let text = text.into();
        Self {
            anchor: floor_char_boundary(&text, anchor),
            focus: floor_char_boundary(&text, focus),
            text,
            caret,
            secret,
            characters: Characters::Any,
            autofill: Autofill::Off,
            letter_case: LetterCase::AsTyped,
            kind: TextKind::Text,
        }
    }

    /// The text the field shows, which is its mask rather than its value when [`secret`](Self::secret).
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The end of the selection that stays put while it is extended, in bytes of [`text`](Self::text).
    pub fn anchor(&self) -> usize {
        self.anchor
    }

    /// The end of the selection the caret is at, in bytes of [`text`](Self::text).
    pub fn focus(&self) -> usize {
        self.focus
    }

    /// Where the caret is drawn, in the box's own coordinates.
    pub fn caret(&self) -> Rect {
        self.caret
    }

    /// The field taking only `characters`.
    pub fn taking(mut self, characters: Characters) -> Self {
        self.characters = characters;
        self
    }

    /// The field letting the platform offer `autofill`, which a document names in its `autocomplete`.
    pub fn offering(mut self, autofill: Autofill) -> Self {
        self.autofill = autofill;
        self
    }

    /// The field keeping letters in `letter_case`, for which a document raises the keyboard that types it.
    pub fn casing(mut self, letter_case: LetterCase) -> Self {
        self.letter_case = letter_case;
        self
    }

    /// The field holding text of `kind`, for which a document raises the keyboard that types it.
    pub fn holding(mut self, kind: TextKind) -> Self {
        self.kind = kind;
        self
    }

    /// The kind of text the field holds.
    pub fn kind(&self) -> TextKind {
        self.kind
    }

    /// The case the field keeps letters in.
    pub fn letter_case(&self) -> LetterCase {
        self.letter_case
    }

    /// The characters the field takes.
    pub fn characters(&self) -> Characters {
        self.characters
    }

    /// What the platform may offer to fill the field with.
    pub fn autofill(&self) -> Autofill {
        self.autofill
    }

    /// Whether the field hides what is typed into it, which a document says by making it a password field.
    pub fn secret(&self) -> bool {
        self.secret
    }
}

fn floor_char_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// An offset a box that scrolls its own content is asked for, and how it gets there. See [`Element::scroll_to`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScrollTo {
    /// The offset across.
    pub x: f32,
    /// The offset down.
    pub y: f32,
    /// Whether the box goes there at once or glides there.
    pub motion: ScrollMotion,
}

impl ScrollTo {
    /// The offset `(x, y)`, gone to at once.
    pub fn at(x: f32, y: f32) -> Self {
        Self {
            x,
            y,
            motion: ScrollMotion::Jump,
        }
    }

    /// The offset `(x, y)`, glided to.
    pub fn gliding(x: f32, y: f32) -> Self {
        Self {
            x,
            y,
            motion: ScrollMotion::Glide,
        }
    }
}

/// How a box that scrolls its own content gets to an offset it is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScrollMotion {
    /// At once: a bar dragged, a content dragged, a jump to the top of a page just navigated to.
    Jump,
    /// Over the surface's own smooth scroll, as it scrolls of itself: a view let go of coming to rest where it was thrown, a snap point gone to.
    Glide,
}

/// Where a box that scrolls comes to rest, as a document is told about it. See [`Element::snap`].
#[derive(Clone, PartialEq, Debug)]
pub struct ScrollSnap {
    /// The axis the box comes to rest along.
    pub axis: Axis,
    /// Which part of each item comes to rest at the same part of the view.
    pub align: Align,
    /// Whether the box always comes to rest at an item, rather than only when it stops near one.
    pub always: bool,
    /// Whether a fling stops at the next item, rather than carrying on past as many as its speed takes it.
    pub one_at_a_time: bool,
    /// The boxes the box comes to rest at.
    pub items: Arc<[ElementId]>,
}

/// How a box that scrolls fades toward its edges, as a document is told about it. See [`Element::edge_fade`].
#[derive(Clone, PartialEq, Debug)]
pub struct EdgeFade {
    /// How far in from each edge the content fades, in logical px, from unseen at the edge to whole that far in: zero along an edge with nothing more past it.
    pub depth: Insets,
    /// What the box draws over its content, placed from its top-left corner, each with how much of what lies under it the fade leaves whole, from `0.0` to `1.0`: its bars as far as they show, and the keyboard's ring while it shows, so neither fades with the content.
    pub whole: Arc<[(Rect, f32)]>,
}

/// A box that is a linked picture, as a document is told about it.
#[derive(Clone, PartialEq, Debug)]
pub struct Picture {
    /// The address the picture is fetched from.
    pub source: crate::Linked,
    /// The picture's own size in pixels, which a document reserves before it has arrived.
    pub width: u32,
    /// The picture's own height in pixels.
    pub height: u32,
    /// How the picture fills its box.
    pub fit: PictureFit,
    /// How the picture is sampled at a size that is not its own.
    pub raster: Raster,
    /// Wanted as soon as the page is: fetched eagerly and first, rather than when it comes near the view.
    pub priority: bool,
}

/// How a linked picture fills its box: the ways a document can place one by itself, which are fewer than a drawn image has, since a document neither tiles nor snaps a picture to whole multiples.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PictureFit {
    /// Stretched to the box, whatever its own proportions.
    Fill,
    /// Whole inside the box, at its own proportions.
    Contain,
    /// Covering the box at its own proportions, cut where it overflows.
    Cover,
}

impl PictureFit {
    /// Every fit, in declaration order.
    pub const ALL: [PictureFit; 3] = [PictureFit::Fill, PictureFit::Contain, PictureFit::Cover];

    /// The CSS `object-fit` keyword.
    pub fn css_name(self) -> &'static str {
        match self {
            PictureFit::Fill => "fill",
            PictureFit::Contain => "contain",
            PictureFit::Cover => "cover",
        }
    }
}

impl Element {
    /// A box with `id`, `semantics`, CSS `layout` declarations and its laid-out `rect`, with no scroll request, picture or editing state; it scrolls when its role is a scroll area.
    pub fn new(
        id: ElementId,
        semantics: Semantics,
        layout: impl Into<Box<str>>,
        rect: Rect,
    ) -> Self {
        Self {
            id,
            scrolls: semantics.role == Role::ScrollArea,
            semantics,
            layout: layout.into(),
            rect,
            scroll_to: None,
            primary_scroll: false,
            arrival_margin: Insets::default(),
            reach: None,
            snap: None,
            edge_fade: None,
            dragged_by_mouse: false,
            wheel_scrolls_sideways: false,
            picture: None,
            fixed_at: None,
            editing: None,
            forced_colors: ForcedColors::Adjust,
            unpainted_frame: None,
            owns_context_menu: false,
            raised: false,
            selecting: Selecting::default(),
            links: None,
        }
    }

    /// Says how the keyboard reaches the links among the words of the box; see [`Element::links`].
    pub fn with_links(mut self, links: Option<WordLinks>) -> Self {
        self.links = links;
        self
    }

    /// Says whether the app answers a long press or a context menu request on the box itself; see [`Element::owns_context_menu`].
    pub fn with_context_menu(mut self, owns: bool) -> Self {
        self.owns_context_menu = owns;
        self
    }

    /// Says what of the text of the box a person selects; see [`Element::selecting`].
    pub fn with_selecting(mut self, selecting: Selecting) -> Self {
        self.selecting = selecting;
        self
    }

    /// Says whether the box is drawn over the boxes beside it; see [`Element::raised`].
    pub fn with_raised(mut self, raised: bool) -> Self {
        self.raised = raised;
        self
    }

    /// Says whether the box is color content; see [`Element::forced_colors`].
    pub fn with_forced_colors(mut self, forced_colors: ForcedColors) -> Self {
        self.forced_colors = forced_colors;
        self
    }

    /// Says what frame the box declares without painting it; see [`Element::unpainted_frame`].
    pub fn with_unpainted_frame(mut self, frame: Option<UnpaintedFrame>) -> Self {
        self.unpainted_frame = frame;
        self
    }

    /// Says the box is a layer drawn over the page that a document reads `at`. See [`Element::fixed_at`].
    pub fn fixed_at(mut self, at: FixedAt) -> Self {
        self.fixed_at = Some(at);
        self
    }

    /// Says the box is `picture`; see [`Element::picture`].
    pub fn showing(mut self, picture: Picture) -> Self {
        self.picture = Some(std::sync::Arc::new(picture));
        self
    }

    /// Asks the backend to put this box's own scroll at `offset`. See [`Element::scroll_to`].
    pub fn asking_to_scroll(mut self, offset: Option<ScrollTo>) -> Self {
        self.scroll_to = offset;
        self
    }

    /// Says how far short of its view's edges this box's scroll stops what it brings into view. See [`Element::arrival_margin`].
    pub fn arriving_within(mut self, margin: Insets) -> Self {
        self.arrival_margin = margin;
        self
    }

    /// Says how far this box scrolls, where a document would stop short of it. See [`Element::reach`].
    pub fn reaching(mut self, reach: Option<Rect>) -> Self {
        self.reach = reach;
        self
    }

    /// Says where this box's scroll comes to rest. See [`Element::snap`].
    pub fn snapping(mut self, snap: Option<ScrollSnap>) -> Self {
        self.snap = snap;
        self
    }

    /// Says how this box's scroll fades toward its edges. See [`Element::edge_fade`].
    pub fn fading(mut self, fade: Option<EdgeFade>) -> Self {
        self.edge_fade = fade;
        self
    }

    /// Says whether a mouse drags this box or its content. See [`Element::dragged_by_mouse`].
    pub fn dragged_by_mouse(mut self, drags: bool) -> Self {
        self.dragged_by_mouse = drags;
        self
    }

    /// Says whether a vertical turn of the wheel moves this box sideways. See [`Element::wheel_scrolls_sideways`].
    pub fn sideways_by_wheel(mut self, sideways: bool) -> Self {
        self.wheel_scrolls_sideways = sideways;
        self
    }

    /// Says the box scrolls its own content, whatever its role. See [`Element::scrolls`].
    pub fn scrolling(mut self) -> Self {
        self.scrolls = true;
        self
    }

    /// Says what the field this box is shows while it holds the keyboard. See [`Element::editing`].
    pub fn editing(mut self, editing: Option<Editing>) -> Self {
        self.editing = editing;
        self
    }

    /// Marks this box as the surface's primary scroll, or not. See [`Element::primary_scroll`].
    pub fn as_primary_scroll(mut self, primary: bool) -> Self {
        self.primary_scroll = primary;
        self
    }
}

#[cfg(test)]
#[path = "element.test.rs"]
mod tests;
