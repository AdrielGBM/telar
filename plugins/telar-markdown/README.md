# telar-markdown

Markdown for Telar: a text drawn in the look of [`telar-components`](https://crates.io/crates/telar-components), whole or as
it arrives, and read into blocks an application can walk and search.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**An application depends on this crate directly**, alongside the [`telar`](https://crates.io/crates/telar)
facade, so one that shows no Markdown compiles no parser.

```toml
# Cargo.toml
telar-markdown = "0.2.7"
```

Then list it in the app's `telar.toml`, so every `.rsx` file sees `markdown` and `MarkdownDocument` without a `use`:

```toml
[telar]
prelude = ["telar_markdown"]
```

```rust
[view]
markdown source:$reply streaming:$arriving
```

It draws titles, lists, tasks, quotes, alerts, tables, code in a `code_view`, links and footnotes, each heard as what it
is, and selected and copied as one text. `streaming:` says the text is still arriving, so no mark shows that the next
letters would take away, and what is already drawn stays as it was. Colors, faces and sizes are the theme's;
`MarkdownTokens` holds the spaces.

- `heading_level:` is what a title of the first level is on the page: the second by default, under the page's own.
- `languages:` are those code is colored in, by the name after its fence. Rust, `.rsx` and `diff` are built in; any
  other is drawn plain unless a `Grammar` is given for it, which [`telar-grammars`](../telar-grammars) has for most.
  `Grammars::default().with(Grammar::terminal())` adds a terminal's output, by the name `ansi`.
- `line_numbers:true` shows the numbers of the lines of code.
- `announced:true` tells a reader each block once, as more text changes it no longer: its words, and how much there is
  of code or a table ("rust code, 12 lines"). Without it the text is read where it stands; either way nothing is heard
  letter by letter while it arrives.
- `on_task:` runs when a person presses the box of a task, with the place of its marker in the text to write the other
  into. Without it the boxes are read and not pressed.
- `virtualized:true` builds only the blocks the `scroll` around it shows, for a text of hundreds of pages. A copy still
  takes all of it and a link reaches any title; a reader and the find of a browser meet only what is built.
- `anchors:true` makes each title a place on the page, reached by its words (`#getting-started`).
- A picture is a link to it, named by its description, until `image_source:` says where it is: see
  [Pictures](#pictures).

Each block takes the direction of its own words, so Arabic and English share a text.

## Reading it yourself

`MarkdownDocument::parse(text)` reads a whole text, and its `blocks()` are what the text holds: paragraphs, titles,
lists, quotes, tables, code, pictures and footnotes, each with the bytes it was read from. It is a value of the
application's own: nothing is drawn, so a table of contents, a search or a view of your own reads the same blocks.

```rust
use telar_markdown::MarkdownDocument;
use telar_markdown::document::BlockKind;

let document = MarkdownDocument::parse("# Guide\n\nRead *this* first.\n\n## Setup");
let titles: Vec<&str> = document
    .blocks()
    .iter()
    .filter_map(|block| match &block.kind {
        BlockKind::Heading { words, .. } => Some(&*words.text),
        _ => None,
    })
    .collect();
assert_eq!(titles, ["Guide", "Setup"]);
```

## A text that grows

`follow(text)` reads a text in place of the one before, for a reply that arrives in pieces or a text being edited. Its
blocks are the ones `parse` reads. Only what may have changed is read again, and a block that is still there keeps its
`id`, and its `Rc` once it is settled and nothing in it changed, so a list keyed by `id` keeps what it had built.

```rust
use telar_markdown::MarkdownDocument;

let mut reply = MarkdownDocument::default();
reply.follow("# Guide\n\nRead *this* first.\n\n## Se");
let title = reply.blocks()[0].clone();
assert!(title.settled);

reply.follow("# Guide\n\nRead *this* first.\n\n## Setup");
assert!(std::rc::Rc::ptr_eq(&title, &reply.blocks()[0]));
```

While the text is still arriving, `stream(text)` reads what there is of it so that no mark shows that the next letters
would take away: emphasis, code and links left open end where the text does, and what may still be anything, a `#` alone
or a table's first line, is held back until it is known. Once it is whole, `follow` reads it as `parse` does.

```rust
use telar_markdown::MarkdownDocument;
use telar_markdown::document::BlockKind;

let mut reply = MarkdownDocument::default();
reply.stream("This is **impor");
let BlockKind::Words(words) = &reply.blocks()[0].kind else {
    panic!("a paragraph");
};
assert_eq!(&*words.text, "This is impor");
assert!(words.runs[1].marks.strong);

reply.follow("This is **important**.");
```

The application only adds to the text, and `markdown` reads it again once for all that came between two frames:

```rust,ignore
let reading = spawn_stream(
    read_reply, // emits each piece as it comes, and an error as the last
    move |piece| match piece {
        Ok(piece) => reply.update(|reply: &mut String| reply.push_str(&piece)),
        Err(error) => problem.set(Some(error)),
    },
    move || writing.set(false),
);
```

`reading.cancel()` stops it and leaves what came. Who reads from which client, a browser's included, is in
[An answer that arrives a piece at a time](../../docs/background-work.md#an-answer-that-arrives-a-piece-at-a-time).

A block is `settled` once more text changes it no longer, but for the definition of a name it uses, so that is when to
do what is costly, such as coloring its code. The last block of a text is never settled.

## What it reads

CommonMark, with tables, task lists, strike-through, footnotes, alerts (`> [!NOTE]`) and bare addresses as links.
Emphasis beside Chinese, Japanese and Korean words is read though no space parts it from them: `**「重要」**です`.

Not read, and shown as it is written: front matter, attributes on titles, math, definition lists and wiki links.
Quotes and dashes are left as they were typed.

## Pictures

`image_source:` is asked where each picture of the text stands, and answers with an `ImageSource`:

| It answers | What is drawn |
| --- | --- |
| `Loading` | the place it will take, with the words that describe it |
| `Ready` | the picture at its own size, or as wide as there is room for, named by those words |
| `Failed` | the words and a link to it, as with no `image_source` at all |

What it reads is followed, so the state of an [`AssetLoader`](../../docs/remote-data.md#pictures-icons-and-other-files)
is enough: it asks once for a picture drawn in several places, and only the picture is drawn again as it arrives. What
the reader was reading stays where it was when one arrives above it.

```rust,ignore
const TRUSTED: &str = "https://images.example.com/";

let pictures: AssetLoader<Arc<ImageData>> = AssetLoader::new(
    Rc::new(HttpTransport::new("https://images.example.com/{name}")),
    None,
    Arc::new(ImageDecoder),
);
let image_source = move |picture: Picture| match picture.address.strip_prefix(TRUSTED) {
    Some(name) => pictures.get(name).into(),
    None => ImageSource::Failed,
};
```

```rsx
[logic]
use telar::ImageSource;
use telar_markdown::document::Picture;

fn image_source(_: Picture) -> ImageSource {
    ImageSource::Loading
}

let reply = signal(String::new());
let writing = signal(true);

[view]
markdown source:$reply streaming:$writing image_source:image_source
```

`HttpTransport` escapes the name it is given, so an address with a query, or one that is escaped already, wants a
transport of the application's own.

Make the loader once, outside what is drawn again: it holds what it fetched. A picture is asked about as it is drawn,
so one still being written is not until its address is whole, one a `virtualized` text has out of view is not, and copying
the text asks for nothing: a picture is copied as its words, linked to it.

### What asking for one costs

The address was chosen by whoever wrote the text, and asking for it is a message to whoever holds it:

- **It says that the text was read**, when, and from which network address, as an email that counts who opened it does.
- **It can carry out what the text knows.** A model that was shown a private document, and then a page that tells it to,
  can write a picture whose address holds the document's words. Drawing the picture sends them, with nobody pressing
  anything.
- **It reaches what the reader's machine reaches**, a server of their own network included.

So answer `Failed` for every host but those you trust to hold none of this against the reader, and compare the whole
beginning of the address, scheme and slash included: `https://images.example.com.other.example/` begins with the host's
name too. A host that answers a request by sending it elsewhere, or that writes down what it is asked for where others
read it, is not one to trust. A link costs none of this until it is pressed, which is why it is what a picture is otherwise.

## Drawing a piece your own way

Three pieces of a document can be the application's: each is handed what the text says, and follows it while the text
arrives.

<!-- rsx
[logic]
use telar_markdown::handed::Citation;
fn site_of(cited: &Citation) -> String {
    cited.site.as_deref().unwrap_or_default().to_string()
}
fn run(_code: &str) {}
let reply = signal(String::new());
let writing = signal(false);
-->
```rsx
markdown source:$reply streaming:$writing is_own_code_block:(|info| info.starts_with("chart"))
    hover_card slot:"citation" with:cited label:(site_of(&$cited))
        link slot:"trigger" label:(site_of(&$cited)) to:(LinkTarget::of(move || cited.with(|cited| cited.destination.clone())))
        text "{$cited.words}"
    chart slot:"code_block" with:block data:($block.code.to_string())
    button slot:"code_action" with:block label:"Run" on_press:(move |_| run(&block.peek().code))
```

- `citation` stands among the words in place of a link, on the line of the word before it. `is_citation:` says which
  links are citations, every one that leaves the application by default, and a footnote's reference is asked about by
  the address `^label`. `Citation::site` is the host it goes to, which is what to show of a text that is not yours: its
  words are whatever its author wrote.
- `code_block` is drawn in place of a block of code, of the ones `is_own_code_block:` takes by what follows their
  fence, and the rest stay a `code_view`.
- `code_action` stands beside the copy button of each `code_view`.

## Text that is not yours

- **Raw HTML is words.** It is never interpreted, and never dropped in silence. Two exceptions have one plain meaning:
  `<br>` breaks the line, and a comment is left out.
- **An address is as it is written.** `Link::uri()` gives the `Uri` it is, and nothing for one no application may
  open, such as `javascript:`, or one relative to something else.
- **A link goes only where the application lets it.** One of a scheme the application does not open is drawn as words:
  see [`UriSchemes`](../../docs/links.md). `resolve:` is asked first, with the `Link`, for what the text means by an
  address of its own: the page a relative path is, a route of the application's. Its answer is held to the same schemes.
- **A link says where it goes when its words say otherwise.** `[bank.example](https://other.example)` is drawn as
  "bank.example (other.example)": words that read as an address of another host have the one the link goes to written
  after them, in the text and not in a card, so it is seen without hovering and heard. Letters of other alphabets that
  look like Latin ones, marks that turn the order of the letters around and names of a host written in the part before
  an `@` are all told apart. A link whose words are no address keeps them alone.
- **Nothing is fetched** unless the application hands an `image_source`. A picture is its address and the words that
  describe it, drawn as a link. [What fetching one costs](#what-asking-for-one-costs) is for the application to weigh.
- **A text cannot exhaust the stack.** Lists and quotes nested past 16 levels are read as plain words.

Keep it on the same version as `telar` — the same lockstep `telar` and `telar-macros` already have, and for
the same reason.

- API documentation: <https://docs.rs/telar-markdown>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.
