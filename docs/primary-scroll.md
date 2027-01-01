# Primary scroll

A surface has at most one **primary scroll**: the scroll that stands for the whole page. A root `ScrollPage`
is it. Every target keeps the same offset, reveal and sticky behavior for it; the difference is who moves
the content.

```rust
use telar::ScrollPage;

let page = ScrollPage::new_with(|viewport| {
    // `viewport` is the page's ScrollViewport: offset, rect, reveal, scroll_to.
    build_content(viewport)
})?;
let viewport = page.viewport();
viewport.scroll_to(0.0, 480.0);
```

`ScrollPage::new(content)` is the same without the builder. The page's `ScrollViewport` is what nested code
reads for sticky boxes (see [docs/sticky.md](sticky.md)), and `reveal`, `reveal_at_start`,
`reveal_at_center`, `scroll_to_top`, `scroll_to_end` and `scroll_to` move it on every target.

## Right to left

A page, like any scroll area, reads its direction from where it stands (the surface's, or `dir:` on a box
around it). Right to left, its content starts at the right edge: the view opens there, a line wider than the
view runs on past the left edge, and the vertical bar runs along the left edge, as a document and every
platform put their own. The offset across counts as a document's own scroll does: zero at the start, falling
below zero toward the end, so content added at the end leaves the view where it was. `scroll_to_top` goes back
to the start, `progress(Axis::Horizontal)` is `0.0` there and `1.0` at the left end, a place brought into view
with `reveal_at_start` shows from its right edge, and a box's `scroll_progress_signal_along` across enters at the left
edge. The arrow keys and a sideways swipe move the view the way they point; a vertical wheel on a scroll that
only goes sideways (`.wheel_scrolls_sideways()`, `scroll wheel_scrolls_sideways` in a view) goes on toward the
end, leftward. A document moves such a scroll by a vertical wheel only with Shift held, so web-dom turns the
wheel over it sideways itself.

A direction that flips while the view is shown (a locale switched, `dir:` changed) leaves it as far from the
start as it was: a view at the start stays there, now at the other edge, and one scrolled in keeps its
distance from the start, which on web-dom the document is asked for too.

## Reading it from anywhere

`use_scroll_viewport()` answers only while a scroll area's content is being built. `use_primary_scroll()`
answers from anywhere on the surface: the page's `ScrollViewport` while a `ScrollPage` holds the primary
scroll, `None` while none does. Of several pages the newest one shown holds it, as with the platform's claim
below, so going back from a page gives it to the one gone back to. It is reactive, so whoever reads it runs
again when a page takes the primary scroll, lets it go, or is hidden or shown, and the viewport's offset, rect
and `progress` are signals of their own. A bar fixed over the page (see
[docs/fixed-layer.md](fixed-layer.md)) follows the page's scroll this way:

```rsx
[logic]
let read = memo(|| use_primary_scroll().map_or(0.0, |page| page.progress(Axis::Vertical)));

[view]
text "{($read * 100.0).round()}%"
```

## The place under a line

`use_page_anchor_at(line)` is the anchor whose box spans the line `line` px below the top edge of the primary
scroll's view: the name `page_anchor:` gave it, or `None` while no page holds the primary scroll or no place on it
spans the line. A bar fixed over the page reads it with its own height to know which section is under it, to
mark the link to that section current (see [docs/links.md](links.md#the-current-link)) and to take that
section's look:

<!-- rsx
[logic]
fn act_of(place: Option<&str>) -> Act {
    match place {
        Some("web") => Act::Web,
        _ => Act::Desktop,
    }
}
fn theme_for(act: Act) -> AppTheme {
    AppTheme::for_act(act, ColorScheme::Light)
}
-->
```rsx
[logic]
let here = memo(|| use_page_anchor_at(48.0));
let act = memo(move || act_of(here.get().as_deref()));

[view]
layer
    row theme:(theme_for($act)) width:100% height:48
        box to:page_anchor("web") current:($here.as_deref() == Some("web"))
            text "Web"
```

- **Reactive.** Whoever reads it runs again as the page scrolls, as places come and go or are renamed, as
  their boxes move and when another page takes the primary scroll or lets it go. A `memo` over it changes only
  when the place does, so a bar re-dresses itself once per section rather than once per scroll tick.
- **Which place.** A box spans the line from its top edge to just above its bottom edge, so of two sections
  that meet at the line the one below it is under it. Where several places span it, the one whose top the
  reader passed last wins, and of two whose tops are level the shorter: the innermost of nested places. A
  place inside a scroll area of its own counts only where that area shows it; a place outside the page's
  scroll, in a layer or an overlay, never does. Only where a box runs top to bottom counts: the line
  crosses the whole width of the view.
- **Any scroll.** `ScrollViewport::page_anchor_at(line)` asks the same of any scroll: a sticky bar inside a
  scroll area reads its own area with `use_scroll_viewport()`, as the sandbox's *Current place* section does.
- **Every target alike.** It is worked out from Telar's layout and the scroll's offset, as `scroll_progress_signal`
  is: on web-dom the offset is the document's scroll, which the page hears as `Event::BoxScrolled` one frame
  after the browser moved it; everywhere else it is the scroll area's own offset. Headless and the terminal
  answer the same, on their own layout.

## Arrival margin

A bar fixed over the page covers the strip of it the bar is drawn on. A place the page is brought to has to
land below that strip, not under it: an anchor followed (see [docs/links.md](links.md)), a control the
keyboard focuses, a selection followed with `ScrollViewport::reveal`. That strip is the scroll's **arrival
margin**, what CSS calls `scroll-padding`: how far short of each edge of its view a scroll stops what it brings
into view.

```rust
let page = ScrollPage::new(content)?;                                    // derived from the layers
let page = ScrollPage::new(content)?.arrival_margin(|| Insets::new(56.0, 0.0, 0.0, 0.0)); // declared
let top = page.viewport().arrival_margin().top;                          // read, reactively
```

- **Derived.** A page that declares none takes it from the layers fixed over the surface (see
  [docs/fixed-layer.md](fixed-layer.md)). A box of a layer that stands against the top edge of the surface,
  and not against the bottom one, covers the page from the top down to its own bottom edge; one against the
  bottom edge and not the top covers it from the bottom up. The deepest box along each edge is the margin
  there. A box against both edges (a side panel) or against neither (a bar floating clear of the edge, a
  centered panel) covers no edge, and neither does a hidden one or one of no size. It follows the layers: a bar
  that grows, hides or comes and goes with an `if` moves the margin with it. Only a layer's own boxes count,
  laid out where layout put them: a bar moved with `translate_*` counts where it was laid out.
- **Declared.** `ScrollPage::arrival_margin(|| …)` replaces the derived margin, for what the layers do not
  say: a bar that floats clear of the edge, a second bar stacked under the first, or none at all
  (`Insets::default()`). It is re-read when what it reads changes. Any other scroll declares one the same
  way, `LayoutScrollArea::arrival_margin(|| …)` or `scroll arrival_margin:"40 0 0"` in a view (the CSS
  shorthand, or `arrival_margin_top:40` and its siblings for one edge, the two along the line being `_start` and
  `_end`, which follow the direction the scroll reads in), for a header stuck over its own top.
- **What the system keeps.** The strips along the top and bottom that the system keeps for itself
  (`use_safe_area_insets()`: its bars, a notch, the on-screen keyboard) count as a bar over them would, so a page
  drawn to the edges of the screen brings a control above the keyboard too.
- **Kept to the page.** A page kept clear of a notch (`keep_to_safe_area`) already starts below part of a bar
  that spans the notch too, so the margin is only the part of the bar over the page itself.
- **The place under the bar.** An anchor followed lands with its top edge on the bar's bottom edge, so
  `use_page_anchor_at` read with the bar's height answers with that anchor, not with the section that ends there
  (see [the place under a line](#the-place-under-a-line)).

What respects it:

| | web-dom | Web canvas, desktop, Android, TUI, headless |
| --- | --- | --- |
| An anchor Telar follows, and one an address names on arrival | Telar's arrival (`reveal_at_start`), scrolled through the document | Telar's arrival |
| A fragment the browser follows before the app has loaded | `scroll-padding` on the document scroller, written into the prerendered page's `<head>` | — |
| A control focused by Tab or by the app | The browser's own scrolling into view, under `scroll-padding` | Telar does not scroll a focused control into view on these targets yet |
| Page Up/Down and Space | The browser's paging, which leaves the `scroll-padding` out of the step | Telar does not page a scroll with the keyboard on these targets yet |
| `ScrollViewport::reveal` (a selection followed) | Telar's reveal | Telar's reveal |

On web-dom the margin of the primary scroll is a `<style id="telar-arrival">` giving the root element
`scroll-padding`, kept in step with the page and removed when the page stops holding the document scroll. A
prerendered page is served with it, so the browser's own jump to `#name` lands below the bar before the
module has run, and the app's arrival lands in the same place. A scroll inside the page takes its margin as
its element's own `scroll-padding`.

## Snap points

A scroll inside the page (a `LayoutScrollArea`, `scroll` in a view) can come to rest at **snap points** along one axis, for a carousel, a
gallery, a picker or a run of onboarding screens: one point for each box it holds directly, at which that box's
start, center or end lines up with that part of the view the arrival margin leaves. Start and end are read in
the scroll's direction, so in a right-to-left layout an item's start is its right edge.

```rust
let area = LayoutScrollArea::new_with(style, content)?
    .snap(Snap::new(Axis::Horizontal, Align::Start)) // always at a point, one at a time
    .snapped(page)                                   // the point it rests at, both ways
    .track_snap_count(pages);                        // how many points it has
viewport.snap_to(2);                                 // or asked for from the viewport
```

In a view: `scroll snap_x:start snapped:page track_snap_count:pages`, `snap_y:` down, with `snap_near`,
`snap_several`, `snap_every:` and `drag_scrolls` for the modes below.

- **Coming to rest.** A finger or a pen lifted, a touchpad's fingers lifted, and a dragged bar let go of take
  the view to the point the release lands on: one thrown at least the theme's `motion_swipe_speed` goes on to
  the next point the way it went however short the pull, as a drawer does, and a slower one to the nearest.
  A wheel that reports no end of its own comes to rest at the nearest once it has been still for a tenth of a
  second. A notch of the wheel and an arrow key go to the next point that way, Page Up and Page Down to the
  point nearest a page on, and Home and End to the first and the last. It gets there over the theme's
  `motion_long`, eased out, and at once under reduced motion.
- **Strict or near.** By default the view always comes to rest at a point. `.near()` (`snap_near`) brings it
  to one only when it would stop within a third of the view of it, and leaves it where it stops otherwise.
- **One or several.** By default a fling moves one point. `.several()` (`snap_several`) lets it carry on as
  far as its speed takes it and come to rest at the point nearest where it would have stopped.
- **The points.** Items that come to rest at the same place, as the last ones that fit in the view together
  do, are one point, so a row can have fewer points than items. An item longer than the view lets it rest
  anywhere the item fills the view. A box hidden with `display: none` has no point, and neither has one with
  no length along the axis, so items not laid out yet show no points and a point asked for waits for them.
- **Every few items.** `.snap_every(|| n)` (`snap_every:n`) gives a point only to the first of each run of `n`
  items, for a row that moves a page of several items at a time. It is read again when what it reads changes.
- **Dragged by a mouse.** A mouse dragging the content does nothing by default, so a pointer can select the
  text it holds. `.drag_scrolls()` (`drag_scrolls`) moves the content with a primary-button drag past the
  drag threshold, as a finger does, and comes to rest the same way when it is let go. A press that something
  inside takes up is that thing's, so a box that drags something of its own keeps its drag. It is the same
  on every target, web-dom included (see below).
- **Reading and asking.** `ScrollViewport::snapped()` and `snap_count()` read the point it rests at and how
  many there are, reactively, and `snap_to(index)` goes to one. A point bound with `snapped` before the
  scroll is laid out is where it opens. When the layout changes, a view resting at an item stays at that
  item, wherever the change moved it, and one on its way to an item carries on to it where it now is.
  `scroll_to` and `reveal` go exactly where they are asked, snapping or not.
- **Moved by controls of its own.** `.bars_hidden()` (`bars_hidden`) draws no bars over a scroll that its
  own controls say where it is, as a carousel's dots do; a press where a bar would stand is the content's.

On web-dom a scroll inside the page snaps as the browser does: its element declares `scroll-snap-type` and
each item `scroll-snap-align`, with `scroll-snap-stop: always` while a fling moves one point at a time. A
point Telar goes to itself, from a carousel's buttons or `snap_to`, the page asks the browser to glide to over
its own smooth scroll (`behavior: smooth`), at once under reduced motion; the point it rests at stays the one
it was sent to until the browser reports the box there.

A mouse dragging a `drag_scrolls` scroll on web-dom is handled by Telar as on every other target: the same
threshold, a press that something inside takes up kept by it, and the box's own scroll moved under the
pointer, one offset asked of the document per move. While the mouse holds it the element declares no
`scroll-snap-type`, so the browser's snapping does not pull the content from under the pointer. Let go, the
view comes to rest where Telar's own rules land it, the next point for a quick flick, the nearest for a slow
one, or where a fling of that speed would coast to on a scroll that does not snap, and the browser glides it
there over its own smooth scroll; the snapping comes back once it has arrived. The element carries
`data-telar-drags`, and the browser's own drag of a link or a picture inside it is kept from starting, since
it would take the pointer away halfway through.

## Fading edges

A scroll inside the page can fade its content toward each edge past which there is more of it, so a row of
suggestions, tags or tabs, or a column that runs on, shows that it does:

```rust
let area = LayoutScrollArea::new(style, content)?.fade_edges();
```

In a view: `scroll fade_edges`.

A `tabs` bar fades its strip this way by default once its tabs run past it; `fade_edges:false` on the bar keeps
them whole.

- **Where there is more.** An edge fades only while the content runs on past it: a row opened at its start
  fades its end edge alone, both edges once the view has left the start, and only the start edge at the end.
  Right to left the row starts at the right edge, so it opens with its left edge faded. Content that fits
  fades nothing, and nothing is drawn for it.
- **How deep.** From unseen at the edge to whole the theme's `scroll_fade` in (24 px by default), and never
  deeper than the content still runs past that edge, so a fade grows over the first pixels the view moves
  away from an end and shrinks to nothing as it comes back. No fade runs deeper than half the view. A scroll
  that runs on both ways fades a corner by both of its edges.
- **What stays whole.** The fade is the content's: the bars and the keyboard's ring are drawn whole over it.
- **Every target alike.** The content is drawn through a mask (see [docs/masks.md](masks.md)) that follows the
  offset. On web-dom, where the browser scrolls the content, the scroller's element takes the same fade as
  its own `mask-image`, which stays put while the content moves under it, with a layer left whole over each
  bar and the ring; it follows the offset the page hears with `BoxScrolled`, one frame after the browser
  moved it. A terminal has no alpha to fade by and draws the content whole.

## Keeping the place

Every scroll, the page included, keeps the reader's place while its content changes above it: rows of
history loaded above, an image taking its size, a block growing or folding. Once a layout pass has
published, the box at the top of the view stays where it was on screen, and the offset moves by however far
the content moved under it. That box is the first one, in the order the content holds them, whose top edge
is in the view, looked for inside a box that runs across the top edge before going on past it; hidden,
sticky and empty boxes are passed over. While nothing moves the view, it stays the box kept, until it leaves the
view. Nothing is kept while:

- **The view is at the start.** A page read from the top shows its new top, so a notice that arrives above
  is seen. A scroll that follows its end is read from the end, so its start is no exception: a conversation
  that loads its history at the top stays where it was.
- **The view moved.** A scroll the reader or the app made in the same frame is where the view was meant to
  go, and the box at the top is chosen again from there.
- **The view follows its end** (below), or **comes to rest at snap points**, which keep their own item.

A list that builds only the rows on screen keeps its place itself while the top edge of the view is on its
rows, before it works out which rows to build, so rows arriving above build none of what they push past the view.
It stays on the row that runs across the top edge, so what opens under that row is seen, or else on the
first one starting in the view:

- **A row taken out** from the top of the view leaves its place to the next that stayed, or to the end of the one
  before when none did.
- **A row put somewhere else** among the others does not take the view with it: the next one on screen is kept, and
  after a sort, which moves them all, the view stays where it is.

## Following the end

A scroll can follow the end of its content down the view, for a log, a terminal, a feed or a conversation:

```rust
let area = LayoutScrollArea::new_with(style, content)?
    .follow_end(|| true)        // while at the end, content that grows stays in view
    .following(live)            // whether it follows, both ways
    .open_at(OpenAt::End);      // and it opens there
viewport.scroll_to_end();       // or asked for from the viewport
```

In a view: `scroll follow_end following:live open_at:end`, and `follow_end:(…)` follows only while what it reads is
true.

- **While at the end.** Content that grows, or a view that shrinks (a keyboard coming up), leaves the end
  in view. Content that fits is at its end, so a transcript that starts empty follows its first rows past
  the bottom edge.
- **Letting go.** Anything that moves the view away from the end lets go: the wheel, a finger, the scroll
  keys, the bar, a selection dragged past the edge, and a jump the app asks for (`scroll_to`, a reveal, an
  anchor followed). Content that arrives afterwards leaves the view where it is, and the place is kept as
  above.
- **Taking it up again.** Reaching the end again, by any of the same ways, takes it up again, and so do
  `scroll_to_end()` and writing `true` into the signal bound with `following` (a button to the latest line).
  Writing `false` lets go where the view is. Within the pixel of slack the rest of the scroll ignores, the
  view is at the end.
- **A hand on the view.** While a press is held on the view or its bar, content that arrives does not move
  what the reader is holding, selecting or about to press. Let go at the end, the view catches up.
- **Reading it.** `ScrollViewport::following()` is whether it follows, reactively.

## Opening at a place

`open_at` says where the view opens, once, the first time its content is laid out: `OpenAt::Start` (the
default), `OpenAt::End`, or `OpenAt::PageAnchor(name)` (`OpenAt::from("turn-12")`), the place a `page_anchor:`
names at the top of the view, below the arrival margin, as a link to it leaves it: the last turn of a
conversation. When what runs from that place to the end fits in the view, it opens at the end instead; when
no place in the scroll has the name, at the start. A scroll that opens at its end and follows it is
following from the start. In a view: `open_at:start`, `open_at:end`, or an expression naming the anchor,
`open_at:(last_turn())`, read once.

A scroll reopened at a place it kept (`keep:`, `new_kept`, or offsets the caller hands `new_keeping`) opens
where the reader left it instead. `scroll_to_end()` asked before the scroll is laid out opens it at the end
either way.

## What is in view

`ScrollViewport::page_anchors_in_view()` is the anchors whose boxes show in the view, read reactively: the names
`page_anchor:` gave them, in the order a reader comes to them, down the view and along each line in the direction
it reads. The view is the part the arrival margin leaves, since what a bar is drawn over is not seen; a box
shows while any of it is there, and a place inside a scroll nested in this one shows only where that scroll
shows it. It costs nothing until something reads it, and whoever reads it runs again as the view scrolls and
as places come, go and move. In a view, `track_page_anchors:seen` writes it into a signal.

## Targets

| Target | The primary scroll is |
| --- | --- |
| web-dom | The document's own scroll. The host grows with the content, the browser scrolls the page and shows its own scrollbar, and each `window` `scroll` becomes the page's `BoxScrolled`. `reveal`, `scroll_to` and `scroll_to_top` go through `window.scrollTo`. |
| Web canvas | A scroll area drawn inside a canvas the size of the viewport, as before. The canvas is a GPU surface and cannot be as tall as the content, so the page stays still and the app scrolls by drawing. |
| Desktop, Android, TUI, headless | A scroll area drawn at the offset inside the window, as before. |

### web-dom in detail

- **The host.** While a primary scroll holds the document, the document backend sets the host to
  `height: auto` and `touch-action: pan-x pan-y`, marks it with `data-telar-document-scroll`, and gives the
  page's box a `min-height` of one surface. Without `height: auto` the page cannot grow; without the
  `touch-action` a finger cannot pan it, because a touch pans only when every box between it and the scroller
  allows it. A frame without a primary scroll gives the host back as it was.
- **The surface size.** The surface stays the viewport, not the grown host: its height is the layout
  viewport (`document.documentElement.clientHeight`), which holds still while a mobile address bar slides
  away, so scrolling never lays the page out again. `use_surface_height()` and `sh` units keep meaning one
  screen (see [docs/surface-size.md](surface-size.md)).
- **Scrollbars.** The page shows the browser's own bar, and Telar draws none for the primary scroll there.
- **Pointers.** A point on the screen maps to the same surface point as before; the page's offset is what
  moves the content under it.
- **Boxes placed against the surface.** Overlays and other layout roots besides the page are placed with
  `position: fixed`, so they stay put while the page scrolls under them. A layer fixed over the page is
  `position: fixed` too, but its element stays inside the page where it was declared, so Tab and a reader
  reach it in that order (see [docs/fixed-layer.md](fixed-layer.md)).
- **Before the app loads.** The built-in page leaves the document free to scroll, so a page scrolled before
  the module arrives keeps its position. The first frame reports it to the app, and puts the document back
  there if replacing the host's earlier content moved it.
- **Nesting.** Only a primary scroll at the top level of the frame, and only the first one, takes the
  document. Anywhere else it scrolls itself like any `LayoutScrollArea`, without a bar of Telar's.
- **Keeping the place and following the end.** The browser scrolls, and the page hears where it went with
  `BoxScrolled`, so a reader scrolling away from the end lets go there as everywhere else. Where the view
  has to move because the content changed, the page asks the document for the offset, as it does for
  `scroll_to`, and the same for a scroll inside the page. The browser's own scroll anchoring is off for every
  box of Telar's (`overflow-anchor: none`), so one change never moves the view twice.
- **Page position.** The document's offset is used as is, which assumes the host starts at the top of the
  document, as it does in the built-in page. Content above the host shifts what the app thinks is visible by
  that much; hit-testing stays correct.

## For platform code

`platform_core` exposes the primary scroll without knowing which widget owns it:

| Function | Does |
| --- | --- |
| `primary_scroll_offset()` | The offset, or `None` when no page shown claimed it |
| `scroll_primary_to(x, y)` | Moves it, and asks for a frame; `false` when no page shown claimed it |
| `claim_primary_scroll(scroll)` | What `ScrollPage` calls. The newest claim whose `PrimaryScroll::is_shown` answers true wins; a dropped one leaves the others |

The web location adapter keeps the page's position per history entry through these (see
[docs/location.md](location.md)). Where the document scrolls the page it reads and moves the document's
scroll directly, since the app hears of a scroll one frame late.
