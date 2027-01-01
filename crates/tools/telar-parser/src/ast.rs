//! Abstract syntax tree for `.rsx` documents.

use std::ops::Range;

#[derive(Debug, Clone)]
/// A parsed `.rsx`: its logic zone, its style classes, its view tree and its previews.
pub struct RsxDocument {
    /// The leading Rust zone, before any section header.
    pub logic: LogicZone,
    /// The `[style]` section.
    pub style: StyleSection,
    /// The `[view]` section; empty in a `*.preview.rsx`, which holds only previews.
    pub view: ViewSection,
    /// The `[view "name"]` sections after it, each placed with `view name` wherever a node may stand.
    pub named_views: Vec<NamedView>,
    /// The `[previews …]` meta section: at most one, before the first `[preview]`.
    pub previews_meta: Option<PreviewsMeta>,
    /// The `[preview "Name" …]` sections, in source order.
    pub previews: Vec<Preview>,
}

impl RsxDocument {
    /// The trees the component draws: its `[view]`, then each named view, as written.
    pub fn views(&self) -> impl Iterator<Item = &[ViewNode]> {
        let named = self.named_views.iter().map(|view| view.body.as_slice());
        std::iter::once(self.view.nodes.as_slice()).chain(named)
    }
}

/// A `[view "name"]` section: a subtree of the component's view that shares its `[logic]` scope, placed with `view name` wherever a node may stand, each placement building its own: it is how one subtree stands in several places without being written twice. One that says `with:(name: Type, …)` is handed a value of each where it is placed, `view name with:(…)`, in scope for its body alone.
#[derive(Debug, Clone)]
pub struct NamedView {
    /// The name `view name` places it by.
    pub name: String,
    /// The values each placement hands it, in the order they are written.
    pub params: Vec<ViewParam>,
    /// The nodes the section holds, in source order.
    pub body: Vec<ViewNode>,
    /// 1-based `.rsx` line of the `[view "name"]` header.
    pub line: usize,
}

/// A value a named view is handed where it is placed, `value: RwSignal<f32>` in its header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewParam {
    /// The name its body reads the value by.
    pub name: String,
    /// The Rust type it is written with, which the compiler holds each placement to.
    pub ty: String,
    /// Byte offset in the source where `name` begins.
    pub name_start: usize,
    /// Byte offset in the source where `ty` begins.
    pub ty_start: usize,
}

/// A named view that takes values, written out where it is placed.
#[derive(Debug, Clone)]
pub struct Placement {
    /// What the view names the values it is handed.
    pub params: Vec<ViewParam>,
    /// The expression handed for each of `params`, with the byte offset in the source where it begins.
    pub args: Vec<(String, usize)>,
    /// The view's own nodes, which alone see `params`.
    pub body: Vec<ViewNode>,
    /// 1-based `.rsx` line of the placement.
    pub line: usize,
}

/// A `[previews "Group/Title" …]` section: what every preview in the file shares. Its prose body feeds the component's docs page.
#[derive(Debug, Clone)]
pub struct PreviewsMeta {
    /// Where the explorer lists the component (`"Forms/Checkbox"`); `None` leaves that to the component's name.
    pub title: Option<String>,
    /// Header options (`layout:centered`, `matrix:themes`), kept raw: their meaning belongs to the transpiler. A bare flag carries an empty value.
    pub options: Vec<StyleProp>,
    /// The prose under the header, verbatim, without its leading and trailing blank lines.
    pub body: String,
    /// 1-based `.rsx` line of the `[previews …]` header.
    pub line: usize,
}

/// A `[preview "Name" …]` section: a named, standalone view rendered by `cargo telar preview`. Its `body` is ordinary `[view]` markup (typically a single component call with literal props), so any component — including prop-taking ones — can be previewed.
#[derive(Debug, Clone)]
pub struct Preview {
    /// The name the explorer lists the preview under.
    pub name: String,
    /// Header options (`width:360`, `bg:surface`, `args:none`, `dark`), kept raw: their meaning belongs to the transpiler. A bare flag carries an empty value.
    pub options: Vec<StyleProp>,
    /// The `signals(name:default …)` and `args(name:default …)` declarations, in the order the header writes them: what the body reads as `$name`.
    pub args: Vec<ArgDecl>,
    /// The `controls(name:refinement …)` declarations: how the control of each named arg differs from the one its type gets.
    pub controls: Vec<ControlDecl>,
    /// The preview's view markup, rendered standalone.
    pub body: Vec<ViewNode>,
    /// The `[play]` zone written after the body.
    pub play: Option<PlayZone>,
    /// 1-based `.rsx` line of the `[preview …]` header.
    pub line: usize,
}

/// One `name:refinement` declaration of a preview's `controls(…)`: the arg it refines, and the chain written for it, `range(0, 1).step(0.01)`, in the vocabulary of `#[props(control = …)]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlDecl {
    /// The arg the refinement applies to.
    pub name: String,
    /// The refinement chain as written, such as `range(0, 1).step(0.01)`, kept raw.
    pub refinement: String,
}

/// One `name:default` declaration of a preview's `signals(…)` or `args(…)`. The default is read exactly like an attribute value: a quoted one is a string, anything else a Rust expression.
#[derive(Debug, Clone)]
pub struct ArgDecl {
    /// The arg's name, which the body reads as `$name`.
    pub name: String,
    /// Whether the arg is a live signal or a plain value.
    pub kind: ArgKind,
    /// The default as written, read like an attribute value.
    pub default: Value,
    /// Byte offset in the source where the default's text begins, so a rustc error on it maps back to the header.
    pub default_start: usize,
}

/// How the body reads an arg, which its header says by the list it declares it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgKind {
    /// Declared in `signals(…)`: a live signal, two-way with its control, that the body reads as it runs.
    Signal,
    /// Declared in `args(…)`: the arg's value, which a change of its control builds the preview again to hand over, so a prop that takes a plain value can take it.
    Value,
}

/// A `[play]` zone: verbatim Rust run against the preview it follows.
#[derive(Debug, Clone)]
pub struct PlayZone {
    /// The Rust source of the zone, verbatim.
    pub source: String,
    /// 1-based `.rsx` line of the `[play]` header.
    pub line: usize,
    /// 1-based `.rsx` line of the first content line in `source` (0 when the zone is empty), which maps generated Rust back to the `.rsx` as [`LogicZone::start_line`] does.
    pub start_line: usize,
}

/// The leading Rust verbatim zone, captured untouched up to the first section header.
#[derive(Debug, Clone, Default)]
pub struct LogicZone {
    /// The Rust source of the zone, verbatim and untouched.
    pub source: String,
    /// 1-based `.rsx` line of the first content line in `source` (0 when the zone is empty). Lets the transpiler map positions in the generated Rust back to the original `.rsx`.
    pub start_line: usize,
}

/// The `[style]` section: the named property bundles a view reuses, and the ones it brings in from other `.rsx` modules.
#[derive(Debug, Clone, Default)]
pub struct StyleSection {
    /// The `use` lines that bring in classes from other `.rsx` modules.
    pub imports: Vec<StyleImport>,
    /// The classes the section declares, in source order.
    pub classes: Vec<StyleClass>,
}

/// A `use path::to::module::{name, other as alias};` line of `[style]`: classes another `.rsx` declares `pub`, brought into this one.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleImport {
    /// The module's path as written: `crate`, `super` or `self` first, then each module name.
    pub module: Vec<String>,
    /// Which classes the `use` brings in.
    pub items: StyleImportItems,
    /// 1-based `.rsx` line of the `use`.
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
/// What a `use` line of `[style]` names from its module.
pub enum StyleImportItems {
    /// `*`: every class the module makes `pub`.
    Glob,
    /// Specific classes, each optionally renamed.
    Names(Vec<StyleImportName>),
}

#[derive(Debug, Clone, PartialEq)]
/// One `name` or `name as alias` entry of a `use` line.
pub struct StyleImportName {
    /// The class's name in the module it comes from.
    pub name: String,
    /// The `as` rename, when the file writes the class under another name.
    pub alias: Option<String>,
}

impl StyleImportName {
    /// The name this file writes the class as.
    pub fn local(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
}

/// A style class, e.g. `@card` followed by indented property pairs, or an inline `@badge: ...`.
#[derive(Debug, Clone)]
pub struct StyleClass {
    /// The class name, without the `@`.
    pub name: String,
    /// The `key: value` pairs of the class, in source order.
    pub props: Vec<StyleProp>,
    /// 1-based `.rsx` line of the class header.
    pub line: usize,
    /// Written `pub @name`: other `.rsx` modules may `use` it.
    pub public: bool,
}

/// A single `key: value` property within a style class.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleProp {
    /// The property name.
    pub key: String,
    /// The value as written, kept raw.
    pub value: String,
}

/// The `[view]` section: the root list of nodes of the view tree.
#[derive(Debug, Clone, Default)]
pub struct ViewSection {
    /// The root nodes, in source order.
    pub nodes: Vec<ViewNode>,
}

/// A `match <scrutinee> [as <binding>] [key <expr>] [swap]` block: the branching an `if` cannot do, because it extracts a payload from the matched variant and renders a structurally different subtree per arm.
///
/// A `$` in the scrutinee marks it reactive: the arm shown is the one that matches now, and it stays while it goes on matching, the names its pattern binds being readings of what it holds. A plain one chooses its arm once at construction. `binding` names the matched value so `key_expr` can reach it: a key builds the arm again whenever the part of the value it names changes.
#[derive(Debug, Clone)]
pub struct MatchBlock {
    /// The expression matched on, trimmed; a leading `$` marks it reactive.
    pub scrutinee: String,
    /// The `as <name>` clause, in scope for `key_expr` only.
    pub binding: Option<String>,
    /// The `key <expr>` clause that gives the matched value a stable identity, when written.
    pub key_expr: Option<String>,
    /// Whether the header ends in `swap`: the arm that goes is taken out at once, without playing its exit.
    pub swap: bool,
    /// The arms in source order; the first whose pattern matches renders.
    pub arms: Vec<MatchArm>,
    /// 1-based `.rsx` line of the `match` header.
    pub line: usize,
    /// Byte offset in the source where the (trimmed) `scrutinee` begins.
    pub scrutinee_start: usize,
}

/// One arm: a Rust pattern and the nodes it renders. The pattern is kept raw, so a guard (`Ready(x) if x.ok()`) or an or-pattern reaches rustc unchanged.
#[derive(Debug, Clone)]
pub struct MatchArm {
    /// The `//` notes written on their own lines above the pattern, kept so the formatter puts them back. They build nothing.
    pub notes: Vec<String>,
    /// The Rust pattern as written, guard included.
    pub pattern: String,
    /// The nodes the arm renders when its pattern matches.
    pub body: Vec<ViewNode>,
    /// 1-based `.rsx` line of the arm's pattern.
    pub line: usize,
    /// Byte offset where `pattern` begins, so a rustc error on it maps back to this line.
    pub pattern_start: usize,
}

#[derive(Debug, Clone)]
/// One node of the view tree: an element, a control-flow block, a `let`, or a note.
pub enum ViewNode {
    /// An element: a layout container or a leaf widget.
    Element(Element),
    /// An `if` block.
    IfBlock(IfBlock),
    /// A `for` loop.
    ForBlock(ForBlock),
    /// A `match` block.
    MatchBlock(MatchBlock),
    /// A placement of a named view that takes values, written out. The parser leaves a placement as the `view` element it is written as; whoever puts the named views in their places makes this of it.
    Placement(Placement),
    /// A verbatim `let` binding.
    LetStmt(LetStmt),
    /// A `//` note. Kept in the tree rather than discarded at the lexer, so the formatter puts it back where its author left it. Builds nothing.
    Comment(String),
}

/// A verbatim `let` binding in the view, captured as raw Rust source.
#[derive(Debug, Clone)]
pub struct LetStmt {
    /// The Rust `let` statement, verbatim.
    pub source: String,
    /// Byte offset in the source where `source` begins (verbatim Rust `let` statement).
    pub source_start: usize,
}

/// A view element: a layout container or a leaf widget.
#[derive(Debug, Clone)]
pub struct Element {
    /// The element's tag, such as `row` or `text`.
    pub tag: String,
    /// The `.class` names written after the tag, without the dot.
    pub classes: Vec<String>,
    /// The `key:value` attributes, in source order.
    pub attributes: Vec<Attr>,
    /// Indices into `attributes` of those that open a continuation line, so the formatter keeps the header split where its author split it.
    pub continued_at: Vec<usize>,
    /// The quoted text after the tag, when the element has any.
    pub content: Option<QuotedText>,
    /// The nested nodes, written indented beneath the header.
    pub children: Vec<ViewNode>,
    /// 1-based `.rsx` line the header begins on; an attribute on a continuation line sits below it.
    pub line: usize,
    /// Byte offset in the source where the text of `content` begins, past its quote, or the line start when the element has no quoted content. Used to map the Rust in its braces back to source.
    pub content_start: usize,
    /// `true` when the content was written as an i18n key (`text t"nav.title"`): the transpiler emits a catalog lookup instead of a literal string.
    pub content_i18n: bool,
}

/// A string of the markup, de-quoted: its words, with the escapes outside its braces read, around the Rust of each `{…}`, which is as it was written.
#[derive(Debug, Clone, Default)]
pub struct QuotedText {
    text: String,
    code: Vec<TextCode>,
}

/// Where a [`QuotedText`] holds the Rust of one `{…}`.
#[derive(Debug, Clone)]
pub(crate) struct TextCode {
    /// Its bytes within the text.
    pub(crate) bytes: Range<usize>,
    /// How many bytes of the source stand between where the string's text begins and it.
    pub(crate) code_start: usize,
}

/// A piece of a [`QuotedText`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextPart<'a> {
    /// Words, in which `{{` and `}}` each stand for a brace.
    Words(&'a str),
    /// The Rust of a `{…}`, without its braces.
    Code {
        /// The Rust as written.
        rust: &'a str,
        /// How many bytes of the source stand between where the string's text begins, `content_start` or `value_start`, and the Rust.
        offset: usize,
    },
}

impl QuotedText {
    /// A string that is words alone, whatever braces are in it: a name, a key or a preview's default.
    pub fn plain(text: impl Into<String>) -> Self {
        Self::new(text.into(), Vec::new())
    }

    pub(crate) fn new(text: String, code: Vec<TextCode>) -> Self {
        Self { text, code }
    }

    /// The whole text, each `{…}` in it with its braces.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Its pieces, in order, the empty ones left out but for an empty `{}`.
    pub fn parts(&self) -> Vec<TextPart<'_>> {
        let mut parts = Vec::with_capacity(self.code.len() * 2 + 1);
        let mut from = 0;
        for code in &self.code {
            parts.push(TextPart::Words(&self.text[from..code.bytes.start - 1]));
            parts.push(TextPart::Code {
                rust: &self.text[code.bytes.clone()],
                offset: code.code_start,
            });
            from = code.bytes.end + 1;
        }
        parts.push(TextPart::Words(&self.text[from..]));
        parts.retain(|part| *part != TextPart::Words(""));
        parts
    }

    /// The Rust of each `{…}`, in order.
    pub fn code(&self) -> impl Iterator<Item = &str> {
        self.code.iter().map(|code| &self.text[code.bytes.clone()])
    }
}

// What the text says alone: where its Rust stood in the source is positional metadata, as `value_start` is of an attribute.
impl PartialEq for QuotedText {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text && self.code().eq(other.code())
    }
}

/// The form an attribute value was written in, kept rather than flattened back into a string.
///
/// This is syntax, not meaning: `12` is a [`Value::Expr`] whether it sits under `gap` or under `weight`, because what a token means belongs to the key schema and the parser does not own that. What the form does settle is how the text reaches the output — an expression is spliced, a quoted value expands to a `format!`, a directive goes to its own parser — so no consumer re-derives it from the text.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A bare flag (`ghost`): the attribute asserts itself and carries no text.
    Flag,
    /// A Rust expression (`12`, `#3d78fa`, `$sig`, `f(x)`, `(a + b)`), read to the next space at delimiter depth 0 — so a call with arguments, or a parenthesized expression holding spaces, still reads whole.
    Expr(String),
    /// A string literal (`"Save"` or `r"…"`), de-quoted, with the escapes of the former already interpreted. Its own kind because it is *interpolating* sugar: `"Hola {name}"` expands to a `format!`, so the text is a template rather than an expression to splice.
    Quoted(QuotedText),
    /// The text between the balanced parens of the `key(…)` form, which is not Rust at all: `transition(fill 250ms ease_out)` is a clause list with its own parser and `hover_style(fill:$theme.accent)` is a nested attribute list. Reserved for the keys the view parser calls directives; every value takes the colon.
    Directive(String),
}

impl Value {
    /// The value's text, whatever form it was written in. A flag has none, so it reads as `""` — most consumers only want the text and are right not to care how it was delimited.
    pub fn text(&self) -> &str {
        match self {
            Value::Flag => "",
            Value::Expr(text) | Value::Directive(text) => text,
            Value::Quoted(text) => text.as_str(),
        }
    }

    /// Whether the attribute was written as a bare flag, which is the assertion itself: `ghost`, `wrap`, `absolute`. Distinct from a value that merely happens to be empty (`label:""`).
    pub fn is_flag(&self) -> bool {
        matches!(self, Value::Flag)
    }

    /// Whether the text came from a `"…"` literal, so it is the author's data — a template the emitter expands — and never source to read identifiers out of.
    pub fn is_quoted(&self) -> bool {
        matches!(self, Value::Quoted(_))
    }

    /// Whether the author wrote a closure out in place, in either spelling Rust accepts, as opposed to forwarding a handler expression the caller was given. The transpiler wires the two to different builder methods (`.on_press` against `.maybe_on_press`).
    pub fn is_closure(&self) -> bool {
        !self.is_quoted() && starts_closure(self.text().trim())
    }
}

/// A `key:value` attribute on an element. The text is kept raw (closures included) and the [`Value`] variant records which spelling delimited it.
#[derive(Debug, Clone)]
pub struct Attr {
    /// The attribute name.
    pub key: String,
    /// The value in the form it was written, which decides how it reaches the output.
    pub value: Value,
    /// Byte offset in the source where the value's text begins. Lets the transpiler map a closure / pass-through attribute value back to source; excluded from `PartialEq` so it stays positional metadata.
    pub value_start: usize,
}

// Semantic content only: `value_start` is positional metadata, so tests can build `Attr` literals with `value_start: 0` and still match a parsed attribute.
impl PartialEq for Attr {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.value == other.value
    }
}

#[derive(Debug, Clone)]
/// An `if` in the view: its condition, its body, and the else-branch if it has one.
pub struct IfBlock {
    /// The Rust condition, trimmed.
    pub condition: String,
    /// The nodes rendered while the condition holds.
    pub then_branch: Vec<ViewNode>,
    /// The nodes of the `else`, when one is written.
    pub else_branch: Option<Vec<ViewNode>>,
    /// The `//` note written after the `else`.
    pub else_note: Option<String>,
    /// 1-based `.rsx` line of the `if` header, used to map generated code back to source.
    pub line: usize,
    /// Byte offset in the source where the (trimmed) `condition` begins.
    pub condition_start: usize,
}

/// A `for ... in ...` loop block in the view. A `$`-prefixed `iterable`, or any `iterable` with a `key_expr`, marks a reconciled list (re-run + keyed reconciliation); a plain iterable without one is a construction loop, built again as a whole whenever what it read changes. `key_expr` is the optional `key <expr>` clause giving each item a stable identity for reconciliation; without it, a reactive list keys each row on its index. Either way the names of the pattern bind readings of the row's item. `gap_expr` is the optional trailing `gap:<expr>` clause (space between reconciled items), reconciled lists only.
#[derive(Debug, Clone)]
pub struct ForBlock {
    /// The loop pattern bound to each item, such as `item` or `(i, x)`.
    pub pattern: String,
    /// The Rust expression iterated over; a leading `$` marks a reactive list.
    pub iterable: String,
    /// The `key <expr>` clause that gives each item a stable identity.
    pub key_expr: Option<String>,
    /// The trailing `gap:<expr>` clause: the space between reconciled items.
    pub gap_expr: Option<String>,
    /// The `virtual` clause: build only the rows the enclosing scroll viewport shows, instead of every row up front. Opt-in and explicit, because virtualizing needs an enclosing `scroll` and a statement of how tall the rows are — neither is something to infer from a loop that did not ask.
    pub virtual_clause: Option<VirtualClause>,
    /// The nodes built for each item.
    pub body: Vec<ViewNode>,
    /// 1-based `.rsx` line of the `for` header, used to map generated code back to source.
    pub line: usize,
}

impl ForBlock {
    /// What the loop's pattern binds for each row.
    pub fn item(&self) -> LoopItem {
        LoopItem::of(&self.iterable, self.key_expr.as_deref())
    }
}

/// The pieces of a `for` header line, `for <pattern> in <iterable> [key <expr>] [gap:<expr>] [virtual …]`, read without its body.
#[derive(Debug, Clone)]
pub struct ForHeader {
    /// The loop pattern bound to each item.
    pub pattern: String,
    /// The Rust expression iterated over; a leading `$` marks a reactive list.
    pub iterable: String,
    /// The `key <expr>` clause, when one is written.
    pub key_expr: Option<String>,
    /// The trailing `gap:<expr>` clause, when one is written.
    pub gap_expr: Option<String>,
    /// The `virtual` clause, when one is written.
    pub virtual_clause: Option<VirtualClause>,
}

impl ForHeader {
    /// What the loop's pattern binds for each row.
    pub fn item(&self) -> LoopItem {
        LoopItem::of(&self.iterable, self.key_expr.as_deref())
    }
}

/// What a `for` pattern binds for each row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopItem {
    /// A loop with a `key` or over a reading (`$items`) keeps each row while its key, or its place, is there, so each name of its pattern binds a reading of the item, or of the part of it the name takes: a handle the body reads as `$item` and hands on bare.
    Signal,
    /// Any other loop is built as a whole, so its pattern binds the item's value.
    Value,
}

impl LoopItem {
    fn of(iterable: &str, key_expr: Option<&str>) -> Self {
        match (iterable.trim_start().starts_with('$'), key_expr) {
            (false, None) => Self::Value,
            _ => Self::Signal,
        }
    }
}

/// What a `virtual` loop says about its rows. Exactly one of `row_height` (every row the same height, the fast path), `estimated_height` (rows of different heights, measured as they are built) and `over` (a handle its component made, which says it) is set.
#[derive(Debug, Clone, Default)]
pub struct VirtualClause {
    /// The height every row shares, for the fast path.
    pub row_height: Option<String>,
    /// The height assumed for a row before it is measured.
    pub estimated_height: Option<String>,
    /// The `VirtualRows` the loop's rows stand over, made by the component itself.
    pub over: Option<String>,
    /// How many px beyond each edge of the viewport to build.
    pub overscan: Option<String>,
    /// The `$signal` of `Option<VirtualRows>` the loop stores its row handle in.
    pub rows: Option<String>,
    /// The group a row stands in, read over the loop's item as its key is.
    pub group: Option<String>,
    /// The keys of the rows kept built wherever the view is.
    pub keep: Option<String>,
    /// How the rows gained or lost together come and go.
    pub motion: Option<String>,
    /// What a row copies when a selection takes it whole, built or not, read over the loop's item as its key is.
    pub copies: Option<Value>,
}

/// `expr` with one wrapping paren pair removed, or unchanged when the pair is not a wrapper.
///
/// Deliberately no tuple check: the only caller asks whether the content is a closure, and `|x, y| …` has a top-level comma of its own. Stripping `(a, b)` here is harmless, since `a, b` is not a closure either.
fn undelimited(expr: &str) -> &str {
    let Some(inner) = expr.strip_prefix('(').and_then(|e| e.strip_suffix(')')) else {
        return expr;
    };
    let mut depth = 0i32;
    for c in inner.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' if depth == 0 => return expr,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    inner.trim()
}

/// Whether `text` opens a closure written out in place, in either spelling Rust accepts.
///
/// Public because the transpiler asks it of a bare string it is about to wrap: a predicate that recognized
/// only `|…|` there wrapped a `move |…|` a second time, and `move || { move || f() }` builds a closure that
/// returns a closure and never calls `f`. Nothing rejects that — it is what the handler is now — so the
/// button simply stopped answering. One predicate, so the two cannot drift again.
pub fn starts_closure(text: &str) -> bool {
    let text = undelimited(text.trim());
    text.starts_with('|')
        || text
            .strip_prefix("move")
            .is_some_and(|rest| rest.trim_start().starts_with('|'))
}
