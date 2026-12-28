# Boxes among a paragraph's words

A box set among the runs of a paragraph: a key cap in "Press Ctrl K to search", a badge after a heading's
words, a button in the middle of a sentence. The paragraph stays one text, shaped, wrapped and measured as
one; the box is one unit in it that no line break cuts.

<!-- rsx
[logic]
let open_index = |_: Press| {};
-->
```rsx
text font_size:14
    span "Press "
    box pad_x:4 radius:3 stroke:$theme.border
        text "Ctrl K"
    span " to search, or "
    button label:"open the index" on_press:open_index
    span "."
```

Any element written among a `text`'s `span`s, a built-in box or a component, is a box set among its words, in
the place it is written. From Rust a box is a run, `TextRun::holding(item)`, in the runs of `Text::runs`; the
paragraph writes it as one `OBJECT_REPLACEMENT` (U+FFFC) whose span carries the box's size, `Span::inline`,
filled in each time the paragraph is laid out.

## Runs that come and go

An `if`, a `match` or a `for` among the runs holds `span`s and boxes alike, as many as it says now, and the
paragraph stays one text through every change: the sources of an answer still being written, a name that
becomes a link once it is known.

<!-- rsx
[logic]
use crate::ui::citation::Source;
let sources = signal(Vec::<Source>::new());
let writing = signal(true);
-->
```rsx
text
    span "The bridge opened in 1931"
    for source in $sources key source.id
        span " "
        citation source:(source.peek())
    if $writing
        span "…"
```

A box whose `key` stays keeps its node and all it holds, its focus and an open hover card included, wherever the
item goes in the list; its words follow what the item now says. One that arrives is built where it stands, and
one that is gone leaves at once, playing no exit. Reading, Tab and a copy follow the new order. The runs of a
loop follow one another as words do, so what stands between them, a space or a comma, is a run of its own and a
`gap:` is a build error; a `virtual` loop is one too, since a paragraph is laid out whole. From Rust the group is
a run, `TextRun::each(source, key, build)`, or `TextRun::each_positional(source, build)` for items with no key.

## How a box is set

| | |
| --- | --- |
| Size | Its own: it is laid out to fit what it holds, as a box in a row that names no width is. |
| Line | Stands on its line's baseline, by the first line of text inside it, or by its bottom edge when it holds none. A line holding a box taller than the line grows above, below or both by what the box needs. |
| Break | Never broken: where it does not fit beside the words before it, it moves to the next line whole. `kept_with_word` on the box keeps it on the line of the word before it. |
| Run style | What the run declares (its size, its face) sizes the line around the box as the run's text would. A link or a reading has nothing to go on, and is not used. |
| Behaviour | Its own: a control in it is pressed, hovered and focused as anywhere else, and a box in it can open a hover card, a tooltip or a menu. |
| Direction | Keeps its place in the line's order: in a paragraph read right to left the box after a word stands to its left, and in mixed directions it moves with the run it sits in. |

## A box that stays with its word

The number of a footnote, a citation's badge and the mark after a link belong to the word they follow, and one alone
at the start of a line reads as nobody's. `kept_with_word` keeps the box on that word's line: where the two do not
fit, the word moves down with it. A space between them still parts them, so it is written right after the word.

```rsx
text
    span "The bridge opened in 1931"
    row kept_with_word copies:"" to:(page_anchor("note-1"))
        text "1"
    span ", a year late."
```

It reads an expression too, `kept_with_word:$kept`. From Rust it is `InlineItem::kept_with_word`, on any widget.

## Reading, Tab and selection

A reader meets the box where it stands in the sentence: "Press", then the key cap's "Ctrl K", then "to search",
whichever lines the box and the words land on. The keyboard reaches a control in a box in the same order:
after the controls before the paragraph and before those after it.

A selection steps over a box as one character. A copy takes the words the box says it `copies:` in its place, or
those it shows, so the paragraph above copies as "Press Ctrl K to search, or ." with the button's label left
out, since a control's text is not text a person selects; a box showing no words copies as nothing. In the formatted version of the copy those words keep their marks and
links, and a box that is a link, or says `copied_as:(CopiedAs::Link(…))`, is one there. A
paragraph inside a box is part of the paragraph holding the box, never one of its own in the block.

## On each target

| Target | A box among the words |
| --- | --- |
| Desktop, Android, web canvas, headless (GPU and software) | A stand-in the shaper sizes to the box and never draws, at the box's width and on the baseline; the box is laid out and drawn where the stand-in landed, and measure, draw and hit-testing read the same lines. |
| web-dom | An inline element in the paragraph's element, between the words before and after it, `display: inline-flex` (or `inline-grid`, `inline-block`) and `vertical-align: baseline`: the browser breaks the lines and sets the box itself, as it sets any inline element. A browser would break on either side of the box whatever stands there, a comma or a bracket too, so where the other targets do not break the box is set inside a `span` that says so. A control is not selectable there, as everywhere. |
| TUI | As many cells as the box is wide, in the row its first line sits on; a box taller than a row grows the paragraph's rows under it. |

## Limits

- Horizontal text only, as every paragraph.
- A box wider than its whole line overflows it rather than breaking.
- A paragraph holding boxes is measured with them: a box that grows or shrinks measures the paragraph again.
