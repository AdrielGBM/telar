# telar-project

The shape of a Telar project: the `telar.toml` schema, source discovery, output paths, and the build artifacts a transpile leaves behind.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**Applications depend on the [`telar`](https://crates.io/crates/telar) facade, not on this crate.** It is read
by the tools that build a project: `cargo-telar`, `telar-transpiler`, `telar-baker`, `telar-analyzer` and the
`telar-macros` proc macros, none of which an application carries into what it ships. What those tools and a
running application say to each other is [`telar-protocol`](https://crates.io/crates/telar-protocol). Reach
for this crate directly only if you are writing a tool against Telar's internals.

- API documentation: <https://docs.rs/telar-project>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
