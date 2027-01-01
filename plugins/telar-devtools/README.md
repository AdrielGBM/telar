# telar-devtools

The in-app devtools overlay `cargo telar dev` draws over a running Telar application: an FPS badge and panel, the inspection panels, and what a rebuild came to.

A small indicator in the corner says a rebuild is under way and, for a moment, that it loaded; it says nothing while the application runs what was last saved. A build that fails opens a panel centered over the application, which keeps running the last build that compiled: each error one at a time, with where it is in the file written, the `.rsx` for code generated from one, the lines around it and what the compiler added under it, the whole report to copy and to read as the compiler wrote it. Escape or the fold button puts it away into the indicator, and a different failure opens it again. A refused reload, a panic and an application out of step with this host are shown in the same panel; an application that stopped cannot be folded away, since nothing of it runs behind the panel.

The panel is public as `failure_panel`, and the component workshop shows a preview that failed in it. Its previews are in the catalogue, `apps/catalogue`, beside the components'.

It is built from `telar-components` in the workbench theme, on a window-sized surface of its own, so it never takes the application's theme or direction, and it survives every hot reload and failed build. Its words are in Arabic, English or Spanish, whichever language is in force where it runs, and it reads the way that language does. The badge or Ctrl+Shift+D opens the panel (frame rate, frame time, component count and the renderer drawing), Ctrl+Shift+I the inspector, and Ctrl+Shift+B switches the renderer where there are two to switch between; the application hears those chords too. The panel lists them, each a button that does what its chord does, so a device without a keyboard reaches them all from the badge.

It is the same overlay wherever the application runs under `cargo telar dev`:

| Target | How it is drawn |
| --- | --- |
| Desktop | Over the window's pixels, whichever renderer draws them, and Ctrl+Shift+B switches it. |
| Browser | As a document, beside the application's own elements in a layer fixed against the viewport, so the page scrolls under it and a dialog of the application leaves it in reach; as a canvas, over its pixels. The browser's own tools open as always. |
| Terminal | In whole cells. A terminal that does not report Ctrl+Shift with a letter, as many do not, reaches everything with the mouse from the badge. |
| Android | Over the application, clear of the system's bars. |

A page and a terminal have the one renderer they were built for, so nothing there offers to switch it.

The badge, with the indicator and the panel beside it, stands in a corner of the window, the bottom right until you choose another. Drag it and let go, and it settles in the nearest corner, or in the one it is thrown toward; a tap without moving still opens the panel. With the badge focused, Alt and an arrow step it to the corner that way, and a screen reader is told the corner it lands in; the badge's description says where it stands. The corner you choose is kept for the application in its preference store (`telar_devtools.corner`, under the overlay's `PREFERENCE_NAMESPACE`), so it is where the badge stands after every hot reload and the next session, the workshop's included. While the badge has the keyboard, the keys it keeps are reported with the overlay's chords (`DevOverlay::command_keys`), so a host that shares the keyboard, such as a browser, does not also go through its history on Alt and an arrow. At a corner along the top the panel opens below the badge.

The badge steps aside from what the application pins over its corner. The runner tells the overlay, each frame, the boxes the application's open overlays and fixed layers draw over its page (`DevOverlay::on_overlaid_boxes`, from `telar::backend::overlaid_boxes`), looking through a scrim that fills the window to the panel standing on it, and into every surface the window shows: a sheet open in a workshop canvas moves it too. Where one of them would cover the badge, such as a toast stack in its corner or a drawer pinned to its side, the badge moves to the other corner along the same edge; where both are covered, such as by a sheet across the bottom, it lifts above the panel. It returns when the panel closes, and it moves at the theme's pace, at once under reduced motion. The overlay is drawn over everything the application draws, a modal's scrim included, and hears the pointer first, but only over its own boxes: the badge stays reachable over a modal and takes from the scrim only the press that lands on it.

The inspector reads the whole window, a hot-reloaded application included. **Components** lists what is mounted, as a tree, over the selected component's position, size and box model, which it marks over the application in bands for its margin, border, padding and content; **Outline** draws every component's box and **Measure** the selected one's size and its distance to the box around it. **Accessibility** lists what the accessibility checks found and what a screen reader is told, in reading order, and marks the row chosen. A surface shown inside the window, such as a workshop canvas, is read in its own world and placed where the window shows it. The inspector stands beside the application, and in a window narrower than 640 px, a phone's or a terminal's of fewer than 80 columns, over the whole of it until it is closed.

**State** shows what a plugin or the application holds that is on no screen, as each panel registered with `telar::panels::register` says it: its values, its tables, its texts and its buttons, over what happened in it, newest first. Choose the panel by name, search its rows and its history, and open a row or an event to see it whole, with what can be done to it. The panels are read only while the tab is open, at most ten times a second, and again at once after a press; the panel and the row chosen stay chosen across a rebuild. An application that reads [remote data](https://github.com/AdrielGBM/telar/blob/main/docs/remote-data.md#seeing-it-while-it-runs) has a panel of it with nothing registered, and so has one that binds [shortcuts](https://github.com/AdrielGBM/telar/blob/main/docs/keyboard.md#seeing-what-each-key-does-while-the-app-runs), which says what became of each key pressed and never what was typed in a field, and one that starts [background work](https://github.com/AdrielGBM/telar/blob/main/docs/background-work.md#seeing-what-is-running), whose tasks are canceled from there. An application that has stopped cannot be read, which the tab says in place of the panels until the next build that compiles.

The panels are public, so the component workshop mounts the same ones over its canvas: an [`Inspection`] reads an [`InspectSource`], the whole window or one canvas, and the components `inspector_panel`, `accessibility_panel`, `inspection_toggles` and `inspection_marks` show it, each called with the inspection as its prop (`inspector_panel inspection:inspection` in a view); `state_panel panels:panels` shows a [`Panels`] in the same way, which reads a [`PanelSource`], such as the [`CanvasPanels`] of one canvas. The overlay takes the pointer only over its own panels and the keyboard only while one of them has focus.

The crate is a `.rsx` library (`library = true` in its `telar.toml`): what it draws, the panels, the inspector drawer, the badge and its cluster, the failure panel and the indicator, is written in `.rsx` under `src/`, and what reads the app, keeps the badge's corner and routes events to the overlay stays in Rust beside it. `cargo telar transpile` writes the Rust the `.rsx` compiles to into `.telar/`, which the package ships, so a build that depends on the crate runs no transpiler.

An application declares it as an optional dependency, which `cargo telar new` writes for you:

```sh
cargo add telar-devtools --optional
```

`cargo telar dev` turns that feature on, and `telar::app!` installs the overlay only under it, so the overlay is in a dev session and in nothing else. `cargo telar dev --devtools off` leaves it out of the build, and `TELAR_DEVTOOLS=0` turns off whichever overlay is installed at run time.

`telar` itself never depends on this crate. It implements [`ui_tree::DevOverlay`], which is the whole of what the runner asks of an overlay, and yours goes in through the same door:

```rust
telar::run_app_with_devtools::<MyApp, MyOverlay>(config, app, telar::identity!());
```

[`Inspection`]: https://docs.rs/telar-devtools/latest/telar_devtools/struct.Inspection.html
[`InspectSource`]: https://docs.rs/telar-devtools/latest/telar_devtools/trait.InspectSource.html
[`Panels`]: https://docs.rs/telar-devtools/latest/telar_devtools/struct.Panels.html
[`PanelSource`]: https://docs.rs/telar-devtools/latest/telar_devtools/trait.PanelSource.html
[`CanvasPanels`]: https://docs.rs/telar-devtools/latest/telar_devtools/struct.CanvasPanels.html

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
