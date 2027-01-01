# Telar

[![Release](https://github.com/AdrielGBM/telar/actions/workflows/release.yaml/badge.svg)](https://github.com/AdrielGBM/telar/actions/workflows/release.yaml)
[![crates.io](https://img.shields.io/crates/v/telar.svg)](https://crates.io/crates/telar)
[![docs.rs](https://img.shields.io/docsrs/telar)](https://docs.rs/telar)
[![license](https://img.shields.io/crates/l/telar.svg)](#license)

A modular Rust UI framework with its own template language, reactive signals and a self-contained renderer.

Telar draws every pixel itself — there is no webview and no native widget toolkit underneath. Components are written in `.rsx`, an indentation-based template language that compiles to plain Rust at build time, so what ships is a single binary with no runtime interpreter.

> **Early days.** Telar is at `0.2.7`. The APIs work and are exercised by the apps in this repo, but they will keep moving before `1.0`.

## Find your way

| I want to | Read |
| --- | --- |
| **Begin** | |
| Start a project, or add Telar to one | [Quick start](#quick-start) |
| Learn to write a `.rsx` | [A component](#a-component), [One value grammar](#one-value-grammar), [Components are Rust paths](#components-are-rust-paths), [Classes](#classes), and `cargo telar docs` for every tag and prop |
| Know why a value does not change, or why a part starts over | [When something is built again](docs/when-built-again.md) |
| Choose where it runs: a window, a terminal, a browser, Android | [Targets](docs/targets.md) |
| **Lay out and draw** | |
| Fit a phone and a wide window | [Surface size and breakpoints](docs/surface-size.md) |
| Scroll a page, keep a bar over it or a heading at its edge | [Primary scroll](docs/primary-scroll.md), [Fixed layer](docs/fixed-layer.md), [Sticky positioning](docs/sticky.md) |
| Give it a look of its own, light and dark | [Themes](docs/themes.md), [Fonts](docs/fonts.md) |
| Move things | [Animations](docs/animations.md) |
| Blur, mask or dash | [Backdrop blur](docs/backdrop-blur.md), [Masks](docs/masks.md), [Dashed strokes](docs/dashed-strokes.md) |
| Set text beyond plain words | [Case and underline](docs/text-case-and-underline.md), [Boxes among the words](docs/inline-boxes.md), [Ruby](docs/ruby.md) |
| **Answer a person** | |
| Use ready-made controls | [`telar-components`](plugins/telar-components) |
| Handle keys and shortcuts | [Keyboard](docs/keyboard.md) |
| Drag something from one place to another | [Drag session](docs/drag-session.md) |
| Make it work with a screen reader | [Accessibility](docs/accessibility.md) |
| Follow the system: dark mode, less motion, the day | [System preferences](docs/system-preferences.md) |
| **Go from page to page** | |
| Have several pages, and a back button | [Navigation](docs/navigation.md) |
| Link to a page or out of the app, and open at an address | [Links](docs/links.md), [Location](docs/location.md) |
| Name the window or the tab | [Surface title](docs/surface-title.md) |
| **Bring data in, and keep it** | |
| Show what a server answers, and write back to it | [Remote data](docs/remote-data.md) |
| Run slow work without freezing the screen | [Background work](docs/background-work.md) |
| Wait until the typing stops | [Timing](docs/timing.md) |
| Remember what a person chose | [Preferences a person chose](docs/user-preferences.md) |
| Keep someone signed in | [Keeping someone signed in](docs/secrets.md) |
| **Check it, and ship it** | |
| See a component in each of its states | [Previews](docs/previews.md) |
| Test the whole application | [Testing and driving an application](docs/testing.md) |
| Publish a website, its pages written ahead of time | [Web packaging](docs/web-packaging.md), [Prerendering](docs/prerender.md) |
| Build faster, or smaller | [Build tuning](docs/build-tuning.md) |
| Measure how long a frame takes | [Renderer performance](docs/performance-benchmarking.md) |
| **Extend it** | |
| Write a plugin, or add a panel to the devtools | [Writing a plugin](docs/plugins.md) |

## A component

<!-- rsx file:feature_card.rsx -->
```rsx
[logic]
#[derive(Default)]
pub struct Props {
    pub icon: &'static str,
    pub title: &'static str,
    pub body: &'static str,
}

[view]
box fill:$theme.surface stroke:$theme.border radius:16 width:300 pad:24 gap:10 axis:col
    text "{props.icon}" font_size:32
    text "{props.title}" font_size:18 color:$theme.dark
    text "{props.body}" font_size:14 color:$theme.muted

[preview "Fast"]
feature_card icon:"⚡" title:"Fast" body:"Software and wgpu renderers with dirty tracking."
```

A `.rsx` file has up to four sections: `[logic]` for verbatim Rust (a `pub struct Props` declares the component's props), `[style]` for reusable style classes, `[view]` for the node tree, and `[preview]` blocks that the tooling renders in isolation, with live controls, a `[play]` that drives them and snapshots that guard them ([docs/previews.md](docs/previews.md)).

`[logic]` is Rust at two levels. An item written at its left margin — `use`, `const`, `static`, `fn`, `struct`, `enum`, `impl`, `trait`, `type`, `mod`, `macro_rules!` — is an item of the file's module, so a `[style]` class, a `[preview]`, a `#[cfg(test)] mod tests` and another module can name it. A statement — a `let`, an `effect(…)` — runs in the component each time it is built, where `props` is in scope, and its view reads what the statement binds, through the classes its elements name as much as through their own attributes.

## Quick start

```sh
cargo install cargo-telar
cargo telar new my-app        # --target desktop | tui | web | android
cd my-app
cargo telar dev
```

That is the whole of the setup. `cargo telar new` writes the manifest, the build profiles, a theme, an app root and one `.rsx` component, with **one target already named** — there is nothing to wire up and no feature list to read first.

Already have a directory — a fresh `git init`, a Nix flake, a README you wrote first? `cargo telar init` writes the same files into it in place. It never overwrites anything: a name it would itself write that already exists is a conflict, and it refuses the whole write and lists every one rather than touching any of them (an existing `Cargo.toml` included — merge one by hand, or start from an empty directory instead).

```sh
cargo telar init            # scaffolds the current directory
cargo telar init my-app     # or a path, same as `new`
cargo telar init --target web --renderer dom   # dom (the default) | canvas, browser only
```

To build on a checkout of this repository instead of the released version, pass where it is: `cargo telar new my-app --telar ../telar` (`init` takes it too) writes telar and its plugins as paths into it, and `cargo telar` transpiles the plugins there as the project needs them.

<details>
<summary>What it writes, for adding Telar to a project you already have</summary>

```
my-app/
  Cargo.toml      # one target under [features], the widget catalog, and the build profiles
  telar.toml      # renderer backend, the components .rsx sees, theme, catalogs, the dev window
  src/main.rs     # fn main() { my_app::run(); }
  src/lib.rs      # telar::app!(…) — theme, startup hook, config, root
  src/theme.rs    # the design tokens every component reads
  src/app.rs      # the window's content
  src/home.rsx    # one page
```

`src/lib.rs` is the whole of the wiring:

```rust
telar::app!(
    theme::AppTheme,
    { telar::set_theme(theme::AppTheme::light()); },
    telar::AppConfig::default(),
    app::Root
);
```

and `telar.toml` sits next to `Cargo.toml`:

```toml
[telar]
app_id = "org.example.MyApp"
backend = "auto"
prelude = ["telar_components"]

[telar.dev]
# What a build error or a preview opens in; TELAR_EDITOR overrides it, and this is what runs with neither.
editor = "code --goto {file}:{line}:{column}"

[telar.dev.window]
title = "my-app"
width = 1000
height = 700
```

`app::Root` answers `App::root` with the window's content, and every runner lays it out against the window, so a box sized `Percent(1.0)` or left at its auto size fills it.

</details>

Then:

```sh
cargo telar dev        # run with hot reload
cargo telar preview    # open the component workshop on every [preview], hot-reloaded
cargo telar preview <ID>         # open the workshop on one preview, or move the open one there
cargo telar preview --png out/   # render each one, and each matrix cell, to a PNG instead, with no window
cargo telar test       # build, play, a11y-check and snapshot every preview and matrix cell, headlessly
cargo telar test --update-snapshots   # write the goldens under snapshots/ that are missing or changed
cargo telar check      # type-check, with .rsx errors on the lines you wrote
cargo telar build --format deb   # appimage | deb | dmg | nsis | apk | dir
cargo telar docs       # the language and the components you can call, as text
cargo telar doctor     # check the toolchain
```

### One target, one word

Telar is a set of small crates behind one facade, and a build carries the target it named and nothing else:

| Your app runs in | `default = [...]` |
| --- | --- |
| A desktop window (Linux, macOS, Windows) | `["desktop"]` |
| The terminal it was launched from | `["tui"]` |
| A browser, drawing as a document | `["web-dom"]` |
| A browser, document **and** WebGPU canvas | `["web"]` |
| Android | `["android"]` |
| Nothing — draw commands in, pixels out | `["headless"]` |

Every row is complete on its own: naming it is the whole of the choice, and no row pays for another — a desktop build is mostly wgpu and its shader toolchain, and a terminal build links neither. Switching later is one word in `Cargo.toml`.

How many crates each target compiles, and how that is counted, is in **[docs/targets.md](docs/targets.md)**, along with per-target guides and how to ship two targets from one codebase.

### One value grammar

An attribute is `key` — a flag that asserts itself — or `key:<rust expression>`, read to the next space at
delimiter depth 0. **Every value is Rust**, evaluated in the generated scope, so a call, a path, a method
chain, a macro or a closure is itself and rustc judges it against the line you wrote:

<!-- rsx
[logic]
mod space {
    pub fn lg() -> f32 {
        24.0
    }
}
#[derive(Clone, Copy)]
struct Draft;
impl Draft {
    fn save(self) {}
}
let draft = Draft;
let name = "Ada";
-->
```rsx
col gap:8 pad:(space::lg() * 2.0) align:center fill:$theme.surface
    button label:"Save" on_press:(|_| draft.save())
    text "Hola {name}" font_size:14
```

A quoted value is text, as a `text`'s content is: `{expr}` interpolates and `{{`/`}}` is a brace, whether it is the
content, an `a11y_label:` or a component's prop (`button label:"Open {name}"`). What is between the braces is Rust as it
is written anywhere else, quotes and braces of its own included, on one line: `text "{names.join(", ")}"`,
`text "{t!("greeting")}"`. Outside them a quote is `\"` and a break `\n`, as in any string. A closure that formats it
borrows what it reads, and copies in a `[logic]` binding — or the field of `props` it reads — that another part of the
view still needs, so `text "{props.detail}"` and `text "{project()}"` need no re-binding first. What an `if let` or a
`match` arm binds is copied into the closures under it, so `if let Some(place) = &location` can be read by a `text`
below.

A loop over a reading (`$todos`) or with a `key` keeps each row while its item is there, and an `if let` or a `match`
that reads a signal keeps its branch while the same pattern goes on matching. What their patterns bind are readings
too, so the row or the branch follows the value it shows without being built again:

<!-- rsx
[logic]
#[derive(Clone, PartialEq)]
struct Todo {
    id: u32,
    label: String,
    done: bool,
}
let todos = signal(Vec::<Todo>::new());
let draft = signal(None::<String>);
-->
```rsx
for todo in $todos key todo.id
    text "{$todo.label}" strikethrough:$todo.done
if let Some(note) = $draft
    text "{$note}"
```

The `key` and an arm's guard are worked out on the value itself, so they name it bare. A handler, a `let` or a plain
prop that wants the value as it is once takes it with `todo.peek()`.

Parenthesize an expression that holds a space — `(a + b)` *is* an expression, so nothing new is invented.
Four sugars survive, because each is a token shape rather than a second language:

| written | means |
| --- | --- |
| `50%` | `SizeDimension::Percent(0.5)` |
| `50sw` `50sh` `50smin` `50smax` | a fraction of the surface: `SizeDimension::SurfaceWidth(0.5)` and its siblings — see [docs/surface-size.md](docs/surface-size.md) |
| `#3d78fa` | `Color::rgba(…)` |
| `$sig` | `sig.get()` — a read of anything reactive, including the `theme` handle the view binds |

`key(…)` is reserved for the handful of **directives** that have a grammar of their own and are not Rust at
all: `transition(fill 250ms ease_out)` is a clause list, `hover_style(fill:$theme.accent)` a nested
attribute list. The spelling says which world you are in.

A long header continues on the lines below it. A line indented deeper than its element that opens with an
attribute — `key:value` or a directive `key(…)` — carries on that element's attributes; a child always opens with a
tag, `children`, a keyword, `//` or a string, so the two never meet. Any deeper indent will do, and the formatter
sets continuation lines two levels in, apart from the children at one. A bare flag reads as a tag at the start of a
line, so it goes after an attribute (`align:center wide`):

<!-- rsx
[logic]
pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(some, default)]
    pub on_toggle: Option<Handler<fn(bool)>>,
}
fn gap_of(size: ControlSize) -> f32 {
    match size {
        ControlSize::Small => 6.0,
        _ => 8.0,
    }
}
fn flip(selected: RwSignal<bool>, on_toggle: Option<&Handler<fn(bool)>>) {
    selected.set(!selected.peek());
    if let Some(on_toggle) = on_toggle {
        on_toggle.run(selected.peek());
    }
}
let on_toggle = props.on_toggle.clone();
let selected = signal(false);
let size = ControlSize::Regular;
-->
```rsx
row role:button toggled:$selected
        on_press:(move |_| flip(selected, on_toggle.as_ref()))
        align:center gap:(gap_of(size))
    icon name:"lucide:check"
    text "{$props.label}"
```

**Reactivity is reading, not marking.** What a view follows is what it read when it ran, not where a `$` was
written. A layout value that can change is re-resolved whenever what it reads changes — `pad:$theme.gutter` follows
a theme switch, and so does `pad:gutter()`. One that cannot — a literal, or arithmetic on constants spelled as
constants are, `gap:(GRID * 2.0)` — costs nothing to keep. An `if`, `match` or `for` whose condition read nothing is
built once, and one whose condition read state is rebuilt as that state changes: `if link.leaves()` as much as
`if $leaves`. A component's prop is handed a worked-out value as the closure working it out, and the prop's type
decides: a `Reactive<T>` prop follows what the value read, any other takes it once, and a plain prop handed a value
that read state is refused as the component is built rather than frozen in silence. On a built-in tag every value
follows, a picture's `width:$side` as a box's, but the few that decide what is built, as a box's `role:` does: a
`$` in one is refused with what to write. The `$` reads and does nothing else:
`$count` is `count.get()`, and a signal handed on or written to is named bare, `selected:agree`, `on_press:(|_| count.set(0))`;
a handler's `$count += 1` writes the signal it reads.
A component's callback prop is a `Handler`, and a closure written on it takes its argument types from it,
`on_toggle:(|on| count.set(u32::from(on)))`; a name hands on whatever it holds, a closure, a `Handler` or the
component's own optional callback, `on_toggle:props.on_toggle`, which leaves the callee's unset while it is unset.
An attribute handed an `Option` declares its value for `Some` and nothing for `None`, so what the tree around declared
stands: `font_weight:(if $current { Some($theme.font_weight_strong) } else { None })` is strong only while current.

**A box can take its paint from one value.** `look:(value)` on a `row`, `col`, `grid` or `box` hands it a value
implementing `telar::Look`, whose methods take the ink of the text around the box and give its fill, its frame, the ink
of what it holds and its fill hovered and pressed. It is those attributes written out, each read in `$text.ink` and
followed as that ink, the theme or anything the look reads changes: `fill`, `stroke` drawn at the `stroke_width` the
box declares, `color`, and on a box that answers the pointer anyway (a press, a destination, a control's role, a
state style of its own) the fill of its `hover_style` and `active_style`, so a look never makes a box a pointer
target. What the box writes itself wins part by part, as it wins over a class, and the look wins over the box's
classes: `row look:look fill:transparent` keeps the look's frame and ink, and `hover_style(radius:4)` takes the look's
hovered fill where `hover_style(fill:x)` keeps its own.

### Components are Rust paths

A `.rsx` file is a module, and its component is the `pub fn` named after the file. Because it is a Rust module, the name has to be an identifier (letters, digits and `_`, no hyphen, no leading digit, no keyword): `my-card.rsx` is a build error naming `my_card.rsx`, never mapped for you. Import what you call:

```rsx
[logic]
use crate::ui::panel::{panel, PanelProps};

[view]
panel pad:20
    text "inside" font_size:14
```

Every `.rsx` already sees `telar`'s items and your crate root's. Components that ship in a crate of their own are made visible the same way by naming that crate once, in `telar.toml`:

```toml
[telar]
prelude = ["telar-components"]   # a package name, or a path inside one: "my_plugin::prelude"
```

Each entry is glob-imported after `telar`'s glob and before your crate's, so it has to be a dependency of the package. An explicit `use` in `[logic]` shadows every glob, which is how one file picks a name two crates both export. A workspace `telar.toml` can declare the list for every package; a package that sets its own, `[]` included, replaces it.

A directory is a module too, and `mod.rsx` is that module's file — `mod.rs` in the other language. Its `[logic]` is Rust at module level, which is where a `//!` and a `#![…]` belong; it takes no `[view]`, because a module is not callable. Give a directory one and telar declares it and everything under it, so nothing in it has to be placed by hand:

```
src/media/
  mod.rsx         # the module: docs, attributes, and Rust items
  mod.rs          # optional, and kept as it is: included into the same module
  media.rsx       # crate::media::media
  state.rs        # crate::media::state
```

Without a `mod.rsx`, a directory that holds both `.rsx` files and a hand-written `mod.rs` places them from that file with a `telar::rsx_modules!();` of its own — only a module's own file can add items to it.

A module written as `keymap.rs` beside `keymap/` cannot place the `.rsx` in `keymap/`: the macro reaches its declarations through an `include!` resolved beside the file that invokes it, which for `keymap.rs` is its parent's directory, and a proc macro cannot tell which file it was written in under rust-analyzer. The build names every such `.rsx` instead of leaving it out; move `keymap.rs` to `keymap/mod.rs`, or give the directory a `mod.rsx`.

`apps/sandbox` in this repo is the reference app and covers most of the surface.

### Classes

A `[style]` class is a name for a group of attributes, and naming it on an element is writing them there. Its values
are read in the component, where the element's own are: a class reads the `[logic]` statements' bindings and `props`,
follows the state it reads the same way, and gives an element only attributes its tag takes. Each property is a
`key: value` line, the value running to the end of it, so a directive takes the colon there too
(`hover_style: fill:$theme.surface_alt`); a state style keeps the base paint it does not name, as it does inline. A key
the element writes itself wins over its classes, and of two classes giving one key the later wins:

<!-- rsx
[logic]
pub struct Props {
    pub label: &'static str,
    #[props(default)]
    pub size: ControlSize,
}
fn gap_of(size: ControlSize) -> f32 {
    match size {
        ControlSize::Small => 6.0,
        _ => 8.0,
    }
}
-->
```rsx
[logic]
let size = props.size;
let selected = signal(false);

[style]
@chip
    pad_x: (gap_of(size))
    radius: full
    fill: (if $selected { $theme.accent } else { $theme.surface })
    hover_style: fill:$theme.surface_alt

[view]
row @chip align:center pad_x:0
    text "{props.label}"
```

On a component call an attribute is a prop, so a class there is no attribute: it amends the surface the component
paints ([docs/plugins.md](docs/plugins.md#class-and-surfacestyle)).

A class is the file's own until it says otherwise. `pub @name` shares it, and a `use` in another file's `[style]`
brings it in by its module path, Rust's own spelling with class names where Rust has items:

```rsx
[style]
pub @mono
    font_family: telar_devtools::use_workbench_tokens().mono_family
    font_size: telar_devtools::use_workbench_tokens().mono_size
```

<!-- rsx
[logic]
let seq = 1;
-->
```rsx
[style]
use crate::styles::{mono, line as rule};
use super::cards::*;

[view]
row @rule align:center
    text @mono "{seq}"
```

A `.rsx` with classes and no `[view]` — `src/styles.rsx` above — is a module of them rather than a component, and a
directory's `mod.rsx` may hold the classes its modules share. Any other `.rsx` with no `[view]` is a build error: a
component needs one, and a file of previews alone is named `<name>.preview.rsx`. A class's values are Rust read where it is used,
the way a `macro_rules!` macro's paths are: a shared class names what it reads by a path any file can reach, or each
file that uses it imports that name. What only its own component binds no other file can reach, so a `pub @name`
reading a `[logic]` statement's binding, `props` or a view `let` is an error on the class, and so is importing it. A
class no `[style]` declares or imports is an error on the element naming it, and so is an import of a module that is
not there, of a class it does not declare, or of one it keeps private.

## What's in the box

Everything here is either always present or one word away. Nothing is bundled.

- **Reactive signals** — a fine-grained graph of signals, memos and effects; no virtual DOM, no diffing. What stays and what is built afresh as they change → [docs/when-built-again.md](docs/when-built-again.md)
- **Background work** — `spawn_task` and `spawn_stream` run work on a thread and hand what it returns to a callback on the UI thread, which writes signals directly; `spawn_future` polls a future there, written with `run_on_worker`, `answer` and `wait`. Each goes with the component that started it, unless it is started for another or for none; `run_after` calls back once a delay has passed. → [docs/background-work.md](docs/background-work.md)
- **Remote data** — a type says what it fetches and for how long to believe it, and `remote` reads it: components that want the same share one request, which is retried, repeated as it ages and given up on once nobody reads it. A write is a type too, run with `mutation`: it says what it changed, outlives its page and waits for a network. Either may outlive the application too, shown and sent the next time it runs. → [docs/remote-data.md](docs/remote-data.md)
- **Timing** — `Pace::debounce` and `Pace::throttle` run few of many calls, able to run or forget what still waits, now or as the component goes; `delayed` is a signal that follows a value once it has held. → [docs/timing.md](docs/timing.md)
- **What the system says of the app** — `use_app_attention()` tells whether anybody looks at it, `remote::use_connection()` whether there is a network, and `on_leaving` runs what has to be written before the app may not run again, on every target. → [docs/targets.md](docs/targets.md#what-each-target-says-of-the-app)
- **Flexbox and grid layout** on top of Taffy, with reactive writing direction (LTR/RTL), lengths relative to the surface, and width breakpoints that re-resolve only across a threshold. → [docs/surface-size.md](docs/surface-size.md)
- **Sticky positioning** — `sticky inset_top:0` holds a box at a scroll viewport's edge inside its parent, placed by Telar on every target and by native `position: sticky` on web-dom. `sticky:$on` and `clip:$on` switch it, or a clip, by state without a rebuild. → [docs/sticky.md](docs/sticky.md)
- **Primary scroll** — a root `ScrollPage` is the page's own scroll: the document's scroll on web-dom, a drawn scroll area elsewhere, readable and movable by platform code. `use_primary_scroll()` reads it reactively from anywhere, and `use_page_anchor_at(line)` the anchor under a line of its view. Its arrival margin, taken from the bars of the layers fixed over it or declared, keeps an anchor followed or a control focused clear of them (`scroll-padding` on web-dom). → [docs/primary-scroll.md](docs/primary-scroll.md)
- **Fixed layer** — `layer` stands boxes against the surface over the page: out of its flow and its scroll, drawn over its sticky boxes and under every overlay, taking the pointer only over its own boxes and keeping its place in the Tab order. `position: fixed` in place on web-dom, a layout root of its own elsewhere. → [docs/fixed-layer.md](docs/fixed-layer.md)
- **Drag session** — a value of the app's own type carried by the pointer from an item of one widget to an area of another: dropped between items or onto one, as the app's accepts allow, with the scroll area under the pointer scrolling near its edges, an item held over told so after a delay, and Escape putting everything back. `ReorderGroup` and the tree view's `TreeDrag` are built on it. → [docs/drag-session.md](docs/drag-session.md)
- **Motion** — tweens and springs driven by one frame ticker, with colors interpolated in Oklch.
- **Theming** — theme tokens plus light/dark mode, reduced motion and high contrast that can follow the OS, and the user's preferred locales, read the same way on every target. → [docs/system-preferences.md](docs/system-preferences.md)
- **Keyboard** — each focusable control declares the keys it keeps, so a browser build shares Tab and scrolling with the host page instead of fighting it for them. → [docs/keyboard.md](docs/keyboard.md)
- **Internationalization** — translation catalogs baked at build time; `t!` validates keys and arguments at compile time. A locale is a `LocaleTag`, a BCP 47 tag read once into its canonical casing wherever it enters (a catalog file name, `telar.toml`, an address, the platform), so `en_us`, `EN-US` and `en-US` are one locale everywhere and a tag that does not parse is an error where it is read; `locale_tag!("es-CL")` checks one written in source at compile time. Full CLDR plural rules and locale-aware number and date formatting are in the plugin [`telar-i18n`](plugins/telar-i18n).
- **Two renderers** — a CPU rasterizer on `tiny-skia` and a GPU one on `wgpu`, behind the same drawing vocabulary. `desktop` and `android` bring both, and `backend = "auto"` picks per machine.
- **A widget catalog** — buttons, fields, selects, menus, dialogs, tabs, sliders, and the rest — in the plugin [`telar-components`](plugins/telar-components): add it and list it as a `prelude` in `telar.toml`. → [docs/targets.md](docs/targets.md#the-rest-of-the-features)
- **Navigation** — a reactive page stack with animated transitions, or one stack per tab, that follows the app's address, which `#[derive(Route)]` writes and reads for an enum of its pages — in the plugin [`telar-navigate`](plugins/telar-navigate): add it and list it as a `prelude` in `telar.toml`. A tab can wrap its pages in UI of the app's own that lives as long as the tab. → [docs/navigation.md](docs/navigation.md), [docs/targets.md](docs/targets.md#the-rest-of-the-features)
- **Location** — one address per app on every target: browser history with scroll restoration, `--location` deep links remembered between runs, Android `ACTION_VIEW` and the back button. → [docs/location.md](docs/location.md)
- **Surface title** — the window, tab, recents label or terminal title is derived from the app's title, the current route's title and the locale, and follows all three. → [docs/surface-title.md](docs/surface-title.md)
- **Links** — `to:` makes a box a link to a route, an anchor on the page or a URI outside the app: a real `<a href>` on web-dom, `open_uri` through the system everywhere else, OSC 8 in a terminal. `current:` marks the current one (`aria-current`). → [docs/links.md](docs/links.md)
- **Dashed strokes** — `stroke_dash:"1 4"` on a `path`, or `Stroke::with_dash` in a `canvas`, dashes an outline on every renderer: SVG `stroke-dasharray` on web-dom, `tiny-skia`'s own dashing on the CPU, dashes cut before tessellation on the GPU, dashed line characters in a terminal. → [docs/dashed-strokes.md](docs/dashed-strokes.md)
- **Images and SVG** — baked into the binary at build time out of `src:"…"`, with no parser in the binary. → `svg`
- **Icons** — `icon name:"mdi:home"`, or `name:"home"` with a default set, draws an [Iconify](https://iconify.design) icon: a monochrome one in the color of the text around it, a palette one in its own colors. Icons are baked at build time from Iconify sets on disk, your own SVGs or a provider you name, with each set's license recorded in a notice — in the plugin [`telar-icons`](plugins/telar-icons).
- **Translation catalogs** baked the same way, with `t!` validating keys and arguments at compile time.

Both are baked by the CLI, and so is the `.rsx` itself: build through `cargo telar check`/`dev`/`build`/`test`, or run `cargo telar transpile` first. A plain `cargo build` fails with a message naming that command rather than compiling something stale, which is what keeps the decoders, the parser and the code generator out of every project's own build. A project that will not install the CLI produces the artifact itself from a `build.rs`, which is one call into `telar-transpiler` and gets real `cargo:rerun-if-changed` out of it.
- **Assets that arrive later**, behind a transport-agnostic reactive seam: a state that goes from `Loading` to `Ready` or `Failed`, with the transport, the store of bytes and the decoder each yours to choose. → `async-assets`, `remote-storage` ([docs/remote-data.md](docs/remote-data.md))
- **Decoders and transports for that seam** — SVG, bitmaps, translation catalogs, over HTTP or from a directory — in the companion crate [`telar-dynamic`](plugins/telar-dynamic), one feature each. Yours plugs in the same way.
- **Hot reload** in `cargo telar dev`, and an in-app devtools overlay for inspecting the live component tree and what [panels](docs/plugins.md#a-panel-in-the-devtools) say of the state behind it, on the desktop, a page, a terminal and Android — the plugin [`telar-devtools`](plugins/telar-devtools), an optional dependency `cargo telar new` declares and `cargo telar dev` turns on — or one of your own, through the same seam. *(the CLI sets this one)*
- **Previews and a component workshop**: write a component in a state once, as a `[preview]` in `.rsx` or `preview!` in Rust, and see it in the workshop with live controls, across themes, languages and sizes, play it, check it for accessibility, and snapshot it. → `cargo telar preview`, `cargo telar test` ([docs/previews.md](docs/previews.md))
- **Tests over the whole application**: a visitor starts it with no window, finds each control by its role and name, clicks and types as a person would, and saves pictures of what is on screen. → `telar::testing::Visitor` ([docs/testing.md](docs/testing.md))
- **Packaging** to native installers per platform, plus Android APKs. → `cargo telar build --format …` For the browser, a static site from a page template with content-hashed assets, an `asset-manifest.json` and a verbatim `web/public/` → `cargo telar build --target web`, configured under `[telar.web]` ([docs/web-packaging.md](docs/web-packaging.md)). With `--prerender`, every page and locale written ahead of time, readable before the module loads in the color scheme and at the width of whoever opens it, and naming each element for the client that takes it over → [docs/prerender.md](docs/prerender.md). Each page carries its description, canonical, alternate-language and link-preview tags, derived from `[telar.web]`, the catalogs and the routes, with a `sitemap.xml`, a root that negotiates the reader's locale, and host profiles (`static`, `cloudflare-pages`, `cloudflare-workers`) for the files a host reads beside the site.

The complete list, with what each feature pulls in and why, is on **[docs.rs](https://docs.rs/telar#feature-flags)**.

## Editor support

The VS Code extension provides syntax highlighting, snippets, diagnostics, completion and component preview, backed by the `telar-analyzer` language server. A component's attribute keys are completed from its props struct — names, types and doc comments — through an embedded rust-analyzer, and a diagnostic about a value lands on the `.rsx` line and column you wrote it on. The extension bundles a prebuilt server binary, so no extra install step is needed.

## Build tuning

`cargo telar new` writes profiles that keep dev builds fast and release builds small. Adding Telar to an existing workspace, wanting a faster linker, or wanting to know why **`panic = "abort"` must stay off `[profile.dev]`/`[profile.release]` but is fine in `[profile.web]`**: see **[docs/build-tuning.md](docs/build-tuning.md)**.

## Crates

You depend on one:

```toml
[dependencies]
telar = "0.2.7"
```

Everything behind it — the reactive graph, the layout engine, the renderers, the platform backends, the `.rsx` pipeline — is a separate `telar-*` crate. They are published because Cargo requires every dependency of a published crate to be published too, not because an application names them; the split is what lets a terminal build skip a GPU renderer. Reach for one directly only if you are writing a frontend or a tool against Telar's internals.

Two exceptions. [`cargo-telar`](crates/tools/cargo-telar) is a binary you install rather than a dependency. [`telar-embed`](crates/embed/telar-embed) is for hosting a separately-compiled Telar UI inside your own — or for being one. The rest is opt-in, and it is a plugin.

### Plugins

`telar` is the mechanism: traits, protocols and registries. The batteries an application may want are plugins, crates you add to your own `Cargo.toml` beside the facade, which carries none of them:

| Plugin | What it adds |
| --- | --- |
| [`telar-components`](plugins/telar-components) | The widget catalog, every widget in every build. Its marks are icons baked with it. No default features; `pictures` draws the thumbnail of an attached picture |
| [`telar-navigate`](plugins/telar-navigate) | The page stack: `Navigator`, the host that animates between pages, per-tab stacks |
| [`telar-markdown`](plugins/telar-markdown) | Markdown drawn in the catalog's look, whole or as it arrives: `markdown`; and read into blocks an application can walk: `MarkdownDocument` |
| [`telar-grammars`](plugins/telar-grammars) | Languages for `code_view` and the code of a `markdown` to color: `common`, `all`, or one at a time, linked only where they are named |
| [`telar-watch`](plugins/telar-watch) | Filesystem watching delivered on the UI thread: `watch_path` |
| [`telar-secrets`](plugins/telar-secrets) | A token or a password kept where the system keeps them, off the UI thread: `Secret`. Not for a browser |
| [`telar-dynamic`](plugins/telar-dynamic) | Decoders and transports for assets that arrive at run time, one feature each |
| [`telar-icons`](plugins/telar-icons) | The `icon` tag for Iconify `set:name` ids, baked from local sets, your own SVGs or a provider you name, with each set's license recorded; feature `runtime` resolves ids as the app runs |
| [`telar-i18n`](plugins/telar-i18n) | CLDR plural rules for catalogs, and number and date formatting in the active locale, from ICU4X |
| [`telar-expression`](plugins/telar-expression) | A typed, pure expression language bound to signals |
| [`telar-devtools`](plugins/telar-devtools) | The dev overlay: FPS counter, node and accessibility inspector, the state plugins and the app tell in panels, build-error banner — an optional dependency `cargo telar dev` turns on, so no shipping build compiles it |
| [`telar-workshop`](plugins/telar-workshop) | The component workshop `cargo telar preview` opens: a sidebar of every preview, a canvas of its own for each, live controls, a matrix view and the panels that review a play and a snapshot — an optional dependency `cargo telar preview` turns on, so no shipping build compiles it |

**The layout rule.** `plugins/` holds every crate built on top of the facade, including what the tooling adds on its own, such as the devtools overlay `cargo telar dev` turns on and the workshop `cargo telar preview` opens. `crates/` holds `telar`, the kernel crates behind it and host-side tooling (`crates/tools/`); a crate a `telar` feature pulls in and compiles into the target is core, even when it is opt-in. Nothing under `crates/` depends on `plugins/`, which `.github/scripts/check-layering.sh` enforces in CI.

**Adding one.** Add the crate, name the features whose dependencies you want, and, for a plugin that ships `.rsx` tags, list it in `telar.toml` so every `.rsx` file sees them without a `use`:

```sh
cargo add telar-components --features pictures
cargo add telar-navigate
```

```toml
# telar.toml
[telar]
prelude = ["telar_components", "telar_navigate"]
```

Keep every plugin on the same version as `telar`: two copies of the kernel resolve to incompatible types. A tag missing from every `prelude`, an unknown crate and a name two entries both export are each reported on the `telar.toml` or `.rsx` line that caused them.

**Writing one.** A plugin is a Rust crate that depends on `telar` and follows the component protocol, or a `[telar] library` written in `.rsx` and published with `cargo telar package` and `cargo telar publish`. Both are covered in **[docs/plugins.md](docs/plugins.md)**.

<details>
<summary><b>The crates behind the facade</b></summary>

| Crate | Purpose |
| --- | --- |
| [`telar-reactive-core`](crates/reactive/reactive-core) | Signals, memos, effects, batching |
| [`telar-geometry-core`](crates/geometry/geometry-core) | Points, rects, transforms, border radii, Oklch color |
| [`telar-layout-core`](crates/layout/layout-core) · [`telar-layout-reactive`](crates/layout/layout-reactive) | Flexbox/grid engine and its reactive context |
| [`telar-motion-core`](crates/motion/motion-core) | Tweens, springs, the frame ticker |
| [`telar-theme-core`](crates/ui/theme-core) | Theme tokens, light/dark mode |
| [`telar-semantics-core`](crates/semantics/semantics-core) | What a thing in an interface *is*, for screen readers, documents and terminals |
| [`telar-ui-core`](crates/ui/ui-core) · [`telar-ui-tree`](crates/ui/ui-tree) | Widget kernel, component tree |
| [`telar-renderer-core`](crates/renderer/renderer-core) | Draw commands, culling, dirty tracking |
| [`telar-renderer-software`](crates/renderer/renderer-software) · [`telar-renderer-hardware`](crates/renderer/renderer-hardware) | CPU and wgpu backends |
| [`telar-renderer-tui`](crates/renderer/renderer-tui) · [`telar-renderer-dom`](crates/renderer/renderer-dom) · [`telar-renderer-web`](crates/renderer/renderer-web) | Terminal cells, browser elements, browser canvas |
| [`telar-renderer-text`](crates/renderer/renderer-text) · [`telar-renderer-assets`](crates/renderer/renderer-assets) | Text shaping and glyph atlas; SVG parsing and build-time asset baking |
| [`telar-embed`](crates/embed/telar-embed) | Embedding a separately-compiled UI, or being one — a crate an application depends on directly |
| [`telar-renderer-cache`](crates/renderer/renderer-cache) · [`telar-renderer-record`](crates/renderer/renderer-record) | The shared byte-budgeted cache; a backend that records instead of drawing |
| [`telar-wire-core`](crates/wire/wire-core) | The byte spelling of what crosses between a host and a guest library |
| [`telar-platform-core`](crates/platform/platform-core) and `telar-platform-{winit,desktop,android,tui,web,headless}` | Window/event abstraction and its backends |
| [`telar-preferences-core`](crates/preferences/preferences-core) | The user's system preferences as reactive state, which theme, motion and plugins follow |
| [`telar-parser`](crates/tools/telar-parser) · [`telar-transpiler`](crates/tools/telar-transpiler) · [`telar-macros`](crates/tools/telar-macros) | The `.rsx` pipeline |
| [`telar-project`](crates/tools/telar-project) | What a project *is*: `telar.toml`, source discovery, output paths, and the build artifacts a transpile leaves behind |
| [`telar-protocol`](crates/tools/telar-protocol) | What `cargo telar` and the application it starts say to each other: environment variables, hot-reload lines, page names, prerender requests |
| [`telar-i18n-core`](crates/i18n/i18n-core) · [`telar-services-core`](crates/services/services-core) | i18n runtime, platform paths and DI |
| [`telar-preview-harness`](crates/preview/preview-harness) | Testing previews: playing and checking each, comparing it with its snapshots, and the report of the run; only the `preview*` features bring it |
| [`telar-reactive-local`](crates/reactive/reactive-local) | Per-surface thread-local slots, split out so `platform-core` need not link the reactive runtime |
| [`telar-icons-core`](crates/icons/icons-core) | Iconify ids, sets, sources and license policy, shared by `telar-icons` and the baker |
| [`telar-fs-atomic`](crates/fs/fs-atomic) | Replacing a file's contents all at once, shared by the runtime, the renderers and the tools |

The plugins are in the table above; `plugins/telar-rsx-fixture` is an unpublished test fixture, a `[telar] library` the test suite packages, unpacks read-only and compiles as a dependency.

`telar-analyzer` and `telar-diagnostics` live in this repo but are distributed through GitHub Releases and the VS Code extension rather than crates.io.

</details>

## Minimum supported Rust version

Rust **1.95**. Bumping it is a minor-version change.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
