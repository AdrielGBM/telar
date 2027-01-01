# Targets

Telar draws every pixel itself, so "which target" is a real question: a terminal build has no GPU to talk
to, a browser build has no font directory, and a desktop build has both. The answer is one word.

## One word, one target

Each target feature is complete on its own. There is no second flag to remember, no renderer to wire up,
and no row below that pays for another:

| Your app runs in | `default = [...]` | Crates compiled |
| --- | --- | --- |
| A desktop window (Linux, macOS, Windows) | `["desktop"]` | 436 |
| The terminal it was launched from | `["tui"]` | 159 |
| A browser, drawing as a document | `["web-dom"]` | 122 |
| A browser, document **and** WebGPU canvas | `["web"]` | 262 |
| Android | `["android"]` | 363 |
| Nothing — draw commands in, pixels out | `["headless"]` | 210 |

Counted with `cargo tree -p telar --no-default-features --features "<target>" -e normal --target all --prefix none`,
so every platform's dependencies are in the figure at once. The figure is the number of distinct lines of that
output, with the `(*)` repeat marks removed: `| sed 's/ (\*)$//' | sort -u | wc -l`. The spread is the point: a desktop build is
mostly wgpu and its shader toolchain, and a terminal build links neither.

`cargo telar new --target <name>` writes the manifest for you (`cargo telar init --target <name>` does the
same into a directory that already exists, refusing only the specific files it would otherwise overwrite).
Switching later is one word in `Cargo.toml`,
or `--target` on the command line for a one-off — which builds *that* target and no other: when the package
declares a feature by that name, the command turns its `default` off and names this one instead, so
`--target tui` on a project whose default is a window compiles the terminal graph alone. Everything else in
`default` comes back with it; only the other frontends are left behind.

Without `--target`, `dev`, `preview`, `build` and `check` build the one `default` names, through the package's own feature
or through `telar/<target>`:

| `default` names | What is built |
| --- | --- |
| One target (`web` and `web-dom` are both the browser) | That one |
| Several, `desktop` among them | Desktop, as a binary carrying a window and another frontend opens the window |
| Several without `desktop` | Nothing: the command asks for `--target` |
| None | Desktop |

`cargo telar test`, `preview --list` and `preview --png` render on the host whatever it names. A `build --format` that
the named target cannot be packaged as picks the one that can: `apk` builds for Android, and a native installer in a
browser or Android project builds for desktop.

## Desktop

```toml
[features]
default = ["desktop"]
desktop = ["telar/desktop"]
```

```sh
cargo telar dev
cargo telar build --format appimage   # deb | dmg | nsis | dir
```

The app is packaged under one id, in reverse domain notation, and its windows carry it:

```toml
# telar.toml
[telar]
app_id = "org.example.Notes"
```

It is the application id of the app's windows on Wayland and their class on X11 and Windows, the name of the
`.desktop` file in a `.deb` or an AppImage, the bundle id on macOS and the key a Windows installer lists the app
under, which is what lets a desktop show the app's icon and group its windows. Without one the app goes by
`com.example.<name>`, and a build that packages it says so: choose the id before anyone installs the app, since a
different one later is another app to the system. It is never inherited from a workspace's `telar.toml`.

Two systems take less than the others: an APK's id has no `-` and a macOS bundle's has no `_`, and a build for
either stops before compiling when the id does.

`telar::app!` compiles the id into the app. An entry point written by hand passes it to its runner, as the
`AppIdentity` that `telar::identity!()` reads from the package's `telar.toml`:

```rust
fn main() {
    telar::run_multi_window_app(telar::AppConfig::default(), app::Root, telar::identity!());
}
```

A setup of its own, such as a theme or a preference it reads, goes after two calls that `app!` makes by itself: one puts
the clock at today and the other the app's directories and [preferences](user-preferences.md) in place.

```rust
fn main() {
    let identity = telar::identity!();
    telar::backend::start_clock();
    telar::backend::install_application(&identity, telar::backend::frontend_paths());
    telar::keep_rebound_keys("notes.keys");
    telar::run_multi_window_app(telar::AppConfig::default(), app::Root, identity);
}
```

`AppIdentity::new` names an application other than the package. A window can belong to another one too, with
`WindowConfig::app_id`; the installers know nothing of either.

Each format ships the license notice of the icons the build baked, `ICONS-LICENSES.txt`, where it keeps
third-party notices: beside the executable, in `/usr/share/doc/<name>/`, in the bundle's `Contents/Resources/` or
in the install directory (see [`telar-icons`](../plugins/telar-icons#licenses)).

A native window through winit, drawn by the GPU where there is one and the CPU where there is not.
`backend = "auto"` in `telar.toml` is what picks between them at startup; `"hardware"` or `"software"`
forces one. Both renderers are compiled in, because which machine the binary lands on is not known at build
time — an app that ships to a known fleet can drop one:

```toml
telar = { version = "0.1", default-features = false, features = ["desktop-bare", "software"] }
```

Reads the OS theme, reduced motion, high contrast, text scale and locales through winit and the platform's own
APIs (see [docs/system-preferences.md](system-preferences.md)), and its surface size from winit's `Resized`
(see [docs/surface-size.md](surface-size.md)).

## Terminal

```toml
[features]
default = ["tui"]
tui = ["telar/tui"]
```

```sh
cargo telar dev --target tui
```

The same components, laid out in whole cells and drawn with box characters and color. No window, no GPU
and no glyph shaper — a terminal has its own font and Telar does not get a say in it, which is most of why
this build is much smaller than a desktop one.

Boxes, fills, strokes and text render; anything that needs subpixel geometry (gradients, shadows, arbitrary
paths, images) is approximated or dropped, because a cell is the smallest thing a terminal can color — a
picture comes back as half blocks, two colors to a cell.

Rows are what a terminal is short of, so every control is one row whatever its size, its frame drawn at its sides alone:
`│ Save │`, `│ Ana │`. A control of several lines, such as a multi-line field, is as many rows as its lines, with the same two
sides; a place that holds others (a card, a dialog, a drawer, a popover, a menu's panel) keeps its whole frame. Rows of a
list, a tree, a menu and a table stand against each other. On that one row an outlined control has its sides, a filled one
its color and a ghost one its words alone; the keyboard's ring is the same two sides in a heavier line, `┃ Save ┃`; an
invalid control's sides are in the danger tone and a disabled one's muted; and the line under the chosen tab is an underline.

It is the step of the surface that decides, not the component: a box whose `height` or `min_height` is a single row is
framed at its sides, and any other with a `stroke` takes a row above and below for it. An application's own control gets the
same by standing at `min_height:(metrics::control_height(size))`, and an icon's square takes `metrics::control_width(size)`
across, since a column is not a row. A stroke on some edges alone (`stroke_width_bottom`) takes room on those. A
scroll area one row tall, as a bar of tabs is, scrolls with no bar of its own, which would stand over what it holds.

Reads `COLORFGBG` for color scheme and the environment for locales, like Linux desktop; reduced motion and
high contrast are unknown here, a terminal keeps those to itself, and text is unscaled (see
[docs/system-preferences.md](system-preferences.md)). Its surface size is the terminal's columns and rows,
snapped to whole cells (see [docs/surface-size.md](surface-size.md)).

Under `cargo telar dev` the devtools overlay is drawn in cells too: a click on its badge opens the panel, and from there the
inspector, which takes the whole terminal below 80 columns. Its Ctrl+Shift chords work where the terminal reports them.

## Browser

```toml
[features]
default = ["web-dom"]
web = ["telar/web"]
web-dom = ["telar/web-dom"]
```

```sh
cargo telar new my-app --target web   # or `init`, into an existing directory
cargo telar dev --target web              # serves on :8080
cargo telar build --target web
```

Two ways to draw, and they are genuinely different rather than a fallback order:

- **`web-dom`** builds the interface out of real elements laid out by CSS, measured with the browser's own
  canvas. No GPU, no shaper, no font bytes in the module — text is the browser's own, searchable, selected
  with the document's own selection inside a block marked `selectable`, and screen readers see a document.
- **`web`** adds pixels on a canvas through WebGPU, which draws exactly what the desktop build draws. It
  carries a glyph shaper and one plain Latin face, which text is drawn in until the faces the page declares
  arrive, because a canvas has no fonts of its own (see
  [docs/fonts.md](fonts.md#where-the-platform-has-no-face)). It is chosen only
  explicitly, with `--renderer canvas`. A screen reader reads the canvas through a document nobody sees
  beside it, built after each frame from the accessibility snapshot the desktop publishes and saying each
  control in the document renderer's words; what is drawn is not itself text, so the browser cannot find it,
  and a block marked `selectable` is selected and copied by the app, as on the desktop. See
  [docs/accessibility.md](accessibility.md#the-canvas-tree) and [docs/keyboard.md](keyboard.md#selecting-text-outside-a-field).

The two also share the keyboard differently. A document keeps the browser's own Tab walk and keyboard
scrolling, and prevents only the keys the focused control declares. A canvas keeps Tab, Space, the arrows and
the paging keys for the app. See [docs/keyboard.md](keyboard.md).

They scroll the page differently too. On `web-dom` a root `ScrollPage` is the document's own scroll: the page
grows with the content and the browser scrolls it. On `web` the canvas stays the viewport's size and the app
scrolls by drawing. See [docs/primary-scroll.md](primary-scroll.md).

Both read the OS theme, reduced motion, high contrast and `navigator.languages` through media queries and
`languagechange`, and the text scale from the root font size (see
[docs/system-preferences.md](system-preferences.md)), and both measure the host element's own box for surface
size rather than the browser viewport (see [docs/surface-size.md](surface-size.md)).

The document is the default: without `--renderer`, a build draws on the canvas when `default` names `web` and as a
document otherwise. A canvas build also writes `data-telar-renderer="canvas"` into the page. A page whose renderer
setting names the canvas draws one when the build carries it, and a link can set it with `?telar-renderer=canvas`;
nothing probes the browser for a GPU first. A canvas says on the page why it has no GPU, both where the browser gives
none and where it takes one back, and the app behind it goes on without drawing until the page is loaded again. Build with `--profile web`, which
optimizes for size rather than cycles — a module crosses a network before it runs an instruction.
`--profile web` needs a `[profile.web]` entry in the manifest, which `new` and `init` write for a web
target; `doctor` and `build --target web` name the fix when it is missing (see
[docs/build-tuning.md](build-tuning.md)).

`--renderer` on `new`/`init` picks which one the project's `default` names: the default, `dom`, writes
`default = ["web-dom"]`, so the scaffolded project never links wgpu or a glyph shaper until you ask for
`--renderer canvas`, which writes `["web"]`.

The build writes a static site to `target/telar-dist/<package>/web/`: a page expanded from a template (`web/index.html`
or the built-in one), content-hashed module and glue listed in `asset-manifest.json`, and `web/public/`
copied verbatim. The dev server serves it with a full media-type table and `Range` support. See
[docs/web-packaging.md](web-packaging.md) for the template markers and the `[telar.web]` keys.

## Android

```toml
[package.metadata.android]
package = "org.example.Notes"

[package.metadata.android.sdk]
min_sdk_version = 26
target_sdk_version = 36

[package.metadata.android.application]
has_code = true

[package.metadata.android.application.activity]
name = "dev.telar.TelarActivity"
launch_mode = "singleTop"

[features]
default = ["android"]
android = ["telar/android"]
```

```sh
cargo telar dev --target android
cargo telar build --target android --format apk
```

The app runs in `dev.telar.TelarActivity`, a `NativeActivity` that also hands the app what the activities it
starts answer, such as the document picker behind the file dialogs, back, and the links opened while it runs. Its compiled code ships inside
`cargo telar`: after `cargo apk build` packages the APK, it adds that code as `classes.dex`, aligns the APK
again and signs it again with the same keystore cargo-apk chose (`CARGO_APK_<PROFILE>_KEYSTORE`, then
`[package.metadata.android.signing.<profile>]`, then the debug keystore for a dev build). `has_code` and the
activity's name are what make the manifest declare that activity, `launch_mode` is what opens a link in the activity
already running rather than in another one, and `package` is the `app_id` of `telar.toml`
again, because cargo-apk reads the APK's id only there.

Android 8 (API 26) is the oldest version an app runs on: the software renderer needs a system library that came with
it. An app that needs a newer one says so in `min_sdk_version`. Left out, cargo-apk builds for an older Android, which
does not link.

`cargo telar new` writes all of these, and a build stops before compiling anything when one is missing, names another app
or lets in an older Android.

An APK carries only the `assets` directory its manifest names, so the license notice of the baked icons lands
beside it, as `target/telar-dist/<name>/<name>-ICONS-LICENSES.txt`. The same text is compiled into the app for an "Open source licenses" screen: `telar_icons::licenses()`.

Both renderers run behind the activity. `opt-level = "z"` in `[profile.release]` is worth more
here than anywhere else.

The Android frontend is opt-in rather than implied by the target triple, because a command-line build under
Termux is an ordinary Linux process with no activity behind it, and linking one would be dead weight.

Reads color scheme, reduced motion, high contrast, the font scale and the locale list over JNI, polled every
500 ms (see [docs/system-preferences.md](system-preferences.md)); surface size comes from the same winit
`Resized` path desktop uses (see [docs/surface-size.md](surface-size.md)).

Hands a screen reader the same accessibility tree the desktop does (see
[docs/accessibility.md](accessibility.md#the-android-tree)); `a11y`, which `android` turns on, is what carries it.

### The system's bars

The app draws under the clock, the icons and the buttons of the system (see
[the safe area](surface-size.md#the-safe-area)), which are drawn dark over a light app and light over a dark one. What
the app draws on is its `clear_color`, or the `surface` of its theme where it clears to none, so they change with the
theme as the app runs. This needs `TelarActivity`; in another activity they stay as its Android theme has them.

### Back

The phone's back button or gesture closes the dialog or drawer on top, or else goes back a page, and leaves the app at
the first one. While the app has nothing to go back from (`telar::can_navigate_back()`) the press is the system's: with
`target_sdk_version = 36`, Android 16 shows where leaving goes as the gesture is made. Earlier versions, and an app that
targets one, hand every press to the app, which sends itself to the background at the first page.

### Permissions

A dependency that opens a connection needs `INTERNET` in the manifest, and [`use_connection`](#what-each-target-says-of-the-app)
needs `ACCESS_NETWORK_STATE`; without the second it answers `Connection::Unknown`, and [remote data](remote-data.md) is
asked for though there is no network, and retried. Neither asks the person anything:

```toml
[[package.metadata.android.uses_permission]]
name = "android.permission.INTERNET"

[[package.metadata.android.uses_permission]]
name = "android.permission.ACCESS_NETWORK_STATE"
```

## Headless

```toml
telar = { version = "0.1", default-features = false, features = ["headless"] }
```

No surface: `rasterize` takes draw commands and returns pixels, on the CPU. For rendering a component to
PNG from a test, a server, or a build script. `cargo telar test` is this target — it builds, plays and
accessibility-checks every `[preview]` and matrix cell, compares each with its snapshot, and reports the ones that failed (see [docs/previews.md](previews.md#cargo-telar-test)).

It lays text out the way the target it stands in for would: with the glyph shaper over the faces `[[telar.fonts]]`
declares on every target but the terminal, and in cells for `--target tui`. The harness opens the measurer
itself, whichever features the project enables, so a preview containing text needs no setup of its own.

Nothing is read from a real user: a caller declares the `SystemPreferences` snapshot and the sizes to
resize through (see [docs/system-preferences.md](system-preferences.md) and
[docs/surface-size.md](surface-size.md)). Left undeclared, every preference is unknown but the date, fixed at
2024-03-15 so a run draws the same whatever day it runs on, and the surface keeps the size it was created with.

## What each target says of the app

Three facts reach a component the same way everywhere, as the platform learns them:

- `use_app_attention()` says whether anybody looks at the application, whichever of its windows they look at.
  `Focused` is being used, `Visible` is on a screen while the person is somewhere else, and `Hidden` is seen by nobody. Work
  that keeps a screen up to date can stop while `Hidden`, and only then: a dashboard on a second monitor is `Visible`.
- `remote::use_connection()` says whether the machine has a network. Take `Unknown` as `Online` and try: only
  `Offline` is a reason not to. `Online` promises a network and not that a server answers.
- `on_leaving(f)` runs `f` when the application may not run again, while its signals can still be read: the last
  moment to write. See [Timing](timing.md#what-is-left-when-the-component-goes).

```rust
use telar::remote::{Connection, use_connection};
use telar::{AppAttention, use_app_attention};

let is_polling = move || {
    use_app_attention() != AppAttention::Hidden && use_connection() != Connection::Offline
};
```

| Target | Attention | Connection | Leaving |
| --- | --- | --- | --- |
| Desktop | `Focused` while any window is, so going from one window to another is no change; `Hidden` once every window is minimized or covered, where the window system says so | Linux: the desktop portal. Windows and macOS: the system. `Unknown` where they do not answer | the last window closes, the app exits, or the process is [asked to end](#when-the-process-is-asked-to-end) |
| Terminal | `Focused` or `Visible`, from a terminal that reports its focus; `Focused` from one that does not | the same as the desktop, on Linux with the `connection` feature and `Unknown` without it | the app exits, the terminal closes around it, or the process is [asked to end](#when-the-process-is-asked-to-end) |
| Browser | `Focused` or `Hidden`, from the page being shown: a page is not told that the person is in another window | `navigator.onLine` | the page is hidden or closed |
| Android | `Focused` in front, `Hidden` in the background | the system's default network, with [a permission](#permissions) | the app goes to the background |
| Headless | `Focused`, or what the caller declares | `Unknown`, or what the caller declares | the run ends |

The `connection` feature is in `desktop`; a terminal app names it itself, because on Linux it links a D-Bus client,
some forty crates more. A page written by `--prerender` is built `Focused` and `Online`, and hears of its visitor
once it is taken over. An app that knows better than the system, as one that reaches its server over a wire of its own does, calls
`remote::set_connection`. A surface embedded in another application follows its host.

### When the process is asked to end

A desktop or terminal app that something outside it asks to end leaves the way it does by itself: its event loop
stops, `on_leaving` runs, the terminal is put back, and `main` goes on after the runner with nothing wrong. No code of
the app runs in a signal handler.

| System | Asked by |
| --- | --- |
| Linux, macOS | `SIGTERM`, `SIGINT` and `SIGHUP`: a `kill`, a service manager, Ctrl+C in the terminal a desktop app was started from, a terminal that closes |
| macOS | the session ending, or Quit in the Dock, for an app with a window |
| Windows | Ctrl+C, Ctrl+Break, the console closing and the session ending |

In a terminal app Ctrl+C is a key and not a signal, which `TuiOptions::quit_on_ctrl_c` decides on. None of these ask
about [unsaved work](navigation.md#leaving), as closing the window or pressing Ctrl+C in a terminal app does.

Asking twice does not wait: a second `SIGINT` or `SIGTERM`, or a second Ctrl+C on Windows, ends the process at once,
so an app that is stuck can still be stopped. A second `SIGHUP` is not one, since a terminal that closes may send two.
Keep what `on_leaving` does short: Windows gives a few seconds before it ends the process anyway.

A program that handles these signals itself keeps them. On Unix, one it handles before it calls the runner is left to
it, and so is one it was started ignoring, as `nohup` starts it. A handler put in place later, as an async runtime does,
is told besides the event loop and does not hold it back, and Windows does not say who handles its console. For those,
the app says so:

```rust
telar::AppConfig {
    termination: telar::Termination::LeftToTheProgram,
    ..telar::AppConfig::default()
}
```

Nothing is listened for then, and `on_leaving` runs when the program ends its own loop, as with `telar::window::close()`.

## More than one target from one codebase

Naming several is allowed, and `apps/sandbox` in this repository does exactly that: one set of `.rsx` files
behind a feature per frontend, any of which `--target` builds on its own.

```toml
[features]
default = ["desktop"]
desktop = ["telar/desktop"]
tui = ["telar/tui"]
```

The cost is additive, so this is worth doing when you ship both and not worth doing to keep options open.

A build carrying two of them picks with `TELAR_TARGET` — `TELAR_TARGET=tui ./app` runs the terminal
frontend of a binary that also has a window, and `TELAR_TARGET=desktop` keeps the window; any other value
stops the binary with an error naming it. That is a build you asked for by naming both features
yourself: `cargo telar dev --target tui` compiles one frontend, and there is nothing left to pick between.

## The rest of the features

Everything beyond the target — SVG, i18n, assets that arrive later — is listed with what it costs at
**<https://docs.rs/telar#feature-flags>**. Most applications name a target and nothing else.

Decoding at runtime is not among them. `telar` draws an SVG or an image that was baked from `src:"…"`, and
holds no parser for either; reading one whose bytes arrive while the app runs — off disk, over HTTP — is
[`telar-dynamic`](https://docs.rs/telar-dynamic), a separate dependency you add on purpose, one feature per
format and transport. Nothing in the table above pays for it.

Nor is watching the filesystem. `telar` has the seam that carries a callback from a worker thread onto the UI
thread, and no file-notification backend; reloading a config or a document when it changes is
[`telar-watch`](https://docs.rs/telar-watch), a plugin you add beside `telar`. It ships no `.rsx` tags, so
there is nothing to list in `telar.toml`.

Nor are the widgets. Buttons, fields, menus, dialogs and the rest are
[`telar-components`](https://docs.rs/telar-components), a plugin you add beside `telar`, with no default
features. Every widget is in every build, and an application links only the ones it calls; a feature brings in a
dependency, such as `pictures` for the thumbnail of an attached picture. List it in `telar.toml` so `.rsx` sees
its tags without a `use`:

```toml
# Cargo.toml
telar-components = "0.2.7"

# telar.toml
[telar]
prelude = ["telar_components"]
```

`cargo telar new` writes both, with no feature named.

Nor is the page stack. The app's address — its history on every target, `to:` links, the locale it carries —
is in `telar`; the `Navigator` that keeps a stack of pages in step with it, the host that animates between
them and the per-tab stacks are [`telar-navigate`](https://docs.rs/telar-navigate), a plugin you add beside
`telar` and list in `telar.toml` the same way:

```toml
# Cargo.toml
telar-navigate = "0.2.7"

# telar.toml
[telar]
prelude = ["telar_components", "telar_navigate"]
```

Writing a plugin of your own, in Rust or in `.rsx`, is covered in [plugins.md](plugins.md).

A project that still turns on the old `navigate` or `watch` feature of `telar` fails to resolve; `cargo telar check` and `cargo telar doctor` print the `cargo add` and the `prelude` line that replace it.
