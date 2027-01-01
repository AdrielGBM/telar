# Fixed layer

A **layer** is a set of boxes that stand against the surface instead of in the page's flow: a bar that stays
at the top of the window while the page scrolls under it, a toolbar pinned to a corner. The page never
scrolls a layer, and its sticky boxes never cover one. It is not a modal: a layer takes the pointer only over
its own boxes, and its controls keep their place in the Tab order.

```rsx
[view]
col width:100%
    layer
        row role:banner width:100% height:48 pad_x:16 align:center fill:$theme.surface
            text "Site"
            box to:page_anchor("about")
                text "About"
    col role:main width:100%
        col height:300sh
            box sticky inset_top:0 height:100sh
                text "stage"
```

```rust
let layer = FixedLayer::new(LayoutStyle::new().flex_column(), || Ok(vec![box_item(bar()?)]))?;
```

The content is a builder the layer runs once, where no membership is in force, as an overlay's is: a control in a
layer declared inside a toolbar is drawn over the page rather than in the toolbar, so it is not one of its items.

## How it is laid out

The `layer` itself is a box the size of the surface, at its origin, laid out as a layout root of its own
(`layout_reactive::lay_out_against_surface`). It is a column, like an `overlay`, so `align`, `justify` and
`pad` on the layer, and the sizes of its children, place its boxes: `layer justify:end align:center pad:24`
puts a toolbar at the bottom center. Percentages and `sw`/`sh` resolve against the surface.

- **From the first frame.** The layer is laid out at the surface's size on every pass, whether or not
  anything else has been laid out yet, so a bar that is part of the first frame is in place on it.
- **Where it is declared it takes no room.** Its place in the page is a box of no size and out of the flow,
  so it adds no gap to the column it sits in. A layer whose own style follows state keeps it that way with
  `FixedLayer::styled_by(|| …)`, which restyles the layer against the surface and leaves its place alone:
  `layout_node()` is that place, and a style set on it would put the layer's padding into the page.
- **Safe area.** The layer spans the whole surface. A bar that has to stay clear of a notch pads itself with
  [`use_safe_area_insets()`](surface-size.md).
- **It inherits from where it is declared.** Like an overlay's, and like a scroll's content from its area, a
  layer's content inherits from the place it is declared though its boxes are placed against the surface: a
  `theme:`, a text style, a `dir:` or a `lang:` around the layer reaches it, and a `start` or `end` inside it
  reads the way that place does.
- **Scrolls.** A box inside a layer is in no scroll: `track_view_progress:` reads nothing there and `page_anchor:`
  reveals nothing. To follow the page's scroll from a layer, read [`use_primary_scroll()`](#reading-the-page-scroll-from-a-layer).
- **What it covers.** A box of the layer that stands against the top edge of the surface and not the bottom
  one, or the other way round, is a bar over that edge of the page, and the page's arrival margin reaches to
  its far side: an anchor followed or a control focused lands below a top bar instead of under it. A bar that
  floats clear of the edge does not count; declare it with `ScrollPage::arrival_margin` (see
  [docs/primary-scroll.md](primary-scroll.md#arrival-margin)).
- **What it draws over the page.** `overlaid_boxes(frame)` answers, for the surface it is read in and the frame
  it drew, the boxes its layers and open overlays draw over the page, in surface coordinates and cut to it: a
  box that fills the whole surface, such as a scrim, is looked through to the boxes standing on it, and an
  overlay playing its exit draws nothing. A surface nested in the frame, a canvas, an embedded or a
  hot-reloaded guest, adds its own, read in its world or as it reports itself and placed where the frame shows
  it. It is what something drawn over the surface from outside keeps clear of: the devtools badge steps aside
  from a sheet or a toast stack in its corner with it, a sheet in a workshop canvas included.

## Pointer, keyboard and stacking

- **Pointer.** A layer is hit-tested before the page, but only over its children's boxes, where they are
  drawn. A press anywhere else, the empty part of the surface the layer spans included, reaches the page under
  it. A press on a child's own area is the layer's even where no control handles it, so a click on a bar's
  background does not fall through to a link under the bar. A wheel over the layer scrolls the page.
- **Keyboard.** A layer's focusables are registered where the layer is declared, so Tab reaches them in that
  order and walks in and out of the layer freely. A layer never holds focus the way a modal does. A press on it away from its
  controls lets go of the keyboard and of the selected text, as one on the page does, so a field is put away by a click on
  a bar's background too.
- **Stacking.** A layer is drawn over every box of the page, sticky ones included, and under every overlay
  (a dialog, a menu, a tooltip), whatever order the two were declared in; overlays are hit-tested first for
  the same reason. Layers stack among themselves in the order they are declared. A tooltip opened from a
  control in a layer is an overlay like any other.
- **Shown by state.** A layer inside an `if` comes and goes with it, and one declared inside a box hidden
  with `shown:false` is hidden with it: not drawn, not hit, and not a Tab stop, on every target.

## Targets

| Target | A layer is |
| --- | --- |
| web-dom | An element in the document where the layer was declared, so the browser's Tab order and a screen reader's reading order are the markup's, fixed over the host with `position: fixed`, `z-index: 1` and `pointer-events: none`; its children take `pointer-events: auto` back, so the browser too hands it the pointer only over its boxes. The layout root it sits in becomes a stacking context (`isolation: isolate`), so overlays, placed after that root, stay over it. Checked in Firefox by `crates/renderer/renderer-dom/src/fixed_layer.test.rs`. |
| Web canvas, desktop, Android | A layout root of its own, composed after the page and before the overlays, and hit-tested before the page but only within its boxes. |
| TUI | The same, on the cell grid. |
| headless | The same; its boxes publish their rects through `layout_signal`, in surface coordinates, for a test to read. |

### Limits

- **web-dom**: a layer declared inside a box that is moved (`translate_*`, `scale`, `rotate`), filtered or
  masked is placed against that box rather than the viewport, as `position: fixed` is in CSS. Declare
  layers outside such boxes; every other target draws them against the surface either way.
- **web-dom**: in a page with more in it than the app, the layer follows its host by CSS anchor positioning
  (`anchor()`, `anchor-size()`), before the app runs and after. A browser without it places the layer where
  the host was when the app last drew, and a page served before the app runs, as wide as the window where it
  covers the page from edge to edge.

## Reading the page scroll from a layer

`use_scroll_viewport()` answers only inside a scroll area's builder. `use_primary_scroll()` answers from
anywhere: the viewport of the page that holds the surface's [primary scroll](primary-scroll.md), or `None`
while no page does. It is reactive: whoever reads it runs again when a page takes the primary scroll,
lets it go, or is hidden or shown, and the viewport's offset, rect and `progress` are signals of their own.

```rsx
[logic]
let read = memo(|| use_primary_scroll().map_or(0.0, |page| page.progress(Axis::Vertical)));

[view]
layer
    row width:100% height:48
        text "{($read * 100.0).round()}%"
```

`use_page_anchor_at(48.0)` reads, the same way, which place on the page is under a 48 px bar: the anchor whose box
spans that line of the page's view. A bar marks its link to that place with `current:` and can take that
place's theme; see [The place under a line](primary-scroll.md#the-place-under-a-line) and
[The current link](links.md#the-current-link).
