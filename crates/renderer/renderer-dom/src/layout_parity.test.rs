//! Where Taffy put a box, against where the browser puts it from the same style.
//!
//! This backend's whole claim is that the two agree: Taffy computes the rects that hit-testing, scrolling and every anchored overlay read, while CSS is what actually positions the elements a person sees. Nothing forces them to be the same answer — `LayoutStyle::to_css` is a second statement of the style, and every property it forgets, spells differently or resolves the other way is a box drawn somewhere its own framework does not believe it is.
//!
//! So the tree here is built twice from one style: once in the layout engine, and once in a document. The rects Taffy computed ride into the frame on each element and the reconciler writes them out beside the elements it creates; what is compared is that attribute against `getBoundingClientRect`.
//!
//! Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test` — see the crate README.

#![cfg(target_arch = "wasm32")]

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::{Rect, Size};
use i18n_core::Direction;
use layout_core::{
    AlignItems, AvailableSpace, JustifyContent, LayoutEngine, LayoutStyle, MeasureInput, NodeId,
    SizeDimension, TemplateTrack,
};
use renderer_core::{
    BorderRadius, Color, DrawCommand, Element, ElementId, FontFit, RenderBackend, Role, Semantics,
    TextLength, TextMetrics, TextStyle, TextWrap,
};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// How far apart the two answers may be.
///
/// Taffy rounds a finished layout to whole pixels; a browser lays out in fractions of one and reports them. A third of a pixel of disagreement over a `1fr` split is that rounding and nothing else. Every mistake this test exists to catch is off by the whole of whatever was dropped — a padding counted twice, a gap the browser never heard about, an absolute child that escaped its parent — and none of them lands under a pixel.
const TOLERANCE: f32 = 1.0;

const SURFACE: (f32, f32) = (800.0, 600.0);

/// A box and what is inside it, before either engine has seen it.
struct Spec {
    style: LayoutStyle,
    children: Vec<Spec>,
    /// A leaf that measures a string, as a `text` does: Taffy asks the document's measurer, the browser lays the glyphs out itself.
    text: Option<(String, Styled)>,
    /// What the box means, which decides the element a document makes of it.
    semantics: fn() -> Semantics,
}

/// A text's style: given, or fitted to a width as `font_size:fit(…)` asks, at the size its measure found.
#[derive(Clone)]
enum Styled {
    Given(Box<TextStyle>),
    Fitted {
        fit: FontFit,
        at: Rc<dyn Fn(f32) -> TextStyle>,
        size: Rc<Cell<f32>>,
    },
}

impl Styled {
    fn style(&self) -> TextStyle {
        match self {
            Styled::Given(style) => (**style).clone(),
            Styled::Fitted { at, size, .. } => at(size.get()).with_text_wrap(TextWrap::NoWrap),
        }
    }

    /// Resolves a fit for a box holding the text `containing_width` wide, as the text widget does in its measure.
    fn fit_into(&self, text: &str, containing_width: Option<f32>) {
        let Styled::Fitted { fit, at, size } = self else {
            return;
        };
        let surface = Size::new(SURFACE.0, SURFACE.1);
        if let Some((width, max_height)) = fit.target(16.0, surface, containing_width)
            && let Some(fitted) =
                CanvasTextMetrics.fitted_size(text, None, width, max_height, &**at)
        {
            size.set(fitted);
        }
    }
}

fn a_box(style: LayoutStyle) -> Spec {
    Spec {
        style,
        children: Vec::new(),
        text: None,
        semantics: Semantics::group,
    }
}

fn holding(style: LayoutStyle, children: Vec<Spec>) -> Spec {
    Spec {
        style,
        children,
        text: None,
        semantics: Semantics::group,
    }
}

fn text_leaf(text: &str, style: TextStyle) -> Spec {
    Spec {
        style: LayoutStyle::new(),
        children: Vec::new(),
        text: Some((text.to_owned(), Styled::Given(Box::new(style)))),
        semantics: Semantics::group,
    }
}

/// A text sized by `fit`, its style at a size given by `at`.
fn fitted_leaf(text: &str, fit: FontFit, at: impl Fn(f32) -> TextStyle + 'static) -> Spec {
    Spec {
        style: LayoutStyle::new(),
        children: Vec::new(),
        text: Some((
            text.to_owned(),
            Styled::Fitted {
                fit,
                at: Rc::new(at),
                size: Rc::new(Cell::new(16.0)),
            },
        )),
        semantics: Semantics::group,
    }
}

/// A canvas's box: a document draws it as an `<svg>`, which a browser sizes as a replaced element.
fn drawing(style: LayoutStyle) -> Spec {
    Spec {
        semantics: Semantics::drawing,
        ..a_box(style)
    }
}

fn sized(width: f32, height: f32) -> Spec {
    a_box(LayoutStyle::new().width(width).height(height))
}

/// The tree as the engine now knows it, kept because the engine tells nobody who a node's children are.
struct Built {
    node: NodeId,
    children: Vec<Built>,
    text: Option<(String, Styled)>,
    semantics: fn() -> Semantics,
}

fn build(engine: &mut LayoutEngine, spec: Spec) -> Built {
    if let Some((text, style)) = spec.text {
        let (measured, styled) = (text.clone(), style.clone());
        let node = engine
            .new_measured_leaf(
                spec.style,
                Box::new(move |input: MeasureInput| {
                    styled.fit_into(&measured, input.containing_width);
                    let with = styled.style();
                    match input.width {
                        AvailableSpace::Definite(width) => CanvasTextMetrics
                            .measure(&measured, None, width, &with)
                            .into(),
                        AvailableSpace::MaxContent => CanvasTextMetrics
                            .measure(&measured, None, 1.0e6, &with)
                            .into(),
                        AvailableSpace::MinContent => {
                            CanvasTextMetrics.min_content(&measured, None, &with).into()
                        }
                    }
                }),
            )
            .expect("the engine took the leaf");
        return Built {
            node,
            children: Vec::new(),
            text: Some((text, style)),
            semantics: spec.semantics,
        };
    }
    let children: Vec<Built> = spec
        .children
        .into_iter()
        .map(|child| build(engine, child))
        .collect();
    let ids: Vec<NodeId> = children.iter().map(|child| child.node).collect();
    let node = engine
        .new_container(spec.style, &ids)
        .expect("the engine took the style");
    Built {
        node,
        children,
        text: None,
        semantics: spec.semantics,
    }
}

/// The frame a widget tree would have emitted for these boxes: an element apiece, carrying the CSS it asked for and the rect Taffy gave it.
fn frame(engine: &LayoutEngine, built: &Built, origin: (f32, f32), out: &mut Vec<DrawCommand>) {
    let local = engine.layout(built.node).expect("the node was laid out");
    let rect = Rect::new(
        origin.0 + local.x,
        origin.1 + local.y,
        local.width,
        local.height,
    );
    let css = engine
        .declared_style(built.node)
        .expect("the node kept its style")
        .to_css(engine.direction(), engine.surface_size(), engine.grid());
    out.push(DrawCommand::PushElement {
        element: Arc::new(Element::new(
            ElementId(built.node.into()),
            (built.semantics)(),
            css.into_string(),
            rect,
        )),
    });
    if let Some((text, style)) = &built.text {
        out.push(DrawCommand::Text {
            text: Arc::from(text.as_str()),
            spans: None,
            rect: Rect::new(0.0, 0.0, rect.width, rect.height),
            style: Arc::new(style.style()),
        });
    }
    for child in &built.children {
        frame(engine, child, (rect.x, rect.y), out);
    }
    out.push(DrawCommand::PopElement);
}

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

/// An element to mount the frame in, sized to the surface the layout was computed for.
fn host() -> web_sys::HtmlElement {
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    let style = host.style();
    let _ = style.set_property("width", &format!("{}px", SURFACE.0));
    let _ = style.set_property("height", &format!("{}px", SURFACE.1));
    let _ = style.set_property("overflow", "hidden");
    // What the reconciler reads to write each box's computed rect out beside it, which is the whole of what this test compares against.
    let _ = host.set_attribute("data-telar-audit", "");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    host
}

/// Every box the frame left in the document, as (what Taffy computed, what the browser laid out) in the host's own coordinates.
fn placements(host: &web_sys::HtmlElement) -> Vec<(Rect, Rect)> {
    let origin = host.get_bounding_client_rect();
    let boxes = host
        .query_selector_all("[data-telar-rect]")
        .expect("the audit attribute is a valid selector");
    (0..boxes.length())
        .filter_map(|index| boxes.item(index))
        .filter_map(|node| node.dyn_into::<web_sys::Element>().ok())
        .map(|element| {
            let declared = element
                .get_attribute("data-telar-rect")
                .expect("the node matched on having one");
            let numbers: Vec<f32> = declared
                .split_whitespace()
                .map(|value| value.parse().expect("the audit writes four numbers"))
                .collect();
            let computed = Rect::new(numbers[0], numbers[1], numbers[2], numbers[3]);
            let laid_out = element.get_bounding_client_rect();
            let shown = Rect::new(
                (laid_out.x() - origin.x()) as f32,
                (laid_out.y() - origin.y()) as f32,
                laid_out.width() as f32,
                laid_out.height() as f32,
            );
            (computed, shown)
        })
        .collect()
}

fn agree(case: &str, placements: &[(Rect, Rect)]) {
    assert!(
        !placements.is_empty(),
        "{case}: the frame put no boxes in the document"
    );
    for (index, (computed, shown)) in placements.iter().enumerate() {
        for (edge, expected, got) in [
            ("x", computed.x, shown.x),
            ("y", computed.y, shown.y),
            ("width", computed.width, shown.width),
            ("height", computed.height, shown.height),
        ] {
            assert!(
                (expected - got).abs() <= TOLERANCE,
                "{case}: box {index} {edge} — taffy says {expected}, the browser says {got} \
                 (taffy {computed:?}, browser {shown:?})"
            );
        }
    }
}

/// Lays `root` out both ways and asserts every box came out in the same place.
fn parity(case: &str, direction: Direction, root: Spec) {
    parity_over(case, direction, root, 1);
}

/// The same, over `frames` renders of one unchanged frame — so the reconcile that *reuses* an element is held to the placement the one that created it got.
fn parity_over(case: &str, direction: Direction, root: Spec, frames: usize) {
    let mut engine = LayoutEngine::new();
    engine.set_direction(direction);
    engine.set_surface_size(Size::new(SURFACE.0, SURFACE.1));
    let built = build(&mut engine, root);
    engine
        .compute_layout(
            built.node,
            AvailableSpace::Definite(SURFACE.0),
            AvailableSpace::Definite(SURFACE.1),
        )
        .expect("the tree laid out");
    let mut commands = Vec::new();
    frame(&engine, &built, (0.0, 0.0), &mut commands);

    let host = host();
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    for pass in 1..=frames {
        renderer
            .render_frame(&commands, None)
            .expect("the frame reconciled");
        agree(&format!("{case} (frame {pass})"), &placements(&host));
    }
    host.remove();
}

/// The surface's own box, which an application computes and places itself.
fn surface(style: LayoutStyle, children: Vec<Spec>) -> Spec {
    holding(style.width(SURFACE.0).height(SURFACE.1), children)
}

/// Taffy's size is the border box and CSS's default is not, so a padded box comes out wider than it was computed unless `box-sizing` is stated. Left out, every box below the first drifted further down the page than the rect hit-testing reads.
#[wasm_bindgen_test]
fn padding_stays_inside_the_box_it_was_asked_for() {
    parity(
        "a padded row of fixed boxes",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_row().padding_all(24.0).gap(12.0),
            vec![sized(120.0, 80.0), sized(200.0, 80.0), sized(60.0, 80.0)],
        ),
    );
}

#[wasm_bindgen_test]
fn growth_splits_the_leftover_space() {
    parity(
        "a row of grown boxes",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_row().gap(16.0),
            vec![
                a_box(LayoutStyle::new().flex_grow(1.0).height(40.0)),
                a_box(LayoutStyle::new().flex_grow(2.0).height(40.0)),
                a_box(
                    LayoutStyle::new()
                        .width(100.0)
                        .flex_shrink(0.0)
                        .height(40.0),
                ),
            ],
        ),
    );
}

#[wasm_bindgen_test]
fn a_column_stacks_by_its_gap() {
    parity(
        "a column",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_column().gap_y(20.0).gap_x(4.0),
            vec![sized(300.0, 50.0), sized(300.0, 90.0), sized(300.0, 10.0)],
        ),
    );
}

#[wasm_bindgen_test]
fn alignment_puts_a_short_box_where_it_says() {
    parity(
        "centered and spaced",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .flex_row()
                .align_items(AlignItems::CENTER)
                .justify_content(JustifyContent::SPACE_BETWEEN)
                .padding_all(16.0),
            vec![sized(80.0, 40.0), sized(80.0, 120.0), sized(80.0, 200.0)],
        ),
    );
}

#[wasm_bindgen_test]
fn a_grid_places_every_track() {
    parity(
        "a three-column grid",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .display_grid()
                .grid_template_columns(vec![TemplateTrack::repeat(3, TemplateTrack::fr(1.0))])
                .gap(10.0)
                .padding_all(12.0),
            (0..6)
                .map(|_| a_box(LayoutStyle::new().height(70.0)))
                .collect(),
        ),
    );
}

/// What `grid cols:"fit 150"` compiles to, and the case that made the sandbox stack one card per row.
#[wasm_bindgen_test]
fn an_auto_fitting_grid_agrees_on_how_many_fitted() {
    parity(
        "an auto-fit grid",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .display_grid()
                .grid_template_columns(vec![TemplateTrack::fit(TemplateTrack::minmax(
                    TemplateTrack::px(150.0),
                    TemplateTrack::fr(1.0),
                ))])
                .gap(16.0),
            (0..7)
                .map(|_| a_box(LayoutStyle::new().height(60.0)))
                .collect(),
        ),
    );
}

#[wasm_bindgen_test]
fn a_spanning_cell_covers_the_tracks_it_claims() {
    parity(
        "a grid with a span",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .display_grid()
                .grid_template_columns(vec![TemplateTrack::repeat(4, TemplateTrack::fr(1.0))])
                .gap(8.0),
            vec![
                a_box(LayoutStyle::new().height(50.0).grid_column_span(2)),
                a_box(LayoutStyle::new().height(50.0)),
                a_box(LayoutStyle::new().height(50.0)),
            ],
        ),
    );
}

/// Taffy resolves an absolute child against its parent node; a document resolves it against the nearest *positioned* ancestor, and a `static` box is not one. Left alone, a slider's fill escaped to the page and came out window-height.
#[wasm_bindgen_test]
fn an_absolute_child_stays_inside_the_box_that_holds_it() {
    parity(
        "an overlay pinned to its parent",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_column().padding_all(30.0),
            vec![holding(
                LayoutStyle::new().width(400.0).height(200.0),
                vec![
                    a_box(LayoutStyle::new().absolute_fill()),
                    a_box(
                        LayoutStyle::new()
                            .absolute()
                            .inset_top(12.0)
                            .inset_start(SizeDimension::Px(20.0))
                            .width(60.0)
                            .height(60.0),
                    ),
                ],
            )],
        ),
    );
}

#[wasm_bindgen_test]
fn a_grid_track_sized_by_the_surface_is_the_same_width_in_both() {
    parity(
        "surface grid tracks",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .display_grid()
                .padding_all(20.0)
                .gap(10.0)
                .grid_template_columns(vec![
                    TemplateTrack::length(SizeDimension::SurfaceWidth(0.2)),
                    TemplateTrack::fr(1.0),
                    TemplateTrack::minmax(
                        TemplateTrack::length(SizeDimension::SurfaceMin(0.1)),
                        TemplateTrack::fr(1.0),
                    ),
                ]),
            vec![
                a_box(LayoutStyle::new().height(40.0)),
                a_box(LayoutStyle::new().height(40.0)),
                a_box(LayoutStyle::new().height(40.0)),
            ],
        ),
    );
}

/// A fraction of the surface reaches the document as the pixels the engine resolved it to, so a box nested inside padding still takes its share of the whole surface rather than of its parent.
#[wasm_bindgen_test]
fn surface_fractions_resolve_against_the_surface_in_both() {
    parity(
        "surface fractions",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .flex_column()
                .padding_all(SizeDimension::SurfaceMin(0.05))
                .gap(SizeDimension::SurfaceHeight(0.02)),
            vec![
                holding(
                    LayoutStyle::new()
                        .flex_row()
                        .padding_start(SizeDimension::SurfaceWidth(0.02))
                        .height(SizeDimension::SurfaceHeight(0.2)),
                    vec![sized(40.0, 20.0)],
                ),
                a_box(
                    LayoutStyle::new()
                        .width(SizeDimension::SurfaceWidth(0.5))
                        .height(SizeDimension::SurfaceMax(0.05)),
                ),
            ],
        ),
    );
}

#[wasm_bindgen_test]
fn percentages_resolve_against_the_same_parent() {
    parity(
        "percentage sizes",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_column().padding_all(40.0),
            vec![holding(
                LayoutStyle::new()
                    .width(SizeDimension::Percent(0.5))
                    .height(SizeDimension::Percent(0.25))
                    .padding_all(24.0),
                vec![a_box(
                    LayoutStyle::new()
                        .width(SizeDimension::Percent(1.0))
                        .height(20.0),
                )],
            )],
        ),
    );
}

/// A divergence this test found and neither this crate nor the CSS it writes can fix: taffy places a **block** container's children at half its resolved percentage padding.
///
/// It reports the padding correctly — `Layout::padding` comes back 72 for `10%` of a 720px containing block, and the box's own content width is sized from that 72 — and then puts the first child at 36. Its flex and grid algorithms both place it at 72, which is what CSS says and what the browser does, so this is taffy disagreeing with itself rather than with the web.
///
/// Left as a failing case on purpose: writing the wrong offset into an assertion would make the bug the specification. It is upstream's to fix, and un-ignoring this is how the fix gets noticed. It is not a web problem either — `LayoutStyle::new()` is a block box, so `pad:10%` misplaces its content on the desktop and in the terminal too; the browser is only what made it visible.
#[wasm_bindgen_test]
#[ignore = "taffy places a block container's children at half its percentage padding"]
fn percentage_padding_puts_the_content_where_it_reserved_room_for_it() {
    parity(
        "percentage padding",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_column().padding_all(40.0),
            vec![holding(
                LayoutStyle::new()
                    .width(SizeDimension::Percent(0.5))
                    .height(SizeDimension::Percent(0.25))
                    .padding_all(SizeDimension::Percent(0.1)),
                vec![a_box(
                    LayoutStyle::new()
                        .width(SizeDimension::Percent(1.0))
                        .height(20.0),
                )],
            )],
        ),
    );
}

#[wasm_bindgen_test]
fn bounds_hold_a_grown_box_back() {
    parity(
        "min and max",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_row().gap(10.0),
            vec![
                a_box(
                    LayoutStyle::new()
                        .flex_grow(1.0)
                        .max_width(150.0)
                        .height(40.0),
                ),
                a_box(
                    LayoutStyle::new()
                        .flex_grow(1.0)
                        .min_width(400.0)
                        .height(40.0),
                ),
                a_box(LayoutStyle::new().flex_grow(1.0).height(40.0)),
            ],
        ),
    );
}

#[wasm_bindgen_test]
fn a_wrapped_row_breaks_on_the_same_box() {
    parity(
        "a wrapping row",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_row().flex_wrap().gap(24.0),
            (0..9)
                .map(|_| a_box(LayoutStyle::new().width(180.0).height(60.0)))
                .collect(),
        ),
    );
}

#[wasm_bindgen_test]
fn an_aspect_ratio_gives_the_same_second_side() {
    parity(
        "an aspect ratio",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_row().gap(12.0),
            vec![
                a_box(LayoutStyle::new().width(240.0).aspect_ratio(16.0 / 9.0)),
                a_box(LayoutStyle::new().height(120.0).aspect_ratio(1.0)),
            ],
        ),
    );
}

/// A canvas is an `<svg>` in a document, and a browser stretches a replaced element between its insets only once its size is written down: left `auto`, an `absolute:fill` canvas came out 300 by 150 in the corner of the box it was meant to cover.
#[wasm_bindgen_test]
fn a_drawing_pinned_by_its_insets_covers_what_they_pin_it_to() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        parity(
            &format!("drawings pinned to their parent ({direction:?})"),
            direction,
            surface(
                LayoutStyle::new().flex_column().padding_all(30.0),
                vec![holding(
                    LayoutStyle::new()
                        .width(640.0)
                        .height(480.0)
                        .padding_all(10.0),
                    vec![
                        drawing(LayoutStyle::new().absolute_fill()),
                        drawing(
                            LayoutStyle::new()
                                .absolute()
                                .inset_top(SizeDimension::Percent(0.1))
                                .inset_bottom(24.0)
                                .inset_start(SizeDimension::Px(40.0))
                                .inset_end(SizeDimension::Px(16.0))
                                .margin_inline_start(SizeDimension::Px(8.0))
                                .margin_block_end(SizeDimension::Px(4.0)),
                        ),
                        drawing(LayoutStyle::new().absolute_fill().width(200.0)),
                        drawing(LayoutStyle::new().absolute_fill().aspect_ratio(4.0)),
                    ],
                )],
            ),
        );
    }
}

/// A logical edge is resolved once, by the same `resolve` the layout pass runs — so what the browser is told is already physical and needs no `dir` of its own. If the two ever resolved separately, this is the case that would come apart.
#[wasm_bindgen_test]
fn an_rtl_row_starts_at_the_right_in_both() {
    parity(
        "a right-to-left row",
        Direction::Rtl,
        surface(
            LayoutStyle::new()
                .flex_row()
                .gap(12.0)
                .padding_start(SizeDimension::Px(48.0))
                .padding_end(SizeDimension::Px(8.0)),
            vec![sized(100.0, 40.0), sized(140.0, 40.0), sized(60.0, 40.0)],
        ),
    );
}

/// Nothing here is exotic; what is being asked is whether four levels of padding, gap and growth accumulate the same way twice. A per-level error of one pixel is invisible at the top and obvious at the bottom.
#[wasm_bindgen_test]
fn a_deep_tree_does_not_drift() {
    let leaf = || a_box(LayoutStyle::new().flex_grow(1.0).height(30.0));
    let inner = || {
        holding(
            LayoutStyle::new().flex_row().gap(6.0).padding_all(6.0),
            vec![leaf(), leaf(), leaf()],
        )
    };
    let middle = || {
        holding(
            LayoutStyle::new().flex_column().gap(10.0).padding_all(14.0),
            vec![inner(), inner()],
        )
    };
    parity(
        "four levels deep",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_column().gap(18.0).padding_all(22.0),
            vec![middle(), middle(), middle()],
        ),
    );
}

/// The reconcile reuses the element it made last frame and writes only what changed. A box that is right when it is created and wrong when it is kept is the failure this backend's whole design risks.
#[wasm_bindgen_test]
fn a_reused_element_stays_where_it_was_put() {
    parity_over(
        "three renders of one frame",
        Direction::Ltr,
        surface(
            LayoutStyle::new().flex_row().gap(12.0).padding_all(20.0),
            vec![
                a_box(LayoutStyle::new().flex_grow(1.0).height(80.0)),
                holding(
                    LayoutStyle::new().flex_column().gap(8.0).width(220.0),
                    vec![sized(180.0, 40.0), sized(180.0, 40.0)],
                ),
            ],
        ),
        3,
    );
}

/// The viewport a sticky case is scrolled in, which is not the surface: sticking is relative to the nearest scroll container, and the surface's own box never scrolls.
const VIEWPORT: (f32, f32) = (400.0, 300.0);

/// An id no layout node is given, for the scroll viewport the content is shown through.
const VIEWPORT_ID: u64 = u64::MAX - 1;

/// A box whose paint is clipped to it, as `clip` asks.
struct Clipped(Vec<NodeId>);

/// The frame for scroll content: the rects are the ones the engine placed for `view`, sticky displacement included, and each box in `clipped` cuts its content as a `clip` does.
fn content_frame(
    engine: &LayoutEngine,
    built: &Built,
    rects: &rustc_hash::FxHashMap<NodeId, Rect>,
    clipped: &Clipped,
    out: &mut Vec<DrawCommand>,
) {
    let rect = rects[&built.node];
    let css = engine
        .declared_style(built.node)
        .expect("the node kept its style")
        .to_css(engine.direction(), engine.surface_size(), engine.grid());
    out.push(DrawCommand::PushElement {
        element: Arc::new(Element::new(
            ElementId(built.node.into()),
            (built.semantics)(),
            css.into_string(),
            rect,
        )),
    });
    let clips = clipped.0.contains(&built.node);
    if clips {
        out.push(DrawCommand::PushClip {
            rect,
            radius: BorderRadius::zero(),
        });
    }
    for child in &built.children {
        content_frame(engine, child, rects, clipped, out);
    }
    if clips {
        out.push(DrawCommand::PopClip);
    }
    out.push(DrawCommand::PopElement);
}

async fn settled() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = web_sys::window()
            .expect("a window")
            .request_animation_frame(&resolve);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// Lays `content` out as a scroll's content, scrolls it to `scrolled` both ways — the engine through its sticky view, the browser through `scrollTop` on the native `position: sticky` the CSS asked for — and asserts every box is shown in the same place.
async fn sticky_parity(
    case: &str,
    content: Spec,
    clipped: impl Fn(&Built) -> Clipped,
    scrolled: f32,
) {
    let mut engine = LayoutEngine::new();
    engine.set_surface_size(Size::new(SURFACE.0, SURFACE.1));
    let built = build(&mut engine, content);
    engine
        .compute_layout(
            built.node,
            AvailableSpace::Definite(VIEWPORT.0),
            AvailableSpace::MaxContent,
        )
        .expect("the content laid out");
    let mut rects = rustc_hash::FxHashMap::default();
    engine
        .walk_in_view(
            built.node,
            Rect::new(0.0, scrolled, VIEWPORT.0, VIEWPORT.1),
            &mut |node, rect| {
                rects.insert(node, rect);
                true
            },
        )
        .expect("the content was walked");

    let viewport = Rect::new(0.0, 0.0, VIEWPORT.0, VIEWPORT.1);
    let mut commands = vec![
        DrawCommand::PushElement {
            element: Arc::new(Element::new(
                ElementId(VIEWPORT_ID),
                Semantics::of(Role::ScrollArea),
                format!("width:{}px;height:{}px;", VIEWPORT.0, VIEWPORT.1),
                viewport,
            )),
        },
        DrawCommand::PushClip {
            rect: viewport,
            radius: BorderRadius::zero(),
        },
    ];
    content_frame(&engine, &built, &rects, &clipped(&built), &mut commands);
    commands.push(DrawCommand::PopClip);
    commands.push(DrawCommand::PopElement);

    let host = host();
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    renderer
        .render_frame(&commands, None)
        .expect("the frame reconciled");
    let scroller = host
        .query_selector("[data-telar-rect]")
        .ok()
        .flatten()
        .expect("the viewport is in the document");
    scroller.set_scroll_top(scrolled as i32);
    settled().await;
    assert_eq!(
        scroller.scroll_top() as f32,
        scrolled,
        "{case}: the browser scrolled as far as the engine did"
    );

    let shown: Vec<(Rect, Rect)> = placements(&host)
        .into_iter()
        .skip(1)
        .map(|(computed, shown)| {
            let on_screen = Rect::new(
                computed.x,
                computed.y - scrolled,
                computed.width,
                computed.height,
            );
            (on_screen, shown)
        })
        .collect();
    agree(&format!("{case} (scrolled {scrolled})"), &shown);
    host.remove();
}

/// A 100px header, a 600px section whose padded content holds a 40px `bar` `before` px down, and 1000px after it.
fn sectioned(bar: LayoutStyle, before: f32) -> Spec {
    holding(
        LayoutStyle::new().flex_column().width(VIEWPORT.0),
        vec![
            sized(VIEWPORT.0, 100.0),
            holding(
                LayoutStyle::new()
                    .flex_column()
                    .height(600.0)
                    .padding_top(20.0)
                    .padding_bottom(10.0),
                vec![
                    sized(VIEWPORT.0, before),
                    holding(bar.height(40.0).padding_all(6.0), vec![sized(60.0, 20.0)]),
                    sized(VIEWPORT.0, 60.0),
                ],
            ),
            sized(VIEWPORT.0, 1000.0),
        ],
    )
}

fn nothing_clipped(_: &Built) -> Clipped {
    Clipped(Vec::new())
}

/// Before the viewport reaches it, while it is pinned, and once its section has scrolled away and taken it along.
#[wasm_bindgen_test]
async fn a_sticky_header_is_held_where_the_browser_holds_it() {
    for scrolled in [0.0, 250.0, 700.0] {
        sticky_parity(
            "a header stuck to the top",
            sectioned(LayoutStyle::new().sticky().inset_top(12.0), 0.0),
            nothing_clipped,
            scrolled,
        )
        .await;
    }
}

#[wasm_bindgen_test]
async fn a_sticky_footer_is_lifted_to_the_bottom_edge() {
    for scrolled in [0.0, 200.0, 500.0] {
        sticky_parity(
            "a box stuck to the bottom",
            sectioned(LayoutStyle::new().sticky().inset_bottom(8.0), 400.0),
            nothing_clipped,
            scrolled,
        )
        .await;
    }
}

/// A percentage inset is a fraction of the scrollport in CSS and of the view in the engine, which are the same box.
#[wasm_bindgen_test]
async fn a_percentage_inset_is_of_the_viewport_in_both() {
    sticky_parity(
        "a header stuck a tenth of the way down",
        sectioned(
            LayoutStyle::new()
                .sticky()
                .inset_top(SizeDimension::Percent(0.1)),
            0.0,
        ),
        nothing_clipped,
        300.0,
    )
    .await;
}

/// A clip between the sticky box and the viewport: written as `overflow: hidden` it would be the scroll container the box sticks to, and it never scrolls.
#[wasm_bindgen_test]
async fn a_clip_above_a_sticky_box_does_not_capture_it() {
    sticky_parity(
        "a header inside a clipped section",
        sectioned(LayoutStyle::new().sticky().inset_top(0.0), 0.0),
        |built| Clipped(vec![built.children[1].node]),
        250.0,
    )
    .await;
}

/// A display line: one word at a size that fills the width, on one line, with a line box shorter than the glyphs and tracking pulled in. Where a heading of this kind sits is what every box under it is laid out from, so the two engines must agree on its box at every size a page uses.
fn display(size: f32, line_height: f32, tracking_em: f32) -> TextStyle {
    TextStyle::new(size, Color::BLACK)
        .with_text_wrap(TextWrap::NoWrap)
        .with_line_height(line_height)
        .with_letter_spacing(tracking_em * size)
}

#[wasm_bindgen_test]
fn a_display_line_takes_the_same_box_in_both_at_every_size() {
    for size in [120.0, 200.0, 280.0, 400.0] {
        parity(
            &format!("a {size}px display line"),
            Direction::Ltr,
            surface(
                LayoutStyle::new()
                    .flex_column()
                    .align_items(AlignItems::START),
                vec![text_leaf("ADRIEL", display(size, 0.85, -0.04))],
            ),
        );
    }
}

#[wasm_bindgen_test]
fn a_line_box_shorter_than_its_glyphs_stacks_by_the_line_box() {
    parity(
        "two display lines under a tight line box",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .flex_column()
                .align_items(AlignItems::START),
            vec![
                text_leaf("ADRIEL", display(160.0, 0.8, -0.02)),
                text_leaf("BARRIENTOS", display(96.0, 0.9, 0.0)),
                sized(200.0, 20.0),
            ],
        ),
    );
}

#[wasm_bindgen_test]
fn tracking_opened_wide_moves_what_follows_by_the_same_amount() {
    parity(
        "a row of tracked display words",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .flex_row()
                .align_items(AlignItems::START)
                .gap(12.0),
            vec![
                text_leaf("A", display(200.0, 1.0, 0.2)),
                text_leaf("IB", display(200.0, 1.0, -0.06)),
                sized(40.0, 40.0),
            ],
        ),
    );
}

/// A line fitted to a share of its column, as `font_size:fit(60%)` asks: the size is found by measuring through the document's own measurer, so the box Taffy gives the line, the box the browser lays the glyphs out in at the size it is handed, and the width asked for must all be the same.
#[wasm_bindgen_test]
fn a_fitted_display_line_takes_its_share_in_both() {
    for (padding, share, tracking) in [(40.0, 0.6, -0.04), (16.0, 0.92, 0.04), (120.0, 0.48, 0.0)] {
        let fitted = fitted_leaf("BARRIENTOS", FontFit::containing(share), move |size| {
            display(size, 0.84, tracking)
        });
        let Some((_, styled)) = &fitted.text else {
            unreachable!("a fitted leaf is a text")
        };
        let styled = styled.clone();
        let case = format!("a line fitted to {share} of a column padded {padding}");
        parity(
            &case,
            Direction::Ltr,
            surface(
                LayoutStyle::new()
                    .flex_column()
                    .align_items(AlignItems::START)
                    .padding_all(padding),
                vec![fitted, sized(200.0, 20.0)],
            ),
        );
        let target = share * (SURFACE.0 - 2.0 * padding);
        let style = styled.style();
        let drawn = CanvasTextMetrics
            .measure("BARRIENTOS", None, 1.0e6, &style)
            .0;
        assert!(
            (drawn - target).abs() <= TOLERANCE,
            "{case}: the line is {drawn} wide at {}px, asked for {target}",
            style.font_size
        );
    }
}

/// A fitted line in capitals is fitted by its capitals: the measure cases the string before it solves for the size, so the box Taffy gives the line, the box the browser lays the transformed glyphs out in, and the share asked for agree, `ß` turned `SS` included.
#[wasm_bindgen_test]
fn a_fitted_cased_line_takes_its_share_in_both() {
    let fitted = fitted_leaf("straße", FontFit::containing(0.6), |size| {
        display(size, 0.84, 0.02).with_text_case(renderer_core::TextCase::Upper)
    });
    let Some((_, styled)) = &fitted.text else {
        unreachable!("a fitted leaf is a text")
    };
    let styled = styled.clone();
    parity(
        "a cased line fitted to 0.6 of a column",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .flex_column()
                .align_items(AlignItems::START)
                .padding_all(40.0),
            vec![fitted, sized(200.0, 20.0)],
        ),
    );
    let target = 0.6 * (SURFACE.0 - 80.0);
    let style = styled
        .style()
        .with_text_case(renderer_core::TextCase::AsWritten);
    let drawn = CanvasTextMetrics.measure("STRASSE", None, 1.0e6, &style).0;
    assert!(
        (drawn - target).abs() <= TOLERANCE,
        "the capitals are {drawn} wide at {}px, asked for {target}",
        style.font_size
    );
}

/// A fit capped by a height, as `fit(100%, max_height:20sh)` asks: the line stops growing at the height, and both engines stack what follows under the same box.
#[wasm_bindgen_test]
fn a_fitted_line_held_by_a_height_stacks_the_same_in_both() {
    let fit = FontFit::containing(1.0).with_max_height(TextLength::SurfaceHeight(0.2));
    let fitted = fitted_leaf("ADRIEL", fit, |size| display(size, 0.84, -0.02));
    let Some((_, styled)) = &fitted.text else {
        unreachable!("a fitted leaf is a text")
    };
    let styled = styled.clone();
    parity(
        "a fitted line held down by a height",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .flex_column()
                .align_items(AlignItems::START),
            vec![fitted, sized(200.0, 20.0)],
        ),
    );
    let style = styled.style();
    let height = CanvasTextMetrics.measure("ADRIEL", None, 1.0e6, &style).1;
    assert!(
        (height - 0.2 * SURFACE.1).abs() <= TOLERANCE,
        "the line box is {height} tall at {}px, capped at {}",
        style.font_size,
        0.2 * SURFACE.1
    );
}

/// A size that is not a whole pixel — which a fit almost always finds, and a fraction of the surface often is — measures as the size it is. A canvas rounds the size in its `font`, and measured there the line came out a whole size narrower than the document laid it out.
#[wasm_bindgen_test]
fn a_size_between_whole_pixels_measures_between_them() {
    for size in [71.25_f32, 71.5, 142.857, 230.4] {
        parity(
            &format!("a {size}px display line"),
            Direction::Ltr,
            surface(
                LayoutStyle::new()
                    .flex_column()
                    .align_items(AlignItems::START),
                vec![
                    text_leaf("BARRIENTOS", display(size, 0.84, -0.02)),
                    sized(200.0, 20.0),
                ],
            ),
        );
    }
}

#[wasm_bindgen_test]
fn a_cased_label_takes_the_room_of_the_string_it_shows() {
    let cased = |case: renderer_core::TextCase| {
        TextStyle::new(18.0, Color::BLACK)
            .with_text_wrap(TextWrap::NoWrap)
            .with_letter_spacing(1.5)
            .with_text_case(case)
    };
    parity(
        "a row of cased labels",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .flex_row()
                .align_items(AlignItems::START)
                .gap(10.0),
            vec![
                text_leaf("work straße", cased(renderer_core::TextCase::Upper)),
                text_leaf("ABOUT ME", cased(renderer_core::TextCase::Lower)),
                text_leaf("get in touch", cased(renderer_core::TextCase::Capitalize)),
                sized(40.0, 40.0),
            ],
        ),
    );
}

#[wasm_bindgen_test]
fn an_uppercase_paragraph_wraps_where_the_browser_wraps_it() {
    parity(
        "an uppercase paragraph in a narrow column",
        Direction::Ltr,
        surface(
            LayoutStyle::new()
                .flex_column()
                .align_items(AlignItems::START),
            vec![
                holding(
                    LayoutStyle::new().width(160.0).flex_column(),
                    vec![text_leaf(
                        "a short paragraph set in capitals that has to wrap",
                        TextStyle::new(16.0, Color::BLACK)
                            .with_text_case(renderer_core::TextCase::Upper),
                    )],
                ),
                sized(40.0, 20.0),
            ],
        ),
    );
}
