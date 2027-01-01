# Writing a plugin

`telar` is the mechanism: traits, protocols and registries. What an application opts into on top of it is a
plugin, a crate the application adds to its own `Cargo.toml`. The README says how to
[add one](../README.md#plugins); this page is for the person writing it.

A plugin is either

- a **Rust crate** that depends on `telar` and follows the component protocol below, as `telar-components`,
  `telar-markdown` and `telar-navigate` do, or
- a **`.rsx` library**, a package whose `telar.toml` says `library = true`, published with `cargo telar publish`.

Both reach an application the same way: `cargo add`, then one line in the application's `telar.toml`. Neither
needs anything from `telar` that an application's own components do not have, and that is the test of the
design: a plugin is a component crate that happens to be somebody else's.

## Where a plugin lives

`plugins/` holds every crate built on top of the facade: the ones an application author adds to their own
`Cargo.toml`, and the ones the tooling adds on its own. `telar-devtools` and `telar-workshop` are the latter: an
application declares each as an optional dependency (`cargo telar new` writes both), `cargo telar dev` turns the
devtools feature on and `cargo telar preview` the workshop's, and `telar::app!` installs the overlay or the
workshop only under its feature, so no shipping build compiles either. `apps/catalogue`, which shows the devtools'
previews, requires `telar-devtools` instead and keeps a feature of that name to install the overlay under
([docs/build-tuning.md](build-tuning.md)). `telar-devtools` is itself a `.rsx` library, its panels written in `.rsx` over
the Rust that reads the app.

`crates/` holds `telar`, the kernel crates behind it, and host-side tooling in `crates/tools/`. A crate that a
`telar` feature pulls in and compiles into the target is core and lives there, even when it is opt-in.

The layering runs one way, in every dependency kind. Nothing under `crates/` depends on
`plugins/`: the facade never names a plugin, and a plugin reaches an application through the application's own
manifest. And a plugin depends on no crate under `crates/` but `telar`: what it needs from the kernel is
re-exported by the facade, and what only a plugin needs sits behind the features `telar` lists under *For
plugins*, hidden from its documentation. One crate is open to it besides, as a dev-dependency alone:
`test-generated`, which checks a law over generated inputs. `.github/scripts/check-layering.sh` fails the build
on any other.

That check sees only this repository: the workspace and every crate in it with a workspace of its own, which
puts a guest crate under `fixtures/` with the applications, free to depend on anything. A plugin you write
outside it should hold itself to the second rule all the same: depend on `telar` and nothing behind it. The
kernel crates are published because `telar` is built from them, not as an API of their own, and naming one
directly is the easiest way to end up with the two copies the next section describes. A plugin that needs
something the facade does not re-export is a request for the facade.

The root of `telar` holds what an application or a component writes. What a platform, a renderer or a tool drawn
over an application implements, and what whoever drives one by hand calls each frame, is in `telar::backend`; what
only a test calls, in `telar::testing`. A plugin's root gives no name of the root another meaning: generated code
imports both whole, so the name would be ambiguous in every `.rsx` that writes it.

## Versioning: in lockstep with `telar`

Two versions of `telar` in one build resolve to two copies of the kernel, and a widget built by one stops being
the `LayoutItem` the other's tree accepts: a type error naming one trait twice. So a plugin is released at the version of the `telar` it was
written against and says so in its crate docs, as [`telar-components`](../plugins/telar-components/src/lib.rs)
does. A Rust plugin depends on `telar` by that exact name, because `#[telar::component]`, `t!` and generated
code spell `::telar::…` and `use telar::*`; a renamed dependency is not supported.

A `.rsx` library pins it with `=`:

```toml
[dependencies]
telar = { version = "=0.2.7", default-features = false, features = ["runtime"] }
```

`cargo telar new --lib` writes that line with the version of the `cargo-telar` that ran. The pin matters more
here than for a Rust crate: a library ships the code `.rsx` transpiled to, and that code is accepted only by the
`telar` it was transpiled for. With `--telar <checkout>` the line also names the checkout's `telar` by path, which
cargo leaves out of what it publishes.

## A plugin in Rust

### The component protocol

A component is a props struct and a function. The struct derives `Props`, which gives it a builder
(`ButtonProps::props().label("Save").build()`), and the function takes it and returns a
layout item. Nested content is a prop too, `pub children: Children`, declared only by a component that takes children. This is a pill in the spirit of the catalog's [`tag`](../plugins/telar-components/src/display/tag/tag.rsx), fully rounded at whatever size it is laid out:

```rust
use telar::{
    BorderRadius, Handler, LayoutError, LayoutItem, LayoutStyle, Props, Reactive, Rect, RectStyle,
    StyledContainer, Text, amend_surface, box_item, use_theme_tokens,
};

#[derive(Props)]
pub struct PillProps {
    #[props(into, default)]
    pub label: Reactive<String>,
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

pub fn pill(props: PillProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let PillProps { label, style } = props;
    let label = Text::declaring(move || label.get(), LayoutStyle::new(), |inherited| {
        inherited.with_color(use_theme_tokens().on_primary())
    })?;
    let container = StyledContainer::new(
        LayoutStyle::row().pad_x(use_theme_tokens().spacing()),
        move |rect| {
            let base = RectStyle::default()
                .with_fill(use_theme_tokens().primary())
                .with_radius(BorderRadius::all(rect.width.min(rect.height) / 2.0));
            amend_surface(base, rect, &style)
        },
        vec![box_item(label)],
    )?;
    Ok(box_item(container))
}
```

The tag is the function name, and its props type is that name in PascalCase plus `Props`: `pill …` in a `[view]` calls
`pill(PillProps::props()….build())`, so the two have to be spelled that way. A props struct may take type parameters, the value a select or a toggle group holds, which a call infers from the props it sets: in Rust the function repeats them, and in a `.rsx` file `pub struct Props<T: Clone + PartialEq + 'static>` makes the generated function take the same, bounds included, whether they stand inline or in a `where`. A component with nothing to set leaves `Props` out or writes `pub struct Props;`. A parameter may take a default, `pub struct Props<K: RowKey = NoKey>`, which stays on the struct, for a call that sets nothing naming it: a prop marked `#[props(retypes)]` then says what it is, the closure handed to a menu's `on_activate` the type its rows are keyed by, and every other prop naming it follows. Such a prop is set before the props that follow it, as a `[view]` call does, handing its children last. Properties are `#[props(…)]` attributes on the fields: `default`, `into` (accepts anything
convertible, which is how a plain string reaches a `Reactive<String>`) and `some` (stores an `Option`).

An optional `some` prop, `#[props(some, into, default)] title: Option<Reactive<String>>`, takes what it holds through its
setter, `.title("Export")`, and an `Option` held already through `maybe_title`, which leaves the prop as it was for
`None`: `.maybe_title(props.title)`. A call in a `[view]` that names a value hands it either one, so `title:title` sets the
prop when `title` holds a `Reactive<String>` and leaves it unset when it holds a `None`.

Two optional props that make no sense together say so with `excludes`, written on one of them and holding both ways:
`#[props(some, into, default, excludes(selected, on_toggle, loading))] to: Option<LinkTarget>`, on `telar-components`'
`button`, is a link, which has no on/off state and does not wait on its press. Setting one side and then the other is a
compile error, in either order, in a builder chain and in a `[view]` call alike,
and rustc names both sides: ``the method `selected` exists for struct `ButtonPropsBuilder<…, ButtonPropsToExcludesSelectedAndOnToggleAndLoading>`,
but its trait bounds were not satisfied``. Props on the same side still combine freely. Every way of setting a prop takes its place,
including `maybe_to(None)`: whether the `Option` holds a value is not known when the call is compiled, so a component that hands
on `props.to` and `props.selected` together is refused as well, and picks one before it does. Both sides need a default.

A required prop another one can stand in for says so on that one with `fills`: `#[props(some, into, default, fills(label))]
command: Option<AnyCommand>`, on `button`, gives the button the label of the command it runs, so
`button command:Edit::Save` is whole. The value comes from `From<&AnyCommand>` for the type of `label`. A call that writes
both keeps the `label` it wrote, in either order, and one that writes neither is refused as for any required prop.

A prop that was renamed or taken away leaves its old name on the struct, with what to write now, so a call still setting it
is refused with the answer rather than with a method that was not found:

```rust
#[derive(Props)]
#[props(former(color = tone, compact = "write `size:small`"))]
pub struct TagProps {
    #[props(default)]
    tone: Tone,
}
```

A name alone is the prop that took its place, which the derive checks is one of this struct: `color` says it is spelled
`tone`. A string says what to write where no one prop did. No old name sets anything, in a `[view]` or in Rust.

A callback prop holds a `Handler` named by what it is called with, `Handler<fn(bool)>`, as an `Option` that stays unset
until a caller sets it: `#[props(some, default)] on_toggle: Option<Handler<fn(bool)>>`. Its setter takes a closure,
whose argument types Rust reads from the handler, so `TagProps::props().on_toggle(|on| …)` needs no `on: bool`. A
handler held already, such as a component's own callback prop handed on to one it calls, goes to the prop's `maybe_`
setter, which takes the `Option` and leaves the prop as it was for `None`: `.maybe_on_toggle(props.on_toggle)`. In a
`[view]`, `on_toggle:props.on_toggle` does the same.

A widget that a `[view]` cannot build, because it owns a canvas or a document, can skip the struct: `#[telar::component]` on a
function of named arguments derives the props from the arguments, and an argument named `children` becomes the
`children: Children` prop that receives the nested children.

Re-export every component and its props type from `lib.rs`, so a `prelude` glob sees both:

```rust
mod pill;

pub use pill::{PillProps, pill};
```

### A bound value and its change

Every control that holds a value takes it, and reports a change of it, in one shape:

- **`value`** is an `Option<Binding<T>>`, `#[props(some, into, default)]`. A signal converts into a `Binding`, so
  `value:name` hands an `RwSignal<String>` bare, and a field of a struct binds through `RwSignal::bind`,
  `value:(settings.bind(|s| s.zoom, |s, zoom| s.zoom = zoom))`. Left unset, the control holds a value of its own. A range
  is bound the same way, through `range`, a control that opens through `open`, and every other value a person changes
  on a component, such as a tree view's `expanded` and `checked`, a table's `sort` and `widths` and the snap point a
  drawer rests at, `snapped`.
- **Choices** are a `Selection<K>`: `Selection::One` binds an `Option<K>`, and `Selection::Many` a `Vec<K>` holding each
  key once, in the order it was chosen. A signal of either converts into one, so `selection:chosen` and `value:pressed`
  need no wrapping.
- **`on_change`** runs for a change the person made to `value`, or to `open` on a control that holds no other
  value, with what they chose; a change written through the binding by the app does not run it. A list, a table, a
  tree view and a combobox report the rows chosen after the change, a `Vec<K>` in the order chosen, holding one at most
  under `Selection::One`, since a Shift range or Ctrl+A changes many rows at once, and a combobox of several loses one
  by its tag's button or Backspace; a select and a radio group report the value picked. A range's change is
  `on_range_change`, and a component bound to several values names each callback after the value it reports, with the
  whole value after the change: a table's `on_sort_change` and
  `on_widths_change`, a tree view's `on_expanded_change` and `on_checked_change`, a drawer's `on_snapped_change`. A
  component of the project's own takes it from `Binding::on_set`, which runs only for writes made through the binding it
  returns. A toggle, which holds a
  `selected: Option<Binding<bool>>`, reports `on_toggle` with the state it was left in, and a group of toggles reports
  it with the item pressed and its state.
- **`on_press`** is an `Option<Handler<fn(Press)>>` on everything pressed, handed the same `Press` a box's `on_press`
  is, so a component passes it straight to its box and its caller is told which press of a run it was (`count`) and
  whether a `to` opened in place or beside (`opens`): unset, a press does nothing beyond what the control does itself.
- **Every callback** is an `Option<Handler<…>>`, unset until a caller sets it, never a handler that does nothing by
  default. A bare `Handler` with a `default = …` is kept for a component that does something of its own when the
  call sets none, as a window's Close closes the window.
- **`on_open` and `on_close`** on an overlay that opens and closes (`menu`, `context_menu`, `popover`, `dialog`, `drawer`,
  `command_menu`) follow one rule: `on_open` runs once per opening, before what the overlay shows is built, and
  `on_close` once when that opening ends, however it ends: the person closing it, the overlay closing itself, or the app
  writing false to its `open`. A close the overlay makes itself runs `on_close` at once, before whatever the close
  goes on to do (a row's `on_activate`); one written from outside runs it as the change is heard. Nothing runs while it
  stays shut. A component built in Rust or `.rsx` of the project's own takes the pairing from the crate-private
  `Openings` helper of `telar-components`, or writes the same two guarantees. A dialog and a drawer also run `on_opened` once an
  opening has finished playing its entrance, from the `on_arrived:` of their panel; an opening closed before then runs
  none, and a dialog that moves between its centered card and its sheet runs it once for the opening.
- **A `track_` prop** is no bound value: a signal of the caller's that the component writes and nobody else does, such as
  the focus id a control holds (`track_focus_id`), the node of a box (`track_note_id`) or how far a flow has come
  (`track_progress`). It is an `RwSignal<T>`, or an `Option` of one, the signal the kernel's `track_focus_id:`,
  `track_node_id:`, `track_rect:` and `track_text:` write into, so a component hands it on to a tag as it is, and it has no
  `on_change`. A component that only follows what such a signal holds takes it as a reading, an `Option<Reactive<T>>` with
  the name of what it reads (`focus`, `anchor`, `within`), and is handed the same signal. A prop the person or the app
  changes is bound, an `Option<Binding<T>>`, even when the component only reads it. A part a component is split into,
  crate-private, and a component an application or a tool keeps to itself share their owner's state however the owner
  keeps it: the rule is for the components a library offers.
- An event that is no change of value keeps a name of its own: `on_complete` once every cell of a code is filled,
  `on_submit`, `on_clear`, `on_activate`.

### The view's tags in Rust

The layout tags of a `[view]` build widgets a Rust component builds the same way:

| In a view    | In Rust                                                                  |
| ------------ | ------------------------------------------------------------------------ |
| `col gap:8`  | `Container::new(LayoutStyle::column().gap(8.0), children![a, b])?`       |
| `row`        | `Container::new(LayoutStyle::row(), children![a, b])?`                   |
| bare `col`   | `Container::column(children![a, b])?`                                    |
| `box`        | `StyledContainer::new(LayoutStyle::column(), \|rect\| paint, children)?` |
| `scroll`     | `LayoutScrollArea::new(style, box_item(content))?`                       |

`LayoutStyle::column()` and `LayoutStyle::row()` are the styles those tags start from, and their attributes are the
builder calls chained after it. Start from them rather than `LayoutStyle::new()`, which is a block box that ignores
`gap`, `align` and `justify`.

A box that only lays out is a `Container`, which takes `role`, `a11y_label`, `styled_by`, `on_press` and
`input_transparent` (the pointer passes through it to what is beneath, its children still draw) like the painted one
does. Reach for `StyledContainer` when the box paints, takes focus or fades (`opacity`), not to
hand it `|_| RectStyle::default()`.

`children![…]` boxes each widget it is given. An item that is already a `Box<dyn LayoutItem>` goes into a plain
`vec![…]` as it is.

A `scroll`'s options are the area's other constructors: `LayoutScrollArea::new_with(style, |viewport| …)` hands its
content the live viewport (what a `virtual` loop reads), `new_kept(key, style, build)` is `keep:`, and
`.arrival_margin(|| insets)` is `arrival_margin:`. Several children go in as one `Container::column`, as a view
wraps them.

A `virtual` loop is `VirtualList::new(style, rows, overscan_px, source, key, build)?` over a handle on where its rows
stand, typed by the list's key: `virtual row_height:<expr>`, every row the same height, makes
`VirtualRows::fixed(viewport, row_height)`, which finds the rows on screen by division and keeps nothing for any, and
`virtual estimated_height:<expr>`, rows that differ, makes `VirtualRows::measured(viewport, estimate)`. `virtual over:<rows>` makes none and stands the rows over the `VirtualRows` its component made, which then says its `overscan:` too: how a component whose rows are in the scroll of whoever places it, are all one height or not as it is asked, or go under a header, says so. The three are
alternatives. A loop without a `key` is `VirtualList::positional`, the same call without the key over a
`VirtualRows<usize>`: each row is keyed on its index. Either way `build` gets a `ReadSignal` of the row's place among all of them, for
what says where it stands (`positioned_by`), and one of the item, the one now under the row's key or at its index,
which the row's body reads as `$item`: an item edited under its key is shown by the row already there, and a row that
stays among those built as others come, go and move around it is that same row, with the focus, the caret and the
text typed in it. One that leaves the window is dropped and built again from its item as it comes back. The items of any such list are `Clone + PartialEq`
(`RowItem`): the list keeps what the source last returned and builds each row from a clone of its item, so the source
runs again only when what it reads changes, not on every scroll, and a row is woken only when its item differs from the
one it held. A type that is not both is refused with a message saying what to derive; where a part of it cannot be
compared, implement `PartialEq` over everything a row reads of it, its handlers included, or the row keeps what the
comparison left out as it was. An item changed in place behind a shared pointer (`Rc<RefCell<_>>`) equals itself and wakes
nothing: replace it, or hold a signal in it. `overscan:<px>` is how far beyond each edge to build (two rows by
default, at their height or their estimate), and `rows:handle` stores the handle in a `signal(None::<VirtualRows<u32>>)`, `u32`
being the type of the loop's `key` (`usize` without one), so the view can go to a row (below), the way `track_view_progress:p` writes into a signal. The row the focused control stands in, or was opened from, stays built wherever the view is scrolled, with the one on each side of it, so typing goes on reaching it and Tab goes on to its neighbors. `keep:$cursor` (`rows.keep_built(|| keys)` in Rust) keeps others, an `Option` or a `Vec` of the keys, as a list walked by a cursor keeps the cursor's row for a reader to be pointed at: said once for each thing that needs rows kept, it reads the keys again whenever what it reads changes, the rows go wherever their keys go, and it stops as the owner it was called under is disposed. `copies:"{row.id}\t{row.name}"` (`rows.copies(|| …)` in Rust, the key of each row and its words) says what a row copies when a selection takes it whole, read over the item as the `key` is, one row's cells with a tab between them: with it the rows nobody has scrolled to are part of the `selectable` block the list is in as much as those built, and copying them builds none; in Rust the words may be a `ClipboardContent` with a formatted version ([docs/keyboard.md](keyboard.md), "Selecting text outside a field"). `group:(RowGroup::new(row.kind, row.kind.name()))` says what group each item stands in, or an `Option` of one, read over the item as the `key` is, and holds each run of rows in one group in a box a reader hears as a group of that name around them (`Role::NamedGroup`, a document's `role="group"` with `aria-label`), however few of its rows are built; a group none of whose rows is built is no box, and the boxes add nothing between the rows, so every row stands where it would, and a row that moves to another group is built again in that group's box. `motion:(RunMotion::Unfold(tween))` opens each run of rows the list gains next to each other from no height and shuts each run it loses, as the children of a branch come and go. Both need the loop's `key`, and in Rust are what `VirtualList::grouped` takes beside it; a loop handed to a component says neither, since the component decides what its rows stand in. In a measured list unbuilt rows stand at the estimate
until some are measured and at the mean of those from then on (to the pixel), built ones are measured after layout, and
the first row on screen holds still while estimates are corrected. The row being read holds still too while others arrive, leave or move above it ([docs/primary-scroll.md](primary-scroll.md), "Keeping the place"). A loop may sit below anything else in its scroll, a title or a form: the rows on screen are found from the list's own top in the content, and `rows.offset_of(index)` answers in the content's coordinates. A loop over any value with a `key`, not only a reading, may be `virtual`: it reads the value's items on each run, as a keyed loop over a value does. Inside a prop's content written as markup, the loop is handed to the prop's type as its window, `RowWindow { rows, overscan }`, and what builds a row, through `virtual_loop` (`virtual_loop_positional` without a `key`), which calls `MarkupVirtual::windowed` (`MarkupVirtualPositional::windowed_positional`): `Children` builds the same lists, and a container that does something of its own with each row, as a `reorder_zone` makes each one draggable, windows them itself. The call also says where the loop stands, `LoopAlone` or `LoopBeside` when anything else stands in its content, and a container that windows one loop as all it holds leaves out `MarkupVirtualBeside`, so markup putting something beside its loop is refused where it is written. A loop with no `scroll` around it has no window to hand over and is handed `Unscrolled` in its place, which no rows are `WindowedBy`. Both are asked of the row type the container writes rows into (`WindowedBy` and `PlacedIn`), never of the container itself, so a container that takes no `virtual` loop, a `list`'s rows, has no row type to ask and gives its own refusal alone: neither a `scroll` nor an empty place beside the loop would make it take one. When the source of a measured list changes by a few inserted, removed
or moved rows, only those rows are looked up and the height index is spliced; a change to most rows rebuilds it. Give the
rows their spacing inside the row, as its padding, so that their heights count it: a `gap:` on the loop is a build error, and a
container style that puts anything between the rows, or lays them out any way but as a column, is refused as the list is made. Rows under a header held at
the top of the scroll, a table's column headings, are `VirtualRows::fixed(viewport, row_height).under_header(height)`, or `measured` likewise:
their places count the header, and a row brought into view stops below it rather than behind it.

`rows.go_to(&key, align, margin)` brings the row a key names into view, built or not, and `rows.go_to_index(index, align, margin)`
the one at a place. `RowAlign` says where it stands there: `Nearest` moves the view as little as shows the row whole, and
not at all when it is in view; `Start` puts it at the top, below a header held there, `Center` in the middle of what is left
and `End` at the bottom, `margin` px short of the edge it is brought to. A row taller than the view shows its start, and the
view goes no further than the content. Every scroll around the list is then brought the same way to the one inside it, so a
list in a page is on screen as well. The row is held to while the rows around it are built and measured, and as others
come and go, until everything the view shows there is measured: a scroll of the reader's or the app's, another row gone to
or the row leaving the list lets it go. It neither moves the focus nor chooses anything. Asked for before the list is laid
out, the row is where the view opens, and one put in the list by the same handler is found by the key it is given there.
Both answer `false` for a row the list does not have. A widget that lists rows of its own among its caller's, or not all of
them at once, goes by `rows.go_to_sought(seek, align, margin)`, where `seek` answers what stands now for the row: a `Sought::Row`,
one `Shut` in something it can open, one still `Coming`, or one `Gone`.

A `list`, a `table` and a `tree_view` take the same thing by the key their rows are given, as a handle the application makes and
asks from any handler, before they are on screen too:

<!-- rsx
[logic]
let readme = "readme";
let tree = signal(vec![TreeNode::new("readme", "README.md")]);
-->
```rsx
[logic]
let files = RowsHandle::new();
[view]
button label:"Show the readme" on_press:(move |_| files.go_to(&readme, RowAlign::Center, 0.0))
tree_view label:"Files" items:tree handle:files
```

A node of a tree under shut branches opens them, which `on_expanded_change` is told of, and one in a branch still loading is
waited for, until that load fails or ends without it. A `selection` the application writes moves no view.

A `tree_view` edits the name of a node where its label stands. The application makes a `TreeNames`, hands it to the tree as
`names:` and asks it from any handler, a menu's or the tree's `on_key`:

<!-- rsx
[logic]
use std::path::PathBuf;
fn rename(path: PathBuf, _name: &str) -> Result<PathBuf, String> {
    Ok(path)
}
fn create(under: Option<PathBuf>, _node: TreeNode<PathBuf>, name: &str) -> Result<PathBuf, String> {
    Ok(under.unwrap_or_default().join(name))
}
fn notify(_message: String) {}
let tree = signal(Vec::<TreeNode<PathBuf>>::new());
let keys = |_: TreeKey<PathBuf>| false;
-->
```rsx
[logic]
let names = TreeNames::new(
    move |given: GivenName<NamedNode<PathBuf>>| match given.of {
        NamedNode::Existing(path) => rename(path, &given.name),
        NamedNode::New { under, node } => create(under, node, &given.name),
    },
    move |given, why| notify(format!("{} was not kept: {why}", given.name)),
);
[view]
tree_view label:"Files" items:tree names:names consumes_keys:(ConsumedKeys::function_key(2)) on_key:keys
    row slot:"row" with:file gap:6 grow:1 min_width:0 align:center
        icon name:"lucide:file"
        tree_label
```

`names.rename(&path, NamePart::Stem)` opens the field on a node there is, and
`names.create(Some(&folder), TreeNode::new(draft, "untitled.md"), NamePart::Stem)` on one there is not yet, in a row of its own
above the others of its branch, drawn from the node handed. Either brings the row into view as `go_to` does, opening the branches above
it. `NamePart` says what starts selected: the `Whole` name, its `Stem`, without the extension, or what stands `Before` an ending of your own, as `NamePart::Before(".part.ron".into())`. The first closure is asked about each
name once and answers the key the node goes by from then on, which the cursor rests on once it has a row, or the reason the
name is refused.

| The person | What happens |
|---|---|
| presses Enter | The name is given. Refused, the field stays with the reason under it; taken, the keyboard goes back to the tree |
| presses Escape | Nothing is given, the row of a node not made yet goes, and the keyboard goes back to the tree |
| leaves the field: a press elsewhere, Tab, another node to name | The name is given. Refused, the field closes all the same and the second closure is told, unless that very name was refused on Enter already |
| leaves a blank name, or a node's own | The field closes and nothing is given |

`given.source` tells a name `Typed` from a proposed one `Accepted` with Enter and from one `Untouched` as the field was left, for an
application that makes nothing of the last. A dialog the first closure opens keeps the keyboard, and the field it takes it from
gives no second name. Where the tree has a `row`, the field stands where its `tree_label` does, what is beside it staying, and in
place of all the row draws where there is none. A row that goes, its branch shut or the node taken away, takes its field with
it and gives nothing.

Measuring the rows a pass built can leave room for more, so a pass that fills a view, as opening every section of
a long text does, builds and measures them all before the frame is drawn: `relayout_if_dirty` lays the tree out
again while a pass leaves it dirty, a bounded number of times, so the frame shows no row, and Tab reaches none,
that was built but not yet placed. A row a link should reach whether it is built or not is an anchor of the handle rather than of its
box, which may not exist: `rows.page_anchors(|| vec![(key, name), …])` names, by the key the list gives each row
(its index in a loop without a `key`), the rows that are places on the page, and a link to one, or an address
that names one, brings it to the top of the view as [`page_anchor:`](links.md#anchors) does a box.


### `@class` and the `style` prop

`@class` on a component call restyles the component's **principal surface**, the one a caller means when they
point at it: a button's box, a select's frame, a tooltip's bubble. The transpiler compiles the properties the
class names (`fill`, `stroke`, `stroke_width`, `radius`) into a closure over the style the component worked out
and passes it as the `style` prop. The amendment is handed the rect the surface is drawn in beside the style, so a
`fill: linear(…)` or `radial(…)` is laid over the surface as a box's is; a `stroke` is one color, and a gradient there
is refused on the call's line. A component accepts it by

1. declaring a `style` prop of type `Option<Handler<fn(RectStyle, Rect) -> RectStyle>>` with
   `#[props(some, default)]`, a callback prop whose setter takes the closure `@class` hands it, and
2. running its finished style for that surface through `amend_surface(style, rect, &props.style)` on every state, hover
   and press included, `rect` being the one its style closure is handed.

It takes the finished style rather than naming a property because a component resolves its surface per state,
and an amendment composes with the states where a `radius` prop would have to be threaded through every branch.
A component with no principal surface (a layout, a fragment, something that paints three boxes) declares no
`style` prop, and `@class` on it is a compile error on the author's line saying there is no `style` prop. What an
entire application should agree on belongs in a theme token, not here.

A component with other pieces a caller restyles, a card's header or a dialog's footer, declares one more prop of the
same type per piece, named `<part>_style` (`header_style`), and a call site hands it a class with
`header_style:@flat`, or several with `header_style:(@a @b)`. Parts are per instance only: a theme speaks through
tokens, and "every sidebar" is a wrapper component. In `.rsx`, `surface:props.style` and
`surface:props.header_style` on a `box`, `row`, `col` or `grid` amend its paint in every state, after its own.

Named content is a prop of type `Children` as well, `pub header: Children`; a call site fills it with a child marked
`slot:"header"`, and the rest of its children go to `children`. In `.rsx` the component places each with
`children props.header` and `children props.children`. A placeholder with an indented body places the body where the
call handed nothing for that prop: `children props.children` over `mark name:Mark::Arc` is a spinner's arc unless its
call nests something to turn.

Content built from a value is a prop of type `Template<T>`, `pub row: Template<TreeNode<K>>`, declared with
`#[props(default)]` like `Children`: the row a list or a tree draws, written once and built for each row it shows, with
that row's value. A call site fills it with children that name the value with `with:`, and they read it, and every
closure inside them takes a copy of it, as a loop's body reads its item:

<!-- rsx
[logic]
let layers = signal(Vec::<TreeNode<u32>>::new());
-->
```rsx
tree_view label:"Layers" items:layers
    row slot:"row" with:node gap:6
        icon name:"lucide:file"
        text "{node.label}"
```

The binding is typed by the prop, so the markup never names `T`: the call hands the closure to the setter the `Props`
derive makes for the prop, whose `Fn(T)` bound is what rustc reads the binding's type from. `with:` takes a pattern too,
`with:(Layer { label, .. })`. Every child handed through one prop names the same binding, since they are built in one
closure taking one value. A child naming none fills a `Children` prop as before, and `with:` on an element no call
routes is an error on its line.

An `if`, `for` or `match` among a call's children goes whole where its elements say: each of them names the same
`slot:`, and the same `with:` where that slot is a `Template`, and the block is built in it, its condition reading what
`with:` names too. Elements of one block naming several slots are an error, answered by writing a block for each:

<!-- rsx
[logic]
let ready = signal(false);
-->
```rsx
dialog title:"Export"
    text "Choose a format."
    if $ready
        button label:"Export" slot:"footer"
    else
        spinner label:"Getting it ready" slot:"footer"
```

Such a block hands the slot even while it builds nothing. A child that is there or not from the start says so with
`handed:`, a condition settled as the call is built: where none of a slot's children is handed the slot counts as left out,
so the component keeps no room for it and a placeholder's indented body stands in.

<!-- rsx
[logic]
let clearable = true;
let query = signal(String::new());
-->
```rsx
text_input label:"Search" value:query
    button slot:"trailing" label:"Clear" handed:clearable on_press:(move |_| query.set(String::new()))
```

The component builds it with the value, `children props.row with:node` in `.rsx`, where `in:` and `member_of:` still
apply, or `props.row.build(node)?` in Rust; `is_handed` tells a template the call handed from none, as it does for
`Children`, and a placeholder's indented body stands in for one not handed. A Rust caller makes one from a closure,
`Template::new(|node: TreeNode<K>| …)`, or `Template::one` for a closure building one item. `Template::empty()`
is handed and builds nothing: what a call gives a prop to leave out what the component draws there by itself.

### Painting a box from a look

A component whose colors are worked out from one value, a tone in a variant, a toggle's state, says how in one type
and paints its boxes from it with `look:`, instead of writing each paint attribute and handing each the ink around.
The type implements `telar::Look`, whose methods take `around`, the ink of the text around the box, and answer the
fill, the frame, the ink of what the box holds, and the fill hovered and pressed; each has a default that paints
nothing of its own (no fill, no frame, the ink around kept, no change under the pointer), so a look says only what it
paints:

```rust
#[derive(Clone)]
pub struct ChipLook {
    pub tone: telar::Reactive<telar::Tone>,
}

impl telar::Look for ChipLook {
    fn fill(&self, around: telar::Color) -> telar::Color {
        let hue = self.tone.get().color(around);
        hue.with_alpha(hue.a * 0.15)
    }

    fn ink(&self, around: telar::Color) -> telar::Color {
        self.tone.get().color(around)
    }

    fn hovered(&self, around: telar::Color) -> telar::Color {
        let hue = self.tone.get().color(around);
        hue.with_alpha(hue.a * 0.25)
    }
}
```

<!-- rsx
[logic]
pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(into)]
    pub tone: Reactive<Tone>,
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}
-->
```rsx
[logic]
let look = ChipLook { tone: props.tone.clone() };

[view]
row look:look stroke_width:1 radius:(use_chip_tokens().radius) on_press:props.on_press surface:props.style
    text "{$props.label}"
```

`look:look` is the attributes it stands for written out, every one read in the box's `$text.ink`, so the box follows
the ink around it, the theme and whatever the look reads, a `Reactive` tone or a toggle's signal: `fill`, `stroke`
from the frame at the `stroke_width` the box declares, `color` from the ink, which everything inside the box inherits,
and, on a box that answers the pointer anyway (a press, a destination, a control's role, a state style of its own), the
fill of `hover_style` and `active_style`. A look on a box that does not answer the pointer paints no states and does
not make it a target. What the box writes itself replaces that part of the look, the rule an attribute written on an
element follows over its classes: `fill:` beside `look:` replaces the rest fill only, a `hover_style` the box writes
takes the look's hovered fill unless it names one, and the look wins over a class the box names. `surface:` amends
the result in every state, as it amends any paint the box declares, and marks the box as the control's principal
surface, the one a box that joins controls joins it by.

`telar-components` paints from `ToneLook`, the tone and variant every component that has both works out the same way.

Whoever places a component sizes it. A call takes the keys that place a box (`width`, `height` and their `min_`
and `max_`, `grow`, `shrink`, `basis`, `align_self`, `aspect`, the `margin_` and `inset_` sides, `absolute`, `sticky`,
`shown`), written inline or in a class, and lays them over the style the item the component returns declares, the
call's winning; how the component lays out what it holds, its `pad`, `gap` and `align`, stays its own. So no prop is
named after one of those keys, which `#[derive(Props)]` refuses, and a component is fluid: the width its tokens give
it is the one it takes where there is room, narrower where what holds it is, and `width:100%` or `grow:1` on the call
where it should fill. A box sized by what it holds is `width:content height:content`: the size of its content with
nothing wrapped, which a parent that stretches what it holds leaves alone, and with `aspect` set a call placing one
side alone has the other worked out through the ratio, as an `image` does. A component drawn on a layer of its own, a
dialog or a notice, says `#[props(layer)]` on its props struct, and a call that places it is a compile error. From
Rust, `telar::place_item(item.layout_node(), |s| …)?` places an item the same way. A component that passes on children it was handed can have for its root a loop or a reading `if` or `match` written among them, a box that takes no part in layout: a call placing it with anything but `shown:` is an error when it is built.

### Laying out along an axis the caller chooses

A component that lies along either axis, a slider or a split pane, sizes itself along the way it runs and across it,
and `axis:(props.axis)` says which way that is. The keys of the
main axis follow it, where `width` and `height` would have to be chosen between:

| Key | Along or across |
| --- | --- |
| `main_size`, `min_main_size`, `max_main_size` | the size along the axis |
| `cross_size`, `min_cross_size`, `max_cross_size` | the size across it |
| `pad_main`, `pad_main_start`, `pad_main_end`, `pad_cross` | the padding |
| `inset_main_start`, `inset_main_end`, `inset_cross_start`, `inset_cross_end` | the place of a box out of the flow, along the axis and across it of its own `axis:` |

The start along a row, and across a column, is the side the text starts from; down the surface it is the top. A row
laid out in reverse keeps its start where the text starts. A box with no axis to run along, a `grid`, a `text` or a
picture, refuses them, and a side named outright (`width`, `pad_top`) gives way to one named by the axis.

### Controls joined into one shape

A box that lays controls edge to edge as one shape, a split button or a field with an action beside it, says
`joins:` with a `Joined` along `Axis::Horizontal` or `Axis::Vertical` (`StyledContainer::joins` in Rust), and the
kernel joins every control drawn in it by the control's principal surface: the box the control marks with `surface:`,
which every `surface:` amendment marks (`StyledContainer::principal_surface` in Rust). No control reads anything to
take part, so any control with a principal surface is a member, one written by a plugin as much as the catalog's:

<!-- rsx
[logic]
pub struct Props {
    #[props(default)]
    pub children: Children,
}
-->
```rsx
[logic]
let joined = Joined::new(Axis::Horizontal);

[view]
row role:group a11y_label:"Export" align:stretch joins:joined
    children props.children member_of:joined
```

On each side where a control meets a neighbor its corners are square, the start one following the writing direction
in a row, the right one in right-to-left text, and the top in a column. Neighbors overlap by the narrower of the two
frames along the way they run, read from each surface's resting style, so one line stands between them, and the one
hovered, holding focus, turned on or under a keyboard cursor is drawn over its neighbors, stacked above them in a
document. A control small enough to lose its 24 px to that overlap grows by it, so there is as much to point at
beside its neighbors as alone. A box that joins takes no `gap:`, which the transpiler refuses. Which sides meet is
read from what is drawn now inside the box, not from when each control was built: a control an `if` or a `for`
builds again in the middle stays in the middle, and one hidden or taken out makes its neighbor the first or the
last. Only the outermost principal surface inside each child is joined, so a control drawn inside another's surface
keeps its own corners, and a box that is no principal surface, a rule between two controls, keeps its shape and is
overlapped by neither. A joining box inside another takes the outer one's joined sides as well, on the controls at
its own ends. Content shown in an overlay opened from a member, and a `layer` declared inside the box, are laid out
apart from it and join nothing.

`surface` written bare marks a box as a control's surface without amending its paint: text drawn as part of the
shape, "https://" before an address, joins as a control does. `member_of:joined` is only for what reads the group: a
`separator` among the controls runs across the way they do. `telar-components`' `joined` is this box, and its
`toggle_group` joins its items through it when they stand with no space between them.

### Controls set in a framed box

A box that frames what it holds and sets controls at its edges, as `telar-components`' `text_input` sets what its
`leading` and `trailing` hold and `tag` what its `action` holds, builds them with
`build_with_membership(FramedContext::new(radius, inset))`: `radius` reads the corner the frame paints, whatever set
it, a class or `full` included, and `inset` says how far in from the frame's outer edge a control of a given height
stands. A control reads it as `button` does: it says how tall it stands with `stands`, and the frame keeps it that
`inset` from its side as from its top and bottom; and it rounds its corners to `concentric(height)`, the frame's
radius less that inset and never below 0, in place of its own radius, so the two curve about one center whatever
radius a theme gives the control on its own. Content that says nothing, a mark or a picture, stands where the
frame places content of its own. Every corner of the frame is rounded alike, so the rule needs no writing
direction. Content shown in an overlay is built outside the membership. A button's own `leading` and `trailing` are
no such edge: what they hold is part of its label's line, padded as the label is.

### Controls that are parts of a control or cells of a grid

A control that builds a button inside itself for what its own keys already do, as `text_input`'s clear button
empties it as Escape does, builds that button with `build_with_membership(ControlPartContext)`. What a caller hands
the control's slots is no part of it and keeps its own Tab stop, since nothing in the control does what it does.

The `action` of a `list`'s `item` or of a `tree_view` is built as cells of the grid the rows make, one cell for each
control written there, and a `toolbar` and a `toggle_group` walk the controls written in them as items of one
`ItemCursor`. Every control a person presses reads all three through one `PartMember`, found once as it builds,
as `switch` does:

<!-- rsx
[logic]
pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
}
let on = signal(false);
let disabled = signal(false);
-->
```rsx
[logic]
let held: RwSignal<Option<FocusId>> = signal(None);
let part = PartMember::find();
let reach = part.reached_by(held, move || !disabled.get());
let press = move || {
    part.pressed();
    on.update(|on| *on = !*on);
};

[view]
col role:switch track_focus_id:held reached_by:reach toggled:(on.get()) disabled:$disabled on_press:(move |_| press())
    text "{$props.label}"
```

`reached_by(held, available)` answers how the control whose focus id is written into `held` is reached: built as a part of a
control, by that control (`ReachedBy::Control`), so it is no Tab stop, and a reader finds it by its name and presses
it while the keyboard stays with the control; set in a row's `action`, by the grid's cursor, so it is a cell the
arrows reach and Enter or Space press, and a reader moving to it moves the cursor onto its cell; anywhere else
`None`, a Tab stop of its own. A box that holds two such controls in one `action` slot is refused as the row builds,
since each is a cell of its own. In a toolbar it is an item its arrows reach, passed over while `available` reads
false; `pressed()`, said as the control is pressed, brings the toolbar the keyboard with its cursor there, and
`hears(answer, keeps)` lets the control answer keys of its own while the cursor rests on it, as a button that opens a
menu answers Down. A hint the control draws around itself shows while the grid's or the
toolbar's cursor rests on it as it does for focus, which the catalog's `tooltip` reads through
`shows_cursor_within(node)` (`ItemCursor::shows_cursor_within` for a box of a plugin's own that walks items).

A control that holds the keyboard to type or to walk keys of its own is no `reached_by` control, and needs nothing
of its own to be a cell: written in a row's `action`, the box the grid builds around it is marked
`on_leave(leave)`, a `StyledContainer` builder (`on_leave:` in a view) over the kernel's `focus::mark_entered`. Its controls are then no Tab
stops while the keyboard is outside it; `focus::enter(node)` hands the keyboard to the first of them in reading
order that is a stop, as Enter and F2 on the cell do; and Escape runs `leave`, through the field's own Escape
(`focus::hand_back`) or a dismiss registration held while the keyboard is inside, so a list the control opened
closes first. So a plugin's field joins a grid as the catalog's do, and its own buttons built in an `input_frame`
slot stay parts of the field, cut from the row's membership, rather than cells beside it. In a toolbar such
a control says it is an item the keyboard is handed into, with `PartMember::find().entered(held, around, available)`:
`held` holds its focus id and `around` the box it is worked in, as each thumb of the catalog's `slider` does. An
`input_frame` says it for what is typed into it, so a field drawn in one needs nothing of its own there either. One
box holding a control the grid presses beside one that keeps the keyboard is refused as the row builds.

### Controls that open what a component shows

`telar-components`' `menu`, `popover`, `dialog`, `drawer`, `command_menu` and `collapsible` each take the control
that opens them in a `trigger` slot, whose content they build as the members of that trigger. Every control that
can stand there, the catalog's `button`, `tag`, `avatar`, `bubble`, `card`, `attachment`, `activity_item`, `breadcrumb_item` and `list` rows as much as a plugin's own, joins it through one
`TriggerMember`, found once as it builds, as `tag` does:

<!-- rsx
[logic]
pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(default, into)]
    pub disabled: Reactive<bool>,
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
}
-->
```rsx
[logic]
let opener = TriggerMember::find();
let held: RwSignal<Option<FocusId>> = signal(None);
opener.claim(held);
let unavailable = opener.disabled(props.disabled.clone());
let answer = opener.on_key();
let kept = opener.consumes();
let open_mark = opener.mark(props.open_mark, ControlSize::Regular, MarkBeside::Control);
let press = { let opener = opener.clone(); move || opener.press() };

[view]
row role:button track_focus_id:held disabled:(unavailable()) on_key:answer consumes_keys:(kept()) on_press:(move |_| press())
    text "{$props.label}"
    children open_mark
```

`claim` makes the control whose focus id is written into `held` one that opens what the component shows: a reader
hears it expanded while that is open and pointing at it, and, under an overlay, as a control that opens a menu or a
dialog. `press` opens or shuts it, and `is_open` says which way a mark the control draws points. `disabled(own)`
reads the control unavailable while the component makes its trigger so, as a disabled collapsible does, as well as
while it says so itself. A control that holds focus of its own hands
`on_key()` to its `on_key:` and `consumes()` to its `consumes_keys:`, so a menu opens on the downward arrow, and
places what `mark` builds after what it holds: the caret that says it drops something under a menu, and in a
`collapsible`'s trigger the `disclosure_chevron` every member of a disclosure shares (an accordion item's header,
`button`, `tag`, a `list`'s rows), pointing down while what it shows is shut and up while it is open;
`MarkBeside::Caption` draws it at a caption's scale beside words drawn as one, as a tag's are. `opens()` says whether it
stands in a trigger at
all, for a control that is words alone elsewhere and becomes a control there, as a `tag` becomes a button.
In the trigger of a `menubar`'s menu the control is one of the bar's items: `role(own)` answers the `menuitem` a reader
hears there in place of `own`, and `held()` whether its menu shows, which `button` draws as a ghost in the theme's
wash. It joins the bar's walk as an item of a toolbar does, through the bar's `ItemCursor`, and hands that cursor
the keys it answers with `ItemCursor::hears`, so Down opens its menu while the cursor rests on it.
Outside a `trigger` slot the member reads as a control standing alone: a claim and a press do nothing, it is never
open, disabled only by itself, with no keys and no mark of a trigger, so a control writes one path for both. Several
controls may claim one trigger, as each row of a `list` set there does, and each opens the same thing; a claimed control
has to be one a reader may hear opening something, so the list is a group of buttons there rather than a list box
of options, the chosen row heard as the current one of its set (see
[Rows that open what a trigger shows](accessibility.md#rows-that-open-what-a-trigger-shows)). Content shown
in an overlay is built outside the membership, so a button among a menu's rows opens nothing of the menu's.

`mark` takes the control's own `open_mark`, the one name of that slot on everything that draws a mark saying it opens
something: `button`, `tag`, `card`, `list`, `breadcrumb_item`, `activity_item`, `navigation_menu_item`,
`accordion_item`, `sidebar_group`, `sidebar_item` and `tree_view`. It is a `Template<Reactive<bool>>` built from whether
what the control opens is open now, so a call draws one thing while it is and another while it is not, hidden from
readers as the mark is. Handing none keeps the catalog's, and `Template::empty()` leaves it out:

<!-- rsx
[logic]
let advanced = signal(false);
let exports = signal(false);
-->
```rsx
collapsible open:advanced
    button slot:"trigger" label:"Advanced"
        if $open
            icon slot:"open_mark" with:open name:"lucide:minus"
        else
            icon slot:"open_mark" with:open name:"lucide:plus"
    text "Snap to pixels"
collapsible open:exports
    button slot:"trigger" label:"Exports" open_mark:(Template::empty())
    text "PNG, SVG"
```

To change the mark everywhere, map it in the theme instead (see [marks](themes.md#a-components-marks)).

What a member holds in slots of its own is no member of the trigger: it builds each slot through
`TriggerMember::slot`, as `button` builds its `leading` and `trailing`, `tag` its `action` and a `list` the leading,
trailing and action of each row, so a remove button in a tag's `action` runs its own press alone, opens nothing and
draws no mark of the trigger's:

<!-- rsx
[logic]
pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(default)]
    pub leading: Children,
}
let held: RwSignal<Option<FocusId>> = signal(None);
let press = || {};
-->
```rsx
[logic]
let leading = TriggerMember::slot(&props.leading);

[view]
row role:button track_focus_id:held on_press:(move |_| press())
    children leading
    text "{$props.label}"
```

`slot` builds the recipe through `Children::without_membership`, the kernel's one way for a member to build what it
holds outside the group it joined while every other membership and context stays in force: a member of a group of a
plugin's own builds its slots with `props.leading.without_membership::<MyGroup>()`.

### What opens as the pointer rests

Everything in `telar-components` that opens or lights as the pointer reaches it, a `tooltip`'s hint, a `hover_card`, a menu's
submenu, a resize handle's rule, decides when the pointer means it through one `HoverIntent`, timed by the theme's
`HoverTokens` (see [themes.md](themes.md)), and a plugin's own hover panel is built on the same one, so it waits,
lingers and passes on as the catalog's do. It is made once as the component builds, as `tooltip` does:

<!-- rsx
[logic]
pub struct Props {
    #[props(default)]
    pub children: Children,
}
let keyboard_on = || false;
-->
```rsx
[logic]
let trigger: RwSignal<Option<NodeId>> = signal(None);
let panel: RwSignal<Option<NodeId>> = signal(None);
let pointer = HoverIntent::new(
    HoverGroup::on_surface(HoverNeighbors::Hints),
    HoverTokens::open_delay,
    move || trigger.peek(),
    move || panel.peek(),
);
let shown = pointer.shown_when(move |means| means || keyboard_on());
let over = { let pointer = pointer.clone(); move |now| pointer.over_trigger(now) };
let moved = { let pointer = pointer.clone(); move |_x, _y| pointer.moved() };

[view]
box track_node_id:trigger on_hover:over on_pointer_move:moved
    children props.children
```

`new` takes the group the trigger belongs to, which of the theme's waits it rests for (a closure over
`HoverTokens`, so a prop overriding it, as a tooltip's `open_delay` does, falls back to the token), the trigger's
node and the node of what it opens once drawn (`None` for a trigger that opens nothing apart from itself). The
trigger's hover goes to `over_trigger` and its moves to `moved`, which say where the pointer left from; a press in it
goes to `pressed` (`on_press_within:`), where what it opens goes away once the trigger is used; the hover of
what it opens goes to `over_panel` where that is drawn apart from the trigger. `shown_when` is told whether the
pointer means the trigger and answers whether what it opens shows, the keyboard or anything else that shows it
added there, once; `near` says whether the pointer is over either or on its way from one to the other, for a
component that follows something only while the pointer is close.

The group says when its members wait. `HoverGroup::on_surface(HoverNeighbors::Hints)` is every hint on the surface,
the catalog's tooltips and a plugin's own alike: one shows at a time, the next opens at once while one shows or for
`pass_on` after; `HoverNeighbors::Cards` is every `hover_card`'s trigger, a group of its own, so a hint read on the way never shows a card at once. `HoverGroup::neighbors()` is a new group of that kind for triggers of a plugin's own, kept on the
surface with `telar::kept` under a key of the plugin's. `HoverGroup::inside_open()` is the rows of something already
open, a menu's, each meant the moment the pointer reaches it, and `HoverGroup::alone()` a trigger with no
neighbors, which waits every time. In every group, a member does not take over while the pointer, off another
member, heads into what that one opened: "heading into" is the pointer inside the shape spanned by the point it left
the trigger from and what it opened, drawing nearer at least once every `close_delay`, however slowly it goes. A layer
opened from inside what a trigger opened, as a menu's is from a button in a card (`focus::opened_within`), keeps the
pointer near until it is put away, wherever the pointer is meanwhile. What opens only once a trigger has been
meant for a while longer, as a menu's branch takes the cursor at once and opens its submenu `submenu_delay` later,
reads `held_for(shown, HoverTokens::submenu_delay)`. What should stay a moment after the pointer leaves it and its
trigger for anywhere else, as a `navigation_menu`'s panel does for a pointer that overshoots its edge, says so once
with `lingers(HoverTokens::leave_delay)`: the pointer is still near for that long, unless a neighbor shows first.

### Controls in a field or a field group

`telar-components`' `field` wraps one control and `field_group` holds a set of them under a legend; neither names a
control, which names itself through its own `label`. Both make what they hold members, `field` through a
`FieldContext` and `field_group` through a `FieldGroupContext`, and every control, the catalog's and a plugin's own,
reads them and tells them what it finds through one `FieldMember`, found once as it builds, as `checkbox` does:

<!-- rsx
[logic]
pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(default, into)]
    pub disabled: Reactive<bool>,
}
fn box_side(_size: ControlSize) -> f32 {
    16.0
}
fn gap(_size: ControlSize) -> f32 {
    8.0
}
let size = ControlSize::Regular;
let selected = signal(false);
let danger = || Color::BLACK;
let frame = || Color::BLACK;
-->
```rsx
[logic]
let member = FieldMember::find();
let disabled = member.disabled(props.disabled.clone());
let invalid = member.invalid();
let described = member.description();
let required = member.required();
member.missing_when(MissingValue::Check, move || !selected.get());
member.holds(move || selected.get());
member.label_starts_at(move || box_side(size) + gap(size));

[view]
row role:checkbox disabled:(disabled()) described:(described()) invalid:(invalid()) required:(required())
    box stroke:(if invalid() { danger() } else { frame() })
    text "{$props.label}"
```

Outside a field and a group, the member reads as a control standing alone: enabled unless it disables itself, never
invalid or required, described by nothing, and what it tells goes nowhere, so a control writes one path for both.
What the field says is the control's to show: `description()` is the field's description and then each of its errors,
which `described:` says after the control's name, role and state as the control's own part of its description, before what a tooltip around it says; `invalid()` holds while the field has any error,
so a control announces it and draws itself in the danger tone in whatever way fits it, a frame or a box, and never
takes an `invalid` of its own; `required()` is announced the same way, and `caption_mark()` is what the control hands
`captioned` as its `required`, the mark after the caption inside a field and no room for one outside it. What is wrong
with what the control holds starts with what it finds itself: `missing_when` says when it holds nothing, which a
required field in a `form` reports, `unfinished_when` when it holds something begun and not finished, and `rejects`
what else its own limits refuse. `holds` says what it holds, what is typed and not finished included, which a `form`
keeps as it is submitted: an error its `on_submit` hands back to a field, at once or once a service answers, shows
while the control still holds what was sent, and otherwise waits as any error of the field does. A control whose label sits beside it on one
line says where the label's words begin with `label_starts_at`, read as it changes and withdrawn when the control is
cleaned up, so the field's description and error line up with those words rather than with the box; a control that
says nothing has them under its start edge. A control that takes a width of its own where what holds it leaves the
room, as `text_input` does, hands it to the field with `prefers_width`: the field is then the box its call places, at
that width, and the control takes the field's width, so the line under it ends where the control does; `in_field()`
says whether there is a field to take it, or the control sizes itself. What a control
keeps under it of its own, as `text_input`'s count of what was typed, goes to the field with `ends_line_with` as a
`Children` recipe the field builds at the end of the line under the control; the description and errors grow in that
line and wrap in the room it leaves them, so neither side is measured to place the other. Both are withdrawn when the
control is cleaned up, as `label_starts_at` is. What a control holds in slots of its own, a button in its
`trailing`, a tag in its `label_note`, a checkbox in a text input's `footer`, and the controls a control made of
other controls is built from, a color picker's hex field, are built through `FieldMember::slot`, outside the field:
the control takes what the field says once, for the whole of it, so no control there is announced invalid or
required beside it, described by the field, or tells the field what it holds; the group around it still disables
them. The items a control made of several holds, a color picker's swatches, are built through `member.parts` the
same way, and each reads `shows_invalid()` rather than `invalid()` for what it draws: true while the control they
are part of is invalid, so each draws its frame in the danger tone and only the control announces it. A member of a group is disabled while the group is, as well as while it
is itself, and a group inside a member of a disabled group is disabled with it. The group's own description and
error describe the group, which a reader enters hearing its name, and a required group says so first in that
description rather than as a state, which only a control has. A control that is a group of controls itself, as
`radio_group` is, describes the group with `group_description()`, "Required." first while the field is required and
then the field's description and errors, and still hands `caption_mark()` to `captioned`; a member wrapped in a `field` is described by that
field. Content shown in an overlay opened from a member is built outside both memberships.

A control that draws its caption through `captioned` gets the rest for free. `placement:LabelPlacement::Beside` stands the caption beside the control, at its start and centered on its first line: inside a `field` it says how far along the control stands with `stands_after`, so the field is that much wider and its texts begin under the control; inside a `field_group` it says how wide the caption is on its own with `lines_up_label`, and every caption beside its control in the group takes `label_column`, the widest, so the controls stand in one column. A page of several groups hands each the same `LabelColumn` (`field_group label:"Canvas" label_column:column`), and the controls of them all stand in it. `note:` draws what qualifies the caption after it, a `tag` saying the field is recommended, and `track_note_id:` hands over the node of the box holding it: the control names that node with `described_by:` (`StyledContainer::described_by`), a control or the group box of a control made of several, so the note stays out of its name and is heard after what else describes it. `value:` writes out what the control holds, as a slider's reading: at the end of the caption's line while the caption stands above, and after the control on its line while it stands beside it or there is none; it is drawn and not heard, the control saying its own value. `line:` is the height of the control's first line, which a caption beside it is centered on, a control's height by default. A press on the caption focuses the control, opening nothing: the first Tab stop inside it, where Tab into it lands, or the one `focus:` names, the `track_focus_id:` a line publishes when the frame around it may hold a control of its own before it, as a button in a text input's `header`.

### Theme tokens

A plugin cannot name the application's theme type, so it reads the shared vocabulary instead:
`telar::use_theme_tokens()` returns the installed `ThemeTokens`, whose methods (`primary()`, `on_primary()`,
`surface()`, `border()`, `muted()`, `radius()`, `spacing()`, …) every theme answers, with built-in defaults for
the ones it leaves out. Read it inside a reactive closure, as `pill` does, so a theme switch re-colors the
component. The vocabulary is closed; a token only one plugin needs is that plugin's own, below.

### Plugin-specific tokens

A plugin declares the tokens it needs beyond the shared vocabulary as a type of its own, with its built-in
answers as `Default`, and reads it with `telar::use_theme_extension::<K>()`:

```rust
#[derive(Clone)]
pub struct ChipTokens {
    pub radius: f32,
    pub gap: f32,
}

impl Default for ChipTokens {
    fn default() -> Self {
        Self { radius: 999.0, gap: 4.0 }
    }
}

let radius = telar::use_theme_extension::<ChipTokens>().radius;
```

An application supplies it by giving its theme a field of that type marked `#[theme(extension)]`:

```rust
#[derive(Clone, telar::ThemeTokens)]
pub struct AppTheme {
    pub primary: telar::Color,
    // …the shared tokens…
    #[theme(extension)]
    pub chips: telar_chips::ChipTokens,
}
```

A hand-written theme does the same in `ThemeTokens::register_extensions`, calling `extensions.insert(value)` once
per type. The rules:

- **Absent means default.** With no theme installed, or a theme that supplies no `K`, the read is `K::default()`,
  so the plugin works in an application that has never heard of it.
- **One theme, not a merge.** The value comes from the theme in force, resolved exactly like
  `use_theme_tokens()`: the nearest `theme:`/`ScopedTheme` provider, else the global theme. A nested theme that
  supplies no `K` gives `K::default()`, not the outer theme's `K`, so a component never draws one theme's colors
  with another's metrics.
- **Reactive.** The read subscribes the caller like `use_theme_tokens()`: a mode switch, `set_theme`, or a
  provider's `set` re-runs it. Read it inside the closure that builds the style.
- **Hot reload.** Extension values are not serialized: they belong to the theme value, and the incoming library's
  `setup` re-installs that theme (and the restored mode re-applies its variant), extensions included.

A library's `.rsx` has no syntax for an extension: `$theme.x` stays the shared vocabulary. A `.rsx` library that
needs its own tokens reads them through a hook of its own, `use_chip_tokens().radius` — a function of `[logic]`
wrapping `use_theme_extension` — and the view reads it where it reads any other value: a paint value or a layout
value built from it follows the theme, and so does a component's prop, which a hook read through hands a `Reactive`
as it does a `$theme` read.

### Overridable strings

Text a plugin draws itself goes through `telar::i18n::translate_with_override`, with the crate name as the
namespace. This is the whole of `telar-components`' `strings.rs`, abridged:

```rust
use telar::i18n::{Catalog, Entry, Message, locale_tag, translate_with_override};

const NAMESPACE: &str = "telar_components";

static CATALOG: Catalog = Catalog {
    locales: &[locale_tag!("ar"), locale_tag!("en"), locale_tag!("es")],
    default_locale: locale_tag!("en"),
    entries: &[Entry {
        key: "close",
        messages: &[
            (locale_tag!("ar"), Message::Plain("إغلاق")),
            (locale_tag!("en"), Message::Plain("Close")),
            (locale_tag!("es"), Message::Plain("Cerrar")),
        ],
    }],
};

pub(crate) fn text(key: &str) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, &[])
}
```

Call it inside a reactive closure so a locale switch re-renders.

The application overrides a string by keying its own catalog under the plugin's crate name, with dashes as
underscores. In `locales/en.toml`:

```toml
[telar_components]
close = "Dismiss"
```

Not every message is words. `decimal_separator` is the mark a `number_input` writes a number's decimals after and
reads them back by, a point always read as well, which is how a language the catalog does not carry gets its own.
In `locales/fr.toml`:

```toml
[telar_components]
decimal_separator = ","
```

Resolution, first hit wins: the application's message for the active locale, the plugin's message for the
active locale, the application's default-locale message, the plugin's default-locale message, then the key
itself. An active-locale message always beats a default-locale one, so an application that overrides only its
own default language does not hide a translation the plugin already has for the reader's.

The application does nothing to make that apply. The catalog it bakes from `locales/` is installed as its binary
loads, before `main`, any test or the hot-reload factory runs, so every frontend, `cargo telar test`, a unit test
that mounts a component, and each load of a hot-reload dylib find it. `telar::app!` installs its own
unconditionally; `telar::rsx_modules!` installs the catalog of an application crate only when none is installed
yet, so the one `app!` bakes wins over a helper crate's. A `[telar] library` never installs its catalog, which
holds the strings being overridden. An application with no `locales/` installs nothing, and the plugin's own
catalog is used as it stands.

`telar::set_catalog` replaces the installed catalog at run time, for a language pack loaded after start-up. An
application that wires its own runner from several `rsx_modules!` crates that each bake a catalog names the
one it means with it too.

The notice of the icons the application baked travels the same way. `telar::app!` and `telar::rsx_modules!` compile `.telar/ICONS-LICENSES.txt` into an application crate, when the bake wrote one, and install it from a load-time constructor into the facade, so `telar_icons::licenses()` returns it on every platform, in a test and in each load of a hot-reload dylib, whose own copy of the facade it is installed into. It lists the icons of the `[telar] library` crates the application is built with too, and a library never installs one of its own. An application shows it in an "Open source licenses" screen (see [`telar-icons`](../plugins/telar-icons#in-the-app)).

### A prop that names a baked asset

A built-in tag bakes a file named by path (`svg src:"logo.svg"`). A plugin's tag can have a prop the CLI bakes
too, naming its asset by id: [`telar-icons`](../plugins/telar-icons)' `icon name:"mdi:home"` is the one there is.
The protocol is general, and lives in `telar_project::ComponentAsset`: a tag, a prop, and a `[telar.<section>]`
of `telar.toml` that configures where ids resolve and whether they are baked. Where the package bakes them,
`cargo telar bake` resolves every literal the `.rsx` gives that prop and writes it into the package's artifact,
and the transpiler hands the prop the triple `("set:name", Arc<Data>, monochrome)` instead of the string, so the
props type accepts both through `From`. The id is spelled the way the bake keyed it, so a bare name written where
`[telar.icons] default_set` is set arrives read in that set, and `monochrome` is the tint decision the bake made from
the set's Iconify `palette` and the SVG's `currentColor`. For icons that type is the facade's `telar::IconName`,
the same in every build, so a component taking an icon, such as `telar-components`' `button`, takes the
triple whether or not `telar-icons` is in its build, and only what it draws changes:

```rust
pub enum IconName {
    Baked { id: &'static str, svg: Arc<SvgData>, monochrome: bool },
    Named(Reactive<String>),
}

impl From<(&'static str, Arc<SvgData>, bool)> for IconName { /* … */ }
impl From<&'static str> for IconName { /* … */ }
```

A value that is not a literal reaches the component as written, unless the section bakes every id, where it is an
error on the `.rsx` line. What is not general is the resolver: it runs inside the CLI at bake time, and the CLI
loads no plugin code, so a new kind is a variant of `telar_project::AssetKind` and a resolver in `telar-baker`,
the way a new file format is.

## A plugin in `.rsx`

A package that sets `library = true` is a plugin written in the template language. Its `.rsx` files transpile to
Rust that ships inside the package, and an application compiles that Rust without running the CLI on it.

### Scaffold

```sh
cargo telar new --lib my-plugin     # or `cargo telar init --lib`, into the current directory
```

`--lib` cannot be combined with `--target` or `--renderer`. It writes:

```
my-plugin/
  Cargo.toml       # the `include` list and `telar = "=VERSION"`
  telar.toml       # [telar] library = true
  src/lib.rs       # telar::rsx_modules!(); telar::library_previews!();
  src/badge.rsx    # one component
```

and transpiles it once, so it opens in an editor without an error.

`telar.toml` is self-contained:

```toml
[telar]
library = true
prelude = []
```

A library inherits nothing from a workspace `telar.toml`, because once published there is no workspace above
it, or there is an application's. What it declares is all it is transpiled against, and it may not declare
`theme`: it cannot name the theme types of the applications that will depend on it.

A component that was renamed or removed leaves its old tag there, in a plugin written in Rust as in one in `.rsx`, with
what is written in its place, or `false` where nothing took it:

```toml
[telar.former_tags]
modal = "dialog"
section = "card variant:ghost"
handle = false
```

An application that lists the plugin in its `prelude` and still writes `modal` is told that it is written `dialog` now, by
`cargo telar check` and by the editor. The old tag draws nothing.

### What a library's `.rsx` reads

- **`$theme.x`** is `telar::use_theme_tokens().x()`. It reads the `ThemeTokens` vocabulary described above, and
  an unknown token is an error on the `.rsx` line. An application's own `$theme.x` is its theme type; a library's
  is always the shared tokens.
- **`t!`** calls `telar::i18n::translate_with_override` with the package name, dashes as underscores, as the
  namespace, so an application overrides each string the way the previous section describes. The catalog comes
  from the package's own `locales/` directory.
- **Assets**: `svg src:"mark.svg"` is baked into the artifact like an application's, and so is an
  `icon name:"set:name"` resolved through the library's own `[telar.icons]`. A library that bakes icons also ships
  `.telar/icons-library.json`, the record of those icons and the sets and licenses they come from: an application
  built with it merges the record into the license notice it ships, judged against its own
  `[telar.icons.licenses]` (see [`telar-icons`](../plugins/telar-icons#icons-from-libraries)).
- **Components** are reached by path, as in an application. Re-export them from `lib.rs` so a consumer's
  `prelude` glob sees them:

```rust
telar::rsx_modules!();
telar::library_previews!();

pub use greeting_card::{GreetingCardProps, greeting_card};
```

`plugins/telar-rsx-fixture` is the complete example: a component that reads `$theme.primary`, translates through
its own catalog, draws a baked SVG and bakes an icon from an Iconify set of its own, packaged, unpacked read-only
and compiled into a generated application by `cargo test -p cargo-telar --test rsx_library -- --ignored`, whose
notice, and `telar_icons::licenses()` in the compiled application, have to credit the library's icon.

```rsx
[logic]
#[derive(Default)]
pub struct Props {
    pub name: &'static str,
}

[view]
row gap:8 pad:12 align:center fill:$theme.primary radius:$theme.radius
    svg src:"mark.svg" width:24 height:24
    icon name:"fixture:dot" icon_size:16
    text "{t!("greeting", name = props.name)}" font_size:14 color:$theme.on_primary
```

An application then adds the library and names it in its `prelude`:

```toml
# Cargo.toml
my-plugin = "0.1.0"

# telar.toml
[telar]
prelude = ["telar_components", "my_plugin"]
```

### One subtree in several places

A `[view "name"]` section after the `[view]` holds a subtree that shares the file's `[logic]`, its props and locals,
and `view name` places it wherever a node may stand. Each placement builds its own, as if it were written there, so
one subtree can stand wrapped in one branch of an `if` and bare in the other without being written twice:

<!-- rsx
[logic]
pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(default)]
    pub captioned: bool,
    #[props(default)]
    pub children: Children,
}
let captioned = props.captioned;
-->
```rsx
[view]
if captioned
    col gap:4
        text "{$props.label}"
        view frame
else
    view frame

[view "frame"]
row pad:8 stroke:$theme.border
    children props.children
```

Where the placements differ in a value, the view names it in its header with its type, and each placement hands one,
in that order. They are in scope for the view's own body alone, and the compiler holds each placement to the types:

<!-- rsx
[logic]
let hue = signal(0.0f32);
let saturation = signal(1.0f32);
-->
```rsx
[view]
col
    view channel with:("Hue", hue)
    view channel with:("Saturation", saturation)

[view "channel" with:(label: &'static str, value: RwSignal<f32>)]
row gap:8
    text "{label}"
    text "{$value}"
```

Everything else a named view reads, it reads from the component: it is no component, with no props, no `[logic]` and no
box of its own. A name placed nowhere, a placement naming no view or handing other values than its header names, and a
view placed inside itself are errors on their line.

A named view is built again where it is placed again. What has to go from one place to another as it is, with its
scroll, its focus and what was typed in it, is a `Movable`: `[logic]` makes one of what the component was handed, and
an `outlet` shows it. It is built once, and the newest `outlet` alive has it:

<!-- rsx
[logic]
pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(default)]
    pub children: Children,
}
let narrow = signal(false);
-->
```rsx
[logic]
let content = Movable::of(props.children)?;

[view]
match $narrow swap
    true
        col
            text "{$props.label}"
            outlet content grow:1
    false
        row
            text "{$props.label}"
            outlet content grow:1
```

An `outlet` is a box of its own, laid out by the keys written on it, that paints nothing and holds nothing else. A
slot handed a `Movable` shows it the same way: `col slot:"floating" with:panel` over `outlet panel`.

### Views kept in `.rsx`

A package can ask `cargo telar check` to say where its Rust builds a view: a layout item, a component's props, or a
`Children` around either, in a `[logic]` as in a `.rs` file.

```toml
[telar.views]
in_rust = "warn"                # "allow", the default, "warn" or "fail"
widgets = ["shared::marks"]     # the modules that hold a widget written by hand
```

A module of `widgets` builds what it likes, and has to hold a type that is a `LayoutItem` or a `Component`: one that
holds none is reported on its line. Tests, previews and the modules declared for them alone are not read, and no comment
exempts a line.

### Package and publish

```sh
cargo telar package --check      # verify only; exits non-zero when the library is not ready
cargo telar package              # transpile, check, then `cargo package`
cargo telar publish --dry-run    # every check, and cargo's own, without uploading
cargo telar publish
```

Each takes `-p <name>` for one library, or `--workspace` for every workspace member that may be published, plain
crates and libraries alike; the default is the package in the current directory. Arguments after `--` go to cargo
(`cargo telar publish -- --registry my-registry`). `--workspace` leaves out a member whose `Cargo.toml` says
`publish = false`, and `publish -p` refuses one.

`--workspace` ships everything in one cargo call. Cargo verifies each package of a call against the other packages
of that same call and takes every other dependency from the registry, so a plain crate that depends on a library,
or a library that depends on a plain crate, only builds against the in-tree version of the other when both are in
the call. Cargo orders them by their dependencies on each other.

When a library is among what they ship, both transpile and bake first, then check that each library's package
carries the whole artifact and that the artifact answers for the sources on disk. Cargo leaves every
dot-directory out of a package unless `include` names it, and `.telar/` is one, so a library on cargo's defaults publishes a crate no build can compile. The `include`
list is the exact one `cargo telar new --lib` writes: `telar.toml`, `src/**` minus the module trees of the
hot-reload flavor, and the Plain flavor's generated directory, index, baked catalog, baked
assets and icon record under `.telar/`. The icon record also has to answer for the icons the artifact baked. `package --check` names what to add when the list falls behind. `telar_project::library_include()` is where the list is defined.

Cargo refuses a package with uncommitted files, and the gitignored `.telar/` is exactly that, so `package` and
`publish` call cargo with `--allow-dirty` after checking that no packaged source git tracks has uncommitted
changes, in every crate they ship, plain or library. A library's artifact is exempt, since every transpile
regenerates it.

### No `build.rs`, and the git-dependency policy

No build transpiles: the Plain artifact is compiled as it stands. Who writes it depends on where the library
comes from:

| The library comes from | Who transpiles it |
| --- | --- |
| The same workspace | `cargo telar`, with every other member |
| A path outside the workspace | `cargo telar`, run in the application, with its own members |
| crates.io or another registry | Its author, before publishing: `cargo telar package` and `publish` do it |
| Git | Its author, who has to commit the Plain artifact, which the scaffold's `.gitignore` (`.telar/`) hides |

So an application that takes a library by path needs nothing run in the library's own folder: `cargo telar check`,
`dev`, `preview`, `build`, `test`, `bake` and `transpile` write its artifact where the library stands, for the
`telar` the application resolves, and `dev` watches its sources with the application's. Only what differs is written,
so an artifact that is up to date is left as it is. A copy cargo made is never written to, whether it comes from a
registry or from git or was unpacked from a `.crate`: it ships its artifact, without everything that was baked into it.

A plain `cargo build` only wires, so an artifact that is missing or stale fails it. For a library taken by path the
message says to run `cargo telar transpile` in the application; for a copy cargo made it names whoever
packages the library. The rest of the crate then has nothing to resolve against, so rustc lists more errors after
that one: `cargo telar check` leaves them out.

### What the macro does, and does not do

`telar::rsx_modules!()` wires what `cargo telar transpile` produced and **never writes**, in any mode. The CLI
owns the module tree: it writes every flavor, the tree with relative `#[path]`s and all cleanup, and the macro
refuses an artifact or module tree that disagrees with `src/`. So adding, moving or removing a hand-written
`.rs` module needs `cargo telar transpile` before the next build (`cargo telar check`, `dev`, `build` and `test`
run it for you); a plain `cargo build` is refused with a message naming the command.

A library's module tree is its own: every module it discovers is `pub(crate)`, so where a file sits in `src/` never
becomes a path a dependent can name, and the library's API is what its root re-exports. An application's stays
`pub`, which its benches and integration tests reach by path. A component keeps a directory of its own by sharing
its name, `display/kbd/kbd.rsx` beside `kbd.test.rs` and `kbd.preview.rs`, since a component takes the name of its
file; `telar-components` is laid out that way, grouped as its workshop sidebar lists them.

### Shipping previews

A plugin, Rust or `.rsx`, shows its components in the workshop of every application that wants them. It carries
the previews in its own source: `[preview]` blocks in `.rsx`, or `preview!` in Rust inside `telar::__previews!`,
listed by a `telar_all_previews()` at the crate's root (`app!` and `rsx_modules!` define one for the `.rsx`
previews). They compile to nothing unless `telar/previews` is on, so a consumer's shipping build pays for none of
them. The application names the plugin once to see them:

```toml
# telar.toml
[telar.previews]
include = ["my-plugin"]
```

A `.rsx` library needs nothing else: its previews are in the Plain artifact it publishes, the only one a library
has. With `telar::library_previews!();` written once at its crate root, `cargo telar test -p my-plugin` plays,
accessibility-checks and snapshots them without an application; without it, the run fails naming the macro. The
goldens stay in the library's own `snapshots/`, in the repository rather than the published
package. See [docs/previews.md](previews.md) for writing previews.

The catalog's components lay their previews out one way, which a plugin may copy. `Default` writes every prop that has a control as a literal at its default (`size:regular disabled:false orientation:horizontal`), and what the component holds as a signal in `signals(…)`, so the workshop's Controls panel offers all of them, with `controls(…)` giving an arg the range its prop cannot. Its matrix holds the comparisons, each a grid of its own, rather than a preview of each: `matrix:[(mode size) (mode variant tone)]`, a size grid for a component with a `size` and a tone grid, with its variants where it has them, for one whose tone shows at rest; the Matrix view shows them with the Controls panel's edits in every cell. A comparison that changes what the play can reach, as a number input's buttons, is a preview of its own. A control with `disabled` has a `Disabled` preview whose play checks it is announced disabled and keeps what it holds, rather than a `disabled` grid or the Default's toggle: the Default's play presses the control, which a disabled cell refuses, and the toggle leaves no snapshot of the disabled look. Every other preview is a case a control cannot set up: a composition, a slot, a field around it, a play that drives it.

### The `CARGO_PRIMARY_PACKAGE` caveat

A library compiled as a dependency always gets the Plain flavor, whatever `hot-reload` asked for, because
that is the only artifact a published library carries. Cargo sets `CARGO_PRIMARY_PACKAGE` for the
package the command selected (`-p`, `--workspace`, the current directory or a default member) and leaves it
unset for every dependency, including a workspace member that another member pulls in; that is how the macro
tells the two apart. Cargo does not fingerprint that variable, so a workspace library built once selected and
once as a dependency, with the same features, keeps whichever expansion ran first until one of its sources
changes. `cargo telar transpile` writes every flavor for a workspace member, so the practical effect is a
stale build to clear by editing a source, not a wrong one.

## A panel in the devtools

Some of what a plugin holds is on no screen: the connection it keeps open, the entries it has cached and until when,
the requests waiting to be sent again, why it moved where it did. A panel shows that while the app runs, in the
**State** tab of the devtools' inspector, with buttons to act on it: drop the connection to see what the app does
without it, empty the cache, send one again. An app's own state goes in one the same way.

A panel is a type of the plugin's that says how things stand now, registered where the state lives:

```rust
use telar::panels::{self, Entry, Panel, PanelCell, PanelTone, View};

struct Connection {
    socket: Socket,
}

impl Panel for Connection {
    fn title(&self) -> String {
        "Connection".into()
    }

    fn describe(&self, view: &mut View) {
        let socket = self.socket;
        view.fact("State", PanelCell::state("open", PanelTone::Success));
        view.fact("Attempts", socket.attempts());
        view.switch("Offline", socket.is_cut(), move |on| socket.cut(on));
        view.table(["Message", "Size"], |rows| {
            for message in socket.last_messages() {
                let id = message.id;
                let mut row = rows.row(id, [message.name.into(), message.size.into()]);
                row.button("Send again", move || socket.resend(id));
                row.detail(move |view| view.data("Body", &socket.body(id)));
            }
        });
    }
}

let log = panels::register(|| Connection { socket });
```

- **`describe` says what, never how.** Headings, facts, tables with a row to open, texts, values and buttons; no
  size, no color and no component. Whoever shows it draws it in its own look: the overlay over a window, a page, a
  terminal or a phone, and the component workshop. The plugin depends on `telar` alone.
- **It runs only while its panel is on screen,** a few times a second at most and again after a press, and untracked:
  a signal read in it subscribes nothing. With the inspector closed nothing of it runs.
- **It goes with where it was registered:** a component's panel with the component, one registered outside every
  component with the app. The panel's type is its identity, so the one open stays open across a rebuild, and two of
  a type tell each other apart in `title`.
- **History.** What `register` answers is a `Log`: `log.record(|| Entry::new("Received").with("hello").about(id))`
  writes down what happened, and `log.begin(…)` something that takes a while, until its `finish(tone)`. The last of them are kept
  from the start, so a panel opened late still tells what led there, and `about` ties one to the row of that key.
- **Its words are plain English, written where they are said.** In a catalog they would ship with every app.

A shipping build keeps none of it, and there is no flag to put around it: the feature behind it, `telar`'s `panels`,
is turned on by the devtools and by nothing else. Without it `register` never calls what makes the panel, a `Log` holds
nothing, and what is handed to `record` and `begin` is never called. What a panel has to have put by before it is asked,
such as the page a move left, goes in a `Kept`, which is empty there and never makes its value:

```rust
let left = Kept::new(|| stack.clone());
stack.pop();
left.read(|left| log.record(|| Entry::new("Went back").with(format!("{left:?} → {stack:?}"))));
```

[`telar-navigate`](../plugins/telar-navigate) registers one for each host of pages, which is an example to read
(`plugins/telar-navigate/src/panel.rs`), and `telar` has one for each cache of
[remote data](remote-data.md#seeing-it-while-it-runs), one for the
[shortcuts](keyboard.md#seeing-what-each-key-does-while-the-app-runs) of each surface and one for the
[background tasks](background-work.md#seeing-what-is-running).

## Data from a server

A plugin that reads or writes a server declares its [resources and mutations](remote-data.md) as an application does,
and they live in the application's one cache: a component of the plugin and a page of the application that read one key
share one request. Three things are the plugin's to mind:

- **Names are the whole application's.** What `Keep::named` and `Outbox::named` are given, and the key of a
  `Stored`, begin with the plugin's: `Keep::named("my-plugin.todos", 1)`. Two types under one name stop the
  application.
- **The application says what goes on disk.** `across_runs` and `Outbox` take the `remote-storage` feature, which a
  plugin turns on only for what does nothing without it, and leaves behind a feature of its own otherwise.
- **`resume` belongs in the setup block.** A plugin with an `Outbox` exposes a function the application calls from
  `telar::app!`'s setup, which calls `remote_cache().resume::<…>()` for each of its mutations.

## Something the system keeps for the person

What a plugin has the system keep outside the application's own files, such as an entry in its keyring or in a list it
holds, goes under the id `telar::paths::system_id()` answers. It answers `None` in a test, in a preview and while a page is
written ahead of time, which are to leave nothing behind on the machine they run on, and a plugin then keeps what it has in
`telar::run_memory::<T>()`: one `T` of its own, which starts empty in each test and is still there when a visitor opens
the application again.

```rust
let list: Arc<dyn RecentList> = match telar::paths::system_id() {
    Some(id) => Arc::new(SystemList::of(&id)),
    None => telar::run_memory::<ListInMemory>(),
};
```

## Hot reload: what a plugin must not leave behind

`cargo telar dev` builds the application as a `cdylib` and swaps it on every change. A plugin is linked into
that dylib, so these rules follow from the old copy being unmapped (`dlclose`):

- **Thread-locals must not register destructors.** A thread-local holding something that drops (an `Rc`, a
  `RefCell<HashMap<…>>`) keeps the dylib mapped after it is unloaded, until its thread exits. Declare
  thread-locals with `telar::dropless_thread_local!`, which refuses to compile one whose type has a destructor,
  and wrap what drops in `ManuallyDrop`; the table is leaked at thread exit instead. `telar-theme-core` does this
  for its mode table and its light/dark pair (`crates/ui/theme-core/src/mode.rs`):

  ```rust
  telar::dropless_thread_local! {
      static MODES: ManuallyDrop<RefCell<HashMap<String, ApplyMode>>> =
          ManuallyDrop::new(RefCell::new(HashMap::new()));
  }
  ```

  The same macro is what keeps an Android app from running out of keys: there the standard library takes one of
  the process's 128 or so for every `std::thread_local!` it reaches, and aborts when none is left, while all those
  declared with this macro share one.

  Anything a plugin keeps that must survive a swap is bridged through the hot-reload snapshot, as the active
  theme mode id is, rather than kept in a plugin-owned static.

- **Threads start with `telar::threads::spawn`, not `std::thread::spawn`.** std runs its spawn hooks on the
  thread that spawns, through a thread-local with a destructor, so a dylib spawning with its own std from the
  host's UI thread, which never exits, stays mapped for the rest of the session. `telar::threads::spawn` (and
  `telar::threads::scope`) has the host start the thread with its own std instead, and is `std`'s own spawn in
  a build that is not hot-reloaded. A crate the plugin links that spawns threads itself pins the dylib the same
  way when it does so from the UI thread.

- **A `&Catalog` from a dylib is only valid while the dylib is loaded.** A catalog baked into the application's
  dylib lives in that dylib's data. The installed catalog is safe: the dylib links its own copy of the i18n
  runtime, and every load installs the catalog it carries into that copy before anything in it runs, so the two
  are unmapped together (`crates/i18n/i18n-core/src/installed.rs`). A plugin's own `static CATALOG`, as above, is
  safe because the plugin names it on every `translate_with_override` call rather than storing the reference; do
  not store it in a static of your own.

- **A process-wide install reaches only the image that made it.** A slot such as
  `telar::i18n::set_plural_rules` belongs to the copy of the runtime it is called in, and the dylib has its own,
  so rules a host installs from `main` never reach the dylib's widgets. A plugin that installs something exposes
  a function the application calls from `telar::app!`'s setup block, which runs in the host and again on every
  load of the dylib, as [`telar-i18n`](../plugins/telar-i18n)'s `install()` is. What it installs is a `&'static`
  item of the plugin's own, compiled into the same image as the slot, so the two are unmapped together.

- **A panel needs no cleanup.** It is dropped with what it was registered in before its dylib goes, and what was
  recorded in it is handed on to the panel of the same type the new one registers.

## Checklist

- Depends on `telar` by that name, at the exact version it is released with; documented as such.
- Components re-exported from `lib.rs` with their `Props` types; the crate docs show the `prelude` line.
- A `style` prop run through `amend_surface` on the principal surface, where there is one.
- Colors, radii and spacing from `use_theme_tokens()`, read in a reactive closure; tokens only this plugin
  needs from `use_theme_extension::<K>()`, with `K::default()` as the built-in answers.
- Strings through `translate_with_override` (or `t!` in a library) under the crate name.
- Thread-locals through `telar::dropless_thread_local!`, none with a destructor; no stored `&'static Catalog`.
- Threads started with `telar::threads::spawn`, never `std::thread::spawn`.
- Anything installed process-wide behind a function the application calls from `telar::app!`'s setup block.
- State that is on no screen is told in a panel (`telar::panels::register`), what only it reads held in a `Kept`.
- What a release renames or removes is named by `#[props(former(…))]` and `[telar.former_tags]`.
- For a `.rsx` library: `cargo telar package --check` passes, and `cargo telar publish --dry-run` succeeds.
