//! [`Text`]: the measured text leaf, optically centered in the box its parent gave it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::Rect;
use layout_core::{LayoutError, LayoutStyle};
use platform_core::{Delivery, Event, PointerButton, PointerSource};
use reactive_core::{Timer, effect, run_after};
use renderer_core::{Gradient, InlineBox, Paint, RectStyle, ShapeStyle, Span, TextStyle};
use ui_tree::{Component, EventResult, RenderNode};

use crate::context::mark_dirty;
use crate::impl_leaf_widget;
use crate::layout_item::{LayoutItem, TrackedChildren, box_item, make_child};
use crate::layout_leaf::LayoutLeaf;
use crate::press_count::PressRun;
use crate::surface_context::HomeSurface;
use crate::text_edit::Granularity;
use crate::text_fit::Fitting;
use crate::text_selection::Paragraph;

/// What a text was last measured from: its string, its declared style, what of its spans changes its extent, and the fit it asked for with the surface that fit read.
type Measured = (
    String,
    TextStyle,
    Option<Vec<Span>>,
    Option<(renderer_core::FontFit, geometry_core::Size)>,
);

/// `spans` with each box among them sized as `sizes` says, in order, one `sizes` leaves out taking no room.
fn sized(mut spans: Vec<Span>, sizes: &[InlineBox]) -> Vec<Span> {
    let mut sizes = sizes.iter();
    for span in spans.iter_mut().filter(|span| span.inline.is_some()) {
        span.inline = Some(sizes.next().copied().unwrap_or_default());
    }
    spans
}

/// `span` with only what changes the room its paragraph takes: its range, what it declares but its paints, and its reading. A link or a hover recoloring a run repaints it without measuring it again.
fn extent_of(span: Span) -> Span {
    Span {
        over: renderer_core::Declared {
            color: None,
            decoration_color: None,
            ..span.over
        },
        link: None,
        ..span
    }
}

/// The measured text leaf, optically centered in the box its parent gave it.
pub struct Text {
    paragraph: Rc<Paragraph>,
    home: HomeSurface,
    runs_token: Option<u64>,
    cached_content: RefCell<(String, Arc<str>)>,
    leaf: LayoutLeaf,
    pressed_run: Option<(usize, platform_core::PointerButton, (f32, f32))>,
    link_cursor: Option<crate::cursor::CursorClaim>,
    selecting: Selecting,
    gradient: Option<Rc<dyn Fn(Rect) -> Gradient>>,
    shimmer: Option<crate::loading::Loading>,
    /// The boxes set among its words, in the order they stand in it, whose layout nodes are its node's children.
    held: TrackedChildren,
}

/// One run of a paragraph built with [`Text::runs`]: its string, what it declares over the paragraph's style, where it links, and the reading set above it; or a box set among the words in its place.
pub struct TextRun {
    content: Rc<dyn Fn() -> String>,
    over: Option<Rc<dyn Fn() -> renderer_core::Declared>>,
    link: Option<Rc<dyn Fn() -> Option<platform_core::Destination>>>,
    ruby: Option<Rc<dyn Fn() -> Option<String>>>,
    held: Option<Box<dyn LayoutItem>>,
}

/// A run of a paragraph once the box it holds, if any, is taken out to be laid out: what [`TextRun`] said of it, and whether it stands for a box.
struct Run {
    content: Rc<dyn Fn() -> String>,
    over: Option<Rc<dyn Fn() -> renderer_core::Declared>>,
    link: Option<Rc<dyn Fn() -> Option<platform_core::Destination>>>,
    ruby: Option<Rc<dyn Fn() -> Option<String>>>,
    holds: bool,
}

impl TextRun {
    /// A run of text read from `content` each time it is drawn.
    pub fn new(content: impl Fn() -> String + 'static) -> Self {
        Self {
            content: Rc::new(content),
            over: None,
            link: None,
            ruby: None,
            held: None,
        }
    }

    /// A box set among the paragraph's words in place of a run of text, as one unit no line breaks inside: it stands on its line's baseline, by the first line of text inside it or else by its bottom edge, and moves to the next line whole where it does not fit. It keeps its own behaviour, so a control in it is pressed, hovered and focused as anywhere else. A reader meets it where it stands in the sentence and the keyboard reaches it there in Tab order; a selection steps over it as one character and copies the words it shows in its place, or nothing for a control or a box that shows none. What [`declaring`](Self::declaring) says of the run sizes the line around the box as the run's text would; a link or a reading has nothing to go on and is not used.
    pub fn holding(item: impl LayoutItem + 'static) -> Self {
        Self {
            held: Some(box_item(item)),
            ..Self::new(|| renderer_core::OBJECT_REPLACEMENT.to_string())
        }
    }

    /// Restyles the run: what `over` declares wins over the paragraph's style for its stretch, re-read when what it reads changes.
    pub fn declaring(mut self, over: impl Fn() -> renderer_core::Declared + 'static) -> Self {
        self.over = Some(Rc::new(over));
        self
    }

    /// Makes the run a link, the way [`StyledContainer::to`](crate::StyledContainer::to) makes a box one: a route, an anchor or an external URI, or an `Option` of one for a link with nowhere to go right now.
    pub fn to<D: platform_core::IntoDestination>(
        mut self,
        destination: impl Fn() -> D + 'static,
    ) -> Self {
        self.link = Some(Rc::new(move || destination().into_destination()));
        self
    }

    /// Sets `reading` above the run, its ruby, re-read when what it reads changes: the run is its base and stays on one line, and a screen reader hears the base and then its reading. A string, or an `Option` of one for a reading shown only sometimes (see [`IntoRubyReading`]). The paragraph's [`RubyStyle`](renderer_core::RubyStyle) sizes it.
    pub fn ruby<R: IntoRubyReading>(mut self, reading: impl Fn() -> R + 'static) -> Self {
        self.ruby = Some(Rc::new(move || reading().into_ruby_reading()));
        self
    }
}

/// What a run's reading is written as ([`TextRun::ruby`]): a string, or an `Option` of one, `None` setting no reading.
pub trait IntoRubyReading {
    /// The reading, or `None` for a run with none.
    fn into_ruby_reading(self) -> Option<String>;
}

impl IntoRubyReading for String {
    fn into_ruby_reading(self) -> Option<String> {
        Some(self)
    }
}

impl IntoRubyReading for &str {
    fn into_ruby_reading(self) -> Option<String> {
        Some(self.to_owned())
    }
}

impl<R: IntoRubyReading> IntoRubyReading for Option<R> {
    fn into_ruby_reading(self) -> Option<String> {
        self.and_then(IntoRubyReading::into_ruby_reading)
    }
}

/// Where a text gets its style: given whole, derived from what the tree above it declared, or derived and then fitted to a width.
enum StyleSource {
    Complete(Rc<dyn Fn() -> TextStyle>),
    Inheriting(Rc<dyn Fn(TextStyle) -> TextStyle>),
    Fitting(
        Rc<dyn Fn(TextStyle) -> TextStyle>,
        Rc<dyn Fn() -> renderer_core::FontFit>,
    ),
}

impl Text {
    /// A text leaf whose height is measured from its content at the resolved width, so the box grows to fit however many lines the text wraps into and pushes following siblings down instead of overflowing.
    ///
    /// There is no fixed-height counterpart: an explicit `height` in `layout_style` pins the box, which is what the second constructor was for. Choosing between them by whether the markup happened to write a height meant the same label measured or did not depending on a detail of how it was asked for.
    pub fn new(
        content_fn: impl Fn() -> String + 'static,
        layout_style: LayoutStyle,
        style_fn: impl Fn() -> TextStyle + 'static,
    ) -> Result<Self, LayoutError> {
        Self::build(
            Rc::new(content_fn),
            None,
            layout_style,
            StyleSource::Complete(Rc::new(style_fn)),
            Vec::new(),
        )
    }

    /// A text styled by what the tree above it declared, amended by whatever it says for itself.
    ///
    /// The amendment takes the inherited style and returns the final one, rather than naming properties, because a leaf has two kinds of thing to say: an override of something inherited (`font_size`) and a clamp that could never be inherited (`max_lines`). One closure carries both, and it is the shape a caller already amends a `RectStyle` with.
    ///
    /// [`new`](Self::new) is the opt-out: passing a whole `TextStyle` is the honest way to say the tree above has no business in this one.
    pub fn declaring(
        content_fn: impl Fn() -> String + 'static,
        layout_style: LayoutStyle,
        style_fn: impl Fn(TextStyle) -> TextStyle + 'static,
    ) -> Result<Self, LayoutError> {
        Self::build(
            Rc::new(content_fn),
            None,
            layout_style,
            StyleSource::Inheriting(Rc::new(style_fn)),
            Vec::new(),
        )
    }

    /// [`declaring`](Self::declaring) with its size found rather than given: the size that sets its one line to the width `fit_fn` asks for, resolved by layout where it knows the box holding the text. `style_fn` is handed the size being tried, so what it declares in `em` scales with the line. See [`FontFit`](renderer_core::FontFit).
    pub fn fitting(
        content_fn: impl Fn() -> String + 'static,
        layout_style: LayoutStyle,
        fit_fn: impl Fn() -> renderer_core::FontFit + 'static,
        style_fn: impl Fn(TextStyle) -> TextStyle + 'static,
    ) -> Result<Self, LayoutError> {
        Self::build(
            Rc::new(content_fn),
            None,
            layout_style,
            StyleSource::Fitting(Rc::new(style_fn), Rc::new(fit_fn)),
            Vec::new(),
        )
    }

    /// [`new`](Self::new) with byte ranges that style themselves differently from the paragraph — a bold word, a colored link — shaped and wrapped as one text rather than as separate widgets. [`spanned_declaring`](Self::spanned_declaring) is the form that inherits.
    pub fn spanned(
        content_fn: impl Fn() -> String + 'static,
        spans_fn: impl Fn() -> Vec<Span> + 'static,
        layout_style: LayoutStyle,
        style_fn: impl Fn() -> TextStyle + 'static,
    ) -> Result<Self, LayoutError> {
        Self::build(
            Rc::new(content_fn),
            Some(Rc::new(spans_fn)),
            layout_style,
            StyleSource::Complete(Rc::new(style_fn)),
            Vec::new(),
        )
    }

    /// [`spanned`](Self::spanned) styled by what the tree above it declared, amended by `style_fn`, like [`declaring`](Self::declaring): each span declares over the inherited style, so the paragraph and its spans follow the surface's family and the sizes around them.
    ///
    /// [`runs`](Self::runs) is the same paragraph written as a fixed list of strings. This is the form for spans a string is scanned for — matches, mentions, highlighted tokens — whose number moves with the text.
    pub fn spanned_declaring(
        content_fn: impl Fn() -> String + 'static,
        spans_fn: impl Fn() -> Vec<Span> + 'static,
        layout_style: LayoutStyle,
        style_fn: impl Fn(TextStyle) -> TextStyle + 'static,
    ) -> Result<Self, LayoutError> {
        Self::build(
            Rc::new(content_fn),
            Some(Rc::new(spans_fn)),
            layout_style,
            StyleSource::Inheriting(Rc::new(style_fn)),
            Vec::new(),
        )
    }

    /// A paragraph written as runs, each its own string and each free to restyle itself or link somewhere: what `text` with `span` children builds. Shaped, wrapped and measured as one text, styled by what the tree above declared amended by `style_fn`, like [`declaring`](Self::declaring).
    pub fn runs(
        runs: Vec<TextRun>,
        layout_style: LayoutStyle,
        style_fn: impl Fn(TextStyle) -> TextStyle + 'static,
    ) -> Result<Self, LayoutError> {
        Self::from_runs(
            runs,
            layout_style,
            StyleSource::Inheriting(Rc::new(style_fn)),
        )
    }

    /// [`runs`](Self::runs) fitted to a width, as [`fitting`](Self::fitting) is.
    pub fn runs_fitting(
        runs: Vec<TextRun>,
        layout_style: LayoutStyle,
        fit_fn: impl Fn() -> renderer_core::FontFit + 'static,
        style_fn: impl Fn(TextStyle) -> TextStyle + 'static,
    ) -> Result<Self, LayoutError> {
        Self::from_runs(
            runs,
            layout_style,
            StyleSource::Fitting(Rc::new(style_fn), Rc::new(fit_fn)),
        )
    }

    fn from_runs(
        runs: Vec<TextRun>,
        layout_style: LayoutStyle,
        source: StyleSource,
    ) -> Result<Self, LayoutError> {
        let mut held = Vec::new();
        let runs: Rc<[Run]> = runs
            .into_iter()
            .map(|run| {
                let holds = run.held.is_some();
                held.extend(run.held);
                Run {
                    content: run.content,
                    over: run.over,
                    link: run.link,
                    ruby: run.ruby,
                    holds,
                }
            })
            .collect();
        let content = {
            let runs = runs.clone();
            Rc::new(move || runs.iter().map(|run| (run.content)()).collect::<String>())
        };
        let spans = Rc::new(move || {
            let mut at = 0u32;
            let mut spans = Vec::new();
            for run in runs.iter() {
                let start = at;
                at += (run.content)().len() as u32;
                let over = || run.over.as_ref().map(|over| over()).unwrap_or_default();
                if run.holds {
                    spans.push(Span::new(start..at, over()).holding(InlineBox::default()));
                    continue;
                }
                if run.over.is_none() && run.link.is_none() && run.ruby.is_none() {
                    continue;
                }
                let mut span = Span::new(start..at, over());
                span.link = run.link.as_ref().and_then(|link| link());
                span.ruby = run.ruby.as_ref().and_then(|ruby| ruby()).map(Into::into);
                spans.push(span);
            }
            spans
        });
        Self::build(content, Some(spans), layout_style, source, held)
    }

    fn build(
        content_fn: Rc<dyn Fn() -> String>,
        spans_fn: Option<Rc<dyn Fn() -> Vec<Span>>>,
        layout_style: LayoutStyle,
        source: StyleSource,
        held: Vec<Box<dyn LayoutItem>>,
    ) -> Result<Self, LayoutError> {
        let spans_fn = spans_fn.map(|spans| {
            Rc::new(move || {
                spans()
                    .into_iter()
                    .map(|span| Span {
                        over: crate::inherit::scaled(&span.over),
                        link: crate::link::admitted(span.link),
                        ..span
                    })
                    .collect()
            }) as Rc<dyn Fn() -> Vec<Span>>
        });
        // Written only where the paragraph is placed: a measure asked only for a size, at whatever width, says nothing of the boxes it is drawn with.
        let placed_sizes: Rc<RefCell<Vec<InlineBox>>> = Rc::default();
        let drawn_spans = match held.is_empty() {
            true => spans_fn.clone(),
            false => spans_fn.clone().map(|spans| {
                let sizes = Rc::clone(&placed_sizes);
                Rc::new(move || sized(spans(), &sizes.borrow())) as Rc<dyn Fn() -> Vec<Span>>
            }),
        };
        // The node does not exist until the leaf is registered, and that call's measure closure already reads the style, so the cell lets the style close over a node older than itself.
        let node_cell = Rc::new(std::cell::Cell::new(None::<layout_core::NodeId>));
        let as_placed = |styled: Rc<dyn Fn() -> TextStyle>| -> Rc<dyn Fn() -> TextStyle> {
            let cell = Rc::clone(&node_cell);
            let content = Rc::clone(&content_fn);
            Rc::new(move || {
                let style = crate::inherit::text_read_at(cell.get(), styled(), || content());
                if style.lang.is_some() {
                    return style;
                }
                let lang = match cell.get() {
                    Some(node) => crate::annotation::language_at(node),
                    None => i18n_core::use_locale(),
                };
                TextStyle { lang, ..style }
            })
        };
        let inherited = as_placed({
            let cell = Rc::clone(&node_cell);
            Rc::new(move || crate::inherit::inherited_text_style_at(cell.get()))
        });
        let authored = |amend: Rc<dyn Fn(TextStyle) -> TextStyle>| {
            let cell = Rc::clone(&node_cell);
            Rc::new(move |handed: TextStyle| {
                let em_base = handed.font_size;
                match cell.get() {
                    Some(node) => crate::inherit::authored_over(node, amend(handed), || em_base),
                    None => amend(handed),
                }
            }) as Rc<dyn Fn(TextStyle) -> TextStyle>
        };
        let source = match source {
            StyleSource::Complete(style_fn) => {
                let cell = Rc::clone(&node_cell);
                let inherited = Rc::clone(&inherited);
                StyleSource::Complete(Rc::new(move || match cell.get() {
                    Some(node) => {
                        crate::inherit::authored_over(node, style_fn(), || inherited().font_size)
                    }
                    None => style_fn(),
                }))
            }
            StyleSource::Inheriting(amend) => StyleSource::Inheriting(authored(amend)),
            StyleSource::Fitting(amend, fit) => StyleSource::Fitting(authored(amend), fit),
        };
        let declared_by = |amend: Rc<dyn Fn(TextStyle) -> TextStyle>| {
            let inherited = Rc::clone(&inherited);
            Rc::new(move || amend(inherited())) as Rc<dyn Fn() -> TextStyle>
        };
        let (declared, fitting) = match source {
            StyleSource::Complete(style_fn) => (as_placed(style_fn), None),
            StyleSource::Inheriting(amend) => (declared_by(amend), None),
            StyleSource::Fitting(amend, fit) => (
                declared_by(Rc::clone(&amend)),
                Some(Rc::new(Fitting::new(
                    amend,
                    fit,
                    Rc::clone(&inherited),
                    Rc::clone(&node_cell),
                ))),
            ),
        };
        let style: Rc<dyn Fn() -> TextStyle> = match &fitting {
            Some(fitting) => {
                let fitting = Rc::clone(fitting);
                Rc::new(move || fitting.drawn_style())
            }
            None => Rc::clone(&declared),
        };

        let measure_content = Rc::clone(&content_fn);
        let measure_style = Rc::clone(&declared);
        let measure_spans = spans_fn.clone();
        let measure_fitting = fitting.clone();
        let measure_sizes = Rc::clone(&placed_sizes);
        let measure_cap_band = crate::cap_band::CapBandCache::default();
        let measure = Box::new(move |input: layout_core::MeasureInput| {
            let content = (measure_content)();
            let sizes: Vec<InlineBox> = input
                .held
                .iter()
                .map(|held| InlineBox::new(held.width, held.height, held.baseline))
                .collect();
            // Spans change the extent, so a box measured without them wraps differently from the text drawn into it.
            let spans = measure_spans.as_ref().map(|f| sized(f(), &sizes));
            let s = match &measure_fitting {
                Some(fitting) => {
                    fitting.measured_style(&content, spans.as_deref(), input.containing_width)
                }
                None => (measure_style)(),
            };
            let (width, height) =
                crate::text_metrics::measure_in(&content, spans.as_deref(), input.width, &s);
            if !input.placing {
                return (width, height).into();
            }
            let room = match input.width {
                layout_core::AvailableSpace::Definite(room) => room,
                _ => width,
            };
            let placement = crate::text_metrics::placement(&content, spans.as_deref(), room, &s);
            let top = measure_cap_band.top_in(input.height.unwrap_or(height), height, &s);
            *measure_sizes.borrow_mut() = sizes;
            layout_core::Measured {
                width,
                height,
                baseline: Some(top + placement.baseline),
                placed: placement
                    .boxes
                    .into_iter()
                    .map(|at| at.map(|(x, y)| (x, top + y)))
                    .collect(),
            }
        });

        let (node, rect) = crate::context::new_measured_leaf(leaf_layout(layout_style), measure)?;
        node_cell.set(Some(node));
        let held: TrackedChildren = held.into_iter().map(make_child).collect();
        if !held.is_empty() {
            let nodes: Vec<layout_core::NodeId> = held.iter().map(|child| child.node()).collect();
            crate::context::set_children(node, &nodes)?;
        }
        // Reads what the measure reads, so it subscribes to exactly what the measure depends on, and compares before dirtying: a signal re-set to its own value, or a color change, would otherwise cost a shaping pass and a relayout for nothing.
        let dirty_content = Rc::clone(&content_fn);
        let dirty_style = Rc::clone(&declared);
        let dirty_spans = spans_fn.clone();
        let dirty_fit = fitting;
        let measured = RefCell::new(Option::<Measured>::None);
        effect(move || {
            let next = (
                (dirty_content)(),
                (dirty_style)(),
                dirty_spans
                    .as_ref()
                    .map(|spans| spans().into_iter().map(extent_of).collect()),
                dirty_fit.as_ref().map(|fitting| fitting.watched()),
            );
            let unchanged =
                measured
                    .borrow()
                    .as_ref()
                    .is_some_and(|(content, style, spans, fit)| {
                        *content == next.0
                            && style.same_extent(&next.1)
                            && *spans == next.2
                            && *fit == next.3
                    });
            if unchanged {
                return;
            }
            *measured.borrow_mut() = Some(next);
            mark_dirty(node).ok();
        });
        let runs_token = spans_fn.clone().map(|spans| {
            crate::link::register_runs(
                node,
                Rc::new(move |run| spans().get(run).and_then(|span| span.link.clone())),
            )
        });
        let paragraph = Paragraph::new(node, rect, content_fn, drawn_spans, style);
        crate::text_selection::register(&paragraph);
        Ok(Self {
            paragraph,
            home: HomeSurface::here(),
            runs_token,
            cached_content: RefCell::new((String::new(), Arc::from(""))),
            leaf: LayoutLeaf { node, rect },
            pressed_run: None,
            link_cursor: None,
            selecting: Selecting::default(),
            gradient: None,
            shimmer: None,
            held,
        })
    }

    /// A text whose box is one line tall for the font size `style_fn` gives, and whose content `content_fn` gives.
    pub fn single_line(
        content_fn: impl Fn() -> String + 'static,
        style_fn: impl Fn() -> TextStyle + 'static,
    ) -> Result<Self, LayoutError> {
        // Asked of the surface's measurer rather than multiplied out here: a terminal draws one glyph per cell whatever size the text claims, so its answer is a cell, and a title at 32px reserving 44.8px of box for a single row of glyphs would push everything below it out of the grid.
        let height = crate::text_metrics::single_line_box(style_fn().font_size);
        Text::new(content_fn, LayoutStyle::new().height(height), style_fn)
    }

    /// Fills the glyphs with the gradient `across` lays over the box the text's lines are drawn in, handed to it as `r`, in place of the color its style names: words that run from one color into another.
    pub fn gradient(mut self, across: impl Fn(Rect) -> Gradient + 'static) -> Self {
        self.gradient = Some(Rc::new(across));
        self
    }

    /// Moves the glyphs while `shimmering` reads true, as the theme's [`loading_motion`](theme_core::ThemeTokens::loading_motion) moves a placeholder, in step with every placeholder on the surface: what says a label names work still under way ("Thinking…", a file still uploading). A pulse lightens the text's own ink and brings it back, a shimmer sends a band of it lightened across from the side the text starts at, once each [`loading_period`](theme_core::ThemeTokens::loading_period); the text rests in its ink while the person asked for less motion or the theme is still. The text is read as ever: it is a label, not a placeholder.
    pub fn shimmer(mut self, shimmering: impl Fn() -> bool + 'static) -> Self {
        self.shimmer = Some(crate::loading::Loading::new(shimmering));
        self
    }

    /// Keeps the text's layout style in step with the reactive state it was built from, as [`StyledContainer::styled_by`](crate::StyledContainer::styled_by) keeps a box's: `style` runs now and again whenever a signal it read changes. Give the constructor the same builder, so the text starts at the style it will settle on.
    pub fn styled_by(self, style: impl Fn() -> LayoutStyle + 'static) -> Self {
        crate::styled_container::style_follows(self.leaf.node, move || leaf_layout(style()));
        self
    }
}

/// The layout a text's node takes for `style`: where the box around it aligns what it holds, its lines centered by their capitals wherever it is given more height than they take.
fn leaf_layout(style: LayoutStyle) -> LayoutStyle {
    style.centers_in_its_height()
}

/// What a text does toward the selection of the block it is in: the run of presses on it, the drag a press started, the finger held on it, and the text cursor the mouse shows over it.
#[derive(Default)]
struct Selecting {
    presses: PressRun,
    drag: Option<Granularity>,
    held: Option<Held>,
    cursor: Option<crate::cursor::CursorClaim>,
}

/// A finger held on the text, from its press until it lifts: waiting on the clock, then fired.
struct Held {
    origin: (f32, f32),
    fired: Rc<Cell<bool>>,
    // Dropping it is what cancels a hold still waiting.
    _timer: Timer,
}

impl Text {
    /// The link span under `(x, y)`, with its position among the spans, found where the text is drawn.
    fn link_under(&self, x: f32, y: f32) -> Option<(usize, platform_core::Destination)> {
        let spans = self.paragraph.spans()?;
        if spans.iter().all(|span| span.link.is_none()) {
            return None;
        }
        let r = self.paragraph.set_in();
        if !r.contains(x, y) {
            return None;
        }
        let text = self.paragraph.text();
        let style = self.paragraph.style();
        let (top, _) = self.paragraph.placed(r, &text, Some(&spans), &style);
        let index = crate::text_metrics::text_index_at(
            &text,
            Some(&spans),
            r.width,
            &style,
            (x - r.x, y - r.y - top),
        )?;
        renderer_core::link_at(&spans, index).map(|(run, link)| (run, link.clone()))
    }

    /// A press, a drag and a release over the link spans: a tap on one follows it, and the pointer takes the link shape over one. Over a span something else is drawn in front of — a sibling on top, or a part a viewport has scrolled out of view — neither happens ([`crate::pointer::pointer_occluded`]). A tap a document delivered ([`Delivery::Document`]) is the run's `<a>`'s, which the document reports back (see [`Event::RunActivated`]), so it is taken here and not followed a second time.
    fn follow_runs(&mut self, event: &Event) -> EventResult {
        if !self.paragraph.has_spans() {
            return EventResult::Ignored;
        }
        match event {
            Event::PointerMoved { x, y, source, .. } => {
                let (x, y) = (*x as f32, *y as f32);
                if let Some((_, _, (ox, oy))) = self.pressed_run
                    && (x - ox).powi(2) + (y - oy).powi(2) > platform_core::TAP_SLOP.powi(2)
                {
                    self.pressed_run = None;
                }
                if matches!(source, PointerSource::Mouse) {
                    let over =
                        !crate::pointer::pointer_occluded() && self.link_under(x, y).is_some();
                    if over || self.link_cursor.is_some() {
                        self.link_cursor
                            .get_or_insert_with(|| {
                                crate::cursor::CursorClaim::new(platform_core::Cursor::Pointer)
                            })
                            .hover(crate::cursor::depth(), over);
                    }
                }
                EventResult::Ignored
            }
            Event::PointerPressed { x, y, button, .. } if follows_runs(button) => {
                match self.link_under(*x as f32, *y as f32) {
                    Some((run, _)) => {
                        self.pressed_run = Some((run, *button, (*x as f32, *y as f32)));
                        EventResult::Handled
                    }
                    None => EventResult::Ignored,
                }
            }
            Event::PointerReleased {
                x,
                y,
                button,
                delivery,
                ..
            } if follows_runs(button) => {
                let Some((pressed, by, _)) = self.pressed_run.take() else {
                    return EventResult::Ignored;
                };
                if by != *button || crate::pointer::pointer_occluded() {
                    return EventResult::Ignored;
                }
                match self.link_under(*x as f32, *y as f32) {
                    Some((run, destination)) if run == pressed => {
                        if *delivery == Delivery::Direct {
                            crate::link::follow_pressed(&destination, crate::modifiers(), *button);
                        }
                        EventResult::Handled
                    }
                    _ => EventResult::Ignored,
                }
            }
            _ => EventResult::Ignored,
        }
    }

    /// The pointer and a finger selecting the text of the block it is in (see [`crate::text_selection`]): a mouse press selects from where it lands, a run of them a word or the paragraph, Shift stretches what is selected, and dragging stretches it on, into the paragraphs around; a finger held still selects the word under it. A press is left to the boxes around, so a tap on a card of selectable text is still the card's, but the lift of a finger whose hold selected taps nothing. Nothing of this runs on a link's press, which follows it.
    fn select(&mut self, event: &Event) -> EventResult {
        match event {
            Event::PointerPressed {
                x,
                y,
                button: PointerButton::Primary,
                source,
                count,
            } => {
                let (x, y) = (*x as f32, *y as f32);
                self.selecting.drag = None;
                self.selecting.held = None;
                if !self.paragraph.set_in().contains(x, y) {
                    return EventResult::Ignored;
                }
                let presses = self.selecting.presses.take(*count);
                match source {
                    PointerSource::Mouse => {
                        let granularity = Granularity::of_presses(presses);
                        let extending = crate::keyboard::modifiers().is_shift;
                        self.selecting.drag = crate::text_selection::press(
                            &self.paragraph,
                            x,
                            y,
                            granularity,
                            extending,
                        )
                        .then_some(granularity);
                    }
                    PointerSource::Touch { .. } => self.hold(x, y),
                }
                EventResult::Ignored
            }
            Event::PointerMoved { x, y, source } => {
                let (x, y) = (*x as f32, *y as f32);
                if let Some(granularity) = self.selecting.drag {
                    crate::text_selection::drag_to(granularity);
                }
                if let Some(held) = &self.selecting.held
                    && !held.fired.get()
                    && (x - held.origin.0).hypot(y - held.origin.1) > platform_core::TAP_SLOP
                {
                    self.selecting.held = None;
                }
                if matches!(source, PointerSource::Mouse) {
                    self.show_text_cursor(x, y);
                }
                EventResult::Ignored
            }
            Event::PointerReleased {
                button: PointerButton::Primary,
                ..
            } => {
                self.selecting.drag = None;
                match self.selecting.held.take() {
                    Some(held) if held.fired.get() => EventResult::Handled,
                    _ => EventResult::Ignored,
                }
            }
            _ => EventResult::Ignored,
        }
    }

    /// Times a finger held at `(x, y)` on text a block selects: still there after the theme's [`motion_long_press`](theme_core::ThemeTokens::motion_long_press), it selects the word under it. Claims the press for that, so no box around starts timing a long press of its own.
    fn hold(&mut self, x: f32, y: f32) {
        if !crate::text_selection::takes_long_press(&self.paragraph) {
            return;
        }
        let fired = Rc::new(Cell::new(false));
        let timer = run_after(theme_core::use_theme_tokens().motion_long_press(), {
            let fired = Rc::clone(&fired);
            let paragraph = Rc::clone(&self.paragraph);
            move || {
                fired.set(true);
                crate::text_selection::press(&paragraph, x, y, Granularity::Word, false);
            }
        });
        self.selecting.held = Some(Held {
            origin: (x, y),
            fired,
            _timer: timer,
        });
        crate::press::claim_long_press();
    }

    /// Shows the text cursor while the mouse is over text a block selects, and nothing in front of it or a link under it.
    fn show_text_cursor(&mut self, x: f32, y: f32) {
        let over = self.paragraph.set_in().contains(x, y)
            && !crate::pointer::pointer_occluded()
            && self.link_under(x, y).is_none()
            && crate::text_selection::selects(&self.paragraph);
        if over || self.selecting.cursor.is_some() {
            self.selecting
                .cursor
                .get_or_insert_with(|| crate::cursor::CursorClaim::new(platform_core::Cursor::Text))
                .hover(crate::cursor::depth(), over);
        }
    }

    /// The band behind what of the text is selected, laid out as `text` is drawn in `drawn_in`.
    fn selection_band(
        &self,
        text: &str,
        spans: Option<&[Span]>,
        style: &TextStyle,
        drawn_in: Rect,
    ) -> Option<RenderNode> {
        let range = self.paragraph.selected_in(text)?;
        let laid = crate::text_selection::Laid::new(
            text.to_string(),
            spans.map(<[Span]>::to_vec),
            style.clone(),
            drawn_in.width,
            (drawn_in.x, drawn_in.y),
            drawn_in.height,
        );
        let fill = RectStyle::default().with_fill(theme_core::use_theme_tokens().selection());
        Some(RenderNode::group(
            laid.bands(range)
                .into_iter()
                .map(|band| RenderNode::rect(band, fill)),
        ))
    }
}

/// The buttons a tap on a link inside a text follows it by: the primary one, and the middle one, which asks for a view beside this one.
fn follows_runs(button: &PointerButton) -> bool {
    matches!(button, PointerButton::Primary | PointerButton::Auxiliary)
}

impl Drop for Text {
    fn drop(&mut self) {
        if let Some(token) = self.runs_token {
            crate::link::unregister_runs(self.home, self.leaf.node, token);
        }
    }
}

impl Component for Text {
    fn view(&self) -> RenderNode {
        let r = self.paragraph.set_in();
        let text: Arc<str> = {
            let new_str = self.paragraph.text();
            let mut cache = self.cached_content.borrow_mut();
            if cache.0 != new_str {
                let rc = Arc::from(new_str.as_str());
                *cache = (new_str, Arc::clone(&rc));
                rc
            } else {
                Arc::clone(&cache.1)
            }
        };
        let style = self.paragraph.style();
        // The words make room for the boxes at the size each was last placed at, which moves its rect and nothing this view reads otherwise.
        for held in &self.held {
            let _ = held.rect.map(|rect| rect.get());
        }
        let spans: Option<std::sync::Arc<[Span]>> = self.paragraph.spans().map(Arc::from);
        let (y, line_height) = self.paragraph.placed(r, &text, spans.as_deref(), &style);
        let drawn_in = Rect {
            x: 0.0,
            y,
            width: r.width,
            height: line_height,
        };
        let band = self.selection_band(&text, spans.as_deref(), &style, drawn_in);
        let style = match &self.gradient {
            Some(across) => style.with_color(Paint::Gradient(across(drawn_in))),
            None => style,
        };
        let style = match &self.shimmer {
            Some(shimmer) => shimmer.text_style(style, drawn_in, self.leaf.node),
            None => style,
        };
        let text = RenderNode::spanned_text(
            text,
            spans.unwrap_or_else(|| std::sync::Arc::from([].as_slice())),
            drawn_in,
            style,
        );
        let drawn = match band {
            Some(band) => RenderNode::group([band, text]),
            None => text,
        };
        if self.held.is_empty() {
            return self.leaf.at_layout_position(drawn);
        }
        self.leaf
            .at_layout_position_holding(drawn, self.held.iter().map(|held| held.segment.boundary()))
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let boxes = match self.held.is_empty() {
            true => EventResult::Ignored,
            false => crate::pointer::dispatch_container_event(&mut self.held, event),
        };
        // A move or a release still reaches the words, so a selection dragged across a box goes on and one pressed on the words still ends.
        let passes_on = matches!(
            event,
            Event::PointerMoved { .. } | Event::PointerReleased { .. } | Event::DragOver { .. }
        );
        if boxes == EventResult::Handled && !passes_on {
            return boxes;
        }
        let links = self.follow_runs(event);
        if links == EventResult::Handled && matches!(event, Event::PointerPressed { .. }) {
            self.selecting.drag = None;
            return links;
        }
        match (self.select(event), boxes) {
            (EventResult::Ignored, EventResult::Ignored) => links,
            _ => EventResult::Handled,
        }
    }

    fn debug_name(&self) -> &'static str {
        "Text"
    }
}

impl_leaf_widget!(Text);

#[cfg(test)]
#[path = "text.test.rs"]
mod tests;

#[cfg(test)]
#[path = "text.cell.test.rs"]
mod cell_tests;

#[cfg(test)]
#[path = "text.ruby.test.rs"]
mod ruby_tests;

#[cfg(test)]
#[path = "text.inline.test.rs"]
mod inline_tests;
