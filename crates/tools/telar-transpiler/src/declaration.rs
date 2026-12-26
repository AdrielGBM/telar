//! Where a struct a component is built around, its `Props` or its `Context`, is declared in the Rust of `[logic]`.

use std::ops::Range;

use proc_macro2::{Ident, TokenTree};
use syn::Token;
use syn::ext::IdentExt;
use syn::parse::discouraged::Speculative;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use telar_project::naming::is_ident_byte;

use crate::lexer::{code_bytes, on_one_line};
use crate::rust::Fallback;

/// A struct declared at the top level of a `[logic]` zone, in byte offsets of that zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDeclaration {
    /// Its first and its last line, 0-based, the attributes and comments directly above it included.
    pub lines: (usize, usize),
    /// What it holds.
    pub body: StructBody,
    /// Where its name starts.
    pub(crate) name: usize,
    /// What stands between the `<` and the `>` after its name.
    pub(crate) generics: Option<Range<usize>>,
    /// Its `where` and the bounds after it, up to its body or its `;`.
    pub(crate) where_clause: Option<Range<usize>>,
    /// Past its closing `}` or its `;`.
    pub(crate) end: usize,
    /// The attributes above it, its doc comment among them.
    pub(crate) attributes: Vec<WrittenAttribute>,
}

/// A field declared with a name, in byte offsets of the `[logic]` zone it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDeclaration {
    /// Its name.
    pub name: String,
    /// Where its name starts.
    pub at: usize,
    /// Its type, on one line.
    pub ty: String,
    /// What an inline `= expr` after its type gives it, as written.
    pub(crate) default: Option<String>,
    /// Past its type.
    pub(crate) ty_end: usize,
    /// Past its type and what an inline `= expr` gives it.
    pub(crate) end: usize,
    /// The attributes above it, its doc comment among them.
    pub(crate) attributes: Vec<WrittenAttribute>,
}

/// An attribute or a line of a doc comment, and the bytes it is written on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrittenAttribute {
    pub(crate) at: Range<usize>,
    pub(crate) kind: AttributeKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AttributeKind {
    Doc,
    /// `#[derive(…)]`, with the path of each trait it names.
    Derive(Vec<String>),
    /// `#[props(…)]`, with where its options start and whether `default` is one of them.
    Props {
        options: usize,
        has_default: bool,
    },
    Other,
}

impl StructDeclaration {
    /// The named fields of the struct, declared in `logic`, in the order they are written.
    ///
    /// A field still being written keeps the text of what does not parse as its type or its value, so the compiler answers for it; one without so much as a name and a colon is passed over.
    pub fn fields(&self, logic: &str) -> Vec<FieldDeclaration> {
        let StructBody::Named(body) = &self.body else {
            return Vec::new();
        };
        let written = &logic[body.clone()];
        Fallback::forced(|| {
            let Ok(Fields(fields)) = syn::parse_str(written) else {
                return Vec::new();
            };
            fields
                .into_iter()
                .map(|field| FieldDeclaration {
                    name: field.name.to_string(),
                    at: body.start + field.name.span().byte_range().start,
                    ty_end: body.start + field.ty.end,
                    end: body.start + field.default.as_ref().unwrap_or(&field.ty).end,
                    ty: on_one_line(&written[field.ty]),
                    default: field.default.map(|value| written[value].to_string()),
                    attributes: written_attributes(&field.attributes, written, body.start),
                })
                .collect()
        })
    }
}

/// What a declared struct holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StructBody {
    /// Nothing: `struct Props;`.
    Unit,
    /// Fields with no names: `struct Context(u8);`.
    Tuple,
    /// Named fields, with where they stand between the braces.
    Named(Range<usize>),
}

/// The struct `name` declared at the top level of `logic`, read as Rust: a brace in a text, a comment or a bound is none of its own, and one declared inside a function or a module is not it. `None` when there is none, or the one there is never ends.
pub fn struct_declaration(logic: &str, name: &str) -> Option<StructDeclaration> {
    let mut depth = 0i32;
    let mut item = None;
    let (item, named) = code_bytes(logic, 0).find_map(|(at, byte)| {
        if !byte.is_ascii_whitespace() {
            item.get_or_insert(at);
        }
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth = (depth - 1).max(0);
                if depth == 0 && byte == b'}' {
                    item = None;
                }
            }
            b';' if depth == 0 => item = None,
            b's' if depth == 0 && word_at(logic, at) == "struct" => {
                let named = next_code(logic, at + "struct".len())?;
                return (word_at(logic, named) == name).then_some((item.unwrap_or(at), named));
            }
            _ => {}
        }
        None
    })?;
    // What comes before a `struct` and is neither an attribute nor `pub` is a statement above it that was left without its end.
    let is_its_own = logic[item..].starts_with('#') || word_at(logic, item) == "pub";
    let first = line_above(logic, if is_its_own { item } else { named });
    read_from_name(logic, first, named, name.len())
}

/// The struct whose name, `len` long, starts at `name`, and whose attributes and comments start on the line `first`.
fn read_from_name(logic: &str, first: usize, name: usize, len: usize) -> Option<StructDeclaration> {
    let bytes = logic.as_bytes();
    let mut at = next_code(logic, name + len)?;
    let generics = match bytes[at] {
        b'<' => {
            let close = closing(logic, at)?;
            let inside = at + 1..close;
            at = next_code(logic, close + 1)?;
            Some(inside)
        }
        _ => None,
    };
    let is_tuple = bytes[at] == b'(';
    if is_tuple {
        at = next_code(logic, closing(logic, at)? + 1)?;
    }
    let where_clause = match word_at(logic, at) {
        "where" => {
            let bounds = at;
            at = body_or_semicolon(logic, at)?;
            Some(bounds..at)
        }
        _ => None,
    };
    let (body, last) = match bytes[at] {
        b'{' if !is_tuple => {
            let close = closing(logic, at)?;
            (StructBody::Named(at + 1..close), close)
        }
        b';' if is_tuple => (StructBody::Tuple, at),
        b';' => (StructBody::Unit, at),
        _ => return None,
    };
    Some(StructDeclaration {
        lines: (first, line_of(logic, last)),
        body,
        name,
        generics,
        where_clause,
        end: last + 1,
        attributes: attributes_above(logic, start_of_line(logic, first)..name),
    })
}

/// The attributes at the start of `above`, what is written up to the name of a struct.
fn attributes_above(logic: &str, above: Range<usize>) -> Vec<WrittenAttribute> {
    struct Above(Vec<syn::Attribute>);
    impl Parse for Above {
        fn parse(input: ParseStream) -> syn::Result<Self> {
            let attributes = input.call(syn::Attribute::parse_outer)?;
            input.parse::<proc_macro2::TokenStream>()?;
            Ok(Self(attributes))
        }
    }
    let written = &logic[above.clone()];
    Fallback::forced(|| {
        syn::parse_str::<Above>(written)
            .map(|read| written_attributes(&read.0, written, above.start))
            .unwrap_or_default()
    })
}

/// `attributes`, parsed from `code`, which starts at byte `from`.
fn written_attributes(
    attributes: &[syn::Attribute],
    code: &str,
    from: usize,
) -> Vec<WrittenAttribute> {
    let kind = |attribute: &syn::Attribute| {
        let path = attribute.path();
        let options = match &attribute.meta {
            _ if path.is_ident("doc") => return AttributeKind::Doc,
            syn::Meta::List(options) => options,
            _ => return AttributeKind::Other,
        };
        if path.is_ident("derive") {
            let traits = syn::punctuated::Punctuated::<syn::Path, Token![,]>::parse_terminated;
            let traits = options.parse_args_with(traits).unwrap_or_default();
            let named = traits.iter().map(|path| path.span().byte_range());
            return AttributeKind::Derive(named.map(|at| on_one_line(&code[at])).collect());
        }
        if path.is_ident("props") {
            let mut words = options.tokens.clone().into_iter();
            return AttributeKind::Props {
                options: from + options.delimiter.span().open().byte_range().end,
                has_default: words
                    .any(|word| matches!(word, TokenTree::Ident(word) if word == "default")),
            };
        }
        AttributeKind::Other
    };
    attributes
        .iter()
        .map(|attribute| {
            let at = attribute.span().byte_range();
            WrittenAttribute {
                at: from + at.start..from + at.end,
                kind: kind(attribute),
            }
        })
        .collect()
}

/// The fields between the braces of a struct, any of them maybe half-written.
struct Fields(Vec<Field>);

struct Field {
    attributes: Vec<syn::Attribute>,
    name: Ident,
    ty: Range<usize>,
    default: Option<Range<usize>>,
}

impl Parse for Fields {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut fields = Vec::new();
        while !input.is_empty() {
            let ahead = input.fork();
            if let Ok(field) = ahead.parse() {
                input.advance_to(&ahead);
                fields.push(field);
            }
            while !input.is_empty() && input.parse::<Option<Token![,]>>()?.is_none() {
                input.parse::<TokenTree>()?;
            }
        }
        Ok(Self(fields))
    }
}

impl Parse for Field {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let attributes = input.call(syn::Attribute::parse_outer)?;
        input.parse::<syn::Visibility>()?;
        let name = input.call(Ident::parse_any)?;
        input.parse::<Token![:]>()?;
        let ty = bytes_of::<syn::Type>(input, |rest| rest.peek(Token![=]))?;
        let default = match input.parse::<Option<Token![=]>>()? {
            Some(_) => Some(bytes_of::<syn::Expr>(input, |_| false)?),
            None => None,
        };
        Ok(Self {
            attributes,
            name,
            ty,
            default,
        })
    }
}

/// Reads a `T` that ends at a comma, at what `ends` finds or at the end of `input`, and answers the bytes it is written on: those up to the first such place where no `T` is.
fn bytes_of<T: Parse>(
    input: ParseStream,
    ends: impl Fn(ParseStream) -> bool,
) -> syn::Result<Range<usize>> {
    let ends = |rest: ParseStream| rest.is_empty() || rest.peek(Token![,]) || ends(rest);
    let ahead = input.fork();
    let is_whole = ahead.parse::<T>().is_ok() && ends(&ahead);
    let start = input.span().byte_range().start;
    let mut bytes = start..start;
    while !input.is_empty()
        && match is_whole {
            true => input.cursor() != ahead.cursor(),
            false => !ends(input),
        }
    {
        bytes.end = input.parse::<TokenTree>()?.span().byte_range().end;
    }
    Ok(bytes)
}

/// The byte line `line` starts at.
pub(crate) fn start_of_line(logic: &str, line: usize) -> usize {
    let above = logic.split_inclusive('\n').take(line);
    above.map(str::len).sum()
}

pub(crate) fn line_of(logic: &str, at: usize) -> usize {
    logic[..at].matches('\n').count()
}

/// The first of the attribute and comment lines directly above the declaration at `at`, or its own line: a doc comment left behind would land on whatever statement follows.
fn line_above(logic: &str, at: usize) -> usize {
    let declared = line_of(logic, at);
    let above: Vec<&str> = logic.lines().take(declared).collect();
    let said = above
        .iter()
        .rev()
        .take_while(|line| {
            let line = line.trim_start();
            line.starts_with('#') || line.starts_with("//")
        })
        .count();
    declared - said
}

/// The word that starts at `at`, empty where none does.
fn word_at(logic: &str, at: usize) -> &str {
    let bytes = logic.as_bytes();
    if at > 0 && is_ident_byte(bytes[at - 1]) {
        return "";
    }
    let len = bytes[at..]
        .iter()
        .take_while(|&&b| is_ident_byte(b))
        .count();
    &logic[at..at + len]
}

fn next_code(logic: &str, from: usize) -> Option<usize> {
    code_bytes(logic, from)
        .find(|(_, byte)| !byte.is_ascii_whitespace())
        .map(|(at, _)| at)
}

/// Follows the brackets of a stretch of Rust. A `<` is one only outside the others, where no comparison can stand, and the `>` of a `->` closes none.
#[derive(Default)]
struct Brackets {
    depth: i32,
    angles: i32,
    last: Option<(usize, u8)>,
}

impl Brackets {
    fn take(&mut self, at: usize, byte: u8) {
        let arrow = self.last == at.checked_sub(1).map(|before| (before, b'-'));
        match byte {
            b'(' | b'[' | b'{' => self.depth += 1,
            b')' | b']' | b'}' => self.depth -= 1,
            b'<' if self.depth == 0 => self.angles += 1,
            b'>' if self.depth == 0 && !arrow => self.angles -= 1,
            _ => {}
        }
        self.last = Some((at, byte));
    }

    fn all_closed(&self) -> bool {
        self.depth == 0 && self.angles == 0
    }
}

/// Where what opens at `open` closes.
fn closing(logic: &str, open: usize) -> Option<usize> {
    let mut brackets = Brackets::default();
    code_bytes(logic, open).find_map(|(at, byte)| {
        brackets.take(at, byte);
        brackets.all_closed().then_some(at)
    })
}

/// The `{` or the `;` that ends the bounds that start at `from`.
fn body_or_semicolon(logic: &str, from: usize) -> Option<usize> {
    let mut brackets = Brackets::default();
    code_bytes(logic, from).find_map(|(at, byte)| {
        if brackets.all_closed() && matches!(byte, b'{' | b';') {
            return Some(at);
        }
        brackets.take(at, byte);
        None
    })
}

#[cfg(test)]
#[path = "declaration.test.rs"]
mod tests;
