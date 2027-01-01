# Surface size and breakpoints

Every tree is drawn on a surface: a window, a browser page, a terminal, an offscreen texture. A Telar
application can read how big that surface is, write lengths as a fraction of it, and choose values by its
width. All three work the same way on every target.

```rust
use telar::{breakpoint, use_surface_width};

let wide = use_surface_width() >= 1024.0;
let gutter = breakpoint(8.0).at(640.0, 16.0).at(1024.0, 28.0).follow();
```

<!-- rsx
[logic]
let gutter = signal(16.0f32);
-->
```rsx
[view]
col pad:$gutter
    box width:50sw max_width:100% height:10sh
```

## Reading the size

The size is in the logical units the app's layout is written in, the same units as `width:120`. Each side is
its own signal, so code that reads only the width does not re-run when only the height changes. On a phone
the browser toolbar can change the height while you scroll, and the width stays the same. A page whose
document scrolls (see [docs/primary-scroll.md](primary-scroll.md)) keeps its height while the toolbar
moves.

| Function | Reactive | Returns |
| --- | --- | --- |
| `use_surface_size()` | yes, both sides | `Size` |
| `use_surface_width()` | yes | `f32` |
| `use_surface_height()` | yes | `f32` |
| `peek_surface_size()` | no | `Size`, for event handlers |
| `use_laid_out_surface_size()` | yes | `Size`, as the last layout pass saw it |

The runner sets the size before it builds the tree, so the first build already has the real size. Then it
updates the size on every resize, before the tree gets the `WindowResized` event. So the layout pass for a
resize uses the new size. `set_surface_size` writes the size. The runner calls it. A test, or a tool with no
platform, can call it too.

Between the resize and the next layout pass, the size has moved and the boxes have not. Code that holds a box's
laid-out rect against the surface's edge, as a list does to build only the rows on screen, reads
`use_laid_out_surface_size()`, which moves in the same pass as the rects.

### More than one surface

Each surface has its own size. A component reads the size of the surface it was built on. That is also true
in its effects and memos and in the event handlers that surface dispatches, because each one runs inside its
own surface. When a side panel is resized, a component in the main window is not notified.

## Surface units

A length can be a fraction of the surface, in hundredths, like `%`. The difference is that `%` is a
fraction of the parent, and these are a fraction of the surface.

| `.rsx` | Rust | Fraction of |
| --- | --- | --- |
| `50sw` | `SizeDimension::SurfaceWidth(0.5)` | the surface's width |
| `50sh` | `SizeDimension::SurfaceHeight(0.5)` | the surface's height |
| `50smin` | `SizeDimension::SurfaceMin(0.5)` | the shorter side |
| `50smax` | `SizeDimension::SurfaceMax(0.5)` | the longer side |

They are named after the surface and not the viewport because a window and a terminal have a surface too.
You can use them anywhere a length is accepted: sizes, min and max sizes, flex basis, padding, margins, insets,
gaps and grid tracks (`cols(25sw 1fr)`, `cols(fill 20smin)`, or `TemplateTrack::length(SizeDimension::SurfaceWidth(0.25))`
in Rust).

The layout engine resolves them. When a style is applied to a node, each fraction becomes pixels for the
current size of the surface. On a terminal, those pixels are then snapped to whole cells, like any other
length. The cell a `stroke` reserves for its frame is also worked out from the resolved padding, so
padding written in surface units counts as the cells it resolves to. When the surface is resized, the engine resolves only the nodes that use these units again, and lays
them out on the next pass. Nothing in the view re-runs: `width:50sw` is a literal, so the transpiler does not
wrap it in an effect.

### Text sizes and tracking

`font_size:` and `letter_spacing:` take the same surface units, and `em` as well:

```rsx
// Half again the size this column inherits.
col font_size:1.5em
    text "ADRIEL" font_size:22sw letter_spacing:-0.04em
```

| `.rsx` | Rust | Is |
| --- | --- | --- |
| `24` | `TextLength::Px(24.0)` | pixels, as before |
| `1.5em` | `TextLength::Em(1.5)` | for a size, a multiple of the size inherited; for tracking, of the text's own size |
| `22sw`, `10sh`, `5smin`, `5smax` | `TextLength::SurfaceWidth(0.22)`… | a fraction of the surface, as for a box |

A container's declaration (`Declared::with_font_size(TextLength::…)`) is resolved by the tree for each text
below it, against the size it inherits and the surface it is on; a `text` resolves its own with
`TextStyle::with_font_size_in(length, use_surface_size())`. Either way the surface is read only for a fraction of
it, so a resize re-styles just the text that depends on it, and the text is measured again at its new size.
Renderers only ever see pixels: a web document is told the resolved size, as it is for a box's surface units,
because `vw` names the viewport and the surface is not always the viewport. A terminal draws a cell whatever the
size, so there a size is only the band a heading reserves, rounded to cells like any length.

### A line fitted to a width

`font_size:fit(…)` asks for a width instead of a size: the text takes the size that sets its one line to it.

```rsx
col pad_x:24
    text "ADRIEL" font_size:fit(48%, max_height:28sh) letter_spacing:0.04em
    text "BARRIENTOS" font_size:fit(60%, max_height:28sh) letter_spacing:0.04em
    text "320 wide" font_size:fit(320)
```

| `.rsx` | Rust | The line is |
| --- | --- | --- |
| `fit(60%)` | `FontFit::containing(0.6)` | that share of the content width of the box holding the text, as `%` is for a box |
| `fit(480)`, `fit(40sw)`, `fit(12em)` | `FontFit::new(TextLength::Px(480.0))`… | that length; `em` is of the size the text inherits |
| `fit($width)` | `FontFit::new(width.get())` | whatever `FitWidth` (or pixels) the expression gives, followed as it changes |
| `fit(…, max_height:56sh)` | `.with_max_height(TextLength::SurfaceHeight(0.56))` | no taller than that, measured as its line box (`line_height` included) |

Layout resolves it, on every target, through the surface's `TextMetrics`: the text's measure measures the
line at two sizes and solves for the size that sets it to the width, since a line's width grows in proportion
to its size plus whatever does not grow with it (tracking or a span in pixels). It resolves again when the
width of the box holding the text changes, and when the text, its style (family, weight, axes, features,
tracking), the fit, the surface it reads, or the [text metrics generation](fonts.md#faces-that-arrive-later)
does. A face that lands fits the line again in it.

- **The line scales whole.** The text's own lengths in `em` (its tracking) are of the fitted size, so the
  tracking scales with the line; tracking in pixels stays pixels.
- **It is one line.** A fitted text never wraps.
- **It goes on a `text`.** A container or a `span` that names `fit(…)` is a build error. In Rust it is
  `Text::fitting(content, layout, fit, style)` (`Text::runs_fitting` for runs); `style` is handed the size being
  tried.
- **A row sizes its items before it says how wide it is**, as CSS keeps a percentage out of a content
  contribution. A fitted text in a row measures those probes at the width it last heard and, the first time and
  after each resize, is laid out once more in the same pass at the width it then learns.
- **A share of a box with no definite width** — nothing but content all the way up — means nothing, and the
  text keeps the size it inherits.

| Target | A fitted line |
| --- | --- |
| web-dom | Measured by the document's measurer (a canvas, or a hidden element for axes and features); the element is handed the size in pixels, like any text unit. |
| web canvas, desktop, Android, headless | Measured by the shaper, and drawn at the size it found. |
| TUI | A cell is a cell whatever the size, so the line cannot grow toward a width: the text keeps the size it inherits, and its box comes to whole cells like any text's. |

Code that sizes text by measuring it itself — the way a fit had to be written before — reads
`use_text_metrics_generation()` to run again when a face lands; see [fonts.md](fonts.md#text-measured-by-hand).

## The safe area

Part of a surface can belong to the system: a phone's status and navigation bars, a notch, rounded corners, the
on-screen keyboard while it is up, a browser's own chrome over a page drawn to its edges. `use_safe_area_insets()`
says how far in from each edge, in logical units, reactively, per surface; `ScrollPage::keep_to_safe_area()` pads the
page by it as it moves, and anything else can pad or place itself by the value. A dialog, a drawer, a menu and anything
else drawn in an overlay stays inside it by itself, and a dialog left with too little room to keep its title and its
answers in view around its body scrolls whole.

When a view loses room under the control that holds the keyboard, as it does when the on-screen keyboard comes up, the
control is scrolled back into view; of an editor taller than the room left, the line its caret is on. A control the
person had scrolled away from stays where they left it. Only a scroll can do this, so a field outside of one has to be
placed by the safe area to stay clear of the keyboard.

| Target | The safe area is |
| --- | --- |
| Android | The decor view's root `WindowInsets`: the system bars, the display cutout and the soft keyboard (API 30), the system-window insets below that, which count the same. Read on resume, on every resize and each time the system says they changed, which the app's `TelarActivity` tells; in another native activity, only on the first two. |
| Web | CSS `env(safe-area-inset-*)`, read on each resize. Non-zero only where the page is drawn to the edges (`viewport-fit=cover`, which the built-in template asks for) on a device that keeps any. |
| Desktop, terminal, headless | Zero: the window manager keeps its decorations outside the surface. |

A platform reports it as `Event::SafeAreaChanged`, which the runner consumes and keeps with the rest of the surface's
environment: every tree it builds on the surface, a hot-reloaded one included, starts with the last insets reported.
A preview asks its canvas for insets with the `safe_area:` header option (see [previews.md](previews.md)).

## Breakpoints

`breakpoint(base)` starts with the value used below every threshold. `.at(min_width, value)` adds a step that
starts at that width. A width exactly at a threshold belongs to the step that starts there, like CSS
`min-width`. You can add steps in any order. A second step at the same width replaces the first.

- `value_at(width)` and `range_at(width)` are pure functions, for tests and for code that already has a width.
- `.follow()` returns a `Memo` of the value for the current surface. It is resolved again only when the width
  moves into a different range. A resize inside a range does not re-run anything that reads the memo. Two
  neighboring ranges with the same value do not count as a change either.

In `.rsx`, a breakpoint is ordinary Rust in `[logic]`, and you read it with `$`:

```rsx
[logic]
let gutter = breakpoint(8.0f32).at(640.0, 16.0).at(1024.0, 28.0).follow();
let tile = breakpoint(SizeDimension::Percent(1.0)).at(640.0, SizeDimension::Percent(0.48)).follow();

[view]
box pad:$gutter
    box width:$tile height:40
```

A layout value that can change — anything but a literal or arithmetic on constants — is already resolved again
whenever what it reads changes. That is the
`style_follows` mechanism described in [animations.md](animations.md). So a breakpoint needs no new syntax
and no registry entry. It also has the same cost as a theme switch: one relayout when a threshold is
crossed, and none for each pixel of the resize.

A component that stands another way where there is little width asks the theme's `breakpoint_narrow`, 640 by default, so
they all change at once: a dialog's `narrow_form`, a carousel's `narrow_per_view`, and a table's `narrow:` places, which
draw each row as one of a list rather than scroll it sideways.

## Where each target gets its size

| Target | Source | Units |
| --- | --- | --- |
| Web, both renderers | the host element's bounding box, measured on every frame. A window `resize` requests a frame. While a root `ScrollPage` is the document's scroll on web-dom, the host is as tall as the content, so the height is the layout viewport's (`documentElement.clientHeight`) instead | CSS pixels, rounded |
| Desktop | the winit window's `Resized`, divided by its scale factor | logical pixels |
| Android | the same winit path | logical pixels |
| Terminal | the terminal's `Resize`, as columns × rows | whole cells × the cell size the layout uses (8 × 16 by default). `width / layout_grid().x` is the column count |
| Headless | the size the window was created with, then each size from `HeadlessPlatform::with_resizes` | logical pixels |
| `TextureUi` | the texture's size divided by its pixel ratio | logical pixels |
| Embedded app (`telar-embed`) | the area the host gives the guest | logical pixels |

A breakpoint written once works on every target. On the default terminal grid, the width `640` is 80
columns.

**On a document, surface units are sent as pixels.** On the DOM target the browser does the layout, and it
gets the CSS the engine resolved. A surface unit is written there as the pixels it resolved to, not as
`vw`/`vh`/`dvh`. Those CSS units name the browser viewport, and that is not always the surface:

- the host can be an element smaller than the page;
- a scrollbar takes part of `100vw`;
- a phone toolbar makes `vh` and `dvh` different;
- the surface is measured in rounded pixels.

Only pixels are sure to give the same result as the layout engine. A box whose CSS contains surface units
also follows the surface size, so it writes new CSS on a resize, even when its own rectangle does not move.

## For a backend author

Send `Event::WindowResized { width, height }` in logical units whenever the surface changes size. The runner
passes it on to `set_surface_size` before the tree gets the event. A host that builds its tree outside the
runner calls `set_surface_size` itself, inside that surface's world, before building the tree and on every
resize. `TextureUi`, `telar::testing::mount`, the `telar-embed` driver and `cargo telar test` all do this.
