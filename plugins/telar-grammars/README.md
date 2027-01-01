# telar-grammars

Languages for the `code_view` of [`telar-components`](../telar-components) to color, and for the fences of a
[`markdown`](../telar-markdown): the common ones, or some two hundred.

A `code_view` reads Rust and `.rsx` by itself. Any other language is one an application hands it, so only who uses one
pays for it.

```toml
[dependencies]
telar-grammars = "0.2.7"
```

<!-- rsx
[logic]
let reply = signal(String::new());
-->
```rsx
[logic]
let languages = telar_grammars::common();

[view]
markdown source:$reply languages:languages
```

- `common()` is the languages most code is written in: Bash, CSS, diffs, Go, HTML, JavaScript, JSON, Python, SQL, TOML,
  TypeScript with and without markup, and YAML.
- `all()` is every language of the plugin.
- Each language has a function of its own in `languages`, named as it is:
  `code_view code:query language:(CodeLanguage::Grammar(languages::sql()))`.
  `Grammars::default().with(languages::sql()).with(languages::python())` is a set of the ones you name.

Make a set once and hand it to every block, a constant of the application's: two made apart are two sets, and a block
handed another one reads its code again.

A language is found by the names people write after a fence (`ts`, `py`, `sh`) and by the ending of a file, ignoring
case.

## What it costs

An application links what it names: the reader the languages share, the ones it asks for, and the ones those hold
inside, as HTML holds CSS and JavaScript. `all()` weighs twice as much as `common()`; an application downloaded by
the people who use it wants the second.

## What a person sees

The code is there at once, in plain ink, and a long one takes its colors over the next frames, the same ones on every
target. The first time a language is read it takes some more, while the expressions it reads by are built a few each
frame: on the web a frame spends some 4 ms on it, and at most 14 while they are built, but for the five longest of
TypeScript, which take some 30 each, once. A line of more than 4 KB, such as a minified file's, stays plain, and the ones after it are
colored.

## Where the languages come from

The syntaxes are the ones [`two-face`](https://crates.io/crates/two-face) gathers, baked into `syntaxes/` with what each
part of a language is drawn as already decided, and [LICENSES.md](LICENSES.md) holds the license of each. They are baked
again with `UPDATE_GRAMMARS=1 cargo test -p telar-grammars bake`, and a test holds them to
[`syntect`](https://crates.io/crates/syntect), the engine they were written for: both color the samples alike.

## Next

- [`telar-components`](../telar-components): `code_view`, `Grammars` and `Highlighter`, to write a language of your own
- [`telar-markdown`](../telar-markdown): the prose and the fences of a document
- API documentation: <https://docs.rs/telar-grammars>
