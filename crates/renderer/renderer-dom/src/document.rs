//! One frame as the document it describes: which elements, in which order, saying what.
//!
//! Worked out here once and handed to two writers. In the browser the reconcile brings the live document in line with it, element by element; on a host a prerender writes it out as markup (`html.rs`). Both read the same [`Frame`], so a page written ahead of time and the page the app then draws are the same elements with the same attributes, and a client can adopt the first rather than build it again.
//!
//! The walk is pure except where a document has to be asked something: where the surface is in the viewport while the document scrolls, the address a bitmap is drawn from, and where a line of text sits on its baseline. A [`Surface`] answers those, the browser by measuring and a host by assuming a page at rest.
//!
//! A box is a box, but not everything a box paints is one. Three things arrive inside an element: its own background, which is CSS; child boxes, which the browser lays out; and paint that is neither — a caret, a selection band, a scrollbar. The last of those become positioned children, in the order they were drawn, so what covered what on a canvas covers the same thing here.
//!
//! And a frame paints at its own level too, outside every element: an application's shell fills the panel its rail stands on, and dims the page behind a drawer. That becomes a box inside the host, placed as it is drawn — see [`Walk::paint_at_surface_level`]. So does a surface nested in the frame, inside the box it is drawn in.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::{Insets, Rect, Size, Transform};
use platform_core::consumed_keys::{CONSUMED_KEYS_ATTRIBUTE, FOCUS_BOX_ATTRIBUTE};
use platform_core::{
    AccessId, AccessNode, Axis, Destination, Direction, Fact, HasPopup, HeadingLevel, NumericValue,
    Positioning, SetPosition, SortDirection,
};
use renderer_core::{
    BlendMode, Color, ConsumedKeys, CurrentKind, DrawCommand, Editing, Element, ElementId, FixedAt,
    Focusable, ForcedColors, ImageData, LayerMark, Modal, Picture, PointerReach, Role, Selecting,
    SurfaceKey, SurfaceLinks, TextStyle, ToggleKind, Toggled, Utterance, Value,
};

use crate::box_key::BoxKey;
use crate::paint;
use crate::runs::{Beside, Run};
use crate::vector::Drawing;

/// Names the box an element stands for, on every element a box becomes: what a client taking over a prerendered page matches the elements it finds against.
pub const ID_ATTRIBUTE: &str = "data-telar-id";

/// Marks the element the app fills, so the reset below reaches its boxes and nothing else on the page.
pub(crate) const HOST_ATTRIBUTE: &str = "data-telar";
pub(crate) const RESET_ID: &str = "telar-reset";

/// The `<style>` that gives the document scroller the primary scroll's arrival margin, so the browser's own scrolling into view stops short of the bars fixed over the page: a fragment followed before the app has loaded, focus moved by Tab, the keyboard paging.
pub(crate) const ARRIVAL_ID: &str = "telar-arrival";

/// What the `id` of a box another one points at starts with, when no anchor names it already: the row a box holding focus points at with `aria-activedescendant`, the list a combobox names with `aria-controls`.
pub(crate) const BOX_ID_PREFIX: &str = "telar-box-";

/// Where a box was told to be, beside where the browser put it. See `reconcile.rs`.
pub(crate) const AUDIT_ATTRIBUTE: &str = "data-telar-rect";

/// Marks a link, a box's or a paragraph run's, on a surface that keeps the links followed on it: the document takes back every activation of it, and lets the browser follow none.
pub(crate) const CAUGHT_ATTRIBUTE: &str = "data-telar-caught";

/// Marks a box the app answers a long press or a context menu request on itself ([`Element::owns_context_menu`]): the document keeps the browser's own context menu, long-press callout and long-press selection off it and everything inside it.
pub(crate) const MENU_ATTRIBUTE: &str = "data-telar-menu";

/// Marks a box a mouse drags, or whose content it does ([`Element::dragged_by_mouse`]): the document keeps the browser's own drag of a link or a picture inside it from starting, which would take the pointer away from the app halfway through the drag, and a selection from starting anywhere in it but on words.
pub(crate) const DRAG_ATTRIBUTE: &str = "data-telar-drags";

/// Marks a box that scrolls only sideways that a vertical turn of the wheel moves sideways ([`Element::wheel_scrolls_sideways`]), as the app moves it on every other target.
pub(crate) const SIDEWAYS_WHEEL_ATTRIBUTE: &str = "data-telar-sideways-wheel";

/// Marks a box that scrolls further than the document would by itself ([`Element::reach`]): a pixel nobody sees stands at the far corner of all it scrolls, which its style names.
pub(crate) const REACH_ATTRIBUTE: &str = "data-telar-reach";

/// What of a box's text the document's own selection may take ([`Element::selecting`]): empty for all of it, where the host keeps it off every box that says nothing, [`SELECT_NOTHING`] for none and [`SELECT_WHOLE`] for all of it at once or none.
pub(crate) const SELECT_ATTRIBUTE: &str = "data-telar-select";
pub(crate) const SELECT_NOTHING: &str = "none";
const SELECT_WHOLE: &str = "all";

/// Marks the text a box is read by in place of what it draws, which a reader finds and the page does not show: see [`speak_names_in_place`].
pub(crate) const SPOKEN_ATTRIBUTE: &str = "data-telar-spoken";

/// What a document brings to an element that Telar never asked for: a button's border and its own font, a heading's margins, a link's color and underline. A widget's style is the whole of what its box looks like, and the browser's idea of it is the difference between what layout computed and what the page shows — a button's 2px frame would make every row of a list four pixels taller than the rect hit-testing reads.
///
/// One rule rather than a declaration per box per frame, and the base font is the one the measurer assumes, so a paragraph is drawn in the face it was measured in.
///
/// `color-scheme` is what dresses everything the browser draws itself and Telar cannot reach — the selection band, an autofill panel, the overlay scrollbar a nested document keeps. Declared here it follows the system, which is what an app that named no background of its own is doing too; one that named a color overrides it from that color (see [`Frame::background`]). `color` goes with it because the rule below makes every box inherit one: without it a box that draws no text of its own would inherit the page's black, under a dark theme as much as a light one.
///
/// `font-synthesis` keeps the browser from thickening a face whose family has no bolder one, which no other target does; the slant it makes up for a family without an italic stays, as every target makes it up.
///
/// The scrollbars go too, and not for looks: a native one takes width out of the box it is in, which layout never reserved, so the box would be narrower than every rect hit-testing reads, with a horizontal scrollbar underneath for what no longer fits. The scrolling stays the browser's; only the bar is Telar's, as it is on every other target.
///
/// The browser's scroll anchoring goes from every box: Telar keeps the place a scroll's reader is at as the content changes, from its own layout, on every target, and a browser picking an anchor of its own would move the view a second time for the same change.
///
/// The outline goes only where Telar draws a ring of its own: a focusable box (`data-telar-focus`). Whatever else the browser walks Tab through — a link inside a paragraph, a scroll area Firefox makes focusable — keeps the browser's ring, since nothing else would show where the keyboard is.
///
/// Forced colors recolor what the browser can, and a `box-shadow` or a background color is not that. Telar's frames are `outline` and `border`, so they survive, and the sheet says what each becomes: a frame is `CanvasText`; a box that says it is pressed, checked or selected is a `Highlight` fill with `HighlightText` over it, since the fill that said so is gone; a frame that marks where the keyboard is (see [`paint::RING_PROPERTY`]) is `Highlight`, in both bands and whether or not the box holds focus, since a list draws its cursor on a row that never does. Color content, a picture or a box that says so, keeps its colors: the element carries `forced-color-adjust:none`, which its descendants inherit, and nothing else does.
///
/// The field entry's own selection goes as well: it is invisible text parked over the field, and the band an input method's selected clause gets there would sit over the text Telar draws, which marks the clause itself.
///
/// A name spoken in place of what a box draws ([`SPOKEN_ATTRIBUTE`]) is one clipped pixel taken out of the flow: still text to a reader, and nothing that moves a box.
///
/// Text is selected only inside a block marked selectable ([`SELECT_ATTRIBUTE`]), as on every other target: the host keeps the document's selection off everything else, and the block lets it back in for all it holds but its controls and the boxes that say they are left out.
///
/// A box that answers a long press itself ([`MENU_ATTRIBUTE`]) shows no callout of the browser's under a finger held on it, which would cover the app's menu; the menu and the selection a long press would bring up instead are kept off it by the host's listeners.
pub(crate) const RESET: &str = "[data-telar]{font:400 16px sans-serif;font-synthesis:style;color-scheme:light dark;color:CanvasText;\
-webkit-user-select:none;user-select:none}\
[data-telar] [data-telar-select]{-webkit-user-select:text;user-select:text}\
[data-telar] [data-telar-select=none]{-webkit-user-select:none;user-select:none}\
[data-telar] [data-telar-select=all]{-webkit-user-select:all;user-select:all}\
[data-telar] *{margin:0;border:0;padding:0;background:none;font:inherit;color:inherit;\
text-align:inherit;text-decoration:none;box-sizing:border-box;appearance:none;scrollbar-width:none;\
-webkit-appearance:none;outline:none;overflow-anchor:none}\
@property --telar-ring{syntax:\"*\";inherits:false}\
[data-telar] :focus-visible:not([data-telar-focus]){outline:revert}\
@media (forced-colors:active){\
[data-telar] *{border-color:var(--telar-ring,CanvasText)!important;outline-color:var(--telar-ring,CanvasText)!important}\
[data-telar] :is([aria-pressed=true],[aria-pressed=mixed],[aria-checked=true],[aria-checked=mixed],[aria-selected=true]){background:Highlight!important;color:HighlightText!important}\
[data-telar] :is([aria-pressed=true],[aria-pressed=mixed],[aria-checked=true],[aria-checked=mixed],[aria-selected=true]) *{color:HighlightText!important}\
[data-telar] :focus-visible{border-color:Highlight!important;outline-color:Highlight!important}}\
[data-telar] *::-webkit-scrollbar{display:none}\
[data-telar] [data-telar-entry]::selection{background:transparent;color:transparent}\
[data-telar] [data-telar-menu]{-webkit-touch-callout:none}\
[data-telar] [data-telar-reach]::after{content:\"\";position:absolute;width:1px;height:1px;visibility:hidden;\
left:var(--telar-reach-x);top:var(--telar-reach-y)}\
[data-telar] [data-telar-held*=kept]{white-space:pre}\
[data-telar] [data-telar-held*=kept]>*{white-space:pre-wrap}\
[data-telar] [data-telar-held^=kept]::before,[data-telar] [data-telar-held$=kept]::after{content:\"\\2060\"}\
[data-telar] [data-telar-held^=open]::before,[data-telar] [data-telar-held$=open]::after{content:\"\\200B\"}\
[data-telar] [data-telar-spoken]{position:absolute;width:1px;height:1px;margin:-1px;overflow:hidden;\
clip-path:inset(50%);white-space:nowrap}";

/// The attribute of the inline element around a box set among a paragraph's words, saying which of its sides a line may be broken at.
pub(crate) const HELD_ATTRIBUTE: &str = "data-telar-held";

/// Host properties the document scroll overrides, and what they must be for it: a host that keeps a fixed height stops the page from growing, and one that declines touch gestures stops a finger from scrolling it, because a touch pans only when every box between it and the scroller allows it. A page scrolls down only, like every other `ScrollPage`, so content wider than it is clipped rather than handed to the document as a sideways scroll; `clip`, not `hidden`, because `hidden` would make the host a scroller and take the scroll away from the document.
pub(crate) const DOCUMENT_SCROLL_OVERRIDES: [(&str, &str); 3] = [
    ("height", "auto"),
    ("touch-action", "pan-x pan-y"),
    ("overflow-x", "clip"),
];

/// What [`SELECT_ATTRIBUTE`] says of a box, or `None` where it says nothing.
fn selected(selecting: Selecting) -> Option<String> {
    match selecting {
        Selecting::Inherited => None,
        Selecting::Text => Some(String::new()),
        Selecting::Nothing => Some(SELECT_NOTHING.to_string()),
        Selecting::Whole => Some(SELECT_WHOLE.to_string()),
    }
}

/// Text a drag across this box must not select, even inside a block marked selectable ([`SELECT_ATTRIBUTE`]), because the drag means something else there.
///
/// A block lets the document start a selection under any drag that begins on its text, and sweeping one out of a margin and across a page is exactly what a person expects — so this is not for boxes at large. It is for the two kinds where a drag is already spoken for: a control, which is what a browser's own stylesheet says this about (`<button>`, `<input>`); and paint that is not a box at all — a scrollbar's thumb, a caret, a panel a shell fills behind its rail — which has nothing to select in the first place.
const UNSELECTABLE: &str = "-webkit-user-select:none;user-select:none;";

/// How far apart two edges may be, in CSS pixels, and still be one: a surface is measured in whole device pixels.
const SAME_PLACE: f32 = 1.0;

/// The name the host goes by for the boxes fixed over it, which are placed by its edges.
pub(crate) const HOST_ANCHOR: &str = "--telar-host";

/// Whether `length` from `start` covers `whole` from edge to edge.
fn covers(start: f32, length: f32, whole: f32) -> bool {
    start.abs() < SAME_PLACE && (length - whole).abs() < SAME_PLACE
}

/// `length` from `start` as CSS, in a box `whole` long: all of it where it covers it, and its pixels elsewhere.
fn extent(start: f32, length: f32, whole: Option<f32>) -> String {
    match whole.is_some_and(|whole| covers(start, length, whole)) {
        true => "100%".to_string(),
        false => paint::px(length.max(0.0)),
    }
}

fn place_at(style: &mut String, x: f32, y: f32) {
    paint::declare(style, "left", &paint::px(x));
    paint::declare(style, "top", &paint::px(y));
}

/// The place `offset` pixels in from the `side` of the host, as CSS.
fn host_edge(side: &str, offset: f32) -> String {
    match offset == 0.0 {
        true => format!("anchor({HOST_ANCHOR} {side})"),
        false => format!("calc(anchor({HOST_ANCHOR} {side}) + {})", paint::px(offset)),
    }
}

/// What the walk has to ask of the document it is describing.
pub(crate) trait Surface {
    /// The size the frame was laid out at, in CSS pixels; `None` where no frame said one.
    fn size(&mut self) -> Option<Size>;

    /// Box `id` is the surface's primary scroll this frame, which the document scrolls for it.
    fn hold_document_scroll(&mut self, id: ElementId);

    /// Where the surface's origin is in the viewport while the document scrolls the page; `None` while it does not, and a box placed against the surface is then placed inside the host.
    fn fixed_origin(&mut self) -> Option<(f32, f32)>;

    /// Where the host is in the viewport while the document does not scroll the page, for a layer fixed over the surface, which is fixed against the viewport either way.
    fn host_origin(&mut self) -> (f32, f32);

    /// The size of the viewport, in CSS pixels; `None` where no frame said one.
    fn viewport(&mut self) -> Option<Size>;

    /// The address a bitmap drawn inside a drawing is loaded from, or `None` for one this document cannot show.
    fn image_href(&mut self, data: &ImageData) -> Option<Rc<str>>;

    /// How far below the top of its line box a line in `style` sits on its baseline.
    fn baseline(&mut self, style: &TextStyle) -> f32;

    /// The font size of the document's root element in CSS pixels, which a text's `rem` size is of: the reader's text size setting, which the platform reports as the text scale the layout already sized the text at.
    fn root_font_size(&mut self) -> f32;

    /// How wide `text` comes out on one line in `style`, as the browser draws it: what a reading is fitted to its base by. Zero where nothing on the surface measures, which sets every reading at its own size.
    fn text_width(&mut self, text: &str, style: &TextStyle) -> f32;
}

/// The root font size every browser starts from until its reader changes it, in CSS pixels.
pub(crate) const DEFAULT_ROOT_FONT_SIZE: f32 = 16.0;

/// One frame, as the elements the host holds.
pub(crate) struct Frame {
    /// The surface's own color, which the host carries. `None` for a surface that named none, and for one fully transparent, which is an application asking to see the page through it.
    pub background: Option<Color>,
    /// Whether a box blended directly against the host, which then has to start a stacking context of its own.
    pub isolate_host: bool,
    /// The box that took the document scroll this frame.
    pub primary: Option<u64>,
    /// That box's arrival margin, which the document scroller takes as its `scroll-padding`.
    pub arrival_margin: Insets,
    /// The host's children, in order: the layout roots and the paint the frame carries at its own level.
    pub children: Vec<Node>,
}

/// A child of the host, or of a box a nested surface is drawn in: a layout root of the surface, or paint the surface carries at its own level. In a paragraph holding boxes among its words, a child is one of those boxes or the words between two of them.
pub(crate) enum Node {
    Box(Box<BoxNode>),
    Paint(PaintNode),
    Words(Words),
    Held(Held),
}

/// A box set among the words of a paragraph, written inside an inline element that says which of its sides a line may be broken at: a browser breaks on both sides of an inline block whatever character is beside it, but not of one set in words that forbid it.
pub(crate) struct Held {
    pub beside: Beside,
    pub node: Box<BoxNode>,
}

/// The words of a paragraph between two of the boxes set among them, written inline in the paragraph's element, so the browser lays the paragraph out as one text with the boxes standing in it.
pub(crate) struct Words {
    pub text: String,
    pub runs: Vec<Run>,
    /// Whether a reader skips them, because the name of a box around the paragraph is read in its place.
    pub muted: bool,
}

impl Node {
    pub(crate) fn as_box(&self) -> Option<&BoxNode> {
        match self {
            Node::Box(node) | Node::Held(Held { node, .. }) => Some(node),
            Node::Paint(_) | Node::Words(_) => None,
        }
    }

    fn as_box_mut(&mut self) -> Option<&mut BoxNode> {
        match self {
            Node::Box(node) | Node::Held(Held { node, .. }) => Some(node),
            Node::Paint(_) | Node::Words(_) => None,
        }
    }
}

/// One box, as the element it becomes.
pub(crate) struct BoxNode {
    pub key: BoxKey,
    /// The element a role *is*; a box whose role changes needs a different element, not a new attribute.
    pub tag: &'static str,
    pub role: Role,
    /// The layer over the page the box is one of the boxes of, as its element says.
    pub layer: Option<LayerMark>,
    /// Whether the box scrolls its own content, as an element with an overflow of its own.
    pub scrolls: bool,
    /// Whether the box is the surface's primary scroll, which the document scrolls for it.
    pub primary: bool,
    /// Everything the `style` attribute says, layout and paint together.
    pub style: String,
    /// Whether a box right inside it is drawn over the boxes beside it, by sticking or by being raised.
    lifts_a_box: bool,
    /// Whether a layer the frame draws over the page is read somewhere beneath it.
    holds_a_layer: bool,
    pub described: Described,
    /// The name the box is read by in place of what it draws, written as its first child: see [`speak_names_in_place`].
    pub spoken: Option<String>,
    /// Which saying of its [`spoken`](Self::spoken) name a live region is at: a new one is written as a new child, which a reader is told of as words added to the region even when they are the words it held.
    pub utterance: Option<Utterance>,
    /// The picture an `<img>` shows, and the width it is laid out at.
    pub picture: Option<(Arc<Picture>, f32)>,
    pub scroll_to: Option<renderer_core::ScrollTo>,
    /// What a field holding the keyboard shows, and where its caret is in its box's own coordinates.
    pub editing: Option<Editing>,
    /// The rect layout computed, carried only when the page asked to compare the two.
    pub audit: Option<Rect>,
    pub content: Content,
}

impl BoxNode {
    /// What the modal layer it is one of the boxes of says of itself, if it is one of any.
    fn modal(&self) -> Option<Modal> {
        self.layer.and_then(LayerMark::modal)
    }
}

/// What an element holds.
pub(crate) enum Content {
    /// Child boxes, then the paint inside the box that is not a box, in the order it was drawn: a scroll area's bars are drawn over the content they scroll.
    ///
    /// The children are boxes, except in a box a nested surface is drawn in: there they are that surface's top level, its layout roots and the paint it carries at its own level, in the order it drew them, as the host's are the window's.
    Children {
        children: Vec<Node>,
        pieces: Vec<PaintNode>,
    },
    /// A single run of text, which is the element's own text rather than something inside it — what lets it be selected, found and read as part of the document.
    Text {
        text: String,
        /// The paragraph cut at its spans, when it has any: written as inline elements rather than as one string.
        runs: Option<Vec<Run>>,
        /// Whether a reader skips the text, because the name of a box around it is read in its place.
        muted: bool,
    },
    /// The markup of a drawing, whose boxes are part of its picture rather than elements of the page.
    Drawing(String),
}

/// Paint that is not a box — a caret, a selection band, a scrollbar's thumb, a panel a shell fills — placed where it was drawn.
pub(crate) struct PaintNode {
    pub style: String,
    pub text: String,
    pub runs: Option<Vec<Run>>,
    /// Whether a reader skips its text, because the name of a box around it is read in its place.
    pub muted: bool,
}

/// What a box is, as the attributes that say so.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Described {
    pub role: Option<&'static str>,
    pub label: Option<String>,
    pub description: Option<String>,
    pub link: Option<String>,
    // Whether the link is an external one, which a page must not be able to reach back from.
    pub external: bool,
    pub opens_beside: bool,
    /// Whether the link is on a surface that keeps the links followed on it, which the browser may then follow none of.
    pub caught: bool,
    /// Whether the app answers a long press or a context menu request on the box itself, which keeps the browser's own off it.
    pub owns_context_menu: bool,
    /// Whether the text of the box is one block a person selects, which lets the document's selection into it.
    pub selecting: Selecting,
    /// Whether a mouse dragging the box's content scrolls it, which keeps the browser's own drag of what it holds off it.
    pub dragged_by_mouse: bool,
    /// Whether a vertical turn of the wheel moves the box sideways, which the document does by listening for the wheel on it.
    pub wheel_scrolls_sideways: bool,
    /// Whether the box makes room to scroll further than the document would by itself.
    pub reaches_further: bool,
    pub lang: Option<String>,
    pub direction: Option<Direction>,
    pub anchor: Option<String>,
    pub hidden: bool,
    /// Whether the box is artwork nobody named, which [`hidden`](Self::hidden) keeps from readers as decoration though it is still drawn, unlike a box the application hid.
    pub decoration: bool,
    /// Whether a modal layer that is up shuts the box out, and nothing around it already is.
    pub inert: bool,
    /// Whether the box is a dialog inside the modal layer that is up.
    pub modal: bool,
    /// How urgently a reader announces a change inside the box, as its role says.
    pub live: Option<&'static str>,
    /// A control's on/off state and what its role makes it, which decides the attribute that carries it.
    pub toggled: Option<(ToggleKind, Toggled)>,
    /// What a box marked current is the current one of.
    pub current: Option<CurrentKind>,
    pub value: Option<NumericValue>,
    /// The words a reader says for the value, on a role that carries a range.
    pub value_text: Option<String>,
    pub orientation: Option<Axis>,
    /// Whether a tree row with rows under it shows them, beside the selection its `toggled` carries.
    pub expanded: Option<bool>,
    /// Whether a row that is chosen or not is also ticked, beside the selection its `toggled` carries, on a role that takes such a check.
    pub checked: Option<Toggled>,
    /// What the box opens, beside whether it is open now.
    pub has_popup: Option<HasPopup>,
    /// The chord that runs the same command as the box, in `aria-keyshortcuts` syntax.
    pub keyboard_shortcut: Option<String>,
    /// What a reader calls the kind of box it is, in place of the word its role carries.
    pub role_description: Option<String>,
    /// Where an item sits, and which of those numbers its role takes.
    pub position: Option<(Positioning, SetPosition)>,
    /// How many rows a grid has, its header's included, as the rows it holds say, which may be that nobody knows.
    pub row_count: Option<Option<NonZeroU32>>,
    /// Which way the rows are sorted by the column a header names.
    pub sort: Option<SortDirection>,
    /// Whether a list box, a grid or a tree lets more than one of its items be chosen at once.
    pub multiselectable: bool,
    /// The box that its cursor rests on, as the element says it. Written as nothing itself: it is resolved into [`active_descendant`](Self::active_descendant) once that box turns up inside this one, or inside the box it controls.
    pub descendant_box: Option<ElementId>,
    /// The `id` of the element this one's cursor rests on, once that element is in the frame.
    pub active_descendant: Option<String>,
    /// Whether a box holding focus points at this one with `aria-activedescendant`, which takes an `id` to point at.
    pub is_active_descendant: bool,
    /// The box whose content this one decides, as the element says it: resolved into [`controls`](Self::controls) once that box turns up anywhere in the frame.
    pub controls_box: Option<ElementId>,
    /// The `id` of the element this one controls, once that element is in the frame.
    pub controls: Option<String>,
    /// The box whose words say more of this one, as the element says it: its words are added to [`description`](Self::description) once that box turns up anywhere in the frame.
    pub described_box: Option<ElementId>,
    /// Whether a box points at this one with `aria-controls`, which takes an `id` to point at.
    pub is_controlled: bool,
    /// Whether the box names the box it controls when that one has no name of its own: see [`Role::names_what_it_controls`].
    pub names_controlled: bool,
    /// The `id` of the element that names this one, as `aria-labelledby` says it: the control that names the box it controls.
    pub labeled_by: Option<String>,
    /// Whether a box names itself after this one with `aria-labelledby`, which takes an `id` to point at.
    pub is_labeling: bool,
    pub disabled: bool,
    pub invalid: bool,
    pub required: bool,
    pub readonly: bool,
    pub busy: bool,
    /// Part of the record even though it writes no attribute: a box that has just become the focused one is a box the reconcile has to act on, and comparing without it made the acting unreachable.
    pub focused: bool,
    /// The span of the box's text whose link holds the keyboard, part of the record as [`focused`](Self::focused) is.
    pub focused_run: Option<u32>,
    pub control: bool,
    pub focusable: Option<Focusable>,
    /// Whether the element is an `<img>`, which is named by its `alt` rather than a label.
    pub picture: bool,
    /// Whether the element is a `<button>`, which submits the form around it unless its type says otherwise.
    pub button: bool,
}

impl Described {
    /// This without whatever a box of `role` [cannot say](Role::takes): an attribute its element may not carry.
    fn kept_to(self, role: &Role) -> Self {
        Self {
            descendant_box: self.descendant_box.filter(|_| role.takes(Fact::Cursor)),
            active_descendant: self.active_descendant.filter(|_| role.takes(Fact::Cursor)),
            expanded: self.expanded.filter(|_| role.takes(Fact::Expanded)),
            multiselectable: self.multiselectable && role.takes(Fact::Multiselectable),
            orientation: self.orientation.filter(|_| role.takes(Fact::Orientation)),
            sort: self.sort.filter(|_| role.takes(Fact::Sort)),
            required: self.required && role.takes(Fact::Required),
            readonly: self.readonly && role.takes(Fact::ReadOnly),
            value: self.value.filter(|_| role.takes(Fact::Range)),
            value_text: self.value_text.filter(|_| role.takes(Fact::Range)),
            ..self
        }
    }

    /// Every attribute this speaks for, in the order an element is given them, with `None` for one the element has to be without. Removing matters as much as setting: a box that stops being a link keeps sending the reader somewhere until the `href` goes.
    pub(crate) fn attributes(&self, key: BoxKey) -> Vec<(&'static str, Option<String>)> {
        // An `<img>` is named by its `alt`, and an empty one is how it says it is decoration.
        let (alt, label) = match self.picture {
            true => (Some(self.label.clone().unwrap_or_default()), None),
            false => (None, self.label.clone()),
        };
        // The browser walks Tab through the boxes Telar says are stops, in document order, which is the order Telar's own Tab walks them in; everything else focusable takes focus only when Telar gives it.
        let tabindex = match self.focusable {
            Some(focusable) if focusable.tab_stop => Some("0"),
            Some(_) => Some("-1"),
            None => self.control.then_some("-1"),
        };
        let keys = self
            .focusable
            .map(|focusable| focusable.consumes.to_names())
            .filter(|names| !names.is_empty());
        let flag = |on: bool| on.then(|| "true".to_string());
        let mut attributes = vec![
            ("role", self.role.map(str::to_string)),
            ("type", self.button.then(|| "button".to_string())),
        ];
        if self.picture {
            attributes.push(("alt", alt));
        } else {
            attributes.push(("aria-label", label));
        }
        attributes.push(("aria-labelledby", self.labeled_by.clone()));
        attributes.extend([
            ("aria-description", self.description.clone()),
            ("href", self.link.clone()),
            ("target", self.opens_beside.then(|| "_blank".to_string())),
            ("rel", self.external.then(|| "noopener".to_string())),
            (CAUGHT_ATTRIBUTE, self.caught.then(String::new)),
            (MENU_ATTRIBUTE, self.owns_context_menu.then(String::new)),
            (SELECT_ATTRIBUTE, selected(self.selecting)),
            (DRAG_ATTRIBUTE, self.dragged_by_mouse.then(String::new)),
            (
                SIDEWAYS_WHEEL_ATTRIBUTE,
                self.wheel_scrolls_sideways.then(String::new),
            ),
            (REACH_ATTRIBUTE, self.reaches_further.then(String::new)),
            ("lang", self.lang.clone()),
            (
                "dir",
                self.direction
                    .map(|direction| direction.as_str().to_string()),
            ),
            ("id", self.element_id(key)),
            ("aria-hidden", flag(self.hidden)),
            ("inert", self.inert.then(String::new)),
            ("aria-modal", flag(self.modal)),
            ("aria-live", self.live.map(str::to_string)),
            ("aria-checked", self.checked_state()),
            ("aria-pressed", self.state_of(ToggleKind::Pressed)),
            ("aria-selected", self.state_of(ToggleKind::Selected)),
            (
                "aria-expanded",
                self.state_of(ToggleKind::Expanded)
                    .or_else(|| self.expanded.map(|open| open.to_string())),
            ),
            (
                "aria-haspopup",
                self.has_popup.map(|popup| popup.as_str().to_string()),
            ),
            (
                "aria-current",
                self.current
                    .map(|current| aria_current(current).to_string()),
            ),
            ("aria-keyshortcuts", self.keyboard_shortcut.clone()),
            ("aria-roledescription", self.role_description.clone()),
            ("aria-sort", self.sort.map(|sort| sort.as_str().to_string())),
            ("aria-multiselectable", flag(self.multiselectable)),
            ("aria-controls", self.controls.clone()),
            ("aria-activedescendant", self.active_descendant.clone()),
            ("aria-valuenow", self.value.map(|v| v.now().to_string())),
            (
                "aria-valuemin",
                self.value
                    .filter(|v| v.min().is_finite())
                    .map(|v| v.min().to_string()),
            ),
            (
                "aria-valuemax",
                self.value
                    .filter(|v| v.max().is_finite())
                    .map(|v| v.max().to_string()),
            ),
            ("aria-valuetext", self.value_text.clone()),
            (
                "aria-orientation",
                self.orientation.map(|o| o.as_str().to_string()),
            ),
            (
                "aria-level",
                self.placed(&[Positioning::Nested], |p| Some(p.level)),
            ),
            (
                "aria-posinset",
                self.placed(&[Positioning::Nested, Positioning::InSet], |p| {
                    Some(p.position)
                }),
            ),
            (
                "aria-setsize",
                self.placed(&[Positioning::Nested, Positioning::InSet], |p| p.size),
            ),
            (
                "aria-rowindex",
                self.placed(&[Positioning::GridRow], |p| Some(p.position)),
            ),
            ("aria-rowcount", self.row_count.map(count)),
            ("aria-disabled", flag(self.disabled)),
            ("aria-invalid", flag(self.invalid)),
            ("aria-required", flag(self.required)),
            ("aria-readonly", flag(self.readonly)),
            ("aria-busy", flag(self.busy)),
            ("tabindex", tabindex.map(str::to_string)),
            (CONSUMED_KEYS_ATTRIBUTE, keys),
            (FOCUS_BOX_ATTRIBUTE, self.focusable.map(|_| key.to_string())),
        ]);
        attributes
    }

    /// The element's `id`: the anchor that reaches it, or, for a box a cursor rests on, another box controls or another box is named after, one named after the box so it stays the same for as long as the box lives.
    fn element_id(&self, key: BoxKey) -> Option<String> {
        self.anchor.clone().or_else(|| {
            (self.is_active_descendant || self.is_controlled || self.is_labeling)
                .then(|| format!("{BOX_ID_PREFIX}{key}"))
        })
    }

    fn placed(
        &self,
        kinds: &[Positioning],
        number: impl Fn(SetPosition) -> Option<NonZeroU32>,
    ) -> Option<String> {
        self.position
            .filter(|(kind, _)| kinds.contains(kind))
            .map(|(_, position)| count(number(position)))
    }

    /// The value of the state attribute for `kind`: written only on the role that state belongs to, so a switch never carries `aria-pressed` and a toggle button never `aria-checked`. Only a checked or a pressed state can be `mixed`; a selection or an expansion is there or not.
    fn state_of(&self, kind: ToggleKind) -> Option<String> {
        let (_, state) = self.toggled.filter(|(carried, _)| *carried == kind)?;
        Some(
            match (kind, state) {
                (ToggleKind::Checked | ToggleKind::Pressed, state) => mixable_state(state),
                (_, Toggled::On) => "true",
                (_, Toggled::Off | Toggled::Mixed) => "false",
            }
            .to_string(),
        )
    }

    /// The value of `aria-checked`: the role's own state where it is a check, otherwise the check a tree row or an option carries beside being chosen.
    fn checked_state(&self) -> Option<String> {
        self.state_of(ToggleKind::Checked)
            .or_else(|| self.checked.map(|state| mixable_state(state).to_string()))
    }
}

/// A count as a document writes it: `-1` for one nobody knows.
fn count(known: Option<NonZeroU32>) -> String {
    known.map_or_else(|| "-1".to_string(), |count| count.to_string())
}

/// The value of a state attribute that can be partly on, as a check or a press can.
fn mixable_state(state: Toggled) -> &'static str {
    match state {
        Toggled::On => "true",
        Toggled::Off => "false",
        Toggled::Mixed => "mixed",
    }
}

/// Every attribute of a linked picture's `<img>` but its `alt`, in the order they are written: `srcset` before `src`, because a browser that sees the address first starts fetching the full-size copy before it has been told there are smaller ones. `None` for one the element has to be without.
pub(crate) fn picture_attributes(
    picture: &Picture,
    width: f32,
) -> Vec<(&'static str, Option<String>)> {
    let source = &picture.source;
    let (srcset, sizes) = match source.variants().is_empty() {
        true => (None, None),
        false => (
            Some(srcset(picture)),
            Some(format!("{}px", picture_slot(width))),
        ),
    };
    vec![
        ("srcset", srcset),
        ("sizes", sizes),
        ("width", Some(picture.width.to_string())),
        ("height", Some(picture.height.to_string())),
        ("decoding", Some("async".to_string())),
        ("loading", (!picture.priority).then(|| "lazy".to_string())),
        (
            "fetchpriority",
            picture.priority.then(|| "high".to_string()),
        ),
        ("src", Some(platform_core::asset_url(source.url()))),
    ]
}

/// The width a picture is chosen for, in whole CSS pixels.
pub(crate) fn picture_slot(width: f32) -> u32 {
    width.max(1.0).ceil() as u32
}

/// Every copy with the width it was made at, the full-size one last, which is what lets the browser weigh them against the box and the screen's density.
pub(crate) fn srcset(picture: &Picture) -> String {
    picture
        .source
        .variants()
        .iter()
        .map(|(width, url)| (*width, url.as_ref()))
        .chain(std::iter::once((
            picture.width,
            picture.source.url().as_ref(),
        )))
        .map(|(width, url)| format!("{} {width}w", platform_core::asset_url(url)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The rule [`ARRIVAL_ID`] holds for the primary scroll's arrival `margin`, or `None` while there is none.
pub(crate) fn arrival_rule(margin: Insets) -> Option<String> {
    (margin != Insets::default())
        .then(|| format!(":root{{scroll-padding:{}}}", scroll_padding(margin)))
}

fn scroll_padding(margin: Insets) -> String {
    [margin.top, margin.right, margin.bottom, margin.left]
        .map(paint::px)
        .join(" ")
}

/// Where the pixel stands that takes a box's scroll as far as `reach` goes: at the bottom of the side its lines run to, which starts left of the box where they are read right to left.
fn far_corner(reach: Rect) -> (f32, f32) {
    let x = match reach.x < 0.0 {
        true => reach.x,
        false => reach.x + reach.width - 1.0,
    };
    (x, reach.y + reach.height - 1.0)
}

/// Declares the mask a box that scrolls fades its edges through, placed by the box's own `size`, which stays put while the browser scrolls the content under it: a ramp along each axis that fades, the two crossed where both do, and a layer over each thing drawn over the content that leaves what is under it as whole as the fade says.
fn declare_edge_fade(style: &mut String, fade: &renderer_core::EdgeFade, size: Rect) {
    struct Layer {
        image: String,
        size: String,
        position: String,
        composite: &'static str,
    }
    let ramp = |angle: u16, length: f32, near: f32, far: f32| {
        (near > 0.0 || far > 0.0).then(|| {
            format!(
                "linear-gradient({angle}deg,transparent 0px,#000 {},#000 {},transparent {})",
                paint::px(near),
                paint::px(length - far),
                paint::px(length)
            )
        })
    };
    let edge = |image: String, composite| Layer {
        image,
        size: "100% 100%".into(),
        position: "0 0".into(),
        composite,
    };
    let depth = fade.depth;
    let across = ramp(90, size.width, depth.left, depth.right);
    let down = ramp(180, size.height, depth.top, depth.bottom);
    let across_composite = if down.is_some() { "intersect" } else { "add" };
    let layers: Vec<Layer> = fade
        .whole
        .iter()
        .filter(|(_, kept)| *kept > 0.0)
        .map(|(at, kept)| Layer {
            image: format!(
                "linear-gradient(rgba(0,0,0,{kept}),rgba(0,0,0,{kept}))",
                kept = paint::round(*kept)
            ),
            size: format!("{} {}", paint::px(at.width), paint::px(at.height)),
            position: format!("{} {}", paint::px(at.x), paint::px(at.y)),
            composite: "add",
        })
        .chain(across.map(|image| edge(image, across_composite)))
        .chain(down.map(|image| edge(image, "add")))
        .collect();
    let list = |part: fn(&Layer) -> &str| layers.iter().map(part).collect::<Vec<_>>().join(",");
    paint::declare(style, "mask-image", &list(|layer| &layer.image));
    paint::declare(style, "mask-size", &list(|layer| &layer.size));
    paint::declare(style, "mask-position", &list(|layer| &layer.position));
    paint::declare(style, "mask-repeat", "no-repeat");
    paint::declare(style, "mask-composite", &list(|layer| layer.composite));
}

/// The `scroll-snap-type` of a box that comes to rest at its items as `snap` says.
fn snap_type(snap: &renderer_core::ScrollSnap) -> String {
    let axis = match snap.axis {
        Axis::Horizontal => "x",
        Axis::Vertical => "y",
    };
    let strictness = match snap.always {
        true => "mandatory",
        false => "proximity",
    };
    format!("{axis} {strictness}")
}

/// The `scroll-snap-align` of an item that comes to rest with `align` at that part of the view, which a document reads in the scroller's direction as the snapping is.
fn snap_align(align: geometry_core::Align) -> &'static str {
    match align {
        geometry_core::Align::Start => "start",
        geometry_core::Align::Center => "center",
        geometry_core::Align::End => "end",
    }
}

/// Works out the document `commands` describe. `audit` carries each box's computed rect along, for a page that compares the two.
pub(crate) fn describe_frame(
    commands: &[DrawCommand],
    clear: Option<Color>,
    surface: &mut dyn Surface,
    audit: bool,
) -> Frame {
    let mut walk = Walk {
        surface,
        audit,
        open: vec![Open::root()],
        primary: None,
        arrival_margin: Insets::default(),
        isolate_host: false,
        layers: Vec::new(),
        surfaces: Vec::new(),
    };
    // Boxes inside a drawing are part of its picture, not elements of the page: it places them itself.
    let mut boxes_in_drawing = 0usize;
    for (at, command) in commands.iter().enumerate() {
        let rest = &commands[at + 1..];
        let in_drawing = walk.open.last().is_some_and(|open| open.drawing.is_some());
        match command {
            DrawCommand::PushElement { .. } if in_drawing => {
                boxes_in_drawing += 1;
                walk.paint(command, rest);
            }
            DrawCommand::PopElement if boxes_in_drawing > 0 => {
                boxes_in_drawing -= 1;
                walk.paint(command, rest);
            }
            DrawCommand::PushElement { element } => walk.push(element),
            DrawCommand::PopElement => walk.pop(),
            DrawCommand::PushSurface { surface, links } if !in_drawing => {
                walk.enter_surface(*surface, *links)
            }
            DrawCommand::PopSurface if !in_drawing => walk.leave_surface(),
            other => walk.paint(other, rest),
        }
    }
    let mut roots = std::mem::take(&mut walk.open[0].children);
    put_layers_in_place(&mut roots, walk.layers);
    confine_lifted_boxes(&mut roots);
    point_at_controlled(&mut roots);
    describe_by_boxes(&mut roots);
    shut_out_behind_modal_layers(&mut roots);
    name_by_drawn_text(&mut roots);
    speak_names_in_place(&mut roots);
    Frame {
        background: clear.filter(|color| color.a > 0.0),
        isolate_host: walk.isolate_host,
        primary: walk.primary,
        arrival_margin: walk.arrival_margin,
        children: roots,
    }
}

/// Puts each of `layers` where the document reads it, and after the page where the box it is read at is missing.
///
/// A layer read inside another, a fixed layer declared in a panel or a panel disclosed from a control in one, finds its box only once that one is in the tree, so the layers are placed over again while one more finds its box.
fn put_layers_in_place(roots: &mut Vec<Node>, mut layers: Vec<(ReadAt, Box<BoxNode>)>) {
    loop {
        let waiting = layers.len();
        let mut left = Vec::new();
        for (at, layer) in layers.into_iter().rev() {
            if let Err(layer) = put_in_place(roots, at, layer) {
                left.push((at, layer));
            }
        }
        left.reverse();
        layers = left;
        if layers.is_empty() || layers.len() == waiting {
            break;
        }
    }
    for (_, layer) in layers.into_iter().rev() {
        roots.push(Node::Box(layer));
    }
}

/// Puts a layer where the document reads it, handing it back when no box is there: in place of the box holding a fixed layer's place, or right after the control a disclosed overlay belongs to.
///
/// Lifted there over every box of the page, sticky ones included, which are positioned too and come later in the document; and the layout root it sits in becomes a stacking context of its own, so the lift stays inside it and an overlay placed after that root still covers the layer.
fn put_in_place(
    nodes: &mut Vec<Node>,
    at: ReadAt,
    mut layer: Box<BoxNode>,
) -> Result<(), Box<BoxNode>> {
    if let ReadAt::After(control) = at
        && let Some(index) = position_of(nodes, control)
    {
        nodes.insert(index + 1, Node::Box(layer));
        return Ok(());
    }
    for node in nodes.iter_mut().filter_map(Node::as_box_mut) {
        match lift_into(node, at, layer) {
            Ok(()) => return Ok(()),
            Err(back) => layer = back,
        }
    }
    Err(layer)
}

/// [`put_in_place`] at or beneath `node`. The layout root the layer sits in is the outermost box of its own surface on the way down: the host's child for the window, and for a surface nested in a frame the box of it the frame holds.
fn lift_into(node: &mut BoxNode, at: ReadAt, mut layer: Box<BoxNode>) -> Result<(), Box<BoxNode>> {
    if let ReadAt::InPlaceOf(place) = at
        && node.key == place
    {
        *node = *layer;
        return Ok(());
    }
    if node.key.surface != at.key().surface {
        return match &mut node.content {
            Content::Children { children, .. } => put_in_place(children, at, layer),
            _ => Err(layer),
        };
    }
    if !lead_a_layer_to(node, at.key()) {
        return Err(layer);
    }
    paint::declare(&mut layer.style, "z-index", &LAYER_LIFT.to_string());
    match at {
        ReadAt::InPlaceOf(place) => {
            if let Some(holder) = box_within(node, place) {
                *holder = *layer;
            }
        }
        ReadAt::After(control) => insert_after(node, control, layer)?,
    }
    if !node.style.contains("isolation:") {
        paint::declare(&mut node.style, "isolation", "isolate");
    }
    Ok(())
}

/// Marks every box on the way from `node` down to the box `key` as holding a layer, and says whether that box is there.
fn lead_a_layer_to(node: &mut BoxNode, key: BoxKey) -> bool {
    let found = node.key == key
        || match &mut node.content {
            Content::Children { children, .. } => children
                .iter_mut()
                .filter_map(Node::as_box_mut)
                .any(|child| lead_a_layer_to(child, key)),
            _ => false,
        };
    node.holds_a_layer |= found;
    found
}

/// Makes a stacking context of every box a lifted one is right inside of, so the lift reaches no further than the boxes beside it, as in a frame that is drawn. One a layer is read beneath is left open, or the layer would be covered by whatever the page writes after that box; there [`lift_at`] still keeps a lifted box under those lifted around it.
fn confine_lifted_boxes(nodes: &mut [Node]) {
    for node in nodes.iter_mut().filter_map(Node::as_box_mut) {
        if node.lifts_a_box && !node.holds_a_layer && !node.style.contains("isolation:") {
            paint::declare(&mut node.style, "isolation", "isolate");
        }
        if let Content::Children { children, .. } = &mut node.content {
            confine_lifted_boxes(children);
        }
    }
}

/// Puts `layer` right after the box `control` somewhere beneath `node`, handing it back when there is none.
fn insert_after(
    node: &mut BoxNode,
    control: BoxKey,
    mut layer: Box<BoxNode>,
) -> Result<(), Box<BoxNode>> {
    let Content::Children { children, .. } = &mut node.content else {
        return Err(layer);
    };
    if let Some(index) = position_of(children, control) {
        children.insert(index + 1, Node::Box(layer));
        return Ok(());
    }
    for child in children.iter_mut().filter_map(Node::as_box_mut) {
        match insert_after(child, control, layer) {
            Ok(()) => return Ok(()),
            Err(back) => layer = back,
        }
    }
    Err(layer)
}

fn position_of(nodes: &[Node], key: BoxKey) -> Option<usize> {
    nodes
        .iter()
        .position(|node| node.as_box().is_some_and(|node| node.key == key))
}

/// The `z-index` of a layer drawn over the page: over every box lifted inside it.
const LAYER_LIFT: usize = 10_000;

/// How a box is drawn over the boxes beside it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lift {
    /// It sticks to an edge of its view while they pass under it.
    Stuck,
    /// It is raised, over those that stick too.
    Raised,
}

/// The `z-index` of a box lifted as `lift` says with `depth` boxes around it: under every one lifted further out, for where no stacking context stands between the two.
fn lift_at(depth: usize, lift: Lift) -> usize {
    let over = match lift {
        Lift::Stuck => 0,
        Lift::Raised => 1,
    };
    LAYER_LIFT.saturating_sub(2 * depth).max(1) + over
}

/// Where the document reads a layer the frame draws after the page, by the box it is read at.
#[derive(Clone, Copy)]
enum ReadAt {
    /// In place of the box holding a fixed layer's place where it was declared.
    InPlaceOf(BoxKey),
    /// Right after the control a disclosed overlay belongs to.
    After(BoxKey),
}

impl ReadAt {
    fn key(self) -> BoxKey {
        match self {
            Self::InPlaceOf(key) | Self::After(key) => key,
        }
    }
}

/// One box that says it controls another, as [`point_at_controlled`] resolves it.
struct Controlling {
    owner: BoxKey,
    target: BoxKey,
    /// The box its cursor rests on, when the walk found none under it: the row of the list it controls.
    cursor: Option<BoxKey>,
}

/// Points every box that controls another at that box's element by `id`, wherever in the frame it is: the list a combobox opens is laid over the page, far from the combobox. A cursor the walk found nowhere under its box is looked for inside the box it controls, as a combobox's rests on a row of its list, and a controlled box with no name of its own is named after a control that [names what it controls](Role::names_what_it_controls).
fn point_at_controlled(roots: &mut [Node]) {
    let mut found = Vec::new();
    controlling(roots, &mut found);
    for Controlling {
        owner,
        target,
        cursor,
    } in found
    {
        let Some(controlled) = find_box(roots, target) else {
            continue;
        };
        controlled.described.is_controlled = true;
        let controls = controlled.described.element_id(target);
        let unnamed = controlled.described.label.is_none();
        let row = cursor
            .and_then(|cursor| box_within(controlled, cursor))
            .map(|row| {
                row.described.is_active_descendant = true;
                row.described.element_id(row.key)
            });
        let mut namer = None;
        if let Some(owner_box) = find_box(roots, owner) {
            owner_box.described.controls = controls;
            if let Some(row) = row {
                owner_box.described.active_descendant = row;
            }
            if unnamed && owner_box.described.names_controlled {
                owner_box.described.is_labeling = true;
                namer = owner_box.described.element_id(owner);
            }
        }
        if namer.is_some()
            && let Some(controlled) = find_box(roots, target)
        {
            controlled.described.labeled_by = namer;
        }
    }
}

fn controlling(nodes: &[Node], found: &mut Vec<Controlling>) {
    for node in nodes.iter().filter_map(Node::as_box) {
        let described = &node.described;
        if let Some(target) = described.controls_box {
            let surface = node.key.surface;
            found.push(Controlling {
                owner: node.key,
                target: BoxKey::new(surface, target.0),
                cursor: described
                    .descendant_box
                    .filter(|_| described.active_descendant.is_none())
                    .map(|cursor| BoxKey::new(surface, cursor.0)),
            });
        }
        if let Content::Children { children, .. } = &node.content {
            controlling(children, found);
        }
    }
}

/// Makes inert whatever the topmost modal layer of each surface shuts out, as Telar's focus shuts Tab out of it: everything the surface draws itself, and nothing drawn beside it from another, but the layer, the control it was opened from and every live region, which stay with every box they are in, the rest taking `inert` as high up as it can; only the controls inside a live region go inert, and what scrolls around any of these [holds still](hold_still). A dialog inside the layer says it is modal.
///
/// The topmost layer is the last drawn, which is the one the keyboard is held in: a list a field inside a dialog opened shuts the dialog out too.
fn shut_out_behind_modal_layers(roots: &mut [Node]) {
    let mut layers = Vec::new();
    modal_layers(roots, &mut layers);
    let mut topmost: Vec<(Option<SurfaceKey>, Modal)> = Vec::new();
    for (surface, modal) in layers.into_iter().rev() {
        if !topmost.iter().any(|(seen, _)| *seen == surface) {
            topmost.push((surface, modal));
        }
    }
    for (surface, modal) in topmost {
        let in_layer = |node: &BoxNode| {
            node.key.surface == surface && node.modal().is_some_and(|m| m.layer == modal.layer)
        };
        let kept = |node: &BoxNode| {
            in_layer(node)
                || (node.key.surface == surface
                    && Some(ElementId(node.key.id)) == modal.opened_from)
        };
        if let Some(level) = surface_level(roots, surface) {
            let own = level.iter_mut().filter_map(Node::as_box_mut);
            let own = own.filter(|node| node.key.surface == surface);
            shut_out(own, &kept, &in_layer);
        }
    }
}

fn modal_layers(nodes: &[Node], found: &mut Vec<(Option<SurfaceKey>, Modal)>) {
    for node in nodes.iter().filter_map(Node::as_box) {
        if let Some(modal) = node.modal() {
            found.push((node.key.surface, modal));
        }
        if let Content::Children { children, .. } = &node.content {
            modal_layers(children, found);
        }
    }
}

/// The level among `nodes` that `surface` has its outermost boxes at: the frame's own for the window and for a surface drawn over it, and the children of the box it is drawn in for a nested one.
fn surface_level(nodes: &mut [Node], surface: Option<SurfaceKey>) -> Option<&mut [Node]> {
    let mut boxes = nodes.iter().filter_map(Node::as_box);
    if surface.is_none() || boxes.any(|node| node.key.surface == surface) {
        return Some(nodes);
    }
    for node in nodes.iter_mut().filter_map(Node::as_box_mut) {
        let Content::Children { children, .. } = &mut node.content else {
            continue;
        };
        if let Some(level) = surface_level(children, surface) {
            return Some(level);
        }
    }
    None
}

fn shut_out<'a>(
    nodes: impl Iterator<Item = &'a mut BoxNode>,
    kept: &impl Fn(&BoxNode) -> bool,
    in_layer: &impl Fn(&BoxNode) -> bool,
) {
    for node in nodes {
        if in_layer(node) {
            say_dialogs_modal(node);
            continue;
        }
        if kept(node) {
            continue;
        }
        if announces(node) {
            shut_out_stops(node);
            continue;
        }
        match &mut node.content {
            Content::Children { children, .. } if holds_any(children, kept) => {
                let inside: Vec<_> = children.iter_mut().filter_map(Node::as_box_mut).collect();
                shut_out(inside.into_iter(), kept, in_layer);
                hold_still(node);
            }
            _ => node.described.inert = true,
        }
    }
}

/// Whether a reader is told of changes inside the box unasked, which a modal layer does not stop: a notice arriving while a dialog is up is still heard.
fn announces(node: &BoxNode) -> bool {
    node.described.live.is_some_and(|live| live != "off")
}

/// Keeps a box a modal layer shuts out, and that is not inert for what it holds, from scrolling: no key reaches it and the layer covers it, so a document would offer a scroll nobody can use. It stays where it was scrolled to.
fn hold_still(node: &mut BoxNode) {
    if node.scrolls {
        paint::declare(&mut node.style, "overflow", "hidden");
    }
}

/// Makes inert the controls inside a live region a modal layer shuts out, and nothing else of it: what it says is still announced, and what it offers is out of reach with the rest of the page.
fn shut_out_stops(node: &mut BoxNode) {
    hold_still(node);
    let Content::Children { children, .. } = &mut node.content else {
        return;
    };
    for child in children.iter_mut().filter_map(Node::as_box_mut) {
        if is_stop(child) {
            child.described.inert = true;
        } else {
            shut_out_stops(child);
        }
    }
}

fn holds_any(nodes: &[Node], kept: &impl Fn(&BoxNode) -> bool) -> bool {
    nodes.iter().filter_map(Node::as_box).any(|node| {
        kept(node)
            || announces(node)
            || matches!(&node.content, Content::Children { children, .. } if holds_any(children, kept))
    })
}

fn say_dialogs_modal(node: &mut BoxNode) {
    let surface = node.key.surface;
    if node.role.is_dialog() {
        node.described.modal = true;
    }
    let Content::Children { children, .. } = &mut node.content else {
        return;
    };
    for child in children
        .iter_mut()
        .filter_map(Node::as_box_mut)
        .filter(|child| child.key.surface == surface)
    {
        say_dialogs_modal(child);
    }
}

/// Adds to the description of every box another one describes the words drawn in that other box, wherever in the frame it is, after what the box says of itself: in `aria-description` rather than as `aria-describedby`, which would take the place of what the box says of itself.
fn describe_by_boxes(roots: &mut [Node]) {
    let mut found = Vec::new();
    describing(roots, &mut found);
    for (owner, target) in found {
        let Some(words) = find_box(roots, target).and_then(|target| words_in(target)) else {
            continue;
        };
        if let Some(owner) = find_box(roots, owner) {
            owner.described.description = Some(match owner.described.description.take() {
                Some(own) => format!("{own} {words}"),
                None => words,
            });
        }
    }
}

fn describing(nodes: &[Node], found: &mut Vec<(BoxKey, BoxKey)>) {
    for node in nodes.iter().filter_map(Node::as_box) {
        if let Some(target) = node.described.described_box {
            found.push((node.key, BoxKey::new(node.key.surface, target.0)));
        }
        if let Content::Children { children, .. } = &node.content {
            describing(children, found);
        }
    }
}

/// The words drawn in `node` and every box inside it, in order, as one text; `None` while it draws none.
fn words_in(node: &BoxNode) -> Option<String> {
    fn gather(node: &BoxNode, words: &mut Vec<String>) {
        match &node.content {
            Content::Text { text, .. } if !text.trim().is_empty() => {
                words.push(text.trim().to_string())
            }
            Content::Children { children, .. } => {
                for child in children.iter().filter_map(Node::as_box) {
                    gather(child, words);
                }
            }
            _ => {}
        }
    }
    let mut words = Vec::new();
    gather(node, &mut words);
    (!words.is_empty()).then(|| words.join(" "))
}

/// The box `key` among `nodes` or anywhere beneath them.
fn find_box(nodes: &mut [Node], key: BoxKey) -> Option<&mut BoxNode> {
    for node in nodes.iter_mut().filter_map(Node::as_box_mut) {
        if node.key == key {
            return Some(node);
        }
        if let Some(found) = box_within(node, key) {
            return Some(found);
        }
    }
    None
}

/// The box `key` somewhere beneath `node`.
fn box_within(node: &mut BoxNode, key: BoxKey) -> Option<&mut BoxNode> {
    let Content::Children { children, .. } = &mut node.content else {
        return None;
    };
    for child in children.iter_mut().filter_map(Node::as_box_mut) {
        if child.key == key {
            return Some(child);
        }
        if let Some(found) = box_within(child, key) {
            return Some(found);
        }
    }
    None
}

/// A piece as it is collected, before the element it belongs to is closed.
enum Painted {
    Rect {
        rect: Rect,
        style: String,
    },
    Text {
        rect: Rect,
        style: String,
        text: String,
        runs: Option<Vec<Run>>,
        /// Whether its style takes the element's background, which keeps it out of a box that paints one.
        claims_background: bool,
        /// Whether its lines are cut where its box ends: see [`paint::text_cut_at_its_box`].
        cut_at_its_box: bool,
    },
}

/// What is being assembled while the walk is inside one element.
struct Open {
    /// The box as far as its push could say; `None` for the host.
    node: Option<BoxNode>,
    /// Where layout put the box, so paint that *is* the box can be told from paint that is inside it.
    box_rect: Rect,
    /// Set for a box whose content is drawn rather than laid out; everything inside it goes here.
    drawing: Option<Drawing>,
    style: String,
    /// Whether the element's own background has been taken, so a box painted twice keeps the first.
    painted: bool,
    children: Vec<Node>,
    pieces: Vec<Painted>,
    /// The frame of the box's own paint when it is uneven on its sides, laid over the box once everything else is placed.
    frame: Option<Painted>,
    /// A transform whose subject is not yet known: the box itself if its own paint turns up inside, and the boxes it wraps otherwise.
    moved: Option<Transform>,
    /// Whether this box scrolls its own content, which is what makes its clip an overflow rather than a cut.
    scrolls: bool,
    /// Whether this box is the surface's primary scroll, which the document scrolls for it: it neither cuts nor scrolls what it holds.
    primary: bool,
    /// Whether the box is an `<img>`, whose picture the browser draws: what the widget painted for every other target is not wanted here.
    picture: bool,
    /// Set on a layer the frame draws after the page that the document reads in the page: where, which the element goes to once the frame is walked.
    fixed: Option<ReadAt>,
    /// The keys the app keeps while a link among the box's words holds the keyboard.
    links_consume: ConsumedKeys,
    /// Whether a surface nested in the frame is drawn in this box, which is then what that surface's boxes are placed against.
    holds_surface: bool,
    /// What the box does with the pointer, in what is around it.
    pointer: PointerReach,
    /// Set on a box that scrolls and comes to rest at its items: where each of them comes to rest, which the boxes it holds look up as they open.
    snap: Option<renderer_core::ScrollSnap>,
}

impl Open {
    fn root() -> Self {
        Self {
            node: None,
            box_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            drawing: None,
            style: String::new(),
            // The host takes no paint of its own: the page chose that element's size and the application named its background in `clear_color`, which the host carries. What the frame draws at this level becomes a box inside it instead.
            painted: true,
            children: Vec::new(),
            pieces: Vec::new(),
            frame: None,
            moved: None,
            scrolls: false,
            primary: false,
            picture: false,
            fixed: None,
            links_consume: ConsumedKeys::EMPTY,
            holds_surface: false,
            pointer: PointerReach::Inherited,
            snap: None,
        }
    }
}

struct Walk<'a> {
    surface: &'a mut dyn Surface,
    audit: bool,
    open: Vec<Open>,
    primary: Option<u64>,
    arrival_margin: Insets,
    isolate_host: bool,
    /// The layers drawn after the page that the document reads in it, closed and waiting for the boxes they are read at, in the order they closed.
    layers: Vec<(ReadAt, Box<BoxNode>)>,
    /// The surfaces nested in the frame that the walk is inside, innermost last.
    surfaces: Vec<Entered>,
}

/// A surface nested in the frame, as the walk entered it.
struct Entered {
    handle: SurfaceKey,
    links: SurfaceLinks,
    /// How many elements were open where it began, the host included: a box opened with as many open is one of its layout roots.
    base: usize,
}

impl Walk<'_> {
    fn enter_surface(&mut self, handle: SurfaceKey, links: SurfaceLinks) {
        if let Some(open) = self.open.last_mut() {
            open.holds_surface = true;
        }
        self.surfaces.push(Entered {
            handle,
            links,
            base: self.open.len(),
        });
    }

    fn leave_surface(&mut self) {
        self.surfaces.pop();
    }

    /// Where the links followed on the surface the walk is in go. The window's own go out: only a canvas drawn in the frame keeps its links.
    fn links(&self) -> SurfaceLinks {
        self.surfaces
            .last()
            .map_or(SurfaceLinks::Out, |entered| entered.links)
    }

    /// The box `id` of the surface the walk is in.
    fn key(&self, id: u64) -> BoxKey {
        BoxKey::new(self.surfaces.last().map(|entered| entered.handle), id)
    }

    /// How the box `id` comes to rest, when it is one of the items a box it is in comes to rest at.
    fn snapping_at(&self, id: ElementId) -> Option<&renderer_core::ScrollSnap> {
        self.open
            .iter()
            .rev()
            .filter_map(|open| open.snap.as_ref())
            .find(|snap| snap.items.contains(&id))
    }

    /// Whether a box opened now is a layout root of the surface the walk is in: one its surface computed and placed itself, with no parent there expressing where it goes.
    fn opens_layout_root(&self) -> bool {
        self.open.len() == self.surface_base()
    }

    /// Whether the walk is at the top level of the surface it is in, outside every box of it and every drawing: where what it paints is paint the surface carries at its own level.
    fn at_surface_level(&self) -> bool {
        self.open.len() == self.surface_base()
            && self.open.last().is_some_and(|open| open.drawing.is_none())
    }

    /// How many elements are open at the top level of the surface the walk is in, the host included.
    fn surface_base(&self) -> usize {
        self.surfaces.last().map_or(1, |entered| entered.base)
    }

    /// Whether the surface the walk is in is drawn inside a box, which is what it is placed against, rather than at the host's own level as the window is.
    fn in_frame_box(&self) -> bool {
        self.surfaces.last().is_some_and(|entered| entered.base > 1)
    }

    /// Fixes a layer over the whole surface, wherever its element ends up. The layer spans the surface but takes no pointer of its own: its boxes take it back, and everywhere else a press reaches the page under it.
    ///
    /// A surface drawn in a box has that box for its viewport: the box contains its layout, which makes it what a fixed element inside it is placed against.
    fn fix_over_surface(&mut self, style: &mut String, rect: Rect) {
        if self.in_frame_box() {
            paint::declare(style, "position", "fixed");
            place_at(style, rect.x, rect.y);
            paint::declare(style, "width", &paint::px(rect.width));
            paint::declare(style, "height", &paint::px(rect.height));
        } else {
            self.fix_over_host(style, rect);
        }
        paint::declare(style, "pointer-events", "none");
    }

    /// Places a layout root, or paint the surface carries at its own level, at `rect` of the surface: inside the host, or over it while the document scrolls the page, so what stands over the page stays put as it scrolls. A surface drawn in a box is placed inside that box, which no document scroll moves it against.
    ///
    /// On an axis it covers from edge to edge inside the host it takes all of the host rather than the pixels that came to, so a page served before the app runs fills whatever window it is read in.
    fn place_on_surface(&mut self, style: &mut String, rect: Rect) {
        let in_host = !self.in_frame_box();
        if in_host && self.surface.fixed_origin().is_some() {
            self.fix_over_host(style, rect);
            return;
        }
        let host = self.surface.size().filter(|_| in_host);
        paint::declare(style, "position", "absolute");
        place_at(style, rect.x, rect.y);
        let width = extent(rect.x, rect.width, host.map(|host| host.width));
        let height = extent(rect.y, rect.height, host.map(|host| host.height));
        paint::declare(style, "width", &width);
        paint::declare(style, "height", &height);
    }

    /// Fixes what stands at `rect` of the surface against the viewport, over the host. The viewport is not the host in a page with more in it, so the place is said twice: in the viewport as it is known here, and after it by the host's own edges, which a browser that places a box by another's reads in its place at whatever width the page is.
    ///
    /// While the document scrolls the page the surface is as tall as the viewport and holds still; otherwise it is the host, which goes wherever the page it is in scrolls it.
    fn fix_over_host(&mut self, style: &mut String, rect: Rect) {
        let scrolled = self.surface.fixed_origin();
        let (x, y) = scrolled.unwrap_or_else(|| self.surface.host_origin());
        let surface = self.surface.size();
        let viewport = self.surface.viewport();
        let wide = surface.is_some_and(|surface| covers(rect.x, rect.width, surface.width));
        let tall = surface.is_some_and(|surface| covers(rect.y, rect.height, surface.height));
        paint::declare(style, "position", "fixed");
        place_at(style, rect.x + x, rect.y + y);
        let width = extent(rect.x + x, rect.width, viewport.map(|it| it.width));
        paint::declare(style, "width", &width);
        let height = match scrolled.is_some() && tall {
            true => "100%".to_string(),
            false => extent(rect.y + y, rect.height, viewport.map(|it| it.height)),
        };
        paint::declare(style, "height", &height);
        if scrolled.is_none() {
            paint::declare(style, "position-anchor", HOST_ANCHOR);
        }
        paint::declare(style, "left", &host_edge("left", rect.x));
        paint::declare(style, "top", &host_edge("top", rect.y));
        if wide {
            let host = format!("anchor-size({HOST_ANCHOR} width)");
            paint::declare(style, "width", &host);
        }
        if tall && scrolled.is_none() {
            let host = format!("anchor-size({HOST_ANCHOR} height)");
            paint::declare(style, "height", &host);
        }
    }

    /// A box for paint a surface carries at its own top level: the window's, in the host, and a nested surface's, in the box it is drawn in.
    ///
    /// A widget may draw where there is no element for it to be the background of: an application's shell paints the panel its rail stands on before it draws the rail, and dims the page behind a drawer. The host cannot take it — the page chose that element's size and the application named its background in `clear_color` — so it becomes a box of its own inside it. Dropped, as it was, the rail stood on the page's own color and every pill in it that had been invisible against its panel was suddenly a shape.
    ///
    /// Put in place as it is drawn, and not collected the way paint *inside* an element is. There the pieces go after the boxes because that is what they are — a scroll area's bar is drawn over the content it scrolls. Here the order is the frame's own: a panel drawn before the rail belongs under it, and holding it back would have laid it over the thing it stands behind.
    fn paint_at_surface_level(&mut self, rect: Rect, painted: &str, text: &str) {
        let mut style = String::new();
        self.place_on_surface(&mut style, rect);
        // This answers no pointer: the boxes do, and a pane of paint across them would swallow every press meant for what is underneath.
        paint::declare(&mut style, "pointer-events", "none");
        style.push_str(UNSELECTABLE);
        if let Some(matrix) = self.open.last().and_then(|root| root.moved) {
            paint::declare(&mut style, "transform-origin", "0 0");
            paint::declare(
                &mut style,
                "transform",
                &paint::matrix(matrix, rect.x, rect.y),
            );
        }
        style.push_str(painted);
        let Some(level) = self.open.last_mut() else {
            return;
        };
        level.children.push(Node::Paint(PaintNode {
            style,
            text: text.to_string(),
            runs: None,
            muted: false,
        }));
    }

    /// Confines a blended box's `mix-blend-mode` to its own siblings. Left alone, the blend reaches past its parent to whatever stacking context is nearest — for an otherwise plain tree, the page itself — so a texture meant to multiply against its neighbor would also ghost into content several levels up. `isolation: isolate` on the parent starts a stacking context there, which is what confines the backdrop a blended child sees to that parent's own children.
    fn isolate_parent(&mut self) {
        match self.open.len() {
            0 | 1 => {}
            // The blended box is itself a layout root, so its backdrop is the page behind the host; isolating the host confines it to what the app itself drew.
            2 => self.isolate_host = true,
            len => {
                let parent = &mut self.open[len - 2];
                if !parent.style.contains("isolation:") {
                    paint::declare(&mut parent.style, "isolation", "isolate");
                }
            }
        }
    }

    /// Everything that is not an element boundary: what the open box paints.
    fn paint(&mut self, command: &DrawCommand, rest: &[DrawCommand]) {
        if self.at_surface_level() {
            match command {
                DrawCommand::Rect { rect, style } => {
                    let mut css = String::new();
                    paint::rect_style(style, *rect, &mut css);
                    self.paint_at_surface_level(*rect, &css, "");
                    return;
                }
                DrawCommand::Text {
                    text, rect, style, ..
                } => {
                    let mut css = String::new();
                    paint::text_style(style, self.surface.root_font_size(), &mut css);
                    self.paint_at_surface_level(*rect, &css, text);
                    return;
                }
                _ => {}
            }
        }
        let links = self.links();
        let Some(open) = self.open.last_mut() else {
            return;
        };
        if let Some(drawing) = open.drawing.as_mut() {
            draw(drawing, command, rest, self.surface);
            return;
        }
        match command {
            DrawCommand::Rect { rect, style } => {
                // The box's own background is the one that is the box. Anything else is paint the widget put inside it, and folding that into the background would spread one small mark over the whole element.
                if is_own_box(*rect, open.box_rect) {
                    if open.painted {
                        return;
                    }
                    open.painted = true;
                    // A matrix this box's own paint sits inside is the box's own transform, and now it is known to be: the boxes it also wraps are moved by moving the box. It is written in the same coordinates as the frame, the surface's or the box's own.
                    moved_with(open.moved.take(), *rect, &mut open.style);
                    open.frame = paint::own_box_style(style, *rect, &mut open.style)
                        .map(|css| frame_over(css, *rect));
                    return;
                }
                let mut css = String::new();
                paint::rect_style(style, *rect, &mut css);
                // Moved as the boxes it wraps are, since a box whose own paint shows nothing leaves no frame to claim the matrix.
                moved_with(open.moved, *rect, &mut css);
                open.pieces.push(Painted::Rect {
                    rect: *rect,
                    style: css,
                });
            }
            DrawCommand::Text {
                text,
                rect,
                style,
                spans,
            } => {
                let root_font_size = self.surface.root_font_size();
                let mut css = String::new();
                paint::text_style(style, root_font_size, &mut css);
                open.pieces.push(Painted::Text {
                    rect: *rect,
                    style: css,
                    text: text.to_string(),
                    runs: spans
                        .as_deref()
                        .filter(|spans| !spans.is_empty())
                        .map(|spans| {
                            crate::runs::runs_of(
                                text,
                                spans,
                                style,
                                root_font_size,
                                links,
                                open.links_consume,
                                &mut |run, style| self.surface.text_width(run, style),
                            )
                        }),
                    claims_background: paint::text_claims_background(style),
                    cut_at_its_box: paint::text_cut_at_its_box(style),
                });
            }
            DrawCommand::PushLayer {
                opacity,
                blend,
                backdrop_blur,
                ..
            } => {
                if *opacity < 1.0 {
                    paint::declare(&mut open.style, "opacity", &paint::round(*opacity));
                }
                if let Some(blur) = backdrop_blur {
                    if is_own_box(blur.area, open.box_rect) {
                        blur_backdrop(blur.radius, &mut open.style);
                    } else {
                        let mut css = String::new();
                        blur_backdrop(blur.radius, &mut css);
                        moved_with(open.moved, blur.area, &mut css);
                        open.pieces.push(Painted::Rect {
                            rect: blur.area,
                            style: css,
                        });
                    }
                }
                if *blend != BlendMode::Normal {
                    paint::declare(&mut open.style, "mix-blend-mode", blend.css_name());
                    self.isolate_parent();
                }
            }
            DrawCommand::PushClip { .. } if open.primary => {}
            DrawCommand::PushClip { radius, .. } => {
                // A scroll area takes `auto` so the compositor moves it (find-in-page, the keyboard, `scrollIntoView` and anchors come with it), and a cut takes `clip` rather than `hidden`, since `hidden` makes a scroll container that a sticky box inside would stick to instead of to the scroll viewport.
                let overflow = if open.scrolls { "auto" } else { "clip" };
                paint::declare(&mut open.style, "overflow", overflow);
                if !radius.is_zero() {
                    paint::declare(
                        &mut open.style,
                        "border-radius",
                        &paint::px(radius.top_left),
                    );
                }
            }
            // A matrix moves whatever it wraps, and which that is only becomes clear inside it. A widget that transforms itself draws its own box in there; a scroll area wraps its content and nothing else.
            DrawCommand::PushMatrix { transform } => {
                if *transform != Transform::IDENTITY {
                    open.moved = Some(*transform);
                }
            }
            // Artwork reaches a document as an SVG, so one that arrives in a box means a widget drew geometry without saying its box was a drawing.
            DrawCommand::Image { .. } | DrawCommand::Path { .. } | DrawCommand::Line { .. } => {
                if open.picture {
                    return;
                }
                tracing::debug!("a box painted geometry it did not declare itself a drawing for");
            }
            DrawCommand::PopMatrix => open.moved = None,
            DrawCommand::PopClip | DrawCommand::PopLayer => {}
            DrawCommand::PushElement { .. }
            | DrawCommand::PopElement
            | DrawCommand::PushSurface { .. }
            | DrawCommand::PopSurface => {}
        }
    }

    fn push(&mut self, element: &Element) {
        let role = match self.surfaces.is_empty() {
            true => element.semantics.role.clone(),
            false => element.semantics.role.clone().inside_another_screen(),
        };
        let tag = match element.picture {
            Some(_) => "img",
            None => tag_of(&role),
        };
        let key = self.key(element.id.0);
        let fixed = element.fixed_at.map(|at| match at {
            FixedAt::InPlaceOf(place) => ReadAt::InPlaceOf(self.key(place.0)),
            FixedAt::After(control) => ReadAt::After(self.key(control.0)),
        });
        let primary = element.primary_scroll
            && self.surfaces.is_empty()
            && self.open.len() == 1
            && self.primary.is_none();
        if primary {
            self.primary = Some(element.id.0);
            self.arrival_margin = element.arrival_margin;
            self.surface.hold_document_scroll(element.id);
        }
        let scrolls = element.scrolls && !primary;
        let drawing = role == Role::Drawing && element.picture.is_none();
        let mut style = String::new();
        if let Some(picture) = &element.picture {
            paint::declare(&mut style, "display", "block");
            paint::declare(&mut style, "object-fit", picture.fit.css_name());
            if let Some(rendering) = paint::image_rendering(picture.raster) {
                paint::declare(&mut style, "image-rendering", rendering);
            }
        }
        if element.picture.is_some() || element.forced_colors == ForcedColors::Keep {
            paint::declare(&mut style, "forced-color-adjust", "none");
        }
        if drawing {
            // An `<svg>` is inline by default, reserving a descender's worth of space under it that the box it stands in never asked for. The declarations follow, so a box that wants another display still gets it.
            paint::declare(&mut style, "display", "block");
        }
        if role.is_control() {
            style.push_str(UNSELECTABLE);
        }
        style.push_str(&element.layout);
        let lift = match element.raised {
            true => Some(Lift::Raised),
            false => element
                .layout
                .contains("position:sticky")
                .then_some(Lift::Stuck),
        };
        if let Some(lift) = lift {
            if !style.contains("position:") {
                paint::declare(&mut style, "position", "relative");
            }
            let over = lift_at(self.open.len(), lift);
            paint::declare(&mut style, "z-index", &over.to_string());
            if let Some(parent) = self.open.last_mut().and_then(|open| open.node.as_mut()) {
                parent.lifts_a_box = true;
            }
        }
        // A layout root (parent is the host or a nested surface's box) has no parent expressing where it goes, so it takes its computed rect, except the primary scroll, which stays in the flow so the document grows tall enough to scroll.
        if fixed.is_some() {
            self.fix_over_surface(&mut style, element.rect);
        } else if primary {
            paint::declare(&mut style, "min-height", &paint::px(element.rect.height));
        } else if self.opens_layout_root() {
            self.place_on_surface(&mut style, element.rect);
        }
        if scrolls {
            // The host declines touch gestures so a drag inside the app does not pan the page; a box that scrolls has to take them back, or a finger moves nothing at all.
            paint::declare(&mut style, "touch-action", "pan-x pan-y");
            // What is scrolled to the end is the end. Without this the page behind takes over and the app slides away under the finger.
            paint::declare(&mut style, "overscroll-behavior", "contain");
            if element.arrival_margin != Insets::default() {
                paint::declare(
                    &mut style,
                    "scroll-padding",
                    &scroll_padding(element.arrival_margin),
                );
            }
            if let Some(reach) = element.reach {
                let (x, y) = far_corner(reach);
                paint::declare(&mut style, "--telar-reach-x", &paint::px(x));
                paint::declare(&mut style, "--telar-reach-y", &paint::px(y));
            }
            if let Some(snap) = &element.snap {
                paint::declare(&mut style, "scroll-snap-type", &snap_type(snap));
            }
            if let Some(fade) = &element.edge_fade {
                declare_edge_fade(&mut style, fade, element.rect);
            }
        }
        if let Some(snap) = self.snapping_at(element.id) {
            paint::declare(&mut style, "scroll-snap-align", snap_align(snap.align));
            if snap.one_at_a_time {
                paint::declare(&mut style, "scroll-snap-stop", "always");
            }
        }
        let around = self
            .open
            .last()
            .map_or(PointerReach::Inherited, |parent| parent.pointer);
        let pointer = match fixed.is_some() {
            true => PointerReach::Passed,
            false => {
                let pointer = self.pointer_reach(element, around);
                if let Some(events) = pointer_events(pointer, around) {
                    paint::declare(&mut style, "pointer-events", events);
                }
                pointer
            }
        };
        // A finger on a layer pans what scrolls inside it, which takes the gesture back for itself, and never the page behind.
        if element.semantics.layer.is_some() && !scrolls {
            paint::declare(&mut style, "touch-action", "pinch-zoom");
        }
        // A transform its parent is still holding wraps this box rather than the parent: a scroll area moves its content, and moving the viewport instead takes the panel off the page.
        moved_with(
            self.open.last().and_then(|parent| parent.moved),
            element.rect,
            &mut style,
        );
        let frame = element
            .unpainted_frame
            .and_then(|frame| paint::unpainted_frame_style(frame, element.rect, &mut style))
            .map(|css| frame_over(css, element.rect));
        let mut node = BoxNode {
            key,
            tag,
            described: describe(element, &role, tag, self.links()),
            role,
            layer: element.semantics.layer,
            scrolls,
            primary,
            style: String::new(),
            lifts_a_box: false,
            holds_a_layer: false,
            spoken: None,
            utterance: element.semantics.utterance,
            picture: element
                .picture
                .as_ref()
                .map(|picture| (Arc::clone(picture), element.rect.width)),
            scroll_to: element.scroll_to,
            editing: element.editing.clone(),
            audit: self.audit.then_some(element.rect),
            content: Content::Children {
                children: Vec::new(),
                pieces: Vec::new(),
            },
        };
        self.point_cursor_at(&mut node);
        self.count_rows_of_grid(&node);
        self.open.push(Open {
            node: Some(node),
            box_rect: element.rect,
            drawing: drawing.then(|| Drawing::at(key, element.rect)),
            style,
            painted: false,
            children: Vec::new(),
            pieces: Vec::new(),
            frame,
            moved: None,
            scrolls,
            primary,
            picture: element.picture.is_some(),
            fixed,
            links_consume: element
                .links
                .map_or(ConsumedKeys::EMPTY, |links| links.consumes),
            holds_surface: false,
            pointer,
            snap: element.snap.clone().filter(|_| scrolls),
        });
    }

    /// What `element` does with the pointer inside a box that does `around` with it: one that takes it for itself does so in a layer or a box that lets it through, as does the box a layer holds, and nothing does in one the pointer is kept out of.
    fn pointer_reach(&self, element: &Element, around: PointerReach) -> PointerReach {
        let is_held_by_layer = || {
            self.open
                .last()
                .is_some_and(|parent| parent.fixed.is_some())
        };
        // What the browser scrolls, edits or selects in it must find itself.
        let is_the_browser_s =
            element.scrolls || element.editing.is_some() || element.selecting == Selecting::Text;
        match (around, element.semantics.pointer) {
            (PointerReach::Closed, _) => PointerReach::Closed,
            (_, said @ (PointerReach::Passed | PointerReach::Closed)) => said,
            (_, PointerReach::Taken) => PointerReach::Taken,
            (PointerReach::Passed, PointerReach::Inherited)
                if is_the_browser_s || is_held_by_layer() =>
            {
                PointerReach::Taken
            }
            (around, PointerReach::Inherited) => around,
        }
    }

    /// Points the box whose cursor rests on `node` at it, if one of the boxes it is inside says so. A cursor on a box the frame never draws, such as a row a long list did not build, points at nothing.
    fn point_cursor_at(&mut self, node: &mut BoxNode) {
        let Some(owner) = self
            .open
            .iter_mut()
            .rev()
            .filter_map(|open| open.node.as_mut())
            .find(|owner| {
                owner.key.surface == node.key.surface
                    && owner.described.descendant_box == Some(ElementId(node.key.id))
            })
        else {
            return;
        };
        node.described.is_active_descendant = true;
        owner.described.active_descendant = node.described.element_id(node.key);
    }

    /// Gives the grid or table `row` is in the count of rows the row says it is one of: a grid that builds only the rows on screen holds fewer than it has.
    fn count_rows_of_grid(&mut self, row: &BoxNode) {
        let Some((Positioning::GridRow, position)) = row.described.position else {
            return;
        };
        if let Some(grid) = self
            .open
            .iter_mut()
            .rev()
            .filter_map(|open| open.node.as_mut())
            .find(|grid| {
                grid.key.surface == row.key.surface && matches!(grid.role, Role::Grid | Role::Table)
            })
        {
            grid.described.row_count = Some(position.size);
        }
    }

    fn pop(&mut self) {
        if self.open.len() <= 1 {
            return;
        }
        let Some(mut open) = self.open.pop() else {
            return;
        };
        let Some(mut node) = open.node.take() else {
            return;
        };
        open.pieces.extend(open.frame.take());
        // A single run of text is the box's own label, not something inside it, so it becomes the element's text and style — which is what lets it be selected, found and read as part of the document. Unless the text needs the background to itself: glyphs filled with a gradient are a background clipped to their shape.
        let inline_text = open.children.is_empty()
            && open.pieces.len() == 1
            && matches!(
                open.pieces[0],
                Painted::Text {
                    claims_background: false,
                    ..
                }
            );
        // A paragraph holding boxes among its words is laid out by the browser as one text too, each box an inline element where it stands.
        let holding = !inline_text
            && open.pieces.len() == 1
            && match &open.pieces[0] {
                Painted::Text {
                    claims_background: false,
                    runs: Some(runs),
                    ..
                } => {
                    let boxes = open
                        .children
                        .iter()
                        .filter(|child| child.as_box().is_some());
                    let held = runs.iter().filter(|run| run.held.is_some()).count();
                    held > 0 && held == boxes.count() && held == open.children.len()
                }
                _ => false,
            };
        if (inline_text || holding)
            && let Painted::Text {
                rect,
                style,
                cut_at_its_box,
                ..
            } = &open.pieces[0]
        {
            open.style.push_str(style);
            if let Some(padding) = padding_around(*rect, open.box_rect) {
                paint::declare(&mut open.style, "padding", &padding);
            }
            // A box the page lays out grows to every line its text holds, so the lines a clamp drops are cut only where the box stops at the height layout gave it.
            if *cut_at_its_box {
                paint::declare(
                    &mut open.style,
                    "max-height",
                    &paint::px(open.box_rect.height),
                );
            }
        } else if !open.pieces.is_empty() && !open.style.contains("position:") {
            // Paint placed inside a box is placed against that box. Without this it is placed against whatever the nearest positioned ancestor happens to be, and a field's own text went to the corner of the page.
            paint::declare(&mut open.style, "position", "relative");
        }
        // A nested surface's layout roots are placed, and its layers fixed, against the box it is drawn in, as the window's are against the host and the viewport: containing the box's layout makes it the block both are placed in.
        if open.holds_surface {
            paint::declare(&mut open.style, "contain", "layout");
        }
        let fixed = open.fixed;
        node.style = open.style;
        node.content = if let Some(drawing) = open.drawing {
            Content::Drawing(drawing.finish())
        } else if inline_text {
            let Some(Painted::Text { text, runs, .. }) = open.pieces.pop() else {
                unreachable!("inline_text is exactly this shape")
            };
            Content::Text {
                text,
                runs,
                muted: false,
            }
        } else if holding {
            let Some(Painted::Text {
                runs: Some(runs), ..
            }) = open.pieces.pop()
            else {
                unreachable!("holding is exactly this shape")
            };
            Content::Children {
                children: interleaved(runs, open.children),
                pieces: Vec::new(),
            }
        } else {
            let mut pieces: Vec<PaintNode> = open.pieces.into_iter().map(piece).collect();
            if node.lifts_a_box {
                let over = lift_at(self.open.len(), Lift::Stuck).to_string();
                for piece in &mut pieces {
                    paint::declare(&mut piece.style, "z-index", &over);
                }
            }
            Content::Children {
                children: open.children,
                pieces,
            }
        };
        match fixed {
            Some(at) => self.layers.push((at, Box::new(node))),
            None => self.place(node),
        }
    }

    /// Puts a closed box where the frame says it belongs: after what is already placed in the element being assembled, the host included.
    fn place(&mut self, node: BoxNode) {
        let Some(parent) = self.open.last_mut() else {
            return;
        };
        // A drawing owns everything inside it as markup, so a box placed in one would be written over by the next frame that changes the picture.
        if parent.drawing.is_some() {
            return;
        }
        parent.children.push(Node::Box(Box::new(node)));
    }
}

/// `runs`, a paragraph's, with the box each held run stands for, from `held` in order, set in its place, and the words between them gathered.
fn interleaved(runs: Vec<Run>, held: Vec<Node>) -> Vec<Node> {
    let mut held = held.into_iter();
    let mut nodes = Vec::new();
    let mut words: Vec<Run> = Vec::new();
    let gather = |words: &mut Vec<Run>, nodes: &mut Vec<Node>| {
        if words.is_empty() {
            return;
        }
        let runs = std::mem::take(words);
        nodes.push(Node::Words(Words {
            text: runs.iter().map(|run| run.text.as_str()).collect(),
            runs,
            muted: false,
        }));
    };
    for run in runs {
        let Some(beside) = run.held else {
            words.push(run);
            continue;
        };
        gather(&mut words, &mut nodes);
        nodes.extend(held.next().map(|node| match node {
            Node::Box(node) => Node::Held(Held { beside, node }),
            node => node,
        }));
    }
    gather(&mut words, &mut nodes);
    nodes
}

/// Whether a box is gone from the page for a reader: `display:none`, or hidden by the application, except artwork nobody named, which `describe` hides on its own and which still counts as drawn.
fn is_out_of_sight(node: &BoxNode) -> bool {
    node.style.contains("display:none") || (node.described.hidden && !node.described.decoration)
}

/// Names each control nothing named, of a role a browser does not name by what is inside it, by the text drawn inside it: the name every other target gives it. ARIA takes the content of a combobox, a slider, a spin button or a splitter as its value, so a select showing "Small" was nameless in the document and called "Small" by a desktop reader.
///
/// A field is left as it is: what it draws is what was typed into it, which the element it is typed through carries as its value, and a name made of it would read the value twice and stand in for the name the app never gave.
fn name_by_drawn_text(nodes: &mut [Node]) {
    for node in nodes.iter_mut().filter_map(Node::as_box_mut) {
        if node.described.control
            && node.described.label.is_none()
            && !node.role.is_named_by_its_content()
            && !node.role.draws_what_was_typed()
            && !is_out_of_sight(node)
        {
            let mut name = String::new();
            drawn_text(node, &mut name);
            if !name.is_empty() {
                node.described.label = Some(name);
            }
        }
        if let Content::Children { children, .. } = &mut node.content {
            name_by_drawn_text(children);
        }
    }
}

/// Says the name of each box read in place of what it draws ([`Role::name_replaces_content`]) as text inside it, its first child, and takes the words it draws outside its controls away from readers, as the desktop reader skips them. An `aria-label` on a `group` is announced beside the content it names, or not at all in a reader's browse mode. The box keeps the role it has without a name; the controls inside it keep theirs, and their names.
///
/// Inner boxes go first, so a box read as its name inside another one still says it.
fn speak_names_in_place(nodes: &mut [Node]) {
    for node in nodes.iter_mut().filter_map(Node::as_box_mut) {
        if let Content::Children { children, .. } = &mut node.content {
            speak_names_in_place(children);
        }
        if says_its_name_inside(node) {
            node.spoken = node.described.label.take();
            continue;
        }
        if !reads_as_its_name(node) {
            continue;
        }
        node.spoken = node.described.label.take();
        node.described.role = aria_role(&node.role);
        let surface = node.key.surface;
        mute(node, surface);
    }
}

/// Whether `node` is a named live region that holds nothing, whose name is then the text a reader is told as it changes: a reader announces what changes in a region's text and not in its `aria-label`.
fn says_its_name_inside(node: &BoxNode) -> bool {
    node.role.live().is_some()
        && node.described.label.is_some()
        && matches!(&node.content, Content::Children { children, pieces } if children.is_empty() && pieces.is_empty())
}

fn reads_as_its_name(node: &BoxNode) -> bool {
    matches!(node.tag, "div" | "kbd")
        && node.described.label.is_some()
        && node.role.name_replaces_content()
        && draws_words(node, node.key.surface)
}

/// Whether `text` is words a reader can be told to skip. A link inside it is a stop a reader reaches like a control, so its paragraph stays to be read around it.
fn is_mutable(text: &str, runs: Option<&[Run]>) -> bool {
    !text.trim().is_empty() && !runs.is_some_and(links)
}

fn links(runs: &[Run]) -> bool {
    runs.iter().any(|run| run.link.is_some())
}

/// Whether `node`, a box of the surface `surface`, draws words outside every control that a reader can be told to skip and is not yet.
fn draws_words(node: &BoxNode, surface: Option<SurfaceKey>) -> bool {
    if node.key.surface != surface || is_stop(node) || is_out_of_sight(node) {
        return false;
    }
    match &node.content {
        Content::Text { text, runs, muted } => !muted && is_mutable(text, runs.as_deref()),
        Content::Drawing(_) => false,
        Content::Children { children, pieces } => {
            pieces
                .iter()
                .any(|piece| !piece.muted && is_mutable(&piece.text, piece.runs.as_deref()))
                || children.iter().any(|child| match child {
                    Node::Box(child) | Node::Held(Held { node: child, .. }) => {
                        draws_words(child, surface)
                    }
                    Node::Words(words) => {
                        !words.muted && is_mutable(&words.text, Some(&words.runs))
                    }
                    Node::Paint(_) => false,
                })
        }
    }
}

/// Whether a reader finds something in `node` besides words: a control, a stop of the keyboard, a name, a place in a set, a link, or a surface of its own.
fn holds_more_than_words(node: &BoxNode, surface: Option<SurfaceKey>) -> bool {
    if node.key.surface != surface {
        return true;
    }
    if is_out_of_sight(node) {
        return false;
    }
    let described = &node.described;
    if is_stop(node)
        || described.label.is_some()
        || described.position.is_some()
        || described.link.is_some()
        || node.spoken.is_some()
    {
        return true;
    }
    match &node.content {
        Content::Text { runs, .. } => runs.as_deref().is_some_and(links),
        Content::Drawing(_) => false,
        Content::Children { children, pieces } => {
            pieces
                .iter()
                .any(|piece| piece.runs.as_deref().is_some_and(links))
                || children.iter().any(|child| match child {
                    Node::Box(child) | Node::Held(Held { node: child, .. }) => {
                        holds_more_than_words(child, surface)
                    }
                    Node::Words(words) => links(&words.runs),
                    Node::Paint(_) => false,
                })
        }
    }
}

/// Whether a reader lands on `node` as a stop of its own, a control or a scroll area the keyboard reaches, which keeps what it holds as it would anywhere else: the desktop reads every stop a control.
fn is_stop(node: &BoxNode) -> bool {
    node.described.control || node.described.focusable.is_some()
}

/// Takes the words `node` draws outside its controls away from readers: a box that holds nothing else is hidden whole, and one that holds more stays, its own words skipped.
fn mute(node: &mut BoxNode, surface: Option<SurfaceKey>) {
    match &mut node.content {
        Content::Text { text, runs, muted } => *muted = is_mutable(text, runs.as_deref()),
        Content::Drawing(_) => {}
        Content::Children { children, pieces } => {
            for piece in pieces.iter_mut() {
                piece.muted = is_mutable(&piece.text, piece.runs.as_deref());
            }
            for child in children.iter_mut() {
                let child = match child {
                    Node::Box(child) | Node::Held(Held { node: child, .. }) => child,
                    Node::Words(words) => {
                        words.muted = is_mutable(&words.text, Some(&words.runs));
                        continue;
                    }
                    Node::Paint(_) => continue,
                };
                if !draws_words(child, surface) {
                    continue;
                }
                match holds_more_than_words(child, surface) {
                    true => mute(child, surface),
                    false => child.described.hidden = true,
                }
            }
        }
    }
}

/// The text drawn in `node` and the boxes inside it, in the order it was drawn, each piece trimmed and joined by a space as a reader's name is.
fn drawn_text(node: &BoxNode, name: &mut String) {
    if is_out_of_sight(node) {
        return;
    }
    match &node.content {
        Content::Text { text, .. } => add_word(name, text),
        Content::Drawing(_) => {}
        Content::Children { children, pieces } => {
            for child in children {
                match child {
                    Node::Box(child) | Node::Held(Held { node: child, .. }) => {
                        drawn_text(child, name)
                    }
                    Node::Paint(paint) => add_word(name, &paint.text),
                    Node::Words(words) => add_word(name, &words.text),
                }
            }
            for piece in pieces {
                add_word(name, &piece.text);
            }
        }
    }
}

fn add_word(name: &mut String, text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    if !name.is_empty() {
        name.push(' ');
    }
    name.push_str(text);
}

/// The padding that makes a box's content box the rect its own text was drawn in, or `None` where that is the whole box. A text leaf is stretched across its row and centers its lines in what it is given, and a field sets its line in from its edges; written as the element's own text and nothing more, the line went to the top corner of the element.
fn padding_around(drawn: Rect, box_rect: Rect) -> Option<String> {
    let edges = [
        drawn.y,
        box_rect.width - drawn.x - drawn.width,
        box_rect.height - drawn.y - drawn.height,
        drawn.x,
    ]
    .map(|edge| edge.max(0.0));
    edges
        .iter()
        .any(|edge| *edge >= 0.01)
        .then(|| edges.map(paint::px).join(" "))
}

/// A piece as the positioned element that stands for it.
fn piece(painted: Painted) -> PaintNode {
    let (rect, css, text, runs) = match painted {
        Painted::Rect { rect, style } => (rect, style, String::new(), None),
        Painted::Text {
            rect,
            style,
            text,
            runs,
            ..
        } => (rect, style, text, runs),
    };
    let mut style = String::new();
    paint::declare(&mut style, "position", "absolute");
    paint::declare(&mut style, "left", &paint::px(rect.x));
    paint::declare(&mut style, "top", &paint::px(rect.y));
    paint::declare(&mut style, "width", &paint::px(rect.width.max(0.0)));
    paint::declare(&mut style, "height", &paint::px(rect.height.max(0.0)));
    style.push_str(UNSELECTABLE);
    style.push_str(&css);
    PaintNode {
        style,
        text,
        runs,
        muted: false,
    }
}

/// Says what the box is, in whatever way the element it became does not already say it.
///
/// A `<nav>` needs no `role="navigation"` — it *is* one, and duplicating it is noise a reader has to step over. Only the roles with no element of their own carry the attribute.
fn describe(element: &Element, role: &Role, tag: &'static str, links: SurfaceLinks) -> Described {
    let semantics = &element.semantics;
    let label = semantics.label.as_deref();
    let picture = tag == "img";
    let decoration = !semantics.hidden && is_decoration(role, label.is_some(), picture);
    let hidden = semantics.hidden || decoration;
    // An `<a>` without an `href` is no link, which is what a disabled one has to be.
    let link = role.link().filter(|_| !semantics.disabled);
    let destination = link.and_then(|link| link.destination.as_ref());
    Described {
        role: element_role(role, tag, label.is_some()),
        label: label.map(str::to_string),
        description: semantics.description.as_deref().map(str::to_string),
        link: destination.map(platform_core::address_of),
        external: matches!(destination, Some(Destination::External(_))),
        opens_beside: matches!(destination, Some(Destination::External(uri)) if uri.is_web()),
        caught: destination.is_some() && links == SurfaceLinks::Caught,
        owns_context_menu: element.owns_context_menu,
        selecting: element.selecting,
        dragged_by_mouse: element.dragged_by_mouse,
        wheel_scrolls_sideways: element.wheel_scrolls_sideways && element.scrolls,
        reaches_further: element.reach.is_some() && element.scrolls && !element.primary_scroll,
        lang: semantics.lang.as_ref().map(ToString::to_string),
        direction: semantics.direction,
        anchor: semantics.page_anchor.as_deref().map(str::to_string),
        hidden,
        decoration,
        inert: false,
        modal: false,
        live: semantics.aria_live(),
        toggled: semantics
            .toggled
            .and_then(|state| Some((role.toggle_kind()?, state))),
        current: semantics
            .current_kind()
            .filter(|_| link.is_some() || role.link().is_none()),
        value: semantics.value.as_ref().and_then(Value::reading),
        value_text: semantics
            .value
            .as_ref()
            .and_then(Value::text)
            .map(str::to_string),
        orientation: semantics.orientation,
        expanded: semantics.expanded,
        checked: semantics.checked.filter(|_| role.checks_apart()),
        has_popup: semantics.has_popup,
        keyboard_shortcut: semantics.keyboard_shortcut.as_deref().map(str::to_string),
        role_description: semantics.role_description.as_deref().map(str::to_string),
        position: semantics
            .position
            .and_then(|position| Some((role.positioning()?, position))),
        row_count: None,
        sort: semantics.sort,
        multiselectable: semantics.multiselectable,
        descendant_box: semantics.active_descendant,
        active_descendant: None,
        is_active_descendant: false,
        controls_box: semantics.controls,
        described_box: semantics.described_by,
        controls: None,
        is_controlled: false,
        names_controlled: role.names_what_it_controls(semantics.has_popup),
        labeled_by: None,
        is_labeling: false,
        disabled: semantics.disabled,
        invalid: semantics.invalid,
        required: semantics.required,
        readonly: semantics.readonly,
        busy: semantics.busy,
        focused: semantics.focused,
        focused_run: element.links.and_then(|links| links.focused),
        control: role.is_control(),
        focusable: semantics.focusable,
        picture,
        button: tag == "button",
    }
    .kept_to(role)
}

/// What a node of an accessibility snapshot is, as the attributes that say so, for an element that stands in for the node rather than draws it: the words [`describe`] gives a box of the same role and state.
///
/// Its name is the element's `aria-label`, except on static text and on a live region that `holds` no other node, whose name is the text the element holds ([`text_of_access_node`]). What points at another node points at the `id` that node's element takes once it is pointed at; whether a node is pointed at, and how many rows a grid has, the caller reads off the rest of the snapshot.
pub(crate) fn describe_access_node(node: &AccessNode, holds: bool) -> Described {
    let tag = tag_of(&node.role);
    let label = Some(node.name.as_str())
        .filter(|name| !name.is_empty() && !says_its_name_as_text(node, holds));
    let link = node.role.link().filter(|_| node.enabled);
    let pointed_at = |id: AccessId| format!("{BOX_ID_PREFIX}{}", BoxKey::from(id.to_bits()));
    let decoration = is_decoration(&node.role, label.is_some(), false);
    Described {
        role: element_role(&node.role, tag, label.is_some()),
        label: label.map(str::to_string),
        description: node.description.clone(),
        link: link
            .and_then(|link| link.destination.as_ref())
            .map(platform_core::address_of),
        external: false,
        opens_beside: false,
        caught: false,
        owns_context_menu: false,
        selecting: Selecting::default(),
        dragged_by_mouse: false,
        wheel_scrolls_sideways: false,
        reaches_further: false,
        lang: node.lang.as_ref().map(ToString::to_string),
        direction: node.direction,
        anchor: None,
        hidden: decoration,
        decoration,
        inert: false,
        modal: node.modal,
        live: renderer_core::aria_live(&node.role, node.silent),
        toggled: node
            .toggled
            .and_then(|state| Some((node.role.toggle_kind()?, state))),
        current: node
            .current
            .filter(|_| link.is_some() || node.role.link().is_none()),
        value: node.value.as_ref().and_then(Value::reading),
        value_text: node
            .value
            .as_ref()
            .and_then(Value::text)
            .map(str::to_string),
        orientation: node.orientation,
        expanded: node.expanded,
        checked: node.checked.filter(|_| node.role.checks_apart()),
        has_popup: node.has_popup,
        keyboard_shortcut: node.keyboard_shortcut.clone(),
        role_description: node.role_description.clone(),
        position: node
            .position
            .and_then(|position| Some((node.role.positioning()?, position))),
        row_count: None,
        sort: node.sort,
        multiselectable: node.multiselectable,
        descendant_box: None,
        active_descendant: node.active_descendant.map(pointed_at),
        is_active_descendant: false,
        controls_box: None,
        described_box: None,
        controls: node.controls.map(pointed_at),
        is_controlled: false,
        names_controlled: node.role.names_what_it_controls(node.has_popup),
        labeled_by: None,
        is_labeling: false,
        disabled: !node.enabled,
        invalid: node.invalid,
        required: node.required,
        readonly: node.readonly,
        busy: node.busy,
        focused: node.focused,
        focused_run: None,
        control: node.id.is_some(),
        focusable: None,
        picture: false,
        button: tag == "button",
    }
    .kept_to(&node.role)
}

/// The words an element standing for a node holds as its own text rather than in an attribute: static text is named by what it says, and a field or a select is read by the text inside it as its value, as a document reads one.
pub(crate) fn text_of_access_node(node: &AccessNode, holds: bool) -> Option<&str> {
    match says_its_name_as_text(node, holds) {
        true => Some(node.name.as_str()),
        false => node
            .value
            .as_ref()
            .and_then(Value::text)
            .filter(|_| !node.role.is_range()),
    }
    .filter(|text| !text.is_empty())
}

/// Whether `node`, which `holds` other nodes or not, says its name as the text its element holds: static text, and a live region that holds nothing else, since a reader announces what changes in a region's text and not in its `aria-label`.
fn says_its_name_as_text(node: &AccessNode, holds: bool) -> bool {
    names_with_its_text(&node.role) || (node.role.live().is_some() && !holds)
}

/// Whether a node of this role is static text: a reader drops an `aria-label` on an element with no role, and one given a role to carry it would announce that role.
fn names_with_its_text(role: &Role) -> bool {
    matches!(role, Role::Label | Role::KeyboardInput)
}

/// The `role` an element of `tag` carries for a box of `role`: only where the tag does not already say it.
fn element_role(role: &Role, tag: &'static str, named: bool) -> Option<&'static str> {
    match (tag == "div" || tag == "svg")
        .then(|| aria_role(role))
        .flatten()
    {
        // A plain `div` may not carry a name, and a browser drops one it does; `group` is the generic role a name is allowed on.
        None if tag == "div" && named => Some("group"),
        role => role,
    }
}

/// Whether a box is artwork nobody named, which is decoration: a graphic with no accessible name is noise to read out.
fn is_decoration(role: &Role, named: bool, picture: bool) -> bool {
    *role == Role::Drawing && !named && !picture
}

/// Whether a painted rect is the box it was painted in, in either of the two ways a widget can say so: a box that draws its own frame knows where it is, and a leaf that draws inside itself starts at its corner.
fn is_own_box(rect: Rect, box_rect: Rect) -> bool {
    is_where_laid_out(rect, box_rect)
        || is_where_laid_out(rect, Rect::new(0.0, 0.0, box_rect.width, box_rect.height))
}

/// Whether a painted rect is the box's frame drawn where layout put the box on the surface.
fn is_where_laid_out(rect: Rect, box_rect: Rect) -> bool {
    let same = |a: f32, b: f32| (a - b).abs() < 0.01;
    same(rect.x, box_rect.x)
        && same(rect.y, box_rect.y)
        && same(rect.width, box_rect.width)
        && same(rect.height, box_rect.height)
}

/// Whether the matrix or clip that `rest` follows is the box's own transform or cut, around a frame the box draws where it is on the surface, or around the boxes inside it, which are placed on the surface too: either puts them on the surface. One opened inside a leaf's artwork is in the leaf's own coordinates, like the artwork.
fn opens_onto_own_frame(rest: &[DrawCommand], box_rect: Rect) -> bool {
    rest.iter()
        .find(|command| {
            !matches!(
                command,
                DrawCommand::PushMatrix { .. }
                    | DrawCommand::PushClip { .. }
                    | DrawCommand::PushLayer { .. }
            )
        })
        .is_some_and(|command| match command {
            DrawCommand::Rect { rect, .. } => is_where_laid_out(*rect, box_rect),
            DrawCommand::PushElement { .. } => true,
            _ => false,
        })
}

/// Declares the CSS that blurs what is behind the element by `radius`.
fn blur_backdrop(radius: f32, css: &mut String) {
    let filter = paint::backdrop_filter(radius);
    paint::declare(css, "-webkit-backdrop-filter", &filter);
    paint::declare(css, "backdrop-filter", &filter);
}

/// What `pointer-events` says of a box that does `pointer` with the pointer inside one that does `around`, or `None` where it inherits what it needs.
fn pointer_events(pointer: PointerReach, around: PointerReach) -> Option<&'static str> {
    let is_found = |reach| matches!(reach, PointerReach::Inherited | PointerReach::Taken);
    match (is_found(around), is_found(pointer)) {
        (true, false) => Some("none"),
        (false, true) => Some("auto"),
        _ => None,
    }
}

/// Declares `moved`, a matrix on the surface or in whatever coordinates `rect` is in, as the CSS transform of what is placed at `rect`.
fn moved_with(moved: Option<Transform>, rect: Rect, css: &mut String) {
    let Some(matrix) = moved else {
        return;
    };
    paint::declare(css, "transform-origin", "0 0");
    paint::declare(css, "transform", &paint::matrix(matrix, rect.x, rect.y));
}

/// A frame uneven on its sides, laid over the box drawn at `rect` as a piece of its own: see [`paint::own_box_style`].
fn frame_over(css: String, rect: Rect) -> Painted {
    Painted::Rect {
        rect: Rect::new(0.0, 0.0, rect.width, rect.height),
        style: format!("pointer-events:none;{css}"),
    }
}

/// What one command adds to the picture an element is drawing; `rest` is what the frame draws after it.
///
/// A box inside a drawing is drawn in its own coordinates, but a box that draws its own frame draws it where layout put it on the surface, and its transform and cut with it, as it does outside a drawing. Written as they came, a box scaled from its start was scaled about a point as far down as the box is on the page.
fn draw(
    drawing: &mut Drawing,
    command: &DrawCommand,
    rest: &[DrawCommand],
    surface: &mut dyn Surface,
) {
    let box_rect = drawing.innermost_box();
    match command {
        DrawCommand::Rect { rect, style } if is_where_laid_out(*rect, box_rect) => {
            drawing.rect_on_surface(*rect, style)
        }
        DrawCommand::Rect { rect, style } => drawing.rect(*rect, style),
        DrawCommand::Text {
            text, rect, style, ..
        } if drawing.in_mask() => {
            let baseline = surface.baseline(style);
            drawing.mask_text(text, *rect, style, baseline, surface.root_font_size())
        }
        DrawCommand::Text {
            text, rect, style, ..
        } => drawing.text(text, *rect, style, surface.root_font_size()),
        DrawCommand::Path { data, style } => drawing.path(data, style),
        DrawCommand::Line { p1, p2, style } => drawing.line(*p1, *p2, style),
        DrawCommand::Image {
            data,
            rect,
            raster,
            fill,
        } => {
            let href = surface.image_href(data);
            drawing.image(
                href.as_deref(),
                (data.width(), data.height()),
                *rect,
                *raster,
                *fill,
            );
        }
        DrawCommand::PushClip { rect, radius } if opens_onto_own_frame(rest, box_rect) => {
            drawing.open_clip_on_surface(*rect, *radius)
        }
        DrawCommand::PushClip { rect, radius } => drawing.open_clip(*rect, *radius),
        DrawCommand::PushMatrix { transform } if opens_onto_own_frame(rest, box_rect) => {
            drawing.open_matrix_on_surface(*transform)
        }
        DrawCommand::PushMatrix { transform } => drawing.open_matrix(*transform),
        DrawCommand::PushLayer {
            opacity,
            blend,
            mask,
            ..
        } => drawing.open_layer(*opacity, *blend, *mask),
        DrawCommand::PopClip | DrawCommand::PopMatrix | DrawCommand::PopLayer => {
            drawing.close_group()
        }
        DrawCommand::PushElement { element } => drawing.open_box(element.rect),
        DrawCommand::PopElement => drawing.close_group(),
        DrawCommand::PushSurface { .. } | DrawCommand::PopSurface => {}
    }
}

/// The element a role *is*.
///
/// A `div` is not a role that failed: it is one the document has no element for, and [`aria_role`] then says in an attribute what the tag could not. Preferring the element where there is one is not decoration — an element carries the meaning to a reader, to a search index and to a stylesheet, where an attribute reaches only the first.
pub(crate) fn tag_of(role: &Role) -> &'static str {
    match role {
        Role::Banner => "header",
        Role::Navigation => "nav",
        Role::Main => "main",
        Role::Complementary => "aside",
        Role::ContentInfo => "footer",
        Role::Article => "article",
        Role::Section => "section",
        Role::Form => "form",
        Role::Search => "search",
        Role::Button => "button",
        Role::Link(_) => "a",
        Role::Drawing => "svg",
        Role::KeyboardInput => "kbd",
        Role::Heading(level) => match level {
            HeadingLevel::One => "h1",
            HeadingLevel::Two => "h2",
            HeadingLevel::Three => "h3",
            HeadingLevel::Four => "h4",
            HeadingLevel::Five => "h5",
            HeadingLevel::Six => "h6",
        },
        _ => "div",
    }
}

fn aria_current(current: CurrentKind) -> &'static str {
    match current {
        CurrentKind::Page => "page",
        CurrentKind::Location => "location",
        CurrentKind::Item => "true",
    }
}

/// The `role` attribute a box needs because the element it became does not carry its meaning.
///
/// `None` where the role *is* the element, and where there is nothing worth announcing: a plain group is a `div`, and `role="group"` on every box in the tree is a reader reading out the scaffolding.
pub(crate) fn aria_role(role: &Role) -> Option<&'static str> {
    match role {
        Role::Group => None,
        // `namedgroup` is no ARIA role: a set of controls under one name is what ARIA calls a `group`.
        Role::NamedGroup => Some("group"),
        // A splitter is the separator a person moves: ARIA has one role for both, focusable and carrying a value when it is moved.
        Role::Splitter => Some("separator"),
        // A picture with a name; without one it is hidden instead, which `describe` decides.
        Role::Drawing => Some("img"),
        // A scroll area is a region a reader can be told about, but `scrollarea` is not an ARIA role and a browser would ignore it.
        Role::ScrollArea => None,
        // `<kbd>` says it, and ARIA has no role for keyboard input.
        Role::KeyboardInput => None,
        // Static text is the element's own text, which needs no role, and ARIA has none called `label`.
        Role::Label => None,
        // `ul` and `li` are a pair with a content model and nothing here can promise an author marked both. The ARIA roles are announced the same and are valid anywhere.
        Role::List => Some("list"),
        Role::ListItem => Some("listitem"),
        other => Some(other.as_str()),
    }
}

#[cfg(test)]
#[path = "document.test.rs"]
mod tests;
