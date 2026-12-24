//! A layout style, as the CSS that means the same thing.
//!
//! Not a translation between two vocabularies: `taffy::Style` **is** CSS's box model, field for field, and this only writes it down. What makes that worth having is the target where the browser is the layout engine — there, this is the whole of what Telar tells it, and Taffy stays as the oracle a test compares against rather than the thing that positions anything.

use taffy::{
    AlignContent, AlignContentKeyword, AlignItems, AlignItemsKeyword, CompactLength, Dimension,
    Display, FlexDirection, FlexWrap, LengthPercentage, LengthPercentageAuto, Position, Style,
};

use geometry_core::{LayoutGrid, Size};
use i18n_core::Direction;

use crate::sticky::StickyInsets;
use crate::style::LayoutStyle;

/// Declarations, in the order a stylesheet would read best. Kept as one string rather than a map because what consumes it writes one `style` attribute: a per-property call into the DOM for each of twenty declarations costs more than the string it avoids.
#[derive(Default, Debug, PartialEq, Eq, Clone)]
pub struct Css(String);

impl Css {
    fn push(&mut self, property: &str, value: &str) {
        self.0.push_str(property);
        self.0.push(':');
        self.0.push_str(value);
        self.0.push(';');
    }

    /// These declarations for a box whose content the browser cannot see, sized as `content` says: the browser lays it out as if that were what it held, still within its own min and max, as Taffy lays out a leaf from what its measure answers.
    pub fn sized_by_content(mut self, content: Size) -> Self {
        self.push("contain", "size");
        self.push(
            "contain-intrinsic-size",
            &format!(
                "{}px {}px",
                format_number(content.width),
                format_number(content.height)
            ),
        );
        self
    }

    /// These declarations for a box laid out at a share of its height, `height` as layout worked it out: held at that height whatever it declares, with what it holds cut off past it, as layout lays it out whole inside.
    pub fn cut_to(mut self, height: f32) -> Self {
        let height = format!("{}px", format_number(height));
        for property in ["height", "min-height", "max-height"] {
            self.push(property, &height);
        }
        self.push("overflow", "clip");
        self
    }

    /// The declarations as CSS text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether there are no declarations.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The declarations as CSS text, handed over.
    pub fn into_string(self) -> String {
        self.0
    }
}

impl std::fmt::Display for Css {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl LayoutStyle {
    /// This style as CSS declarations, resolved for `direction` on a surface of `surface` size that resolves to `grid`.
    ///
    /// Resolved rather than logical: the same `resolve` every layout pass runs, so what a browser is told and what Taffy computed came from one function and cannot drift apart in an RTL locale. A fraction of the surface is written as the pixels it resolved to rather than as `vw`/`vh`: the viewport those name is not always the surface (an embedded host, a scrollbar, a mobile toolbar), and pixels are the one spelling guaranteed to agree with Taffy.
    pub fn to_css(&self, direction: Direction, surface: Size, grid: LayoutGrid) -> Css {
        self.css_from(
            &self.resolve(direction, surface, grid),
            direction,
            surface,
            grid,
            false,
        )
    }

    /// This style as CSS declarations, from `resolved`, what [`resolve`](Self::resolve) made of it with whatever the engine placed after, for a box `held` among the words of the text holding it or one laid out on its own.
    pub(crate) fn css_from(
        &self,
        resolved: &Style,
        direction: Direction,
        surface: Size,
        grid: LayoutGrid,
        held: bool,
    ) -> Css {
        css_of(
            resolved,
            self.sticky_insets(direction, surface, grid).as_ref(),
            self.logical.direction.is_some(),
            self.logical.contents,
            held,
        )
    }
}

fn css_of(
    style: &Style,
    sticky: Option<&StickyInsets>,
    own_direction: bool,
    contents: bool,
    held: bool,
) -> Css {
    let mut css = Css::default();

    if contents && style.display != Display::None {
        css.push("display", "contents");
        if own_direction {
            css.push("direction", direction_of(style.direction));
        }
        return css;
    }
    css.push(
        "display",
        match held {
            true => inline_display_of(style.display),
            false => display_of(style.display),
        },
    );
    if style.display == Display::None {
        // Nothing else about a box that is not in the flow can be observed, and saying it anyway is twenty declarations the browser parses to reach the same nothing.
        return css;
    }
    if held {
        css.push("vertical-align", "baseline");
    }

    // Taffy's `size` is the border box, with padding and border inside it; CSS's default `content-box` adds them around it. Left out, a `pad:20` box came out 40px wider than Taffy said and every box below it drifted further down the page than the rects hit-testing reads.
    css.push("box-sizing", "border-box");

    // Every box is a containing block, because in Taffy every box is: an absolutely positioned child resolves its inset against its parent node. A document resolves it against the nearest positioned ancestor, and a `static` box is not one — so a slider's fill escaped to the layout root and came out window-height.
    css.push(
        "position",
        match (sticky, style.position) {
            (Some(_), _) => "sticky",
            (None, Position::Absolute) => "absolute",
            (None, _) => "relative",
        },
    );
    // A sticky box's insets never reach taffy, which would read them as a relative offset.
    if let Some(sticky) = sticky {
        for (property, value) in [
            ("top", sticky.top),
            ("right", sticky.right),
            ("bottom", sticky.bottom),
            ("left", sticky.left),
        ] {
            if let Some(value) =
                value.and_then(|value| length_of(LengthPercentageAuto::from(value).into_raw()))
            {
                css.push(property, &value);
            }
        }
    }
    for (property, value) in [
        ("top", style.inset.top),
        ("right", style.inset.right),
        ("bottom", style.inset.bottom),
        ("left", style.inset.left),
    ] {
        if let Some(value) = auto_length(value) {
            css.push(property, &value);
        }
    }

    // Said even when left to right on a box with a direction of its own, which a document would otherwise hand the right to left around it.
    match (style.direction, own_direction) {
        (taffy::Direction::Rtl, _) => css.push("direction", "rtl"),
        (taffy::Direction::Ltr, true) => css.push("direction", "ltr"),
        (taffy::Direction::Ltr, false) => {}
    }
    if style.display == Display::Flex {
        css.push("flex-direction", flex_direction_of(style.flex_direction));
        if style.flex_wrap == FlexWrap::Wrap {
            css.push("flex-wrap", "wrap");
        } else if style.flex_wrap == FlexWrap::WrapReverse {
            css.push("flex-wrap", "wrap-reverse");
        }
    }

    let pinned = match sticky {
        Some(_) => taffy::Size::default(),
        None => pinned_size(style),
    };
    for (property, value, pinned) in [
        ("width", style.size.width, pinned.width),
        ("height", style.size.height, pinned.height),
    ] {
        if let Some(value) = dimension(value).or(pinned) {
            css.push(property, &value);
        }
    }
    for (property, value) in [
        ("min-width", style.min_size.width),
        ("min-height", style.min_size.height),
        ("max-width", style.max_size.width),
        ("max-height", style.max_size.height),
    ] {
        if let Some(value) = auto_length(value) {
            css.push(property, &value);
        }
    }
    if let Some(ratio) = style.aspect_ratio {
        css.push("aspect-ratio", &format_number(ratio));
    }

    if let Some(padding) = edges(
        style.padding.top,
        style.padding.right,
        style.padding.bottom,
        style.padding.left,
    ) {
        css.push("padding", &padding);
    }
    if let Some(margin) = auto_edges(
        style.margin.top,
        style.margin.right,
        style.margin.bottom,
        style.margin.left,
    ) {
        css.push("margin", &margin);
    }
    if let Some(gap) = gap_of(style.gap.height, style.gap.width) {
        css.push("gap", &gap);
    }

    if style.flex_grow != 0.0 {
        css.push("flex-grow", &format_number(style.flex_grow));
    }
    if style.flex_shrink != 1.0 {
        css.push("flex-shrink", &format_number(style.flex_shrink));
    }
    if let Some(basis) = dimension(style.flex_basis) {
        css.push("flex-basis", &basis);
    }

    if style.align_items != AlignItems::NORMAL {
        css.push("align-items", align_items_of(style.align_items.keyword));
    }
    if let Some(align) = style.align_self.map(|a| align_items_of(a.keyword)) {
        css.push("align-self", align);
    }
    if style.justify_items != AlignItems::NORMAL {
        css.push("justify-items", align_items_of(style.justify_items.keyword));
    }
    if style.justify_content != AlignContent::NORMAL {
        css.push(
            "justify-content",
            align_content_of(style.justify_content.keyword),
        );
    }
    if style.align_content != AlignContent::NORMAL {
        css.push(
            "align-content",
            align_content_of(style.align_content.keyword),
        );
    }

    if style.display == Display::Grid {
        if let Some(tracks) = template(&style.grid_template_columns) {
            css.push("grid-template-columns", &tracks);
        }
        if let Some(tracks) = template(&style.grid_template_rows) {
            css.push("grid-template-rows", &tracks);
        }
        if let Some(tracks) = auto_tracks(&style.grid_auto_columns) {
            css.push("grid-auto-columns", &tracks);
        }
        if let Some(tracks) = auto_tracks(&style.grid_auto_rows) {
            css.push("grid-auto-rows", &tracks);
        }
    }
    if let Some(span) = placement_span(&style.grid_column) {
        css.push("grid-column", &span);
    }
    if let Some(span) = placement_span(&style.grid_row) {
        css.push("grid-row", &span);
    }

    css
}

/// The size an absolute box with an `auto` side takes from the insets pinning both of that side's edges, written out.
///
/// CSS stretches such a box between its insets only when it lays the box out itself. An `<svg>`, an `<img>` or a form control is a replaced element: pinned by every edge with its size left `auto`, it keeps its own natural size instead, and an `absolute_fill` canvas came out 300 by 150 in the corner of the box it was meant to cover. Taffy has no such boxes, so the size it derives is written down by the steps it takes: a side the style or a ratio already gives stays as it is, the width comes from its insets first, and a ratio then answers for the height before the height's own insets are read.
fn pinned_size(style: &Style) -> taffy::Size<Option<String>> {
    let mut pinned = taffy::Size::default();
    if style.position != Position::Absolute {
        return pinned;
    }
    let given = |side: Dimension| side.into_raw().tag() != CompactLength::AUTO_TAG;
    let ratio = style.aspect_ratio.is_some();
    if !given(style.size.width) && !(ratio && given(style.size.height)) {
        pinned.width = span(
            (style.inset.left, style.inset.right),
            (style.margin.left, style.margin.right),
            true,
        );
    }
    let width_known = given(style.size.width) || pinned.width.is_some();
    if !given(style.size.height) && !(ratio && width_known) {
        pinned.height = span(
            (style.inset.top, style.inset.bottom),
            (style.margin.top, style.margin.bottom),
            false,
        );
    }
    pinned
}

/// The containing block's side less two insets and the margins beside them, or nothing when an edge is unpinned or the length cannot be said.
///
/// A percentage margin is a fraction of the containing block's *width* on every side, which `100%` in a `height` is not; a vertical one is left to the browser, which stretches every box but a replaced one correctly.
fn span(
    insets: (LengthPercentageAuto, LengthPercentageAuto),
    margins: (LengthPercentageAuto, LengthPercentageAuto),
    horizontal: bool,
) -> Option<String> {
    let mut taken = Vec::new();
    for inset in [insets.0, insets.1] {
        let compact = inset.into_raw();
        if compact.tag() == CompactLength::AUTO_TAG {
            return None;
        }
        taken.push(length_of(compact)?);
    }
    for margin in [margins.0, margins.1] {
        let compact = margin.into_raw();
        match compact.tag() {
            CompactLength::AUTO_TAG => {}
            CompactLength::PERCENT_TAG if !horizontal => return None,
            _ => taken.push(length_of(compact)?),
        }
    }
    taken.retain(|length| length != "0px" && length != "0%");
    Some(if taken.is_empty() {
        "100%".to_string()
    } else {
        format!("calc(100% - {})", taken.join(" - "))
    })
}

/// A track list, or nothing when there are no tracks to describe.
fn template(tracks: &[taffy::GridTemplateComponent<String>]) -> Option<String> {
    if tracks.is_empty() {
        return None;
    }
    let written: Vec<String> = tracks.iter().map(component).collect();
    Some(written.join(" "))
}

/// The implicit-track sizing list `grid-auto-rows`/`grid-auto-columns` write — plain tracks, since CSS gives that property no `repeat()` form.
fn auto_tracks(tracks: &[taffy::TrackSizingFunction]) -> Option<String> {
    if tracks.is_empty() {
        return None;
    }
    let written: Vec<String> = tracks.iter().copied().map(sizing_of).collect();
    Some(written.join(" "))
}

fn component(track: &taffy::GridTemplateComponent<String>) -> String {
    match track {
        taffy::GridTemplateComponent::Single(sizing) => sizing_of(*sizing),
        taffy::GridTemplateComponent::Repeat(repetition) => {
            let count = match repetition.count {
                taffy::RepetitionCount::AutoFill => "auto-fill".to_string(),
                taffy::RepetitionCount::AutoFit => "auto-fit".to_string(),
                taffy::RepetitionCount::Count(n) => n.to_string(),
            };
            let tracks: Vec<String> = repetition.tracks.iter().copied().map(sizing_of).collect();
            format!("repeat({count},{})", tracks.join(" "))
        }
    }
}

/// One track's size. A track whose min and max agree is written once, as CSS does.
fn sizing_of(sizing: taffy::TrackSizingFunction) -> String {
    let min_raw = sizing.min.into_raw();
    let min = track_length(min_raw);
    let max = track_length(sizing.max.into_raw());
    // A flexible track is written as the bare `fr`. `1fr` *is* `minmax(auto, 1fr)` in CSS, so the long form would be right and unidiomatic — and this string is compared every frame, so shorter is also cheaper.
    if min_raw.tag() == CompactLength::AUTO_TAG
        && sizing.max.into_raw().tag() == CompactLength::FR_TAG
        && let Some(max) = max.clone()
    {
        return max;
    }
    match (min, max) {
        (Some(min), Some(max)) if min == max => min,
        (Some(min), Some(max)) => format!("minmax({min},{max})"),
        (None, Some(max)) => max,
        (Some(min), None) => min,
        (None, None) => "auto".to_string(),
    }
}

/// A track length, which has three spellings CSS has and a plain length does not: `fr`, the content keywords, and `fit-content`.
fn track_length(compact: CompactLength) -> Option<String> {
    match compact.tag() {
        CompactLength::FR_TAG => Some(format!("{}fr", format_number(compact.value()))),
        CompactLength::MIN_CONTENT_TAG => Some("min-content".to_string()),
        CompactLength::MAX_CONTENT_TAG => Some("max-content".to_string()),
        CompactLength::FIT_CONTENT_PX_TAG => {
            Some(format!("fit-content({}px)", format_number(compact.value())))
        }
        CompactLength::FIT_CONTENT_PERCENT_TAG => Some(format!(
            "fit-content({}%)",
            format_number(compact.value() * 100.0)
        )),
        _ => length_of(compact),
    }
}

/// `span N` for an auto-placed item, or `<line> / span N` for one placed at an explicit line — the only two placements this vocabulary can express.
fn placement_span(line: &taffy::Line<taffy::GridPlacement<String>>) -> Option<String> {
    match (&line.start, &line.end) {
        (taffy::GridPlacement::Line(start), taffy::GridPlacement::Span(span)) => {
            Some(format!("{} / span {span}", start.as_i16()))
        }
        (taffy::GridPlacement::Span(n), _) if *n > 1 => Some(format!("span {n}")),
        _ => None,
    }
}

fn direction_of(direction: taffy::Direction) -> &'static str {
    match direction {
        taffy::Direction::Ltr => "ltr",
        taffy::Direction::Rtl => "rtl",
    }
}

fn display_of(display: Display) -> &'static str {
    match display {
        Display::Block => "block",
        Display::Flex => "flex",
        Display::Grid => "grid",
        Display::FlowRoot => "flow-root",
        Display::None => "none",
    }
}

/// How a box held among a paragraph's words is displayed: inline, as one unit, laying out what it holds as it would on its own.
fn inline_display_of(display: Display) -> &'static str {
    match display {
        Display::Flex => "inline-flex",
        Display::Grid => "inline-grid",
        Display::Block | Display::FlowRoot => "inline-block",
        Display::None => "none",
    }
}

fn flex_direction_of(direction: FlexDirection) -> &'static str {
    match direction {
        FlexDirection::Row => "row",
        FlexDirection::Column => "column",
        FlexDirection::RowReverse => "row-reverse",
        FlexDirection::ColumnReverse => "column-reverse",
    }
}

fn align_items_of(keyword: AlignItemsKeyword) -> &'static str {
    match keyword {
        AlignItemsKeyword::Normal => "normal",
        AlignItemsKeyword::Start => "start",
        AlignItemsKeyword::End => "end",
        AlignItemsKeyword::FlexStart => "flex-start",
        AlignItemsKeyword::FlexEnd => "flex-end",
        AlignItemsKeyword::SelfStart => "self-start",
        AlignItemsKeyword::SelfEnd => "self-end",
        AlignItemsKeyword::Center => "center",
        AlignItemsKeyword::Baseline => "baseline",
        AlignItemsKeyword::Stretch => "stretch",
    }
}

fn align_content_of(keyword: AlignContentKeyword) -> &'static str {
    match keyword {
        AlignContentKeyword::Normal => "normal",
        AlignContentKeyword::Start => "start",
        AlignContentKeyword::End => "end",
        AlignContentKeyword::FlexStart => "flex-start",
        AlignContentKeyword::FlexEnd => "flex-end",
        AlignContentKeyword::Center => "center",
        AlignContentKeyword::Stretch => "stretch",
        AlignContentKeyword::SpaceBetween => "space-between",
        AlignContentKeyword::SpaceEvenly => "space-evenly",
        AlignContentKeyword::SpaceAround => "space-around",
    }
}

/// A number without a trailing `.0`, because CSS reads better and the string is compared every frame.
fn format_number(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn length_of(compact: CompactLength) -> Option<String> {
    match compact.tag() {
        CompactLength::LENGTH_TAG => Some(format!("{}px", format_number(compact.value()))),
        CompactLength::PERCENT_TAG => Some(format!("{}%", format_number(compact.value() * 100.0))),
        CompactLength::AUTO_TAG => Some("auto".to_string()),
        CompactLength::MAX_CONTENT_TAG => Some("max-content".to_string()),
        _ => None,
    }
}

/// A size, or nothing when it is `auto` — which is what CSS starts it at.
fn dimension(value: Dimension) -> Option<String> {
    let compact = value.into_raw();
    if compact.tag() == CompactLength::AUTO_TAG {
        return None;
    }
    length_of(compact)
}

/// A padding-style edge: no `auto`, and zero is the initial value, so it is left unsaid.
fn edge(value: LengthPercentage) -> Option<String> {
    let compact = value.into_raw();
    if compact.tag() == CompactLength::LENGTH_TAG && compact.value() == 0.0 {
        return None;
    }
    length_of(compact)
}

fn auto_edge(value: LengthPercentageAuto) -> Option<String> {
    let compact = value.into_raw();
    if compact.tag() == CompactLength::LENGTH_TAG && compact.value() == 0.0 {
        return None;
    }
    length_of(compact)
}

fn auto_length(value: LengthPercentageAuto) -> Option<String> {
    let compact = value.into_raw();
    if compact.tag() == CompactLength::AUTO_TAG {
        return None;
    }
    length_of(compact)
}

/// The four-value shorthand, or nothing when every edge is zero.
fn edges(
    top: LengthPercentage,
    right: LengthPercentage,
    bottom: LengthPercentage,
    left: LengthPercentage,
) -> Option<String> {
    let sides = [edge(top), edge(right), edge(bottom), edge(left)];
    shorthand(sides)
}

fn auto_edges(
    top: LengthPercentageAuto,
    right: LengthPercentageAuto,
    bottom: LengthPercentageAuto,
    left: LengthPercentageAuto,
) -> Option<String> {
    let sides = [
        auto_edge(top),
        auto_edge(right),
        auto_edge(bottom),
        auto_edge(left),
    ];
    shorthand(sides)
}

fn shorthand(sides: [Option<String>; 4]) -> Option<String> {
    if sides.iter().all(Option::is_none) {
        return None;
    }
    let [top, right, bottom, left] = sides;
    let value = |side: Option<String>| side.unwrap_or_else(|| "0".to_string());
    let (top, right, bottom, left) = (value(top), value(right), value(bottom), value(left));
    Some(if top == bottom && right == left {
        if top == right {
            top
        } else {
            format!("{top} {right}")
        }
    } else {
        format!("{top} {right} {bottom} {left}")
    })
}

/// `gap` takes row then column, which is the opposite order from how a `Size` names them.
fn gap_of(row: LengthPercentage, column: LengthPercentage) -> Option<String> {
    let (row, column) = (edge(row), edge(column));
    match (row, column) {
        (None, None) => None,
        (row, column) => {
            let row = row.unwrap_or_else(|| "0".to_string());
            let column = column.unwrap_or_else(|| "0".to_string());
            Some(if row == column {
                row
            } else {
                format!("{row} {column}")
            })
        }
    }
}

#[cfg(test)]
#[path = "css.test.rs"]
mod tests;

#[cfg(test)]
#[path = "css.grid.test.rs"]
mod grid_tests;

#[cfg(test)]
#[path = "css.containing_block.test.rs"]
mod containing_block_tests;
