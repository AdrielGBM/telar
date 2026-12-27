# telar-preferences-core

The user's system preferences as reactive state for Telar: color scheme, reduced motion, contrast,
preferred locales, regional preferences and text scale, the app's own reduced-motion, high-contrast and regional
overrides, which win over the system's while they are set, and a surface's own high-contrast choice.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**Applications depend on the [`telar`](https://crates.io/crates/telar) facade, not on this crate.** Telar
is split into small crates so a build carries only the target and the capabilities it named, and every one
of them has to be published for the facade to be. The facade re-exports what an application needs behind
feature flags; reach for this crate directly only if you are writing a frontend or a tool against Telar's
internals.

- API documentation: <https://docs.rs/telar-preferences-core>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
- What each target reports, and when: [`docs/system-preferences.md`](https://github.com/AdrielGBM/telar/blob/main/docs/system-preferences.md)
