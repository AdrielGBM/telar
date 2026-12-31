# telar-preview-harness

Tests the previews of a Telar package as `cargo telar test` does: each one mounted, played, checked for accessibility and compared against its snapshots, and `report.json` written for the run.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**Applications depend on the [`telar`](https://crates.io/crates/telar) facade, not on this crate.** Only the
`preview*` features of `telar` bring it, which `cargo telar` turns on for the command that needs them, so no
shipping build links it. The facade re-exports it as `telar::preview::snapshot` and `telar::preview::test_run`;
reach for this crate directly only if you are writing a tool against Telar's internals.

- API documentation: <https://docs.rs/telar-preview-harness>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
