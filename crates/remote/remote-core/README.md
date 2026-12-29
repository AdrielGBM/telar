# telar-remote-core

The cache of what a Telar application reads over a network. The type of a key says what it fetches; the cache asks for
each key once however many places read it, asks again as it ages, retries what may answer later, and gives up on what
nobody reads any more. A write is declared by the type of what it is given: it says what it leaves out of date, and is seen
through whether or not the page that sent it is still there.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**Applications depend on the [`telar`](https://crates.io/crates/telar) facade, not on this crate.** Telar
is split into small crates so a build carries only the target and the capabilities it named, and every one
of them has to be published for the facade to be. The facade re-exports what an application needs behind
feature flags; reach for this crate directly only if you are writing a frontend or a tool against Telar's
internals.

- API documentation: <https://docs.rs/telar-remote-core>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
- What it does, with examples: [`docs/remote-data.md`](https://github.com/AdrielGBM/telar/blob/main/docs/remote-data.md)
