# Previews

A preview is one component in one state, rendered on a canvas of its own with no application around it. The same
preview is shown in the component workshop, played and checked by `cargo telar test`, and snapshotted: write it
once and all three read it.

```sh
cargo telar preview              # open the workshop on every preview, or bring the open one forward
cargo telar preview <ID>         # open it on one preview, or move the open workshop there
cargo telar preview --list       # print every preview's id and exit
cargo telar preview --png out/   # render each preview and matrix cell to a PNG, with no window
cargo telar preview --target web # serve the workshop on http://localhost:8080 (or a free port), rebuilt on every change
cargo telar preview --export site/ --target web # export the workshop as a static site
cargo telar test                 # build, play, accessibility-check and snapshot every preview, headlessly
```

Previews exist only under the `telar/previews` feature, which every preview command turns on. A build without it
compiles none of them, so a shipping binary carries no preview code.

## Previews in `.rsx`

A `[previews]` section names the component's page in the workshop, and a `[preview]` section is one variant of it:

<!-- rsx file:checkbox.preview.rsx -->
```rsx
[previews "Controls/Checkbox" layout:centered matrix:themes]
Use `switch` for a setting that applies at once, a checkbox for one confirmed with a button.

[preview "Default"]
checkbox label:"I agree to the terms"

[preview "Bound" signals(agree:false)]
col gap:8
    checkbox selected:agree label:"I agree"
    text "agree · {$agree}"

[play]
canvas.click(by_role(Role::CheckBox).named("I agree"))?;
canvas.expect_text("agree · true")?;
```

- **`[previews "Group/Title" …]`** is optional and comes once per file. The title is the path the previews are
  listed under in the sidebar; it defaults to the component's name. The prose under it is the top of the
  component's Docs page, and its header options are inherited by every `[preview]` in the file. A preview's own
  option wins, and `tags` add up.
- **`[preview "Name" …]`** is a variant. Its body is a node tree, as in `[view]`. A file may hold any number of them.
- **`[play]`** follows a preview and holds verbatim Rust that drives it; see [Play](#play).
- A `.rsx` file written for a component keeps its previews beside its `[view]`. A **`checkbox.preview.rsx`** file
  holds previews alone, with no `[view]`, for the component named by its file stem: use it when the component is
  written in Rust, or when the previews would drown the component. A file of previews with no `[view]` under any other
  name is a build error. Named after a built-in tag, `scroll.preview.rsx`, its Docs page says what the tag is for and
  lists the attributes it takes, from the same tables hover reads.

Header options are `key:value`, on `[previews]` and on `[preview]` alike. A misspelled one is a build error on its
own line, which lists the keys it takes.

| Option | Value | Sets |
| --- | --- | --- |
| `layout` | `padded`, `centered`, `fullscreen` | How the canvas places the preview: top-start with padding (the default), centered at its own size, or edge to edge with no frame |
| `viewport` | `390x844` | The canvas size, in logical px; without it, the size that shows a `surface` whole, and otherwise 800x600 in `cargo telar test`, the snapshots and the Matrix view, where the workshop's canvas fills its stage |
| `bg` | `#202020` | The canvas background |
| `mode` | a registered mode's name | The theme mode the preview opens in; a name no mode is registered under fails the preview, saying so |
| `locale` | a BCP 47 tag, checked when the `.rsx` is transpiled | The language the preview opens in |
| `dir` | `ltr`, `rtl` | The writing direction, whatever the locale's own |
| `safe_area` | `47,0,34,0` | How far in from each edge, top, right, bottom and left in logical px, the system keeps the canvas for itself, as a device's notch and home indicator do, so the preview shows what keeps clear of them; a device the workshop's toolbar shows the canvas as brings its own |
| `tags` | `[stateful slow]` | Free-form labels the workshop filters by |
| `matrix` | `themes`, `(…)` or `[(…) (…)]` | The cells the preview is also rendered across; see [Matrices](#matrices) |
| `decorator` | a Rust path | A fn wrapping the preview's root, for a provider or a frame every variant needs |
| `fixture` | a Rust path | A fn called before the preview is built, to seed state |
| `surface`, `animate` | `360x240`, a bare flag | Mount the preview as a window of that size, playing its enter transition with `animate`, instead of as a tree, on a canvas that shows it whole: its size, with the page padding around it under `layout:padded` |
| `snapshot` | `end`, `start`, `both` | Which moments of the play its snapshots keep: as the play leaves the canvas (the default), as it opens, or both; see [Snapshots](#snapshots) |
| `args` | `none` | Keep the root's literal attributes fixed; see [Args](#args-and-controls) |
| `props` | `(SelectProps<&'static str>)` | The props type the docs describe, for a component whose props are generic over a type its call infers, which a preview cannot name from its root alone |

The editor completes these keys and explains each on hover.

## Previews in Rust

A component written in Rust previews itself with `preview!`, which returns a `Preview` to configure with setters.
Write previews, and the fn that lists a crate's, inside `telar::__previews!`, which expands to nothing unless
`telar/previews` is on:

```rust
use telar::Role;
use telar::preview::{Layout, Preview, by_role, preview};

telar::__previews! {
    pub fn telar_all_previews() -> Vec<Preview> {
        vec![
            preview!(button: ButtonProps, "Primary", |p| {
                button(
                    ButtonProps::props()
                        .label(p.arg("label", "Save"))
                        .variant(p.arg("variant", Variant::Solid))
                        .build(),
                )
            })
            .title("Controls/Button")
            .layout(Layout::Centered),
            preview!(button: ButtonProps, "Counting presses", |p| {
                let pressed = p.signal("pressed", 0u32);
                button(
                    ButtonProps::props()
                        .label("Press me")
                        .on_press(move |_| pressed.update(|n| *n += 1))
                        .build(),
                )
            })
            .play(|canvas| {
                canvas.click(by_role(Role::Button).named("Press me"))?;
                canvas.expect_action("on_press", 1)
            }),
        ]
    }
}
```

- **`button: ButtonProps`** names the component under preview and its props type. The props feed the Docs page and
  refine the control of each arg named after a prop. The type can be left out for a component with no derived
  props. When it is written, every callback the body hands to `button`, a `Handler` of up to three arguments, is
  logged in the Actions panel with its arguments. An optional callback the body leaves unset stays unset, since its
  presence can be what a component does (`tag`'s `on_toggle` makes it a filter): set it, even to `|| {}`, for a play
  to expect its calls.
- **`"Primary"`** names the variant and, slugged, ends its [id](#ids). A name with no letter or digit is a compile
  error.
- **`|p| body`** builds the tree and returns what a component call returns, `Result<impl LayoutItem, LayoutError>`.
  It is compiled as a fn, so it cannot capture anything.
- **Setters** follow the `.rsx` header options: `title`, `docs`, `layout`, `viewport`, `bg`, `mode`, `locale`,
  `dir`, `safe_area`, `tags`, `decorator`, `surface`, `matrix`, `play` and `snapshot`, plus `a11y_ignore` (see
  [Accessibility checks](#accessibility-checks)).

A crate that writes previews in Rust and also has `.rsx` previews lists both from one `telar_all_previews`, with the
`.rsx` ones through `telar_rsx_previews()`:

```rust
telar::__previews! {
    mod previews;

    pub fn telar_all_previews() -> Vec<telar::preview::Preview> {
        [telar_rsx_previews(), previews::previews()].concat()
    }
}
```

A crate with `.rsx` previews only needs nothing: `telar::app!` and `telar::rsx_modules!` define
`telar_all_previews` for it.

## Args and controls

An arg is a value of a preview the workshop can change while the preview is on screen. There are two kinds:

- **Plain args** are read when the preview is built: `p.arg("label", "Save")` in Rust, and in `.rsx` every literal
  attribute of the root component call (a string, a number, a bool or flag, a hex color, a `Path::Variant`). They
  are declared with no extra syntax, and changing one builds the preview again. A value containing `$` or a closure
  stays fixed, and `args:none` in the header fixes all of them. A plain arg the body hands anywhere else, to a component
  nested in a column for instance, is declared in `args(tone:Tone::Ink)` and read bare, as `tone`: the value itself,
  so a prop that takes a plain value takes it. `$` reads a signal, and an `args(…)` name is none.
- **Signals** are shared with the tree: `p.signal("pressed", 0u32)` in Rust and `signals(agree:false)` in `.rsx`,
  read as `$agree` and handed on bare, as `agree`. They are two-way, so the tree can write what the control shows, and changing one does not
  rebuild the preview.

`p.arg` returns the default's own type, so a setter's `into` coerces it as a literal would. A name is declared once,
in `signals(…)` or in `args(…)`; setting it there and as a literal on the root is a build error: bind the root to it
with `agree:agree`.

In `.rsx`, as in Rust, every callback the body hands to the component under preview is logged in the Actions panel: the
file's own component, or the one a `x.preview.rsx` is named after, wherever the body calls it. A call to another
component, a remove button in a tag's `action` for instance, is logged by the body itself through `actions`, the
canvas's action log, written bare as a value is: `on_press:(move |_| actions.log("remove", vec![label.to_string()]))`. No arg takes the
name. A link followed anywhere on the canvas is logged there too, whatever component it is on; see [Play](#play).

The type of an arg decides its control, and the prop of the same name refines it:

| Type | Control |
| --- | --- |
| `bool` | A toggle |
| Numbers | A number field, kept within `#[props(control = range(0, 24))]`, or a slider across that range with `range(0, 1).slider` |
| `&'static str` (leaked when overridden, in preview builds only), `String`, `Reactive<String>` | A text field; `control = multiline` grows it |
| `Color`, `Reactive<Color>` | A color picker |
| An enum with `#[derive(PreviewArg)]` | A menu, or segments for four variants or fewer |
| `Option<T>` | `T`'s control, with a way to leave it unset |
| `RwSignal<T>` | `T`'s control, two-way |
| Callbacks | Not a control: each call is logged in the Actions panel |
| `Children`, `Template<T>`, slots, `t"…"` | Not a control |

A type without `PreviewArg` is shown read-only. A prop whose type is a parameter of its props struct, as a slider's `value` is, names no control, since one schema serves every instance: the arg feeding it takes the control its value has. `#[props(control = …)]` on a prop takes `range(min, max)`,
`step(n)`, `slider`, `multiline`, chained as in `range(0, 1).step(0.01).slider`, or `read_only`. A control that does not fit its prop's
type leaves the control as it was.

A `.rsx` preview refines the control of its own args in its header, in the same vocabulary, where no prop of the
same name can say it: an arg bound to a prop whose range the call sets, as a slider's value is.

<!-- rsx
[view]
slider label:"Opacity" value:(signal(0.4f32))
-->
```rsx
[preview "Default" signals(opacity:0.4f32) controls(opacity:range(0, 1).step(0.01).slider)]
slider label:"Opacity" value:opacity
```

A name in `controls(…)` that is no arg of the preview, declared or written on its root, is a build error, as is a
refinement outside the vocabulary. In Rust, an `ArgSpec` takes `.refine(|control| control.range(0.0, 1.0))`.

Edited args live in memory for the run. They survive a hot reload, not a restart, and the workshop's address carries
them.

## Matrices

A matrix renders one preview once per combination of values, to check a look across themes, languages and sizes.
Write it in the header, either inline:

<!-- rsx
[view]
button label:"Save"
-->
```rsx
[preview "Sizes" matrix:(mode:[light dark] locale:[en ar] viewport:[390x844 1280x800] size:[small large])]
button label:"Save" size:small
```

or by name, from `telar.toml`:

```toml
[telar.previews.matrices]
themes = { mode = ["light", "dark"] }
rtl    = { "(dir locale)" = [["ltr", "en"], ["rtl", "ar"]] }

[telar.previews.viewports]
phone  = "390x844"
laptop = "1280x800"
```

<!-- rsx
[view]
button label:"Save"
-->
```rsx
[preview "Default" matrix:rtl]
button label:"Save"
```

- **Environment axes** are `mode`, `locale`, `dir` and `viewport`. A viewport value is a size such as `390x844` or a
  name from `[telar.previews.viewports]`.
- **Any other key names an arg** of the preview, declared in `signals(…)` or `args(…)` or written as a literal on the root, and
  takes values in their text form: `12`, `true`, `small`, `Primary`, `#ff8800`, `"Save"`. A value of the shared
  vocabulary is its word, as a `.rsx` prop writes it (`size`, `variant`, `tone`), and an enum deriving `PreviewArg` its
  variant's name. A component's size is one of them, its `size` arg, since nothing inherits one:
  `size:[small regular large]`, or `size = ["small", "regular", "large"]` in `telar.toml`. A link, stored state or matrix
  that still writes the variant's name (`Small`) gives the arg its default, as the removed `control_size` setting is
  skipped; a matrix that still writes the old `control_size` axis is refused, naming that arg.
- **An axis written alone takes every value it has**: `matrix:(mode variant tone)`. `mode` is every registered mode,
  `locale` every locale of the application's catalog, `dir` both directions, `viewport` every name in
  `[telar.previews.viewports]`, and an arg every value its prop picks among: an enum's variants, or `false` and `true`.
  An arg whose prop has no fixed set of values, or that is no prop of the root, has no cells to give, and the run says
  so: list its values instead.
- The cells are the product of the axes, the first outermost. `themes` is built in: every registered mode, side by
  side. A package's own `themes` replaces it.
- **Axes written together** in parentheses vary side by side rather than across each other: each value is a
  parenthesized list of one value for each, the first in one cell, the next in the next, so
  `(mode (dir locale):[(ltr en) (rtl ar)])` shows each mode left to right in English and right to left in Arabic, four
  cells rather than eight. Each lists as many values, and one may repeat where another differs: `(rtl ar) (rtl he)`. A
  cell's id names each of them, `--dir=rtl--locale=ar`, and the Matrix view gives them one row or column. In `telar.toml` the key names them in parentheses and each value
  is a list, `"(dir locale)" = [["ltr", "en"], ["rtl", "ar"]]`; in Rust,
  `Axis::Together(&[Axis::Dir(&[…]), Axis::Locale(const { &[…] })])`.
- **Several grids** in brackets are expanded each on its own, their cells listed one grid after another, so a size
  grid and a tone grid take six cells and fourteen rather than their product: `matrix:[(mode size) (mode variant tone)]`.
  Each grid is a name or axes in parens. In Rust, `.matrix(Matrix::Grids(&[Grid::Axes(&[…]), Grid::Named("themes")]))`.
- In Rust, `.matrix(Matrix::Named("themes"))` or `.matrix(Matrix::Axes(&[Axis::Dir(&[…]), Axis::Arg("size", &["12", "16"])]))`, and
  `Axis::RegisteredModes`, `Axis::CatalogLocales`, `Axis::ProjectViewports` or `Axis::ArgValues("variant")` for an axis
  written alone.

`cargo telar test` and the snapshots treat each cell as a preview of its own, and its play runs in every cell of
the matrix the preview declares. The workshop's Matrix view lays the cells out in a grid, one under another for a
matrix of several, and builds one from the axes you pick for a preview that has no matrix: the environment's, and
each arg with a fixed set of values, a component's `size` among them. Every cell takes the args edited in the
Controls panel under its own values, so a grid of sizes changes all at once as a label or a tone is edited.

## Ids

A preview's id is `<crate>--<component>--<slug(name)>`, where the slug keeps letters and digits, lowercased, and turns
every other run of characters into one `-`: `"Long body"` is `long-body`. A matrix cell appends `--<axis>=<value>` for
each axis, in order. Two previews of one crate with the same id fail the test run.

Ids are stable across builds, so they name the preview on the command line (`cargo telar preview <ID>`,
`cargo telar test --preview '<glob>'`), in workshop links, in the editor, and in the snapshot files. `cargo telar
preview --list` prints them.

## Play

A play drives the mounted preview as a person would, then asserts on what it left. In `.rsx` it is a `[play]` zone
under its preview, and in Rust `.play(|canvas| …)`. The body is Rust, `canvas` is a `telar::preview::Play`, every
step returns a `Result`, and `?` ends the play at the first one that fails. It is the visitor an application's own tests
use, with what is a preview's added ([testing.md](testing.md)). `Role`, `by_role` and `by_text` are in
scope in a `[play]` zone, and an `Ok(())` is added at its end.

| Does | Steps |
| --- | --- |
| Acts | `click`, `double_click`, `click_with`, `click_outside`, `secondary_click`, `long_press`, `hover`, `hover_toward`, `scroll`, `drag`, `fling`, `type_text`, `press`, `press_with`, `tab`, `tab_back`, `set_app_attention`, `set_connection` |
| Waits | `settle`, `advance`, `finish_tasks` |
| Asserts | `expect`, `expect_absent`, `expect_text`, `expect_no_text`, `expect_focused`, `expect_cursor`, `expect_toggled`, `expect_expanded`, `expect_checked`, `expect_described`, `expect_inside`, `expect_busy`, `expect_current`, `expect_value`, `expect_action`, `expect_followed`, `expect_accessible` |

A step finds its target in the accessibility tree, as a screen reader would: `by_role(Role::Button).named("Save")`,
`by_text("Sign in")`, with `.containing(…)` and `.nth(i)` to narrow a match. A control without a name or a role
cannot be found, which is the point. Each step dispatches the events a person's input would and settles the frame
before it returns. While a modal layer is open the page behind it is not in the tree, as it is not for a reader, so
a tap that puts a dialog or a drawer away is `click_outside(by_role(Role::Dialog))`: a press in the widest room
beside the target. An alert dialog (`Role::AlertDialog`) stays up through one.

A step made with the pointer or a finger reaches its target as a hand would. It scrolls the target into view first, in
every scroll it sits in and no further than it has to, unless enough of it already shows, and aims at the middle of the
part that shows. It fails, saying which, where nothing scrolls the target onto the canvas, which a `viewport` that
holds it answers, and where something else takes the pointer there, once scrolling the target to the middle of its view
has not cleared it of a header that stays put. That holds for a box no reader is told of too, unless it hands the
keyboard on to the target, as the cells drawn over a field for a code do. The steps of the keyboard, `press`,
`press_with`, `tab` and `tab_back`, go where the focus is, which scrolls into view as it does for a person, and an
`expect` reads the tree, where what is scrolled away still is.

`set_app_attention` and `set_connection` say of the canvas alone what the system would say of the application
([what each target says](targets.md#what-each-target-says-of-the-app)), so a preview is offline in a workshop that is not:

```rust
canvas.set_connection(Connection::Offline)?;
canvas.expect_text("No connection")?;
```

What a canvas shows from a server is its own too, and its `fixture` says what the server answers
([remote data](remote-data.md#in-a-test-and-in-a-preview)). It finds nothing of what the application keeps between runs,
a [stored choice](user-preferences.md) included, and leaves nothing for the next.

`scroll(row, dx, dy)` turns the wheel over `row` toward the end of what it scrolls. No other step needs it: it is for a
play about the scrolling itself, as one that loads more rows at the end of a list:

```rust
canvas.scroll(by_text("Afghanistan"), 0.0, 600.0)?;
canvas.expect(by_role(Role::ListItem).named("Chile"))?;
```

What a play reads off the canvas it reads with `within`, which runs a closure on the canvas with its locale, direction
and theme in force rather than the host's. A component's own words, a Close button or a month's name, are found in the
language the cell shows them: `by_role(Role::Button).named(canvas.within(|| strings::text(strings::CLOSE)))`, or
`canvas.within(|| Calendar::current(None))` for the names of its dates.

`press_with` and `click_with` hold modifiers through the key or the press, named as a chord writes them and read in
the keyboard convention in force: `press_with(Key::Named(NamedKey::ArrowDown), "Shift")` extends a selection, and
`click_with(row, "Mod")` is a Ctrl-click, a Command-click on a Mac. Background work the canvas starts, `spawn_task`,
`spawn_stream` and `spawn_future`, as it is built or on a step, is held on the canvas rather than handed to a worker,
so a play sees what the work leaves while it runs, a spinner, a row announced busy, and `finish_tasks` then runs it to
its end, in the order it was started, and what it hands back, the same on every target. Work what comes back starts is
run too, up to `TASK_ROUNDS` rounds. Once the play lets the canvas go, its work goes to the workers again.

Every press a play makes says how many presses in a row it is, as a platform that counts them does, so no step
waits on the clock: `click` is always a single press, two `click`s are two, and `double_click` presses twice, the
second counted as the second of a run, which is what activates a row or maximizes a window.

A stroke takes the time a hand would. `drag` moves the pointer at a steady `DRAG_SPEED`, a deliberate drag that
lands what it moves where it was let go, and `fling` at `FLING_SPEED`, a throw that carries a panel or a list on.
The canvas's clock moves with each step of the stroke, so whatever reads a gesture's speed sees that pace, and a
wait the stroke brings due runs on the way. No other step but `hover_toward`, `long_press` and `advance` moves the clock.

`hover` lands the pointer on the middle of its target, as a hand that jumps there. `hover_toward(from, toward, on)`
moves it the way a hand heads somewhere: from the middle of `from` along the straight line toward the middle of
`toward`, at `POINT_SPEED`, stopping on `on`, midway along the stretch of the line over it, so whatever reads where the
pointer is heading sees it on its way. `on` is `toward` itself for a pointer that arrives, and the step fails where the
line never crosses `on`. A submenu that should stay while the pointer crosses the rows between its branch and it, and
go once the pointer stops on one of them, reads:

```rust
let hover = canvas.within(HoverTokens::current);
canvas.hover_toward(theme.clone(), dark.clone(), zoom.clone())?;
canvas.expect_expanded(theme.clone(), true)?;
canvas.advance(hover.close_delay())?;
canvas.expect_expanded(theme, false)?;
```

`secondary_click` and `long_press` ask for a context menu, as a mouse and a finger do. `long_press` lands a finger on
its target, holds it still for the canvas theme's `motion_long_press` on the canvas's clock and lifts it, so
what the long press opens is open when the step returns, and the lift activates nothing under the finger:

```rust
canvas.long_press(by_text("Frame 1"))?;
canvas.expect(by_role(Role::MenuItem).containing("Cut"))?;
```

A link never leaves a preview's canvas, in the workshop or headless: following one, on a press, Enter or with
Ctrl, Cmd or Shift held, opens nothing, adds nothing to the host's history and switches no locale, and is logged
in the canvas's action log as `followed` with where it went instead, marked `beside` when it was asked for a view
beside this one. An anchor is still revealed when a box on the canvas answers to it. `expect_followed` asserts
where the last link followed went, written as `to:` takes it:

```rust
canvas.click(by_role(Role::Link(Link::default())).named("Read the guide"))?;
canvas.expect_followed(Location::root().segment("guide"))?;
canvas.click(by_role(Role::Link(Link::default())).named("View the source (external link)"))?;
canvas.expect_followed(external("https://example.com/telar"))?;
```

The workshop runs a play on the canvas and lists its steps in the Interactions panel; a failed step is red, with
the frame it left. `cargo telar test` runs it on a headless canvas.

## Accessibility checks

Each preview and cell is checked for what would keep someone from using it, by rule: `unnamed-control`,
`unnamed-widget`, `symbol-only-name`, `unnamed-picture`, `missing-state`, `structure`, `heading-order`, `landmark`,
`contrast`, `boundary-contrast`, `hidden-focusable`, `focus-indicator` (errors), and `target-size`, `focus-order`,
`missing-lang` (warnings). An unnamed widget is a list box, tree, grid, tab list, radio group, dialog, progress bar
or column header with no name: give it one with `a11y_label:` or the component's `label`. A missing state is a box
to tick that does not say whether it is on, a slider that does not say where it stands, or a combobox showing a list
it does not point at. Structure holds a set to what it is made of and an item to a set of its own: a `role:list`
holds `role:listitem`s and nothing else a reader is told, so a rule between them is hidden with `a11y:hidden`. A
heading goes at most one level deeper than the one before it, the first at any level. Landmarks, the regions a
reader jumps between, are told apart by their role and name, and a surface has one main region, inside no other.
Boundary contrast holds a field, box to tick, switch, slider or select to 3:1 against what it is drawn on, by its
own fill or edge or by the frame drawn round it. Like text, a control is judged only where the canvas shows it: one
a scroll or a clip keeps out of view is not judged, and one partly in view is judged by the part that shows. For the
focus indicator each Tab stop is given focus in turn, which brings it into view in every scroll it sits in as Tab
does, and the canvas around it compared with the same view with nothing focused, so a control far down a long page
is judged as it is drawn on screen: the ring has to stand 3:1 from the control's fill and from what is around it, in
one of its two bands; a list or menu is judged by the cursor on its current item, and a field pointing into a list
beside it, as one over its suggestions, by its own ring. A stop that a clip still keeps out of view with focus on it
shows nothing where the keyboard is, and is reported for it. Each stop reads only its own neighborhood of the two
frames, and what a reader is told about the canvas is read once for the walk rather than once a stop, so the check
of a long page grows with the number of its stops times the frame it draws, not with the square of the page: a page
that builds only the rows its scroll shows ([virtual zones](drag-session.md#a-long-list), `for … virtual`) is
checked in what a screenful costs. Focus goes back where it was once the check is done. The workshop's Accessibility
panel shows the findings of the canvas on screen, and `expect_accessible()` in a play asserts there are none. A
canvas with no `locale` of its own is in the language the app's setup chose, or else its catalog's default, in the
workshop and in `cargo telar test` alike.

A preview that breaks a rule on purpose, such as a dense layout with small targets, says so, and the checks leave
that rule out: `.a11y_ignore(&[Rule::TargetSize])` in Rust.

## Snapshots

A snapshot is two files per preview and per matrix cell, kept under the package's `snapshots/`:

| File | Is | Compared |
| --- | --- | --- |
| `<id>.png` | The preview drawn on the CPU rasterizer | Pixel by pixel, within a tolerance |
| `<id>.draw.txt` | The draw commands behind it, one per line | Exactly, so a pull request shows a padding change as a rect that moved |

Text is set only in the fonts the package declares under `[[telar.fonts]]`, so the files are the same on every
machine; declare a font for a project that snapshots text. Commit both files.

A preview with a [play](#play) is snapshotted as its play leaves the canvas, which is what the workshop shows once
the play has run: the menu it opened is in the picture, drawn over the page as it is on screen. A preview with no play
is snapshotted as it opens. End a play on the state worth keeping: a play that closes the menu it tested opens it
again last. `snapshot:` in the header, or `.snapshot(SnapshotAt::…)` in Rust, picks other moments:

<!-- rsx
[view]
button label:"Save"
-->
```rsx
[preview "Saved" snapshot:both]
button label:"Save"

[play]
canvas.click(by_role(Role::Button).named("Save"))?;
```

| Value | Keeps |
| --- | --- |
| `end` | The canvas as the play leaves it, as `<id>`: the default |
| `start` | The canvas as it opens, before the play, as `<id>` |
| `both` | The end as `<id>`, and the start beside it as `<id>--start` |

A play that fails leaves no end to snapshot: the end fails as not taken, and `--update-snapshots` writes no golden of
it.

`cargo telar test` compares and never writes over a golden. What does not match is written to
`target/telar-snapshots/`: the picture and text captured, a diff picture and a line diff. A preview with no golden
fails like one that drifted, until the goldens are written:

```sh
cargo telar test --update-snapshots
```

In the workshop, the **Snapshot** panel shows what the last `cargo telar test` found for the selected preview, or for
the focused matrix cell: the golden and the picture captured side by side, one over the other or swiped, and the line
diff of the draw text; for a preview snapshotted at both ends of its play, the end, with a switch to its start.
**Accept** writes both files, as `--update-snapshots` does, and a preview with a failing snapshot carries a badge in
the sidebar. The panel reads `target/telar-snapshots/report.json`, so run `cargo telar test` first.

The tolerance defaults to two steps of a channel and no differing pixel, because the same rasterizer and fonts draw
the same picture. Loosen it in `telar.toml`:

```toml
[telar.previews.snapshots]
channel_tolerance = 2        # 0-255, the most one channel of a pixel may move
max_differing_pixels = 0     # how many pixels may differ and the picture still match
```

## `cargo telar test`

For each preview, and each cell of its matrix, the run builds and lays it out, plays it, checks it for
accessibility, compares its snapshots, and unmounts it. It prints a line for each and exits non-zero when any
failed, a panic while one is unmounted included.

| Flag | Does |
| --- | --- |
| `--preview <GLOB>` | Test only the previews, or cells, whose id matches (`*` any run of characters, `?` one) |
| `--a11y off\|warn\|error` | `off` checks nothing, `warn` reports findings and fails nothing, `error` (the default) fails a preview on an error-level finding |
| `--update-snapshots` | Write the goldens that are missing or no longer match, instead of failing on them |
| `--no-snapshots` | Take no snapshots |
| `--report <json\|junit> <PATH>` | Also write the run's report to a path, as `report.json` or JUnit XML for a CI |

`-p`, `-F`, `--target` and `--release` work as they do for the other commands. `--target web` and `--target
android` are refused: the run renders on the host. The run always writes `target/telar-snapshots/report.json`;
a run that wrote none, or whose `--report` copy could not be written, fails even when cargo succeeded.

A library has no binary to run. It writes `telar::library_previews!();` once, at its crate root, which gives it a
unit test, `__telar_library_previews`, in preview builds, and `cargo telar test -p <library>` runs it through
`cargo test`. The test checks every preview the crate root's `telar_all_previews()` lists, the same list an
application that includes the library shows, however many modules place `.rsx` with `rsx_modules!`. A library
without the macro has no such test, and the run fails saying what to write instead of passing with nothing
tested; an application writing it is a compile error, since its binary tests its previews. The first-party
components are also tested through `apps/catalogue`, an application that includes them: `cargo telar test -p catalogue`.

### Auditing the exported workshop

`cargo telar test` checks the frame a preview draws. What a browser makes of the document the web target writes is
checked separately, on the [exported workshop](#exporting-the-workshop): an ignored test in `cargo-telar` serves the
export on a loopback port, opens every `preview/<id>` and `matrix/<id>` page in headless Chrome with `?chrome=0`,
and runs [axe-core](https://github.com/dequelabs/axe-core) over the canvas. It also audits the workshop's own chrome
once, as a whole page, so its landmarks are checked too. The rules are WCAG 2.2 A/AA plus best practices, read from
`crates/renderer/renderer-dom/axe.json`, the same file `plugins/telar-components/src/audit.test.rs` uses. A target
standing alone among the words of a sentence is not asked for its size (`target-size`), since the guideline exempts
what the height of a line constrains and the rule recognizes only the plainest links there. `region` is off for the
canvas, which is a fragment of a page, and on for the chrome. CI's `workshop-audit` job runs it on `apps/catalogue`
and keeps the export as the `catalogue-site` artifact. Inside the dev shell, which provides Chrome, `CHROMEDRIVER`
and `TELAR_AXE_CORE`, run:

```sh
cargo telar preview -p catalogue --export target/tmp/catalogue-export --target web
TELAR_WORKSHOP_SITE=target/tmp/catalogue-export \
  cargo test -p cargo-telar --test workshop_audit -- --ignored --nocapture
```

A relative `TELAR_WORKSHOP_SITE` is read from the repository root. Set `TELAR_WORKSHOP_AUDIT_ONLY` to audit only
the pages whose address contains it, such as `button--default`. A failure lists each page with every rule it
breaks, the elements that break it and why. A page that never settles is reported too, with what its console
logged.

Several browsers take the pages in turn, as many as the machine has cores and free memory for. The audit waits for
each page to settle before it looks. The browser platform keeps a `data-telar-idle` attribute on the app's host
while its loop has no frame coming, and the audit waits until that attribute has stayed there for a moment and every
font has loaded. A browser test of your own can wait the same way. The browser is asked for reduced motion, which
stops looping animations, so an animation that keeps running anyway fails the audit.

## Previews across crates

An application lists the previews of the crates it depends on after its own, in `telar.toml`:

```toml
[telar.previews]
include = ["telar-components", "my-plugin"]
```

For each entry, `telar::app!` calls `::<crate>::telar_all_previews()`. An entry that is not a dependency of the
package, or is the package itself, is an error on its line, and a crate without the fn fails the build naming the
crate. There is no automatic registry: what is listed is what is shown. It also names each entry in a build without
previews, so a dependency the app keeps only for its previews is not reported unused there.

A `.rsx` library carries its previews in the one artifact it ships, since a library compiled as a dependency always
gets the Plain artifact. They compile to nothing unless `telar/previews` is on, so a library's consumers pay for
them only in preview and test builds. See [Shipping previews](plugins.md#shipping-previews).

The first-party suite is the previews of `telar-components`, `telar-markdown`, `telar-navigate` and `telar-devtools`,
shown through `apps/catalogue`, an ordinary app that includes them: `cargo telar preview -p catalogue`.

## The workshop

`cargo telar preview` opens the workshop, provided by [`telar-workshop`](../plugins/telar-workshop), an optional
dependency of your package that `cargo telar new` writes. Without it the command stops before building and gives the
line that adds it, `cargo add -p <package> telar-workshop --optional`; `--list` and `--png` need no workshop.

- **Top bar.** A bold Preview label and the Settings menu, setting the environment every canvas is shown in: a row for
  each of mode, locale, direction and background that names the value it holds and opens a submenu of
  its choices, then high contrast and reduced motion, ticked while on (the mode is System until Light, Dark or another registered
  mode is picked: a preview's own mode where it asks for one, else the application's light or dark mode as the
  system's scheme is, following it live); a search field centered on the window, showing the project's
  name, that opens the command menu (`/` or Mod+K), which folds into a search button before the views when the window is too narrow for it; and the Canvas, Matrix and Docs views as icon tabs. On the
  desktop it is the window's title bar: the window opens without the system's decorations, the bar moves it and a
  double-click maximizes it, minimize, maximize and close sit at its end, and the window's borders resize it.
- **Sidebar.** Search over the groups, components and previews, with a badge on a preview whose snapshot
  failed. The groups of a preview open as it is selected, from wherever it is. Groups are listed alphabetically, and a component's previews in the order they are written. The button
  at the start of the top bar shows and hides it; below 900 px it opens as a drawer.
- **Canvas.** One preview, mounted alone on a surface of its own, with its size, device frame, zoom, rulers, grid,
  outline and measure.
- **Panels,** along the bottom or the right: Controls, Actions, Interactions, Layout, Accessibility, State (what the [panels](plugins.md#a-panel-in-the-devtools)
  registered in the preview say), Snapshot.

Its chords hold Alt, so they never meet the devtools' Ctrl+Shift ones. A key reaches the focused control first, in
the canvas or in a panel, and a chord runs only when that control does not keep it, so a list stepped with Alt and
the arrows steps there, and Alt+← on a slider in the Controls panel steps it finer.
None fires while a text field has the caret. They are written below portably, and the workshop shows them the way
the platform does (see [keyboard.md](keyboard.md#shortcuts)): Mod+K is ⌘K on a Mac and Ctrl+K elsewhere, Alt+S is ⌥S
on a Mac.

| Keys | Action |
| --- | --- |
| `/`, Mod+K | Command menu: every preview and command, the best match for what is typed first |
| `?` | Shortcuts |
| Alt+↑ / ↓ | Previous / next preview |
| Alt+← / → | Previous / next component |
| Alt+1 / 2 / 3 | Canvas / Matrix / Docs |
| Alt+S / A / D | Sidebar / panels / panel position |
| Alt+F | Fullscreen canvas |
| Alt+T / L / R | Cycle mode / locale / direction |
| Alt+0 / = / - | Zoom reset / in / out |
| Alt+G / Alt+Shift+G | Grid / rulers |
| Alt+M / O | Measure / outline |
| Alt+Shift+R | Remount |

A hot reload keeps everything the workshop shows. A restart reopens on the same preview and view, with the same pane
sizes and canvas settings, which are kept in `<workspace>/.telar/workshop/state` with what the framework keeps of the
workshop itself: the renderer you switched to and the corner you put the devtools badge in. Edited args, a preview's own
preferences and the framework choices a preview makes for itself, such as a color scheme, are not stored. **Copy
link** in the canvas header copies a link that carries the preview, its edited args and the canvas settings;
`cargo telar preview '<link>'` opens it again.

`cargo telar preview --target web` serves the workshop as a page instead, and reloads it after every rebuild. The
page keeps the same state in the browser's `localStorage`, and its address carries the preview, the view, the edited
args and the Matrix view's axes and focused cell, so a reload, or the address pasted elsewhere, comes back to the
same place. Run again while the page is served, it prints the page's address, and the preview's when given one,
instead of building a second; run while the first is still building, it says so and leaves the build to it.

### Exporting the workshop

`cargo telar preview --export <DIR> --target web` writes the workshop as a static site, for any host that serves files:
the first-party one is `cargo telar preview -p catalogue --export site/ --target web`.

- **The build** is the page `--target web` serves, built for release like `cargo telar build --target web` (it needs
  the project's `[profile.web]`), into `<DIR>`. The directory is replaced whole; one holding anything but an earlier
  web build is refused rather than deleted.
- **Every address is a file.** The previews are listed first, by running the package once on this machine as
  `--list` does. The page is then written again at `preview/<id>/` and `matrix/<id>/` for each preview and
  `docs/<group>/<title>/` for each title, and as `404.html`, so opening any of those addresses afresh, a reload
  included, loads the workshop there. The query a link carries (`args`, `axes`, `cell`, `globals`, `chrome=0`) needs
  no page of its own. See [The workshop as a site](web-packaging.md#the-workshop-as-a-site).
- **`--base <PATH>`** serves the site under a path, in place of `[telar.web] base`: the files are written for it, and
  the workshop reads its addresses from below it. The rest of `[telar.web]`, the host profile included, applies as
  to any web build.
- `--target` may be left out, since a site is only ever for the browser; any other target is refused. `-p`, `-F` and
  `--renderer` work as they do for the other commands.

The exported workshop keeps its state in the browser's `localStorage`, per site, as the served one does.

[`plugins/telar-workshop`](../plugins/telar-workshop/README.md) describes each view and panel in full.

## In the editor

The [VS Code extension](../editors/vscode/telar/README.md) works on previews from the `.rsx` file:

- A **▶ Open in workshop** lens above each `[preview]`, and the command **Telar: Show preview at cursor in
  workshop**, move the running workshop that lists the preview to it, or start one on it. That is the package's own
  workshop, or for a library, the workshop of an application in the workspace whose `[telar.previews] include`
  names it.
- A **▶ Show in panel** lens, and the command **Telar: Show preview at cursor in panel**, show the preview's canvas
  in a panel beside the editor, which follows the cursor from preview to preview and reloads with every rebuild. The
  panel is the page `cargo telar preview --target web` serves, which it starts when none is running.
- **Telar: Open workshop** brings that workshop forward, or starts it.
- `telar.workshop.followCursor`, off by default, moves the running workshop window to each preview the cursor
  enters. It never starts a workshop.
- A **▶ Run play** lens above each `[play]` runs `cargo telar test --preview <id> --no-snapshots` in a terminal in
  the package, so a play can be run without a golden being compared.
- Completion and hover for the header options, `signals(…)`, `args(…)` and the names of the matrices `telar.toml` defines.
