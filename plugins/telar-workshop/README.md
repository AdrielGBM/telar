# telar-workshop

The component workshop `cargo telar preview` opens: every preview an application carries, listed in a sidebar (under the package each comes from, when they come from more than one), rendered one at a time in a canvas of its own, with panels to edit its args live.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

An application declares it as an optional dependency, beside `telar-devtools`, which `cargo telar new` writes for you:

```sh
cargo add telar-workshop --optional
```

`cargo telar preview` turns that feature on, and `telar::app!` starts `WorkshopApp` only under it, so the workshop is in a preview build and in nothing else. Without the dependency, `cargo telar preview` stops before building and gives this line, and a build with telar's preview host that lacks it does not compile.

The workshop runs in the same runtime as the previews it shows, so a hot reload keeps the selected preview, its args, the pane sizes and the canvas toolbar's settings. Each preview renders in a canvas with a surface of its own: its overlays, focus and size stay inside the canvas, and it draws in the application's theme while the workshop's own chrome draws in the workbench theme `telar-devtools` defines.

`telar` itself never depends on this crate. It reads `telar::preview` and builds its chrome from `telar-components`, the same public API an application's own code uses.

## Opening a preview

Writing previews, their args, matrices, plays and snapshots are covered in [docs/previews.md](../../docs/previews.md).

`cargo telar preview <ID>` opens on the preview of that id, as `cargo telar preview --list` prints it (`telar_components--button--primary`). With the package's workshop already open, the command moves that window to the preview instead of opening another. `--component <name>` narrows the sidebar to the previews whose title matches, starting the search with it.

Each page of the workshop has an address: `/preview/<id>`, `/matrix/<id>` and `/docs/<package>/<title>`, such as `/docs/telar-components/Controls/Button`. The address carries what is set on the page too: the edited args, as `?args=label:"Save";disabled:true`, and on a matrix page the axes picked in place of the preview's own matrix, `?axes=mode;dir;arg.size` (`declared.dir` for one that keeps the values the preview's matrix gives it), and the focused cell, `?cell=` with its id past the preview's (`mode=dark--dir=rtl`, escaped). **Copy link**, in the canvas header, copies that address with the canvas toolbar's settings added, as `/preview/<id>?args=label:"Save"&globals=mode:dark;locale:ar`. `cargo telar preview '<link>'` opens it again, args and settings included. `?chrome=0` shows the canvas alone, with no sidebar, top bar or panels, for embedding.

## What it remembers

A hot reload keeps everything the workshop shows. A restart under `cargo telar preview` reopens on the same preview and view, with the same pane sizes, canvas toolbar settings and choice of whether plays run on mount, which the workshop keeps in `<workspace>/.telar/workshop/state`. Edited args start again at their defaults: they last the run, or travel in the address. A setting the workshop no longer has, such as the `control_size` an earlier one kept or a link still carries in `globals=` or `axes=`, is skipped, and the rest loads as it was.

`cargo telar preview --target web` serves the workshop as a page, rebuilt and reloaded on every change. The page keeps the same state in the browser's `localStorage`, and a reload opens its address again, with the args and matrix it carries. The previews' own preferences, such as a scheme a preview stores, stay in memory. `cargo telar preview --export <DIR> --target web` exports the same page as a static site, with a file at the address of every preview, matrix and docs page ([docs/previews.md](../../docs/previews.md#exporting-the-workshop)).

The preview it opens on is the one a link or `<ID>` names, else the one it showed when it last closed, else the first; with `--component`, the last two are chosen among the previews the filter keeps.

## The canvas toolbar

The top bar's **Settings** menu sets the environment every canvas is shown in: its mode, its locale, writing direction and background, each a row naming the value it holds that opens a submenu of its choices, and high contrast, which reaches the canvases and leaves the workshop around them as it is. It also switches reduced motion, which is one switch for the whole application. The mode is **System** until one is picked: a preview's own mode where it asks for one, else the application's light or dark mode as the system's scheme is, following it as it changes. **Light** and **Dark** hold the application's light or dark mode, the one `follow_system_scheme` pairs or the first that declares its scheme with `set_mode_scheme`, and each other registered mode is listed by its id. The canvas header sets the canvas's size: the preview's own, the whole stage, a preset, one of the package's `[telar.previews.viewports]`, a device frame with its safe area, or a custom size from the resize handles. It also rotates the canvas and zooms it, as the wheel does over the canvas with Ctrl or ⌘ held, a step for each notch. A canvas larger than the stage is zoomed to fit unless a zoom is chosen.

The locales offered are the application catalog's, then those the device prefers, then any a preview asks for; **Other locale…**, at the end of the locale's submenu, takes any other as a BCP 47 language tag, such as `es-MX`, which it then lists as the one in use. A setting the toolbar leaves unset takes what the preview's own environment asks for. A locale also sets the canvas's writing direction, unless a direction is chosen. Only the canvas changes: the workshop's chrome keeps its theme, its locale and its direction.

## Panels

The panels beside the canvas show one tab at a time: Controls, Actions, Interactions, Layout, Accessibility, State and Snapshot. The arrow at the end of their strip folds them down to the strip, or, with the panels on the right, hides them; choosing a tab unfolds them, and Alt+A does either. Each view keeps whether it folds them: the Canvas view shows them, while Matrix and Docs fold them until they are unfolded there. **Controls** lists every arg of the selected preview with an editor for its value, its type, its default and its doc. **Actions** lists the calls the preview's callbacks received, newest first, each with the `Debug` text of its arguments, and every link followed on the canvas as `followed` with where it went (`/guide`, `#pricing`, `https://example.com/telar`), marked `beside` when Ctrl, Cmd or Shift asked for a view beside this one: a link never leaves its canvas, so it opens nothing, adds nothing to the workshop's history and leaves the workshop's locale as it was, and only an anchor a box on the canvas answers to is revealed there. A filter keeps the calls whose name or arguments contain it, and Clear empties the log. The Actions tab counts the calls since the log was last emptied, whichever tab is shown, and the log starts empty each time a preview mounts. **Interactions** lists the steps the preview's play took on the canvas, in order, each passed, failed with why, or not run yet; the play runs on the canvas itself once it has mounted, so the canvas is left where the play left it, a control it focused still showing its focus, while the keyboard stays where the person had it. Picking a step shows the frame it left in place of the live canvas, read-only, until **Back to live** or Escape; the arrow keys, Home and End move through the steps. A failed step is red, with its frame beside it. **Replay** mounts the preview afresh and runs its play again, and **Run on mount**, kept between runs, decides whether a play runs as its canvas mounts. **Layout** and **Accessibility** are the devtools' inspection panels over the canvas: the components it mounted with the selected one's box model, an outline and measurements drawn over the canvas, and what the accessibility checks found with what a screen reader is told. They show what the devtools overlay shows of the same canvas. **State** is the devtools' own too: the panels the preview registers with `telar::panels::register` and one of the background work it starts, each with what it says, its buttons and what happened in it, read while the tab is shown, up to ten times a second. Its tab counts them, whichever tab is shown.

## Snapshot

The **Snapshot** panel shows what the last `cargo telar test` found of the selected preview's snapshot, or of the focused matrix cell's, against its golden: the golden and the picture the run captured side by side, one over the other with an opacity, or swiped between, and the line diff of the draw text. **Accept** writes both files, as `cargo telar test --update-snapshots` does. The panel reads `target/telar-snapshots/report.json`, and again whenever a `cargo telar test` run beside the workshop rewrites it, so it has nothing to show until one has run; its tab counts the selected preview's failing snapshots, and the sidebar badges each preview whose snapshot failed.

## Matrix

The Matrix view (Alt+2) shows the selected preview once per cell of its matrix, side by side under a heading for each axis: the last axis across, the others down. The menu behind the ⋯ of the view's header, a header as tall as the canvas's, picks the axes: mode, locale, direction, viewport, and each arg with a fixed set of values, each with the values it takes beside it; a component's size is its `size` arg, since nothing inherits one, so it is picked there and set in the Controls panel. It opens on the preview's own matrix, with its axes picked; picking another changes it into a matrix of the axes picked, where those the preview's matrix narrows keep its values until picked again, and **Reset the axes**, at the end of that menu, brings it back. Each cell mounts the first time it scrolls into view, on a canvas of its own in the cell's environment over the toolbar's, runs the preview's play there and checks what it left. A play is written against the preview's own args, so a matrix built from the axes picked runs it only in the cells whose args are the defaults and marks the rest Play skipped, while the preview's own matrix runs it in every cell; its badges say how the play and the accessibility checks came out, and how its snapshot did in the last `cargo telar test`. The view mounts at most 64 cells and says how many it left out, and warns past 48.

Pressing a cell focuses it: the Layout, Accessibility and State panels, and the outline (Alt+O) and measure (Alt+M), follow its canvas. **Open in canvas**, the header's arrow out of a square or a secondary press on a cell, shows the preview on the Canvas view with the toolbar and args set to that cell's.

## Docs

The Docs view shows a page for the selected preview's component: the doc of its props, its first preview with that preview's controls and source, a table of its props with their types, defaults and docs, and every other preview of the component over its source. Each of those previews mounts the first time it scrolls into view, on a canvas as wide as the page and as tall as what it draws, in the environment the toolbar sets. Their callbacks and the links followed on them log in the Actions panel. The page's prose, headings and props table are text a person selects and copies; what a preview draws stays as selectable as the component makes it in an app.

## Strings

The workshop's own text is in English, under the `telar_workshop` namespace. An application translates or overrides any of it by adding `telar_workshop.<key>` to its own catalog.

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
