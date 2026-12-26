//! What Rust code names, read by parsing it.
//!
//! Every value in `[view]` is Rust, and the closures emitted around one clone in what it reads from the scope around it: the names in it that are *free*, bound by the surrounding scope rather than by the code itself.
//!
//! They are found by parsing with `syn`, because scanning the text for a word cannot tell a binding from a field, a method, or a path segment: with a local named `x`, `seat(&desk, id).x` would look like a use of it, and the emitted clone would be a compile error against generated code.

use std::collections::HashSet;

use proc_macro2::{Ident, Spacing, TokenStream, TokenTree};
use syn::punctuated::Punctuated;
use syn::visit::Visit;

use crate::lexer::ident_positions;

/// The free identifiers of `expr` — every single-segment path it names that it does not itself bind — or `None` when the text is not a Rust expression.
///
/// `None` is not a failure to report: an attribute value can be half-written mid-keystroke, and a caller that cannot parse falls back to its own scan rather than dropping a capture the closure needs.
pub(crate) fn free_idents(expr: &str) -> Option<Vec<String>> {
    Fallback::forced(|| {
        let parsed: syn::Expr = syn::parse_str(expr).ok()?;
        let mut walk = ScopeWalk::new();
        walk.visit_expr(&parsed);
        Some(walk.free)
    })
}

/// Parses with proc-macro2's own lexer for the length of one call.
///
/// The transpiler runs inside the `app!` proc macro, where proc-macro2 hands `parse_str` to *rustc's* lexer — and rustc reports a lexer error by emitting it, not by returning it. So a `.rsx` holding `stroke_width:'0 0 2 0'` or a sentence with an `I"` in it aborted the build with a diagnostic about the macro call, from a parse whose only purpose was to ask a question and accept "I don't know" for an answer. Forced to the fallback, the same parse returns `Err` and the caller takes its other branch.
///
/// Restored on drop, so the generated code `app!` parses back at the end keeps the compiler's real spans.
pub(crate) struct Fallback;

impl Fallback {
    pub(crate) fn forced<T>(parse: impl FnOnce() -> T) -> T {
        let _guard = Fallback;
        proc_macro2::fallback::force();
        parse()
    }
}

impl Drop for Fallback {
    fn drop(&mut self) {
        // Every text parsed is kept, for a span to say where it stands, until told that none will ask again.
        proc_macro2::extra::invalidate_current_thread_spans();
        proc_macro2::fallback::unforce();
    }
}

fn unraw_str(name: &str) -> &str {
    name.strip_prefix("r#").unwrap_or(name)
}

fn unraw(ident: &Ident) -> String {
    unraw_str(&ident.to_string()).to_string()
}

/// Every name a pattern introduces. `syn` gives a `PatIdent` for each one, including inside tuples, slices and struct patterns, so the walk is the whole of it — short of a match guard, whose expression binds nothing. It gives one for a constant or a bare variant such as `None` too, told apart as the compiler's lints have everyone write them: by their capital.
pub(crate) fn pattern_bindings(pat: &syn::Pat) -> Vec<&Ident> {
    struct Binder<'ast>(Vec<&'ast Ident>);
    impl<'ast> Visit<'ast> for Binder<'ast> {
        fn visit_pat_ident(&mut self, pat: &'ast syn::PatIdent) {
            let names_a_constant = pat.ident.to_string().starts_with(char::is_uppercase);
            if !names_a_constant {
                self.0.push(&pat.ident);
            }
            syn::visit::visit_pat_ident(self, pat);
        }

        fn visit_pat_guard(&mut self, pat: &'ast syn::PatGuard) {
            self.visit_pat(&pat.pat);
        }
    }
    let mut binder = Binder(Vec::new());
    binder.visit_pat(pat);
    binder.0
}

/// The names `items` declares that an expression could name as a value: each `fn`, `const` and `static`, and each name a `use` brings in. Nothing when the text is not a run of items.
pub(crate) fn item_value_names(items: &str) -> Vec<String> {
    fn imported(tree: &syn::UseTree, names: &mut Vec<String>) {
        match tree {
            syn::UseTree::Path(path) => imported(&path.tree, names),
            syn::UseTree::Name(name) => names.push(unraw(&name.ident)),
            syn::UseTree::Rename(rename) => names.push(unraw(&rename.rename)),
            syn::UseTree::Group(group) => group.items.iter().for_each(|tree| imported(tree, names)),
            syn::UseTree::Glob(_) => {}
        }
    }
    let Ok(file) = Fallback::forced(|| syn::parse_file(items)) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for item in &file.items {
        match item {
            syn::Item::Fn(item) => names.push(unraw(&item.sig.ident)),
            syn::Item::Const(item) => names.push(unraw(&item.ident)),
            syn::Item::Static(item) => names.push(unraw(&item.ident)),
            syn::Item::Use(item) => imported(&item.tree, &mut names),
            _ => {}
        }
    }
    names
}

/// The names an `if` condition binds, `if let Some(note) = $props.note` binding `note`: none where it is no Rust once its reads are written bare.
pub fn condition_bindings(condition: &str) -> Vec<String> {
    in_condition(condition, |lets| {
        let bound = lets
            .iter()
            .flat_map(|binding| pattern_bindings(&binding.pat));
        each_once(bound)
    })
}

/// Where what the first `let` of an `if` condition takes apart begins, past its `=`; `None` for a condition with none.
pub fn condition_value(condition: &str) -> Option<usize> {
    in_condition(condition, |lets| {
        Some(lets.first()?.eq_token.span.byte_range().end)
    })
}

/// What `read` makes of the `let`s `condition` chains.
fn in_condition<T: Default>(condition: &str, read: impl FnOnce(&[&syn::ExprLet]) -> T) -> T {
    fn collect<'a>(expr: &'a syn::Expr, lets: &mut Vec<&'a syn::ExprLet>) {
        match expr {
            syn::Expr::Let(binding) => lets.push(binding),
            syn::Expr::Binary(chain) if matches!(chain.op, syn::BinOp::And(_)) => {
                collect(&chain.left, lets);
                collect(&chain.right, lets);
            }
            _ => {}
        }
    }
    // A read is a `$` before a name, which is no Rust; a space for it keeps every byte where it was.
    let bare = condition.replace('$', " ");
    Fallback::forced(|| {
        let Ok(expr) = syn::parse_str::<syn::Expr>(&bare) else {
            return T::default();
        };
        let mut lets = Vec::new();
        collect(&expr, &mut lets);
        read(&lets)
    })
}

/// The names of `idents`, each once, in the order they come.
fn each_once<'a>(idents: impl Iterator<Item = &'a Ident>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for ident in idents {
        if !names.iter().any(|name| ident == name) {
            names.push(ident.to_string());
        }
    }
    names
}

/// The names the pattern of a `match` arm, a loop or a `with:` binds: none when the text is no pattern.
pub fn arm_bindings(pattern: &str) -> Vec<String> {
    let arm = format!("{} => ()", pattern.replace('$', " "));
    Fallback::forced(|| {
        syn::parse_str::<syn::Arm>(&arm)
            .map(|arm| each_once(pattern_bindings(&arm.pat).into_iter()))
            .unwrap_or_default()
    })
}

/// Whether `expr` is a Rust expression that works its value out rather than writing it: any but a literal alone, whose suffix may be a misspelled unit.
pub(crate) fn is_computed_expr(expr: &str) -> bool {
    Fallback::forced(|| syn::parse_str::<syn::Expr>(expr))
        .is_ok_and(|parsed| !matches!(parsed, syn::Expr::Lit(_)))
}

/// Whether `expr` is fixed once the program is compiled: number literals, and constants by their `SCREAMING_CASE` path, under arithmetic, negation, casts and parentheses. A value like that can never answer differently, so it needs nothing to re-read it.
pub(crate) fn is_const_expr(expr: &str) -> bool {
    fn fixed(expr: &syn::Expr) -> bool {
        match expr {
            syn::Expr::Lit(lit) => matches!(lit.lit, syn::Lit::Int(_) | syn::Lit::Float(_)),
            syn::Expr::Path(path) => {
                path.qself.is_none()
                    && path.path.segments.last().is_some_and(|segment| {
                        let name = segment.ident.to_string();
                        segment.arguments.is_none()
                            && name.chars().any(|c| c.is_ascii_uppercase())
                            && name
                                .chars()
                                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                    })
            }
            syn::Expr::Binary(binary) => {
                matches!(
                    binary.op,
                    syn::BinOp::Add(_)
                        | syn::BinOp::Sub(_)
                        | syn::BinOp::Mul(_)
                        | syn::BinOp::Div(_)
                        | syn::BinOp::Rem(_)
                ) && fixed(&binary.left)
                    && fixed(&binary.right)
            }
            syn::Expr::Unary(unary) => matches!(unary.op, syn::UnOp::Neg(_)) && fixed(&unary.expr),
            syn::Expr::Paren(inner) => fixed(&inner.expr),
            syn::Expr::Group(inner) => fixed(&inner.expr),
            syn::Expr::Cast(cast) => fixed(&cast.expr),
            _ => false,
        }
    }
    Fallback::forced(|| syn::parse_str::<syn::Expr>(expr))
        .ok()
        .is_some_and(|parsed| fixed(&parsed))
}

/// Whether `expr` is fixed once the program is compiled, of any type: what [`is_const_expr`] counts, any other literal, a constant or a variant by its capital, and a variant or a struct holding only those (`Role::Heading(HeadingLevel::Two)`).
pub(crate) fn is_fixed_expr(expr: &str) -> bool {
    fn fixed(expr: &syn::Expr) -> bool {
        match expr {
            syn::Expr::Lit(_) => true,
            syn::Expr::Path(path) => path.path.segments.last().is_some_and(|segment| {
                segment.arguments.is_none()
                    && segment.ident.to_string().starts_with(char::is_uppercase)
            }),
            syn::Expr::Call(call) => fixed(&call.func) && call.args.iter().all(fixed),
            syn::Expr::Struct(built) => {
                built.rest.is_none() && built.fields.iter().all(|field| fixed(&field.expr))
            }
            syn::Expr::Paren(inner) => fixed(&inner.expr),
            syn::Expr::Group(inner) => fixed(&inner.expr),
            _ => false,
        }
    }
    is_const_expr(expr)
        || Fallback::forced(|| syn::parse_str::<syn::Expr>(expr))
            .ok()
            .is_some_and(|parsed| fixed(&parsed))
}

/// Whether `expr`, its `$` reads as written, is one expression in a pair of parentheses rather than a tuple.
pub(crate) fn is_parenthesized(expr: &str) -> bool {
    let read = expr.replace('$', " ");
    Fallback::forced(|| syn::parse_str::<syn::Expr>(&read))
        .is_ok_and(|parsed| matches!(parsed, syn::Expr::Paren(_)))
}

/// The expressions of `list`, what stands between the parens of a call, each trimmed and with where it begins. A comma is taken for one between two of them only where what stands before it is an expression, so those of a closure's parameters and of a type's arguments split nothing.
pub(crate) fn arguments(list: &str) -> Vec<(usize, &str)> {
    let parses = |written: &str| {
        let read = written.replace('$', " ");
        Fallback::forced(|| syn::parse_str::<syn::Expr>(&read)).is_ok()
    };
    let mut depth = 0i32;
    let mut commas = Vec::new();
    for (at, byte) in crate::lexer::code_bytes(list, 0) {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => commas.push(at),
            _ => {}
        }
    }
    let mut parts = Vec::new();
    let mut from = 0;
    for &at in commas.iter().chain(std::iter::once(&list.len())) {
        let part = &list[from..at];
        let last = at == list.len();
        if part.trim().is_empty() || !(last || parses(part)) {
            continue;
        }
        parts.push((from + part.len() - part.trim_start().len(), part.trim()));
        from = at + 1;
    }
    parts
}

/// Whether `expr` is a name or a field of one (`anchor`, `props.anchor`): a value handed over as it is, with nothing worked out.
pub(crate) fn is_place(expr: &str) -> bool {
    fn place(expr: &syn::Expr) -> bool {
        match expr {
            syn::Expr::Path(_) => true,
            syn::Expr::Field(field) => place(&field.base),
            _ => false,
        }
    }
    Fallback::forced(|| syn::parse_str::<syn::Expr>(expr))
        .ok()
        .is_some_and(|parsed| place(&parsed))
}

/// Whether `expr` names something beginning with `prefix` where working `expr` out runs it: outside every closure in it. An `expr` that does not parse, and a macro's tokens, count as naming what their text holds.
pub(crate) fn names_outside_closures(expr: &str, prefix: &str) -> bool {
    struct Named<'a> {
        prefix: &'a str,
        found: bool,
    }
    impl<'ast> Visit<'ast> for Named<'_> {
        fn visit_expr_closure(&mut self, _: &'ast syn::ExprClosure) {}

        fn visit_ident(&mut self, ident: &'ast Ident) {
            self.found |= ident.to_string().starts_with(self.prefix);
        }

        fn visit_macro(&mut self, mac: &'ast syn::Macro) {
            self.found |= mac.tokens.to_string().contains(self.prefix);
        }
    }
    let Ok(parsed) = Fallback::forced(|| syn::parse_str::<syn::Expr>(expr)) else {
        return expr.contains(prefix);
    };
    let mut named = Named {
        prefix,
        found: false,
    };
    named.visit_expr(&parsed);
    named.found
}

/// Every field place rooted at the binding `root` that `code` reads, as byte ranges: `props.entry.file` in `open(props.entry.file)`, `props.items` in `props.items.len()`. A place is what a Rust 2021 closure captures, so it is what has to be copied in for the closure to leave the rest of `root` alone. A bare `root` is no place: there is no field to take.
pub(crate) fn field_places(code: &str, root: &str) -> Vec<(usize, usize)> {
    let bytes = code.as_bytes();
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    ident_positions(code, root)
        .filter(|&at| {
            let before = code[..at].trim_end();
            !before.ends_with('.') && !before.ends_with("::")
        })
        .filter_map(|at| {
            let mut end = at + root.len();
            let mut place_end = None;
            loop {
                let mut dot = end;
                while bytes.get(dot).is_some_and(u8::is_ascii_whitespace) {
                    dot += 1;
                }
                if bytes.get(dot) != Some(&b'.') || bytes.get(dot + 1) == Some(&b'.') {
                    break;
                }
                let mut name = dot + 1;
                while bytes.get(name).is_some_and(u8::is_ascii_whitespace) {
                    name += 1;
                }
                let name_end = name + bytes[name..].iter().take_while(|&&b| is_ident(b)).count();
                if name_end == name {
                    break;
                }
                let mut after = name_end;
                while bytes.get(after).is_some_and(u8::is_ascii_whitespace) {
                    after += 1;
                }
                if matches!(bytes.get(after), Some(b'(')) || code[after..].starts_with("::") {
                    break;
                }
                end = name_end;
                place_end = Some(end);
            }
            place_end.map(|end| (at, end))
        })
        .collect()
}

/// A place as written, with the whitespace a formatter may leave around its dots taken out, so two spellings of one place compare equal.
pub(crate) fn place_text(code: &str) -> String {
    code.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Walks Rust code collecting every identifier it reads from the scope around it.
struct ScopeWalk {
    /// One frame per binding scope, innermost last: a closure's parameters, a block's `let`s.
    bound: Vec<HashSet<String>>,
    /// Each once, in the order first read.
    free: Vec<String>,
}

impl ScopeWalk {
    fn new() -> Self {
        Self {
            bound: vec![HashSet::new()],
            free: Vec::new(),
        }
    }

    fn report(&mut self, ident: &Ident) {
        let name = unraw(ident);
        if self.bound.iter().any(|frame| frame.contains(&name)) {
            return;
        }
        let written = ident.to_string();
        if !self.free.contains(&written) {
            self.free.push(written);
        }
    }

    fn scoped(&mut self, f: impl FnOnce(&mut Self)) {
        self.bound.push(HashSet::new());
        f(self);
        self.bound.pop();
    }

    fn bind_pattern(&mut self, pat: &syn::Pat) {
        for ident in pattern_bindings(pat) {
            let name = unraw(ident);
            if let Some(frame) = self.bound.last_mut() {
                frame.insert(name);
            }
        }
    }

    /// A macro's tokens are not Rust until the macro says what they are, so they are read the ways macros most often use them: arguments like `format!`'s, where `name = value` names a parameter rather than a binding; statements; and, failing both, any identifier that is not a field, a path segment or another macro.
    fn visit_macro_tokens(&mut self, mac: &syn::Macro) {
        if let Ok(args) =
            mac.parse_body_with(Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated)
        {
            for arg in &args {
                match arg {
                    syn::Expr::Assign(named) if single_ident(&named.left).is_some() => {
                        self.visit_expr(&named.right);
                    }
                    other => self.visit_expr(other),
                }
            }
        } else if let Ok(stmts) = mac.parse_body_with(syn::Block::parse_within) {
            self.scoped(|this| {
                for stmt in &stmts {
                    this.visit_stmt(stmt);
                }
            });
        } else {
            self.visit_token_stream(mac.tokens.clone());
        }
        self.visit_format_captures(mac);
    }

    /// `format!("{x}")` reads `x` without naming it anywhere a parser looks — but only in a macro whose string really is a format string, and only where the call does not pass an `x = …` of its own.
    fn visit_format_captures(&mut self, mac: &syn::Macro) {
        let Some(at) = mac
            .path
            .segments
            .last()
            .and_then(|segment| format_string_at(&segment.ident.to_string()))
        else {
            return;
        };
        let args = top_level_args(mac.tokens.clone());
        let lone_string = |arg: &Vec<TokenTree>| match arg.as_slice() {
            [TokenTree::Literal(literal)] => {
                syn::parse2::<syn::LitStr>(TokenTree::Literal(literal.clone()).into()).ok()
            }
            _ => None,
        };
        let format = match at {
            FormatAt::Arg(index) => args.get(index).and_then(lone_string),
            FormatAt::FirstString => args.iter().find_map(lone_string),
        };
        let Some(format) = format else {
            return;
        };
        let explicit: Vec<String> = args
            .iter()
            .filter_map(|arg| match arg.as_slice() {
                [TokenTree::Ident(name), TokenTree::Punct(eq), ..]
                    if eq.as_char() == '=' && eq.spacing() == Spacing::Alone =>
                {
                    Some(unraw(name))
                }
                _ => None,
            })
            .collect();
        for name in implicit_format_args(&format.value()) {
            let Ok(ident) = syn::parse_str::<Ident>(name) else {
                continue;
            };
            if !explicit.contains(&unraw(&ident)) {
                self.report(&ident);
            }
        }
    }

    fn visit_token_stream(&mut self, tokens: TokenStream) {
        let tokens: Vec<TokenTree> = tokens.into_iter().collect();
        for (i, token) in tokens.iter().enumerate() {
            match token {
                TokenTree::Group(group) => self.visit_token_stream(group.stream()),
                TokenTree::Ident(ident) if names_a_value(&tokens, i) => self.report(ident),
                _ => {}
            }
        }
    }
}

fn single_ident(expr: &syn::Expr) -> Option<&Ident> {
    match expr {
        syn::Expr::Path(path) if path.qself.is_none() => path.path.get_ident(),
        _ => None,
    }
}

enum FormatAt {
    Arg(usize),
    /// `tracing` and `log` put fields and `target:` ahead of the message, so it is the first argument that is a string and nothing else.
    FirstString,
}

fn format_string_at(macro_name: &str) -> Option<FormatAt> {
    Some(match macro_name {
        "format" | "format_args" | "print" | "println" | "eprint" | "eprintln" | "panic"
        | "unreachable" | "todo" | "unimplemented" | "anyhow" | "bail" | "format_err" => {
            FormatAt::Arg(0)
        }
        "write" | "writeln" | "assert" | "debug_assert" | "ensure" => FormatAt::Arg(1),
        "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne" => FormatAt::Arg(2),
        "trace" | "debug" | "info" | "warn" | "error" | "event" => FormatAt::FirstString,
        _ => return None,
    })
}

fn top_level_args(tokens: TokenStream) -> Vec<Vec<TokenTree>> {
    let mut args = vec![Vec::new()];
    for token in tokens {
        match &token {
            TokenTree::Punct(p) if p.as_char() == ',' => args.push(Vec::new()),
            _ => args.last_mut().expect("starts with one").push(token),
        }
    }
    args.retain(|arg| !arg.is_empty());
    args
}

/// The names a format string captures from scope: `{x}`, `{x:?}`, and a `x$` width or precision. `{{` is a brace, and `{0}`/`{}` are positional.
fn implicit_format_args(format: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = format;
    while let Some(open) = rest.find('{') {
        let inside = &rest[open + 1..];
        if let Some(after_escape) = inside.strip_prefix('{') {
            rest = after_escape;
            continue;
        }
        let Some(close) = inside.find('}') else {
            break;
        };
        let (arg, spec) = inside[..close]
            .split_once(':')
            .unwrap_or((&inside[..close], ""));
        if !arg.trim().is_empty() {
            names.push(arg.trim());
        }
        let mut start = None;
        for (i, ch) in spec.char_indices() {
            match start {
                None if ch == '_' || ch.is_alphabetic() => start = Some(i),
                Some(from) if !(ch == '_' || ch.is_alphanumeric()) => {
                    if ch == '$' {
                        names.push(&spec[from..i]);
                    }
                    start = None;
                }
                _ => {}
            }
        }
        rest = &inside[close + 1..];
    }
    names
}

fn names_a_value(tokens: &[TokenTree], i: usize) -> bool {
    let punct = |j: Option<usize>| match j.and_then(|j| tokens.get(j)) {
        Some(TokenTree::Punct(p)) => Some(p.as_char()),
        _ => None,
    };
    let before = |n: usize| punct(i.checked_sub(n));
    let after = |n: usize| punct(Some(i + n));
    let field = before(1) == Some('.') && before(2) != Some('.');
    let path_segment = (before(1) == Some(':') && before(2) == Some(':'))
        || (after(1) == Some(':') && after(2) == Some(':'));
    let macro_name =
        after(1) == Some('!') && matches!(tokens.get(i + 2), Some(TokenTree::Group(_)));
    !(field || path_segment || macro_name)
}

impl<'ast> Visit<'ast> for ScopeWalk {
    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        // A multi-segment path names an item, never a local.
        if node.qself.is_none()
            && let Some(ident) = node.path.get_ident()
        {
            self.report(ident);
        }
        syn::visit::visit_expr_path(self, node);
    }

    /// `a.x` names `a`; `x` is a field of whatever `a` is.
    fn visit_expr_field(&mut self, node: &'ast syn::ExprField) {
        self.visit_expr(&node.base);
    }

    /// `a.f(b)` names `a` and `b`; `f` is a method resolved against `a`'s type.
    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        self.visit_expr(&node.receiver);
        for arg in &node.args {
            self.visit_expr(arg);
        }
    }

    /// `S { x: v }` names `v`; `x` is a field of `S`. `S { x }` names `x` in both roles at once.
    fn visit_expr_struct(&mut self, node: &'ast syn::ExprStruct) {
        for field in &node.fields {
            self.visit_expr(&field.expr);
        }
        if let Some(rest) = &node.rest {
            self.visit_expr(rest);
        }
    }

    fn visit_expr_closure(&mut self, node: &'ast syn::ExprClosure) {
        self.scoped(|this| {
            for input in &node.inputs {
                this.bind_pattern(input);
            }
            this.visit_expr(&node.body);
        });
    }

    /// A block binds as it goes: a `let` is in scope for the statements after it, not before.
    fn visit_block(&mut self, node: &'ast syn::Block) {
        self.scoped(|this| {
            for stmt in &node.stmts {
                this.visit_stmt(stmt);
            }
        });
    }

    fn visit_local(&mut self, node: &'ast syn::Local) {
        if let Some(init) = &node.init {
            self.visit_expr(&init.expr);
            if let Some((_, diverge)) = &init.diverge {
                self.visit_expr(diverge);
            }
        }
        self.bind_pattern(&node.pat);
    }

    /// A `let` in a condition binds into the scope the condition opened — the `if` body, the `while` body, the rest of a let chain.
    fn visit_expr_let(&mut self, node: &'ast syn::ExprLet) {
        self.visit_expr(&node.expr);
        self.bind_pattern(&node.pat);
    }

    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        self.scoped(|this| {
            this.visit_expr(&node.cond);
            this.visit_block(&node.then_branch);
        });
        if let Some((_, otherwise)) = &node.else_branch {
            self.visit_expr(otherwise);
        }
    }

    fn visit_expr_while(&mut self, node: &'ast syn::ExprWhile) {
        self.scoped(|this| {
            this.visit_expr(&node.cond);
            this.visit_block(&node.body);
        });
    }

    fn visit_arm(&mut self, node: &'ast syn::Arm) {
        self.scoped(|this| {
            this.bind_pattern(&node.pat);
            if let syn::Pat::Guard(guarded) = &node.pat {
                this.visit_expr(&guarded.guard);
            }
            this.visit_expr(&node.body);
        });
    }

    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        self.visit_expr(&node.expr);
        self.scoped(|this| {
            this.bind_pattern(&node.pat);
            this.visit_block(&node.body);
        });
    }

    /// A nested `fn`, `impl` or `const` cannot see the locals around it, so nothing in it reads them.
    fn visit_item(&mut self, _: &'ast syn::Item) {}

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        self.visit_macro_tokens(node);
    }
}

#[cfg(test)]
#[path = "rust.test.rs"]
mod tests;
