# telar-platform-web

Browser surface, input and animation-frame loop for Telar's platform abstraction.

The window's title is the page's `document.title`, set to the configured title when the app mounts. See
[docs/surface-title.md](https://github.com/AdrielGBM/telar/blob/main/docs/surface-title.md).

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

`WebPlatformConfig::owns_keyboard` chooses how keys are shared with the page. On a canvas the app keeps Tab,
Space, the arrows and the paging keys whenever the surface has focus. On a document only the keys the focused
box declares (`data-telar-keys`), and only the chords it names, are prevented, so the browser's Tab walk, keyboard scrolling and its own shortcuts keep working.
On both, the keys the focused control keeps and the ones the app's shortcut tables answer (`Window::set_consumed_keys`, reported after every frame) are prevented too, wherever focus is.
A Tab left to the browser is not delivered as a key. On a canvas that is the Tab the app says would run off either end of its focus order: the web always states `FocusBoundary::Release`, so the browser moves focus out of the surface there. See [docs/keyboard.md](https://github.com/AdrielGBM/telar/blob/main/docs/keyboard.md).

The host carries `data-telar-idle` (`IDLE_ATTRIBUTE`) while the loop has no frame coming: nothing queued,
nothing animating, nothing due sooner than a frame from now. It is absent until the first frame is drawn, so a
browser test waits for it before it inspects the page. See
[docs/previews.md](https://github.com/AdrielGBM/telar/blob/main/docs/previews.md#auditing-the-exported-workshop).

**Applications depend on the [`telar`](https://crates.io/crates/telar) facade, not on this crate.** Telar
is split into small crates so a build carries only the target and the capabilities it named, and every one
of them has to be published for the facade to be. The facade re-exports what an application needs behind
feature flags; reach for this crate directly only if you are writing a frontend or a tool against Telar's
internals.

- API documentation: <https://docs.rs/telar-platform-web>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
