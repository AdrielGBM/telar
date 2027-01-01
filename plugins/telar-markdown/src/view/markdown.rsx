[logic]
use crate::MarkdownDocument;
use crate::document::{Block, BlockKind, Link, Picture, TaskMarker};
use crate::handed::{Citation, CodeBlock};
use crate::view::blocks::{BlocksProps, blocks};
use crate::view::drawing::{Citations, Drawing, Fences, MarkdownTokens, Pictures, Resolve};
use crate::view::in_view::{BlocksInViewProps, blocks_in_view};
use crate::view::notes::{NotesProps, notes};
use crate::view::outline::Outline;
use crate::view::telling::Teller;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use telar::{Destination, ImageSource, use_scroll_viewport};
use telar_components::Grammars;

/// A Markdown text drawn with the catalog's pieces: a chat's reply, a note, a page of help, what a person wrote.
///
/// Each block is drawn as what it is and stays while it is there, so a text that grows, or is edited, keeps the reader's place and what they selected, and only what changed is drawn again. It takes the ink, the face and the size of the text around it, and the width it is given.
///
/// - **What it is drawn with**: titles, paragraphs, quotes and lists, a [`table`](telar_components::table) that scrolls sideways once its columns have no more room to give, a [`code_view`](telar_components::code_view) for a block of code, a [`checkbox`](telar_components::checkbox) for a task. An alert is a quote in its tone, under its name. Footnotes stand at the end, each with a link back to the words that refer to it.
/// - **Raw HTML** is shown as it is written, never interpreted, and a picture is a link to it unless [`image_source`](MarkdownProps::image_source) says where it is: nothing is fetched because a text names it. A link whose words read as an address of another place than the one it goes to has that place written after them.
/// - **Direction**: each block reads in that of its first letter that has one, and in that of the page where none does. Code reads left to right.
/// - **To a reader** it is a document: titles at their level, lists of so many items, tables with their headers, quotes and alerts by their name. The marks of a list are drawn and not heard, and no selection takes them.
pub struct Props {
    /// The text, as Markdown.
    #[props(into)]
    pub source: Reactive<String>,
    /// Whether the text is still arriving. While it is, marks its last letters leave open are read as if they ended with it, and what may still be anything is held back, as [`MarkdownDocument::stream`] says, so no mark is drawn that the next letters take away. Off (the default), it is read as it is.
    #[props(into, default)]
    pub streaming: Reactive<bool>,
    /// What a title of the first level, `#`, is drawn and heard as, each level under it one deeper. The second (the default) leaves the first to the page's own title.
    pub heading_level: HeadingLevel = HeadingLevel::Two,
    /// The languages code is colored in, by the name after its fence. [`Grammars::default`] knows Rust and `.rsx`, and [`Grammar::terminal`](telar_components::Grammar::terminal) added to it draws a fence named `ansi` as a terminal's output; a change, `diff`, is always told by its lines. Code in any other is drawn plain.
    #[props(default)]
    pub languages: Grammars,
    /// Whether code shows the numbers of its lines, which no reader hears and no copy takes. Off by default.
    pub line_numbers: bool = false,
    /// Whether the text can be selected and copied, as one with whatever `selectable` box it stands in.
    #[props(into)]
    pub selectable: Reactive<bool> = Reactive::default_to(|| true),
    /// Whether each title is a place on the page, reached by its words in lower case with a hyphen for each space (`#getting-started`), and a link in the text to one goes there. Off by default, since a page may hold several texts with the same titles.
    #[props(default)]
    pub anchors: bool,
    /// Whether only the blocks the scroll around it shows are built, for a text of hundreds of pages: it is drawn at once, and holds little however long it is. Off by default, since a reader that goes from title to title, and the find of a browser, meet only what is built. A copy takes every block and a link reaches every title, built or not. Where no scroll is around it every block is built.
    #[props(default)]
    pub virtualized: bool,
    /// Whether a reader is told of each block once, as more text changes it no longer, for a reply that is watched as it arrives: its words, and how much there is of its code and its tables. What the text holds when it is first drawn whole is not said. Off (the default), it is read in its place. Either way nothing that is still arriving is announced letter by letter, in a `log` or not.
    #[props(default)]
    pub announced: bool,
    /// Says where a link or a picture goes, asked before its address is read: the page of the application a relative path is, a route of its own. `None`, from it or in its place, leaves the address to be read: a title of the text where `anchors` is on, or an outside address of a scheme the application [opens](telar::UriSchemes). What goes nowhere is drawn as words. An answer that joins the address to one of the application's own still follows what the text wrote, which may name another host.
    #[props(some, default)]
    pub resolve: Option<Handler<fn(Link) -> Option<Destination>>>,
    /// Says where each picture of the text stands, and with it that pictures are drawn: on its way, here, or [`Failed`](ImageSource::Failed), which leaves it the words that describe it and a link to it. `None` (the default) leaves every one so, and asks nobody for any. It is called as a picture is drawn, once its address has arrived whole, and what it reads is followed, so the state an [`AssetLoader`](telar::AssetLoader) answers is enough and only the picture is drawn again as it arrives. It is asked again as the text around the picture changes, so what it answers from keeps what it fetched.
    ///
    /// **Asking for a picture tells whoever holds it that the text is being read, and from where, and its address can carry out whatever the text's author put in it.** So it answers `Failed` for a host the application does not trust.
    #[props(some, default)]
    pub image_source: Option<Handler<fn(Picture) -> ImageSource>>,
    /// Drawn among the words in place of a link that is a source of what they say, on the line of the word before it: a site's name in a badge, a number with a card over it. It is handed the [`Citation`], which follows what the text says while the piece stays, so a card opened over one is still open as the next arrive. A copy takes the link's words.
    #[props(default)]
    pub citation: Template<Memo<Citation>>,
    /// Which links [`citation`](Self::citation) draws, of those that go somewhere: `None` (the default) is every one that leaves the application. A footnote's reference is asked about too, by the address `^label`, and is a link to its note unless this takes it.
    #[props(some, default)]
    pub is_citation: Option<Handler<fn(Link) -> bool>>,
    /// Drawn in place of a block of code: a chart, a diagram, a change side by side. It is handed the [`CodeBlock`], which grows as the text arrives.
    #[props(default)]
    pub code_block: Template<Memo<CodeBlock>>,
    /// Which blocks [`code_block`](Self::code_block) draws, by what follows their opening fence, `rust` or `chart title="Sales"`: every one by default. The others are drawn in a [`code_view`](telar_components::code_view).
    #[props(some, default)]
    pub is_own_code_block: Option<Handler<fn(Arc<str>) -> bool>>,
    /// Controls beside the copy button of each block of code drawn in a [`code_view`](telar_components::code_view), handed the [`CodeBlock`]: "Run", "Insert at the cursor".
    #[props(default)]
    pub code_action: Template<Memo<CodeBlock>>,
    /// Runs when a person presses the box of a task, with its marker: the place of the `[ ]` or `[x]` in [`source`](Self::source), and whether the text has it ticked. The box shows what the text says, so it is ticked once the application writes the other into its place. `None` (the default) leaves every box to be read and not pressed.
    #[props(some, default)]
    pub on_task: Option<Handler<fn(TaskMarker)>>,
}

let tokens = memo(MarkdownTokens::current);
let document = {
    let (source, streaming) = (props.source.clone(), props.streaming.clone());
    let read = RefCell::new(MarkdownDocument::default());
    memo(move || {
        let mut read = read.borrow_mut();
        match streaming.get() {
            true => read.stream(&source.get()),
            false => read.follow(&source.get()),
        }
        Rc::clone(read.blocks())
    })
};
let anchors = props.anchors;
let root: RwSignal<Option<telar::NodeId>> = signal(None);
let resolve = Resolve(props.resolve);
let citations = Citations {
    template: props.citation,
    is_citation: props.is_citation,
};
let is_cited = move |link: &Link, outline: &Outline| {
    let destination = resolve.destination(link, |name| outline.has_title(name));
    destination.is_some_and(|destination| citations.take(link, &destination))
};
let drawing = Drawing {
    languages: Rc::new(props.languages.clone()),
    line_numbers: props.line_numbers,
    heading_level: props.heading_level,
    anchors,
    in_rows: false,
    resolve,
    pictures: Pictures(props.image_source),
    citations,
    fences: Fences {
        template: props.code_block,
        is_own: props.is_own_code_block,
        action: props.code_action,
    },
    on_task: props.on_task,
    outline: memo(move || {
        document.with(|blocks| Rc::new(Outline::of(blocks, anchors, is_cited)))
    }),
    root: root.read_only(),
};
let has_notes = drawing.outline;
let viewport = props.virtualized.then(use_scroll_viewport).flatten();
let teller = props.announced.then(Teller::new);
let said = teller.as_ref().map(|teller| teller.said());
let is_silent = {
    let (streaming, teller) = (props.streaming.clone(), teller.clone());
    move || streaming.get() || teller.as_ref().is_some_and(|teller| teller.speaks())
};
if let Some(teller) = teller {
    let (streaming, outline) = (props.streaming.clone(), drawing.outline);
    effect(move || {
        document.with(|blocks| {
            outline.with(|outline| teller.follow(blocks, streaming.get(), outline));
        });
    });
}

[view]
col align:stretch min_width:0 gap:$tokens.gap() selectable:$props.selectable track_node_id:root silent:(is_silent())
    if let Some(viewport) = viewport
        blocks_in_view blocks:$document drawing:(drawing.clone()) viewport:viewport
    else
        blocks blocks:$document drawing:(drawing.clone())
    if $has_notes.notes.len() > 0
        notes drawing:(drawing.clone())
    if let Some(said) = said
        box role:status absolute announces:$said
