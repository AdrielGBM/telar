//! [`Text`]: the measured text leaf, optically centered in the box its parent gave it.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::Rect;
use layout_core::{LayoutError, LayoutStyle};
use platform_core::{Delivery, Event};
use reactive_core::effect;
use renderer_core::{Gradient, Paint, Span, TextStyle};
use ui_tree::{Component, EventResult, RenderNode};

use crate::cap_band::CapBandCache;
use crate::context::mark_dirty;
use crate::impl_leaf_widget;
use crate::layout_leaf::LayoutLeaf;
use crate::surface_context::HomeSurface;
use crate::text_fit::Fitting;

/// What a text was last measured from: its string, its declared style, what of its spans changes its extent, and the fit it asked for with the surface that fit read.
type Measured = (
    String,
    TextStyle,
    Option<Vec<Span>>,
    Option<(renderer_core::FontFit, geometry_core::Size)>,
);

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
    content: Rc<dyn Fn() -> String>,
    home: HomeSurface,
    // The byte ranges that restyle themselves, or `None` for a paragraph without any.
    spans: Option<Rc<dyn Fn() -> Vec<Span>>>,
    runs_token: Option<u64>,
    cached_content: RefCell<(String, Arc<str>)>,
    cap_band: CapBandCache,
    style: Rc<dyn Fn() -> TextStyle>,
    leaf: LayoutLeaf,
    pressed_run: Option<(usize, platform_core::PointerButton, (f32, f32))>,
    link_cursor: Option<crate::cursor::CursorClaim>,
    gradient: Option<Rc<dyn Fn(Rect) -> Gradient>>,
    shimmer: Option<crate::loading::Loading>,
}

/// One run of a paragraph built with [`Text::runs`]: its string, what it declares over the paragraph's style, where it links, and the reading set above it.
pub struct TextRun {
    content: Rc<dyn Fn() -> String>,
    over: Option<Rc<dyn Fn() -> renderer_core::Declared>>,
    link: Option<Rc<dyn Fn() -> Option<platform_core::Destination>>>,
    ruby: Option<Rc<dyn Fn() -> Option<String>>>,
}

impl TextRun {
    /// A run of text read from `content` each time it is drawn.
    pub fn new(content: impl Fn() -> String + 'static) -> Self {
        Self {
            content: Rc::new(content),
            over: None,
            link: None,
            ruby: None,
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
        let runs: Rc<[TextRun]> = runs.into();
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
                if run.over.is_none() && run.link.is_none() && run.ruby.is_none() {
                    continue;
                }
                let over = run.over.as_ref().map(|over| over()).unwrap_or_default();
                let mut span = Span::new(start..at, over);
                span.link = run.link.as_ref().and_then(|link| link());
                span.ruby = run.ruby.as_ref().and_then(|ruby| ruby()).map(Into::into);
                spans.push(span);
            }
            spans
        });
        Self::build(content, Some(spans), layout_style, source)
    }

    fn build(
        content_fn: Rc<dyn Fn() -> String>,
        spans_fn: Option<Rc<dyn Fn() -> Vec<Span>>>,
        layout_style: LayoutStyle,
        source: StyleSource,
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
        // The node does not exist until the leaf is registered, and that call's measure closure already reads the style, so the cell lets the style close over a node older than itself.
        let node_cell = Rc::new(std::cell::Cell::new(None::<layout_core::NodeId>));
        let in_language = |styled: Rc<dyn Fn() -> TextStyle>| -> Rc<dyn Fn() -> TextStyle> {
            let cell = Rc::clone(&node_cell);
            Rc::new(move || {
                let style = styled();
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
        let inherited = in_language({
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
            StyleSource::Complete(style_fn) => (in_language(style_fn), None),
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
        let measure = Box::new(move |input: layout_core::MeasureInput| {
            let content = (measure_content)();
            // Spans change the extent, so a box measured without them wraps differently from the text drawn into it.
            let spans = measure_spans.as_ref().map(|f| f());
            let s = match &measure_fitting {
                Some(fitting) => {
                    fitting.measured_style(&content, spans.as_deref(), input.containing_width)
                }
                None => (measure_style)(),
            };
            crate::text_metrics::measure_in(&content, spans.as_deref(), input.width, &s)
        });

        let (node, rect) = crate::context::new_measured_leaf(leaf_layout(layout_style), measure)?;
        node_cell.set(Some(node));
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
        Ok(Self {
            content: content_fn,
            home: HomeSurface::here(),
            spans: spans_fn,
            runs_token,
            cached_content: RefCell::new((String::new(), Arc::from(""))),
            cap_band: CapBandCache::default(),
            style,
            leaf: LayoutLeaf { node, rect },
            pressed_run: None,
            link_cursor: None,
            gradient: None,
            shimmer: None,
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

/// The layout a text's node takes for `style`: stretched across its parent's cross axis unless the text says where it stands, since a measured leaf left to the parent's `align_items` collapses to nothing across.
fn leaf_layout(style: LayoutStyle) -> LayoutStyle {
    style.align_self_stretch_unless_set()
}

impl Text {
    /// The leaf's box, as wide as layout made it before rounding its edges to whole pixels wherever that took some off: a line measured to fit is drawn unbroken, overhanging the rounded box by less than a pixel.
    fn set_in(&self) -> Rect {
        let r = self.leaf.rect.get();
        if r.width <= 0.0 {
            return r;
        }
        let unrounded = layout_reactive::unrounded_width(self.leaf.node).unwrap_or(r.width);
        Rect {
            width: r.width.max(unrounded),
            ..r
        }
    }

    /// Where the text sits inside a box `r`, as `(top, height)`: its whole line box drawn, its spans and the room their readings take included, with the cap band of its style centered in the box (see [`CapBandCache::top_in`]).
    fn placed(&self, r: Rect, text: &str, spans: Option<&[Span]>, style: &TextStyle) -> (f32, f32) {
        let (_, text_height) = crate::text_metrics::measure_text(text, spans, r.width, style);
        (
            self.cap_band.top_in(r.height, text_height, style),
            text_height,
        )
    }

    /// The link span under `(x, y)`, with its position among the spans, found where the text is drawn.
    fn link_under(&self, x: f32, y: f32) -> Option<(usize, platform_core::Destination)> {
        let spans = (self.spans.as_ref()?)();
        if spans.iter().all(|span| span.link.is_none()) {
            return None;
        }
        let r = self.set_in();
        if !r.contains(x, y) {
            return None;
        }
        let text = (self.content)();
        let style = (self.style)();
        let (top, _) = self.placed(r, &text, Some(&spans), &style);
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
        if self.spans.is_none() {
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
                if matches!(source, platform_core::PointerSource::Mouse) {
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
}

/// The buttons a tap on a link inside a text follows it by: the primary one, and the middle one, which asks for a view beside this one.
fn follows_runs(button: &platform_core::PointerButton) -> bool {
    matches!(
        button,
        platform_core::PointerButton::Primary | platform_core::PointerButton::Auxiliary
    )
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
        let r = self.set_in();
        let text: Arc<str> = {
            let new_str = (self.content)();
            let mut cache = self.cached_content.borrow_mut();
            if cache.0 != new_str {
                let rc = Arc::from(new_str.as_str());
                *cache = (new_str, Arc::clone(&rc));
                rc
            } else {
                Arc::clone(&cache.1)
            }
        };
        let style = (self.style)();
        let spans: Option<std::sync::Arc<[Span]>> =
            self.spans.as_ref().map(|f| std::sync::Arc::from(f()));
        let (y, line_height) = self.placed(r, &text, spans.as_deref(), &style);
        let drawn_in = Rect {
            x: 0.0,
            y,
            width: r.width,
            height: line_height,
        };
        let style = match &self.gradient {
            Some(across) => style.with_color(Paint::Gradient(across(drawn_in))),
            None => style,
        };
        let style = match &self.shimmer {
            Some(shimmer) => shimmer.text_style(style, drawn_in, self.leaf.node),
            None => style,
        };
        self.leaf.at_layout_position(RenderNode::spanned_text(
            text,
            spans.unwrap_or_else(|| std::sync::Arc::from([].as_slice())),
            drawn_in,
            style,
        ))
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.follow_runs(event)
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
