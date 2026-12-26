//! Generates the body of the component function from the `[view]` section.

mod accessible;
mod component;
mod container;
mod control_flow;
mod input;
mod interp;
mod lazy;
mod look;
mod mask;
mod media;
pub(crate) mod named;
mod outlet;
mod path;
mod scroll;
mod signals;
mod style_helpers;
mod text;

use std::collections::HashMap;
use std::fmt::Write;

use telar_parser::{Element, ForBlock, StyleClass, ViewNode};

use self::style_helpers::HostAxis;
use crate::lexer::contains_ident;
use crate::registry::ValueKind;
use crate::theme_access::ThemeAccess;
pub(crate) use component::props_type;
pub(crate) use signals::{is_paint_key, substitute_reads, view_let_names};
use telar_project::{AssetContext, AssetKind};

/// Sentinel comment lines that bracket each view node's generated code with the `.rsx` line it came from. They are emitted into the view body during generation and stripped by [`resolve_source_map`] in the transpiler, which turns them into the per-line origin map. The prefix is deliberately un-generatable by normal codegen so it can never collide with real output.
const SRC_PUSH: &str = "//@RSX@PUSH:";
const SRC_POP: &str = "//@RSX@POP";

/// Inline marker emitted immediately before a verbatim `[view]` Rust expression (interpolation `{expr}`, `if`/`let` expressions, closure attr values). Stripped by [`resolve_source_map`], which records the byte position where the expression begins in the generated body, so the analyzer can map a `.rsx` cursor inside the expression onto the generated Rust. Payload: `<rsx_start>:<len>`, the source byte offset and length of the fragment, which is byte-identical in source and output.
const SRC_EXPR_OPEN: &str = "/*@RSX@EXPR:";
const SRC_EXPR_CLOSE: &str = "@*/";

/// Inline marker emitted immediately before the name a shadow binding declares — the `let x = x.clone();` the clone pass writes so a `move` closure can capture without consuming. Stripped by [`resolve_source_map`], which records where the shadow is declared in the generated body. Payload: the name of the source binding it stands for, which is what a rename has to reach through it. Only the transpiler knows the two are the same symbol; rust-analyzer sees two bindings and is right to.
const SRC_SHADOW_OPEN: &str = "/*@RSX@SHADOW:";

/// Builds an [`SRC_SHADOW_OPEN`] marker for a shadow of the source binding `name`.
pub(super) fn shadow_marker(name: &str) -> String {
    format!("{SRC_SHADOW_OPEN}{name}{SRC_EXPR_CLOSE}")
}

/// Builds an [`SRC_EXPR_OPEN`] marker for a verbatim expression at source byte offset `rsx_start` spanning `len` bytes.
pub(crate) fn expr_marker(rsx_start: usize, len: usize) -> String {
    format!("{SRC_EXPR_OPEN}{rsx_start}:{len}{SRC_EXPR_CLOSE}")
}

/// `code` attributed to the 1-based `.rsx` `line`, for [`resolve_source_map`] to map back.
pub(crate) fn on_source_line(line: usize, code: &str) -> String {
    format!("{SRC_PUSH}{}\n{code}\n{SRC_POP}", line.saturating_sub(1))
}

/// Wraps `emit`'s code in `SRC_PUSH`/`SRC_POP` markers carrying the 0-based `.rsx` `line`.
fn wrap_source_markers(emit: ChildEmit, line: usize) -> ChildEmit {
    let src0 = line.saturating_sub(1);
    emit.map_code(|code| format!("{SRC_PUSH}{src0}\n{code}\n{SRC_POP}"))
}

/// The resolved view body: real lines (each with its origin `.rsx` line) plus the byte spans of the verbatim Rust expressions it contains.
pub(crate) struct ResolvedView {
    pub lines: Vec<(String, Option<u32>)>,
    /// Per expression: `(byte offset within the streamed body, rsx_start, len)`. The streamed body is the lines joined with `\n` (each line followed by a newline), matching how `transpile` appends them, so a caller adds the body's start offset in the final file to get the generated offset.
    pub expr_spans: Vec<(usize, u32, u32)>,
    /// Per shadow binding: `(byte offset within the streamed body of the name it declares, the source binding it stands for)`.
    pub shadows: Vec<(usize, String)>,
}

/// Strips the source markers from a generated view body, returning each real line paired with the `.rsx` line it originated from (a stack tracks nesting, so a node's own lines map to itself and its children's lines map to the children), the verbatim-expression byte spans, and the shadow bindings. Lines outside any marker (root boilerplate) map to `None`.
pub(crate) fn resolve_source_map(marked: &str) -> ResolvedView {
    let mut stack: Vec<u32> = Vec::new();
    let mut lines = Vec::new();
    let mut expr_spans = Vec::new();
    let mut shadows = Vec::new();
    let mut body_len = 0usize;
    for line in marked.split('\n') {
        if let Some(rest) = line.strip_prefix(SRC_PUSH) {
            if let Ok(n) = rest.parse::<u32>() {
                stack.push(n);
            }
        } else if line == SRC_POP {
            stack.pop();
        } else {
            let stripped = strip_markers(line, body_len);
            expr_spans.extend(stripped.expr_spans);
            shadows.extend(stripped.shadows);
            body_len += stripped.clean.len() + 1;
            lines.push((stripped.clean, stack.last().copied()));
        }
    }
    ResolvedView {
        lines,
        expr_spans,
        shadows,
    }
}

/// Removes the inline markers from a single output `line`, returning the cleaned line plus what each marker described. `base` is the body byte offset of this line's start; a marker sits exactly where the thing it describes begins, so that thing's offset is `base + <cleaned bytes emitted so far>`.
/// One line with its markers removed, alongside what each of them described.
struct StrippedLine {
    clean: String,
    expr_spans: Vec<(usize, u32, u32)>,
    shadows: Vec<(usize, String)>,
}

fn strip_markers(line: &str, base: usize) -> StrippedLine {
    let mut out = String::with_capacity(line.len());
    let mut spans = Vec::new();
    let mut shadows = Vec::new();
    let mut rest = line;
    loop {
        // Whichever comes first, so the running offset of the cleaned text stays right for both kinds.
        let (open, is_expr) = match (rest.find(SRC_EXPR_OPEN), rest.find(SRC_SHADOW_OPEN)) {
            (Some(expr), Some(shadow)) => match expr < shadow {
                true => (expr, true),
                false => (shadow, false),
            },
            (Some(expr), None) => (expr, true),
            (None, Some(shadow)) => (shadow, false),
            (None, None) => break,
        };
        out.push_str(&rest[..open]);
        let opener = match is_expr {
            true => SRC_EXPR_OPEN,
            false => SRC_SHADOW_OPEN,
        };
        let after_open = &rest[open + opener.len()..];
        let Some(close) = after_open.find(SRC_EXPR_CLOSE) else {
            out.push_str(rest);
            return StrippedLine {
                clean: out,
                expr_spans: spans,
                shadows,
            };
        };
        let payload = &after_open[..close];
        match is_expr {
            true => {
                if let Some((rsx_start, len)) = payload.split_once(':')
                    && let (Ok(rsx_start), Ok(len)) = (rsx_start.parse::<u32>(), len.parse::<u32>())
                {
                    spans.push((base + out.len(), rsx_start, len));
                }
            }
            false => shadows.push((base + out.len(), payload.to_string())),
        }
        rest = &after_open[close + SRC_EXPR_CLOSE.len()..];
    }
    out.push_str(rest);
    StrippedLine {
        clean: out,
        expr_spans: spans,
        shadows,
    }
}

/// How a container collects its children: a `children![...]` literal (all static, no control flow), a `Vec<Box<dyn LayoutItem>>` mutated by static control flow, or a `Vec<ChildSlot>` when a reactive fragment is among the siblings (so it and the statics reconcile into the same node — the transparent `for`/`if`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChildMode {
    Literal,
    Vec,
    Slots,
}

/// The child accumulator currently in scope: what a child emitted here, or the body of an `if`/`for`, writes into.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChildSink {
    /// A `children![...]` literal, which nothing pushes into.
    Literal,
    /// `__children`, a `Vec<Box<dyn LayoutItem>>`.
    Items,
    /// `__slots`, a `Vec<ChildSlot>`, which a reactive region joins as a transparent fragment.
    Slots,
    /// `__m`, the sink of a prop's content written as markup, which a child joins through the call that names it, so the prop's type decides what it builds.
    Markup,
    /// `__m`, the sink of a paragraph's runs, written as markup is, which holds a `span` as a run and anything else as a box among the words.
    Runs,
}

impl ChildSink {
    /// The variable a `Vec` sink is bound to, and whether it holds `ChildSlot`s; `None` for a sink that is no `Vec`.
    fn vec(self) -> Option<(&'static str, bool)> {
        match self {
            Self::Items => Some(("__children", false)),
            Self::Slots => Some(("__slots", true)),
            Self::Literal | Self::Markup | Self::Runs => None,
        }
    }
}

/// Whether a node forces its parent into slot mode: an `if`, `for` or `match` may turn out, when it is built, to read state, and then it is a transparent fragment, which only the `ChildSlot`/`from_slots` path can host.
pub(crate) fn forces_fragment(node: &ViewNode) -> bool {
    match node {
        ViewNode::ForBlock(_) | ViewNode::IfBlock(_) | ViewNode::MatchBlock(_) => true,
        ViewNode::Placement(placement) => placement.body.iter().any(forces_fragment),
        ViewNode::Element(_) | ViewNode::LetStmt(_) | ViewNode::Comment(_) => false,
    }
}

/// A piece of generated child code together with how it contributes to a parent's child collection.
pub(crate) enum ChildEmit {
    /// A simple widget bound to `name`, pushable directly.
    Simple { name: String, code: String },
    /// Control flow (`if`/`for`) that mutates a child vector in place.
    Dynamic { code: String },
    /// A reactive `for`/`if` region bound to `name` as a `ChildSlot::Dynamic` (a transparent fragment that reconciles into the host container's node). Forces the parent to collect `ChildSlot`s and build via `from_slots`, so the region's items are real siblings of the static children.
    Fragment { name: String, code: String },
}

impl ChildEmit {
    /// Rewrites the generated code, keeping whatever kind of child this is.
    fn map_code(self, f: impl FnOnce(String) -> String) -> Self {
        match self {
            ChildEmit::Simple { name, code } => ChildEmit::Simple {
                name,
                code: f(code),
            },
            ChildEmit::Dynamic { code } => ChildEmit::Dynamic { code: f(code) },
            ChildEmit::Fragment { name, code } => ChildEmit::Fragment {
                name,
                code: f(code),
            },
        }
    }
}

/// Collapses a set of already-bound widget `names` into a single content expression: an empty column for none, the lone widget for one, or a `Container::column` wrapping all of them for several. Shared by `generate_root` (which boxes the result as the view's return value) and `emit_scroll`'s static branch (`LayoutScrollArea` takes a single content item).
fn wrap_as_single_content(names: &[String]) -> String {
    match names {
        [] => "Container::column(children![])?".to_string(),
        [only] => only.clone(),
        _ => format!("Container::column(children![{}])?", names.join(", ")),
    }
}

/// Emits Rust for a view tree, carrying the scope every node is generated against.
pub struct ViewGen<'a> {
    /// Declared style classes, used to validate class references in elements.
    classes: &'a [StyleClass],
    /// Per-widget-type variable counters, keyed by the descriptive prefix.
    counters: HashMap<String, usize>,
    /// Identifiers the `[logic]` zone binds: what the closures the view emits capture, and so may have to copy rather than move — see [`crate::signal_scan::scan_locals`].
    locals: Vec<String>,
    /// Indentation depth (in 4-space units) for the current emission scope.
    indent: usize,
    /// What the enclosing loops, `if let`s and `match` arms bind, cloned per closure like signals: a binding there is often a borrow, and a widget closure needs `'static` captures.
    loop_variables: Vec<String>,
    /// What the enclosing placements of named views bind, a subset of [`Self::loop_variables`], each with how many snippets of the view read it: bound once for them all, so handing it to one may take it from another.
    placed_params: Vec<(String, usize)>,
    /// How many loops enclose the node being emitted. [`Self::loop_variables`] also holds what an `if let` or a `match` arm binds, which is copied into a closure the same way but built only once.
    loop_depth: usize,
    /// What the enclosing loops bind, a subset of [`Self::loop_variables`]: a value bound once per item, which a prop passing it on has to copy.
    loop_bound: Vec<String>,
    /// Monotonic counter for the hoisted `__transition_N` animation handles.
    transition_count: usize,
    /// The package's baked asset artifact, which a static `svg`/`image` `src:"path"` resolves against. `None` (e.g. an in-memory transpile with no package to anchor it) makes such a `src:` yield a `compile_error!`.
    assets: Option<&'a AssetContext>,
    /// Stack of child accumulators (see [`ChildSink`]); the top is the one an emitted `if`/`for` body pushes into. Pushed before a container's children are emitted, popped after.
    child_sinks: Vec<ChildSink>,
    /// How many rebuilding regions enclose the node being emitted: reactive branch and item closures, and the `Children` recipes a component call hands over. Non-zero means the code being generated may run more than once for the same content, which is what makes a one-shot `widget` reference unsound there — see [`ViewGen::in_reactive_region`].
    reactive_depth: usize,
    /// Whether each enclosing container lays its children out horizontally. A boxed reactive region reads the top to build its own node the same way round — an `if`/`for` inside a `row` runs horizontally.
    host_rows: Vec<HostAxis>,
    /// The in-scope binding holding the enclosing scroll's live viewport, when the node being emitted sits inside one that exposed it. `VirtualList` needs it to know which rows are on screen, and only a `scroll` can supply it — so a `virtual` loop outside one is an error rather than a surprise at runtime.
    scroll_viewport: Option<String>,
    /// The loop that is all a prop's content written as markup holds, when it is one: a `virtual` loop anywhere else stands beside something, which a holder that windows one loop as all it holds refuses.
    sole_markup_loop: Option<*const ForBlock>,
    /// What a `$theme` read compiles to: the `theme` handle, or in a library the shared tokens.
    theme_access: ThemeAccess,
    /// The root component call of the preview being emitted, which reads its literal attributes as args and logs its callbacks.
    preview_root: Option<PreviewRoot<'a>>,
    /// The component a preview's body is previewing, whose every call logs its callbacks in the preview's action log.
    previewed: Option<&'a str>,
    reads: ViewReads,
    /// What the file binds that no scope tracks while the view is emitted: its items' names and every view `let`'s, wherever it is in scope. A bare word naming one is that binding, not a word of the vocabulary.
    bindings: Vec<String>,
    /// Where each line of the `.rsx` begins, so an attribute on a continuation line reports its error on that line rather than the element's first.
    line_starts: Vec<usize>,
}

/// How many snippets of the view read each `[logic]` binding, and which `props` places each snippet reads: what tells a closure that consuming a capture would take it from another reader.
#[derive(Default)]
pub(crate) struct ViewReads {
    locals: HashMap<String, usize>,
    props_places: Vec<Vec<String>>,
}

impl ViewReads {
    fn of(
        nodes: &[ViewNode],
        locals: &[String],
        theme: ThemeAccess,
        classes: &[StyleClass],
    ) -> Self {
        let mut reads = Self::default();
        for snippet in signals::subtree_snippets(nodes, classes) {
            let free = crate::rust::free_idents(&substitute_reads(&snippet, theme));
            for local in locals {
                let named = match &free {
                    Some(free) => free.contains(local),
                    None => contains_ident(&snippet, local),
                };
                if named {
                    *reads.locals.entry(local.clone()).or_default() += 1;
                }
            }
            reads.props_places.push(
                crate::rust::field_places(&snippet, "props")
                    .into_iter()
                    .map(|(start, end)| crate::rust::place_text(&snippet[start..end]))
                    .collect(),
            );
        }
        reads
    }

    fn local(&self, name: &str) -> usize {
        self.locals.get(name).copied().unwrap_or(0)
    }

    /// Snippets reading `place`, a place inside it or one it lies inside: any of them is a reader moving `place` would take from.
    fn place(&self, place: &str) -> usize {
        let overlaps = |other: &String| {
            other == place
                || other.starts_with(&format!("{place}."))
                || place.starts_with(&format!("{other}."))
        };
        self.props_places
            .iter()
            .filter(|places| places.iter().any(overlaps))
            .count()
    }
}

/// A preview's root component call, by identity, and whether its literal attributes are args or `args:none` opted out.
pub(crate) struct PreviewRoot<'a> {
    element: &'a Element,
    implicit_args: bool,
}

impl<'a> ViewGen<'a> {
    pub fn new(classes: &'a [StyleClass], assets: Option<&'a AssetContext>) -> Self {
        Self {
            classes,
            counters: HashMap::new(),
            locals: Vec::new(),
            indent: 1,
            loop_variables: Vec::new(),
            placed_params: Vec::new(),
            loop_depth: 0,
            loop_bound: Vec::new(),
            transition_count: 0,
            assets,
            child_sinks: Vec::new(),
            host_rows: Vec::new(),
            reactive_depth: 0,
            scroll_viewport: None,
            sole_markup_loop: None,
            theme_access: ThemeAccess::Handle,
            preview_root: None,
            previewed: None,
            reads: ViewReads::default(),
            bindings: Vec::new(),
            line_starts: Vec::new(),
        }
    }

    /// The one test for whether code the view emits must copy a capture rather than consume it: it sits in a rebuilding region, which may run again, a loop builds it once per item, or another of `readers` still reads what it names.
    pub(super) fn must_copy_capture(&self, readers: usize) -> bool {
        self.in_reactive_region() || self.loop_depth > 0 || readers > 1
    }

    /// Whether the node being emitted sits inside a rebuilding region, i.e. inside code that may build the same content again after the region has disposed it.
    pub(super) fn in_reactive_region(&self) -> bool {
        self.reactive_depth > 0
    }

    /// Runs `emit` with the reactive region marked, so anything emitted inside knows it may be rebuilt.
    pub(super) fn in_reactive<R>(&mut self, emit: impl FnOnce(&mut Self) -> R) -> R {
        self.reactive_depth += 1;
        let result = emit(self);
        self.reactive_depth -= 1;
        result
    }

    /// Which way the container the node being emitted sits directly inside lays its children out.
    pub(super) fn host_axis(&self) -> HostAxis {
        self.host_rows.last().copied().unwrap_or(HostAxis::Column)
    }

    /// Runs `emit` with `axis` recorded as the enclosing container's axis.
    pub(super) fn within_host<R>(
        &mut self,
        axis: HostAxis,
        emit: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.host_rows.push(axis);
        let result = emit(self);
        self.host_rows.pop();
        result
    }

    /// Runs `emit` with a child-accumulator context in scope, so `if`/`for` bodies emitted inside push into the right `Vec` in the right shape.
    fn with_child_sink<R>(&mut self, mode: ChildMode, emit: impl FnOnce(&mut Self) -> R) -> R {
        let sink = match mode {
            ChildMode::Literal => ChildSink::Literal,
            ChildMode::Vec => ChildSink::Items,
            ChildMode::Slots => ChildSink::Slots,
        };
        self.within_sink(sink, emit)
    }

    /// Runs `emit` with `sink` the accumulator in scope. A `children![...]` literal is pushed too, so a component call inside a `row` that a recipe holds is not taken for one of the recipe's own.
    fn within_sink<R>(&mut self, sink: ChildSink, emit: impl FnOnce(&mut Self) -> R) -> R {
        self.child_sinks.push(sink);
        let result = emit(self);
        self.child_sinks.pop();
        result
    }

    /// Whether what is emitted now writes into `__m`, a sink written as markup is.
    pub(super) fn in_markup(&self) -> bool {
        self.in_runs() || self.child_sinks.last() == Some(&ChildSink::Markup)
    }

    /// Whether what is emitted now is one of a paragraph's runs.
    pub(super) fn in_runs(&self) -> bool {
        self.child_sinks.last() == Some(&ChildSink::Runs)
    }

    /// Emits a push of static widget `name` into the current child accumulator, in its shape: a bare `box_item` for a vec sink, wrapped in `ChildSlot::stat` for a slot sink, handed as a node to a markup sink.
    fn push_static_child(&self, code: &mut String, pad: &str, name: &str) {
        match self.child_sinks.last() {
            Some(ChildSink::Slots) => {
                let _ = writeln!(
                    code,
                    "{pad}__slots.push(ChildSlot::stat(box_item({name})));"
                );
            }
            Some(ChildSink::Items) => {
                let _ = writeln!(code, "{pad}__children.push(box_item({name}));");
            }
            Some(ChildSink::Markup | ChildSink::Runs) => {
                let _ = writeln!(
                    code,
                    "{pad}::telar::__markup::MarkupNode::node(__m, {name});"
                );
            }
            Some(ChildSink::Literal) | None => {}
        }
    }

    /// Emits a push of a reactive fragment `name` (a `ChildSlot::Dynamic`) into the current slot sink.
    fn push_fragment_child(&self, code: &mut String, pad: &str, name: &str) {
        if let Some((var, _)) = self.child_sinks.last().and_then(|sink| sink.vec()) {
            let _ = writeln!(code, "{pad}{var}.push({name});");
        }
    }

    /// Whether the child accumulator in scope hosts `ChildSlot`s — i.e. a reactive `for`/`if` here can be a transparent fragment. Outside a slot host (a bare root, overlay/scroll) it is boxed in a node of its own.
    fn in_slot_host(&self) -> bool {
        self.child_sinks.last() == Some(&ChildSink::Slots)
    }

    /// The child-collection mode a container/branch with these AST children needs.
    fn child_mode(children: &[ViewNode]) -> ChildMode {
        if children.iter().any(forces_fragment) {
            ChildMode::Slots
        } else if children.iter().any(forces_child_vec) {
            ChildMode::Vec
        } else {
            ChildMode::Literal
        }
    }

    /// Attaches the names the `[logic]` zone binds, so a bare identifier in the view reaches them before the theme. A preview has no logic zone and so passes none.
    pub(crate) fn with_locals(mut self, locals: Vec<String>) -> Self {
        self.locals = locals;
        self
    }

    pub(crate) fn with_source(mut self, source: &str) -> Self {
        self.line_starts = std::iter::once(0)
            .chain(source.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        self
    }

    /// `error` on the line `attr` is written on, or as it is where the attribute has no place in this file (a class's).
    fn on_attr_line(&self, attr: &telar_parser::Attr, error: String) -> String {
        match attr.value_start {
            0 => error,
            start => {
                let line = self.line_starts.partition_point(|&begins| begins <= start);
                format!("{}\n", on_source_line(line, error.trim_end()))
            }
        }
    }

    pub(crate) fn with_theme_access(mut self, theme_access: ThemeAccess) -> Self {
        self.theme_access = theme_access;
        self
    }

    /// Attaches what the file binds beyond `[logic]`'s `let`s, see [`Self::is_vocabulary_word`].
    pub(crate) fn with_file_bindings(mut self, bindings: Vec<String>) -> Self {
        self.bindings = bindings;
        self
    }

    /// Names the component a preview's body previews: every call to it logs its callbacks in the preview's action log, as a Rust preview's calls to its component do.
    pub(crate) fn with_previewed(mut self, component: &'a str) -> Self {
        self.previewed = Some(component);
        self
    }

    /// Marks `element` as the root component call of a preview's body: unless `implicit_args` is off, it reads each of [`Self::implicit_args`] through the preview's args.
    pub(crate) fn with_preview_root(mut self, element: &'a Element, implicit_args: bool) -> Self {
        self.preview_root = Some(PreviewRoot {
            element,
            implicit_args,
        });
        self
    }

    /// Whether `name` is a binding the logic zone made.
    pub(super) fn is_local(&self, name: &str) -> bool {
        self.locals.iter().any(|local| local == name)
    }

    /// Whether `value`, written on a component call, is a word of the shared vocabulary (`size:small`): a bare lowercase identifier that no binding of the file is named. A `.rsx` cannot see the prop's type, so whether the word is one the prop takes is rustc's to say, on the line that wrote it.
    pub(crate) fn is_vocabulary_word(&self, value: &str) -> bool {
        value.starts_with(|c: char| c.is_ascii_lowercase())
            && telar_project::is_plain_identifier(value)
            && !self.is_local(value)
            && !self.loop_variables.iter().any(|bound| bound == value)
            && !self.bindings.iter().any(|bound| bound == value)
    }

    fn next_variable_name(&mut self, tag: &str) -> String {
        let prefix = match AssetKind::for_tag(tag) {
            Some(kind) => kind.var_prefix(),
            None => match tag {
                "text" => "text",
                "col" => "col",
                "row" => "row",
                "box" => "sbox",
                "overlay" => "overlay",
                "layer" => "layer",
                "lazy" => "lazy",
                "input" => "input",
                "path" => "path",
                "canvas" => "canvas",
                "outlet" => "outlet",
                _ => "node",
            },
        };
        let count = self.counters.entry(prefix.to_string()).or_insert(0);
        let name = format!("__{prefix}_{count}");
        *count += 1;
        name
    }

    fn indent_str(&self) -> String {
        "    ".repeat(self.indent)
    }

    /// Generates the full view body and returns the final `Ok(Box::new(...))` expression.
    pub fn generate_root(&mut self, nodes: &[ViewNode]) -> String {
        let looks_written = look::written_out(nodes);
        let nodes = looks_written.as_deref().unwrap_or(nodes);
        self.reads = ViewReads::of(nodes, &self.locals, self.theme_access, self.classes);
        // Returned directly so the branch is the component root: an injected column would trap a `row align:stretch` at content height.
        if let Some(root) = self.emit_root_branch(nodes) {
            return root;
        }

        let mut out = String::new();
        let mode = Self::child_mode(nodes);

        // Roots of a fragment or static control flow have no container to attach to, so wrap them in one.
        if mode != ChildMode::Literal {
            let child_emits: Vec<ChildEmit> =
                self.with_child_sink(mode, |g| nodes.iter().map(|n| g.emit_node(n)).collect());
            let pad = self.indent_str();
            let expr = self.emit_children_collection(&mut out, &child_emits, &pad, mode);
            let content = if mode == ChildMode::Slots {
                format!("Container::from_slots(LayoutStyle::new().flex_column(), {expr})?")
            } else {
                format!("Container::column({expr})?")
            };
            let _ = write!(out, "{pad}Ok(Box::new({content}))");
            return out;
        }

        let mut roots = Vec::new();
        for node in nodes {
            match self.emit_node(node) {
                ChildEmit::Simple { name, code } => {
                    out.push_str(&code);
                    out.push('\n');
                    roots.push(name);
                }
                ChildEmit::Dynamic { code } | ChildEmit::Fragment { code, .. } => {
                    out.push_str(&code);
                    out.push('\n');
                }
            }
        }

        let pad = self.indent_str();
        let content = wrap_as_single_content(&roots);
        let _ = write!(out, "{pad}Ok(Box::new({content}))");

        out
    }

    /// The root an `if` standing alone is, whether written there or by the named view placed there alone.
    fn emit_root_branch(&mut self, nodes: &[ViewNode]) -> Option<String> {
        match nodes {
            [ViewNode::IfBlock(block)] => {
                let root = self.emit_root_if(block);
                Some(on_source_line(block.line, &root))
            }
            [ViewNode::Placement(placement)] => {
                let bound = self.placement_bindings(placement);
                let root =
                    self.within_placement(placement, |g| g.emit_root_branch(&placement.body))?;
                let pad = self.indent_str();
                let root = format!("{pad}{{\n{bound}\n{root}\n{pad}}}");
                Some(on_source_line(placement.line, &root))
            }
            _ => None,
        }
    }

    fn emit_node(&mut self, node: &ViewNode) -> ChildEmit {
        let emit = match node {
            ViewNode::Element(el) if self.in_runs() && el.tag == "span" => self.emit_span(el),
            ViewNode::Element(el) if self.in_markup() && is_component_tag(&el.tag) => {
                self.emit_markup_call(el)
            }
            ViewNode::Element(el) => {
                let emit = self.emit_element(el);
                let emit = self.accessible_tail(el, emit);
                let emit = self.clip_tail(el, emit);
                self.theme_scope(el, emit)
            }
            ViewNode::LetStmt(stmt) => ChildEmit::Dynamic {
                code: format!(
                    "{}{}{};",
                    self.indent_str(),
                    expr_marker(stmt.source_start, stmt.source.len()),
                    stmt.source
                ),
            },
            ViewNode::IfBlock(block) => self.emit_if(block),
            ViewNode::ForBlock(block) => self.emit_for(block),
            ViewNode::MatchBlock(block) => self.emit_match(block),
            ViewNode::Placement(placement) => self.emit_placement(placement),
            // The generated file is what a diagnostic points at, so a note is worth as much there as in the `.rsx`.
            ViewNode::Comment(text) => ChildEmit::Dynamic {
                code: format!("{}{text}", self.indent_str()),
            },
        };
        // Nested nodes nest their own markers; a `let` has no line of its own and inherits the enclosing node's.
        match node {
            ViewNode::Element(el) => wrap_source_markers(emit, el.line),
            ViewNode::IfBlock(block) => wrap_source_markers(emit, block.line),
            ViewNode::ForBlock(block) => wrap_source_markers(emit, block.line),
            ViewNode::MatchBlock(block) => wrap_source_markers(emit, block.line),
            ViewNode::Placement(placement) => wrap_source_markers(emit, placement.line),
            ViewNode::LetStmt(_) | ViewNode::Comment(_) => emit,
        }
    }

    /// Wraps a node's widget in a [`ClippedItem`] when it carries `clip`, cutting its rendered output to the shape the value names.
    ///
    /// `clip` on its own is `Clip::both()`, which cuts along the corner the box paints, read every frame so a theme, its own `radius:` and a caller's amendment of its paint reshape the cut; a box that paints nothing cuts square. A value is a `Clip` expression, so `clip:Clip::x()` cuts the left and right edges only — the thing CSS cannot say, since `overflow: hidden` on one axis forces the other out of `visible` — and `clip:(Clip::both().rounded(8.0))` cuts at a radius of its own.
    ///
    /// A written shape is followed as it reads, and may yield a `Clip`, an `Option<Clip>` or a `bool`: `clip:$cut` stops and starts cutting without rebuilding what it wraps.
    fn clip_tail(&mut self, el: &Element, emit: ChildEmit) -> ChildEmit {
        let Some(attr) = el.attributes.iter().find(|a| a.key == "clip") else {
            return emit;
        };
        let shape = match attr.value.text().trim() {
            "" => "Clip::both()",
            expr => redundant_parens(expr).unwrap_or(expr),
        };
        match emit {
            ChildEmit::Simple { name, code } => {
                let pad = self.indent_str();
                let wrapped = self.next_variable_name("clipped");
                let clipped = if !attr.value.text().trim().is_empty() {
                    let read = self.owning(
                        &[shape],
                        &format!("move || {}", substitute_reads(shape, self.theme_access)),
                    );
                    format!("ClippedItem::following(box_item({name}), {read})")
                } else {
                    format!("ClippedItem::new(box_item({name}), {shape})")
                };
                let code = format!("{code}\n{pad}let {wrapped} = {clipped};");
                ChildEmit::Simple {
                    name: wrapped,
                    code,
                }
            }
            // A control-flow block has no attributes and a fragment no single node, so neither is reachable.
            other => other,
        }
    }

    /// Names any attribute a built-in tag does not accept, instead of mapping it to a builder call that does nothing. It checks the same table the analyzer completes from, so an attribute the editor never suggests is now one the build refuses too — before this, `cols:` on a plain `box` compiled and did nothing. Component tags are exempt: their keys are `Props` fields, which rustc already checks.
    fn unknown_attr_errors(&self, el: &Element) -> String {
        let allowed = crate::registry::tag_attr_keys(&el.tag);
        if allowed.is_empty() {
            return String::new();
        }
        let pad = self.indent_str();
        el.attributes
            .iter()
            .filter(|attr| !allowed.contains(&attr.key.as_str()))
            .filter(|attr| !(matches!(el.tag.as_str(), "children" | "outlet")
                && component::is_placeholder_operand(attr)))
            .filter(|attr| attr.key != crate::registry::WITH_ATTR)
            .map(|attr| {
                let message = match attr.key.as_str() {
                    "surface" => format!(
                        "`surface:` amends the paint of a `box`, `row`, `col` or `grid`, and `{}` is none of them",
                        el.tag
                    ),
                    crate::registry::LOOK_ATTR => format!(
                        "`look:` paints a `box`, `row`, `col` or `grid`, and `{}` is none of them",
                        el.tag
                    ),
                    crate::registry::A11Y_LABEL_ATTR if el.tag == "image" => {
                        "an `image` is named by its `alt:`, the words that also stand in for it where it cannot be had".to_string()
                    }
                    "label" if allowed.contains(&crate::registry::A11Y_LABEL_ATTR) => format!(
                        "`label:` on `{}` is spelled `a11y_label:`: it is the name assistive technology reads, and `label` is always a component's visible text",
                        el.tag
                    ),
                    crate::registry::FORMER_LANG_ATTR => crate::registry::former_lang_error(&el.tag),
                    key => not_an_attribute(&el.tag, key, &allowed),
                };
                self.on_attr_line(attr, format!("{pad}compile_error!({message:?});\n"))
            })
            .collect()
    }

    /// Names any attribute whose value its key cannot mean, instead of dropping the property or quietly substituting a default for it.
    ///
    /// The counterpart to [`Self::unknown_attr_errors`]: that one rejects a key the tag does not have, this one rejects a value the key does not take. Between them the language stops being strict about keys and silent about values — before this, `align:center` laid out unaligned and `fit:covr` fitted the other way, both with nothing to point at.
    fn value_errors(&self, el: &Element) -> String {
        let builtin = crate::registry::is_builtin_tag(&el.tag);
        let pad = self.indent_str();
        el.attributes
            .iter()
            .filter(|attr| builtin || crate::registry::is_component_instance_attr(&attr.key))
            .filter_map(|attr| {
                let refused = (!builtin && attr.key == "role")
                    .then(|| crate::registry::refused_component_role(attr.value.text()))
                    .flatten();
                refused
                    .or_else(|| self.refused_value(&el.tag, attr))
                    .map(|message| {
                        self.on_attr_line(attr, format!("{pad}compile_error!({message:?});\n"))
                    })
            })
            .collect()
    }

    /// Why `attr`'s value is not one `tag` takes there, a class list aside, whose own values are judged where the class is.
    fn refused_value(&self, tag: &str, attr: &telar_parser::Attr) -> Option<String> {
        if component::class_list(&attr.value).is_some() {
            return None;
        }
        let value = attr.value.text();
        gradient_error(tag, &attr.key, value)
            .or_else(|| value_error(tag, &attr.key, value, self.theme_access))
    }
}

/// Why `value` is not one `tag`'s `key` takes, or `None` when it is (or when the key takes anything). Shared by an inline attribute and a `[style]` class property, so a value refused on one line is refused on the other.
pub(crate) fn value_error(tag: &str, key: &str, value: &str, theme: ThemeAccess) -> Option<String> {
    let value = value.trim();
    if let Some(message) = text_read_error(tag, key, value, theme) {
        return Some(message);
    }
    if let Some(crate::registry::StateRead::Refused(instead)) =
        crate::registry::attr_spec(tag, key).map(|spec| spec.state)
        && signals::reads_as_worked_out(value)
    {
        return Some(format!(
            "`{key}:` is taken when the `{tag}` is built, so it cannot follow the state `{value}` reads: {instead}"
        ));
    }
    let refused_as_layout = || match crate::style::layout_prop_call(key, value, theme) {
        crate::style::PropCall::Invalid(message) => Some(message),
        _ => None,
    };
    let Some(kind) = crate::registry::value_kind(tag, key) else {
        return refused_as_layout();
    };
    match kind {
        // Only a flag key carries the empty spelling, so a valueless `align` is caught here too.
        ValueKind::Keywords(table) => crate::style::keyword(key, value, table).err(),
        ValueKind::KeywordsOrNumber(table) => {
            crate::style::keyword_or_number(key, value, table, theme).err()
        }
        ValueKind::KeywordsOrExpression(table) => {
            crate::style::keyword_or_expression(key, value, table, theme).err()
        }
        ValueKind::Number if value == "content" && !crate::style::takes_content_size(key) => {
            Some(format!(
                "`{key}:content`: `content` is a size, the content's own, so only `width`, `height` and `basis` take it"
            ))
        }
        ValueKind::Number => crate::style::format_number(value, theme).err(),
        // A yes or a no is whatever rustc can make one of, so there is nothing here to refuse.
        ValueKind::Boolean => None,
        ValueKind::Edges => {
            let tokens = crate::edges::tokens(value);
            let shorthand = crate::edges::SHORTHAND_KEYS.contains(&key);
            let format = match crate::edges::is_radius_key(key) {
                true => crate::style::format_radius,
                false => crate::style::format_number,
            };
            match (tokens.len(), shorthand) {
                (0, _) => Some(format!("`{key}` needs a value")),
                (1, _) | (2..=4, true) => tokens
                    .into_iter()
                    .find_map(|token| format(token, theme).err()),
                (n, true) => Some(format!(
                    "`{key}:{value}` names {n} edges: write one value, or two to four as CSS does"
                )),
                (n, false) => Some(format!(
                    "`{key}:{value}` is {n} values, and `{key}` names its edges with one"
                )),
            }
        }
        ValueKind::Color => crate::style::color(value).err(),
        ValueKind::Columns => refused_as_layout(),
    }
}

/// Why `tag`'s `key` cannot be the gradient `value` is, which only a styled container's `fill` and a `text`'s `color` paint, each over the box it draws. A `[style]` class is written for no tag, so this is judged where an element names it.
fn gradient_error(tag: &str, key: &str, value: &str) -> Option<String> {
    let value = value.trim();
    crate::gradient::split_call(value)?;
    if !matches!(
        crate::registry::value_kind(tag, key),
        Some(ValueKind::Color)
    ) {
        return None;
    }
    let paints = match key {
        "fill" => matches!(tag, "row" | "col" | "grid" | "box"),
        "color" => tag == "text",
        _ => false,
    };
    (!paints).then(|| {
        format!(
            "`{key}:{value}` on `{tag}`: a gradient is a `fill` of a `row`, `col`, `grid` or `box`, or the `color` of a `text`, and `{key}` here takes one color"
        )
    })
}

/// Why a class on a call to the component `tag` cannot paint its `key` with the gradient `value` is: a gradient fills a surface, and a stroke takes one color, as a box's does.
fn amended_gradient_error(tag: &str, key: &str, value: &str) -> Option<String> {
    let value = value.trim();
    crate::gradient::split_call(value)?;
    (key == "stroke").then(|| {
        format!(
            "`{key}:{value}` on `{tag}`: a class on a component strokes its surface with one color; a gradient is its `fill`"
        )
    })
}

/// Why `tag` cannot take `key:value` for the text it reads, which only a box holding text, or a path drawn in it, has. A `[style]` class is written for no tag, so this is judged where an element names it.
fn text_read_error(tag: &str, key: &str, value: &str, theme: ThemeAccess) -> Option<String> {
    let value = value.trim();
    let box_tag = matches!(tag, "row" | "col" | "grid" | "box");
    if signals::reads_box_text(value) && !(box_tag || path::paints_in_its_text(tag, key)) {
        return Some(format!(
            "`{key}:{value}` on `{tag}`: `$text` is the text a `row`, `col`, `grid` or `box` holds, read by any of its attributes, or the text a `path` is drawn in, read by its `fill`, `stroke` and `stroke_width`"
        ));
    }
    if let crate::style::PropCall::Call(call) = crate::style::layout_prop_call(key, value, theme)
        && crate::style::reads_box_text(&call)
        && !box_tag
    {
        return Some(format!(
            "`{key}:{value}` on `{tag}`: a length in `em` or `lh` is one of a box's own text, so only a `row`, `col`, `grid` or `box` takes one"
        ));
    }
    None
}

/// Why `tag`, which takes the keys `allowed`, refuses `key`: the name to write where `key` is one a key it takes once had.
fn not_an_attribute(tag: &str, key: &str, allowed: &[&str]) -> String {
    match crate::registry::former_key(key) {
        Some(now) if allowed.contains(&now) => crate::registry::former_key_error(key, now),
        _ => crate::registry::idle_layout_attr_error(tag, key)
            .unwrap_or_else(|| format!("`{key}` is not an attribute of `{tag}`")),
    }
}

impl ViewGen<'_> {
    /// What is wrong with the classes `el` names: one no `[style]` declares or imports, and, on a tag the view builds, a property the tag does not take or a value it cannot mean there, which the class, written for no tag, could not be judged on.
    pub(super) fn class_messages(&self, el: &Element) -> Vec<String> {
        let mut messages: Vec<String> = el
            .classes
            .iter()
            .cloned()
            .chain(component::part_class_names(el))
            .filter(|name| self.class(name).is_none())
            .map(|name| {
                format!(
                    "no class `@{name}` here: declare it in `[style]`, or `use` it there from the module that makes it `pub`"
                )
            })
            .collect();
        if is_component_tag(&el.tag) {
            let classes = el
                .classes
                .iter()
                .cloned()
                .chain(component::part_class_names(el));
            for class in classes.filter_map(|name| self.class(&name)) {
                for prop in &class.props {
                    if let Some(message) = amended_gradient_error(&el.tag, &prop.key, &prop.value) {
                        messages.push(format!("in `@{}`: {message}", class.name));
                    }
                }
            }
            return messages;
        }
        let allowed = crate::registry::tag_attr_keys(&el.tag);
        for class in el.classes.iter().filter_map(|name| self.class(name)) {
            for prop in &class.props {
                let message = match allowed.is_empty() || allowed.contains(&prop.key.as_str()) {
                    true => text_read_error(&el.tag, &prop.key, &prop.value, self.theme_access)
                        .or_else(|| gradient_error(&el.tag, &prop.key, &prop.value)),
                    false => Some(not_an_attribute(&el.tag, &prop.key, &allowed)),
                };
                if let Some(message) = message {
                    messages.push(format!("in `@{}`: {message}", class.name));
                }
            }
        }
        messages
    }

    fn class_value_errors(&self, el: &Element) -> String {
        let pad = self.indent_str();
        component::class_value_errors(el)
            .into_iter()
            .chain(component::state_key_errors(el))
            .chain(component::former_key_errors(el))
            .chain(component::stray_binding_error(el))
            .chain(self.paintless_part_errors(el))
            .map(|message| format!("{pad}compile_error!({message:?});\n"))
            .collect()
    }

    fn emit_element(&mut self, el: &Element) -> ChildEmit {
        let errors = self.element_errors(el);
        let el = self.with_classes_written(el);
        let emit = match component::without_class_values(&el) {
            Some(stripped) => self.emit_element_inner(&stripped),
            None => self.emit_element_inner(&el),
        };
        if errors.is_empty() {
            return emit;
        }
        emit.map_code(|code| format!("{errors}{code}"))
    }

    /// The `compile_error!`s refusing what `el` writes: classes it names that do not exist or say nothing it takes, attributes its tag does not have, values its keys cannot mean.
    fn element_errors(&self, el: &Element) -> String {
        let pad = self.indent_str();
        let class_errors: String = self
            .class_messages(el)
            .into_iter()
            .map(|message| format!("{pad}compile_error!({message:?});\n"))
            .collect();
        format!(
            "{class_errors}{}{}{}",
            self.class_value_errors(el),
            self.unknown_attr_errors(el),
            self.value_errors(el)
        )
    }

    fn emit_element_inner(&mut self, el: &Element) -> ChildEmit {
        if let Some(kind) = AssetKind::for_tag(&el.tag) {
            return match kind {
                AssetKind::Svg => self.emit_svg(el),
                AssetKind::Image => self.emit_image(el),
                AssetKind::Icon => unreachable!(
                    "an icon is named through a component's prop, never a built-in tag"
                ),
            };
        }
        match el.tag.as_str() {
            "text" => self.emit_text(el),
            "span" => ChildEmit::Simple {
                name: self.next_variable_name("span"),
                code: format!(
                    "{}::core::compile_error!(\"a `span` is a run of a paragraph, so it goes inside a `text`\");",
                    self.indent_str()
                ),
            },
            "col" | "row" | "grid" => self.emit_container(el),
            "box" => self.emit_box(el),
            "overlay" => self.emit_overlay(el),
            "layer" => self.emit_layer(el),
            "lazy" => self.emit_lazy(el),
            "mask" => self.emit_mask(el),
            "outlet" => self.emit_outlet(el),
            "input" => self.emit_input(el),
            "path" => self.emit_path(el),
            "canvas" => self.emit_canvas(el),
            "scroll" => self.emit_scroll(el),
            "children" => self.emit_children_placeholder(el),
            "view" => ChildEmit::Dynamic {
                code: format!(
                    "{}::core::compile_error!(\"a named view is a part of its component, placed inside its `[view]`: a preview draws the component\");",
                    self.indent_str()
                ),
            },
            other => self.emit_component_call(el, other),
        }
    }
}

/// The tags [`ViewGen::emit_element`] builds itself, besides the asset tags; every other tag is a component call.
const BUILT_TAGS: &[&str] = &[
    "text", "span", "col", "row", "grid", "box", "overlay", "layer", "lazy", "mask", "input",
    "path", "canvas", "scroll", "outlet", "children", "view",
];

/// Whether `tag` is a component call rather than a tag the view builds itself.
pub(crate) fn is_component_tag(tag: &str) -> bool {
    AssetKind::for_tag(tag).is_none() && !BUILT_TAGS.contains(&tag)
}

/// Whether a view node must build a mutable `__children` vec rather than a `children![...]` literal: control flow (`if`/`for`/`let`) that mutates the vec in place, or a `children` slot placeholder that splices a runtime `Vec` into it.
pub(crate) fn forces_child_vec(node: &ViewNode) -> bool {
    match node {
        ViewNode::IfBlock(_)
        | ViewNode::ForBlock(_)
        | ViewNode::MatchBlock(_)
        | ViewNode::LetStmt(_) => true,
        ViewNode::Element(el) => el.tag == "children",
        ViewNode::Placement(placement) => {
            named::sole_widget(&placement.body).is_none_or(forces_child_vec)
        }
        // A note builds nothing, so it must not push a sibling list into the vec shape.
        ViewNode::Comment(_) => false,
    }
}

#[cfg(test)]
#[path = "view.test.rs"]
mod tests;

/// What an attribute's value says without the parentheses that only delimit it, and how far into the value it begins.
pub(super) fn unparenthesized(attr: &telar_parser::Attr) -> (&str, usize) {
    let text = attr.value.text().trim();
    match redundant_parens(text) {
        Some(inner) => (inner, 1),
        None => (text, 0),
    }
}

/// The expression inside a redundant paren pair, or `None` when the parens carry meaning.
///
/// `key(expr)` is how the markup delimits a value that would otherwise run to end of line, so the parens are punctuation rather than grammar and emitting them warns `unused_parens` in code the author cannot edit. They are grammar, and stay, around nothing, around a list, and where the first and the last are two pairs, as in `(a) < (b)`. A top-level comma makes a list, except one of a closure's parameters or a type's arguments.
pub(crate) fn redundant_parens(expr: &str) -> Option<&str> {
    let expr = expr.trim();
    let inner = expr.strip_prefix('(')?.strip_suffix(')')?;
    if inner.trim().is_empty() {
        return None;
    }
    let mut depth = 0i32;
    let mut listed = false;
    for (_, byte) in crate::lexer::code_bytes(inner, 0) {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' if depth == 0 => return None,
            b')' | b']' | b'}' => depth -= 1,
            b',' => listed |= depth == 0,
            _ => {}
        }
    }
    (depth == 0 && (!listed || crate::rust::is_parenthesized(expr))).then_some(inner)
}
