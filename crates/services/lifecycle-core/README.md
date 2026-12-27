# telar-lifecycle-core

What the system says about a running Telar application, as reactive state: whether somebody is using it, can see it or
neither, whether there is a network, and the last moment it is sure to run. A surface may say something else of itself,
which is how a preview is shown offline beside a workshop that is not.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**Applications depend on the [`telar`](https://crates.io/crates/telar) facade, not on this crate.** Telar
is split into small crates so a build carries only the target and the capabilities it named, and every one
of them has to be published for the facade to be. The facade re-exports what an application needs behind
feature flags; reach for this crate directly only if you are writing a frontend or a tool against Telar's
internals.

- API documentation: <https://docs.rs/telar-lifecycle-core>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
- What each target reports: [`docs/targets.md`](https://github.com/AdrielGBM/telar/blob/main/docs/targets.md)
