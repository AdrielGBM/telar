//! What the Rust of `[logic]` declares, read by parsing it.
//!
//! Everything that asks what a `let` binds asks here, so a pattern means the same written on one line and on several, which is how the formatter leaves a long one.

use std::ops::Range;

use syn::parse::{Parse, ParseStream, Parser};
use syn::spanned::Spanned;
use syn::visit::Visit;

use crate::lexer::{code_bytes, on_one_line, statement_end};
use crate::rust::{Fallback, pattern_bindings};

/// A `let` of some Rust, as far as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LetStatement {
    /// Every name its pattern binds, in the order they are written.
    pub names: Vec<BoundName>,
    /// Whether its pattern is one name, which holds the whole value.
    pub is_one_name: bool,
    /// Whether it is a statement of the code itself rather than of a block or an item in it, so what comes after the code sees what it binds.
    pub is_outermost: bool,
    /// The type written on it, on one line.
    pub annotation: Option<String>,
    /// Where what it is given begins, past its `=`.
    pub value: Option<usize>,
    /// The call its value is, or begins with.
    pub call: Option<HeadCall>,
}

/// A name a pattern binds, and the bytes it is written on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundName {
    /// The name.
    pub name: String,
    /// Where it is written.
    pub at: Range<usize>,
}

/// The call of a function by its path that a value is, `signal(0)`, or that its methods are called on, `signal(0).read_only()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadCall {
    /// The path of the function, without the types written on it nor the `telar::` it may be reached through: `Reactive::of`.
    pub function: String,
    /// The type written on the call, where it is one: `u8` of `signal::<u8>(0)`.
    pub type_argument: Option<String>,
    /// Whether the call is the whole value.
    pub is_whole: bool,
    /// From the function's path to the parenthesis that opens its arguments.
    opening: Range<usize>,
}

/// Every `let` of `code`, at any depth, in the order they are written. A `$` before a name, how a view writes a read, is passed over.
///
/// Code that does not parse, half-written in an editor, answers a statement at a time what it answers whole, and a statement that does not parse itself what its `let` binds as far as its `=`.
pub fn let_statements(code: &str) -> Vec<LetStatement> {
    let code = code.replace('$', " ");
    Fallback::forced(|| {
        let mut read = Reader::default();
        if !read.whole(&code, 0) {
            read.by_statement(&code);
        }
        read.lets
    })
}

/// Every name the `[logic]` zone binds where the view sees it, `props` first, each once.
pub fn logic_bindings(logic: &str) -> Vec<String> {
    // A binding of the generated scope, not of `[logic]`, and one a rebuilding closure must clone rather than move: `#[derive(Props)]` writes the `Clone` that allows it.
    let mut names = vec!["props".to_string()];
    let declared = let_statements(logic)
        .into_iter()
        .filter(|declared| declared.is_outermost)
        .flat_map(|declared| declared.names);
    for bound in declared {
        if !names.contains(&bound.name) {
            names.push(bound.name);
        }
    }
    names
}

/// The `let` that `statement`, a line of `[view]`, is, whether or not a `;` ends it; `None` for any other.
pub fn view_let(statement: &str) -> Option<LetStatement> {
    let statement = statement.trim_end().trim_end_matches(';');
    let_statements(&format!("{statement};"))
        .into_iter()
        .next()
        .filter(|declared| declared.is_outermost)
}

/// `logic` with each `let NAME = signal(VALUE)` in it, at any depth, written `let NAME = telar::signal_auto!(VALUE)`, which every build emits so a signal compiles alike in each. With `keyed_in`, the component fn's name in a hot-reload build, it is `telar::signal_auto!(@key "<keyed_in>::<NAME>", VALUE)`, which `cargo telar dev` snapshots and restores across a swap of the library. A memo is worked out again from its sources, and stays as it is.
///
/// A type the author wrote, `let open: RwSignal<Option<Open>> = signal(None)` or `signal::<Option<Open>>(None)`, goes into the macro as `type …`: it chooses between a serde-backed and a plain signal by the type of the first value, and `None` alone is an `Option<_>` it takes for a serde one before the annotation ever reaches it.
///
/// Every line stays the line it was.
pub(crate) fn with_kept_signals(logic: &str, keyed_in: Option<&str>) -> String {
    let mut kept = logic.to_string();
    for declared in let_statements(logic).iter().rev() {
        let (Some(call), [bound], true) =
            (&declared.call, &declared.names[..], declared.is_one_name)
        else {
            continue;
        };
        if call.function != "signal" {
            continue;
        }
        let annotation = declared.annotation.clone().filter(|_| call.is_whole);
        let type_argument = call.type_argument.as_ref();
        let typed = annotation
            .or_else(|| type_argument.map(|value| format!("telar::RwSignal<{value}>")))
            .map_or(String::new(), |ty| format!("type {ty}, "));
        let keyed = keyed_in.map_or(String::new(), |component| {
            format!("@key \"{component}::{}\", ", bound.name)
        });
        let lines = logic[call.opening.clone()].matches('\n').count();
        kept.replace_range(
            call.opening.clone(),
            &format!("telar::signal_auto!({keyed}{typed}{}", "\n".repeat(lines)),
        );
    }
    kept
}

#[derive(Default)]
struct Reader {
    lets: Vec<LetStatement>,
}

impl Reader {
    /// Reads `code`, which starts at byte `from`, when it is a run of statements.
    fn whole(&mut self, code: &str, from: usize) -> bool {
        let Ok(statements) = syn::Block::parse_within.parse_str(code) else {
            return false;
        };
        // One left at its `=` parses with the `let` after it as its value, a condition no statement takes.
        let is_left_open = |statement: &syn::Stmt| {
            let syn::Stmt::Local(local) = statement else {
                return false;
            };
            let value = local.init.as_ref().map(|init| &*init.expr);
            matches!(value, Some(syn::Expr::Let(_)))
        };
        if statements.iter().any(is_left_open) {
            return false;
        }
        let mut found = Found {
            code,
            from,
            depth: 0,
            lets: &mut self.lets,
        };
        statements
            .iter()
            .for_each(|statement| found.visit_stmt(statement));
        true
    }

    /// Reads `code` one statement at a time, by the lines at its own indentation.
    fn by_statement(&mut self, code: &str) {
        let lines: Vec<&str> = code.lines().collect();
        let start = |line: &str| line.as_ptr() as usize - code.as_ptr() as usize;
        let indent = |line: &str| line.len() - line.trim_start().len();
        let written = lines.iter().filter(|line| !line.trim().is_empty());
        let base = written.map(|line| indent(line)).min().unwrap_or(0);
        let mut at = 0;
        while at < lines.len() {
            if lines[at].trim().is_empty() || indent(lines[at]) != base {
                at += 1;
                continue;
            }
            let end = statement_end(&lines, at);
            let from = start(lines[at]);
            let statement = &code[from..start(lines[end - 1]) + lines[end - 1].len()];
            if self.whole(statement, from) {
                at = end;
                continue;
            }
            self.lets.extend(as_far_as_its_value(statement, from));
            // One with no end takes in the lines after it, and what those declare still stands.
            at += 1;
        }
    }
}

/// The `let` that `statement`, which starts at byte `from` and does not parse, is up to its value.
fn as_far_as_its_value(statement: &str, from: usize) -> Option<LetStatement> {
    struct Head(syn::Pat);
    impl Parse for Head {
        fn parse(input: ParseStream) -> syn::Result<Self> {
            input.call(syn::Attribute::parse_outer)?;
            input.parse::<syn::Token![let]>()?;
            let pat = syn::Pat::parse_single(input)?;
            if !input.peek(syn::Token![:]) {
                return Ok(Self(pat));
            }
            Ok(Self(syn::Pat::Type(syn::PatType {
                attrs: Vec::new(),
                pat: Box::new(pat),
                colon_token: input.parse()?,
                ty: input.parse()?,
            })))
        }
    }
    let assigns = code_bytes(statement, 0).filter(|&(_, byte)| byte == b'=');
    let ends = assigns.map(|(at, _)| at).chain([statement.len()]);
    ends.into_iter().find_map(|end| {
        let head: Head = syn::parse_str(&statement[..end]).ok()?;
        Some(LetStatement {
            value: (end < statement.len()).then_some(from + end + 1),
            ..declared(statement, from, &head.0, true)
        })
    })
}

/// What a `let` of `pat` in `code`, which starts at byte `from`, declares before its value is read.
fn declared(code: &str, from: usize, pat: &syn::Pat, is_outermost: bool) -> LetStatement {
    let (bound, ty) = match pat {
        syn::Pat::Type(typed) => (&*typed.pat, Some(&*typed.ty)),
        pat => (pat, None),
    };
    let names = pattern_bindings(pat)
        .into_iter()
        .map(|ident| BoundName {
            name: ident.to_string(),
            at: moved(ident.span().byte_range(), from),
        })
        .collect();
    LetStatement {
        names,
        is_one_name: matches!(bound, syn::Pat::Ident(name) if name.by_ref.is_none() && name.subpat.is_none()),
        is_outermost,
        annotation: ty.map(|ty| on_one_line(&code[ty.span().byte_range()])),
        value: None,
        call: None,
    }
}

fn moved(range: Range<usize>, by: usize) -> Range<usize> {
    range.start + by..range.end + by
}

/// Collects the `let`s of parsed Rust.
struct Found<'a> {
    code: &'a str,
    from: usize,
    /// How many blocks and items the walk is inside of.
    depth: usize,
    lets: &'a mut Vec<LetStatement>,
}

impl Found<'_> {
    fn head_call(&self, value: &syn::Expr) -> Option<HeadCall> {
        let call = match value {
            syn::Expr::MethodCall(method) => {
                return self.head_call(&method.receiver).map(|call| HeadCall {
                    is_whole: false,
                    ..call
                });
            }
            syn::Expr::Call(call) => call,
            _ => return None,
        };
        let syn::Expr::Path(function) = &*call.func else {
            return None;
        };
        let segments = &function.path.segments;
        let names: Vec<String> = segments.iter().map(|step| step.ident.to_string()).collect();
        let type_argument = segments.last().and_then(|step| match &step.arguments {
            syn::PathArguments::AngleBracketed(written) if written.args.len() == 1 => {
                let argument = written.args.first()?.span().byte_range();
                Some(on_one_line(&self.code[argument]))
            }
            _ => None,
        });
        let opening =
            function.span().byte_range().start..call.paren_token.span.open().byte_range().end;
        Some(HeadCall {
            function: match &names[..] {
                [root, rest @ ..] if root == "telar" && !rest.is_empty() => rest.join("::"),
                names => names.join("::"),
            },
            type_argument,
            is_whole: true,
            opening: moved(opening, self.from),
        })
    }
}

impl<'ast> Visit<'ast> for Found<'_> {
    fn visit_local(&mut self, local: &'ast syn::Local) {
        let is_outermost = self.depth == 0;
        let read = declared(self.code, self.from, &local.pat, is_outermost);
        let value = local.init.as_ref();
        self.lets.push(LetStatement {
            value: value.map(|value| self.from + value.eq_token.span().byte_range().end),
            call: value.and_then(|value| self.head_call(&value.expr)),
            ..read
        });
        self.depth += 1;
        syn::visit::visit_local(self, local);
        self.depth -= 1;
    }

    fn visit_expr(&mut self, expr: &'ast syn::Expr) {
        self.depth += 1;
        syn::visit::visit_expr(self, expr);
        self.depth -= 1;
    }

    fn visit_item(&mut self, item: &'ast syn::Item) {
        self.depth += 1;
        syn::visit::visit_item(self, item);
        self.depth -= 1;
    }
}

#[cfg(test)]
#[path = "logic.test.rs"]
mod tests;
