# Text case, underline and strike-through

Text properties that change how a text is shown without changing what it says: the case its glyphs take, a
line drawn under them and a line drawn through them. They flow down the tree like `font_weight`, so a
container names them for every text beneath it and a `span` for its own run.

<!-- rsx
[logic]
let hovered = signal(false);
-->
```rsx
// Every label inside in capitals.
col text_case:upper letter_spacing:0.08em
    // Written "Work" in the catalog, shown "WORK".
    text "{t!(\"nav.work\")}"
    text "{t!(\"nav.contact\")}" underline:$hovered underline_offset:4
text "Write to me" underline underline_offset:0.18em decoration_thickness:2 decoration_color:$theme.accent
text
    // A price taken back, struck in a quieter color.
    span "was 40" strikethrough decoration_color:$theme.muted
    span " now 32"
```

| Attribute | Takes | What it does |
| --- | --- | --- |
| `text_case:` | `upper` · `lower` · `capitalize` · `none` | The case the glyphs show. `capitalize` puts the first letter of each word in title case and leaves the rest as written, as CSS does. |
| `underline` | bare, `true`/`false`, or a `$`-reading expression | Draws the line. Reading state, it follows a hover or a selection. |
| `strikethrough` | the same | Draws a line through the glyphs, beside the underline or alone: a price taken back, a task done. |
| `underline_offset:` | pixels, `em` of the text's size, or a fraction of the surface | From the baseline down to the line's top edge, as CSS `text-underline-offset`. |
| `decoration_thickness:` | the same lengths | How thick the lines are, the underline and the strike-through alike; never thinner than a device pixel. |
| `decoration_style:` | `solid` · `wavy` | How both lines are drawn. |
| `decoration_color:` | a color | Both lines' color; the text's own when unset. |

Without `underline_offset` or `decoration_thickness` a line takes the face's own metrics (the underline's from its
`post` table, the strike-through's height and thickness from its `OS/2` table), as a browser does for `auto`.
The two lines share their style, thickness and color, as a document's `text-decoration` does, so a text both
underlined and struck is drawn the same everywhere. In Rust they are `TextCase` and `TextDecoration` on
`TextStyle` (`.with_text_case(…)`, `.with_underline(true)`, `.with_strikethrough(true)`,
`.with_underline_offset(4.0)`, …) and the same builders on `Declared`.

## A run on a ground of its own

```rsx
text "A search for "
    span "render" fill:$theme.primary.with_alpha(0.3)
    span " finds the renderer."
```

A `span`'s `fill:` is a color drawn behind its words across the height of each line they take, under the band of a
selection: what a search found, a word called out. It is one color, never a gradient, and takes an `Option` of one for a
ground shown only sometimes. In Rust it is `TextRun::fill`, or `Span::with_fill`. A document writes it as the run's
`background-color`, which reaches as high as its letters do rather than the whole line; a terminal colors the cells.

## The case is applied where the text is measured

A case is not a paint: `STRASSE` is wider than `straße`, so the string a target measures and the string it
draws have to be the cased one, or the box is laid out for text it does not hold. `renderer_core::case_text`
is the one mapping every measurer and shaper runs before measuring, shaping and hit-testing, so a cased label
takes the same room on every target. The text itself, and everything that reads it, keeps what was written:
the accessibility snapshot names the box by its source string, a document holds it as its text content, a
link run keeps its range, and a press on a cased run answers with the byte it was written at.

The mapping is Unicode's full case mapping, with the language-specific rules CLDR gives (`icu_casemap`):
Turkish and Azerbaijani dot their capital `İ`, Greek drops its accents in capitals, Lithuanian keeps its dots.
The language is the text's own: the nearest `lang:` on it or above it, or the active locale when none is —
the same resolution a document writes its `lang` attributes along, so the browser and the shaper choose the
same rules. A `span` may ask for its own case; it is mapped on its own, so its range still covers exactly its
words. A field (`input`) shows the case it was typed in, whatever it inherits: its caret and selection index
the value.

## On each target

| Target | Case | Underline and strike-through |
| --- | --- | --- |
| web-dom | `text-transform`, under the element's `lang`. The text is measured cased by the canvas measurer, which is what `layout_parity.test.rs` holds against the browser. | The `text-decoration` longhands, `underline`, `line-through` or both, with `text-decoration-skip-ink: none` because no other target lifts the line around a descender. A gradient-filled text's line takes the gradient's first stop: CSS paints a decoration in a color only. |
| web canvas, desktop, Android, headless (GPU and software) | The shaper cases the string before shaping it. | Drawn from the shaped lines, one stroke per line per run and per line it asks for, beneath the glyphs or through them, its edges snapped to device pixels. |
| TUI | The cells show the cased string, measured in the same cells. | The SGR underline and crossed-out attributes on the run's cells. A cell has no offset, thickness or color of its own to give a line, so those are ignored. |

## Limits

- A `span` cannot take away an underline or a strike-through its paragraph draws on web-dom: CSS draws a decoration across a box's
  inline children and none of them can remove it. On the other targets it can.
- A text shadow casts no shadow of either line.
