# telar-components

First-party widget catalog for Telar: buttons, fields, selects, tabs, sliders, menus, dialogs, accordions
and more.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**An application depends on this crate directly**, alongside the [`telar`](https://crates.io/crates/telar)
facade. The facade carries the primitives every widget is built from and no widgets of its own; this crate
is the batteries, written against the same public API an application's own components use. Every widget is
in every build, and an application links only the ones it calls; a feature brings in a dependency, and none is
on by default:

- `pictures`: draws a thumbnail of the picture an `attachment` is handed as a file

```toml
# Cargo.toml
telar-components = "0.2.5"
```

Then list it in the app's `telar.toml`, so every `.rsx` file sees its components without a `use`:

```toml
[telar]
prelude = ["telar_components"]
```

The marks its widgets draw, a caret, a tick, a cross, are icons of the [Lucide](https://lucide.dev) set, baked with the
catalog, so an application needs no icon set of its own for them. Their ISC notice is in the `ICONS-LICENSES.txt` that
`cargo telar build` ships with every application built with the catalog, and in the text `telar_icons::licenses()`
returns.

Keep it on the same version as `telar` — the same lockstep `telar` and `telar-macros` already have, and for
the same reason.

- API documentation: <https://docs.rs/telar-components>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
