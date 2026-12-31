# telar-dynamic

Runtime decoders and transports for Telar assets: the formats and the sources a Telar application resolves
at run time rather than baking at build time.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**Unlike the rest of Telar's crates, an application depends on this one directly**, alongside the
[`telar`](https://crates.io/crates/telar) facade. The facade owns the seam — what an asset transport and
a decoder are, and where bytes are kept between them — and ships neither of the two, so nothing it carries has an
opinion about which formats exist or where bytes come from. This crate is the batteries: an implementation per format and per source, each behind
its own feature. Writing your own instead is the supported path, and costs nothing this one does not.

An `AssetLoader` puts one of each together and answers the state of what it is asked for:
[Remote data](https://github.com/AdrielGBM/telar/blob/main/docs/remote-data.md#pictures-icons-and-other-files) shows how,
with the stores of bytes `telar` brings.

- API documentation: <https://docs.rs/telar-dynamic>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
