# telar-protocol

What `cargo telar` and the application it builds and starts say to each other: environment variables, hot-reload lines, workshop channel files, the names a packaged page is marked with, and what a prerender is asked and answers.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**Applications depend on the [`telar`](https://crates.io/crates/telar) facade, not on this crate.** It is linked
by the `telar` runtime and by the tools that build a project: `cargo-telar`, `telar-project`, `telar-analyzer`
and the `telar-macros` proc macros. Reach for it directly only if you are writing a tool against Telar's
internals.

- API documentation: <https://docs.rs/telar-protocol>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
