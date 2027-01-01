//! Bringing the live document in line with the one a frame describes.
//!
//! What the document should be is worked out in `document.rs`, the same way a prerendered page is; this half only knows how to get there from what the last frame left. The reconcile is keyed by [`ElementId`](renderer_core::ElementId), which is the layout node the widget was built with, beside the surface that numbered it: it lives as long as the widget, so a box that only moved is *moved*, and only a box that is genuinely new is created. Nothing here diffs strings against the DOM — the last style written is kept beside the node, because reading a property back out of the browser is the expensive direction.
//!
//! The one exception is the first frame on a host that was served a prerendered page: there the elements already exist, and are taken over rather than built (`adopt.rs`), which means reading each one once.

use std::rc::Rc;

use geometry_core::{Rect, Size};
use platform_core::consumed_keys::{CONSUMED_KEYS_ATTRIBUTE, FOCUS_BOX_ATTRIBUTE};
use renderer_core::{Color, DrawCommand, ImageData, Role, TextStyle, Utterance};
use rustc_hash::FxHashMap;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use crate::box_key::BoxKey;
use crate::document::{
    self, AUDIT_ATTRIBUTE, BoxNode, Content, Described, HELD_ATTRIBUTE, HOST_ATTRIBUTE, Held,
    ID_ATTRIBUTE, Node, PaintNode, RESET, RESET_ID, SPOKEN_ATTRIBUTE, Surface, Words,
};
use crate::inline::{Said, Shown};
use crate::paint;
use crate::wheel::WheelListener;

const SVG_NS: &str = "http://www.w3.org/2000/svg";

/// Where a box was told to be, beside where the browser put it.
///
/// Written only when the page asks for it, because the whole claim of this backend is that the two agree — and a claim nothing checks is a claim that quietly stops being true. Off by default: it is an attribute written per box per frame, which is exactly the cost this reconcile exists to avoid.
const AUDIT_QUERY: &str = "telar-audit";
/// The same request made of the host element, for a page that does not own its query string — and for the test that compares the two rects, which runs at whatever URL its harness serves it from.
const AUDIT_OPT_IN: &str = "data-telar-audit";

fn audit_requested(host: &web_sys::HtmlElement) -> bool {
    if host.has_attribute(AUDIT_OPT_IN) {
        return true;
    }
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|search| search.contains(AUDIT_QUERY))
}

fn install_reset(document: &web_sys::Document) {
    if document.get_element_by_id(RESET_ID).is_some() {
        return;
    }
    let Some(head) = document.head() else {
        return;
    };
    let Ok(style) = document.create_element("style") else {
        return;
    };
    let _ = style.set_attribute("id", RESET_ID);
    style.set_text_content(Some(RESET));
    let _ = head.append_child(style.as_ref());
}

/// One element the document is currently showing.
struct Live {
    node: web_sys::Element,
    /// The tag it was created with. A box whose role changes needs a different element, not a new attribute.
    tag: &'static str,
    /// What was last written to its `style` attribute, so an unchanged frame writes nothing.
    style: String,
    holds: Holds,
    /// The paint this box carries that is not a box, as the children standing in for it.
    pieces: Vec<Piece>,
    /// The paint a nested surface drawn in this box carries at its own level, as the children standing in for it among the surface's roots.
    paint: Vec<Piece>,
    /// The words of a paragraph holding boxes among them, each stretch between two boxes as the inline child standing for it.
    words: Vec<Piece>,
    /// The inline element around this box, while it is set among the words of a paragraph.
    holder: Option<web_sys::Element>,
    /// The child that says the name the box is read by in place of what it holds, while it holds boxes: one holding text writes it with the text.
    spoken: Option<Spoken>,
    /// What was last said about what this box *is*, so an unchanged frame writes no attributes.
    described: Described,
    /// What was last written to a picture's `<img>`.
    shown: Option<crate::picture::Shown>,
    /// Kept alive for a box that scrolls itself: dropping the closure unregisters the listener behind it.
    _scrolls: Option<Closure<dyn FnMut(web_sys::Event)>>,
    /// Kept alive for a box a vertical wheel moves sideways: dropping it takes its wheel listener off.
    sideways: Option<WheelListener>,
    /// Kept alive for a box of a layer over the page, whose wheel never reaches the page behind it.
    kept_inside: Option<WheelListener>,
    /// Where the box was last asked to glide to, while the app still asks: asked again every frame until the box reports where it went, and started again each time, a smooth scroll would start over from where it stands every frame.
    gliding_to: Option<(f32, f32)>,
    /// Taken over from the served page and not yet brought in line with a frame, so what it says is read off the element instead of assumed.
    adopted: bool,
    served_pieces: std::collections::VecDeque<web_sys::Element>,
    /// The served spans of a paragraph's words between the boxes set among them, taken over in the order the frame says them.
    served_words: std::collections::VecDeque<web_sys::Element>,
}

impl Live {
    /// Lets go of the children that stood for what the element held, once it holds something else in their place.
    fn forget_children(&mut self) {
        self.pieces.clear();
        self.paint.clear();
        self.words.clear();
        self.spoken = None;
    }
}

/// Writes an attribute, or takes it off where there is nothing to say. Removing matters as much as setting: a box that stops being a link keeps sending the reader somewhere until the `href` goes.
pub(crate) fn set_or_clear(node: &web_sys::Element, name: &str, value: Option<&str>) {
    match value {
        Some(value) => {
            let _ = node.set_attribute(name, value);
        }
        None => {
            let _ = node.remove_attribute(name);
        }
    }
}

struct Spoken {
    node: web_sys::Element,
    text: String,
    utterance: Option<Utterance>,
}

/// What an element was last told to hold.
enum Holds {
    /// Nothing yet: a new element is empty, and a served one holds what it was served with.
    Unread,
    Text(Shown),
    /// The markup of a drawing.
    Drawing(String),
    Children,
}

/// One thing an element paints inside itself that the browser has to place rather than lay out.
struct Piece {
    node: web_sys::Element,
    style: String,
    /// What it was last told to say, or `None` for one that has to be read first.
    shown: Option<Shown>,
    muted: bool,
}

impl Piece {
    fn created(node: web_sys::Element) -> Self {
        Self {
            node,
            style: String::new(),
            shown: None,
            muted: false,
        }
    }

    fn adopted(node: web_sys::Element) -> Self {
        Self {
            style: node.get_attribute("style").unwrap_or_default(),
            muted: node.get_attribute("aria-hidden").as_deref() == Some("true"),
            node,
            shown: None,
        }
    }

    /// Brings the piece's content in line with `text`, or with `runs` when it has spans, as the text of box `owner`.
    fn show(
        &mut self,
        document: &web_sys::Document,
        text: &str,
        runs: Option<&[crate::runs::Run]>,
        owner: BoxKey,
    ) {
        let said = Said::plain(text, runs);
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.as_said() == said)
        {
            return;
        }
        crate::inline::bring(document, &self.node, self.shown.as_ref(), said, owner);
        self.shown = Some(said.into());
    }
}

/// Turns one frame's command list into the document, reusing the elements the last frame left in place.
pub struct Reconciler {
    document: web_sys::Document,
    host: web_sys::HtmlElement,
    live: FxHashMap<BoxKey, Live>,
    /// Boxes seen this frame, so what is missing can be removed at the end.
    seen: Vec<BoxKey>,
    /// Whether each box also carries the rect layout computed for it, for a test that compares the two.
    audit: bool,
    /// The surface background last written to the host, so an unchanged frame writes nothing.
    background: String,
    /// The boxes standing in for paint the frame carries at its top level, in the order it was drawn.
    root_paint: Vec<Piece>,
    /// Where this frame asks boxes to be scrolled, written once everything is in the document.
    scrolls: Vec<AskedScroll>,
    /// Whether a box claimed the keyboard this frame, so a frame where none did can put it back.
    claimed_focus: bool,
    /// The one editable element the browser will type into, parked over whichever field holds the keyboard.
    entry: Option<crate::entry::TextEntry>,
    /// The field that holds the keyboard this frame, measured once everything is in the document.
    entry_target: Option<EntryTarget>,
    /// The box that holds the keyboard this frame, when it is not a field; focused once it is in the document.
    focus_target: Option<FocusTarget>,
    _follows_focus: Option<FocusFollower>,
    _follows_links: Option<crate::links::LinkFollower>,
    _keeps_menus: Option<crate::menus::MenuKeeper>,
    _keeps_drags: Option<crate::drags::DragKeeper>,
    _keeps_submissions: Option<crate::submissions::SubmissionKeeper>,
    _follows_selection: Option<crate::selected::SelectionFollower>,
    /// The size the next frame is laid out at, in CSS pixels.
    size: Option<Size>,
    /// The document's own scroll, while a box that is the surface's primary scroll holds it.
    document_scroll: Option<crate::document_scroll::DocumentScroll>,
    /// What the page was served with inside the host before the app ran, until the first frame has taken it over.
    served: Option<crate::adopt::Served>,
}

/// A box this frame asks to be scrolled.
struct AskedScroll {
    key: BoxKey,
    element: web_sys::Element,
    primary: bool,
    to: renderer_core::ScrollTo,
}

/// The field that holds the keyboard this frame, what it shows and where its caret is in its own box.
struct EntryTarget {
    element: web_sys::Element,
    multiline: bool,
    editing: Option<renderer_core::Editing>,
}

/// `caret`, in the coordinates of the field `element` the browser placed at `placed`, where it is on the host: scaled by whatever transform the box is drawn under, so a field inside a zoomed frame still has its caret where it is drawn. The box's own size is no measure of that, since a field's content is placed in it rather than sizing it.
fn caret_on(element: &web_sys::Element, placed: Rect, caret: Rect) -> Rect {
    let (sx, sy) = element
        .dyn_ref::<web_sys::HtmlElement>()
        .map_or((1.0, 1.0), |element| {
            let scale = |shown: f32, laid: i32| match laid {
                0 => 1.0,
                laid => shown / laid as f32,
            };
            (
                scale(placed.width, element.offset_width()),
                scale(placed.height, element.offset_height()),
            )
        });
    Rect::new(
        placed.x + caret.x * sx,
        placed.y + caret.y * sy,
        caret.width * sx,
        caret.height * sy,
    )
}

/// The live document, as the walk asks it things.
struct LiveSurface<'a> {
    size: Option<Size>,
    host: &'a web_sys::HtmlElement,
    document_scroll: &'a mut Option<crate::document_scroll::DocumentScroll>,
    /// Where the surface's origin is in the viewport this frame, read once and only when something is placed against it.
    origin: Option<(f32, f32)>,
    /// The root element's font size this frame, read once and only when a text is written.
    root_font_size: Option<f32>,
}

impl Surface for LiveSurface<'_> {
    fn size(&mut self) -> Option<Size> {
        self.size
    }

    fn hold_document_scroll(&mut self, id: renderer_core::ElementId) {
        match self.document_scroll.as_ref() {
            Some(held) => held.follow(id),
            None => {
                *self.document_scroll =
                    Some(crate::document_scroll::DocumentScroll::hold(self.host, id));
            }
        }
    }

    fn fixed_origin(&mut self) -> Option<(f32, f32)> {
        let held = self.document_scroll.as_ref()?;
        Some(*self.origin.get_or_insert_with(|| held.surface_origin()))
    }

    fn host_origin(&mut self) -> (f32, f32) {
        let rect = self.host.get_bounding_client_rect();
        (rect.left() as f32, rect.top() as f32)
    }

    fn viewport(&mut self) -> Option<Size> {
        let root = self.host.owner_document()?.document_element()?;
        Some(Size::new(
            root.client_width() as f32,
            root.client_height() as f32,
        ))
    }

    fn image_href(&mut self, data: &ImageData) -> Option<Rc<str>> {
        crate::bitmap::href(data)
    }

    fn baseline(&mut self, style: &TextStyle) -> f32 {
        crate::metrics::baseline(style)
    }

    fn root_font_size(&mut self) -> f32 {
        *self
            .root_font_size
            .get_or_insert_with(|| root_font_size(self.host))
    }

    fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
        crate::metrics::width_of(text, style)
    }
}

/// The computed font size of the document's root element, or the browser's default where it cannot be read.
fn root_font_size(host: &web_sys::HtmlElement) -> f32 {
    let root = host
        .owner_document()
        .and_then(|document| document.document_element());
    let computed =
        root.and_then(|root| web_sys::window()?.get_computed_style(&root).ok().flatten());
    computed
        .and_then(|style| style.get_property_value("font-size").ok())
        .and_then(|size| size.strip_suffix("px")?.parse::<f32>().ok())
        .filter(|size| size.is_finite() && *size > 0.0)
        .unwrap_or(crate::document::DEFAULT_ROOT_FONT_SIZE)
}

impl Reconciler {
    pub fn new(host: web_sys::HtmlElement) -> Result<Self, String> {
        // Layout roots are placed in it absolutely, so it has to be what they are placed relative to.
        set_host_property(&host, "position", "relative");
        set_host_property(&host, "anchor-name", document::HOST_ANCHOR);
        let document = host
            .owner_document()
            .ok_or_else(|| "the host element is not in a document".to_string())?;
        crate::adopt::patch_attribute(&host, HOST_ATTRIBUTE, Some(""));
        install_reset(&document);
        let served = Some(crate::adopt::Served::index(&host));
        let entry = crate::entry::TextEntry::new(&document, &host);
        let follows_focus = follow_focus(&host);
        Ok(Self {
            _follows_focus: follows_focus,
            _follows_links: crate::links::follow_links(&host),
            _keeps_menus: crate::menus::keep_menus(&host),
            _keeps_drags: crate::drags::keep_drags(&host),
            _keeps_submissions: crate::submissions::keep_submissions(&host),
            _follows_selection: crate::selected::follow_selection(&host),
            size: None,
            document_scroll: None,
            served,
            audit: audit_requested(&host),
            background: String::new(),
            root_paint: Vec::new(),
            scrolls: Vec::new(),
            claimed_focus: false,
            entry,
            entry_target: None,
            focus_target: None,
            document,
            host,
            live: FxHashMap::default(),
            seen: Vec::new(),
        })
    }

    pub fn resize(&mut self, size: Size) {
        self.size = Some(size);
    }

    pub fn frame(&mut self, commands: &[DrawCommand], clear: Option<Color>) {
        let frame = document::describe_frame(
            commands,
            clear,
            &mut LiveSurface {
                size: self.size,
                host: &self.host,
                document_scroll: &mut self.document_scroll,
                origin: None,
                root_font_size: None,
            },
            self.audit,
        );
        self.paint_host(frame.background);
        if frame.isolate_host {
            set_host_property(&self.host, "isolation", "isolate");
        }
        self.seen.clear();

        let host: web_sys::Node = self.host.clone().into();
        let mut root_painted = 0usize;
        let mut wanted: Vec<web_sys::Node> = Vec::with_capacity(frame.children.len() + 1);
        for child in &frame.children {
            let node = match child {
                Node::Box(node) => Some(self.apply(node, &host)),
                Node::Paint(paint) => self.paint_at_root(root_painted, paint).inspect(|_| {
                    root_painted += 1;
                }),
                Node::Words(_) | Node::Held(_) => None,
            };
            wanted.extend(node.map(web_sys::Node::from));
        }
        self.root_paint.truncate(root_painted);
        if let Some(entry) = self.entry.as_ref() {
            wanted.push(entry.node().clone());
        }
        crate::order::arrange(&host, &wanted, |_| {});
        let adopting = self.served.take().is_some();
        if adopting {
            crate::readers::leave_readers_rules();
        }
        self.retire();
        if frame.primary.is_none() {
            self.document_scroll = None;
        }
        if let Some(held) = self.document_scroll.as_ref() {
            held.arrive_within(frame.arrival_margin);
        }
        self.scroll_as_asked();
        if let Some(held) = self.document_scroll.as_ref() {
            held.keep_arrival();
        }
        self.keep_the_keyboard();
        if adopting {
            self.follow_served_focus();
        }
    }

    /// Run once everything is in the document: a browser clamps a scroll to the content as it is when the scroll is written, so one written while a box, or what it holds, is still detached is lost.
    fn scroll_as_asked(&mut self) {
        for asked in std::mem::take(&mut self.scrolls) {
            match self.document_scroll.as_ref() {
                Some(held) if asked.primary => held.scroll_as_asked(Some(asked.to)),
                _ => {
                    if let Some(live) = self.live.get_mut(&asked.key) {
                        settle_scroll(&asked.element, asked.to, &mut live.gliding_to);
                    }
                }
            }
        }
    }

    /// Tells the app which box a reader focused on the served page before it ran, so its focus starts where the document's already is.
    fn follow_served_focus(&self) {
        let Some(active) = self.document.active_element() else {
            return;
        };
        if !self.host.contains(Some(active.as_ref())) {
            return;
        }
        if let Some(key) = focus_box_of(&active) {
            post_focused(key);
        }
    }

    /// The surface's own background, as a property of the element the app fills.
    ///
    /// Every other backend is handed this as the color to clear to before anything is drawn. A document has no clear, and nothing else in the frame stands for it: an application states its background once, in `clear_color`, and its root box paints panels and text over a surface it never fills itself. Dropped, that surface was whatever the page happened to be — white, for the generated one — so a dark theme arrived as its own dark panels on a white page, and switching themes recolored everything except the thing behind it.
    ///
    /// Set property by property rather than through the `style` attribute: the host also carries the positioning the reconcile needs and whatever cursor the app last asked for, and writing the attribute whole would take both off.
    ///
    /// The scheme is told from the color, not from the media query, so an application whose theme was picked by hand rather than followed from the system still gets a browser dressed to match it.
    fn paint_host(&mut self, background: Option<Color>) {
        let declared = background.map(paint::color).unwrap_or_default();
        if self.background == declared {
            return;
        }
        match background {
            Some(color) => {
                set_host_property(&self.host, "background-color", &declared);
                set_host_property(&self.host, "color-scheme", paint::scheme_of(color));
            }
            None => {
                let style = self.host.style();
                let _ = style.remove_property("background-color");
                let _ = style.remove_property("color-scheme");
            }
        }
        self.background = declared;
    }

    /// The element standing for the `index`th piece of paint the frame carries at its own level, reused from the frame before when there was one.
    fn paint_at_root(&mut self, index: usize, paint: &PaintNode) -> Option<web_sys::Element> {
        if index == self.root_paint.len() {
            let piece = match self
                .served
                .as_mut()
                .and_then(|served| served.next_root_paint())
            {
                Some(node) => Piece::adopted(node),
                None => Piece::created(self.document.create_element("div").ok()?),
            };
            self.root_paint.push(piece);
        }
        Some(show_paint(
            &self.document,
            &mut self.root_paint[index],
            paint,
        ))
    }

    /// The element standing for the `index`th piece of paint a nested surface drawn in box `owner` carries at its own level, reused from the frame before when there was one. Taken over from the served box first, whose unnamed children stand for this paint before they stand for the box's own pieces.
    fn paint_in(
        &mut self,
        owner: BoxKey,
        index: usize,
        paint: &PaintNode,
    ) -> Option<web_sys::Element> {
        let live = self.live.get_mut(&owner)?;
        if index == live.paint.len() {
            let piece = match live.served_pieces.pop_front() {
                Some(node) => Piece::adopted(node),
                None => Piece::created(self.document.create_element("div").ok()?),
            };
            crate::adopt::patch_attribute(&piece.node, "role", Some("presentation"));
            live.paint.push(piece);
        }
        Some(show_paint(&self.document, &mut live.paint[index], paint))
    }

    /// The inline child of the paragraph `owner` around the box `held` set among its words, both brought in line with it.
    fn held(&mut self, held: &Held, owner: &web_sys::Node) -> Option<web_sys::Element> {
        let key = held.node.key;
        let kept = self.live.get_mut(&key).and_then(|live| live.holder.take());
        let served = self.served.as_ref();
        let holder = kept
            .or_else(|| served.and_then(|served| served.holder_of(key, owner)))
            .or_else(|| self.document.create_element("span").ok())?;
        crate::adopt::patch_attribute(&holder, HELD_ATTRIBUTE, Some(held.beside.attribute()));
        let inside: web_sys::Node = holder.clone().into();
        let node = self.apply(&held.node, &inside);
        crate::order::arrange(&inside, &[node.into()], |_| {});
        if let Some(live) = self.live.get_mut(&key) {
            live.holder = Some(holder.clone());
        }
        Some(holder)
    }

    /// The inline child of box `owner` standing for its `index`th stretch of words between the boxes set among them, brought in line with `words`.
    fn words_in(&mut self, owner: BoxKey, index: usize, words: &Words) -> Option<web_sys::Element> {
        let live = self.live.get_mut(&owner)?;
        if index == live.words.len() {
            live.words.push(match live.served_words.pop_front() {
                Some(node) => Piece::adopted(node),
                None => Piece::created(self.document.create_element("span").ok()?),
            });
        }
        let piece = &mut live.words[index];
        if piece.muted != words.muted {
            set_or_clear(&piece.node, "aria-hidden", words.muted.then_some("true"));
            piece.muted = words.muted;
        }
        piece.show(&self.document, &words.text, Some(&words.runs), owner);
        Some(piece.node.clone())
    }

    /// The child of box `key` that says `name`, the name it is read by in place of the boxes it holds: taken over from the served box, made the first frame it has one, made anew for each new `utterance` of a live region, and removed once it has none.
    fn speak(
        &mut self,
        key: BoxKey,
        name: Option<&str>,
        utterance: Option<Utterance>,
    ) -> Option<web_sys::Element> {
        let live = self.live.get_mut(&key)?;
        let said_anew = live
            .spoken
            .as_ref()
            .is_some_and(|spoken| spoken.utterance != utterance);
        if (name.is_none() || said_anew)
            && let Some(gone) = live.spoken.take()
        {
            gone.node.remove();
        }
        let name = name?;
        if live.spoken.is_none() {
            let served = live
                .node
                .first_element_child()
                .filter(|first| live.adopted && first.has_attribute(SPOKEN_ATTRIBUTE));
            let node = served.or_else(|| spoken_span(&self.document))?;
            live.spoken = Some(Spoken {
                text: node.text_content().unwrap_or_default(),
                node,
                utterance,
            });
        }
        let spoken = live.spoken.as_mut()?;
        if spoken.text != name {
            // Rewritten in its own text node, as a served box's text is, so taking the page over moves no node.
            match spoken.node.first_child().filter(|text| {
                text.node_type() == web_sys::Node::TEXT_NODE && text.next_sibling().is_none()
            }) {
                Some(text) => text.set_node_value(Some(name)),
                None => spoken.node.set_text_content(Some(name)),
            }
            spoken.text = name.to_string();
        }
        Some(spoken.node.clone())
    }

    /// Brings one box's element, and everything inside it, in line with `node`. `parent` is where the box belongs, which a served element has to be in already to be taken over.
    fn apply(&mut self, node: &BoxNode, parent: &web_sys::Node) -> web_sys::Element {
        let element = self.element_for(node.key, node.tag, node.scrolls, parent);
        self.describe(&element, node);
        if let Some((picture, width)) = &node.picture
            && let Some(live) = self.live.get_mut(&node.key)
        {
            crate::picture::show(&element, picture, *width, &mut live.shown);
        }
        let audit = node
            .audit
            .map(|rect| format!("{} {} {} {}", rect.x, rect.y, rect.width, rect.height));
        if audit.is_some() || self.live.get(&node.key).is_some_and(|live| live.adopted) {
            crate::adopt::patch_attribute(&element, AUDIT_ATTRIBUTE, audit.as_deref());
        }
        self.seen.push(node.key);

        let own: web_sys::Node = element.clone().into();
        let mut wanted: Vec<web_sys::Node> = Vec::new();
        if let Content::Children { children, .. } = &node.content {
            if let Some(spoken) = self.speak(node.key, node.spoken.as_deref(), node.utterance) {
                wanted.push(spoken.into());
            }
            let mut painted = 0usize;
            let mut worded = 0usize;
            for child in children {
                let child = match child {
                    Node::Box(child) => Some(self.apply(child, &own)),
                    Node::Paint(paint) => self
                        .paint_in(node.key, painted, paint)
                        .inspect(|_| painted += 1),
                    Node::Words(words) => self
                        .words_in(node.key, worded, words)
                        .inspect(|_| worded += 1),
                    Node::Held(held) => self.held(held, &own),
                };
                wanted.extend(child.map(web_sys::Node::from));
            }
            if let Some(live) = self.live.get_mut(&node.key) {
                live.paint.truncate(painted);
                live.words.truncate(worded);
            }
        }

        let document = self.document.clone();
        let Some(live) = self.live.get_mut(&node.key) else {
            return element;
        };
        let adopted = std::mem::take(&mut live.adopted);
        // Everything the element ended up holding is known now, so the attribute is written once.
        if live.style != node.style {
            let _ = live.node.set_attribute("style", &node.style);
            live.style = node.style.clone();
        }
        match &node.content {
            Content::Drawing(markup) => {
                if !matches!(&live.holds, Holds::Drawing(drawn) if drawn == markup) {
                    match adopted {
                        true => morph_drawing(&document, &live.node, markup),
                        false => live.node.set_inner_html(markup),
                    }
                    live.forget_children();
                    live.holds = Holds::Drawing(markup.clone());
                }
            }
            Content::Text { text, runs, muted } => {
                let said = Said {
                    spoken: node.spoken.as_deref(),
                    text,
                    runs: runs.as_deref(),
                    muted: *muted,
                };
                let was = match &live.holds {
                    Holds::Text(was) => Some(was),
                    Holds::Unread => None,
                    // Read as nothing once emptied: what it held is boxes and shapes, none of which is any part of a text.
                    Holds::Drawing(_) | Holds::Children => {
                        live.node.set_text_content(None);
                        None
                    }
                };
                if was.is_none_or(|was| was.as_said() != said) {
                    crate::inline::bring(&document, &live.node, was, said, node.key);
                    live.forget_children();
                    live.holds = Holds::Text(said.into());
                }
            }
            Content::Children { pieces, .. } => {
                live.holds = Holds::Children;
                fill_pieces(&document, live, node.key, pieces, &mut wanted);
                crate::order::arrange(&own, &wanted, |_| {});
            }
        }
        match node.scroll_to {
            Some(to) => self.scrolls.push(AskedScroll {
                key: node.key,
                element: element.clone(),
                primary: node.primary,
                to,
            }),
            None => live.gliding_to = None,
        }
        element
    }

    /// Keeps the document's focus on the box Telar focused, and the keyboard inside the app.
    ///
    /// Key listeners sit on the host, and an event only reaches them by bubbling *up* to it — so focus that escapes to `<body>` takes the whole keyboard with it, silently. It escapes on its own: an element this reconcile replaces takes its focus down with it, and the browser hands it to the document. Run once everything is in the document, because a detached element can be neither measured nor focused.
    ///
    /// Focus a person moved elsewhere on the page — tabbing past the app's last control, clicking a link beside it — is left where it went: taking it back every frame is a keyboard trap.
    fn keep_the_keyboard(&mut self) {
        let focus_target = self.focus_target.take();
        let claimed = std::mem::take(&mut self.claimed_focus);
        let ours = self.keyboard_is_ours();
        // A field is typed into through the entry, placed against what the browser did with the field.
        if let Some(EntryTarget {
            element: node,
            multiline,
            editing,
        }) = self.entry_target.take()
        {
            let host = self.host.get_bounding_client_rect();
            let box_rect = node.get_bounding_client_rect();
            let placed = Rect::new(
                (box_rect.x() - host.x()) as f32,
                (box_rect.y() - host.y()) as f32,
                box_rect.width() as f32,
                box_rect.height() as f32,
            );
            let caret = editing
                .as_ref()
                .map(|editing| caret_on(&node, placed, editing.caret()));
            let label = node.get_attribute("aria-label");
            let keys = node.get_attribute(CONSUMED_KEYS_ATTRIBUTE);
            if let Some(entry) = self.entry.as_mut() {
                let field = crate::entry::Field {
                    rect: placed,
                    caret,
                    shows: editing.as_ref(),
                    multiline,
                    label: label.as_deref(),
                    keys: keys.as_deref(),
                    element: node.dyn_into::<web_sys::HtmlElement>().ok(),
                };
                entry.park(field, ours);
            }
            return;
        }
        if let Some(target) = focus_target {
            let active = self.document.active_element();
            if ours
                && let Some(target) = target.element()
                && active.as_ref() != Some(target.as_ref())
            {
                let _ = target.focus();
            }
        }
        if claimed {
            return;
        }
        // The entry standing for no field is an empty editable element a reader would land in, so the keyboard goes back to the host before it is put away.
        let inside = self.document.active_element().is_some_and(|active| {
            self.host.contains(Some(active.as_ref()))
                && !active.has_attribute(crate::entry::ENTRY_ATTRIBUTE)
        });
        if ours && !inside {
            let _ = self.host.focus();
        }
        if let Some(entry) = self.entry.as_mut() {
            entry.release();
        }
    }

    /// Whether the document's focus is the app's to move: inside it, or fallen to nowhere in particular.
    fn keyboard_is_ours(&self) -> bool {
        let Some(active) = self.document.active_element() else {
            return true;
        };
        self.host.contains(Some(active.as_ref()))
            || self
                .document
                .body()
                .is_some_and(|body| body.is_same_node(Some(active.as_ref())))
    }

    /// Writes what `node` says the box is, unless the element already says it, and notes a box that holds the keyboard.
    fn describe(&mut self, element: &web_sys::Element, node: &BoxNode) {
        // Every frame, whatever else is skipped: a frame that did not answer where the keyboard is read as one where no box held it, and took the entry out from under the field being typed into.
        if node.described.focused {
            self.claimed_focus = true;
            // A browser accepts characters for an editable element, and the box a person sees is not one.
            if node.role.draws_what_was_typed() {
                self.entry_target = Some(EntryTarget {
                    element: element.clone(),
                    multiline: node.role == Role::MultilineTextInput,
                    editing: node.editing.clone(),
                });
            } else {
                // The document has a focus of its own, and two that disagree is one interface the keyboard and the screen reader read differently.
                self.focus_target = Some(FocusTarget::Box(element.clone()));
            }
        }
        if let Some(run) = node.described.focused_run {
            self.claimed_focus = true;
            self.focus_target = Some(FocusTarget::Run(element.clone(), run));
        }
        let Some(live) = self.live.get_mut(&node.key) else {
            return;
        };
        let sideways = node.described.wheel_scrolls_sideways;
        if live.sideways.is_some() != sideways {
            live.sideways = sideways
                .then(|| WheelListener::slides_sideways(element))
                .flatten();
        }
        let layer = node.layer.is_some();
        if live.kept_inside.is_some() != layer {
            live.kept_inside = layer
                .then(|| WheelListener::keeps_inside(element))
                .flatten();
        }
        if live.adopted {
            for (name, value) in node.described.attributes(node.key) {
                crate::adopt::patch_attribute(element, name, value.as_deref());
            }
        } else if live.described != node.described {
            for (name, value) in node.described.attributes(node.key) {
                set_or_clear(element, name, value.as_deref());
            }
        } else {
            return;
        }
        live.described = node.described.clone();
    }

    /// The element for `key`: on the first frame the served one, while it still fits under `parent`; otherwise created if this is the first frame that mentions it — or recreated if what it means changed, since a role is a tag and a tag cannot be edited.
    fn element_for(
        &mut self,
        key: BoxKey,
        tag: &'static str,
        scrolls: bool,
        parent: &web_sys::Node,
    ) -> web_sys::Element {
        if let Some(live) = self.live.get(&key)
            && live.tag == tag
        {
            return live.node.clone();
        }
        let claimed = self
            .served
            .as_mut()
            .and_then(|served| served.claim(key, tag, parent));
        let adopted = claimed.is_some();
        let Some(node) = claimed.or_else(|| create(&self.document, tag, key)) else {
            // Only reachable if the document refuses a tag this crate chose, which would be a bug here rather than something an application can act on.
            tracing::error!("could not create a <{tag}>");
            return self.host.clone().into();
        };
        if let Some(previous) = self.live.remove(&key) {
            previous.node.remove();
        }
        // A box that scrolls itself has to say where it ended up, or hit-testing and every anchored overlay keep reading an offset that stopped being true the moment the compositor moved it.
        let scrolls = scrolls.then(|| watch_scroll(&node, key)).flatten();
        // A reader may have scrolled the served box before the app ran, and the app has to start from where they left it.
        if adopted && scrolls.is_some() && (node.scroll_left() != 0 || node.scroll_top() != 0) {
            report_scroll(&node, key);
        }
        let (style, served_pieces, served_words) = match adopted {
            true => (
                node.get_attribute("style").unwrap_or_default(),
                crate::adopt::paint_children(&node),
                crate::adopt::word_children(&node),
            ),
            false => Default::default(),
        };
        self.live.insert(
            key,
            Live {
                node: node.clone(),
                tag,
                style,
                holds: Holds::Unread,
                pieces: Vec::new(),
                paint: Vec::new(),
                words: Vec::new(),
                holder: None,
                spoken: None,
                described: Described::default(),
                shown: None,
                _scrolls: scrolls,
                sideways: None,
                kept_inside: None,
                gliding_to: None,
                adopted,
                served_pieces,
                served_words,
            },
        );
        node
    }

    /// Drops every element this frame did not mention.
    fn retire(&mut self) {
        if self.live.len() == self.seen.len() {
            return;
        }
        let seen: rustc_hash::FxHashSet<BoxKey> = self.seen.iter().copied().collect();
        self.live.retain(|key, live| {
            if seen.contains(key) {
                return true;
            }
            live.node.remove();
            false
        });
    }
}

/// Brings the element standing for a surface's own paint in line with `paint`, and hands it back to be placed.
fn show_paint(
    document: &web_sys::Document,
    piece: &mut Piece,
    paint: &PaintNode,
) -> web_sys::Element {
    if piece.style != paint.style {
        let _ = piece.node.set_attribute("style", &paint.style);
        piece.style = paint.style.clone();
    }
    piece.show(document, &paint.text, None, BoxKey::default());
    piece.node.clone()
}

fn create(
    document: &web_sys::Document,
    tag: &'static str,
    key: BoxKey,
) -> Option<web_sys::Element> {
    // An `svg` made as an HTML element is an unknown tag that renders nothing: what makes it a drawing is the namespace, not the name.
    let element = match tag {
        "svg" => document.create_element_ns(Some(SVG_NS), tag).ok()?,
        _ => document.create_element(tag).ok()?,
    };
    let _ = element.set_attribute(ID_ATTRIBUTE, &key.to_string());
    // Written here rather than by `describe`, which writes nothing for a box that says nothing: an `<img>` with no `alt` at all is one a reader announces by its address.
    if tag == "img" {
        let _ = element.set_attribute("alt", "");
    }
    Some(element)
}

/// Brings the element's positioned children in line with what it painted this frame, and adds them to `wanted`, after the boxes. A new piece is the next one the element was served with, while there is one.
fn fill_pieces(
    document: &web_sys::Document,
    live: &mut Live,
    owner: BoxKey,
    pieces: &[PaintNode],
    wanted: &mut Vec<web_sys::Node>,
) {
    for (index, painted) in pieces.iter().enumerate() {
        if index == live.pieces.len() {
            let piece = match live.served_pieces.pop_front() {
                Some(node) => Piece::adopted(node),
                None => {
                    let Ok(node) = document.create_element("div") else {
                        return;
                    };
                    Piece::created(node)
                }
            };
            // Paint, not content: a caret, a selection band, a scrollbar's thumb. Out of the accessibility tree entirely, because in it they are children — and a role that comes with a content model counts them. A `role="list"` whose scrollbar is one of its children has a child that is not a `listitem`, which is exactly what an audit reports and a reader walks into.
            crate::adopt::patch_attribute(&piece.node, "role", Some("presentation"));
            live.pieces.push(piece);
        }
        let piece = &mut live.pieces[index];
        if piece.style != painted.style {
            let _ = piece.node.set_attribute("style", &painted.style);
            piece.style = painted.style.clone();
        }
        if piece.muted != painted.muted {
            set_or_clear(&piece.node, "aria-hidden", painted.muted.then_some("true"));
            piece.muted = painted.muted;
        }
        piece.show(document, &painted.text, painted.runs.as_deref(), owner);
        wanted.push(piece.node.clone().into());
    }
    live.pieces.truncate(pieces.len());
    live.served_pieces.clear();
}

/// An empty element for the name a box is read by in place of what it draws, which the reset keeps off the page.
fn spoken_span(document: &web_sys::Document) -> Option<web_sys::Element> {
    let span = document.create_element("span").ok()?;
    let _ = span.set_attribute(SPOKEN_ATTRIBUTE, "");
    Some(span)
}

/// A drawing's markup brought into a served `<svg>`, keeping every shape already there: a picture the page could not carry whole gains only what it lacked.
fn morph_drawing(document: &web_sys::Document, node: &web_sys::Element, markup: &str) {
    let Ok(wanted) = document.create_element_ns(Some(SVG_NS), "svg") else {
        node.set_inner_html(markup);
        return;
    };
    wanted.set_inner_html(markup);
    crate::adopt::morph_children(node.as_ref(), wanted.as_ref());
}

/// Sets a property of the host's own style only where it says something else, so a served host is not rewritten with what it already carries.
fn set_host_property(host: &web_sys::HtmlElement, name: &str, value: &str) {
    let style = host.style();
    if style.get_property_value(name).ok().as_deref() != Some(value) {
        let _ = style.set_property(name, value);
    }
}

/// Removes every child past `keep`, which is what a box that lost children leaves behind.
pub(crate) fn truncate(parent: &web_sys::Node, keep: u32) {
    while parent.child_nodes().length() > keep {
        let Some(extra) = parent.last_child() else {
            return;
        };
        let _ = parent.remove_child(&extra);
    }
}

/// Listens for the scroll a box performs on its own, and reports where it ended up.
///
/// The offset is read back rather than accumulated from deltas: the compositor may have applied several between two of these, and a rubber-band at the edge undoes part of what it applied. Where it *is* is the only thing that is true. Puts a box's own scroll where the widget is asking for it.
///
/// The offset travels the other way on almost every frame — the compositor scrolls, and `watch_scroll` reports where the content ended up. This is the other direction, and without it a widget had no way to move a box the compositor is holding: the scrollbar could not be dragged with a mouse, and a page navigated to opened wherever the last one had been left.
///
/// Only where the widget asks, which it stops doing once the box reports where it went. Written every frame it would fight the scroll it is reporting — a fling is an offset the widget learns of a frame late, and answering with that stale value stops it dead — so a request is compared with where the box is before anything is written, and one the box already satisfies writes nothing.
///
/// A glide goes over the browser's own smooth scroll, asked once for as long as the widget asks for the same place: `gliding_to` remembers it.
fn settle_scroll(
    node: &web_sys::Element,
    renderer_core::ScrollTo { x, y, motion }: renderer_core::ScrollTo,
    gliding_to: &mut Option<(f32, f32)>,
) {
    // Compared before writing: an assignment that changes nothing still costs a layout flush, and this runs while the frame is being built.
    let away = |at: i32, to: f32| (at as f32 - to).abs() >= 0.5;
    match motion {
        renderer_core::ScrollMotion::Jump => {
            *gliding_to = None;
            if away(node.scroll_left(), x) {
                node.set_scroll_left(x.round() as i32);
            }
            if away(node.scroll_top(), y) {
                node.set_scroll_top(y.round() as i32);
            }
        }
        renderer_core::ScrollMotion::Glide => {
            if gliding_to.replace((x, y)) == Some((x, y)) {
                return;
            }
            if away(node.scroll_left(), x) || away(node.scroll_top(), y) {
                node.scroll_to_with_scroll_to_options(&smooth_to(x, y));
            }
        }
    }
}

/// The browser's own smooth scroll to `(x, y)`.
pub(crate) fn smooth_to(x: f32, y: f32) -> web_sys::ScrollToOptions {
    let options = web_sys::ScrollToOptions::new();
    options.set_left(f64::from(x));
    options.set_top(f64::from(y));
    options.set_behavior(web_sys::ScrollBehavior::Smooth);
    options
}

fn watch_scroll(
    node: &web_sys::Element,
    key: BoxKey,
) -> Option<Closure<dyn FnMut(web_sys::Event)>> {
    let target = node.clone();
    let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        report_scroll(&target, key);
    });
    // Passive: this only reports, and saying so lets the browser scroll without waiting to hear whether the listener wanted to prevent it — which is the whole reason a compositor scroll stays smooth.
    let options = web_sys::AddEventListenerOptions::new();
    options.set_passive(true);
    node.add_event_listener_with_callback_and_add_event_listener_options(
        "scroll",
        closure.as_ref().unchecked_ref(),
        &options,
    )
    .ok()?;
    Some(closure)
}

fn report_scroll(node: &web_sys::Element, key: BoxKey) {
    platform_core::post_event(key.event(platform_core::Event::BoxScrolled {
        box_id: key.element(),
        x: node.scroll_left() as f32,
        y: node.scroll_top() as f32,
    }));
}

/// The box a focusable element stands for, as its focus attribute names it.
pub(crate) fn focus_box_of(element: &web_sys::Element) -> Option<BoxKey> {
    BoxKey::parse(&element.get_attribute(FOCUS_BOX_ATTRIBUTE)?)
}

fn post_focused(key: BoxKey) {
    platform_core::post_event(key.event(platform_core::Event::BoxFocused {
        box_id: key.element(),
    }));
}

/// What to report where `element` is the `<a>` for a link among a paragraph's words.
fn run_focused(element: &web_sys::Element) -> Option<platform_core::Event> {
    let run = element.get_attribute(crate::runs::RUN_ATTRIBUTE)?;
    let owner = BoxKey::parse(&element.get_attribute(crate::runs::RUN_BOX_ATTRIBUTE)?)?;
    Some(owner.event(platform_core::Event::RunFocused {
        box_id: owner.element(),
        run: run.parse().ok()?,
    }))
}

/// Where the document's focus goes for the app's: a box's element, or the `<a>` inside it for one of its text's spans, found once the frame is written since the words may have changed with it.
enum FocusTarget {
    Box(web_sys::Element),
    Run(web_sys::Element, u32),
}

impl FocusTarget {
    fn element(self) -> Option<web_sys::HtmlElement> {
        let element = match self {
            Self::Box(element) => element,
            Self::Run(paragraph, run) => paragraph
                .query_selector(&format!("[{}=\"{run}\"]", crate::runs::RUN_ATTRIBUTE))
                .ok()??,
        };
        element.dyn_into().ok()
    }
}

/// Reports where the document moves focus on its own — its own Tab order — so the app's focus follows it.
///
/// A box the document focuses becomes the app's focused box; Telar's own focus comes back through here too, and is answered as a move to where focus already is. Focus leaving the app for content beside it, or for the browser's own interface, leaves no box holding it.
///
/// So does focus landing inside the app on something that is no box, such as a scroll area the browser made focusable; a link inside a paragraph is no box either, and is followed by the span it stands for. The box Telar had focused would otherwise keep its ring and keep answering keys, and Enter on the link would press it too.
fn follow_focus(host: &web_sys::HtmlElement) -> Option<FocusFollower> {
    let own_host = host.clone();
    let into = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let Some(element) = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        else {
            return;
        };
        if let Some(landed) = run_focused(&element) {
            platform_core::post_event(landed);
            return;
        }
        match focus_box_of(&element) {
            Some(key) => post_focused(key),
            None if !parks_telars_focus(&element, &own_host) => {
                platform_core::post_event(platform_core::Event::FocusLeftBoxes)
            }
            None => {}
        }
    });
    let watched = host.clone();
    let out = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let next = event
            .dyn_ref::<web_sys::FocusEvent>()
            .and_then(|event| event.related_target());
        match next
            .as_ref()
            .and_then(|next| next.dyn_ref::<web_sys::Node>())
        {
            Some(next) if watched.contains(Some(next)) => {}
            Some(_) => platform_core::post_event(platform_core::Event::FocusLeftBoxes),
            // No next element is also a window losing focus, or a focused element being replaced; which one is only knowable once the move has settled.
            None => {
                let watched = watched.clone();
                let settled = Closure::once_into_js(move || {
                    if focus_went_to_the_browser(&watched) {
                        platform_core::post_event(platform_core::Event::FocusLeftBoxes);
                    }
                });
                if let Some(window) = web_sys::window() {
                    let _ = window.set_timeout_with_callback(settled.unchecked_ref());
                }
            }
        }
    });
    let options = web_sys::AddEventListenerOptions::new();
    options.set_passive(true);
    for (name, closure) in [("focusin", &into), ("focusout", &out)] {
        host.add_event_listener_with_callback_and_add_event_listener_options(
            name,
            closure.as_ref().unchecked_ref(),
            &options,
        )
        .ok()?;
    }
    let pressed = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        if presses_a_box_that_takes_no_focus(&event) {
            event.prevent_default();
        }
    });
    // Not passive: refusing the focus a press would give is the press's default action.
    host.add_event_listener_with_callback("mousedown", pressed.as_ref().unchecked_ref())
        .ok()?;
    Some(FocusFollower {
        host: host.clone(),
        into,
        out,
        pressed,
    })
}

/// Whether a press lands on a box the document must not focus: one that is no Tab stop and does not hold the keyboard now, such as a tree's row or a toolbar's item, whose control keeps the keyboard while the cursor moves inside it.
///
/// Left to the browser, the press would focus the item while Telar's focus stays on its control, and the keys after it would be read against the item's declared keys rather than the control's.
fn presses_a_box_that_takes_no_focus(event: &web_sys::Event) -> bool {
    let Some(target) = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
    else {
        return false;
    };
    let Ok(Some(pressed)) = target.closest(&format!("[{FOCUS_BOX_ATTRIBUTE}]")) else {
        return false;
    };
    let focused = pressed
        .owner_document()
        .and_then(|document| document.active_element())
        .is_some_and(|active| active.is_same_node(Some(pressed.as_ref())));
    pressed.get_attribute("tabindex").as_deref() == Some("-1") && !focused
}

/// Whether `element` is one of the two places Telar parks the document's focus itself: the host, while no box holds the keyboard, and the entry a field is typed through.
fn parks_telars_focus(element: &web_sys::Element, host: &web_sys::HtmlElement) -> bool {
    element.is_same_node(Some(host.as_ref()))
        || element.has_attribute(crate::entry::ENTRY_ATTRIBUTE)
}

/// Whether focus that left the host with nowhere to go went to the browser's own interface: the document lost it, and the element that had it no longer does. A window that only lost focus keeps its focused element; a replaced element leaves the document focused.
fn focus_went_to_the_browser(host: &web_sys::HtmlElement) -> bool {
    let Some(document) = host.owner_document() else {
        return false;
    };
    let still_inside = document
        .active_element()
        .is_some_and(|active| host.contains(Some(active.as_ref())));
    !document.has_focus().unwrap_or(true) && !still_inside
}

/// The focus listeners on the host, taken off when the reconcile goes: the host outlives it, and a listener left behind would call into a closure that no longer exists.
struct FocusFollower {
    host: web_sys::HtmlElement,
    into: Closure<dyn FnMut(web_sys::Event)>,
    out: Closure<dyn FnMut(web_sys::Event)>,
    pressed: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for FocusFollower {
    fn drop(&mut self) {
        for (name, closure) in [
            ("focusin", &self.into),
            ("focusout", &self.out),
            ("mousedown", &self.pressed),
        ] {
            let _ = self
                .host
                .remove_event_listener_with_callback(name, closure.as_ref().unchecked_ref());
        }
    }
}
