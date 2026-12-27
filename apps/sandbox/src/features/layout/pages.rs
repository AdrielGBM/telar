//! The pages of the Layout area.

use crate::core::contents::{Page, concepts};

pub const FLEX: Page = Page {
    intro: "Every box lays its children out as a flex row or column: nest them freely, space them with gap, and align them on either axis.",
    concepts: concepts![
        layout/flex/row_and_column(RowAndColumnProps) "Row and column" =>
            "row places its children along a line and col down a column; gap sets the space between them.";
        layout/flex/justify(JustifyProps) "Distributing along the main axis" =>
            "justify spreads the children along the axis they flow on: start, center, end, between, around or evenly.";
        layout/flex/align(AlignProps) "Aligning across it" =>
            "align places children of different sizes on the other axis: start, center, end or stretch.";
        layout/flex/grow(GrowProps) "Sharing the space left" =>
            "grow hands out the room the children leave by weight, so grow:2 takes twice what grow:1 takes.";
        layout/flex/wrap(WrapProps) "Wrapping onto new lines" =>
            "wrap lets children that run out of room flow onto the next line instead of shrinking.";
        layout/flex/direction(DirectionProps) "A direction of its own" =>
            "dir lays a box and everything in it out in a reading direction of its own: the second row stays left to right when the guide is read right to left.";
        layout/flex/scrolling(ScrollingProps) "A scrolling viewport" =>
            "scroll bounds its content to its own size and scrolls whatever overflows it.";
    ],
};

pub const SIZING: Page = Page {
    intro: "Size a box in pixels or as a share of its parent, keep it within bounds, and reach for a grid when columns have to line up.",
    concepts: concepts![
        layout/sizing/fixed_and_percent(FixedAndPercentProps) "Pixels and percentages" =>
            "width and height take pixels, or a percentage of the parent's size.";
        layout/sizing/min_and_max(MinAndMaxProps) "Floors and ceilings" =>
            "min_width keeps a growing box from shrinking below it, so the row wraps instead; min_height is a floor a box keeps even when its content is smaller. max_width and max_height are the ceilings.";
        layout/sizing/follow_state(FollowStateProps) "Sizes that follow state" =>
            "A size reads state on every tag, on a picture or a drawing as on a box: the button changes one signal and each of these is laid out again.";
        layout/sizing/grid_columns(GridColumnsProps) "A grid of columns" =>
            "grid cols:3 lays its children out in three equal columns; span makes a cell cover several.";
        layout/sizing/grid_tracks(GridTracksProps) "Fractional tracks" =>
            "cols takes a list of tracks, each a length or a share of the room left: 1fr 2fr 1fr.";
        layout/sizing/grid_fit(GridFitProps) "Columns that reflow" =>
            "cols:\"fit 160\" fits as many columns of at least 160 as the width holds, and stretches them to fill it.";
    ],
};

pub const RESPONSIVE: Page = Page {
    intro: "Every surface, a window, a page or a terminal, has a size to read, lengths that are a share of it, and breakpoints that choose a value by its width. Resize the window to watch them follow.",
    concepts: concepts![
        layout/responsive/surface_size(SurfaceSizeProps) "The surface's size" =>
            "use_surface_width and use_surface_height read the surface's size reactively.";
        layout/responsive/breakpoints(BreakpointsProps) "Breakpoints" =>
            "breakpoint(base).at(width, value) chooses a value per range of widths; follow() reads it again only when the width crosses a threshold.";
        layout/responsive/surface_units(SurfaceUnitsProps) "Surface units" =>
            "sw, sh, smin and smax are hundredths of the surface's width, height, shorter or longer side, rather than of the parent; a grid track takes them too.";
    ],
};

pub const POSITIONING: Page = Page {
    intro: "absolute takes a box out of the flow and pins it by the edges it names; sticky keeps it in the flow and holds it at those edges while its scroll moves. Insets and margins follow the reading direction, so a layout mirrors without a second rule.",
    concepts: concepts![
        layout/positioning/absolute(AbsoluteProps) "Pinned by its edges" =>
            "absolute lifts a box out of the flow; inset_top, inset_end, inset_bottom and inset_start pin it inside its parent.";
        layout/positioning/absolute_fill(AbsoluteFillProps) "Covering its parent" =>
            "absolute:fill pins all four edges at zero: a scrim, a highlight, the backdrop of a card.";
        layout/positioning/sticky(StickyProps) "Held while it scrolls" =>
            "sticky keeps a box in the flow until the scroll reaches its inset, then holds it there inside its parent: each header stops at the end of its section.";
        layout/positioning/sticky_scene(StickySceneProps) "A stage on a track" =>
            "A sticky box inside a tall column stays still while the column passes under it, and leaves with it.";
        layout/positioning/switched_by_state(SwitchedByStateProps) "Switched by state" =>
            "sticky and clip read a value: a signal switches the stage's hold and the strip's cut without rebuilding either.";
        layout/positioning/reactive_inset(ReactiveInsetProps) "An inset that follows state" =>
            "An inset is an ordinary layout value, so a memo moves the badge and the box is styled again in place.";
        layout/positioning/logical_margins(LogicalMarginsProps) "Logical margins" =>
            "margin_start and margin_end give up room at the start and the end of the line: left and right in a left-to-right reading, mirrored in a right-to-left one.";
    ],
};

pub const LAYERS: Page = Page {
    intro: "A layer stands over the page against the surface itself, out of the page's flow and scroll; an overlay is a top layer that draws above everything and escapes every clip.",
    concepts: concepts![
        layout/layers/fixed_bar(FixedBarProps) "A bar fixed over the surface" =>
            "layer lays its content out against the whole surface. It is not modal: it takes the pointer only over its own boxes, and its controls keep their place in the Tab order.";
        layout/layers/primary_scroll(PrimaryScrollProps) "The page's scroll" =>
            "use_primary_scroll reads the page's own scroll from anywhere on the surface, as a bar fixed over the page does.";
        layout/layers/arrival_margin(ArrivalMarginProps) "Arriving below a bar" =>
            "arrival_margin_top tells a scroll how much a bar stuck over it covers, so a section a link brings into view lands below the bar instead of under it.";
        layout/layers/top_layer(TopLayerProps) "An overlay" =>
            "overlay draws its content above the whole surface and outside any clip: the layer a modal, a dropdown or a toast is built on.";
        layout/layers/beside_a_box(BesideABoxProps) "Beside a box" =>
            "anchored sets a box in an overlay beside another, flipping to the other side where there is no room and turning to the axis or names where neither holds it. track_side writes the side it took.";
    ],
};

pub const SCROLLING: Page = Page {
    intro: "scroll shows a part of content larger than itself and moves over it. It needs a size of its own, smaller than what it holds.",
    concepts: concepts![
        layout/scrolling/snapping(SnappingProps) "Coming to rest at a child" =>
            "snap_x:start makes the scroll stop with a child at its start edge, never between two, and snapped writes which one it stopped at.";
        layout/scrolling/following_the_end(FollowingTheEndProps) "Following its end" =>
            "follow_end keeps the newest line in view as lines arrive. Scrolling up lets go, following says whether it holds, and writing true goes back to the end.";
    ],
};
